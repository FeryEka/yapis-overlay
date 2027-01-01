//! Mengunduh gambar emote di satu thread, lalu mengecilkannya. Emote bergerak diambil
//! gambar pertamanya saja supaya overlay tidak perlu menggambar terus-menerus.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

use crate::konektor::Bangunkan;
use crate::pesan::{Gambar, Kejadian};

const TINGGI: u32 = 56;
const LEBAR_MAKSIMAL: u32 = TINGGI * 4;
const SISI_ASLI_MAKSIMAL: u32 = 2048;
const BATAS_UNDUH: u64 = 2 * 1024 * 1024;

/// Hanya server gambar milik platform. Alamat lain dari isi chat tidak pernah dibuka.
fn alamat_aman(url: &str) -> bool {
    let Some(sisa) = url.strip_prefix("https://") else { return false };
    let tuan = sisa.split(['/', '?', '#']).next().unwrap_or("");
    matches!(tuan, "static-cdn.jtvnw.net" | "files.kick.com")
        || [".ggpht.com", ".googleusercontent.com", ".tiktokcdn.com", ".tiktokcdn-us.com"]
            .iter()
            .any(|a| tuan.ends_with(a))
            && tuan.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Mengembalikan pengirim alamat emote. Thread berhenti saat pengirimnya dibuang.
pub fn mulai(kirim: Sender<Kejadian>, bangunkan: Bangunkan) -> Sender<String> {
    let (minta, antrean) = channel();
    let _ = thread::Builder::new()
        .name("Emote".into())
        .stack_size(512 * 1024)
        .spawn(move || jalan(antrean, kirim, bangunkan));
    minta
}

fn jalan(antrean: Receiver<String>, kirim: Sender<Kejadian>, bangunkan: Bangunkan) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let klien = ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build(),
        )
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .user_agent("yapis-overlay")
        .build()
        .new_agent();
    for url in antrean {
        let gambar = ambil(&klien, &url);
        if kirim.send(Kejadian::Emote(url, gambar)).is_err() {
            return;
        }
        bangunkan();
    }
}

fn ambil(klien: &ureq::Agent, url: &str) -> Option<Gambar> {
    if !alamat_aman(url) {
        return None;
    }
    let mut jawaban = klien.get(url).call().ok()?;
    if jawaban.status() != 200 {
        return None;
    }
    let isi = jawaban.body_mut().with_config().limit(BATAS_UNDUH).read_to_vec().ok()?;
    baca(&isi)
}

/// Membaca PNG, GIF, atau JPEG dengan pembaca gambar bawaan Windows.
pub fn baca(isi: &[u8]) -> Option<Gambar> {
    unsafe {
        let pabrik: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let aliran = pabrik.CreateStream().ok()?;
        aliran.InitializeFromMemory(isi).ok()?;
        let pembaca = pabrik.CreateDecoderFromStream(&aliran, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        let asli = pembaca.GetFrame(0).ok()?;
        let (mut l, mut t) = (0, 0);
        asli.GetSize(&mut l, &mut t).ok()?;
        if l == 0 || t == 0 || l > SISI_ASLI_MAKSIMAL || t > SISI_ASLI_MAKSIMAL {
            return None;
        }
        let tinggi = t.min(TINGGI);
        let lebar = (l * tinggi / t).clamp(1, LEBAR_MAKSIMAL);
        let ubah = pabrik.CreateFormatConverter().ok()?;
        ubah.Initialize(
            &asli,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let kecil = pabrik.CreateBitmapScaler().ok()?;
        kecil.Initialize(&ubah, lebar, tinggi, WICBitmapInterpolationModeFant).ok()?;
        let mut titik = vec![0; (lebar * tinggi * 4) as usize];
        kecil.CopyPixels(std::ptr::null(), lebar * 4, &mut titik).ok()?;
        Some(Gambar { lebar, tinggi, titik })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hanya_server_platform() {
        for baik in [
            "https://static-cdn.jtvnw.net/emoticons/v2/25/static/dark/2.0",
            "https://files.kick.com/emotes/1/fullsize",
            "https://yt3.ggpht.com/abc=w48",
            "https://p16-webcast.tiktokcdn.com/a.png",
        ] {
            assert!(alamat_aman(baik), "{baik}");
        }
        for buruk in [
            "http://files.kick.com/a",
            "https://files.kick.com.jahat.test/a",
            "https://files.kick.com@jahat.test/a",
            "https://jahat.test/x.ggpht.com",
            "https://jahattiktokcdn.com/a",
            "https://127.0.0.1/a",
            "file:///C:/a",
            "",
        ] {
            assert!(!alamat_aman(buruk), "{buruk}");
        }
    }

    #[test]
    fn gambar_kecil_dan_data_rusak() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // GIF 1x1 terkecil.
        let gif = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\0!\xf9\x04\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
        let g = baca(gif).unwrap();
        assert_eq!((g.lebar, g.tinggi, g.titik.as_slice()), (1, 1, &[0u8, 0, 255, 255][..]));
        for rusak in [&b""[..], b"bukan gambar", &gif[..14]] {
            assert!(baca(rusak).is_none());
        }
    }
}
