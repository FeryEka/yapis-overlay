//! Setelan pengguna, disimpan sebagai JSON. Tidak pernah berisi kunci atau token.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::pesan::Platform;
use serde::{Deserialize, Serialize};

pub const LEBAR_MINIMAL: f32 = 280.0;
pub const TINGGI_MINIMAL: f32 = 160.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gaya {
    Gelembung,
    Panel,
}

/// Warna jendela setelan. Overlay selalu berlatar gelap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tema {
    /// Mengikuti Windows.
    Otomatis,
    Terang,
    Gelap,
}

/// Kapan app berbunyi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Suara {
    Mati,
    /// Pesan yang disorot, donasi, sub, dan gift.
    Sorot,
    Semua,
}

/// Letak jendela dalam piksel layar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kotak {
    pub x: i32,
    pub y: i32,
    pub lebar: i32,
    pub tinggi: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setelan {
    pub youtube: String,
    pub twitch: String,
    pub kick: String,
    pub tiktok: String,
    /// Chat platform ini terlihat di overlay. Kalau dimatikan, sambungannya tetap jalan.
    pub youtube_tampil: bool,
    pub twitch_tampil: bool,
    pub kick_tampil: bool,
    pub tiktok_tampil: bool,
    pub sembunyi_bot: bool,
    /// Dipisah koma.
    pub kata_sembunyi: String,
    pub kata_sorot: String,
    pub suara: Suara,
    /// Huruf setelah Ctrl+Alt.
    pub tombol_tampil: char,
    pub tombol_geser: char,
    pub gaya: Gaya,
    pub tema: Tema,
    /// Jendela chat terpisah sedang dipakai.
    pub chat_aktif: bool,
    pub chat: Kotak,
    pub huruf: f32,
    /// Gelap latar, 0 sampai 1.
    pub gelap: f32,
    /// Pesan hilang setelah sekian detik. 0 berarti tidak pernah.
    pub hilang_detik: u32,
    /// Posisi dalam piksel layar.
    pub x: i32,
    pub y: i32,
    /// Ukuran sebelum dikali skala layar.
    pub lebar: f32,
    pub tinggi: f32,
}

impl Default for Setelan {
    fn default() -> Self {
        Self {
            youtube: String::new(),
            twitch: String::new(),
            kick: String::new(),
            tiktok: String::new(),
            youtube_tampil: true,
            twitch_tampil: true,
            kick_tampil: true,
            tiktok_tampil: true,
            sembunyi_bot: true,
            kata_sembunyi: String::new(),
            kata_sorot: String::new(),
            suara: Suara::Mati,
            tombol_tampil: 'O',
            tombol_geser: 'L',
            gaya: Gaya::Gelembung,
            tema: Tema::Otomatis,
            chat_aktif: false,
            chat: Kotak { x: 420, y: 120, lebar: 380, tinggi: 600 },
            huruf: 16.0,
            gelap: 0.7,
            hilang_detik: 30,
            x: 20,
            y: 200,
            lebar: 340.0,
            tinggi: 460.0,
        }
    }
}

impl Setelan {
    pub fn channel(&self, platform: Platform) -> &str {
        match platform {
            Platform::YouTube => &self.youtube,
            Platform::Twitch => &self.twitch,
            Platform::Kick => &self.kick,
            Platform::TikTok => &self.tiktok,
        }
    }

    pub fn atur_channel(&mut self, platform: Platform, nama: String) {
        *match platform {
            Platform::YouTube => &mut self.youtube,
            Platform::Twitch => &mut self.twitch,
            Platform::Kick => &mut self.kick,
            Platform::TikTok => &mut self.tiktok,
        } = nama;
    }

    pub fn terlihat(&self, platform: Platform) -> bool {
        match platform {
            Platform::YouTube => self.youtube_tampil,
            Platform::Twitch => self.twitch_tampil,
            Platform::Kick => self.kick_tampil,
            Platform::TikTok => self.tiktok_tampil,
        }
    }

    pub fn balik_terlihat(&mut self, platform: Platform) {
        let isi = match platform {
            Platform::YouTube => &mut self.youtube_tampil,
            Platform::Twitch => &mut self.twitch_tampil,
            Platform::Kick => &mut self.kick_tampil,
            Platform::TikTok => &mut self.tiktok_tampil,
        };
        *isi = !*isi;
    }

    pub fn jalur_bawaan() -> PathBuf {
        let folder = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
        folder.join("yapis-overlay").join("setelan.json")
    }

    /// File yang belum ada menghasilkan setelan bawaan. File rusak tidak ditimpa diam-diam:
    /// salinannya disimpan dulu.
    pub fn muat(jalur: &Path) -> Self {
        Self::baca(jalur).unwrap_or_else(|salah| {
            if salah.kind() == io::ErrorKind::InvalidData {
                let _ = fs::copy(jalur, jalur.with_extension("rusak.json"));
            }
            Self::default()
        })
    }

    /// Isi yang salah tulis menghasilkan `InvalidData`.
    pub fn baca(jalur: &Path) -> io::Result<Self> {
        let teks = fs::read_to_string(jalur)?;
        serde_json::from_str::<Self>(teks.trim_start_matches('\u{feff}'))
            .map(Self::rapikan)
            .map_err(|salah| io::Error::new(io::ErrorKind::InvalidData, salah))
    }

    /// Menyimpan letak, ukuran, dan gelap latar saja. Isian lain diambil dari file,
    /// supaya nama channel yang baru diketik pengguna di Notepad tidak tertimpa.
    pub fn simpan_letak(&self, jalur: &Path) -> io::Result<()> {
        let dasar = match Self::baca(jalur) {
            Err(salah) if salah.kind() == io::ErrorKind::NotFound => self.clone(),
            lain => lain?,
        };
        let Self { gelap, x, y, lebar, tinggi, chat, chat_aktif, .. } = *self;
        Self { gelap, x, y, lebar, tinggi, chat, chat_aktif, ..dasar }.simpan(jalur)
    }

    pub fn simpan(&self, jalur: &Path) -> io::Result<()> {
        if let Some(folder) = jalur.parent() {
            fs::create_dir_all(folder)?;
        }
        let sementara = jalur.with_extension("tmp");
        fs::write(&sementara, serde_json::to_string_pretty(self)?)?;
        fs::rename(sementara, jalur)
    }

    pub fn rapikan(mut self) -> Self {
        self.huruf = self.huruf.clamp(10.0, 40.0);
        self.gelap = self.gelap.clamp(0.0, 1.0);
        self.lebar = self.lebar.clamp(LEBAR_MINIMAL, 1600.0);
        self.tinggi = self.tinggi.clamp(TINGGI_MINIMAL, 1600.0);
        self.hilang_detik = self.hilang_detik.min(3600);
        self.tombol_tampil = self.tombol_tampil.to_ascii_uppercase();
        self.tombol_geser = self.tombol_geser.to_ascii_uppercase();
        let benar = |c: char| c.is_ascii_alphanumeric();
        if !benar(self.tombol_tampil) || !benar(self.tombol_geser) || self.tombol_tampil == self.tombol_geser {
            (self.tombol_tampil, self.tombol_geser) = ('O', 'L');
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simpan_lalu_muat() {
        let folder = std::env::temp_dir().join(format!("yapis-uji-{}", std::process::id()));
        let jalur = folder.join("setelan.json");
        assert_eq!(Setelan::muat(&jalur), Setelan::default());

        let asli = Setelan { twitch: "uji".into(), gaya: Gaya::Panel, x: -50, ..Default::default() };
        asli.simpan(&jalur).unwrap();
        assert_eq!(Setelan::muat(&jalur), asli);

        fs::write(&jalur, "{rusak").unwrap();
        assert_eq!(Setelan::muat(&jalur), Setelan::default());
        assert!(jalur.with_extension("rusak.json").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn simpan_letak_tidak_menimpa_isian_pengguna() {
        let folder = std::env::temp_dir().join(format!("yapis-uji-letak-{}", std::process::id()));
        let jalur = folder.join("setelan.json");
        let app = Setelan { x: 77, ..Default::default() };
        app.simpan_letak(&jalur).unwrap();

        Setelan { twitch: "channel_baru".into(), ..Default::default() }.simpan(&jalur).unwrap();
        app.simpan_letak(&jalur).unwrap();
        let hasil = Setelan::muat(&jalur);
        assert_eq!((hasil.twitch.as_str(), hasil.x), ("channel_baru", 77));

        fs::write(&jalur, "{salah ketik").unwrap();
        assert!(app.simpan_letak(&jalur).is_err());
        assert_eq!(fs::read_to_string(&jalur).unwrap(), "{salah ketik");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn isi_sebagian_dan_angka_aneh() {
        let s: Setelan = serde_json::from_str(r#"{"huruf": 900, "gelap": -3, "lebar": 1}"#).unwrap();
        let s = s.rapikan();
        assert_eq!((s.huruf, s.gelap, s.lebar), (40.0, 0.0, LEBAR_MINIMAL));
    }
}
