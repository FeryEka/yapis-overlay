//! YouTube lewat jalur web yang dipakai situsnya sendiri. Tidak resmi, tanpa kunci.
//! Mode resmi dengan kunci milik pengguna menyusul setelah versi 0.1.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::{Hasil, Salah, Saluran, badan, klien_http};
use crate::pesan::{Hapus, Jenis, Kejadian, Pesan, Platform, Potongan, Status};

const AGEN: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:138.0) Gecko/20100101 Firefox/138.0";
const VERSI_WEB: &str = "2.20250620.01.00";
const JEDA: (u64, u64) = (1000, 2500);

pub fn jalan(saluran: &Saluran, channel: &str) -> Hasil<()> {
    let klien = klien_http(AGEN);
    let video = cari_video(&klien, channel)?;
    let info = panggil(&klien, "next", json!({"videoId": video}))?;
    let ruang = &info["contents"]["twoColumnWatchNextResults"]["conversationBar"]["liveChatRenderer"];
    if ruang["isReplay"].as_bool() == Some(true) {
        return Err(Salah::BelumLive);
    }
    let mut lanjutan = ruang["continuations"][0]["reloadContinuationData"]["continuation"]
        .as_str()
        .ok_or_else(|| Salah::Lain("video ini tidak punya live chat".into()))?
        .to_owned();
    let mut pilih_semua = true;

    loop {
        saluran.cek()?;
        let jawaban = panggil(&klien, "live_chat/get_live_chat", json!({"continuation": lanjutan}))?;
        let isi = &jawaban["continuationContents"]["liveChatContinuation"];
        if isi.is_null() {
            return Err(Salah::BelumLive);
        }
        // Bawaan YouTube adalah "Top chat" yang menyaring pesan. Pindah ke semua chat sekali saja.
        if std::mem::take(&mut pilih_semua)
            && let Some(semua) =
                isi["header"]["liveChatHeaderRenderer"]["viewSelector"]["sortFilterSubMenuRenderer"]["subMenuItems"][1]
                    ["continuation"]["reloadContinuationData"]["continuation"]
                    .as_str()
        {
            lanjutan = semua.to_owned();
            continue;
        }
        saluran.status(Status::Tersambung)?;
        for aksi in isi["actions"].as_array().into_iter().flatten() {
            if let Some(pesan) = urai(&aksi["addChatItemAction"]["item"]) {
                saluran.kejadian(Kejadian::Pesan(pesan))?;
            } else if let Some(hapus) = hapusan(aksi) {
                saluran.kejadian(Kejadian::Hapus(Platform::YouTube, hapus))?;
            }
        }
        let berikut = isi["continuations"][0].as_object().and_then(|o| o.values().next()).unwrap_or(&Value::Null);
        lanjutan = berikut["continuation"].as_str().ok_or(Salah::BelumLive)?.to_owned();
        let jeda = berikut["timeoutMs"].as_u64().unwrap_or(JEDA.1).clamp(JEDA.0, JEDA.1);
        thread::sleep(Duration::from_millis(jeda));
    }
}

fn panggil(klien: &ureq::Agent, jalur: &str, mut badan_kirim: Value) -> Hasil<Value> {
    badan_kirim["context"] = json!({"client": {"clientName": "WEB", "clientVersion": VERSI_WEB}});
    let jawaban =
        klien.post(format!("https://www.youtube.com/youtubei/v1/{jalur}?prettyPrint=false")).send_json(&badan_kirim)?;
    Ok(serde_json::from_str(&badan(jawaban)?)?)
}

#[derive(Debug, PartialEq, Eq)]
enum Alamat {
    Video(String),
    Halaman(String),
}

pub fn alamat_benar(teks: &str) -> bool {
    baca_alamat(teks).is_some()
}

/// Menerima @handle, ID channel, link channel, link video, atau ID video.
fn baca_alamat(teks: &str) -> Option<Alamat> {
    let teks = teks.trim().trim_end_matches('/');
    let aman =
        |s: &str| !s.is_empty() && !s.contains(['/', '?', '#', '&', '%', '\\']) && !s.contains(char::is_whitespace);
    let id_video = |s: &str| s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');

    if let Some((_, sisa)) = teks.split_once("youtu.be/") {
        let id = sisa.split(['?', '&', '/']).next()?;
        return id_video(id).then(|| Alamat::Video(id.into()));
    }
    if let Some((_, jalur)) = teks.split_once("youtube.com/") {
        if let Some((_, sisa)) = jalur.split_once("v=") {
            let id = sisa.split('&').next()?;
            return id_video(id).then(|| Alamat::Video(id.into()));
        }
        let bersih = jalur.split('?').next()?;
        let mut bagian = bersih.split('/');
        let pertama = bagian.next()?;
        let kedua = bagian.next().unwrap_or("");
        return match pertama {
            "live" | "shorts" => id_video(kedua).then(|| Alamat::Video(kedua.into())),
            "channel" | "c" | "user" => aman(kedua).then(|| Alamat::Halaman(format!("{pertama}/{kedua}"))),
            _ => aman(pertama).then(|| Alamat::Halaman(pertama.into())),
        };
    }
    if !aman(teks) {
        return None;
    }
    Some(match teks {
        t if t.starts_with('@') => Alamat::Halaman(t.into()),
        t if t.starts_with("UC") && t.len() == 24 => Alamat::Halaman(format!("channel/{t}")),
        t => Alamat::Halaman(format!("@{t}")),
    })
}

fn cari_video(klien: &ureq::Agent, channel: &str) -> Hasil<String> {
    let halaman = match baca_alamat(channel) {
        Some(Alamat::Video(id)) => return Ok(id),
        Some(Alamat::Halaman(halaman)) => halaman,
        None => return Err(Salah::Lain("nama channel tidak benar".into())),
    };
    let jawaban = klien
        .get(format!("https://www.youtube.com/{halaman}/live"))
        // Melewati halaman persetujuan cookie di sebagian negara.
        .header("Cookie", "SOCS=CAI")
        .call()
        .map_err(|salah| match salah {
            ureq::Error::StatusCode(404) => Salah::Lain("channel tidak ditemukan".into()),
            lain => lain.into(),
        })?;
    let html = badan(jawaban)?;
    // Kalau sedang live, alamat resmi halaman ini menunjuk ke videonya.
    html.split_once(r#"<link rel="canonical" href="https://www.youtube.com/watch?v="#)
        .and_then(|(_, sisa)| sisa.get(..11))
        .map(str::to_owned)
        .ok_or(Salah::BelumLive)
}

/// Pesan yang dihapus, atau semua pesan dari akun yang diblokir.
fn hapusan(aksi: &Value) -> Option<Hapus> {
    let ambil = |nama: [&str; 2], isi: &str| nama.iter().find_map(|n| aksi[*n][isi].as_str()).map(str::to_owned);
    ambil(["removeChatItemAction", "markChatItemAsDeletedAction"], "targetItemId").map(Hapus::Pesan).or_else(|| {
        ambil(["removeChatItemByAuthorAction", "markChatItemsByAuthorAsDeletedAction"], "externalChannelId")
            .map(Hapus::Pengirim)
    })
}

fn urai(item: &Value) -> Option<Pesan> {
    let (jenis_yt, isi) = item.as_object()?.iter().next()?;
    let nama = |v: &Value| v["authorName"]["simpleText"].as_str().unwrap_or("?").trim_start_matches('@').to_owned();
    let nilai = || isi["purchaseAmountText"]["simpleText"].as_str().map(str::to_owned);
    let (penulis, potongan, jenis, jumlah) = match jenis_yt.as_str() {
        "liveChatTextMessageRenderer" => (nama(isi), potong(&isi["message"]), Jenis::Chat, None),
        "liveChatPaidMessageRenderer" => (nama(isi), potong(&isi["message"]), Jenis::Donasi, nilai()),
        "liveChatPaidStickerRenderer" => (nama(isi), vec![], Jenis::Donasi, nilai()),
        "liveChatMembershipItemRenderer" => {
            let mut teks = potong(&isi["message"]);
            if teks.is_empty() {
                teks = potong(&isi["headerSubtext"]);
            }
            (nama(isi), teks, Jenis::Sub, Some("Member".into()))
        }
        "liveChatSponsorshipsGiftPurchaseAnnouncementRenderer" => {
            let kepala = &isi["header"]["liveChatSponsorshipsHeaderRenderer"];
            (nama(kepala), potong(&kepala["primaryText"]), Jenis::Gift, Some("Gift member".into()))
        }
        _ => return None,
    };
    Some(Pesan {
        platform: Platform::YouTube,
        id: isi["id"].as_str()?.to_owned(),
        pengirim: isi["authorExternalChannelId"].as_str().unwrap_or("").to_owned(),
        nama: penulis,
        warna: None,
        isi: potongan,
        jenis,
        jumlah,
        sorot: false,
    })
}

fn potong(teks: &Value) -> Vec<Potongan> {
    if let Some(polos) = teks["simpleText"].as_str() {
        return vec![Potongan::Teks(polos.to_owned())];
    }
    let mut hasil: Vec<Potongan> = Vec::new();
    for bagian in teks["runs"].as_array().into_iter().flatten() {
        let emoji = &bagian["emoji"];
        let polos = if emoji.is_null() {
            bagian["text"].as_str().unwrap_or("")
        } else if emoji["isCustomEmoji"].as_bool() == Some(true) {
            let nama = emoji["shortcuts"][0].as_str().or(emoji["emojiId"].as_str()).unwrap_or("emote");
            let gambar = emoji["image"]["thumbnails"].as_array().and_then(|g| g.last());
            if let Some(url) = gambar.and_then(|g| g["url"].as_str()) {
                hasil.push(Potongan::Emote { nama: nama.trim_matches(':').to_owned(), url: url.to_owned() });
                continue;
            }
            nama
        } else {
            // Emoji biasa: emojiId berisi karakternya langsung.
            emoji["emojiId"].as_str().unwrap_or("")
        };
        match hasil.last_mut() {
            Some(Potongan::Teks(akhir)) => akhir.push_str(polos),
            _ if polos.is_empty() => {}
            _ => hasil.push(Potongan::Teks(polos.to_owned())),
        }
    }
    hasil
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alamat() {
        let hal = |s: &str| Some(Alamat::Halaman(s.into()));
        assert_eq!(baca_alamat("@contoh"), hal("@contoh"));
        assert_eq!(baca_alamat("contoh"), hal("@contoh"));
        assert_eq!(baca_alamat("https://www.youtube.com/@contoh/live"), hal("@contoh"));
        assert_eq!(baca_alamat("https://youtu.be/abcdefghij1?t=3"), Some(Alamat::Video("abcdefghij1".into())));
        assert_eq!(
            baca_alamat("https://www.youtube.com/watch?v=abcdefghij1&t=3"),
            Some(Alamat::Video("abcdefghij1".into()))
        );
        assert_eq!(baca_alamat("../rusak"), None);
        assert_eq!(baca_alamat(""), None);
    }

    #[test]
    fn super_chat_dengan_emote() {
        let item = json!({"liveChatPaidMessageRenderer": {
            "id": "y1", "authorName": {"simpleText": "@Andi Contoh"},
            "purchaseAmountText": {"simpleText": "Rp20.000"},
            "message": {"runs": [{"text": "semangat "}, {"emoji": {"emojiId": "😀"}},
                {"emoji": {"emojiId": "UC/x", "isCustomEmoji": true, "shortcuts": [":_uji:"],
                    "image": {"thumbnails": [{"url": "https://contoh.test/a.png"}]}}}]}
        }});
        let p = urai(&item).unwrap();
        assert_eq!((p.nama.as_str(), p.jenis, p.jumlah.as_deref()), ("Andi Contoh", Jenis::Donasi, Some("Rp20.000")));
        assert_eq!(p.isi[0], Potongan::Teks("semangat 😀".into()));
        assert!(matches!(&p.isi[1], Potongan::Emote { nama, .. } if nama == "_uji"));
    }

    #[test]
    fn hapusan_moderator() {
        assert_eq!(hapusan(&json!({"removeChatItemAction": {"targetItemId": "y1"}})), Some(Hapus::Pesan("y1".into())));
        assert_eq!(
            hapusan(&json!({"removeChatItemByAuthorAction": {"externalChannelId": "UCuji"}})),
            Some(Hapus::Pengirim("UCuji".into()))
        );
        assert_eq!(hapusan(&json!({"lain": 1})), None);
    }

    #[test]
    fn data_aneh_tidak_membuat_panik() {
        for item in [json!(null), json!({}), json!({"liveChatTextMessageRenderer": {}}), json!({"baru": 1})] {
            assert!(urai(&item).is_none());
        }
    }
}
