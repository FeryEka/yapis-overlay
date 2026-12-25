//! Bentuk data yang sama untuk semua platform (PRD bagian 7).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    YouTube,
    Twitch,
    Kick,
    TikTok,
}

impl Platform {
    pub const SEMUA: [Self; 4] = [Self::YouTube, Self::Twitch, Self::Kick, Self::TikTok];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Potongan {
    Teks(String),
    Emote { nama: String, url: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jenis {
    Chat,
    Donasi,
    Sub,
    Gift,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pesan {
    pub platform: Platform,
    /// ID dari platform, untuk mencegah pesan dobel.
    pub id: String,
    /// ID akun pengirim, untuk menghapus semua pesannya saat dia diblokir. Boleh kosong.
    pub pengirim: String,
    pub nama: String,
    /// Warna nama 0xRRGGBB, kalau platform mengirimnya.
    pub warna: Option<u32>,
    pub isi: Vec<Potongan>,
    pub jenis: Jenis,
    /// Nilai dan satuan, misalnya "Rp20.000" atau "100 bits".
    pub jumlah: Option<String>,
    /// Memuat nama streamer atau kata pilihannya.
    pub sorot: bool,
}

/// Yang dihapus oleh moderator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hapus {
    /// Satu pesan, menurut ID pesannya.
    Pesan(String),
    /// Semua pesan dari satu akun.
    Pengirim(String),
    /// Seluruh chat dibersihkan.
    Semua,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Menyambung,
    Tersambung,
    /// Channel ada, tapi sedang tidak live. Dicek lagi berkala.
    BelumLive,
    Gagal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kejadian {
    Pesan(Pesan),
    Hapus(Platform, Hapus),
    Status(Platform, Status),
    /// Gambar emote selesai diunduh. `None` berarti gagal, namanya saja yang tampil.
    Emote(String, Option<Gambar>),
}

/// Gambar yang sudah dikecilkan, 4 byte per titik (BGRA, alfa sudah dikalikan).
#[derive(Clone, PartialEq, Eq)]
pub struct Gambar {
    pub lebar: u32,
    pub tinggi: u32,
    pub titik: Vec<u8>,
}

impl std::fmt::Debug for Gambar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Gambar {}x{}", self.lebar, self.tinggi)
    }
}

/// Mengubah "#RRGGBB" menjadi angka.
pub fn baca_warna(teks: &str) -> Option<u32> {
    let hex = teks.strip_prefix('#')?;
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok())?
}
