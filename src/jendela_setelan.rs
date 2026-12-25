//! Jendela setelan dengan kontrol asli Windows, supaya app tetap kecil.
//! Tab Tampilan langsung berlaku. Tab Channel berlaku setelah tombol kuning ditekan.

use std::cell::Cell;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::SS_NOPREFIX;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

use yapis_overlay::konektor::periksa_channel;
use yapis_overlay::pesan::{Platform, Status};
use yapis_overlay::setelan::{Gaya, Setelan};
use yapis_overlay::warna::{HITAM, KUNING, PUTIH_KERTAS};

use crate::jendela;
use crate::tray::Perintah;

const KELAS: PCWSTR = w!("YapisSetelan");
const GITHUB: &str = "https://github.com/FeryEka/yapis-overlay";
const PESAN_SEGARKAN: u32 = WM_APP + 1;
const LEBAR: i32 = 400;
const TINGGI: i32 = 408;

const MERAH: u32 = 0xB3261E;
const HIJAU: u32 = 0x1E6B34;
const ABU: u32 = 0x5C5C56;
const GARIS: u32 = 0xD8D8D2;
const KUNING_TEKAN: u32 = 0xEAE500;

const SIMPAN: i32 = 1; // IDOK, jadi ikut tombol Enter
const TUTUP: i32 = 2; // IDCANCEL, jadi ikut tombol Esc
const TAB: i32 = 10;
const JUDUL: i32 = 20;
const ISIAN: i32 = 30;
const KET: i32 = 40;
const LIHAT: i32 = 50;
const INFO: i32 = 60;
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
const BUKA_GITHUB: i32 = 100;

const PLATFORM: [Platform; 3] = [Platform::YouTube, Platform::Twitch, Platform::Kick];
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
    kertas: HBRUSH,
    putih: HBRUSH,
    /// Isian yang salah tetap menampilkan sebabnya sampai diketik ulang.
    salah: [bool; 3],
    warna_ket: [u32; 3],
    warna_info: u32,
    /// Sedang mengisi kotak dari kode, bukan dari pengguna.
    mengisi: bool,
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
        (TAB, SEMUA_TAB, Tombol, "Channel", 20, 16, 120, 32),
        (TAB + 1, SEMUA_TAB, Tombol, "Tampilan", 140, 16, 120, 32),
        (TAB + 2, SEMUA_TAB, Tombol, "Tentang", 260, 16, 120, 32),
    ];
    for (i, nama) in ["YouTube", "Twitch", "Kick"].into_iter().enumerate() {
        let (i, y) = (i as i32, 64 + i as i32 * 84);
        k.push((JUDUL + i, 0, Tebal, nama, 20, y + 3, 150, 20));
        k.push((ISIAN + i, 0, Isian, "", 20, y + 26, 230, 26));
        k.push((LIHAT + i, 0, Tombol, "", 258, y + 24, 122, 30));
        k.push((KET + i, 0, Kecil, "", 20, y + 57, 360, 18));
    }
    k.extend([
        (SIMPAN, 0, Tombol, "Simpan dan sambungkan", 20, 322, 210, 36),
        (INFO, 0, Kecil, "", 20, 368, 360, 34),
        (70, 1, Tebal, "Gaya", 20, 70, 150, 20),
        (GELEMBUNG, 1, Tombol, "Gelembung", 170, 64, 102, 30),
        (PANEL, 1, Tombol, "Panel", 278, 64, 102, 30),
        (71, 1, Tebal, "Ukuran huruf", 20, 110, 150, 20),
        (72, 1, Tebal, "Gelap latar", 20, 150, 150, 20),
        (73, 1, Tebal, "Pesan hilang", 20, 190, 150, 20),
        (74, 1, Tebal, "Sembunyi / tampil", 20, 232, 150, 20),
        (75, 1, Teks, "Ctrl + Alt +", 236, 232, 90, 20),
        (TOMBOL_TAMPIL, 1, Isian, "", 338, 229, 42, 26),
        (76, 1, Tebal, "Geser / kunci", 20, 268, 150, 20),
        (77, 1, Teks, "Ctrl + Alt +", 236, 268, 90, 20),
        (TOMBOL_GESER, 1, Isian, "", 338, 265, 42, 26),
        (CONTOH, 1, Tombol, "Tampilkan pesan contoh", 20, 322, 210, 36),
        (GESER, 1, Tombol, "Geser overlay", 240, 322, 140, 36),
        (INFO_TAMPILAN, 1, Kecil, "", 20, 368, 360, 34),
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
            "Bukan app resmi YouTube, Twitch, atau Kick. Chat bisa berhenti kalau mereka mengubah situsnya.",
            20,
            222,
            360,
            44,
        ),
        (115, 2, Kecil, "© 2026 RykaraLabs. Lisensi MIT.", 20, 280, 360, 18),
        (BUKA_GITHUB, 2, Tombol, "Buka halaman GitHub", 20, 322, 210, 36),
    ]);
    for (awal, y) in [(HURUF, 104), (GELAP, 144), (HILANG, 184)] {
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
            kertas: CreateSolidBrush(bgr(PUTIH_KERTAS)),
            putih: CreateSolidBrush(bgr(0xFFFFFF)),
            salah: [false; 3],
            warna_ket: [ABU; 3],
            warna_info: ABU,
            mengisi: true,
        }));
        for (id, _, jenis, teks, ..) in daftar_kontrol() {
            let (kelas, gaya) = match jenis {
                Jenis::Isian => (w!("EDIT"), WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32)),
                Jenis::Tombol => (w!("BUTTON"), WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32)),
                _ => (w!("STATIC"), WINDOW_STYLE(SS_NOPREFIX.0)),
            };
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
                let batas = if id >= TOMBOL_TAMPIL { 1 } else { 200 };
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
        isi_dari_setelan(hwnd);
        pilih_tab(0);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(anak(hwnd, ISIAN)));
    }
    Ok(())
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
            let _ = SetWindowPos(kontrol, None, px(x), px(y), px(l), px(t), SWP_NOZORDER | SWP_NOACTIVATE);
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
    (0..3).for_each(|i| warnai(isi.hwnd, TAB + i));
}

fn isi_dari_setelan(hwnd: HWND) {
    let Some((s, _)) = jendela::salinan() else { return };
    ubah_isi(|isi| isi.mengisi = true);
    for (i, p) in (0..).zip(PLATFORM) {
        tulis(hwnd, ISIAN + i, s.channel(p));
    }
    tulis(hwnd, TOMBOL_TAMPIL, &s.tombol_tampil.to_string());
    tulis(hwnd, TOMBOL_GESER, &s.tombol_geser.to_string());
    ubah_isi(|isi| isi.mengisi = false);
    segarkan(hwnd);
}

/// Menyamakan tulisan dan tombol dengan keadaan sekarang.
fn segarkan(hwnd: HWND) {
    let Some((s, status)) = jendela::salinan() else { return };
    for (i, p) in (0..).zip(PLATFORM) {
        tulis(hwnd, LIHAT + i, if s.terlihat(p) { "Chat tampil" } else { "Chat sembunyi" });
        warnai(hwnd, LIHAT + i);
        if ISI.get().is_some_and(|isi| isi.salah[i as usize]) {
            continue;
        }
        let (warna, teks) = match status.iter().find(|(q, _)| *q == p).map(|(_, k)| k) {
            None if p == Platform::YouTube => (ABU, "Contoh: @namachannel. Kosongkan kalau tidak dipakai.".into()),
            None => (ABU, "Contoh: namachannel. Kosongkan kalau tidak dipakai.".into()),
            Some(Status::Menyambung) => (ABU, "Menyambung...".into()),
            Some(Status::Tersambung) => (HIJAU, "Tersambung.".into()),
            Some(Status::BelumLive) => (ABU, "Belum live. Dicek lagi otomatis.".into()),
            Some(Status::Gagal(sebab)) => (MERAH, format!("Gagal: {sebab}")),
        };
        keterangan(hwnd, i as usize, warna, &teks);
    }
    for id in [GELEMBUNG, PANEL] {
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

fn keterangan(hwnd: HWND, i: usize, warna: u32, teks: &str) {
    let lama = ISI.get().map(|isi| isi.warna_ket[i]);
    ubah_isi(|isi| isi.warna_ket[i] = warna);
    tulis(hwnd, KET + i as i32, teks);
    if lama != Some(warna) {
        warnai(hwnd, KET + i as i32);
    }
}

fn info(hwnd: HWND, id: i32, hasil: std::result::Result<&str, String>) {
    let (warna, teks) = match hasil {
        Ok(teks) => (HIJAU, teks.to_owned()),
        Err(salah) => (MERAH, salah),
    };
    ubah_isi(|isi| isi.warna_info = warna);
    tulis(hwnd, id, &teks);
    warnai(hwnd, id);
}

fn simpan_channel(hwnd: HWND) {
    let mut nama = Vec::new();
    let mut pertama_salah = None;
    for (i, p) in (0..).zip(PLATFORM) {
        match periksa_channel(p, &baca_teks(anak(hwnd, ISIAN + i))) {
            Ok(isi) => {
                ubah_isi(|x| x.salah[i as usize] = false);
                nama.push((p, isi));
            }
            Err(sebab) => {
                ubah_isi(|x| x.salah[i as usize] = true);
                keterangan(hwnd, i as usize, MERAH, sebab);
                pertama_salah.get_or_insert(ISIAN + i);
            }
        }
    }
    if let Some(id) = pertama_salah {
        info(hwnd, INFO, Err("Belum disimpan. Perbaiki tulisan merah dulu.".into()));
        let _ = unsafe { SetFocus(Some(anak(hwnd, id))) };
        return;
    }
    let hasil = jendela::ubah_setelan(true, |s| nama.into_iter().for_each(|(p, isi)| s.atur_channel(p, isi)));
    isi_dari_setelan(hwnd);
    info(hwnd, INFO, hasil.map(|()| "Tersimpan. Jendela ini boleh ditutup, overlay tetap jalan."));
}

fn ubah(hwnd: HWND, kerja: impl FnOnce(&mut Setelan)) {
    let hasil = jendela::ubah_setelan(false, kerja);
    segarkan(hwnd);
    if ISI.get().is_some_and(|isi| isi.tab == 1) {
        info(hwnd, INFO_TAMPILAN, hasil.map(|()| ""));
    } else if hasil.is_err() {
        info(hwnd, INFO, hasil.map(|()| ""));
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
            ISIAN..=32 => {
                ubah_isi(|isi| isi.salah[(id - ISIAN) as usize] = false);
                tulis(hwnd, INFO, "");
                segarkan(hwnd);
            }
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
        SIMPAN if ISI.get().is_some_and(|isi| isi.tab == 0) => simpan_channel(hwnd),
        TUTUP => {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        TAB..=12 => pilih_tab(id - TAB),
        LIHAT..=52 => ubah(hwnd, |s| s.balik_terlihat(PLATFORM[(id - LIHAT) as usize])),
        GELEMBUNG => ubah(hwnd, |s| s.gaya = Gaya::Gelembung),
        PANEL => ubah(hwnd, |s| s.gaya = Gaya::Panel),
        HURUF => ubah(hwnd, |s| s.huruf -= 1.0),
        83 => ubah(hwnd, |s| s.huruf += 1.0),
        GELAP => ubah(hwnd, |s| s.gelap = ((s.gelap * 10.0).round() - 1.0) / 10.0),
        86 => ubah(hwnd, |s| s.gelap = ((s.gelap * 10.0).round() + 1.0) / 10.0),
        HILANG => ubah(hwnd, |s| s.hilang_detik = geser_pilihan(s.hilang_detik, -1)),
        89 => ubah(hwnd, |s| s.hilang_detik = geser_pilihan(s.hilang_detik, 1)),
        CONTOH => jendela::perintah(Perintah::Contoh),
        GESER => jendela::perintah(Perintah::Geser),
        BUKA_GITHUB => {
            unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(GITHUB), None, None, SW_SHOWNORMAL) };
        }
        _ => {}
    }
}

fn gambar_tombol(isi: &Isi, d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as i32;
    let ditekan = d.itemState.0 & ODS_SELECTED.0 != 0;
    let setelan = jendela::salinan().map(|(s, _)| s).unwrap_or_default();
    let tab = (TAB..=TAB + 2).contains(&id);
    let utama = matches!(id, SIMPAN | CONTOH | BUKA_GITHUB) || (tab && id == TAB + isi.tab);
    let terpilih = match id {
        GELEMBUNG => setelan.gaya == Gaya::Gelembung,
        PANEL => setelan.gaya == Gaya::Panel,
        LIHAT..=52 => setelan.terlihat(PLATFORM[(id - LIHAT) as usize]),
        _ => false,
    };
    let latar = match (utama, ditekan) {
        (true, true) => KUNING_TEKAN,
        (true, false) => KUNING,
        (false, true) => GARIS,
        (false, false) => 0xFFFFFF,
    };
    let mut r = d.rcItem;
    let kuas = |rgb: u32, kerja: &mut dyn FnMut(HBRUSH)| unsafe {
        let k = CreateSolidBrush(bgr(rgb));
        kerja(k);
        let _ = DeleteObject(k.into());
    };
    unsafe {
        kuas(latar, &mut |k| {
            FillRect(d.hDC, &d.rcItem, k);
        });
        kuas(if terpilih || utama { HITAM } else { 0x8A8A83 }, &mut |k| {
            FrameRect(d.hDC, &d.rcItem, k);
            if terpilih {
                let mut dalam = d.rcItem;
                let _ = InflateRect(&mut dalam, -1, -1);
                FrameRect(d.hDC, &dalam, k);
            }
        });
        SelectObject(d.hDC, if utama || terpilih { isi.tebal } else { isi.huruf }.into());
        SetBkMode(d.hDC, TRANSPARENT);
        SetTextColor(d.hDC, bgr(HITAM));
        let mut teks: Vec<u16> = baca_teks(d.hwndItem).encode_utf16().collect();
        DrawTextW(d.hDC, &mut teks, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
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
            FillRect(HDC(w.0 as *mut _), &r, isi.kertas);
            return LRESULT(1);
        },
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => unsafe {
            let hdc = HDC(w.0 as *mut _);
            let id = GetDlgCtrlID(HWND(l.0 as *mut _));
            let warna = match id {
                KET..=42 => isi.warna_ket[(id - KET) as usize],
                INFO | INFO_TAMPILAN => isi.warna_info,
                _ => HITAM,
            };
            let isian = pesan == WM_CTLCOLOREDIT;
            SetTextColor(hdc, bgr(warna));
            SetBkColor(hdc, bgr(if isian { 0xFFFFFF } else { PUTIH_KERTAS }));
            return LRESULT(if isian { isi.putih } else { isi.kertas }.0 as isize);
        },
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
            for benda in [isi.huruf.into(), isi.kecil.into(), isi.tebal.into(), isi.kertas.into(), isi.putih.into()] {
                let _ = unsafe { DeleteObject(benda) };
            }
        }
        _ => return unsafe { DefWindowProcW(hwnd, pesan, w, l) },
    }
    LRESULT(0)
}
