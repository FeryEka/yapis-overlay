//! Kick lewat server chat yang dipakai situsnya sendiri (Centrifugo). Tidak resmi,
//! tanpa login. Alamat server dan token pengunjung diminta tiap kali menyambung.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Hasil, Salah, Saluran, Sambungan, badan, klien_http, nama_dari_alamat};
use crate::pesan::{Hapus, Jenis, Kejadian, Pesan, Platform, Potongan, Status, baca_warna};

const API: &str = "https://web.kick.com/api/v1/realtime";

pub fn jalan(saluran: &Saluran, channel: &str) -> Hasil<()> {
    let nama = nama_channel(channel).ok_or_else(|| Salah::Lain("nama channel tidak benar".into()))?;
    let klien = klien_http("yapis-overlay");
    let (ruang, id_channel) = cari_ruang(&klien, &nama)?;
    let pengunjung = id_acak();

    let mut sambungan = Sambungan::buka(&cari_server(&klien, id_channel, &pengunjung)?)?;
    let karcis = minta_token(&klien, &pengunjung)?;
    sambungan.kirim(json!({"id": 1, "connect": {"token": &karcis, "name": "js"}}).to_string())?;

    let topik = [format!("chatrooms.{ruang}.v2"), format!("chatroom_{ruang}"), format!("channel_{id_channel}")];
    let mut perbarui_pada = None;
    let mut nomor = topik.len() as u64 + 1;
    loop {
        saluran.cek()?;
        let teks = sambungan.terima("{}")?;
        // Satu kiriman bisa berisi beberapa JSON, satu per baris.
        for baris in teks.lines() {
            let Ok(data) = serde_json::from_str::<Value>(baris) else { continue };
            if data.as_object().is_some_and(|o| o.is_empty()) {
                sambungan.kirim("{}".into())?; // ping dari server
            } else if let Some(kode) = data["error"]["code"].as_u64() {
                return Err(Salah::Lain(format!("Kick menolak (kode {kode})")));
            } else if data["connect"].is_object() {
                perbarui_pada = batas_token(&data["connect"]);
                for (i, nama) in topik.iter().enumerate() {
                    sambungan.kirim(json!({"id": i + 2, "subscribe": {"channel": nama}}).to_string())?;
                }
            } else if data["refresh"].is_object() {
                perbarui_pada = batas_token(&data["refresh"]);
            } else if data["subscribe"].is_object() && data["id"] == 2 {
                saluran.status(Status::Tersambung)?;
            } else if data["push"]["disconnect"].is_object() {
                return Ok(());
            } else {
                let kiriman = &data["push"]["pub"]["data"];
                // Isi pesan adalah JSON di dalam teks JSON.
                let isi = kiriman["data"].as_str().and_then(|d| serde_json::from_str(d).ok());
                let (nama, isi) = (kiriman["event"].as_str().unwrap_or(""), isi.unwrap_or(Value::Null));
                if let Some(pesan) = urai(nama, &isi) {
                    saluran.kejadian(Kejadian::Pesan(pesan))?;
                } else if let Some(hapus) = hapusan(nama, &isi) {
                    saluran.kejadian(Kejadian::Hapus(Platform::Kick, hapus))?;
                }
            }
        }
        if perbarui_pada.is_some_and(|batas| Instant::now() >= batas) {
            perbarui_pada = None;
            nomor += 1;
            let karcis = minta_token(&klien, &pengunjung)?;
            sambungan.kirim(json!({"id": nomor, "refresh": {"token": &karcis}}).to_string())?;
        }
    }
}

/// Token diperbarui saat umurnya sudah 80%.
fn batas_token(info: &Value) -> Option<Instant> {
    let detik = info["ttl"].as_u64()?;
    Some(Instant::now() + Duration::from_secs(detik * 4 / 5))
}

/// ID acak berbentuk UUID, baru tiap kali menyambung. Tidak terkait identitas pengguna.
fn id_acak() -> String {
    let acak = || RandomState::new().build_hasher().finish();
    let (a, b) = (acak(), acak());
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xFFFF,
        a & 0xFFF,
        (b >> 48) & 0x3FFF | 0x8000,
        b & 0xFFFF_FFFF_FFFF
    )
}

fn kirim_api(klien: &ureq::Agent, jalur: &str, isi: &Value) -> Hasil<Value> {
    let jawaban = klien.post(format!("{API}/{jalur}")).header("Accept", "application/json").send_json(isi)?;
    Ok(serde_json::from_str(&badan(jawaban)?)?)
}

fn cari_server(klien: &ureq::Agent, id_channel: u64, pengunjung: &str) -> Hasil<String> {
    let isi = json!({
        "client": {"id": pengunjung, "type": "web"},
        "capabilities": {"accepted_providers": [{"provider": "centrifugo"}]}
    });
    let jawaban = kirim_api(klien, &format!("channels/{id_channel}/chat/connection"), &isi)?;
    jawaban["data"]["connections"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|s| s["provider"] == "centrifugo")
        .and_then(|s| s["credentials"]["url"].as_str())
        .filter(|url| url.starts_with("wss://"))
        .map(str::to_owned)
        .ok_or_else(|| Salah::Lain("Kick mengganti cara sambung, perlu pembaruan app".into()))
}

fn minta_token(klien: &ureq::Agent, pengunjung: &str) -> Hasil<String> {
    let jawaban = kirim_api(klien, "auth/connection", &json!({"client_id": pengunjung}))?;
    jawaban["data"]["token"].as_str().map(str::to_owned).ok_or_else(|| Salah::Lain("Kick tidak memberi token".into()))
}

pub fn nama_channel(teks: &str) -> Option<String> {
    let nama = nama_dari_alamat(teks.trim().trim_start_matches('@'), "kick.com/").to_ascii_lowercase();
    let benar = !nama.is_empty() && nama.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    benar.then_some(nama)
}

fn cari_ruang(klien: &ureq::Agent, nama: &str) -> Hasil<(u64, u64)> {
    let jawaban = klien
        .get(format!("https://kick.com/api/v2/channels/{nama}"))
        .header("Accept", "application/json")
        .call()
        .map_err(|salah| match salah {
            ureq::Error::StatusCode(404) => Salah::Lain("channel tidak ditemukan".into()),
            lain => lain.into(),
        })?;
    let info: Value = serde_json::from_str(&badan(jawaban)?)?;
    match (info["chatroom"]["id"].as_u64(), info["id"].as_u64()) {
        (Some(ruang), Some(channel)) => Ok((ruang, channel)),
        _ => Err(Salah::Lain("jawaban Kick tidak dikenal".into())),
    }
}

/// ID dari Kick kadang berupa angka, kadang teks.
fn id_teks(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned).or_else(|| v.as_u64().map(|n| n.to_string()))
}

fn hapusan(kejadian: &str, isi: &Value) -> Option<Hapus> {
    match kejadian.rsplit('\\').next()? {
        "MessageDeletedEvent" => id_teks(&isi["message"]["id"]).map(Hapus::Pesan),
        "UserBannedEvent" => id_teks(&isi["user"]["id"]).map(Hapus::Pengirim),
        "ChatroomClearEvent" => Some(Hapus::Semua),
        _ => None,
    }
}

fn urai(kejadian: &str, isi: &Value) -> Option<Pesan> {
    let nama_kejadian = kejadian.rsplit('\\').next()?;
    let teks = |v: &Value| v.as_str().map(str::to_owned);
    let (id, nama, warna, potongan, jenis, jumlah) = match nama_kejadian {
        "ChatMessageEvent" => {
            let pengirim = &isi["sender"];
            (
                teks(&isi["id"])?,
                teks(&pengirim["username"])?,
                pengirim["identity"]["color"].as_str().and_then(baca_warna),
                potong_emote(isi["content"].as_str().unwrap_or("")),
                Jenis::Chat,
                None,
            )
        }
        "SubscriptionEvent" => {
            let nama = teks(&isi["username"])?;
            let bulan = isi["months"].as_u64().unwrap_or(1);
            (format!("sub-{nama}-{bulan}"), nama, None, vec![], Jenis::Sub, Some(format!("{bulan} bulan")))
        }
        "GiftedSubscriptionsEvent" => {
            // Gift besar dikirim berpotong-potong; potongan pertama sudah memuat totalnya.
            let potongan = &isi["chunk_details"];
            if potongan["chunk_index"].as_u64().unwrap_or(0) > 0 {
                return None;
            }
            let nama = teks(&isi["gifter_username"])?;
            let penerima = isi["gifted_usernames"].as_array().map_or(1, Vec::len) as u64;
            let jumlah = isi["gifted_total"].as_u64().unwrap_or(penerima);
            let id = teks(&potongan["correlation_id"])
                .unwrap_or_else(|| format!("gift-{nama}-{}-{jumlah}", isi["gifter_total"]));
            (id, nama, None, vec![], Jenis::Gift, Some(format!("{jumlah} gift sub")))
        }
        "KicksGifted" => {
            let nilai = isi["gift"]["amount"].as_u64()?;
            (
                teks(&isi["gift_transaction_id"]).or_else(|| teks(&isi["id"]))?,
                teks(&isi["sender"]["username"])?,
                isi["sender"]["username_color"].as_str().and_then(baca_warna),
                potong_emote(isi["message"].as_str().unwrap_or("")),
                Jenis::Donasi,
                Some(format!("{nilai} Kicks")),
            )
        }
        _ => return None,
    };
    let pengirim = id_teks(&isi["sender"]["id"]).unwrap_or_default();
    Some(Pesan { platform: Platform::Kick, id, pengirim, nama, warna, isi: potongan, jenis, jumlah, sorot: false })
}

/// Emote ditulis sebagai `[emote:123:nama]` di dalam teks.
fn potong_emote(mut teks: &str) -> Vec<Potongan> {
    let mut hasil = Vec::new();
    let mut biasa = String::new();
    while let Some(awal) = teks.find("[emote:") {
        let calon = &teks[awal + 7..];
        let emote = calon.split_once(']').and_then(|(dalam, sisa)| {
            let (id, nama) = dalam.split_once(':')?;
            (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some((id, nama, sisa))
        });
        let Some((id, nama, sisa)) = emote else {
            biasa.push_str(&teks[..awal + 7]);
            teks = calon;
            continue;
        };
        biasa.push_str(&teks[..awal]);
        if !biasa.is_empty() {
            hasil.push(Potongan::Teks(std::mem::take(&mut biasa)));
        }
        hasil.push(Potongan::Emote {
            nama: nama.to_owned(),
            url: format!("https://files.kick.com/emotes/{id}/fullsize"),
        });
        teks = sisa;
    }
    biasa.push_str(teks);
    if !biasa.is_empty() {
        hasil.push(Potongan::Teks(biasa));
    }
    hasil
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_dan_emote() {
        let isi = json!({"id": "k1", "content": "mantap [emote:37226:KEKW] [emote:rusak",
            "sender": {"username": "tono_uji", "identity": {"color": "#75FD46"}}});
        let p = urai("App\\Events\\ChatMessageEvent", &isi).unwrap();
        assert_eq!((p.nama.as_str(), p.warna), ("tono_uji", Some(0x75FD46)));
        assert_eq!(p.isi.len(), 3);
        assert!(matches!(&p.isi[1], Potongan::Emote { nama, .. } if nama == "KEKW"));
        assert_eq!(p.isi[2], Potongan::Teks(" [emote:rusak".into()));
    }

    #[test]
    fn hapusan_moderator() {
        let h = |nama: &str, isi: Value| hapusan(&format!("App\\Events\\{nama}"), &isi);
        assert_eq!(h("MessageDeletedEvent", json!({"message": {"id": "k1"}})), Some(Hapus::Pesan("k1".into())));
        assert_eq!(h("UserBannedEvent", json!({"user": {"id": 77}})), Some(Hapus::Pengirim("77".into())));
        assert_eq!(h("ChatroomClearEvent", json!({"id": "x"})), Some(Hapus::Semua));
        assert_eq!(h("UserBannedEvent", Value::Null), None);
    }

    #[test]
    fn gift_sub() {
        let isi = json!({"gifter_username": "uji", "gifted_usernames": ["a", "b"], "gifter_total": 7});
        let p = urai("App\\Events\\GiftedSubscriptionsEvent", &isi).unwrap();
        assert_eq!((p.jenis, p.jumlah.as_deref()), (Jenis::Gift, Some("2 gift sub")));
    }

    #[test]
    fn gift_besar_dihitung_sekali() {
        let potong = |i: u64| {
            json!({"gifter_username": "uji", "gifted_usernames": ["a"], "gifted_total": 50,
            "chunk_details": {"chunk_index": i, "total_chunks": 5, "correlation_id": "c1"}})
        };
        assert_eq!(urai("GiftedSubscriptionsEvent", &potong(0)).unwrap().jumlah.as_deref(), Some("50 gift sub"));
        assert!(urai("GiftedSubscriptionsEvent", &potong(1)).is_none());
    }

    #[test]
    fn id_acak_berbentuk_uuid() {
        let id = id_acak();
        assert_eq!((id.len(), id.matches('-').count(), id.as_bytes()[14]), (36, 4, b'4'));
        assert_ne!(id, id_acak());
    }

    #[test]
    fn data_aneh_tidak_membuat_panik() {
        for nama in ["App\\Events\\ChatMessageEvent", "KicksGifted", "SubscriptionEvent", ""] {
            assert!(urai(nama, &Value::Null).is_none());
        }
    }
}
