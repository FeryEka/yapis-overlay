//! T0, uji 1: apakah overlay tampil di atas game, tembus klik, dan hilang dari OBS?
//!
//! Pilihan: `--detik 600` (lama jalan, 0 = sampai Ctrl+C),
//! `--gpu` (gambar dengan GPU; bawaan memakai CPU/WARP karena RAM lebih kecil), dan
//! `--boleh-terekam` (matikan sembunyi dari OBS, hanya untuk memeriksa tampilan).

use std::cell::RefCell;
use std::collections::VecDeque;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result, w};
use windows_numerics::Vector2;

const LEBAR: f32 = 360.0;
const TINGGI: f32 = 480.0;
const TEPI: f32 = 10.0;
const TIMER_PESAN: usize = 1;
const TIMER_SELESAI: usize = 2;

const CONTOH: [(&str, &str); 5] = [
    ("budi_contoh", "halo bang"),
    ("Sari Contoh", "build-nya apa itu?"),
    ("tono_uji", "mantap 😀 こんにちは مرحبا"),
    ("rina_uji", "pesan panjang ini harus turun ke baris berikutnya dan tidak boleh terpotong di tengah kotak"),
    ("andi_uji", "gas terus"),
];

fn warna(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let k = |geser: u32| ((rgb >> geser) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: k(16), g: k(8), b: k(0), a }
}

struct Layar {
    rantai: IDXGISwapChain1,
    konteks: ID2D1DeviceContext,
    tulis: IDWriteFactory,
    format: IDWriteTextFormat,
    teks: ID2D1SolidColorBrush,
    nama: ID2D1SolidColorBrush,
    _komposisi: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    pesan: VecDeque<usize>,
    urutan: usize,
    gambar: u32,
}

impl Layar {
    fn baru(hwnd: HWND, dpi: f32) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None,
                if std::env::args().any(|a| a == "--gpu") { D3D_DRIVER_TYPE_HARDWARE } else { D3D_DRIVER_TYPE_WARP },
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = d3d.expect("perangkat D3D11 kosong").cast()?;
            let pabrik: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let skala = dpi / 96.0;
            let rantai = pabrik.CreateSwapChainForComposition(
                &dxgi,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: (LEBAR * skala) as u32,
                    Height: (TINGGI * skala) as u32,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                    ..Default::default()
                },
                None,
            )?;

            let komposisi: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = komposisi.CreateTargetForHwnd(hwnd, true)?;
            let visual = komposisi.CreateVisual()?;
            visual.SetContent(&rantai)?;
            target.SetRoot(&visual)?;
            komposisi.Commit()?;

            let konteks = D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            konteks.SetDpi(dpi, dpi);
            konteks.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let teks = konteks.CreateSolidColorBrush(&warna(0xF5F5F0, 1.0), None)?;
            let nama = konteks.CreateSolidColorBrush(&warna(0x8FC7FF, 1.0), None)?;

            let tulis: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = tulis.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                16.0,
                w!("id-ID"),
            )?;

            Ok(Self {
                rantai,
                konteks,
                tulis,
                format,
                teks,
                nama,
                _komposisi: komposisi,
                _target: target,
                _visual: visual,
                pesan: (0..10).collect(),
                urutan: 10,
                gambar: 0,
            })
        }
    }

    fn tambah_pesan(&mut self) {
        self.pesan.push_back(self.urutan);
        self.urutan += 1;
        if self.pesan.len() > 100 {
            self.pesan.pop_front();
        }
    }

    fn gambar(&mut self) -> Result<()> {
        unsafe {
            let permukaan: IDXGISurface = self.rantai.GetBuffer(0)?;
            let bitmap = self.konteks.CreateBitmapFromDxgiSurface(&permukaan, None)?;
            self.konteks.SetTarget(&bitmap);
            self.konteks.BeginDraw();
            self.konteks.Clear(Some(&warna(0x171717, 0.7)));

            // Dari pesan terbaru di bawah, naik sampai kotak penuh.
            let mut y = TINGGI - TEPI;
            for &i in self.pesan.iter().rev() {
                let (nama, isi) = CONTOH[i % CONTOH.len()];
                let utf16: Vec<u16> = format!("{nama} {isi}").encode_utf16().collect();
                let tata = self.tulis.CreateTextLayout(&utf16, &self.format, LEBAR - TEPI * 2.0, TINGGI)?;
                let rentang = DWRITE_TEXT_RANGE { startPosition: 0, length: nama.encode_utf16().count() as u32 };
                tata.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, rentang)?;
                tata.SetDrawingEffect(&self.nama, rentang)?;
                let mut ukuran = DWRITE_TEXT_METRICS::default();
                tata.GetMetrics(&mut ukuran)?;
                y -= ukuran.height;
                if y < TEPI {
                    break;
                }
                self.konteks.DrawTextLayout(
                    Vector2 { x: TEPI, y },
                    &tata,
                    &self.teks,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                y -= 6.0;
            }

            let hasil = self.konteks.EndDraw(None, None);
            self.konteks.SetTarget(None);
            hasil?;
            self.rantai.Present(0, DXGI_PRESENT(0)).ok()?;
            self.gambar += 1;
            Ok(())
        }
    }
}

thread_local! {
    static LAYAR: RefCell<Option<Layar>> = const { RefCell::new(None) };
}

extern "system" fn proses(hwnd: HWND, pesan: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match pesan {
            WM_TIMER if w.0 == TIMER_PESAN => {
                LAYAR.with_borrow_mut(|layar| {
                    if let Some(layar) = layar {
                        layar.tambah_pesan();
                        if let Err(salah) = layar.gambar() {
                            eprintln!("GAGAL menggambar: {salah}");
                        }
                    }
                });
                LRESULT(0)
            }
            WM_TIMER if w.0 == TIMER_SELESAI => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, pesan, w, l),
        }
    }
}

fn cetak_memori() {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let ukuran = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe {
        if GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast(), ukuran).is_ok() {
            let mb = |b: usize| b as f64 / 1_048_576.0;
            println!("RAM: working set {:.1} MB, private {:.1} MB", mb(m.WorkingSetSize), mb(m.PrivateUsage));
        }
    }
}

fn main() -> Result<()> {
    let argumen: Vec<String> = std::env::args().collect();
    let boleh_terekam = argumen.iter().any(|a| a == "--boleh-terekam");
    let detik: u32 = argumen
        .iter()
        .position(|a| a == "--detik")
        .and_then(|i| argumen.get(i + 1))
        .and_then(|a| a.parse().ok())
        .unwrap_or(0);

    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let dpi = GetDpiForSystem() as f32;
        let skala = dpi / 96.0;
        let modul = GetModuleHandleW(None)?;
        let kelas = w!("YapisUjiOverlay");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proses),
            hInstance: modul.into(),
            lpszClassName: kelas,
            ..Default::default()
        });
        let (x, y) = (20, 120);
        let (lebar, tinggi) = ((LEBAR * skala) as i32, (TINGGI * skala) as i32);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP,
            kelas,
            w!("Uji overlay"),
            WS_POPUP,
            x,
            y,
            lebar,
            tinggi,
            None,
            None,
            Some(modul.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;

        if !boleh_terekam {
            SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)?;
        }
        let mut sembunyi = 0;
        GetWindowDisplayAffinity(hwnd, &mut sembunyi)?;
        println!("Sembunyi dari OBS: {}", sembunyi == WDA_EXCLUDEFROMCAPTURE.0);

        let mut layar = Layar::baru(hwnd, dpi)?;
        layar.gambar()?;
        LAYAR.set(Some(layar));
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let tengah = POINT { x: x + lebar / 2, y: y + tinggi / 2 };
        println!("Klik tembus: {}", WindowFromPoint(tengah) != hwnd);
        println!("Overlay tidak mengambil fokus: {}", GetForegroundWindow() != hwnd);
        cetak_memori();

        SetTimer(Some(hwnd), TIMER_PESAN, 2000, None);
        if detik > 0 {
            SetTimer(Some(hwnd), TIMER_SELESAI, detik * 1000, None);
        }
        println!("Jalan. Tutup dengan Ctrl+C.");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        LAYAR.with_borrow(|l| println!("Jumlah gambar ulang: {}", l.as_ref().map_or(0, |l| l.gambar)));
        cetak_memori();
        LAYAR.set(None);
    }
    Ok(())
}
