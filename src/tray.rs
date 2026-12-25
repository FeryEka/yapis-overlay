//! Ikon di dekat jam, menu, dan pemberitahuan singkat.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

pub const PESAN_TRAY: u32 = WM_APP + 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perintah {
    Geser = 1,
    Tampil,
    Contoh,
    Chat,
    Setelan,
    Keluar,
}

impl Perintah {
    const SEMUA: [Self; 6] = [Self::Geser, Self::Tampil, Self::Contoh, Self::Chat, Self::Setelan, Self::Keluar];
}

pub struct Tray {
    hwnd: HWND,
    ikon: HICON,
}

fn salin(teks: &str, tujuan: &mut [u16]) {
    let muat = tujuan.len() - 1;
    tujuan.fill(0);
    for (t, a) in tujuan.iter_mut().zip(teks.encode_utf16().take(muat)) {
        *t = a;
    }
}

impl Tray {
    pub fn baru(hwnd: HWND) -> Result<Self> {
        let tray = Self { hwnd, ikon: Self::muat_ikon()? };
        tray.pasang();
        Ok(tray)
    }

    fn muat_ikon() -> Result<HICON> {
        unsafe {
            let modul = GetModuleHandleW(None)?;
            let sisi = GetSystemMetrics(SM_CXSMICON);
            // Nomor 1 dipasang oleh build.rs.
            let nomor = PCWSTR(std::ptr::without_provenance(1));
            Ok(HICON(LoadImageW(Some(modul.into()), nomor, IMAGE_ICON, sisi, sisi, LR_DEFAULTCOLOR)?.0))
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }
    }

    /// Dipanggil lagi kalau Explorer dimulai ulang.
    pub fn pasang(&self) {
        let mut data = self.data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = PESAN_TRAY;
        data.hIcon = self.ikon;
        salin("Yapis Overlay", &mut data.szTip);
        let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    }

    pub fn kabari(&self, teks: &str) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO;
        salin("Yapis Overlay", &mut data.szInfoTitle);
        salin(teks, &mut data.szInfo);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.ikon);
        }
    }
}

/// Menampilkan menu dan menunggu pilihan. Jangan dipanggil sambil memegang data aplikasi,
/// karena Windows tetap mengirim pesan lain selama menu terbuka.
pub fn menu(hwnd: HWND, geser: bool, tampil: bool, chat: bool, tombol: (char, char)) -> Option<Perintah> {
    let (o, l) = tombol;
    let pilihan = |p| match p {
        Perintah::Geser if geser => format!("Kunci overlay\tCtrl+Alt+{l}"),
        Perintah::Geser => format!("Geser overlay\tCtrl+Alt+{l}"),
        Perintah::Tampil if tampil => format!("Sembunyikan\tCtrl+Alt+{o}"),
        Perintah::Tampil => format!("Tampilkan\tCtrl+Alt+{o}"),
        Perintah::Contoh => "Tampilkan pesan contoh".into(),
        Perintah::Chat if chat => "Tutup jendela chat".into(),
        Perintah::Chat => "Buka jendela chat".into(),
        Perintah::Setelan => "Setelan".into(),
        Perintah::Keluar => "Keluar".into(),
    };
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for p in Perintah::SEMUA {
            if p == Perintah::Keluar {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            }
            let _ = AppendMenuW(menu, MF_STRING, p as usize, &HSTRING::from(pilihan(p)));
        }
        let mut kursor = POINT::default();
        let _ = GetCursorPos(&mut kursor);
        // Tanpa ini menu tidak tertutup saat klik di tempat lain.
        let _ = SetForegroundWindow(hwnd);
        let dipilih =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, kursor.x, kursor.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        Perintah::SEMUA.into_iter().find(|p| *p as i32 == dipilih.0)
    }
}
