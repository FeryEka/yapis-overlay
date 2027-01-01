//! Jendela setelan dengan kontrol asli Windows, supaya app tetap kecil.
//! Tab Tampilan langsung berlaku. Tab Channel berlaku setelah tombol kuning ditekan.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemServices::SS_NOPREFIX;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use yapis_overlay::konektor::periksa_channel;
use yapis_overlay::kunci;
use yapis_overlay::pesan::{Platform, Status};
use yapis_overlay::setelan::{Gaya, Setelan, Suara, Tema};
use yapis_overlay::warna::{HITAM, KUNING, PUTIH_KERTAS};

use crate::jendela;
use crate::tray::Perintah;

const KELAS: PCWSTR = w!("YapisSetelan");
const GITHUB: &str = "https://github.com/FeryEka/yapis-overlay";
const LINK_KUNCI: &str = "https://www.eulerstream.com/";
const LINK_DONASI: &str = "https://tako.id/Rykara";
const PESAN_SEGARKAN: u32 = WM_APP + 1;
const LEBAR: i32 = 400;
const TINGGI: i32 = 448;

const KUNING_TEKAN: u32 = 0xEAE500;
/// Jari-jari sudut tombol dan kotak isian, sebelum dikali skala layar.
const SUDUT: f32 = 7.0;

struct Palet {
    latar: u32,
    isian: u32,
    teks: u32,
    redup: u32,
    benar: u32,
    awas: u32,
    salah: u32,
    tepi: u32,
    tombol: u32,
    tombol_tekan: u32,
}

const TERANG: Palet = Palet {
    latar: PUTIH_KERTAS,
    isian: 0xFFFFFF,
    teks: HITAM,
    redup: 0x5C5C56,
    benar: 0x1E6B34,
    awas: 0x8A5200,
    salah: 0xB3261E,
    tepi: 0x8A8A83,
    tombol: 0xFFFFFF,
    tombol_tekan: 0xD8D8D2,
};

const GELAP_MALAM: Palet = Palet {
    latar: HITAM,
    isian: 0x262624,
    teks: PUTIH_KERTAS,
    redup: 0xB0B0A8,
    benar: 0x7BD88F,
    awas: 0xFFC46B,
    salah: 0xFF8A80,
    tepi: 0x7A7A73,
    tombol: 0x30302D,
    tombol_tekan: 0x4A4A45,
};

/// Arti sebuah tulisan. Warnanya mengikuti tema.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Peran {
    Redup,
    Benar,
    Awas,
    Salah,
}

impl Palet {
    fn warna(&self, peran: Peran) -> u32 {
        match peran {
            Peran::Redup => self.redup,
            Peran::Benar => self.benar,
            Peran::Awas => self.awas,
            Peran::Salah => self.salah,
        }
    }
}

/// Pilihan "mode app" di Setelan Windows.
fn windows_gelap() -> bool {
    let (mut terang, mut ukuran) = (1u32, 4u32);
    let hasil = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut terang).cast()),
            Some(&mut ukuran),
        )
    };
    hasil == ERROR_SUCCESS && terang == 0
}

fn harus_gelap() -> bool {
    match jendela::salinan().map(|(s, _)| s.tema) {
        Some(Tema::Gelap) => true,
        Some(Tema::Terang) => false,
        _ => windows_gelap(),
    }
}

const SIMPAN: i32 = 1; // IDOK, jadi ikut tombol Enter
const TUTUP: i32 = 2; // IDCANCEL, jadi ikut tombol Esc
const TAB: i32 = 10;
const JUDUL: i32 = 20;
const ISIAN: i32 = 30;
const KUNCI: i32 = 34;
const KET: i32 = 40;
const LIHAT: i32 = 50;
const CHAT: i32 = 55;
const SIMPAN_TIKTOK: i32 = 56;
const HAPUS_KUNCI: i32 = 57;
const BUAT_KUNCI: i32 = 58;
const INFO: i32 = 60;
const INFO_TIKTOK: i32 = 61;
const GELEMBUNG: i32 = 80;
const PANEL: i32 = 81;
const HURUF: i32 = 82;
const GELAP: i32 = 85;
const HILANG: i32 = 88;
const TOMBOL_TAMPIL: i32 = 91;
const TOMBOL_GESER: i32 = 92;
const CONTOH: i32 = 93;
const GESER: i32 = 94;
const INFO_TAMPILAN: i32 = 95;
const TEMA: i32 = 96;
const BUKA_GITHUB: i32 = 100;
const DONASI: i32 = 101;
const BOT: i32 = 120;
const KATA_SEMBUNYI: i32 = 121;
const KATA_SOROT: i32 = 122;
const SUARA: i32 = 123;
const SIMPAN_SARING: i32 = 126;
const INFO_SARING: i32 = 127;

const PILIHAN_HILANG: [u32; 6] = [10, 20, 30, 60, 120, 0];
const SEMUA_TAB: i32 = -1;

#[derive(Clone, Copy)]
struct Isi {
    hwnd: HWND,
    tab: i32,
    skala: f32,
    huruf: HFONT,
    kecil: HFONT,
    tebal: HFONT,
    gelap: bool,
    kuas_latar: HBRUSH,
    kuas_isian: HBRUSH,
    /// Isian yang salah tetap menampilkan sebabnya sampai diketik ulang.
    salah: [bool; 4],
    /// Satu per platform, lalu satu untuk kunci TikTok.
    peran_ket: [Peran; 5],
    peran_info: Peran,
    /// Sedang mengisi kotak dari kode, bukan dari pengguna.
    mengisi: bool,
    punya_kunci: bool,
}

impl Isi {
    fn palet(&self) -> &'static Palet {
        if self.gelap { &GELAP_MALAM } else { &TERANG }
    }
}

thread_local! {
    static ISI: Cell<Option<Isi>> = const { Cell::new(None) };
}

fn ubah_isi(ubah: impl FnOnce(&mut Isi)) {
    ISI.with(|c| {
        if let Some(mut isi) = c.get() {
            ubah(&mut isi);
            c.set(Some(isi));
        }
    });
}

fn bgr(rgb: u32) -> COLORREF {
    COLORREF((rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16)
}

#[derive(Clone, Copy, PartialEq)]
enum Jenis {
    Teks,
    Tebal,
    Kecil,
    Isian,
    Tombol,
}

/// (id, tab, jenis, tulisan, x, y, lebar, tinggi) sebelum dikali skala layar.
type Kontrol = (i32, i32, Jenis, &'static str, i32, i32, i32, i32);

fn daftar_kontrol() -> Vec<Kontrol> {
    use Jenis::*;
    let mut k: Vec<Kontrol> = vec![
        (TAB, SEMUA_TAB, Tombol, "Channel", 20, 16, 68, 32),
        (TAB + 3, SEMUA_TAB, Tombol, "TikTok", 93, 16, 68, 32),
        (TAB + 4, SEMUA_TAB, Tombol, "Saring", 166, 16, 68, 32),
        (TAB + 1, SEMUA_TAB, Tombol, "Tampilan", 239, 16, 68, 32),
        (TAB + 2, SEMUA_TAB, Tombol, "Tentang", 312, 16, 68, 32),
    ];
    for (i, nama) in ["YouTube", "Twitch", "Kick"].into_iter().enumerate() {
        let (i, y) = (i as i32, 64 + i as i32 * 84);
        k.push((JUDUL + i, 0, Tebal, nama, 20, y + 3, 150, 20));
        k.push((ISIAN + i, 0, Isian, "", 20, y + 26, 308, 26));
        k.push((LIHAT + i, 0, Tombol, "", 336, y + 24, 44, 30));
        k.push((KET + i, 0, Kecil, "", 20, y + 57, 360, 18));
    }
    k.extend([
        (79, 0, Tebal, "Jendela chat terpisah", 20, 323, 220, 20),
        (CHAT, 0, Tombol, "", 258, 318, 122, 30),
        (SIMPAN, 0, Tombol, "Simpan dan sambungkan", 20, 362, 210, 36),
        (INFO, 0, Kecil, "", 20, 408, 360, 34),
        (JUDUL + 3, 3, Tebal, "Channel TikTok", 20, 67, 200, 20),
        (ISIAN + 3, 3, Isian, "", 20, 90, 308, 26),
        (LIHAT + 3, 3, Tombol, "", 336, 88, 44, 30),
        (KET + 3, 3, Kecil, "", 20, 121, 360, 18),
        (JUDUL + 4, 3, Tebal, "Kunci Euler Stream", 20, 151, 200, 20),
        (KUNCI, 3, Isian, "", 20, 174, 230, 26),
        (HAPUS_KUNCI, 3, Tombol, "Hapus kunci", 258, 172, 122, 30),
        (KET + 4, 3, Kecil, "", 20, 205, 360, 18),
        (
            116,
            3,
            Teks,
            "TikTok tidak punya jalur chat resmi. App ini memakai Euler Stream, layanan pihak lain. Nama channel dan kuncimu dikirim ke sana.",
            20,
            238,
            360,
            64,
        ),
        (117, 3, Teks, "Kunci gratis. Jangan dibagikan ke orang lain.", 20, 312, 360, 22),
        (SIMPAN_TIKTOK, 3, Tombol, "Simpan dan sambungkan", 20, 362, 210, 36),
        (BUAT_KUNCI, 3, Tombol, "Buat kunci", 240, 362, 140, 36),
        (INFO_TIKTOK, 3, Kecil, "", 20, 408, 360, 34),
        (130, 4, Tebal, "Sembunyikan bot", 20, 69, 200, 20),
        (BOT, 4, Tombol, "", 258, 64, 122, 30),
        (131, 4, Kecil, "Nightbot, StreamElements, dan bot umum lainnya.", 20, 96, 360, 18),
        (132, 4, Tebal, "Sembunyikan kata", 20, 126, 200, 20),
        (KATA_SEMBUNYI, 4, Isian, "", 20, 149, 360, 26),
        (133, 4, Kecil, "Pisahkan dengan koma. Contoh: kata1, kata2", 20, 180, 360, 18),
        (134, 4, Tebal, "Sorot kata", 20, 208, 200, 20),
        (KATA_SOROT, 4, Isian, "", 20, 231, 360, 26),
        (135, 4, Kecil, "Nama channel-mu otomatis disorot.", 20, 262, 360, 18),
        (136, 4, Tebal, "Suara", 20, 298, 120, 20),
        (SUARA, 4, Tombol, "Mati", 148, 292, 68, 30),
        (SUARA + 1, 4, Tombol, "Penting", 222, 292, 80, 30),
        (SUARA + 2, 4, Tombol, "Semua", 308, 292, 72, 30),
        (137, 4, Kecil, "Suara ini bisa ikut terdengar di stream-mu.", 20, 329, 360, 18),
        (SIMPAN_SARING, 4, Tombol, "Simpan", 20, 362, 210, 36),
        (INFO_SARING, 4, Kecil, "", 20, 408, 360, 34),
        (70, 1, Tebal, "Gaya", 20, 70, 150, 20),
        (GELEMBUNG, 1, Tombol, "Gelembung", 170, 64, 102, 30),
        (PANEL, 1, Tombol, "Panel", 278, 64, 102, 30),
        (78, 1, Tebal, "Tema", 20, 110, 120, 20),
        (TEMA, 1, Tombol, "Otomatis", 148, 104, 84, 30),
        (TEMA + 1, 1, Tombol, "Terang", 238, 104, 68, 30),
        (TEMA + 2, 1, Tombol, "Gelap", 312, 104, 68, 30),
        (71, 1, Tebal, "Ukuran huruf", 20, 150, 150, 20),
        (72, 1, Tebal, "Gelap latar", 20, 190, 150, 20),
        (73, 1, Tebal, "Pesan hilang", 20, 230, 150, 20),
        (74, 1, Tebal, "Sembunyi / tampil", 20, 272, 150, 20),
        (75, 1, Teks, "Ctrl + Alt +", 236, 272, 90, 20),
        (TOMBOL_TAMPIL, 1, Isian, "", 338, 269, 42, 26),
        (76, 1, Tebal, "Geser / kunci", 20, 308, 150, 20),
        (77, 1, Teks, "Ctrl + Alt +", 236, 308, 90, 20),
        (TOMBOL_GESER, 1, Isian, "", 338, 305, 42, 26),
        (CONTOH, 1, Tombol, "Tampilkan pesan contoh", 20, 362, 210, 36),
        (GESER, 1, Tombol, "Geser overlay", 240, 362, 140, 36),
        (INFO_TAMPILAN, 1, Kecil, "", 20, 408, 360, 34),
        (110, 2, Tebal, concat!("Yapis Overlay ", env!("CARGO_PKG_VERSION")), 20, 70, 360, 22),
        (
            111,
            2,
            Teks,
            "Chat live di atas game, untuk streamer dengan satu layar. Gratis, kode terbuka.",
            20,
            98,
            360,
            44,
        ),
        (112, 2, Tebal, "Yang perlu kamu tahu", 20, 152, 360, 20),
        (113, 2, Teks, "Chat tidak disimpan. Tidak ada data yang dikirim ke pembuat app.", 20, 176, 360, 42),
        (
            114,
            2,
            Teks,
            "Bukan app resmi YouTube, Twitch, Kick, atau TikTok. Chat bisa berhenti kalau mereka mengubah situsnya.",
            20,
            222,
            360,
            44,
        ),
        (115, 2, Kecil, "© 2026 RykaraLabs. Lisensi MIT.", 20, 280, 360, 18),
        (BUKA_GITHUB, 2, Tombol, "Buka halaman GitHub", 20, 362, 210, 36),
        (DONASI, 2, Tombol, "Donasi", 240, 362, 140, 36),
    ]);
    for (awal, y) in [(HURUF, 144), (GELAP, 184), (HILANG, 224)] {
        k.push((awal, 1, Tombol, "−", 170, y, 36, 30));
        k.push((awal + 2, 1, Teks, "", 210, y + 6, 130, 20));
        k.push((awal + 1, 1, Tombol, "+", 344, y, 36, 30));
    }
    k
}

fn buat_huruf(skala: f32, ukuran: f32, tebal: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -(ukuran * skala).round() as i32,
            0,
            0,
            0,
            tebal,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

fn anak(hwnd: HWND, id: i32) -> HWND {
    unsafe { GetDlgItem(Some(hwnd), id).unwrap_or_default() }
}

fn baca_teks(hwnd: HWND) -> String {
    let mut isi = [0u16; 300];
    let n = unsafe { GetWindowTextW(hwnd, &mut isi) };
    String::from_utf16_lossy(&isi[..n.max(0) as usize])
}

/// Hanya menulis kalau berubah, supaya tidak berkedip.
fn tulis(hwnd: HWND, id: i32, teks: &str) {
    let kontrol = anak(hwnd, id);
    if baca_teks(kontrol) != teks {
        let _ = unsafe { SetWindowTextW(kontrol, &HSTRING::from(teks)) };
    }
}

fn warnai(hwnd: HWND, id: i32) {
    let _ = unsafe { InvalidateRect(Some(anak(hwnd, id)), None, true) };
}

/// Dipanggil saat status sambungan berubah. Aman dipanggil dari mana saja di thread jendela.
pub fn segarkan_nanti() {
    if let Some(isi) = ISI.get() {
        let _ = unsafe { PostMessageW(Some(isi.hwnd), PESAN_SEGARKAN, WPARAM(0), LPARAM(0)) };
    }
}

/// Tab, Enter, dan Esc.
pub fn pesan_dialog(msg: &MSG) -> bool {
    ISI.get().is_some_and(|isi| unsafe { IsDialogMessageW(isi.hwnd, msg).as_bool() })
}

pub fn buka() -> Result<()> {
    unsafe {
        if let Some(isi) = ISI.get() {
            let _ = ShowWindow(isi.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(isi.hwnd);
            return Ok(());
        }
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
        let gaya = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            KELAS,
            w!("Setelan Yapis Overlay"),
            gaya,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            LEBAR,
            TINGGI,
            None,
            None,
            Some(modul.into()),
            None,
        )?;
        let dpi = GetDpiForWindow(hwnd);
        let skala = dpi as f32 / 96.0;
        ISI.set(Some(Isi {
            hwnd,
            tab: 0,
            skala,
            huruf: buat_huruf(skala, 14.0, 400),
            kecil: buat_huruf(skala, 12.5, 400),
            tebal: buat_huruf(skala, 14.0, 600),
            gelap: false,
            kuas_latar: CreateSolidBrush(bgr(TERANG.latar)),
            kuas_isian: CreateSolidBrush(bgr(TERANG.isian)),
            salah: [false; 4],
            peran_ket: [Peran::Redup; 5],
            peran_info: Peran::Redup,
            mengisi: true,
            punya_kunci: kunci::baca().is_some(),
        }));
        for (id, _, jenis, teks, ..) in daftar_kontrol() {
            let (kelas, gaya) = match jenis {
                Jenis::Isian => (w!("EDIT"), WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32)),
                Jenis::Tombol => (w!("BUTTON"), WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32)),
                _ => (w!("STATIC"), WINDOW_STYLE(SS_NOPREFIX.0)),
            };
            let gaya = if id == KUNCI { gaya | WINDOW_STYLE(ES_PASSWORD as u32) } else { gaya };
            let kontrol = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                kelas,
                &HSTRING::from(teks),
                WS_CHILD | gaya,
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(std::ptr::without_provenance_mut(id as usize))),
                Some(modul.into()),
                None,
            )?;
            if jenis == Jenis::Isian {
                let batas = if matches!(id, TOMBOL_TAMPIL | TOMBOL_GESER) { 1 } else { 250 };
                SendMessageW(kontrol, EM_SETLIMITTEXT, Some(WPARAM(batas)), None);
            }
        }
        // Ukuran jendela = isi + bingkai, di tengah layar tempat jendela ini muncul.
        let mut r =
            RECT { left: 0, top: 0, right: (LEBAR as f32 * skala) as i32, bottom: (TINGGI as f32 * skala) as i32 };
        AdjustWindowRectExForDpi(&mut r, gaya, false, WS_EX_CONTROLPARENT, dpi)?;
        let (l, t) = (r.right - r.left, r.bottom - r.top);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut info);
        let m = info.rcWork;
        let (x, y) = ((m.left + m.right - l) / 2, (m.top + m.bottom - t) / 2);
        SetWindowPos(hwnd, None, x, y, l, t, SWP_NOZORDER | SWP_NOACTIVATE)?;
        tata_letak();
        terapkan_tema();
        isi_dari_setelan(hwnd);
        pilih_tab(0);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(anak(hwnd, ISIAN)));
    }
    Ok(())
}

/// Menyamakan warna jendela dengan pilihan tema. Tidak melakukan apa pun kalau sudah sama.
fn terapkan_tema() {
    let gelap = harus_gelap();
    let Some(isi) = ISI.get().filter(|isi| isi.gelap != gelap) else { return };
    let palet = if gelap { &GELAP_MALAM } else { &TERANG };
    unsafe {
        ubah_isi(|isi| {
            isi.gelap = gelap;
            isi.kuas_latar = CreateSolidBrush(bgr(palet.latar));
            isi.kuas_isian = CreateSolidBrush(bgr(palet.isian));
        });
        let _ = DeleteObject(isi.kuas_latar.into());
        let _ = DeleteObject(isi.kuas_isian.into());
        // Windows lama tidak mengenal ini; bilah judulnya tetap terang.
        let nilai = BOOL::from(gelap);
        let _ = DwmSetWindowAttribute(isi.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const nilai).cast(), 4);
        // Bilah judul baru berubah warna setelah jendela dianggap aktif lagi.
        let aktif = GetForegroundWindow() == isi.hwnd;
        SendMessageW(isi.hwnd, WM_NCACTIVATE, Some(WPARAM(usize::from(!aktif))), None);
        SendMessageW(isi.hwnd, WM_NCACTIVATE, Some(WPARAM(usize::from(aktif))), None);
        let _ = RedrawWindow(Some(isi.hwnd), None, None, RDW_ERASE | RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

fn tata_letak() {
    let Some(isi) = ISI.get() else { return };
    let px = |n: i32| (n as f32 * isi.skala).round() as i32;
    for (id, _, jenis, _, x, y, l, t) in daftar_kontrol() {
        let kontrol = anak(isi.hwnd, id);
        let huruf = match jenis {
            Jenis::Tebal => isi.tebal,
            Jenis::Kecil => isi.kecil,
            _ => isi.huruf,
        };
        unsafe {
            // Kotak isian diberi jarak dari bingkainya, yang digambar di WM_ERASEBKGND.
            let (dx, dy) = if jenis == Jenis::Isian { (px(6), px(4)) } else { (0, 0) };
            let (l, t) = (px(l) - dx * 2, px(t) - dy - dy / 2);
            let _ = SetWindowPos(kontrol, None, px(x) + dx, px(y) + dy, l, t, SWP_NOZORDER | SWP_NOACTIVATE);
            SendMessageW(kontrol, WM_SETFONT, Some(WPARAM(huruf.0 as usize)), Some(LPARAM(1)));
        }
    }
}

fn pilih_tab(tab: i32) {
    ubah_isi(|isi| isi.tab = tab);
    let Some(isi) = ISI.get() else { return };
    for (id, milik, ..) in daftar_kontrol() {
        let tampil = milik == SEMUA_TAB || milik == tab;
        let _ = unsafe { ShowWindow(anak(isi.hwnd, id), if tampil { SW_SHOW } else { SW_HIDE }) };
    }
    let _ = unsafe { RedrawWindow(Some(isi.hwnd), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_ALLCHILDREN) };
}

fn isi_dari_setelan(hwnd: HWND) {
    let Some((s, _)) = jendela::salinan() else { return };
    ubah_isi(|isi| isi.mengisi = true);
    for (i, p) in (0..).zip(Platform::SEMUA) {
        tulis(hwnd, ISIAN + i, s.channel(p));
    }
    tulis(hwnd, KATA_SEMBUNYI, &s.kata_sembunyi);
    tulis(hwnd, KATA_SOROT, &s.kata_sorot);
    tulis(hwnd, TOMBOL_TAMPIL, &s.tombol_tampil.to_string());
    tulis(hwnd, TOMBOL_GESER, &s.tombol_geser.to_string());
    ubah_isi(|isi| isi.mengisi = false);
    segarkan(hwnd);
}

/// Menyamakan tulisan dan tombol dengan keadaan sekarang.
fn segarkan(hwnd: HWND) {
    terapkan_tema();
    let Some((s, status)) = jendela::salinan() else { return };
    for (i, p) in (0..).zip(Platform::SEMUA) {
        // Tombolnya bergambar mata. Tulisan ini untuk pembaca layar.
        tulis(hwnd, LIHAT + i, if s.terlihat(p) { "Sembunyikan" } else { "Tampilkan" });
        warnai(hwnd, LIHAT + i);
        if ISI.get().is_some_and(|isi| isi.salah[i as usize]) {
            continue;
        }
        let keadaan = status.iter().find(|(q, _)| *q == p).map(|(_, k)| k);
        let (warna, teks) = tulisan_status(p, keadaan, s.terlihat(p));
        keterangan(hwnd, i as usize, warna, &teks);
    }
    if punya_kunci() {
        keterangan(hwnd, 4, Peran::Benar, "Kunci tersimpan di Windows. Isi lagi kalau mau diganti.");
    } else {
        keterangan(hwnd, 4, Peran::Redup, "Belum ada kunci. Klik Buat kunci, lalu tempel di sini.");
    }
    tulis(hwnd, CHAT, if s.chat_aktif { "Aktif" } else { "Mati" });
    warnai(hwnd, CHAT);
    tulis(hwnd, BOT, if s.sembunyi_bot { "Aktif" } else { "Mati" });
    for id in [BOT, SUARA, SUARA + 1, SUARA + 2, GELEMBUNG, PANEL, TEMA, TEMA + 1, TEMA + 2] {
        warnai(hwnd, id);
    }
    tulis(hwnd, HURUF + 2, &format!("{:.0}", s.huruf));
    tulis(hwnd, GELAP + 2, &format!("{:.0}%", s.gelap * 100.0));
    let hilang = match s.hilang_detik {
        0 => "Tidak pernah".to_owned(),
        n if n % 60 == 0 => format!("Setelah {} menit", n / 60),
        n => format!("Setelah {n} detik"),
    };
    tulis(hwnd, HILANG + 2, &hilang);
}

/// Keterangan di bawah nama channel.
fn tulisan_status(platform: Platform, status: Option<&Status>, terlihat: bool) -> (Peran, String) {
    match status {
        None if platform == Platform::YouTube => {
            (Peran::Redup, "Contoh: @namachannel. Kosongkan kalau tidak dipakai.".into())
        }
        None => (Peran::Redup, "Contoh: namachannel. Kosongkan kalau tidak dipakai.".into()),
        Some(Status::Menyambung) => (Peran::Redup, "Menyambung...".into()),
        // Tanpa ini, chat yang disembunyikan terlihat seperti app rusak.
        Some(Status::Tersambung) if !terlihat => (Peran::Awas, "Tersambung, tapi chat disembunyikan.".into()),
        Some(Status::Tersambung) => (Peran::Benar, "Tersambung.".into()),
        Some(Status::BelumLive) => (Peran::Redup, "Belum live. Dicek lagi otomatis.".into()),
        Some(Status::Gagal(sebab)) => (Peran::Salah, format!("Gagal: {sebab}")),
    }
}

fn keterangan(hwnd: HWND, i: usize, warna: Peran, teks: &str) {
    let lama = ISI.get().map(|isi| isi.peran_ket[i]);
    ubah_isi(|isi| isi.peran_ket[i] = warna);
    tulis(hwnd, KET + i as i32, teks);
    if lama != Some(warna) {
        warnai(hwnd, KET + i as i32);
    }
}

fn info(hwnd: HWND, id: i32, hasil: std::result::Result<&str, String>) {
    let (warna, teks) = match hasil {
        Ok(teks) => (Peran::Benar, teks.to_owned()),
        Err(salah) => (Peran::Salah, salah),
    };
    ubah_isi(|isi| isi.peran_info = warna);
    tulis(hwnd, id, &teks);
    warnai(hwnd, id);
}

/// Menyimpan isian di tab yang sedang terbuka saja.
fn simpan_channel(hwnd: HWND) {
    let tiktok = ISI.get().is_some_and(|isi| isi.tab == 3);
    let (awal, akhir, id_info) = if tiktok { (3, 4, INFO_TIKTOK) } else { (0, 3, INFO) };
    let mut nama = Vec::new();
    let mut pertama_salah = None;
    for i in awal..akhir {
        let p = Platform::SEMUA[i as usize];
        match periksa_channel(p, &baca_teks(anak(hwnd, ISIAN + i))) {
            Ok(isi) => {
                ubah_isi(|x| x.salah[i as usize] = false);
                nama.push((p, isi));
            }
            Err(sebab) => {
                ubah_isi(|x| x.salah[i as usize] = true);
                keterangan(hwnd, i as usize, Peran::Salah, sebab);
                pertama_salah.get_or_insert(ISIAN + i);
            }
        }
    }
    if let Some(id) = pertama_salah {
        info(hwnd, id_info, Err("Belum disimpan. Perbaiki tulisan merah dulu.".into()));
        let _ = unsafe { SetFocus(Some(anak(hwnd, id))) };
        return;
    }
    if tiktok && let Err(salah) = simpan_kunci(hwnd, nama.iter().any(|(_, isi)| !isi.is_empty())) {
        info(hwnd, id_info, Err(salah.into()));
        let _ = unsafe { SetFocus(Some(anak(hwnd, KUNCI))) };
        return;
    }
    let hasil = jendela::ubah_setelan(true, |s| nama.iter().for_each(|(p, isi)| s.atur_channel(*p, isi.clone())));
    ubah_isi(|isi| isi.mengisi = true);
    for (i, (_, isi)) in (awal..).zip(&nama) {
        tulis(hwnd, ISIAN + i, isi);
    }
    ubah_isi(|isi| isi.mengisi = false);
    segarkan(hwnd);
    info(hwnd, id_info, hasil.map(|()| "Tersimpan. Jendela ini boleh ditutup, overlay tetap jalan."));
}

fn simpan_saring(hwnd: HWND) {
    let isi = |id: i32| baca_teks(anak(hwnd, id)).trim().to_owned();
    let (sembunyi, sorot) = (isi(KATA_SEMBUNYI), isi(KATA_SOROT));
    let hasil = jendela::ubah_setelan(false, |s| (s.kata_sembunyi, s.kata_sorot) = (sembunyi, sorot));
    info(hwnd, INFO_SARING, hasil.map(|()| "Tersimpan."));
}

/// Kotak kunci yang kosong berarti memakai kunci yang sudah tersimpan.
fn simpan_kunci(hwnd: HWND, dipakai: bool) -> std::result::Result<(), &'static str> {
    let isian = baca_teks(anak(hwnd, KUNCI));
    if isian.trim().is_empty() {
        return if dipakai && !punya_kunci() { Err("Isi kunci dulu. Belum punya? Klik Buat kunci.") } else { Ok(()) };
    }
    let kunci = kunci::periksa(&isian).ok_or("Kunci tidak benar. Salin ulang dari Euler Stream.")?;
    kunci::simpan(kunci).map_err(|_| "Kunci tidak bisa disimpan di Windows.")?;
    ubah_isi(|isi| {
        isi.punya_kunci = true;
        isi.mengisi = true;
    });
    tulis(hwnd, KUNCI, "");
    ubah_isi(|isi| isi.mengisi = false);
    Ok(())
}

fn punya_kunci() -> bool {
    ISI.get().is_some_and(|isi| isi.punya_kunci)
}

fn hapus_kunci(hwnd: HWND) {
    let hasil = kunci::hapus().map_err(|_| "Kunci tidak bisa dihapus dari Windows.".to_owned());
    if hasil.is_ok() {
        ubah_isi(|isi| isi.punya_kunci = false);
        // Tanpa kunci, channel ini tidak bisa dipakai, jadi sambungannya ikut diputus.
        let _ = jendela::ubah_setelan(false, |s| s.atur_channel(Platform::TikTok, String::new()));
        isi_dari_setelan(hwnd);
    }
    info(hwnd, INFO_TIKTOK, hasil.map(|()| "Kunci dihapus dari PC ini. TikTok dimatikan."));
}

fn ubah(hwnd: HWND, kerja: impl FnOnce(&mut Setelan)) {
    let hasil = jendela::ubah_setelan(false, kerja);
    segarkan(hwnd);
    let id = match ISI.get().map(|isi| isi.tab) {
        Some(1) => INFO_TAMPILAN,
        Some(3) => INFO_TIKTOK,
        Some(4) => INFO_SARING,
        _ => INFO,
    };
    if id == INFO_TAMPILAN || hasil.is_err() {
        info(hwnd, id, hasil.map(|()| ""));
    }
}

fn ganti_tombol(hwnd: HWND, id: i32) {
    let Some(huruf) = baca_teks(anak(hwnd, id)).chars().next() else { return };
    let huruf = huruf.to_ascii_uppercase();
    let lain = baca_teks(anak(hwnd, TOMBOL_TAMPIL + TOMBOL_GESER - id)).chars().next();
    if !huruf.is_ascii_alphanumeric() {
        info(hwnd, INFO_TAMPILAN, Err("Pakai satu huruf atau angka.".into()));
    } else if lain.is_some_and(|l| l.eq_ignore_ascii_case(&huruf)) {
        info(hwnd, INFO_TAMPILAN, Err("Huruf ini sudah dipakai tombol satunya.".into()));
    } else {
        ubah(hwnd, |s| if id == TOMBOL_TAMPIL { s.tombol_tampil = huruf } else { s.tombol_geser = huruf });
    }
}

fn perintah(hwnd: HWND, id: i32, kejadian: u32) {
    if kejadian == EN_CHANGE {
        if ISI.get().is_none_or(|isi| isi.mengisi) {
            return;
        }
        match id {
            ISIAN..=33 => {
                ubah_isi(|isi| isi.salah[(id - ISIAN) as usize] = false);
                tulis(hwnd, INFO, "");
                tulis(hwnd, INFO_TIKTOK, "");
                segarkan(hwnd);
            }
            KUNCI => tulis(hwnd, INFO_TIKTOK, ""),
            KATA_SEMBUNYI | KATA_SOROT => tulis(hwnd, INFO_SARING, ""),
            TOMBOL_TAMPIL | TOMBOL_GESER => ganti_tombol(hwnd, id),
            _ => {}
        }
        return;
    }
    if kejadian != BN_CLICKED {
        return;
    }
    let geser_pilihan = |lama: u32, langkah: isize| {
        // Nilai di luar daftar dianggap yang terdekat di atasnya.
        let kini = PILIHAN_HILANG.iter().position(|p| *p == 0 || (lama != 0 && *p >= lama)).unwrap_or(5);
        let kini = if lama == 0 { 5 } else { kini };
        PILIHAN_HILANG[kini.saturating_add_signed(langkah).min(5)]
    };
    match id {
        SIMPAN if ISI.get().is_some_and(|isi| isi.tab == 0 || isi.tab == 3) => simpan_channel(hwnd),
        SIMPAN if ISI.get().is_some_and(|isi| isi.tab == 4) => simpan_saring(hwnd),
        SIMPAN_SARING => simpan_saring(hwnd),
        BOT => ubah(hwnd, |s| s.sembunyi_bot = !s.sembunyi_bot),
        SUARA => ubah(hwnd, |s| s.suara = Suara::Mati),
        124 => ubah(hwnd, |s| s.suara = Suara::Sorot),
        125 => ubah(hwnd, |s| s.suara = Suara::Semua),
        SIMPAN_TIKTOK => simpan_channel(hwnd),
        HAPUS_KUNCI => hapus_kunci(hwnd),
        TUTUP => {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        TAB..=14 => pilih_tab(id - TAB),
        LIHAT..=53 => ubah(hwnd, |s| s.balik_terlihat(Platform::SEMUA[(id - LIHAT) as usize])),
        CHAT => ubah(hwnd, |s| s.chat_aktif = !s.chat_aktif),
        GELEMBUNG => ubah(hwnd, |s| s.gaya = Gaya::Gelembung),
        PANEL => ubah(hwnd, |s| s.gaya = Gaya::Panel),
        TEMA => ubah(hwnd, |s| s.tema = Tema::Otomatis),
        97 => ubah(hwnd, |s| s.tema = Tema::Terang),
        98 => ubah(hwnd, |s| s.tema = Tema::Gelap),
        HURUF => ubah(hwnd, |s| s.huruf -= 1.0),
        83 => ubah(hwnd, |s| s.huruf += 1.0),
        GELAP => ubah(hwnd, |s| s.gelap = ((s.gelap * 10.0).round() - 1.0) / 10.0),
        86 => ubah(hwnd, |s| s.gelap = ((s.gelap * 10.0).round() + 1.0) / 10.0),
        HILANG => ubah(hwnd, |s| s.hilang_detik = geser_pilihan(s.hilang_detik, -1)),
        89 => ubah(hwnd, |s| s.hilang_detik = geser_pilihan(s.hilang_detik, 1)),
        CONTOH => jendela::perintah(Perintah::Contoh),
        GESER => jendela::perintah(Perintah::Geser),
        BUKA_GITHUB | DONASI | BUAT_KUNCI => {
            let link = match id {
                DONASI => LINK_DONASI,
                BUAT_KUNCI => LINK_KUNCI,
                _ => GITHUB,
            };
            unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(link), None, None, SW_SHOWNORMAL) };
        }
        _ => {}
    }
}

/// Pembesaran saat menggambar, supaya tepinya halus setelah dikecilkan.
const KALI: i32 = 4;

/// Kotak bersudut tumpul. GDI tidak menghaluskan tepi, jadi digambar 4 kali lebih besar lalu dikecilkan.
/// `hiasan` menggambar di atas kotak, dalam ukuran yang sudah dibesarkan.
#[allow(clippy::too_many_arguments)]
fn kotak_tumpul(
    hdc: HDC,
    r: &RECT,
    sudut: i32,
    tebal: i32,
    isi: u32,
    tepi: u32,
    luar: u32,
    hiasan: impl FnOnce(HDC, i32, i32),
) {
    let (l, t) = (r.right - r.left, r.bottom - r.top);
    let (lb, tb) = (l * KALI, t * KALI);
    unsafe {
        let memori = CreateCompatibleDC(Some(hdc));
        let gambar = CreateCompatibleBitmap(hdc, lb, tb);
        let gambar_lama = SelectObject(memori, gambar.into());
        let pena_lama = SelectObject(memori, GetStockObject(NULL_PEN));
        let kuas = CreateSolidBrush(bgr(luar));
        FillRect(memori, &RECT { left: 0, top: 0, right: lb, bottom: tb }, kuas);
        let _ = DeleteObject(kuas.into());
        for (rgb, masuk) in [(tepi, 0), (isi, tebal * KALI)] {
            let kuas = CreateSolidBrush(bgr(rgb));
            let kuas_lama = SelectObject(memori, kuas.into());
            let lengkung = (sudut * KALI - masuk).max(0) * 2;
            // Tanpa garis tepi, RoundRect berhenti satu piksel lebih awal.
            let _ = RoundRect(memori, masuk, masuk, lb - masuk + 1, tb - masuk + 1, lengkung, lengkung);
            SelectObject(memori, kuas_lama);
            let _ = DeleteObject(kuas.into());
        }
        hiasan(memori, lb, tb);
        let cara_lama = SetStretchBltMode(hdc, HALFTONE);
        let _ = SetBrushOrgEx(hdc, 0, 0, None);
        let _ = StretchBlt(hdc, r.left, r.top, l, t, Some(memori), 0, 0, lb, tb, SRCCOPY);
        SetStretchBltMode(hdc, STRETCH_BLT_MODE(cara_lama));
        SelectObject(memori, pena_lama);
        SelectObject(memori, gambar_lama);
        let _ = DeleteObject(gambar.into());
        let _ = DeleteDC(memori);
    }
}

/// Mata terbuka, atau mata tercoret kalau chat disembunyikan.
fn gambar_mata(hdc: HDC, lebar: i32, tinggi: i32, skala: f32, terbuka: bool, garis: u32, latar: u32) {
    let satuan = skala * KALI as f32;
    let px = |n: f32| (n * satuan).round() as i32;
    let titik = |x: f32, y: f32| POINT { x: lebar / 2 + px(x), y: tinggi / 2 + px(y) };
    let dengan_pena = |tebal: f32, rgb: u32, kerja: &dyn Fn()| unsafe {
        let pena = CreatePen(PS_SOLID, px(tebal), bgr(rgb));
        let lama = SelectObject(hdc, pena.into());
        kerja();
        SelectObject(hdc, lama);
        let _ = DeleteObject(pena.into());
    };
    let coret = || unsafe {
        let _ = Polyline(hdc, &[titik(-8.0, 7.0), titik(8.0, -7.0)]);
    };
    dengan_pena(1.8, garis, &|| unsafe {
        let kelopak = [
            titik(-10.0, 0.0),
            titik(-5.0, -8.0),
            titik(5.0, -8.0),
            titik(10.0, 0.0),
            titik(5.0, 8.0),
            titik(-5.0, 8.0),
            titik(-10.0, 0.0),
        ];
        let _ = PolyBezier(hdc, &kelopak);
        let kuas = CreateSolidBrush(bgr(garis));
        let lama = SelectObject(hdc, kuas.into());
        let (a, b) = (titik(-2.4, -2.4), titik(2.4, 2.4));
        let _ = Ellipse(hdc, a.x, a.y, b.x, b.y);
        SelectObject(hdc, lama);
        let _ = DeleteObject(kuas.into());
    });
    if !terbuka {
        // Celah di sekitar coretan supaya jelas terpisah dari matanya.
        dengan_pena(5.4, latar, &coret);
        dengan_pena(2.0, garis, &coret);
    }
}

fn gambar_tombol(isi: &Isi, d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as i32;
    let palet = isi.palet();
    let ditekan = d.itemState.0 & ODS_SELECTED.0 != 0;
    let setelan = jendela::salinan().map(|(s, _)| s).unwrap_or_default();
    let tab = (TAB..=TAB + 4).contains(&id);
    let utama =
        matches!(id, SIMPAN | SIMPAN_TIKTOK | SIMPAN_SARING | CONTOH | BUKA_GITHUB) || (tab && id == TAB + isi.tab);
    let terpilih = match id {
        CHAT => setelan.chat_aktif,
        BOT => setelan.sembunyi_bot,
        SUARA => setelan.suara == Suara::Mati,
        124 => setelan.suara == Suara::Sorot,
        125 => setelan.suara == Suara::Semua,
        GELEMBUNG => setelan.gaya == Gaya::Gelembung,
        PANEL => setelan.gaya == Gaya::Panel,
        TEMA => setelan.tema == Tema::Otomatis,
        97 => setelan.tema == Tema::Terang,
        98 => setelan.tema == Tema::Gelap,
        // Ditebalkan saat chat disembunyikan, supaya mudah ditemukan.
        LIHAT..=53 => !setelan.terlihat(Platform::SEMUA[(id - LIHAT) as usize]),
        _ => false,
    };
    let latar = match (utama, ditekan) {
        (true, true) => KUNING_TEKAN,
        (true, false) => KUNING,
        (false, true) => palet.tombol_tekan,
        (false, false) => palet.tombol,
    };
    let mut r = d.rcItem;
    let tepi = match (utama, terpilih) {
        (true, _) => HITAM,
        (false, true) => palet.teks,
        (false, false) => palet.tepi,
    };
    let sudut = (SUDUT * isi.skala).round() as i32;
    let mata = (LIHAT..LIHAT + 5).contains(&id);
    kotak_tumpul(d.hDC, &d.rcItem, sudut, if terpilih { 2 } else { 1 }, latar, tepi, palet.latar, |hdc, l, t| {
        if mata {
            let garis = if terpilih { palet.awas } else { palet.teks };
            gambar_mata(hdc, l, t, isi.skala, !terpilih, garis, latar);
        }
    });
    unsafe {
        SelectObject(d.hDC, if utama || terpilih { isi.tebal } else { isi.huruf }.into());
        SetBkMode(d.hDC, TRANSPARENT);
        SetTextColor(d.hDC, bgr(if utama { HITAM } else { palet.teks }));
        if !mata {
            let mut teks: Vec<u16> = baca_teks(d.hwndItem).encode_utf16().collect();
            DrawTextW(d.hDC, &mut teks, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        if (d.itemState.0 & ODS_FOCUS.0 != 0) && !(d.itemState.0 & ODS_NOFOCUSRECT.0 != 0) {
            let mut fokus = d.rcItem;
            let _ = InflateRect(&mut fokus, -4, -4);
            let _ = DrawFocusRect(d.hDC, &fokus);
        }
    }
}

extern "system" fn proses(hwnd: HWND, pesan: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(isi) = ISI.get().filter(|isi| isi.hwnd == hwnd) else {
        return unsafe { DefWindowProcW(hwnd, pesan, w, l) };
    };
    match pesan {
        PESAN_SEGARKAN => segarkan(hwnd),
        WM_COMMAND => perintah(hwnd, (w.0 & 0xFFFF) as i32, (w.0 >> 16) as u32 & 0xFFFF),
        WM_DRAWITEM => {
            // Windows menjamin l menunjuk ke DRAWITEMSTRUCT selama pesan ini.
            gambar_tombol(&isi, unsafe { &*(l.0 as *const DRAWITEMSTRUCT) });
            return LRESULT(1);
        }
        WM_ERASEBKGND => unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(hwnd, &mut r);
            let hdc = HDC(w.0 as *mut _);
            FillRect(hdc, &r, isi.kuas_latar);
            // Bingkai kotak isian digambar di sini supaya warnanya ikut tema.
            let palet = isi.palet();
            let sudut = (SUDUT * isi.skala).round() as i32;
            let px = |n: i32| (n as f32 * isi.skala).round() as i32;
            for (_, tab, jenis, _, x, y, l, t) in daftar_kontrol() {
                if jenis == Jenis::Isian && tab == isi.tab {
                    let r =
                        RECT { left: px(x) - 1, top: px(y) - 1, right: px(x) + px(l) + 1, bottom: px(y) + px(t) + 1 };
                    kotak_tumpul(hdc, &r, sudut, 1, palet.isian, palet.tepi, palet.latar, |_, _, _| ());
                }
            }
            return LRESULT(1);
        },
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => unsafe {
            let hdc = HDC(w.0 as *mut _);
            let id = GetDlgCtrlID(HWND(l.0 as *mut _));
            let warna = match id {
                KET..=44 => isi.palet().warna(isi.peran_ket[(id - KET) as usize]),
                INFO | INFO_TAMPILAN | INFO_TIKTOK | INFO_SARING => isi.palet().warna(isi.peran_info),
                _ => isi.palet().teks,
            };
            let isian = pesan == WM_CTLCOLOREDIT;
            SetTextColor(hdc, bgr(warna));
            SetBkColor(hdc, bgr(if isian { isi.palet().isian } else { isi.palet().latar }));
            return LRESULT(if isian { isi.kuas_isian } else { isi.kuas_latar }.0 as isize);
        },
        WM_SETTINGCHANGE => terapkan_tema(),
        WM_DPICHANGED => unsafe {
            // Windows menjamin l menunjuk ke RECT ukuran yang disarankan.
            let r = *(l.0 as *const RECT);
            let skala = (w.0 & 0xFFFF) as f32 / 96.0;
            ubah_isi(|isi| {
                isi.skala = skala;
                isi.huruf = buat_huruf(skala, 14.0, 400);
                isi.kecil = buat_huruf(skala, 12.5, 400);
                isi.tebal = buat_huruf(skala, 14.0, 600);
            });
            let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER);
            tata_letak();
            for huruf in [isi.huruf, isi.kecil, isi.tebal] {
                let _ = DeleteObject(huruf.into());
            }
        },
        WM_NCDESTROY => {
            ISI.set(None);
            for benda in
                [isi.huruf.into(), isi.kecil.into(), isi.tebal.into(), isi.kuas_latar.into(), isi.kuas_isian.into()]
            {
                let _ = unsafe { DeleteObject(benda) };
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, pesan, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_tersembunyi_tidak_tampak_sehat() {
        let tulisan = |terlihat| tulisan_status(Platform::YouTube, Some(&Status::Tersambung), terlihat);
        assert_eq!(tulisan(true), (Peran::Benar, "Tersambung.".into()));
        assert_eq!(tulisan(false), (Peran::Awas, "Tersambung, tapi chat disembunyikan.".into()));
    }
}
