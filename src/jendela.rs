//! Jendela overlay: selalu di atas, tembus klik, dan tidak terlihat oleh OBS.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use yapis_overlay::daftar::Daftar;
use yapis_overlay::emote;
use yapis_overlay::kanvas::{Kanvas, Tampilan, Tata, Zona, gelap_dari_x, piksel, zona};
use yapis_overlay::konektor::{self, Bangunkan, Kendali};
use yapis_overlay::kunci;
use yapis_overlay::pesan::{Jenis, Kejadian, Pesan, Platform, Potongan, Status};
use yapis_overlay::saring::Saring;
use yapis_overlay::setelan::{Kotak, LEBAR_MINIMAL, Setelan, Suara, TINGGI_MINIMAL};

use crate::jendela_chat::Chat;
use crate::jendela_setelan;
use crate::suara::Pembunyi;
use crate::tray::{self, PESAN_TRAY, Perintah, Tray};

const KELAS: PCWSTR = w!("YapisOverlay");
const PESAN_KEJADIAN: u32 = WM_APP + 1;
const PESAN_TAMPILKAN: u32 = WM_APP + 3;
const PESAN_SKALA: u32 = WM_APP + 4;
const PESAN_SETELAN: u32 = WM_APP + 5;
const TIMER_GAMBAR: usize = 1;
const TIMER_UMUR: usize = 2;
const TIMER_KELUAR: usize = 3;
const HOTKEY_TAMPIL: i32 = 1;
const HOTKEY_GESER: i32 = 2;
/// Paling sering 10 gambar per detik.
const JARAK_GAMBAR: Duration = Duration::from_millis(100);

/// Hanya untuk tes: jendela boleh terlihat di tangkapan layar.
pub static BOLEH_TEREKAM: AtomicBool = AtomicBool::new(false);

struct Tarik {
    zona: Zona,
    kursor: POINT,
    awal: Setelan,
}

pub struct App {
    hwnd: HWND,
    /// Kosong hanya kalau pembuatan ulang gagal dan sedang menunggu dicoba lagi.
    kanvas: Option<Kanvas>,
    tray: Tray,
    setelan: Setelan,
    jalur: PathBuf,
    daftar: Daftar<Tata>,
    saring: Saring,
    pembunyi: Pembunyi,
    pub status: Vec<(Platform, Status)>,
    pub chat: Option<Chat>,
    sambungan: Vec<(Platform, Kendali)>,
    kirim: Sender<Kejadian>,
    bangunkan: Bangunkan,
    minta_emote: Sender<String>,
    terima: Receiver<Kejadian>,
    ada_kejadian: Arc<AtomicBool>,
    geser: bool,
    tampil: bool,
    skala: f32,
    tarik: Option<Tarik>,
    terakhir: Option<Instant>,
    antre_gambar: bool,
    nomor_contoh: u32,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static TASKBAR_BARU: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
}

/// Menjalankan `kerja` kalau data aplikasi sedang tidak dipakai. Windows kadang mengirim
/// pesan baru di tengah pesan lain; dalam keadaan itu pesannya dilewati, bukan panik.
pub fn dengan_app<T>(kerja: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(kerja))
}

/// Setelan dan status sekarang, untuk jendela setelan.
pub fn salinan() -> Option<(Setelan, Vec<(Platform, Status)>)> {
    dengan_app(|app| (app.setelan.clone(), app.status.clone()))
}

/// Mengubah setelan, menerapkannya, lalu menyimpan ke file.
pub fn ubah_setelan(sambung_ulang: bool, ubah: impl FnOnce(&mut Setelan)) -> std::result::Result<(), String> {
    dengan_app(|app| {
        let mut baru = app.setelan.clone();
        ubah(&mut baru);
        app.terapkan_setelan(baru.rapikan(), sambung_ulang)
    })
    .unwrap_or_else(|| Err("App sedang sibuk. Coba lagi.".into()))
}

pub fn perintah(perintah: Perintah) {
    dengan_app(|app| app.jalankan_perintah(perintah));
}

pub fn beri_tahu(teks: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(teks), w!("Yapis Overlay"), MB_OK | MB_ICONWARNING);
    }
}

/// Pilihan untuk mengetes. Tidak dibutuhkan pengguna biasa.
struct Uji {
    boleh_terekam: bool,
    /// Pesan buatan per detik.
    beban: Option<u32>,
    contoh: bool,
    geser: bool,
    keluar_setelah: Option<u32>,
    setelan: Option<PathBuf>,
}

impl Uji {
    fn dari_argumen() -> Self {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let ada = |nama: &str| a.iter().any(|x| x == nama);
        let nilai = |nama: &str| a.iter().position(|x| x == nama).and_then(|i| a.get(i + 1)).cloned();
        Self {
            boleh_terekam: ada("--boleh-terekam"),
            beban: nilai("--beban").and_then(|n| n.parse().ok()),
            contoh: ada("--contoh"),
            geser: ada("--geser"),
            keluar_setelah: nilai("--keluar-setelah").and_then(|d| d.parse().ok()),
            setelan: nilai("--setelan").map(PathBuf::from),
        }
    }
}

pub fn jalankan() -> Result<()> {
    let uji = Uji::dari_argumen();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _kunci = CreateMutexW(None, false, w!("Local\\YapisOverlaySatu"))?;
        // Dengan file setelan sendiri (untuk tes), boleh jalan berdampingan.
        if GetLastError() == ERROR_ALREADY_EXISTS && uji.setelan.is_none() {
            // Sudah jalan: munculkan yang lama saja.
            if let Ok(lama) = FindWindowW(KELAS, None) {
                let _ = PostMessageW(Some(lama), PESAN_TAMPILKAN, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }

        if uji.setelan.is_some() {
            kunci::pakai_tempat_uji();
        }
        let jalur = uji.setelan.clone().unwrap_or_else(Setelan::jalur_bawaan);
        let baru = !jalur.exists();
        if !baru && Setelan::baca(&jalur).is_err() {
            beri_tahu("File setelan salah tulis, jadi dipakai setelan awal. Isi lama ada di setelan.rusak.json.");
        }
        let mut setelan = Setelan::muat(&jalur);
        if !baru && Setelan::baca(&jalur).is_err() {
            let _ = setelan.simpan(&jalur);
        }
        if baru && let Err(salah) = setelan.simpan(&jalur) {
            beri_tahu(&format!("Setelan tidak bisa disimpan: {salah}"));
        }

        let modul = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proses),
            hInstance: modul.into(),
            lpszClassName: KELAS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            gaya_jendela(false),
            KELAS,
            w!("Yapis Overlay"),
            WS_POPUP,
            setelan.x,
            setelan.y,
            100,
            100,
            None,
            None,
            Some(modul.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        BOLEH_TEREKAM.store(uji.boleh_terekam, Ordering::Relaxed);
        let tersembunyi = uji.boleh_terekam || SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();

        let skala = GetDpiForWindow(hwnd) as f32 / 96.0;
        masuk_layar(&mut setelan, skala);
        let (lebar, tinggi) = piksel(&setelan, skala);
        SetWindowPos(hwnd, None, setelan.x, setelan.y, lebar as i32, tinggi as i32, SWP_NOACTIVATE | SWP_NOZORDER)?;

        let (kirim, terima) = channel();
        let ada_kejadian = Arc::new(AtomicBool::new(false));
        let alamat = hwnd.0 as isize;
        let tanda = ada_kejadian.clone();
        let bangunkan: Bangunkan = Arc::new(move || {
            // Satu pesan cukup sampai jendela sempat membacanya.
            if !tanda.swap(true, Ordering::AcqRel) {
                let _ = PostMessageW(Some(HWND(alamat as *mut _)), PESAN_KEJADIAN, WPARAM(0), LPARAM(0));
            }
        });
        let minta_emote = emote::mulai(kirim.clone(), bangunkan.clone());
        let app = App {
            hwnd,
            kanvas: Some(Kanvas::baru(hwnd, skala, &setelan, minta_emote.clone())?),
            tray: Tray::baru(hwnd)?,
            daftar: Daftar::default(),
            status: Vec::new(),
            chat: None,
            sambungan: Vec::new(),
            kirim: kirim.clone(),
            bangunkan: bangunkan.clone(),
            minta_emote,
            terima,
            ada_kejadian,
            geser: false,
            tampil: true,
            skala,
            tarik: None,
            terakhir: None,
            antre_gambar: false,
            nomor_contoh: 0,
            saring: Saring::dari(&setelan),
            pembunyi: Pembunyi::default(),
            setelan,
            jalur,
        };
        APP.set(Some(app));

        dengan_app(|app| {
            for platform in Platform::SEMUA {
                app.sambungkan(platform);
            }
            let hotkey = app.pasang_hotkey();
            if !tersembunyi {
                app.tray.kabari("Overlay ini bisa terlihat di OBS. Windows di PC ini belum mendukung sembunyi.");
            } else if let Err(salah) = hotkey {
                app.tray.kabari(&salah);
            }
            if app.setelan.chat_aktif {
                app.buka_chat(false);
            }
            if uji.contoh {
                app.pesan_contoh();
            }
            if uji.geser {
                app.atur_geser(true);
            }
            app.gambar();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        });
        if dengan_app(|app| app.status.is_empty()) == Some(true) {
            jendela_setelan::buka()?;
        }
        if let Some(per_detik) = uji.beban {
            dengan_app(|app| {
                app.buat_ulang_kanvas();
                app.gambar();
            });
            beri_beban(per_detik.max(1), kirim.clone(), bangunkan.clone());
        }
        if let Some(detik) = uji.keluar_setelah {
            SetTimer(Some(hwnd), TIMER_KELUAR, detik * 1000, None);
        }
        // Game yang baru dibuka bisa menutup overlay, jadi naikkan lagi tiap jendela aktif berganti.
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(jendela_aktif_berganti),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if !jendela_setelan::pesan_dialog(&msg) {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        APP.take();
    }
    Ok(())
}

fn beri_beban(per_detik: u32, kirim: Sender<Kejadian>, bangunkan: Bangunkan) {
    std::thread::spawn(move || {
        for nomor in 0u64.. {
            let pesan = Pesan {
                platform: Platform::SEMUA[nomor as usize % 4],
                id: format!("beban-{nomor}"),
                pengirim: String::new(),
                nama: format!("penonton_{}", nomor % 40),
                warna: None,
                isi: vec![Potongan::Teks(format!("pesan uji nomor {nomor} dengan panjang seperti chat biasa"))],
                jenis: Jenis::Chat,
                jumlah: None,
                sorot: false,
            };
            if kirim.send(Kejadian::Pesan(pesan)).is_err() {
                return;
            }
            bangunkan();
            std::thread::sleep(Duration::from_secs(1) / per_detik);
        }
    });
}

fn gaya_jendela(geser: bool) -> WINDOW_EX_STYLE {
    let dasar = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP;
    if geser { dasar } else { dasar | WS_EX_TRANSPARENT }
}

/// Memastikan overlay tidak hilang di luar layar, misalnya setelah monitor dilepas.
fn masuk_layar(s: &mut Setelan, skala: f32) {
    let (lebar, tinggi) = piksel(s, skala);
    let area = RECT { left: s.x, top: s.y, right: s.x + lebar as i32, bottom: s.y + tinggi as i32 };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        if !GetMonitorInfoW(MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return;
        }
    }
    let m = info.rcMonitor;
    s.lebar = s.lebar.min((m.right - m.left) as f32 / skala).max(LEBAR_MINIMAL);
    s.tinggi = s.tinggi.min((m.bottom - m.top) as f32 / skala).max(TINGGI_MINIMAL);
    let (lebar, tinggi) = piksel(s, skala);
    s.x = s.x.min(m.right - lebar as i32).max(m.left);
    s.y = s.y.min(m.bottom - tinggi as i32).max(m.top);
}

/// Menggeser kotak supaya seluruhnya ada di layar terdekat.
pub fn kotak_di_layar(mut k: Kotak) -> Kotak {
    let area = RECT {
        left: k.x,
        top: k.y,
        right: k.x.saturating_add(k.lebar.max(1)),
        bottom: k.y.saturating_add(k.tinggi.max(1)),
    };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST), &mut info) }.as_bool() {
        let m = info.rcWork;
        k.lebar = k.lebar.clamp(200, (m.right - m.left).max(200));
        k.tinggi = k.tinggi.clamp(200, (m.bottom - m.top).max(200));
        k.x = k.x.min(m.right - k.lebar).max(m.left);
        k.y = k.y.min(m.bottom - k.tinggi).max(m.top);
    }
    k
}

fn kursor() -> POINT {
    let mut titik = POINT::default();
    let _ = unsafe { GetCursorPos(&mut titik) };
    titik
}

impl App {
    fn hilang(&self) -> Option<Duration> {
        (self.setelan.hilang_detik > 0).then(|| Duration::from_secs(self.setelan.hilang_detik.into()))
    }

    /// Memutus sambungan lama platform ini, lalu menyambung kalau channelnya diisi.
    fn sambungkan(&mut self, platform: Platform) {
        self.sambungan.retain(|(p, _)| *p != platform);
        self.status.retain(|(p, _)| *p != platform);
        let nama = self.setelan.channel(platform).trim().to_owned();
        if nama.is_empty() {
            return;
        }
        self.status.push((platform, Status::Menyambung));
        self.status.sort_by_key(|(p, _)| *p as u8);
        let kendali = konektor::mulai(platform, nama, self.kirim.clone(), self.bangunkan.clone());
        self.sambungan.push((platform, kendali));
    }

    fn pasang_hotkey(&self) -> std::result::Result<(), String> {
        let mut gagal = Vec::new();
        for (id, huruf) in [(HOTKEY_TAMPIL, self.setelan.tombol_tampil), (HOTKEY_GESER, self.setelan.tombol_geser)] {
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), id);
                let ctrl_alt = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                if RegisterHotKey(Some(self.hwnd), id, ctrl_alt, huruf as u32).is_err() {
                    gagal.push(format!("Ctrl+Alt+{huruf}"));
                }
            }
        }
        if gagal.is_empty() {
            return Ok(());
        }
        Err(format!("{} sudah dipakai app lain. Ganti hurufnya di Setelan.", gagal.join(" dan ")))
    }

    fn tambah_pesan(&mut self, mut pesan: Pesan, sekarang: Instant) -> bool {
        if !self.saring.terapkan(&mut pesan) {
            return false;
        }
        let berbunyi = match self.setelan.suara {
            Suara::Mati => false,
            Suara::Sorot => pesan.sorot || pesan.jenis != Jenis::Chat,
            Suara::Semua => true,
        } && self.setelan.terlihat(pesan.platform);
        if let Some(chat) = &mut self.chat {
            chat.terima(pesan.clone());
        }
        let baru = self.daftar.tambah(pesan, sekarang);
        if baru && berbunyi {
            self.pembunyi.bunyi();
        }
        baru
    }

    /// Menyalakan atau mematikan jendela chat terpisah. Saat mati, RAM-nya dilepas.
    pub fn atur_chat(&mut self, aktif: bool) {
        self.setelan.chat_aktif = aktif;
        if aktif {
            self.buka_chat(true);
        }
        self.simpan();
        if !aktif {
            self.chat = None;
        }
        jendela_setelan::segarkan_nanti();
    }

    fn buka_chat(&mut self, aktifkan: bool) {
        if self.chat.is_some() {
            return;
        }
        match Chat::buka(&self.setelan, self.minta_emote.clone(), self.daftar.semua_pesan(), aktifkan) {
            Ok(chat) => {
                self.chat = Some(chat);
                if let Some(chat) = &mut self.chat {
                    chat.gambar(&self.status);
                }
            }
            Err(salah) => {
                self.setelan.chat_aktif = false;
                self.tray.kabari(&format!("Jendela chat tidak bisa dibuka: {salah}"));
            }
        }
    }

    fn terapkan_setelan(&mut self, baru: Setelan, sambung_ulang: bool) -> std::result::Result<(), String> {
        let lama = std::mem::replace(&mut self.setelan, baru);
        for platform in Platform::SEMUA {
            let ganti = lama.channel(platform) != self.setelan.channel(platform);
            let putus = self.status.iter().any(|(p, s)| *p == platform && *s != Status::Tersambung);
            if ganti {
                self.daftar.buang_platform(platform);
            }
            if ganti || (sambung_ulang && putus) {
                self.sambungkan(platform);
            }
        }
        let saring = Saring::dari(&self.setelan);
        if saring != self.saring {
            self.daftar.saring(&saring);
            if let Some(chat) = &mut self.chat {
                chat.saring(&saring);
            }
            self.saring = saring;
        }
        let tombol = |s: &Setelan| (s.tombol_tampil, s.tombol_geser);
        let hotkey = if tombol(&lama) == tombol(&self.setelan) { Ok(()) } else { self.pasang_hotkey() };
        self.minta_gambar();
        if self.setelan.chat_aktif != self.chat.is_some() {
            self.atur_chat(self.setelan.chat_aktif);
        }
        if let Some(chat) = &mut self.chat {
            chat.terapkan_huruf(self.setelan.huruf);
            chat.minta_gambar();
        }
        self.setelan.simpan(&self.jalur).map_err(|salah| format!("Setelan tidak bisa disimpan: {salah}"))?;
        hotkey
    }

    fn ambil_kejadian(&mut self) {
        // Tanda dihapus sebelum membaca, supaya kejadian yang datang di sela-sela tidak terlewat.
        self.ada_kejadian.store(false, Ordering::Release);
        let sekarang = Instant::now();
        let mut berubah = false;
        while let Ok(kejadian) = self.terima.try_recv() {
            match kejadian {
                Kejadian::Pesan(pesan) => berubah |= self.tambah_pesan(pesan, sekarang),
                Kejadian::Hapus(platform, hapus) => {
                    berubah |= self.daftar.hapus(platform, &hapus);
                    if let Some(chat) = &mut self.chat {
                        chat.hapus(platform, &hapus);
                    }
                }
                Kejadian::Emote(url, gambar) => {
                    if let Some(chat) = &mut self.chat {
                        chat.terima_emote(&url, gambar.clone());
                    }
                    if let Some(kanvas) = &mut self.kanvas {
                        berubah |= gambar.is_some();
                        kanvas.terima_emote(&url, gambar);
                        self.daftar.lupakan_tata_emote(&url);
                    }
                }
                Kejadian::Status(platform, baru) => {
                    if let Some((_, lama)) = self.status.iter_mut().find(|(p, _)| *p == platform)
                        && *lama != baru
                    {
                        *lama = baru;
                        jendela_setelan::segarkan_nanti();
                        if let Some(chat) = &mut self.chat {
                            chat.minta_gambar();
                        }
                        berubah |= self.geser;
                    }
                }
            }
        }
        if berubah {
            self.minta_gambar();
        }
    }

    /// Menggambar sekarang, atau sebentar lagi kalau baru saja menggambar.
    fn minta_gambar(&mut self) {
        if self.antre_gambar || !self.tampil {
            return;
        }
        match self.terakhir.map(|t| t.elapsed()) {
            Some(lewat) if lewat < JARAK_GAMBAR => {
                self.antre_gambar = true;
                let sisa = (JARAK_GAMBAR - lewat).as_millis() as u32;
                unsafe { SetTimer(Some(self.hwnd), TIMER_GAMBAR, sisa.max(10), None) };
            }
            _ => self.gambar(),
        }
    }

    fn gambar(&mut self) {
        self.antre_gambar = false;
        if !self.tampil {
            return;
        }
        let (sekarang, hilang) = (Instant::now(), self.hilang());
        self.daftar.buang_habis(sekarang, hilang);
        let mut tampilan = Tampilan {
            setelan: &self.setelan,
            daftar: &mut self.daftar,
            status: &self.status,
            geser: self.geser,
            hilang,
        };
        if !self.kanvas.as_mut().is_some_and(|k| k.gambar(&mut tampilan).is_ok()) {
            self.buat_ulang_kanvas();
        }
        self.terakhir = Some(sekarang);
        if let Some(sisa) = self.daftar.perubahan_berikut(sekarang, hilang) {
            unsafe { SetTimer(Some(self.hwnd), TIMER_UMUR, sisa.as_millis() as u32 + 20, None) };
        }
    }

    /// Dipakai kalau perangkat gambar hilang, misalnya setelah laptop bangun tidur.
    fn buat_ulang_kanvas(&mut self) {
        // Yang lama harus dilepas dulu: satu jendela hanya boleh punya satu kanvas.
        self.daftar.lupakan_tata();
        self.kanvas = None;
        self.kanvas = Kanvas::baru(self.hwnd, self.skala, &self.setelan, self.minta_emote.clone()).ok();
        self.antre_gambar = true;
        unsafe { SetTimer(Some(self.hwnd), TIMER_GAMBAR, 1000, None) };
    }

    fn atur_geser(&mut self, geser: bool) {
        self.geser = geser;
        self.tarik = None;
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, gaya_jendela(geser).0 as isize);
        }
        if geser {
            self.atur_tampil(true);
        } else {
            self.simpan();
        }
        self.minta_gambar();
    }

    fn atur_tampil(&mut self, tampil: bool) {
        if self.tampil == tampil {
            return;
        }
        self.tampil = tampil;
        if tampil {
            self.gambar();
        }
        let _ = unsafe { ShowWindow(self.hwnd, if tampil { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    fn balik_tampil(&mut self) {
        if self.tampil && self.geser {
            self.atur_geser(false);
        }
        self.atur_tampil(!self.tampil);
    }

    pub fn simpan(&mut self) {
        if let Some(letak) = self.chat.as_ref().and_then(Chat::letak) {
            self.setelan.chat = letak;
        }
        if let Err(salah) = self.setelan.simpan_letak(&self.jalur) {
            self.tray.kabari(&format!("Setelan tidak bisa disimpan: {salah}"));
        }
    }

    /// Menerapkan posisi dan ukuran dari setelan ke jendela.
    fn terapkan_ukuran(&mut self, ukuran_berubah: bool) {
        let (lebar, tinggi) = piksel(&self.setelan, self.skala);
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                self.setelan.x,
                self.setelan.y,
                lebar as i32,
                tinggi as i32,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
        if ukuran_berubah {
            self.daftar.lupakan_tata();
            if let Some(kanvas) = &mut self.kanvas
                && kanvas.ubah_ukuran(self.skala, &self.setelan).is_err()
            {
                self.buat_ulang_kanvas();
            }
            self.gambar();
        }
    }

    fn titik_di_jendela(&self, l: LPARAM) -> (f32, f32) {
        let (x, y) = ((l.0 & 0xFFFF) as i16, ((l.0 >> 16) & 0xFFFF) as i16);
        (f32::from(x) / self.skala, f32::from(y) / self.skala)
    }

    fn tekan(&mut self, l: LPARAM) {
        let (x, y) = self.titik_di_jendela(l);
        match zona(x, y, &self.setelan) {
            Zona::Kunci => self.atur_geser(false),
            Zona::Sembunyi => self.balik_tampil(),
            zona => {
                self.tarik = Some(Tarik { zona, kursor: kursor(), awal: self.setelan.clone() });
                unsafe { SetCapture(self.hwnd) };
                self.gerak(l);
            }
        }
    }

    fn gerak(&mut self, l: LPARAM) {
        let Some(tarik) = &self.tarik else { return };
        let k = kursor();
        let (dx, dy) = (k.x - tarik.kursor.x, k.y - tarik.kursor.y);
        match tarik.zona {
            Zona::Pindah => {
                (self.setelan.x, self.setelan.y) = (tarik.awal.x + dx, tarik.awal.y + dy);
                self.terapkan_ukuran(false);
            }
            Zona::Ukuran => {
                self.setelan.lebar = tarik.awal.lebar + dx as f32 / self.skala;
                self.setelan.tinggi = tarik.awal.tinggi + dy as f32 / self.skala;
                self.setelan = self.setelan.clone().rapikan();
                self.terapkan_ukuran(true);
            }
            Zona::Gelap => {
                self.setelan.gelap = gelap_dari_x(self.titik_di_jendela(l).0, self.setelan.lebar);
                self.minta_gambar();
            }
            Zona::Kunci | Zona::Sembunyi => {}
        }
    }

    fn lepas(&mut self) {
        if let Some(tarik) = self.tarik.take() {
            let _ = unsafe { ReleaseCapture() };
            let lama = (self.setelan.lebar, self.setelan.tinggi);
            masuk_layar(&mut self.setelan, self.skala);
            self.terapkan_ukuran(lama != (self.setelan.lebar, self.setelan.tinggi));
            if tarik.awal != self.setelan {
                self.simpan();
            }
        }
    }

    fn jalankan_perintah(&mut self, perintah: Perintah) {
        match perintah {
            Perintah::Geser => self.atur_geser(!self.geser),
            Perintah::Tampil => self.balik_tampil(),
            Perintah::Contoh => {
                self.atur_tampil(true);
                self.pesan_contoh();
                self.minta_gambar();
            }
            Perintah::Chat => self.atur_chat(self.chat.is_none()),
            Perintah::Setelan => {
                // Dibuka lewat pesan, karena jendelanya butuh membaca data aplikasi yang sedang dipakai di sini.
                let _ = unsafe { PostMessageW(Some(self.hwnd), PESAN_SETELAN, WPARAM(0), LPARAM(0)) };
            }
            Perintah::Keluar => {
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
    }

    fn pesan_contoh(&mut self) {
        use Jenis::*;
        use Platform::*;
        self.nomor_contoh += 1;
        let contoh = [
            (Twitch, "budi_contoh", Chat, None, "halo bang"),
            (YouTube, "Sari Contoh", Chat, None, "build-nya apa itu?"),
            (YouTube, "Andi Contoh", Donasi, Some("Rp20.000"), "Semangat streamnya!"),
            (Kick, "tono_uji", Chat, None, "mantap 😀 こんにちは"),
            (Twitch, "rina_uji", Chat, None, "pesan panjang turun ke baris berikutnya, tidak dipotong di tengah"),
            (TikTok, "Dewi Contoh", Chat, None, "salam dari TikTok"),
        ];
        for (i, (platform, nama, jenis, jumlah, isi)) in contoh.into_iter().enumerate() {
            let pesan = Pesan {
                platform,
                id: format!("contoh-{}-{i}", self.nomor_contoh),
                pengirim: String::new(),
                nama: nama.into(),
                warna: None,
                isi: vec![Potongan::Teks(isi.into())],
                jenis,
                jumlah: jumlah.map(str::to_owned),
                sorot: i == 1,
            };
            self.tambah_pesan(pesan, Instant::now());
        }
    }
}

extern "system" fn jendela_aktif_berganti(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    dengan_app(|app| unsafe {
        let _ = SetWindowPos(app.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    });
}

extern "system" fn proses(hwnd: HWND, pesan: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let selesai = LRESULT(0);
    match pesan {
        PESAN_KEJADIAN => dengan_app(App::ambil_kejadian),
        PESAN_TAMPILKAN => dengan_app(|app| {
            app.atur_tampil(true);
            app.jalankan_perintah(Perintah::Setelan);
        }),
        PESAN_SETELAN => {
            if let Err(salah) = jendela_setelan::buka() {
                beri_tahu(&format!("Jendela setelan tidak bisa dibuka: {salah}"));
            }
            Some(())
        }
        PESAN_TRAY => {
            match l.0 as u32 {
                WM_LBUTTONDBLCLK => dengan_app(|app| app.jalankan_perintah(Perintah::Setelan)),
                WM_RBUTTONUP | WM_CONTEXTMENU => dengan_app(|app| {
                    (app.geser, app.tampil, app.chat.is_some(), (app.setelan.tombol_tampil, app.setelan.tombol_geser))
                })
                .and_then(|(geser, tampil, chat, tombol)| tray::menu(hwnd, geser, tampil, chat, tombol))
                .and_then(|perintah| dengan_app(|app| app.jalankan_perintah(perintah))),
                _ => None,
            };
            Some(())
        }
        WM_HOTKEY => dengan_app(|app| match w.0 as i32 {
            HOTKEY_TAMPIL => app.balik_tampil(),
            _ => app.atur_geser(!app.geser),
        }),
        WM_TIMER => {
            if w.0 == TIMER_KELUAR {
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            let _ = unsafe { KillTimer(Some(hwnd), w.0) };
            if w.0 != TIMER_KELUAR {
                dengan_app(App::gambar);
            }
            Some(())
        }
        WM_LBUTTONDOWN => dengan_app(|app| app.tekan(l)),
        WM_MOUSEMOVE => dengan_app(|app| app.gerak(l)),
        WM_LBUTTONUP | WM_CAPTURECHANGED => dengan_app(App::lepas),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let bentuk = dengan_app(|app| {
                let (k, s) = (kursor(), &app.setelan);
                match zona((k.x - s.x) as f32 / app.skala, (k.y - s.y) as f32 / app.skala, s) {
                    Zona::Pindah => IDC_SIZEALL,
                    Zona::Ukuran => IDC_SIZENWSE,
                    _ => IDC_HAND,
                }
            });
            if let Some(bentuk) = bentuk {
                unsafe { SetCursor(LoadCursorW(None, bentuk).ok()) };
            }
            return LRESULT(1);
        }
        // Datang di tengah penggeseran jendela, saat data aplikasi sedang dipakai. Tunda sebentar.
        WM_DPICHANGED => {
            let _ = unsafe { PostMessageW(Some(hwnd), PESAN_SKALA, WPARAM(0), LPARAM(0)) };
            Some(())
        }
        PESAN_SKALA => dengan_app(|app| {
            app.skala = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            app.terapkan_ukuran(true);
        }),
        WM_DISPLAYCHANGE => dengan_app(|app| {
            masuk_layar(&mut app.setelan, app.skala);
            app.terapkan_ukuran(true);
        }),
        WM_DESTROY => {
            dengan_app(|app| app.simpan());
            unsafe { PostQuitMessage(0) };
            Some(())
        }
        lain if lain == TASKBAR_BARU.with(|p| *p) => dengan_app(|app| app.tray.pasang()),
        _ => return unsafe { DefWindowProcW(hwnd, pesan, w, l) },
    };
    selesai
}
