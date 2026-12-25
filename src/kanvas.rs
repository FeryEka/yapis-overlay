//! Menggambar overlay dengan Direct2D. Memakai WARP (CPU) karena gambar ulang jarang
//! dan RAM jauh lebih kecil daripada memuat driver GPU.

use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{BOOL, IUnknown, Interface, Ref, Result, implement, w};
use windows_numerics::Vector2;

use crate::daftar::{Daftar, Umur};
use crate::pesan::{Gambar, Jenis, Pesan, Platform, Potongan, Status};
use crate::setelan::{Gaya, Setelan};
use crate::warna::*;

const TEPI: f32 = 4.0;
const BILAH: f32 = 36.0;
const ISI_X: f32 = 10.0;
const ISI_Y: f32 = 5.0;
const JARAK: f32 = 6.0;
const IKON: (f32, f32) = (20.0, 15.0);
const POJOK: f32 = 18.0;
const HURUF_MAKSIMAL: usize = 500;
/// Batas gambar emote di RAM. Yang paling lama tidak dipakai dibuang dulu.
const BATAS_EMOTE: usize = 16 * 1024 * 1024;
const COBA_LAGI_EMOTE: Duration = Duration::from_secs(300);

/// Bagian jendela yang bisa diklik saat mode geser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zona {
    Pindah,
    Gelap,
    Kunci,
    Sembunyi,
    Ukuran,
}

fn kotak(kiri: f32, atas: f32, kanan: f32, bawah: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: kiri, top: atas, right: kanan, bottom: bawah }
}

struct Bilah {
    slider: D2D_RECT_F,
    persen: D2D_RECT_F,
    kunci: D2D_RECT_F,
    sembunyi: D2D_RECT_F,
}

impl Bilah {
    fn untuk(lebar: f32) -> Self {
        let (atas, bawah) = (TEPI + 6.0, TEPI + BILAH - 6.0);
        let kanan = lebar - TEPI - 8.0;
        Self {
            slider: kotak(78.0, atas, kanan - 140.0, bawah),
            persen: kotak(kanan - 132.0, atas, kanan - 92.0, bawah),
            kunci: kotak(kanan - 90.0, atas, kanan - 34.0, bawah),
            sembunyi: kotak(kanan - 26.0, atas, kanan, bawah),
        }
    }
}

pub fn zona(x: f32, y: f32, setelan: &Setelan) -> Zona {
    let bilah = Bilah::untuk(setelan.lebar);
    let di = |k: &D2D_RECT_F| x >= k.left && x <= k.right && y >= k.top && y <= k.bottom;
    if x >= setelan.lebar - POJOK - TEPI && y >= setelan.tinggi - POJOK - TEPI {
        Zona::Ukuran
    } else if di(&kotak(bilah.slider.left - 8.0, bilah.slider.top, bilah.slider.right + 8.0, bilah.slider.bottom)) {
        Zona::Gelap
    } else if di(&bilah.kunci) {
        Zona::Kunci
    } else if di(&bilah.sembunyi) {
        Zona::Sembunyi
    } else {
        Zona::Pindah
    }
}

/// Mengubah letak kursor di slider menjadi nilai gelap latar.
pub fn gelap_dari_x(x: f32, lebar: f32) -> f32 {
    let s = Bilah::untuk(lebar).slider;
    (((x - s.left) / (s.right - s.left)).clamp(0.0, 1.0) * 100.0).round() / 100.0
}

/// Tempat kosong di dalam teks, tempat ikon digambar.
#[implement(IDWriteInlineObject)]
struct Celah {
    lebar: f32,
    tinggi: f32,
}

impl IDWriteInlineObject_Impl for Celah_Impl {
    fn Draw(
        &self,
        _: *const core::ffi::c_void,
        _: Ref<IDWriteTextRenderer>,
        _: f32,
        _: f32,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn GetMetrics(&self) -> Result<DWRITE_INLINE_OBJECT_METRICS> {
        Ok(DWRITE_INLINE_OBJECT_METRICS {
            width: self.lebar,
            height: self.tinggi,
            baseline: self.tinggi * 0.85,
            supportsSideways: false.into(),
        })
    }

    fn GetOverhangMetrics(&self) -> Result<DWRITE_OVERHANG_METRICS> {
        Ok(DWRITE_OVERHANG_METRICS::default())
    }

    fn GetBreakConditions(&self, awal: *mut DWRITE_BREAK_CONDITION, akhir: *mut DWRITE_BREAK_CONDITION) -> Result<()> {
        unsafe {
            awal.write(DWRITE_BREAK_CONDITION_NEUTRAL);
            akhir.write(DWRITE_BREAK_CONDITION_NEUTRAL);
        }
        Ok(())
    }
}

enum Emote {
    Diminta,
    Gagal(Instant),
    Ada { gambar: ID2D1Bitmap1, besar: D2D_SIZE_U, dipakai: u64 },
}

struct GudangEmote {
    isi: HashMap<String, Emote>,
    minta: Sender<String>,
    hitung: u64,
}

impl GudangEmote {
    /// Gambar kalau sudah ada. Kalau belum, minta diunduh dan kembalikan `None`.
    fn cari(&mut self, url: &str) -> Option<(ID2D1Bitmap1, D2D_SIZE_U)> {
        self.hitung += 1;
        match self.isi.get_mut(url) {
            Some(Emote::Ada { gambar, besar, dipakai }) => {
                *dipakai = self.hitung;
                return Some((gambar.clone(), *besar));
            }
            Some(Emote::Diminta) => return None,
            Some(Emote::Gagal(saat)) if saat.elapsed() < COBA_LAGI_EMOTE => return None,
            _ => {}
        }
        if self.isi.len() > 4000 {
            self.isi.retain(|_, e| !matches!(e, Emote::Gagal(_)));
        }
        if self.minta.send(url.to_owned()).is_ok() {
            self.isi.insert(url.to_owned(), Emote::Diminta);
        }
        None
    }

    fn rapikan(&mut self) {
        let byte = |b: &D2D_SIZE_U| (b.width * b.height * 4) as usize;
        let mut daftar: Vec<(u64, usize, String)> = self
            .isi
            .iter()
            .filter_map(|(url, e)| match e {
                Emote::Ada { besar, dipakai, .. } => Some((*dipakai, byte(besar), url.clone())),
                _ => None,
            })
            .collect();
        let mut total: usize = daftar.iter().map(|d| d.1).sum();
        if total <= BATAS_EMOTE {
            return;
        }
        daftar.sort_unstable();
        for (_, ukuran, url) in daftar {
            if total <= BATAS_EMOTE * 3 / 4 {
                break;
            }
            self.isi.remove(&url);
            total -= ukuran;
        }
    }
}

struct EmoteDiTeks {
    letak: u32,
    gambar: ID2D1Bitmap1,
    lebar: f32,
    tinggi: f32,
}

/// Tata letak satu pesan yang sudah dihitung.
pub struct Tata {
    emote: Vec<EmoteDiTeks>,
    teks: IDWriteTextLayout,
    lebar: f32,
    tinggi: f32,
    warna_nama: u32,
}

/// Semua yang dibutuhkan untuk satu kali menggambar.
pub struct Tampilan<'a> {
    pub setelan: &'a Setelan,
    pub daftar: &'a mut Daftar<Tata>,
    pub status: &'a [(Platform, Status)],
    pub geser: bool,
    pub hilang: Option<Duration>,
}

/// Isi jendela chat terpisah.
pub struct TampilanRiwayat<'a> {
    pub lebar: f32,
    pub tinggi: f32,
    pub huruf: f32,
    pub daftar: &'a mut Daftar<Tata>,
    /// `None` berarti semua platform.
    pub tab: Option<Platform>,
    pub gulir: &'a mut f32,
    pub nomor_terlihat: &'a mut u64,
    pub status: &'a [(Platform, Status)],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonaRiwayat {
    Tab(Option<Platform>),
    KeBawah,
    Isi,
}

const TINGGI_TAB: f32 = 36.0;
const TINGGI_KE_BAWAH: f32 = 32.0;
pub const DAFTAR_TAB: [(Option<Platform>, &str); 5] = [
    (None, "Semua"),
    (Some(Platform::YouTube), "YouTube"),
    (Some(Platform::Twitch), "Twitch"),
    (Some(Platform::Kick), "Kick"),
    (Some(Platform::TikTok), "TikTok"),
];

pub fn zona_riwayat(x: f32, y: f32, lebar: f32, tinggi: f32, gulir: f32) -> ZonaRiwayat {
    if y < TINGGI_TAB {
        let i = (x / lebar * DAFTAR_TAB.len() as f32).max(0.0) as usize;
        ZonaRiwayat::Tab(DAFTAR_TAB[i.min(DAFTAR_TAB.len() - 1)].0)
    } else if gulir > 0.0 && y > tinggi - TINGGI_KE_BAWAH {
        ZonaRiwayat::KeBawah
    } else {
        ZonaRiwayat::Isi
    }
}

fn tampilan_status(status: &Status) -> (u32, String) {
    match status {
        Status::Menyambung => (JINGGA, "menyambung".to_owned()),
        Status::Tersambung => (HIJAU, "tersambung".to_owned()),
        Status::BelumLive => (JINGGA, "belum live".to_owned()),
        Status::Gagal(sebab) => (MERAH, format!("gagal, {sebab}")),
    }
}

pub struct Kanvas {
    rantai: IDXGISwapChain1,
    konteks: ID2D1DeviceContext,
    tulis: IDWriteFactory,
    kuas: ID2D1SolidColorBrush,
    kuas_nama: ID2D1SolidColorBrush,
    putus: ID2D1StrokeStyle,
    segitiga: ID2D1PathGeometry,
    emote: GudangEmote,
    format: IDWriteTextFormat,
    format_kecil: IDWriteTextFormat,
    format_tengah: IDWriteTextFormat,
    huruf: f32,
    skala: f32,
    _komposisi: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

fn warna(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let k = |geser: u32| ((rgb >> geser) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: k(16), g: k(8), b: k(0), a }
}

fn buat_format(tulis: &IDWriteFactory, ukuran: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        tulis.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            ukuran,
            w!("id-ID"),
        )
    }
}

impl Kanvas {
    pub fn baru(hwnd: HWND, skala: f32, setelan: &Setelan, minta_emote: Sender<String>) -> Result<Self> {
        unsafe {
            let mut d3d = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_SINGLETHREADED,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            )?;
            let dxgi: IDXGIDevice = d3d.ok_or(windows::core::Error::from(DXGI_ERROR_NOT_FOUND))?.cast()?;
            let pabrik: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let (lebar, tinggi) = piksel(setelan, skala);
            let rantai = pabrik.CreateSwapChainForComposition(
                &dxgi,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: lebar,
                    Height: tinggi,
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
            konteks.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let pabrik2d = konteks.GetFactory()?;
            let putus = pabrik2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    dashStyle: D2D1_DASH_STYLE_DASH,
                    miterLimit: 10.0,
                    ..Default::default()
                },
                None,
            )?;
            // Segitiga putar untuk ikon YouTube, dalam ukuran 20x15.
            let segitiga = pabrik2d.CreatePathGeometry()?;
            let garis = segitiga.Open()?;
            garis.BeginFigure(Vector2 { x: 8.0, y: 4.0 }, D2D1_FIGURE_BEGIN_FILLED);
            garis.AddLine(Vector2 { x: 8.0, y: 11.0 });
            garis.AddLine(Vector2 { x: 14.0, y: 7.5 });
            garis.EndFigure(D2D1_FIGURE_END_CLOSED);
            garis.Close()?;

            let tulis: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format_tengah = buat_format(&tulis, 14.0)?;
            format_tengah.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format_tengah.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            Ok(Self {
                kuas: konteks.CreateSolidColorBrush(&warna(HITAM, 1.0), None)?,
                kuas_nama: konteks.CreateSolidColorBrush(&warna(HITAM, 1.0), None)?,
                format: buat_format(&tulis, setelan.huruf)?,
                format_kecil: buat_format(&tulis, 13.0)?,
                format_tengah,
                huruf: setelan.huruf,
                rantai,
                konteks,
                tulis,
                putus,
                segitiga,
                emote: GudangEmote { isi: HashMap::new(), minta: minta_emote, hitung: 0 },
                skala,
                _komposisi: komposisi,
                _target: target,
                _visual: visual,
            })
        }
    }

    pub fn ubah_ukuran(&mut self, skala: f32, setelan: &Setelan) -> Result<()> {
        self.skala = skala;
        let (lebar, tinggi) = piksel(setelan, skala);
        unsafe { self.rantai.ResizeBuffers(0, lebar, tinggi, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0)) }
    }

    pub fn terima_emote(&mut self, url: &str, gambar: Option<Gambar>) {
        let jadi = gambar.and_then(|g| {
            let besar = D2D_SIZE_U { width: g.lebar, height: g.tinggi };
            let sifat = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            if g.titik.len() < (g.lebar * g.tinggi * 4) as usize {
                return None;
            }
            let gambar =
                unsafe { self.konteks.CreateBitmap(besar, Some(g.titik.as_ptr().cast()), g.lebar * 4, &sifat) };
            Some(Emote::Ada { gambar: gambar.ok()?, besar, dipakai: self.emote.hitung })
        });
        self.emote.isi.insert(url.to_owned(), jadi.unwrap_or_else(|| Emote::Gagal(Instant::now())));
        self.emote.rapikan();
    }

    fn tata_pesan(&mut self, pesan: &Pesan, lebar: f32) -> Result<Tata> {
        let bersih = |s: &str| -> String {
            s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(HURUF_MAKSIMAL).collect()
        };
        // Emote yang gambarnya belum ada ditulis sebagai nama dulu.
        let mut isi = String::new();
        let mut gambar = Vec::new();
        for potongan in &pesan.isi {
            match potongan {
                // Tanda ini dipakai untuk tempat gambar, jadi tidak boleh datang dari chat.
                Potongan::Teks(teks) => isi.push_str(&teks.replace('\u{FFFC}', "")),
                Potongan::Emote { nama, url } => match self.emote.cari(url) {
                    Some(ada) => {
                        isi.push('\u{FFFC}');
                        gambar.push(ada);
                    }
                    None => {
                        if isi.ends_with(|c: char| !c.is_whitespace()) {
                            isi.push(' ');
                        }
                        isi.push_str(&nama.replace('\u{FFFC}', ""));
                        isi.push(' ');
                    }
                },
            }
        }
        let nama_bersih = pesan.nama.replace('\u{FFFC}', "");
        let (nama, isi) = (bersih(&nama_bersih), bersih(isi.trim()));
        // U+FFFC adalah tempat ikon.
        let (depan, belakang) = match pesan.jenis {
            Jenis::Chat => ("\u{FFFC} ".to_owned(), if isi.is_empty() { isi } else { format!(" {isi}") }),
            jenis => {
                let judul = match (jenis, pesan.platform) {
                    (Jenis::Donasi, Platform::YouTube) => "Super Chat",
                    (Jenis::Donasi, _) => "Donasi",
                    (Jenis::Sub, _) => "Sub baru",
                    _ => "Gift",
                };
                let jumlah = pesan
                    .jumlah
                    .as_deref()
                    .map(|j| format!(", {}", bersih(&j.replace('\u{FFFC}', ""))))
                    .unwrap_or_default();
                let baris = if isi.is_empty() { isi } else { format!("\n{isi}") };
                (format!("\u{FFFC} {judul}\n"), format!("{jumlah}{baris}"))
            }
        };
        let panjang = |s: &str| s.encode_utf16().count() as u32;
        let utf16: Vec<u16> = [depan.as_str(), &nama, &belakang].iter().flat_map(|s| s.encode_utf16()).collect();
        let rentang_nama = DWRITE_TEXT_RANGE { startPosition: panjang(&depan), length: panjang(&nama) };
        let skala = self.huruf / 16.0;
        unsafe {
            let teks = self.tulis.CreateTextLayout(&utf16, &self.format, lebar, 10_000.0)?;
            teks.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, rentang_nama)?;
            if pesan.jenis == Jenis::Chat {
                teks.SetDrawingEffect(&self.kuas_nama, rentang_nama)?;
            }
            let celah: IDWriteInlineObject = Celah { lebar: IKON.0 * skala, tinggi: IKON.1 * skala }.into();
            teks.SetInlineObject(&celah, DWRITE_TEXT_RANGE { startPosition: 0, length: 1 })?;
            let mut emote = Vec::new();
            let letak = utf16.iter().enumerate().skip(1).filter(|(_, u)| **u == 0xFFFC).map(|(i, _)| i as u32);
            for (letak, (gambar, besar)) in letak.zip(gambar) {
                let tinggi = self.huruf * 1.5;
                let lebar_emote = (tinggi * besar.width as f32 / besar.height.max(1) as f32).min(lebar);
                let celah: IDWriteInlineObject = Celah { lebar: lebar_emote, tinggi }.into();
                teks.SetInlineObject(&celah, DWRITE_TEXT_RANGE { startPosition: letak, length: 1 })?;
                emote.push(EmoteDiTeks { letak, gambar, lebar: lebar_emote, tinggi });
            }
            let mut ukuran = DWRITE_TEXT_METRICS::default();
            teks.GetMetrics(&mut ukuran)?;
            Ok(Tata {
                emote,
                teks,
                lebar: ukuran.width,
                tinggi: ukuran.height,
                warna_nama: warna_nama(pesan.warna, &pesan.nama),
            })
        }
    }

    pub fn gambar(&mut self, t: &mut Tampilan) -> Result<()> {
        let sekarang = Instant::now();
        self.atur_huruf(t.setelan.huruf, t.daftar)?;
        self.di_permukaan(warna(0, 0.0), |kanvas| kanvas.gambar_isi(t, sekarang))
    }

    fn atur_huruf(&mut self, huruf: f32, daftar: &mut Daftar<Tata>) -> Result<()> {
        if self.huruf != huruf {
            self.huruf = huruf;
            self.format = buat_format(&self.tulis, huruf)?;
            daftar.lupakan_tata();
        }
        Ok(())
    }

    fn di_permukaan(&mut self, latar: D2D1_COLOR_F, isi: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        unsafe {
            let permukaan: IDXGISurface = self.rantai.GetBuffer(0)?;
            let bitmap = self.konteks.CreateBitmapFromDxgiSurface(&permukaan, None)?;
            self.konteks.SetTarget(&bitmap);
            self.konteks.SetDpi(96.0 * self.skala, 96.0 * self.skala);
            self.konteks.BeginDraw();
            self.konteks.Clear(Some(&latar));
            let isi = isi(self);
            let akhir = self.konteks.EndDraw(None, None);
            self.konteks.SetTarget(None);
            isi?;
            akhir?;
            self.rantai.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    pub fn gambar_riwayat(&mut self, t: &mut TampilanRiwayat) -> Result<()> {
        self.atur_huruf(t.huruf, t.daftar)?;
        self.di_permukaan(warna(HITAM, 1.0), |kanvas| kanvas.isi_riwayat(t))
    }

    fn isi_riwayat(&mut self, t: &mut TampilanRiwayat) -> Result<()> {
        let lebar_teks = (t.lebar - ISI_X * 2.0).max(40.0);
        let cocok = |p: Platform| t.tab.is_none_or(|tab| tab == p);
        let (atas_isi, bawah_isi) = (TINGGI_TAB + ISI_Y, t.tinggi - ISI_Y);
        let tinggi_baris = |tata: &Tata| tata.tinggi + ISI_Y * 2.0;

        // Saat pengguna sedang membaca ke atas, pesan baru tidak boleh menggeser bacaannya.
        let mut terbaru = *t.nomor_terlihat;
        for entri in t.daftar.dari_terbaru().take_while(|e| e.nomor > *t.nomor_terlihat) {
            terbaru = terbaru.max(entri.nomor);
            if *t.gulir > 0.0 && cocok(entri.pesan.platform) {
                if entri.tata.is_none() {
                    entri.tata = Some(self.tata_pesan(&entri.pesan, lebar_teks)?);
                }
                *t.gulir += entri.tata.as_ref().map_or(0.0, tinggi_baris);
            }
        }
        *t.nomor_terlihat = terbaru;

        // Dihitung dari bawah sampai layar penuh. Kalau pesan habis duluan, gulirannya dibatasi.
        let mut tinggi = 0.0;
        let mut baris = Vec::new();
        let mut habis = true;
        for entri in t.daftar.dari_terbaru().filter(|e| cocok(e.pesan.platform)) {
            if entri.tata.is_none() {
                entri.tata = Some(self.tata_pesan(&entri.pesan, lebar_teks)?);
            }
            let Some(tata) = &entri.tata else { continue };
            tinggi += tinggi_baris(tata);
            baris.push((&entri.pesan, tata, tinggi));
            if tinggi - *t.gulir > bawah_isi - atas_isi {
                habis = false;
                break;
            }
        }
        if habis {
            *t.gulir = t.gulir.min((tinggi - (bawah_isi - atas_isi)).max(0.0));
        }

        unsafe {
            let area = kotak(0.0, TINGGI_TAB, t.lebar, t.tinggi);
            self.konteks.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let mut hasil = Ok(());
        for (pesan, tata, sampai) in &baris {
            let atas = bawah_isi - sampai + *t.gulir;
            if atas > t.tinggi {
                continue;
            }
            let biasa = pesan.jenis == Jenis::Chat;
            if !biasa {
                let area = kotak(ISI_X - 4.0, atas + 1.0, t.lebar - ISI_X + 4.0, atas + tinggi_baris(tata) - 1.0);
                self.isi_kotak(area, 6.0, KUNING, 1.0);
            } else if pesan.sorot {
                let area = kotak(ISI_X - 5.0, atas + 1.0, t.lebar - ISI_X + 5.0, atas + tinggi_baris(tata) - 1.0);
                self.bingkai(area, 6.0, 1.0);
            }
            let rgb = if biasa { PUTIH_KERTAS } else { HITAM };
            hasil = hasil.and(self.gambar_teks(pesan.platform, tata, ISI_X, atas + ISI_Y, rgb, 1.0));
        }
        if baris.is_empty() {
            let teks = match t.tab {
                _ if t.status.is_empty() => "Belum ada channel. Isi dulu di Setelan.",
                Some(tab) if !t.status.iter().any(|(p, _)| *p == tab) => "Channel platform ini belum diisi.",
                _ => "Belum ada chat.",
            };
            let area = kotak(ISI_X, TINGGI_TAB, t.lebar - ISI_X, t.tinggi);
            self.tulis_teks(teks, &self.format_tengah, area, PUTIH_KERTAS);
        }
        if *t.gulir > 0.0 {
            let area = kotak(0.0, t.tinggi - TINGGI_KE_BAWAH, t.lebar, t.tinggi);
            self.isi_kotak(area, 0.0, 0x30302D, 1.0);
            self.tulis_teks("Kembali ke chat terbaru", &self.format_tengah, area, PUTIH_KERTAS);
        }
        unsafe { self.konteks.PopAxisAlignedClip() };

        let lebar_tab = t.lebar / DAFTAR_TAB.len() as f32;
        for (i, (tab, nama)) in DAFTAR_TAB.into_iter().enumerate() {
            let kiri = i as f32 * lebar_tab;
            let area = kotak(kiri, 0.0, kiri + lebar_tab, TINGGI_TAB);
            let aktif = tab == t.tab;
            self.isi_kotak(area, 0.0, if aktif { KUNING } else { 0x30302D }, 1.0);
            self.tulis_teks(nama, &self.format_tengah, area, if aktif { HITAM } else { PUTIH_KERTAS });
            // Garis status di bawah tab: hijau, jingga, atau merah.
            if let Some((_, status)) = t.status.iter().find(|(p, _)| Some(*p) == tab) {
                let (rgb, _) = tampilan_status(status);
                self.isi_kotak(kotak(kiri, TINGGI_TAB - 3.0, kiri + lebar_tab, TINGGI_TAB), 0.0, rgb, 1.0);
            }
        }
        hasil
    }

    fn gambar_isi(&mut self, t: &mut Tampilan, sekarang: Instant) -> Result<()> {
        let s = t.setelan;
        let mut batas_atas = TEPI;
        if t.geser {
            batas_atas = self.gambar_bilah(s, t.status)?;
        }
        let lebar_teks = s.lebar - (TEPI + ISI_X) * 2.0;
        let panel = s.gaya == Gaya::Panel;
        let jarak = if panel { 0.0 } else { JARAK };

        // Hitung dulu dari pesan terbaru di bawah, supaya latar panel pas dengan isinya.
        let mut bawah = s.tinggi - TEPI - if panel { ISI_Y } else { 0.0 };
        let mut baris = Vec::new();
        for entri in t.daftar.dari_terbaru() {
            if !s.terlihat(entri.pesan.platform) {
                continue;
            }
            let umur = if t.geser { Umur::Baru } else { entri.umur(sekarang, t.hilang) };
            if umur == Umur::Habis {
                continue;
            }
            if entri.tata.is_none() {
                entri.tata = Some(self.tata_pesan(&entri.pesan, lebar_teks)?);
            }
            let Some(tata) = &entri.tata else { continue };
            let atas = bawah - tata.tinggi - ISI_Y * 2.0;
            if atas < batas_atas {
                break;
            }
            baris.push((&entri.pesan, tata, atas, if umur == Umur::Pudar { 0.45 } else { 1.0 }));
            bawah = atas - jarak;
        }

        if panel && let Some((_, _, teratas, _)) = baris.last() {
            let latar = kotak(TEPI, teratas - ISI_Y, s.lebar - TEPI, s.tinggi - TEPI);
            self.isi_kotak(latar, 6.0, HITAM, s.gelap);
        }
        for (pesan, tata, atas, alfa) in baris.iter().copied() {
            let biasa = pesan.jenis == Jenis::Chat;
            let kanan = if panel && !biasa { s.lebar - TEPI - ISI_X + 4.0 } else { TEPI + ISI_X * 2.0 + tata.lebar };
            let latar = kotak(TEPI, atas, kanan.min(s.lebar - TEPI), atas + tata.tinggi + ISI_Y * 2.0);
            if !biasa {
                let latar = if panel { D2D_RECT_F { left: TEPI + ISI_X - 4.0, ..latar } } else { latar };
                self.isi_kotak(latar, 8.0, KUNING, alfa);
            } else if !panel {
                self.isi_kotak(latar, 8.0, HITAM, s.gelap * alfa);
            }
            if pesan.sorot {
                let tepi = kotak(latar.left + 1.0, latar.top + 1.0, latar.right - 1.0, latar.bottom - 1.0);
                self.bingkai(tepi, 7.0, alfa);
            }
            self.gambar_teks(
                pesan.platform,
                tata,
                TEPI + ISI_X,
                atas + ISI_Y,
                if biasa { PUTIH_KERTAS } else { HITAM },
                alfa,
            )?;
        }
        if t.geser && baris.is_empty() {
            let petunjuk = if t.status.is_empty() {
                "Belum ada channel. Klik kanan ikon Yapis di dekat jam, lalu Setelan."
            } else {
                "Chat akan muncul di sini."
            };
            let area = kotak(TEPI + ISI_X, batas_atas, s.lebar - TEPI - ISI_X, batas_atas + 48.0);
            self.isi_kotak(kotak(TEPI, area.top, s.lebar - TEPI, area.bottom), 8.0, HITAM, 0.85);
            self.tulis_teks(petunjuk, &self.format_tengah, area, PUTIH_KERTAS);
        }
        Ok(())
    }

    fn isi_kotak(&self, area: D2D_RECT_F, sudut: f32, rgb: u32, alfa: f32) {
        unsafe {
            self.kuas.SetColor(&warna(rgb, alfa));
            self.konteks
                .FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area, radiusX: sudut, radiusY: sudut }, &self.kuas);
        }
    }

    /// Garis kuning untuk pesan yang disorot.
    fn bingkai(&self, area: D2D_RECT_F, sudut: f32, alfa: f32) {
        unsafe {
            self.kuas.SetColor(&warna(KUNING, alfa));
            let bentuk = D2D1_ROUNDED_RECT { rect: area, radiusX: sudut, radiusY: sudut };
            self.konteks.DrawRoundedRectangle(&bentuk, &self.kuas, 2.0, None);
        }
    }

    fn tulis_teks(&self, teks: &str, format: &IDWriteTextFormat, area: D2D_RECT_F, rgb: u32) {
        let utf16: Vec<u16> = teks.encode_utf16().collect();
        unsafe {
            self.kuas.SetColor(&warna(rgb, 1.0));
            self.konteks.DrawText(
                &utf16,
                format,
                &area,
                &self.kuas,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn gambar_teks(&self, platform: Platform, tata: &Tata, x: f32, y: f32, rgb: u32, alfa: f32) -> Result<()> {
        unsafe {
            self.kuas.SetColor(&warna(rgb, alfa));
            self.kuas_nama.SetColor(&warna(tata.warna_nama, alfa));
            self.konteks.DrawTextLayout(
                Vector2 { x, y },
                &tata.teks,
                &self.kuas,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            let (mut ix, mut iy, mut letak) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
            tata.teks.HitTestTextPosition(0, false, &mut ix, &mut iy, &mut letak)?;
            let skala = self.huruf / 16.0;
            for e in &tata.emote {
                tata.teks.HitTestTextPosition(e.letak, false, &mut ix, &mut iy, &mut letak)?;
                let (kiri, atas) = (x + letak.left, y + letak.top + (letak.height - e.tinggi) / 2.0);
                let area = kotak(kiri, atas, kiri + e.lebar, atas + e.tinggi);
                self.konteks.DrawBitmap(&e.gambar, Some(&area), alfa, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
            tata.teks.HitTestTextPosition(0, false, &mut ix, &mut iy, &mut letak)?;
            self.gambar_ikon(
                platform,
                x + letak.left,
                y + letak.top + (letak.height - IKON.1 * skala) / 2.0,
                skala,
                alfa,
            );
            Ok(())
        }
    }

    fn gambar_ikon(&self, platform: Platform, x: f32, y: f32, skala: f32, alfa: f32) {
        use windows_numerics::Matrix3x2;
        let (latar, depan) = match platform {
            Platform::YouTube => (0xE0202B, 0xFFFFFF),
            Platform::Twitch => (0x7A3BE0, 0xFFFFFF),
            Platform::Kick => (0x53FC18, HITAM),
            Platform::TikTok => (0x25F4EE, HITAM),
        };
        let garis = |x1, y1, x2, y2| unsafe {
            self.konteks.DrawLine(Vector2 { x: x1, y: y1 }, Vector2 { x: x2, y: y2 }, &self.kuas, 2.0, None);
        };
        unsafe {
            self.konteks.SetTransform(&Matrix3x2 { m11: skala, m12: 0.0, m21: 0.0, m22: skala, m31: x, m32: y });
            self.isi_kotak(kotak(0.0, 0.0, IKON.0, IKON.1), 4.0, latar, alfa);
            self.kuas.SetColor(&warna(depan, alfa));
            match platform {
                Platform::YouTube => self.konteks.FillGeometry(&self.segitiga, &self.kuas, None),
                Platform::Twitch => {
                    garis(7.5, 4.5, 7.5, 9.5);
                    garis(12.5, 4.5, 12.5, 9.5);
                }
                Platform::Kick => {
                    garis(7.0, 3.5, 7.0, 11.5);
                    garis(13.0, 3.5, 8.0, 7.5);
                    garis(8.0, 7.5, 13.0, 11.5);
                }
                // Not balok sederhana.
                Platform::TikTok => {
                    garis(11.0, 3.0, 11.0, 10.5);
                    garis(11.0, 3.5, 14.5, 6.0);
                    let kepala = Vector2 { x: 9.0, y: 10.5 };
                    self.konteks.FillEllipse(&D2D1_ELLIPSE { point: kepala, radiusX: 2.8, radiusY: 2.2 }, &self.kuas);
                }
            }
            self.konteks.SetTransform(&Matrix3x2::identity());
        }
    }

    /// Bilah alat, status, dan tepi mode geser. Mengembalikan batas atas untuk chat.
    fn gambar_bilah(&self, s: &Setelan, status: &[(Platform, Status)]) -> Result<f32> {
        let b = Bilah::untuk(s.lebar);
        self.isi_kotak(kotak(TEPI, TEPI, s.lebar - TEPI, TEPI + BILAH), 6.0, HITAM, 1.0);
        let tengah = TEPI + BILAH / 2.0;
        unsafe {
            self.kuas.SetColor(&warna(PUTIH_KERTAS, 0.8));
            for (kolom, baris) in (0..2).flat_map(|k| (0..3).map(move |b| (k as f32, b as f32))) {
                let titik = Vector2 { x: TEPI + 12.0 + kolom * 6.0, y: tengah - 6.0 + baris * 6.0 };
                self.konteks.FillEllipse(&D2D1_ELLIPSE { point: titik, radiusX: 1.6, radiusY: 1.6 }, &self.kuas);
            }
        }
        self.tulis_teks("Chat", &self.format_tengah, kotak(28.0, b.kunci.top, 72.0, b.kunci.bottom), PUTIH_KERTAS);

        let posisi = b.slider.left + (b.slider.right - b.slider.left) * s.gelap;
        self.isi_kotak(kotak(b.slider.left, tengah - 2.5, b.slider.right, tengah + 2.5), 2.5, 0x5C5C56, 1.0);
        self.isi_kotak(kotak(b.slider.left, tengah - 2.5, posisi, tengah + 2.5), 2.5, KUNING, 1.0);
        self.isi_kotak(kotak(posisi - 7.0, tengah - 7.0, posisi + 7.0, tengah + 7.0), 7.0, KUNING, 1.0);
        self.tulis_teks(&format!("{:.0}%", s.gelap * 100.0), &self.format_tengah, b.persen, PUTIH_KERTAS);
        self.isi_kotak(b.kunci, 4.0, KUNING, 1.0);
        self.tulis_teks("Kunci", &self.format_tengah, b.kunci, HITAM);
        self.isi_kotak(b.sembunyi, 4.0, 0x30302D, 1.0);
        self.tulis_teks("✕", &self.format_tengah, b.sembunyi, PUTIH_KERTAS);

        let mut atas = TEPI + BILAH + JARAK;
        for (platform, keadaan) in status {
            let (rgb, teks) = tampilan_status(keadaan);
            self.isi_kotak(kotak(TEPI, atas, s.lebar - TEPI, atas + 22.0), 4.0, HITAM, 0.85);
            self.isi_kotak(kotak(TEPI + 10.0, atas + 6.0, TEPI + 20.0, atas + 16.0), 5.0, rgb, 1.0);
            let area = kotak(TEPI + 27.0, atas + 1.0, s.lebar - TEPI - 6.0, atas + 21.0);
            self.tulis_teks(&format!("{platform:?}: {teks}"), &self.format_kecil, area, PUTIH_KERTAS);
            atas += 24.0;
        }

        unsafe {
            self.kuas.SetColor(&warna(KUNING, 1.0));
            self.konteks.DrawRectangle(&kotak(1.0, 1.0, s.lebar - 1.0, s.tinggi - 1.0), &self.kuas, 2.0, &self.putus);
            self.konteks.FillRectangle(&kotak(s.lebar - 14.0, s.tinggi - 14.0, s.lebar, s.tinggi), &self.kuas);
        }
        Ok(atas + JARAK)
    }
}

/// Ukuran jendela dalam piksel layar.
pub fn piksel(setelan: &Setelan, skala: f32) -> (u32, u32) {
    ((setelan.lebar * skala).round() as u32, (setelan.tinggi * skala).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zona_jendela_chat() {
        assert_eq!(zona_riwayat(5.0, 5.0, 400.0, 600.0, 0.0), ZonaRiwayat::Tab(None));
        assert_eq!(zona_riwayat(399.9, 5.0, 400.0, 600.0, 0.0), ZonaRiwayat::Tab(Some(Platform::TikTok)));
        assert_eq!(zona_riwayat(500.0, 5.0, 400.0, 600.0, 0.0), ZonaRiwayat::Tab(Some(Platform::TikTok)));
        assert_eq!(zona_riwayat(5.0, 595.0, 400.0, 600.0, 0.0), ZonaRiwayat::Isi);
        assert_eq!(zona_riwayat(5.0, 595.0, 400.0, 600.0, 9.0), ZonaRiwayat::KeBawah);
    }

    #[test]
    fn zona_bilah_di_semua_lebar() {
        for lebar in [280.0, 340.0, 900.0] {
            let s = Setelan { lebar, ..Default::default() };
            let b = Bilah::untuk(lebar);
            let tengah = |k: &D2D_RECT_F| ((k.left + k.right) / 2.0, (k.top + k.bottom) / 2.0);
            assert!(b.slider.right - b.slider.left > 30.0);
            for (k, harap) in [(&b.slider, Zona::Gelap), (&b.kunci, Zona::Kunci), (&b.sembunyi, Zona::Sembunyi)] {
                let (x, y) = tengah(k);
                assert_eq!(zona(x, y, &s), harap);
            }
            assert_eq!(zona(lebar - 5.0, s.tinggi - 5.0, &s), Zona::Ukuran);
            assert_eq!(zona(15.0, 20.0, &s), Zona::Pindah);
            assert_eq!(gelap_dari_x(-100.0, lebar), 0.0);
            assert_eq!(gelap_dari_x(9999.0, lebar), 1.0);
        }
    }
}
