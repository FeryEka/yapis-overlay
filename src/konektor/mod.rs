//! Satu konektor per platform. Tiap konektor jalan di thread sendiri, jadi
//! satu yang rusak tidak mengganggu yang lain.

pub mod kick;
pub mod tiktok;
pub mod twitch;
pub mod youtube;

use std::io::ErrorKind;
use std::net::TcpStream;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::pesan::{Kejadian, Platform, Status};

const TUNGGU_AWAL: Duration = Duration::from_secs(2);
const TUNGGU_MAKSIMAL: Duration = Duration::from_secs(60);
const TUNGGU_BELUM_LIVE: Duration = Duration::from_secs(30);
/// Lebih jarang, karena tiap cek memakan jatah gratis harian pengguna.
const TUNGGU_BELUM_LIVE_TIKTOK: Duration = Duration::from_secs(60);
/// Tidak ada data selama ini: kirim ping. Dua kali berturut-turut: sambung ulang.
const BATAS_SEPI: Duration = Duration::from_secs(60);
const BATAS_BADAN: u64 = 8 * 1024 * 1024;

#[derive(Debug)]
pub enum Salah {
    BelumLive,
    Lain(String),
    /// Overlay sudah ditutup, konektor harus berhenti.
    Selesai,
}

impl<E: std::error::Error> From<E> for Salah {
    fn from(salah: E) -> Self {
        // Pesan asli berbahasa Inggris dan teknis; pengguna cukup tahu akibatnya.
        let teks = salah.to_string();
        match teks.strip_prefix("http status: ") {
            Some(kode) => Salah::Lain(format!("server menolak ({kode})")),
            None => Salah::Lain("koneksi terputus, dicoba lagi otomatis".into()),
        }
    }
}

pub type Hasil<T> = Result<T, Salah>;

/// Dipanggil setelah ada kejadian baru, supaya jendela tidak perlu memeriksa terus-menerus.
pub type Bangunkan = Arc<dyn Fn() + Send + Sync>;

/// Pengirim kejadian milik satu platform.
pub struct Saluran {
    platform: Platform,
    kirim: Sender<Kejadian>,
    bangunkan: Bangunkan,
    berhenti: Arc<AtomicBool>,
}

/// Konektor berhenti sendiri setelah ini dibuang.
pub struct Kendali(Arc<AtomicBool>);

impl Drop for Kendali {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Saluran {
    /// Dipanggil di tiap putaran, supaya channel yang sepi juga berhenti.
    pub fn cek(&self) -> Hasil<()> {
        if self.berhenti.load(Ordering::Acquire) { Err(Salah::Selesai) } else { Ok(()) }
    }

    pub fn kejadian(&self, kejadian: Kejadian) -> Hasil<()> {
        self.cek()?;
        self.kirim.send(kejadian).map_err(|_| Salah::Selesai)?;
        (self.bangunkan)();
        Ok(())
    }

    pub fn status(&self, status: Status) -> Hasil<()> {
        self.kejadian(Kejadian::Status(self.platform, status))
    }
}

/// Menjalankan konektor untuk channel yang diisi pengguna.
pub fn mulai(platform: Platform, channel: String, kirim: Sender<Kejadian>, bangunkan: Bangunkan) -> Kendali {
    let berhenti = Arc::new(AtomicBool::new(false));
    let kendali = Kendali(berhenti.clone());
    let saluran = Saluran { platform, kirim, bangunkan, berhenti };
    let nama = format!("{platform:?}");
    let hasil = thread::Builder::new().name(nama).stack_size(512 * 1024).spawn(move || ulangi(&saluran, &channel));
    if let Err(salah) = hasil {
        eprintln!("Thread konektor gagal dibuat: {salah}");
    }
    kendali
}

/// Memeriksa dan merapikan isian pengguna. Kosong berarti platform tidak dipakai.
pub fn periksa_channel(platform: Platform, isian: &str) -> Result<String, &'static str> {
    let isian = isian.trim();
    if isian.is_empty() {
        return Ok(String::new());
    }
    let kecil = isian.to_ascii_lowercase();
    let situs = [
        (Platform::YouTube, "youtube.com", "Ini alamat YouTube."),
        (Platform::YouTube, "youtu.be", "Ini alamat YouTube."),
        (Platform::Twitch, "twitch.tv", "Ini alamat Twitch."),
        (Platform::Kick, "kick.com", "Ini alamat Kick."),
        (Platform::TikTok, "tiktok.com", "Ini alamat TikTok."),
    ];
    if let Some((_, _, salah)) = situs.iter().find(|(p, alamat, _)| *p != platform && kecil.contains(alamat)) {
        return Err(salah);
    }
    let hasil = match platform {
        Platform::YouTube => youtube::alamat_benar(isian).then(|| isian.to_owned()),
        Platform::Twitch => twitch::nama_channel(isian),
        Platform::Kick => kick::nama_channel(isian),
        Platform::TikTok => tiktok::nama_channel(isian),
    };
    hasil.ok_or("Nama channel tidak benar. Cek ejaannya.")
}

/// Mengambil nama dari "situs/nama/apa-saja", atau teks itu sendiri kalau bukan alamat.
fn nama_dari_alamat<'a>(teks: &'a str, situs: &str) -> &'a str {
    let sisa = match teks.to_ascii_lowercase().find(situs) {
        Some(awal) => &teks[awal + situs.len()..],
        None => teks,
    };
    let mut bagian = sisa.split(['/', '?', '#']).filter(|b| !b.is_empty() && *b != "popout" && *b != "moderator");
    bagian.next().unwrap_or("")
}

fn ulangi(saluran: &Saluran, channel: &str) {
    let mut tunggu = TUNGGU_AWAL;
    loop {
        let awal = Instant::now();
        if saluran.status(Status::Menyambung).is_err() {
            return;
        }
        // Data aneh dari satu platform tidak boleh mematikan app.
        let hasil = catch_unwind(AssertUnwindSafe(|| match saluran.platform {
            Platform::YouTube => youtube::jalan(saluran, channel),
            Platform::Twitch => twitch::jalan(saluran, channel),
            Platform::Kick => kick::jalan(saluran, channel),
            Platform::TikTok => tiktok::jalan(saluran, channel),
        }))
        .unwrap_or_else(|_| Err(Salah::Lain("ada data yang tidak dikenal".into())));
        // Sempat lama tersambung berarti gangguan baru, mulai lagi dari 2 detik.
        if awal.elapsed() > TUNGGU_MAKSIMAL {
            tunggu = TUNGGU_AWAL;
        }
        let (status, jeda) = match hasil {
            Err(Salah::Selesai) => return,
            Err(Salah::BelumLive) if saluran.platform == Platform::TikTok => {
                (Status::BelumLive, TUNGGU_BELUM_LIVE_TIKTOK)
            }
            Err(Salah::BelumLive) => (Status::BelumLive, TUNGGU_BELUM_LIVE),
            Err(Salah::Lain(sebab)) => (Status::Gagal(sebab), tunggu),
            Ok(()) => (Status::Menyambung, tunggu),
        };
        if saluran.status(status).is_err() {
            return;
        }
        thread::sleep(jeda);
        tunggu = (tunggu * 2).min(TUNGGU_MAKSIMAL);
    }
}

/// Klien HTTP dengan TLS dan daftar sertifikat bawaan Windows.
pub fn klien_http(agen: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build(),
        )
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent(agen)
        .build()
        .new_agent()
}

/// Membaca isi jawaban dengan batas ukuran.
pub fn badan(mut jawaban: ureq::http::Response<ureq::Body>) -> Hasil<String> {
    Ok(jawaban.body_mut().with_config().limit(BATAS_BADAN).read_to_string()?)
}

type Soket = WebSocket<MaybeTlsStream<TcpStream>>;

pub struct Sambungan {
    soket: Soket,
    sepi: bool,
    /// Alasan server menutup koneksi, kalau disebutkan.
    pub kode_tutup: Option<u16>,
}

impl Sambungan {
    pub fn buka(alamat: &str) -> Hasil<Self> {
        let (soket, _) = tungstenite::connect(alamat)?;
        if let MaybeTlsStream::NativeTls(tls) = soket.get_ref() {
            tls.get_ref().set_read_timeout(Some(BATAS_SEPI))?;
        }
        Ok(Self { soket, sepi: false, kode_tutup: None })
    }

    pub fn kirim(&mut self, teks: String) -> Hasil<()> {
        Ok(self.soket.send(Message::text(teks))?)
    }

    /// Menunggu teks berikutnya. `ping` dikirim saat koneksi terlalu sepi;
    /// kosong berarti memakai ping bawaan WebSocket.
    pub fn terima(&mut self, ping: &str) -> Hasil<String> {
        loop {
            match self.soket.read() {
                Ok(Message::Text(teks)) => {
                    self.sepi = false;
                    return Ok(teks.to_string());
                }
                Ok(Message::Close(sebab)) => {
                    self.kode_tutup = sebab.map(|s| s.code.into());
                    return Err(Salah::Lain("koneksi ditutup server".into()));
                }
                Ok(_) => self.sepi = false,
                Err(tungstenite::Error::Io(salah))
                    if matches!(salah.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    if self.sepi {
                        return Err(Salah::Lain("koneksi tidak menjawab".into()));
                    }
                    self.sepi = true;
                    if ping.is_empty() {
                        self.soket.send(Message::Ping(Default::default()))?;
                    } else {
                        self.kirim(ping.to_owned())?;
                    }
                }
                Err(salah) => return Err(salah.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isian_channel() {
        let (y, t, k) = (Platform::YouTube, Platform::Twitch, Platform::Kick);
        assert_eq!(periksa_channel(t, "  "), Ok(String::new()));
        assert_eq!(periksa_channel(t, "https://www.twitch.tv/Uji_1/videos?x=1").as_deref(), Ok("uji_1"));
        assert_eq!(periksa_channel(t, "twitch.tv/popout/uji/chat").as_deref(), Ok("uji"));
        assert_eq!(periksa_channel(k, "https://kick.com/uji-2").as_deref(), Ok("uji-2"));
        assert_eq!(periksa_channel(y, " @uji ").as_deref(), Ok("@uji"));
        assert_eq!(periksa_channel(y, "twitch.tv/uji"), Err("Ini alamat Twitch."));
        assert!(periksa_channel(t, "dua kata").is_err());
        assert!(periksa_channel(k, "https://kick.com/").is_err());
        assert!(periksa_channel(t, "İİ twitch.tv/uji").is_ok());
    }

    #[test]
    fn konektor_berhenti_setelah_kendali_dibuang() {
        let berhenti = Arc::new(AtomicBool::new(false));
        let (kirim, _terima) = std::sync::mpsc::channel();
        let saluran =
            Saluran { platform: Platform::Kick, kirim, bangunkan: Arc::new(|| ()), berhenti: berhenti.clone() };
        let kendali = Kendali(berhenti);
        assert!(saluran.status(Status::Menyambung).is_ok());
        drop(kendali);
        assert!(matches!(saluran.status(Status::Menyambung), Err(Salah::Selesai)));
    }
}
