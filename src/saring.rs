//! Menyembunyikan bot dan kata tertentu, dan menyorot pesan yang penting untuk streamer.

use crate::pesan::{Jenis, Pesan, Platform, Potongan};
use crate::setelan::Setelan;

/// Nama akun bot yang umum dipakai, huruf kecil.
const BOT: [&str; 14] = [
    "nightbot",
    "streamelements",
    "streamlabs",
    "moobot",
    "fossabot",
    "wizebot",
    "botrix",
    "botrixoficial",
    "kickbot",
    "sery_bot",
    "soundalerts",
    "streamlootsbot",
    "pokemoncommunitygame",
    "tangiabot",
];

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Saring {
    bot: bool,
    buang: Vec<String>,
    sorot: Vec<String>,
}

impl Saring {
    pub fn dari(setelan: &Setelan) -> Self {
        let mut sorot = daftar_kata(&setelan.kata_sorot);
        sorot.extend(Platform::SEMUA.iter().filter_map(|p| nama_pemilik(setelan.channel(*p))));
        Self { bot: setelan.sembunyi_bot, buang: daftar_kata(&setelan.kata_sembunyi), sorot }
    }

    /// Mengembalikan false kalau pesan tidak boleh tampil. Donasi, sub, dan gift selalu
    /// tampil; yang disembunyikan hanya tulisannya.
    pub fn terapkan(&self, pesan: &mut Pesan) -> bool {
        let biasa = pesan.jenis == Jenis::Chat;
        let nama = pesan.nama.to_lowercase();
        if biasa && self.bot && BOT.contains(&nama.as_str()) {
            return false;
        }
        let isi = gabung(&pesan.isi).to_lowercase();
        if self.buang.iter().any(|kata| memuat(&isi, kata)) {
            if biasa {
                return false;
            }
            pesan.isi.clear();
            return true;
        }
        pesan.sorot |= biasa && self.sorot.iter().any(|kata| memuat(&isi, kata));
        true
    }
}

fn daftar_kata(teks: &str) -> Vec<String> {
    teks.split(',').map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect()
}

/// Nama yang dipakai penonton untuk memanggil streamer. ID channel dan link video tidak dipakai.
fn nama_pemilik(channel: &str) -> Option<String> {
    let nama = match channel.split_once('@') {
        Some((_, sisa)) => sisa.split(['/', '?']).next()?,
        None if channel.contains('/') || (channel.starts_with("UC") && channel.len() == 24) => return None,
        None => channel,
    };
    (nama.chars().count() >= 3).then(|| nama.to_lowercase())
}

fn gabung(isi: &[Potongan]) -> String {
    let bagian = isi.iter().map(|p| match p {
        Potongan::Teks(teks) => teks.as_str(),
        Potongan::Emote { nama, .. } => nama,
    });
    bagian.collect::<Vec<_>>().join(" ")
}

/// Mencari kata utuh, jadi "apel" tidak cocok dengan "kapel". Tulisan seperti Jepang dan
/// Mandarin tidak memakai spasi, jadi untuk itu cukup ada di dalam kalimat.
fn memuat(teks: &str, kata: &str) -> bool {
    let huruf = |c: Option<char>| c.is_some_and(|c| c == '_' || c < '\u{2E80}' && c.is_alphanumeric());
    let (awal_kata, akhir_kata) = (huruf(kata.chars().next()), huruf(kata.chars().next_back()));
    teks.match_indices(kata).any(|(i, _)| {
        let sebelum = huruf(teks[..i].chars().next_back());
        let sesudah = huruf(teks[i + kata.len()..].chars().next());
        !(awal_kata && sebelum || akhir_kata && sesudah)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pesan(nama: &str, isi: &str, jenis: Jenis) -> Pesan {
        Pesan {
            platform: Platform::Twitch,
            id: "1".into(),
            pengirim: "p1".into(),
            nama: nama.into(),
            warna: None,
            isi: vec![Potongan::Teks(isi.into())],
            jenis,
            jumlah: None,
            sorot: false,
        }
    }

    fn saring() -> Saring {
        Saring::dari(&Setelan {
            twitch: "uji_streamer".into(),
            youtube: "@UjiTuber".into(),
            kata_sembunyi: "Jelek, dua kata,,".into(),
            kata_sorot: "build, 質問".into(),
            ..Default::default()
        })
    }

    #[test]
    fn bot_dan_kata() {
        let tampil = |nama: &str, isi: &str| saring().terapkan(&mut pesan(nama, isi, Jenis::Chat));
        assert!(!tampil("Nightbot", "halo"));
        assert!(!tampil("budi", "kamu JELEK!"));
        assert!(!tampil("budi", "ini dua kata saja"));
        assert!(tampil("budi", "jeleknya cuaca"));
        assert!(tampil("nightbot_fans", "halo"));
        let mati = Saring::dari(&Setelan { sembunyi_bot: false, ..Default::default() });
        assert!(mati.terapkan(&mut pesan("Nightbot", "halo", Jenis::Chat)));
    }

    #[test]
    fn sorot_kata_dan_nama() {
        let sorot = |isi: &str| {
            let mut p = pesan("budi", isi, Jenis::Chat);
            saring().terapkan(&mut p);
            p.sorot
        };
        assert!(sorot("build-nya apa?"));
        assert!(sorot("halo @Uji_Streamer"));
        assert!(sorot("ujituber mantap"));
        assert!(sorot("これは質問です"));
        assert!(!sorot("rebuild terus"));
        assert!(!sorot("halo"));
    }

    #[test]
    fn donasi_tetap_tampil_tanpa_tulisannya() {
        let mut p = pesan("budi", "jelek", Jenis::Donasi);
        assert!(saring().terapkan(&mut p));
        assert!(p.isi.is_empty() && !p.sorot);
    }

    #[test]
    fn nama_dari_channel() {
        for (channel, nama) in [
            ("https://www.youtube.com/@Uji/live", Some("uji")),
            ("https://youtu.be/abcdefghij1", None),
            ("UCabcdefghijklmnopqrstuv", None),
            ("ab", None),
            ("", None),
        ] {
            assert_eq!(nama_pemilik(channel).as_deref(), nama, "{channel}");
        }
    }
}
