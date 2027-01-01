//! TikTok Live lewat Euler Stream (pihak ketiga, tidak resmi). TikTok tidak punya API resmi
//! untuk membaca chat live. Tiap pengguna memakai kunci gratis miliknya sendiri.

use serde_json::Value;

use super::{Hasil, Salah, Saluran, Sambungan, nama_dari_alamat};
use crate::kunci;
use crate::pesan::{Hapus, Jenis, Kejadian, Pesan, Platform, Potongan, Status};

const SERVER: &str = "wss://ws.eulerstream.com/";
/// Gift di bawah nilai ini tampil sebagai chat biasa, supaya overlay tidak penuh warna kuning.
const KOIN_MENONJOL: u64 = 10;

pub fn jalan(saluran: &Saluran, channel: &str) -> Hasil<()> {
    let nama = nama_channel(channel).ok_or_else(|| Salah::Lain("nama channel tidak benar".into()))?;
    let kunci = kunci::baca().ok_or_else(|| Salah::Lain("kunci belum diisi".into()))?;
    dengarkan(saluran, &alamat(SERVER, &nama, &kunci))
}

fn alamat(server: &str, nama: &str, kunci: &str) -> String {
    let (nama, kunci) = (aman(nama), aman(kunci));
    format!("{server}?uniqueId={nama}&apiKey={kunci}&schemaVersion=v2&features.syntheticPresence=false")
}

/// Mengubah tanda khusus menjadi bentuk yang aman di alamat.
fn aman(teks: &str) -> String {
    let mut hasil = String::new();
    for b in teks.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            hasil.push(b as char);
        } else {
            hasil.push_str(&format!("%{b:02X}"));
        }
    }
    hasil
}

fn dengarkan(saluran: &Saluran, alamat: &str) -> Hasil<()> {
    let mut sambungan = Sambungan::buka(alamat)?;
    let mut tersambung = false;
    loop {
        saluran.cek()?;
        let teks = match sambungan.terima("") {
            Err(Salah::Lain(sebab)) => {
                return match sambungan.kode_tutup {
                    Some(kode) => arti_kode(kode),
                    None => Err(Salah::Lain(sebab)),
                };
            }
            lain => lain?,
        };
        let Ok(kiriman) = serde_json::from_str::<Value>(&teks) else { continue };
        for isi in kiriman["messages"].as_array().into_iter().flatten() {
            let jenis = isi["type"].as_str().unwrap_or("");
            if !tersambung && (jenis == "roomInfo" || jenis.starts_with("Webcast")) {
                tersambung = true;
                saluran.status(Status::Tersambung)?;
            }
            if let Some(pesan) = urai(jenis, &isi["data"]) {
                saluran.kejadian(Kejadian::Pesan(pesan))?;
            }
            for hapus in hapusan(jenis, &isi["data"]) {
                saluran.kejadian(Kejadian::Hapus(Platform::TikTok, hapus))?;
            }
        }
    }
}

/// Arti kode tutup menurut dokumentasi Euler Stream.
fn arti_kode(kode: u16) -> Hasil<()> {
    let sebab = match kode {
        // Tidak live, atau live baru selesai.
        4404 | 4005 => return Err(Salah::BelumLive),
        // Terlalu lama sepi, atau batas 8 jam. Cukup menyambung lagi.
        1000 | 4006 | 4408 | 4555 => return Ok(()),
        4401 | 4403 => "kunci ditolak, cek lagi kuncinya",
        4400 => "nama channel atau kunci tidak diterima",
        4429 => "batas gratis Euler Stream habis, coba lagi nanti",
        _ => return Err(Salah::Lain(format!("server terputus (kode {kode})"))),
    };
    Err(Salah::Lain(sebab.into()))
}

pub fn nama_channel(teks: &str) -> Option<String> {
    let kecil = teks.trim().to_ascii_lowercase();
    // Tautan pendek dari tombol Bagikan tidak memuat nama channel.
    if kecil.contains("vm.tiktok.com") || kecil.contains("vt.tiktok.com") || kecil.contains("tiktok.com/t/") {
        return None;
    }
    let nama = nama_dari_alamat(&kecil, "tiktok.com/").trim_start_matches('@');
    let benar =
        (2..=32).contains(&nama.len()) && nama.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'));
    benar.then(|| nama.to_owned())
}

/// Angka besar dikirim sebagai teks, dan nilai ya/tidak kadang berupa angka.
fn angka(v: &Value) -> u64 {
    v.as_u64().or_else(|| v.as_str()?.parse().ok()).or_else(|| v.as_bool().map(u64::from)).unwrap_or(0)
}

fn hapusan(jenis: &str, data: &Value) -> Vec<Hapus> {
    if jenis != "WebcastImDeleteMessage" {
        return vec![];
    }
    let daftar = |nama: &str| {
        let isi = data[nama].as_array().cloned().unwrap_or_default();
        isi.into_iter().filter_map(|v| v.as_str().map(str::to_owned))
    };
    daftar("deleteMsgIdsList").map(Hapus::Pesan).chain(daftar("deleteUserIdsList").map(Hapus::Pengirim)).collect()
}

fn urai(jenis: &str, data: &Value) -> Option<Pesan> {
    if !matches!(jenis, "WebcastChatMessage" | "WebcastGiftMessage" | "WebcastSubNotifyMessage") {
        return None;
    }
    let teks = |v: &Value| v.as_str().filter(|t| !t.is_empty()).map(str::to_owned);
    let pengirim = &data["user"];
    let nama = teks(&pengirim["nickname"]).or_else(|| teks(&pengirim["uniqueId"]))?;
    let id = teks(&data["common"]["msgId"]).filter(|id| id != "0")?;
    let (isi, jenis, jumlah) = match jenis {
        "WebcastChatMessage" => {
            let isi = sisipkan_emote(data["comment"].as_str().unwrap_or(""), &data["emotes"]);
            if isi.is_empty() {
                return None;
            }
            (isi, Jenis::Chat, None)
        }
        "WebcastGiftMessage" => {
            let gift = &data["giftDetails"];
            // Gift beruntun dikirim berkali-kali. Yang dipakai hanya kiriman terakhir, isinya jumlah total.
            if angka(&gift["giftType"]) == 1 && angka(&data["repeatEnd"]) == 0 {
                return None;
            }
            let banyak = angka(&data["repeatCount"]).max(1);
            let koin = angka(&gift["diamondCount"]).saturating_mul(banyak);
            let gift = format!("{} x{banyak}", teks(&gift["giftName"]).unwrap_or_else(|| "Gift".into()));
            if koin < KOIN_MENONJOL {
                (vec![Potongan::Teks(format!("mengirim {gift}"))], Jenis::Chat, None)
            } else {
                (vec![], Jenis::Gift, Some(format!("{gift} ({koin} koin)")))
            }
        }
        _ => (vec![], Jenis::Sub, None),
    };
    let id_akun = teks(&pengirim["userId"]).unwrap_or_default();
    Some(Pesan {
        platform: Platform::TikTok,
        id,
        pengirim: id_akun,
        nama,
        warna: None,
        isi,
        jenis,
        jumlah,
        sorot: false,
    })
}

/// Emote pelanggan dikirim terpisah dari teksnya, dengan nomor letak huruf.
fn sisipkan_emote(teks: &str, emote: &Value) -> Vec<Potongan> {
    let mut daftar: Vec<(usize, &str)> = emote
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((angka(&e["placeInComment"]) as usize, e["emote"]["image"]["imageUrl"].as_str()?)))
        .collect();
    daftar.sort_by_key(|(letak, _)| *letak);

    let huruf: Vec<char> = teks.chars().collect();
    let mut hasil = Vec::new();
    let mut awal = 0;
    let mut tambah_teks = |hasil: &mut Vec<Potongan>, sampai: usize| {
        if sampai > awal {
            hasil.push(Potongan::Teks(huruf[awal..sampai].iter().collect()));
            awal = sampai;
        }
    };
    for (letak, url) in daftar {
        tambah_teks(&mut hasil, letak.min(huruf.len()));
        hasil.push(Potongan::Emote { nama: "[emote]".into(), url: url.to_owned() });
    }
    tambah_teks(&mut hasil, huruf.len());
    hasil
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::channel;

    use serde_json::json;
    use tungstenite::Message;
    use tungstenite::protocol::CloseFrame;

    use super::*;

    fn gift(koin: u64, jenis: u64, selesai: u64, banyak: u64) -> Value {
        json!({"common": {"msgId": "7001"}, "user": {"nickname": "Uji Gift", "uniqueId": "uji_gift"},
            "giftDetails": {"giftName": "Rose", "diamondCount": koin, "giftType": jenis},
            "repeatCount": banyak, "repeatEnd": selesai})
    }

    #[test]
    fn nama_dan_alamat() {
        for (isian, hasil) in [
            ("@Uji.Coba_1", Some("uji.coba_1")),
            ("https://www.tiktok.com/@uji/live?x=1", Some("uji")),
            ("https://vm.tiktok.com/ZSabc/", None),
            ("https://www.tiktok.com/t/ZSabc/", None),
            ("dua kata", None),
            ("uji&apiKey=x", None),
        ] {
            assert_eq!(nama_channel(isian).as_deref(), hasil, "{isian}");
        }
        assert_eq!(aman("a+b=&"), "a%2Bb%3D%26");
        assert!(alamat("ws://x/", "uji", "a&b").starts_with("ws://x/?uniqueId=uji&"));
    }

    #[test]
    fn chat_dengan_emote() {
        let data = json!({"common": {"msgId": "1"}, "user": {"uniqueId": "uji_1", "nickname": ""}, "comment": "é hai",
            "emotes": [{"placeInComment": 99, "emote": {"image": {"imageUrl": "https://b"}}},
                       {"placeInComment": 1, "emote": {"image": {"imageUrl": "https://a"}}}]});
        let p = urai("WebcastChatMessage", &data).unwrap();
        assert_eq!((p.nama.as_str(), p.isi.len()), ("uji_1", 4));
        assert_eq!((&p.isi[0], &p.isi[2]), (&Potongan::Teks("é".into()), &Potongan::Teks(" hai".into())));
    }

    #[test]
    fn gift_beruntun_dihitung_sekali() {
        assert!(urai("WebcastGiftMessage", &gift(1, 1, 0, 5)).is_none());
        let p = urai("WebcastGiftMessage", &gift(1, 1, 1, 25)).unwrap();
        assert_eq!((p.jenis, p.jumlah.as_deref()), (Jenis::Gift, Some("Rose x25 (25 koin)")));
        let kecil = urai("WebcastGiftMessage", &gift(1, 1, 1, 2)).unwrap();
        assert_eq!((kecil.jenis, &kecil.isi[0]), (Jenis::Chat, &Potongan::Teks("mengirim Rose x2".into())));
        assert_eq!(urai("WebcastGiftMessage", &gift(500, 2, 0, 1)).unwrap().jenis, Jenis::Gift);
    }

    #[test]
    fn hapusan_moderator() {
        let data = json!({"deleteMsgIdsList": ["1"], "deleteUserIdsList": ["77"]});
        let harap = vec![Hapus::Pesan("1".into()), Hapus::Pengirim("77".into())];
        assert_eq!(hapusan("WebcastImDeleteMessage", &data), harap);
        assert!(hapusan("WebcastImDeleteMessage", &Value::Null).is_empty());
        assert!(hapusan("WebcastChatMessage", &data).is_empty());
    }

    #[test]
    fn data_aneh_tidak_membuat_panik() {
        for jenis in ["WebcastChatMessage", "WebcastGiftMessage", "WebcastSubNotifyMessage", ""] {
            assert!(urai(jenis, &Value::Null).is_none());
        }
    }

    /// Server tiruan: mengirim bungkusan seperti di dokumentasi, lalu menutup dengan `kode`.
    fn coba_server(kode: u16) -> (Hasil<()>, Vec<Kejadian>) {
        let pintu = TcpListener::bind("127.0.0.1:0").unwrap();
        let alamat = format!("ws://{}/", pintu.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let mut soket = tungstenite::accept(pintu.accept().unwrap().0).unwrap();
            if kode == 4005 {
                let chat = json!({"common": {"msgId": "9"}, "user": {"nickname": "Uji"}, "comment": "halo"});
                for isi in [
                    json!({"messages": [{"type": "workerInfo", "data": {}}]}),
                    json!({"messages": [{"type": "roomInfo", "data": {}}]}),
                    json!({"messages": [{"type": "WebcastLikeMessage", "data": {}},
                                        {"type": "WebcastChatMessage", "data": chat}]}),
                ] {
                    soket.send(Message::text(isi.to_string())).unwrap();
                }
            }
            soket.close(Some(CloseFrame { code: kode.into(), reason: "".into() })).unwrap();
            while soket.read().is_ok() {}
        });
        let (kirim, terima) = channel();
        let saluran = Saluran {
            platform: Platform::TikTok,
            kirim,
            bangunkan: Arc::new(|| ()),
            berhenti: Arc::new(AtomicBool::new(false)),
        };
        let hasil = dengarkan(&saluran, &alamat);
        server.join().unwrap();
        (hasil, terima.try_iter().collect())
    }

    #[test]
    fn dari_server_sampai_pesan() {
        let (hasil, kejadian) = coba_server(4005);
        assert!(matches!(hasil, Err(Salah::BelumLive)));
        assert_eq!(kejadian[0], Kejadian::Status(Platform::TikTok, Status::Tersambung));
        assert!(matches!(&kejadian[1], Kejadian::Pesan(p) if p.nama == "Uji"));
        assert_eq!(kejadian.len(), 2);
    }

    #[test]
    fn arti_penolakan_server() {
        assert!(matches!(coba_server(4404).0, Err(Salah::BelumLive)));
        assert!(matches!(coba_server(4555).0, Ok(())));
        assert!(matches!(coba_server(4401).0, Err(Salah::Lain(s)) if s.contains("kunci ditolak")));
        assert!(matches!(coba_server(4429).0, Err(Salah::Lain(s)) if s.contains("batas")));
    }
}
