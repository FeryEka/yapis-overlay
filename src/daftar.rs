//! Daftar pesan terakhir: menolak dobel, membatasi jumlah, dan menghitung umur.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::pesan::{Hapus, Jenis, Pesan, Platform, Potongan};
use crate::saring::Saring;

const MAKSIMAL: usize = 100;
const LAMA_PUDAR: Duration = Duration::from_secs(3);
const DONASI_MINIMAL: Duration = Duration::from_secs(30);

pub struct Entri<T> {
    /// Urutan masuk, mulai dari 1.
    pub nomor: u64,
    pub pesan: Pesan,
    pub masuk: Instant,
    /// Hasil hitung tata letak, dikosongkan saat ukuran berubah.
    pub tata: Option<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Umur {
    Baru,
    Pudar,
    Habis,
}

impl<T> Entri<T> {
    fn lama_tampil(&self, hilang: Duration) -> Duration {
        match self.pesan.jenis {
            Jenis::Chat => hilang,
            _ => hilang.max(DONASI_MINIMAL),
        }
    }

    pub fn umur(&self, sekarang: Instant, hilang: Option<Duration>) -> Umur {
        let Some(hilang) = hilang else { return Umur::Baru };
        let lama = self.lama_tampil(hilang);
        match sekarang.saturating_duration_since(self.masuk) {
            u if u >= lama => Umur::Habis,
            u if u >= lama.saturating_sub(LAMA_PUDAR) => Umur::Pudar,
            _ => Umur::Baru,
        }
    }
}

pub struct Daftar<T> {
    maksimal: usize,
    nomor: u64,
    entri: VecDeque<Entri<T>>,
    /// ID yang sudah dilihat, lebih banyak dari pesan supaya sambung ulang tidak mengulang.
    dilihat: VecDeque<String>,
}

impl<T> Default for Daftar<T> {
    fn default() -> Self {
        Self::baru(MAKSIMAL)
    }
}

impl<T> Daftar<T> {
    pub fn baru(maksimal: usize) -> Self {
        Self { maksimal, nomor: 0, entri: VecDeque::new(), dilihat: VecDeque::new() }
    }

    pub fn semua_pesan(&self) -> Vec<Pesan> {
        self.entri.iter().map(|e| e.pesan.clone()).collect()
    }

    /// Mengembalikan false kalau pesan sudah pernah masuk.
    pub fn tambah(&mut self, pesan: Pesan, sekarang: Instant) -> bool {
        let kunci = format!("{:?}:{}", pesan.platform, pesan.id);
        if self.dilihat.contains(&kunci) {
            return false;
        }
        self.dilihat.push_back(kunci);
        if self.dilihat.len() > self.maksimal * 5 {
            self.dilihat.pop_front();
        }
        self.nomor += 1;
        self.entri.push_back(Entri { nomor: self.nomor, pesan, masuk: sekarang, tata: None });
        while self.entri.len() > self.maksimal {
            // Chat biasa paling lama dibuang dulu, donasi ditahan.
            let buang = self.entri.iter().position(|e| e.pesan.jenis == Jenis::Chat);
            match buang {
                Some(i) => drop(self.entri.remove(i)),
                // Donasi boleh melebihi batas, tapi tidak tanpa ujung.
                None if self.entri.len() > self.maksimal * 2 => drop(self.entri.pop_front()),
                None => break,
            }
        }
        true
    }

    pub fn buang_habis(&mut self, sekarang: Instant, hilang: Option<Duration>) {
        self.entri.retain(|e| e.umur(sekarang, hilang) != Umur::Habis);
    }

    /// Berapa lama lagi tampilan berubah karena umur pesan.
    pub fn perubahan_berikut(&self, sekarang: Instant, hilang: Option<Duration>) -> Option<Duration> {
        let hilang = hilang?;
        self.entri
            .iter()
            .flat_map(|e| {
                let lama = e.lama_tampil(hilang);
                [e.masuk + lama.saturating_sub(LAMA_PUDAR), e.masuk + lama]
            })
            .filter(|saat| *saat > sekarang)
            .min()
            .map(|saat| saat - sekarang)
    }

    pub fn dari_terbaru(&mut self) -> impl Iterator<Item = &mut Entri<T>> {
        self.entri.iter_mut().rev()
    }

    pub fn buang_platform(&mut self, platform: Platform) {
        self.entri.retain(|e| e.pesan.platform != platform);
    }

    /// Mengikuti moderator. Mengembalikan true kalau ada yang hilang.
    pub fn hapus(&mut self, platform: Platform, hapus: &Hapus) -> bool {
        let lama = self.entri.len();
        self.entri.retain(|e| {
            let kena = match hapus {
                Hapus::Pesan(id) => e.pesan.id == *id,
                Hapus::Pengirim(id) => !id.is_empty() && e.pesan.pengirim == *id,
                // Membersihkan chat tidak menghapus donasi yang mungkin belum terbaca.
                Hapus::Semua => e.pesan.jenis == Jenis::Chat,
            };
            e.pesan.platform != platform || !kena
        });
        lama != self.entri.len()
    }

    /// Menerapkan saringan baru ke pesan yang sudah ada.
    pub fn saring(&mut self, saring: &Saring) {
        self.entri.retain_mut(|e| {
            e.tata = None;
            e.pesan.sorot = false;
            saring.terapkan(&mut e.pesan)
        });
    }

    /// Hitung ulang hanya pesan yang memakai emote ini.
    pub fn lupakan_tata_emote(&mut self, alamat: &str) {
        for entri in &mut self.entri {
            if entri.pesan.isi.iter().any(|p| matches!(p, Potongan::Emote { url, .. } if url == alamat)) {
                entri.tata = None;
            }
        }
    }

    pub fn lupakan_tata(&mut self) {
        self.entri.iter_mut().for_each(|e| e.tata = None);
    }

    pub fn jumlah(&self) -> usize {
        self.entri.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pesan(id: usize, jenis: Jenis) -> Pesan {
        Pesan {
            platform: Platform::Twitch,
            id: id.to_string(),
            pengirim: format!("p{}", id % 2),
            nama: "uji".into(),
            warna: None,
            isi: vec![],
            jenis,
            jumlah: None,
            sorot: false,
        }
    }

    #[test]
    fn menolak_dobel_dan_membatasi_jumlah() {
        let (mut d, t) = (Daftar::<()>::default(), Instant::now());
        assert!(d.tambah(pesan(0, Jenis::Donasi), t));
        assert!(!d.tambah(pesan(0, Jenis::Donasi), t));
        for i in 1..300 {
            d.tambah(pesan(i, Jenis::Chat), t);
        }
        assert_eq!(d.jumlah(), MAKSIMAL);
        assert!(d.entri.iter().any(|e| e.pesan.jenis == Jenis::Donasi));
    }

    #[test]
    fn donasi_paling_sedikit_30_detik_dan_tidak_lebih_lama_dari_perlu() {
        let (mut d, t) = (Daftar::<()>::default(), Instant::now());
        d.tambah(pesan(1, Jenis::Donasi), t);
        for (hilang, harap) in [(10, 30), (30, 30), (60, 60)] {
            assert_eq!(d.entri[0].lama_tampil(Duration::from_secs(hilang)), Duration::from_secs(harap));
        }
    }

    #[test]
    fn mengikuti_moderator() {
        let (mut d, t) = (Daftar::<()>::default(), Instant::now());
        for i in 0..6 {
            d.tambah(pesan(i, if i == 5 { Jenis::Donasi } else { Jenis::Chat }), t);
        }
        let tw = Platform::Twitch;
        assert!(!d.hapus(Platform::Kick, &Hapus::Pesan("1".into())));
        assert!(!d.hapus(tw, &Hapus::Pengirim("".into())));
        assert!(d.hapus(tw, &Hapus::Pesan("1".into())));
        assert!(!d.tambah(pesan(1, Jenis::Chat), t), "pesan terhapus tidak boleh kembali");
        assert!(d.hapus(tw, &Hapus::Pengirim("p0".into())));
        assert_eq!(d.jumlah(), 2);
        assert!(d.hapus(tw, &Hapus::Semua));
        assert_eq!(d.entri[0].pesan.jenis, Jenis::Donasi);
    }

    #[test]
    fn umur_chat_dan_donasi() {
        let (mut d, t) = (Daftar::<()>::default(), Instant::now());
        let hilang = Some(Duration::from_secs(20));
        d.tambah(pesan(1, Jenis::Chat), t);
        d.tambah(pesan(2, Jenis::Gift), t);
        let detik = |s| t + Duration::from_secs(s);
        assert_eq!(d.entri[0].umur(detik(10), hilang), Umur::Baru);
        assert_eq!(d.entri[0].umur(detik(18), hilang), Umur::Pudar);
        assert_eq!(d.perubahan_berikut(t, hilang), Some(Duration::from_secs(17)));
        d.buang_habis(detik(21), hilang);
        assert_eq!(d.jumlah(), 1);
        d.buang_habis(detik(9999), None);
        assert_eq!(d.jumlah(), 1);
    }
}
