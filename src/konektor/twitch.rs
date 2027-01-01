//! Twitch lewat IRC baca saja, tanpa login. Ini jalur cadangan; jalur utama
//! (login resmi + EventSub) menyusul setelah versi 0.1.

use super::{Hasil, Salah, Saluran, Sambungan, nama_dari_alamat};
use crate::pesan::{Hapus, Jenis, Kejadian, Pesan, Platform, Potongan, Status, baca_warna};

const ALAMAT: &str = "wss://irc-ws.chat.twitch.tv:443";

pub fn jalan(saluran: &Saluran, channel: &str) -> Hasil<()> {
    let channel = nama_channel(channel).ok_or_else(|| Salah::Lain("nama channel tidak benar".into()))?;
    let mut sambungan = Sambungan::buka(ALAMAT)?;
    sambungan.kirim("CAP REQ :twitch.tv/tags twitch.tv/commands".into())?;
    sambungan.kirim("NICK justinfan48213".into())?;
    sambungan.kirim(format!("JOIN #{channel}"))?;

    loop {
        saluran.cek()?;
        for baris in sambungan.terima("PING :yapis")?.lines() {
            let Some(irc) = Baris::urai(baris) else { continue };
            match irc.perintah {
                "PING" => sambungan.kirim(format!("PONG :{}", irc.isi))?,
                "RECONNECT" => return Ok(()),
                // Dikirim setelah berhasil masuk ke channel.
                "ROOMSTATE" => saluran.status(Status::Tersambung)?,
                _ => {
                    if let Some(pesan) = irc.pesan() {
                        saluran.kejadian(Kejadian::Pesan(pesan))?;
                    } else if let Some(hapus) = irc.hapus() {
                        saluran.kejadian(Kejadian::Hapus(Platform::Twitch, hapus))?;
                    }
                }
            }
        }
    }
}

pub fn nama_channel(teks: &str) -> Option<String> {
    let nama = nama_dari_alamat(teks.trim().trim_start_matches(['@', '#']), "twitch.tv/").to_ascii_lowercase();
    let benar = !nama.is_empty() && nama.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    benar.then_some(nama)
}

struct Baris<'a> {
    tag: &'a str,
    pengirim: &'a str,
    perintah: &'a str,
    isi: &'a str,
}

impl<'a> Baris<'a> {
    fn urai(mut sisa: &'a str) -> Option<Self> {
        let (mut tag, mut pengirim) = ("", "");
        if let Some(s) = sisa.strip_prefix('@') {
            (tag, sisa) = s.split_once(' ')?;
        }
        if let Some(s) = sisa.strip_prefix(':') {
            (pengirim, sisa) = s.split_once(' ')?;
            pengirim = pengirim.split('!').next()?;
        }
        let (kepala, isi) = sisa.split_once(" :").unwrap_or((sisa, ""));
        let perintah = kepala.split(' ').next()?;
        Some(Self { tag, pengirim, perintah, isi })
    }

    fn tag(&self, nama: &str) -> Option<&'a str> {
        self.tag
            .split(';')
            .filter_map(|t| t.split_once('='))
            .find(|(kunci, nilai)| *kunci == nama && !nilai.is_empty())
            .map(|(_, nilai)| nilai)
    }

    /// Moderator menghapus pesan, memblokir akun, atau membersihkan chat.
    fn hapus(&self) -> Option<Hapus> {
        match self.perintah {
            "CLEARMSG" => Some(Hapus::Pesan(self.tag("target-msg-id")?.to_owned())),
            "CLEARCHAT" if self.isi.is_empty() => Some(Hapus::Semua),
            "CLEARCHAT" => Some(Hapus::Pengirim(self.tag("target-user-id")?.to_owned())),
            _ => None,
        }
    }

    fn pesan(&self) -> Option<Pesan> {
        // Pesan dari channel lain saat siaran bersama tidak ditampilkan dobel.
        if let (Some(asal), Some(sini)) = (self.tag("source-room-id"), self.tag("room-id"))
            && asal != sini
        {
            return None;
        }
        let bits = self.tag("bits").map(|b| format!("{b} bits"));
        let (jenis, jumlah, isi) = match self.perintah {
            "PRIVMSG" => {
                // "/me halo" dikirim sebagai \x01ACTION halo\x01.
                let aksi = self.isi.strip_prefix("\u{1}ACTION ").and_then(|s| s.strip_suffix('\u{1}'));
                let jenis = if bits.is_some() { Jenis::Donasi } else { Jenis::Chat };
                (jenis, bits, potong_emote(aksi.unwrap_or(self.isi), self.tag("emotes").unwrap_or("")))
            }
            "USERNOTICE" => {
                let jenis = match self.tag("msg-id")? {
                    "sub" | "resub" | "giftpaidupgrade" | "primepaidupgrade" => Jenis::Sub,
                    // Gift massal juga mengirim satu "subgift" per penerima; cukup tampilkan totalnya.
                    "subgift" if self.tag("msg-param-community-gift-id").is_none() => Jenis::Gift,
                    "submysterygift" => Jenis::Gift,
                    _ => return None,
                };
                let jumlah = match jenis {
                    Jenis::Gift => Some(format!("{} gift sub", self.tag("msg-param-mass-gift-count").unwrap_or("1"))),
                    _ => self.tag("msg-param-cumulative-months").map(|b| format!("{b} bulan")),
                };
                (jenis, jumlah, potong_emote(self.isi, self.tag("emotes").unwrap_or("")))
            }
            _ => return None,
        };
        let nama = self
            .tag("display-name")
            .or_else(|| self.tag("login"))
            .map(lepas_tag)
            .unwrap_or_else(|| self.pengirim.to_owned());
        Some(Pesan {
            platform: Platform::Twitch,
            id: self.tag("id")?.to_owned(),
            pengirim: self.tag("user-id").unwrap_or("").to_owned(),
            nama,
            warna: self.tag("color").and_then(baca_warna),
            isi,
            jenis,
            jumlah,
            sorot: false,
        })
    }
}

/// Mengembalikan karakter khusus di nilai tag IRC.
fn lepas_tag(nilai: &str) -> String {
    nilai.replace("\\s", " ").replace("\\:", ";").replace("\\\\", "\\")
}

/// Tag emote berbentuk `id:awal-akhir,awal-akhir/id:...`, dihitung per karakter.
fn potong_emote(teks: &str, tag: &str) -> Vec<Potongan> {
    let huruf: Vec<char> = teks.chars().collect();
    let mut letak: Vec<(usize, usize, &str)> = tag
        .split('/')
        .filter_map(|e| e.split_once(':'))
        .flat_map(|(id, daftar)| {
            daftar.split(',').filter_map(move |r| {
                let (awal, akhir) = r.split_once('-')?;
                Some((awal.parse().ok()?, akhir.parse().ok()?, id))
            })
        })
        .collect();
    letak.sort_unstable();

    let mut hasil = Vec::new();
    let mut posisi = 0;
    for (awal, akhir, id) in letak {
        if awal < posisi || akhir < awal || akhir >= huruf.len() {
            continue;
        }
        if awal > posisi {
            hasil.push(Potongan::Teks(huruf[posisi..awal].iter().collect()));
        }
        hasil.push(Potongan::Emote {
            nama: huruf[awal..=akhir].iter().collect(),
            url: format!("https://static-cdn.jtvnw.net/emoticons/v2/{id}/static/dark/2.0"),
        });
        posisi = akhir + 1;
    }
    if posisi < huruf.len() {
        hasil.push(Potongan::Teks(huruf[posisi..].iter().collect()));
    }
    hasil
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urai(baris: &str) -> Option<Pesan> {
        Baris::urai(baris)?.pesan()
    }

    #[test]
    fn chat_dengan_emote_dan_huruf_non_ascii() {
        let p = urai("@color=#1E90FF;display-name=Budi_Contoh;emotes=25:3-7;id=a1;room-id=1 :budi_contoh!b@b.tmi.twitch.tv PRIVMSG #uji :é😀 Kappa ya").unwrap();
        assert_eq!((p.nama.as_str(), p.warna, p.jenis), ("Budi_Contoh", Some(0x1E90FF), Jenis::Chat));
        assert_eq!(p.isi.len(), 3);
        assert_eq!(p.isi[0], Potongan::Teks("é😀 ".into()));
        assert!(matches!(&p.isi[1], Potongan::Emote { nama, .. } if nama == "Kappa"));
    }

    #[test]
    fn bits_jadi_donasi() {
        let p = urai("@bits=100;id=a2;display-name=Uji :u!u@u PRIVMSG #uji :Cheer100 semangat").unwrap();
        assert_eq!((p.jenis, p.jumlah.as_deref()), (Jenis::Donasi, Some("100 bits")));
    }

    #[test]
    fn gift_massal_tidak_dobel() {
        let total =
            "@id=a3;display-name=Uji;msg-id=submysterygift;msg-param-mass-gift-count=5 :tmi.twitch.tv USERNOTICE #uji";
        let satuan =
            "@id=a4;display-name=Uji;msg-id=subgift;msg-param-community-gift-id=9 :tmi.twitch.tv USERNOTICE #uji";
        assert_eq!(urai(total).unwrap().jumlah.as_deref(), Some("5 gift sub"));
        assert!(urai(satuan).is_none());
    }

    #[test]
    fn hapusan_moderator() {
        let h = |baris: &str| Baris::urai(baris).unwrap().hapus();
        assert_eq!(
            h("@login=uji;target-msg-id=a1 :tmi.twitch.tv CLEARMSG #uji :isi lama"),
            Some(Hapus::Pesan("a1".into()))
        );
        assert_eq!(
            h("@ban-duration=600;room-id=1;target-user-id=77 :tmi.twitch.tv CLEARCHAT #uji :nakal"),
            Some(Hapus::Pengirim("77".into()))
        );
        assert_eq!(h("@room-id=1 :tmi.twitch.tv CLEARCHAT #uji"), Some(Hapus::Semua));
        assert_eq!(h(":tmi.twitch.tv CLEARCHAT #uji :nakal"), None);
    }

    #[test]
    fn data_aneh_tidak_membuat_panik() {
        for baris in ["", "@", ":", "@a=b", ":x", "@emotes=1:5-2,99-100;id=1 :u PRIVMSG #u :hai"] {
            let _ = urai(baris);
        }
    }

    #[test]
    fn nama_channel_dari_link() {
        assert_eq!(nama_channel("https://www.twitch.tv/Uji_1/").as_deref(), Some("uji_1"));
        assert_eq!(nama_channel("uji\r\nJOIN #lain"), None);
    }
}
