//! Kunci Euler Stream milik pengguna, disimpan di Windows Credential Manager.
//! Tidak pernah ditulis ke file setelan, log, atau layar.

use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::ERROR_NOT_FOUND;
use windows::Win32::Security::Credentials::*;
use windows::core::{PCWSTR, PWSTR, Result, w};

static UJI: AtomicBool = AtomicBool::new(false);

/// Tes memakai tempat terpisah supaya kunci asli pengguna tidak tersentuh.
pub fn pakai_tempat_uji() {
    UJI.store(true, Ordering::Relaxed);
}

fn tempat() -> PCWSTR {
    if UJI.load(Ordering::Relaxed) { w!("YapisOverlay-uji/EulerStream") } else { w!("YapisOverlay/EulerStream") }
}

/// Merapikan kunci yang ditempel. `None` kalau bentuknya jelas salah.
pub fn periksa(isian: &str) -> Option<&str> {
    let kunci = isian.trim();
    ((16..=250).contains(&kunci.len()) && kunci.bytes().all(|b| b.is_ascii_graphic())).then_some(kunci)
}

pub fn baca() -> Option<String> {
    let mut hasil = std::ptr::null_mut();
    unsafe {
        CredReadW(tempat(), CRED_TYPE_GENERIC, None, &mut hasil).ok()?;
        let isi = &*hasil;
        let teks = (!isi.CredentialBlob.is_null()).then(|| {
            let bita = std::slice::from_raw_parts(isi.CredentialBlob, isi.CredentialBlobSize as usize);
            String::from_utf8(bita.to_vec()).ok()
        });
        CredFree(hasil.cast());
        teks.flatten()
    }
}

pub fn simpan(kunci: &str) -> Result<()> {
    let mut isi = kunci.as_bytes().to_vec();
    let data = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(tempat().0.cast_mut()),
        CredentialBlobSize: isi.len() as u32,
        CredentialBlob: isi.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&data, 0) }
}

pub fn hapus() -> Result<()> {
    match unsafe { CredDeleteW(tempat(), CRED_TYPE_GENERIC, None) } {
        Err(salah) if salah.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        lain => lain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simpan_baca_hapus() {
        pakai_tempat_uji();
        hapus().unwrap();
        assert_eq!(baca(), None);
        simpan("kunci-palsu-untuk-uji").unwrap();
        assert_eq!(baca().as_deref(), Some("kunci-palsu-untuk-uji"));
        hapus().unwrap();
        hapus().unwrap();
        assert_eq!(baca(), None);
    }

    #[test]
    fn bentuk_kunci() {
        assert_eq!(periksa("  kunci-palsu-untuk-uji \n"), Some("kunci-palsu-untuk-uji"));
        for salah in ["", "pendek", "ada spasi di tengah kunci"] {
            assert_eq!(periksa(salah), None);
        }
    }
}
