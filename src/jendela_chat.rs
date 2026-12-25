//! Jendela chat terpisah dengan tab per platform, untuk layar kedua atau baca ulang.
//! Riwayat hanya ada di RAM selama jendela ini terbuka. Saat ditutup, semuanya dilepas.

use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use yapis_overlay::daftar::Daftar;
use yapis_overlay::kanvas::{DAFTAR_TAB, Kanvas, TampilanRiwayat, Tata, ZonaRiwayat, zona_riwayat};
use yapis_overlay::pesan::{Gambar, Hapus, Pesan, Platform, Status};
use yapis_overlay::saring::Saring;
use yapis_overlay::setelan::Setelan;

use crate::jendela;

const KELAS: PCWSTR = w!("YapisChat");
const TIMER_GAMBAR: usize = 1;
const TIMER_TEREKAM: usize = 2;
const JARAK_GAMBAR: Duration = Duration::from_millis(100);
const MAKSIMAL: usize = 500;
const LEBAR_MINIMAL: i32 = 340;
const TINGGI_MINIMAL: i32 = 240;

pub struct Chat {
    hwnd: HWND,
    isi: HWND,
    kanvas: Option<Kanvas>,
    minta_emote: Sender<String>,
    daftar: Daftar<Tata>,
    tab: Option<Platform>,
    /// Jarak dari pesan terbaru. 0 berarti mengikuti chat.
    gulir: f32,
    nomor_terlihat: u64,
    ukuran: Setelan,
    skala: f32,
    terakhir: Option<Instant>,
    antre: bool,
}

impl Chat {
    /// `awal` adalah pesan yang masih ada di overlay, supaya jendela tidak mulai kosong.
    pub fn buka(setelan: &Setelan, minta_emote: Sender<String>, awal: Vec<Pesan>, aktifkan: bool) -> Result<Self> {
        unsafe {
            let modul = GetModuleHandleW(None)?;
            let ikon = LoadIconW(Some(modul.into()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default();
            // Gagal kalau kelasnya sudah ada dari pembukaan sebelumnya, dan itu tidak apa-apa.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proses),
                hInstance: modul.into(),
                lpszClassName: KELAS,
                hIcon: ikon,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            });
            let k = jendela::kotak_di_layar(setelan.chat);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                KELAS,
                w!("Chat - Yapis Overlay"),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                k.x,
                k.y,
                k.lebar,
                k.tinggi,
                None,
                None,
                Some(modul.into()),
                None,
            )?;
            // Sama seperti overlay: hanya streamer yang melihat.
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            if jendela::BOLEH_TEREKAM.load(Ordering::Relaxed) {
                // Dibuka seperti aslinya dulu, baru dilepas supaya tes bisa memotretnya.
                SetTimer(Some(hwnd), TIMER_TEREKAM, 2000, None);
            }
            // Chat digambar di jendela anak tanpa bingkai. Kalau langsung di jendela ini, Windows bisa salah
            // menghitung bingkainya saat disembunyikan dari rekaman, dan isinya naik menutupi bilah judul.
            // Anak ini nonaktif supaya klik diteruskan ke jendela induk.
            let isi = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                None,
                WS_CHILD | WS_VISIBLE | WS_DISABLED,
                0,
                0,
                1,
                1,
                Some(hwnd),
                None,
                Some(modul.into()),
                None,
            )?;
            let gelap = BOOL::from(true);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const gelap).cast(), 4);

            let mut chat = Self {
                hwnd,
                isi,
                kanvas: None,
                minta_emote,
                daftar: Daftar::baru(MAKSIMAL),
                tab: None,
                gulir: 0.0,
                nomor_terlihat: 0,
                ukuran: setelan.clone(),
                skala: GetDpiForWindow(hwnd) as f32 / 96.0,
                terakhir: None,
                antre: false,
            };
            for pesan in awal {
                chat.daftar.tambah(pesan, Instant::now());
            }
            chat.baca_ukuran();
            chat.buat_kanvas();
            let _ = ShowWindow(hwnd, if aktifkan { SW_SHOWNORMAL } else { SW_SHOWNOACTIVATE });
            Ok(chat)
        }
    }

    pub fn terima(&mut self, pesan: Pesan) {
        if self.daftar.tambah(pesan, Instant::now()) {
            self.minta_gambar();
        }
    }

    pub fn hapus(&mut self, platform: Platform, hapus: &Hapus) {
        if self.daftar.hapus(platform, hapus) {
            self.minta_gambar();
        }
    }

    pub fn saring(&mut self, saring: &Saring) {
        self.daftar.saring(saring);
        self.minta_gambar();
    }

    pub fn terima_emote(&mut self, url: &str, gambar: Option<Gambar>) {
        if let Some(kanvas) = &mut self.kanvas {
            let ada = gambar.is_some();
            kanvas.terima_emote(url, gambar);
            self.daftar.lupakan_tata_emote(url);
            if ada {
                self.minta_gambar();
            }
        }
    }

    pub fn terapkan_huruf(&mut self, huruf: f32) {
        if self.ukuran.huruf != huruf {
            self.ukuran.huruf = huruf;
            self.minta_gambar();
        }
    }

    pub fn minta_gambar(&mut self) {
        if self.antre {
            return;
        }
        match self.terakhir.map(|t| t.elapsed()) {
            Some(lewat) if lewat < JARAK_GAMBAR => {
                self.antre = true;
                let sisa = (JARAK_GAMBAR - lewat).as_millis() as u32;
                unsafe { SetTimer(Some(self.hwnd), TIMER_GAMBAR, sisa.max(10), None) };
            }
            // Status dibaca dari aplikasi, jadi menggambar selalu lewat pesan.
            _ => {
                self.antre = true;
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_TIMER, WPARAM(TIMER_GAMBAR), LPARAM(0)) };
            }
        }
    }

    pub fn gambar(&mut self, status: &[(Platform, Status)]) {
        self.antre = false;
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            return;
        }
        let mut tampilan = TampilanRiwayat {
            lebar: self.ukuran.lebar,
            tinggi: self.ukuran.tinggi,
            huruf: self.ukuran.huruf,
            daftar: &mut self.daftar,
            tab: self.tab,
            gulir: &mut self.gulir,
            nomor_terlihat: &mut self.nomor_terlihat,
            status,
        };
        if !self.kanvas.as_mut().is_some_and(|k| k.gambar_riwayat(&mut tampilan).is_ok()) {
            self.buat_kanvas();
            self.antre = true;
            unsafe { SetTimer(Some(self.hwnd), TIMER_GAMBAR, 1000, None) };
        }
        self.terakhir = Some(Instant::now());
    }

    fn buat_kanvas(&mut self) {
        self.daftar.lupakan_tata();
        self.kanvas = None;
        self.kanvas = Kanvas::baru(self.isi, self.skala, &self.ukuran, self.minta_emote.clone()).ok();
    }

    fn baca_ukuran(&mut self) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
            let _ = SetWindowPos(self.isi, None, 0, 0, r.right, r.bottom, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.ukuran.lebar = (r.right as f32 / self.skala).max(1.0);
        self.ukuran.tinggi = (r.bottom as f32 / self.skala).max(1.0);
    }

    fn ukuran_berubah(&mut self) {
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            return;
        }
        let lama = (self.ukuran.lebar, self.skala);
        self.skala = unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0;
        self.baca_ukuran();
        if lama != (self.ukuran.lebar, self.skala) {
            self.daftar.lupakan_tata();
        }
        if let Some(kanvas) = &mut self.kanvas
            && kanvas.ubah_ukuran(self.skala, &self.ukuran).is_err()
        {
            self.buat_kanvas();
        }
    }

    /// Letak jendela untuk disimpan. Saat dikecilkan atau dibesarkan penuh, dipakai letak normalnya.
    pub fn letak(&self) -> Option<yapis_overlay::setelan::Kotak> {
        let mut w = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        unsafe { GetWindowPlacement(self.hwnd, &mut w) }.ok()?;
        let r = w.rcNormalPosition;
        Some(yapis_overlay::setelan::Kotak { x: r.left, y: r.top, lebar: r.right - r.left, tinggi: r.bottom - r.top })
    }

    fn klik(&mut self, l: LPARAM) {
        let (x, y) = (f32::from(l.0 as i16) / self.skala, f32::from((l.0 >> 16) as i16) / self.skala);
        match zona_riwayat(x, y, self.ukuran.lebar, self.ukuran.tinggi, self.gulir) {
            ZonaRiwayat::Tab(tab) => self.pilih_tab(tab),
            ZonaRiwayat::KeBawah => self.gulir = 0.0,
            ZonaRiwayat::Isi => return,
        }
        self.minta_gambar();
    }

    fn pilih_tab(&mut self, tab: Option<Platform>) {
        self.tab = tab;
        self.gulir = 0.0;
    }

    fn tombol(&mut self, tombol: VIRTUAL_KEY) {
        let halaman = (self.ukuran.tinggi - 80.0).max(40.0);
        let kini = DAFTAR_TAB.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        match tombol {
            VK_UP => self.gulir += 40.0,
            VK_DOWN => self.gulir -= 40.0,
            VK_PRIOR => self.gulir += halaman,
            VK_NEXT => self.gulir -= halaman,
            VK_HOME => self.gulir = f32::MAX / 4.0,
            VK_END => self.gulir = 0.0,
            VK_LEFT => self.pilih_tab(DAFTAR_TAB[(kini + DAFTAR_TAB.len() - 1) % DAFTAR_TAB.len()].0),
            VK_RIGHT | VK_TAB => self.pilih_tab(DAFTAR_TAB[(kini + 1) % DAFTAR_TAB.len()].0),
            _ => return,
        }
        self.gulir = self.gulir.max(0.0);
        self.minta_gambar();
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        // Kanvas menempel di jendela, jadi dilepas lebih dulu.
        self.kanvas = None;
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

fn dengan_chat(kerja: impl FnOnce(&mut Chat)) {
    jendela::dengan_app(|app| app.chat.as_mut().map(kerja));
}

extern "system" fn proses(hwnd: HWND, pesan: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match pesan {
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER if w.0 == TIMER_TEREKAM => unsafe {
            let _ = KillTimer(Some(hwnd), w.0);
            let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        },
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), w.0) };
            jendela::dengan_app(|app| {
                if let Some(chat) = &mut app.chat {
                    chat.gambar(&app.status);
                }
            });
        }
        WM_SIZE => {
            jendela::dengan_app(|app| {
                if let Some(chat) = &mut app.chat {
                    chat.ukuran_berubah();
                    chat.gambar(&app.status);
                }
            });
        }
        WM_DPICHANGED => unsafe {
            // Windows menjamin l menunjuk ke RECT ukuran yang disarankan. WM_SIZE menyusul.
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
        },
        WM_GETMINMAXINFO => unsafe {
            // Windows menjamin l menunjuk ke MINMAXINFO selama pesan ini.
            let skala = GetDpiForWindow(hwnd) as f32 / 96.0;
            let batas = &mut *(l.0 as *mut MINMAXINFO);
            batas.ptMinTrackSize.x = (LEBAR_MINIMAL as f32 * skala) as i32;
            batas.ptMinTrackSize.y = (TINGGI_MINIMAL as f32 * skala) as i32;
        },
        WM_LBUTTONDOWN => dengan_chat(|c| c.klik(l)),
        WM_KEYDOWN => dengan_chat(|c| c.tombol(VIRTUAL_KEY(w.0 as u16))),
        WM_MOUSEWHEEL => dengan_chat(|c| {
            c.gulir = (c.gulir + f32::from((w.0 >> 16) as i16) / 120.0 * 60.0).max(0.0);
            c.minta_gambar();
        }),
        WM_EXITSIZEMOVE => {
            jendela::dengan_app(|app| app.simpan());
        }
        // Tombol X mematikan mode ini, sama seperti dari setelan.
        WM_CLOSE => {
            jendela::dengan_app(|app| app.atur_chat(false));
        }
        _ => return unsafe { DefWindowProcW(hwnd, pesan, w, l) },
    }
    LRESULT(0)
}
