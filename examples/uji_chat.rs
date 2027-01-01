//! T0, uji 2 sampai 4: apakah chat terbaca?
//!
//! `cargo run --release --example uji_chat -- <youtube|twitch|kick> <channel> [detik] [--isi]`
//! Tanpa `--isi`, hanya jumlah yang dicetak supaya chat orang tidak tersimpan di log.

use std::collections::BTreeMap;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use yapis_overlay::konektor;
use yapis_overlay::pesan::{Kejadian, Platform, Potongan, Status};

fn main() {
    let argumen: Vec<String> = std::env::args().skip(1).collect();
    let platform = match argumen.first().map(String::as_str) {
        Some("youtube") => Platform::YouTube,
        Some("twitch") => Platform::Twitch,
        Some("kick") => Platform::Kick,
        _ => return eprintln!("Pakai: uji_chat <youtube|twitch|kick> <channel> [detik] [--isi]"),
    };
    let Some(nama) = argumen.get(1) else { return eprintln!("Nama channel kosong") };
    let detik = argumen.get(2).and_then(|d| d.parse().ok()).unwrap_or(30);
    let cetak_isi = argumen.iter().any(|a| a == "--isi");

    let (kirim, terima) = channel();
    let _kendali = konektor::mulai(platform, nama.clone(), kirim, std::sync::Arc::new(|| ()));

    let selesai = Instant::now() + Duration::from_secs(detik);
    let mut jumlah: BTreeMap<String, u32> = BTreeMap::new();
    let mut status_lama = None;
    while let Ok(kejadian) = terima.recv_timeout(selesai.saturating_duration_since(Instant::now())) {
        match kejadian {
            Kejadian::Status(_, status) => {
                if status_lama.as_ref() != Some(&status) {
                    println!("status: {status:?}");
                    if matches!(status, Status::Gagal(_)) {
                        *jumlah.entry("gagal".into()).or_default() += 1;
                    }
                    status_lama = Some(status);
                }
            }
            Kejadian::Hapus(..) => *jumlah.entry("hapus".into()).or_default() += 1,
            Kejadian::Emote(..) => {}
            Kejadian::Pesan(pesan) => {
                *jumlah.entry(format!("{:?}", pesan.jenis)).or_default() += 1;
                let emote = pesan.isi.iter().filter(|p| matches!(p, Potongan::Emote { .. })).count();
                *jumlah.entry("emote".into()).or_default() += emote as u32;
                if cetak_isi {
                    println!("{pesan:?}");
                }
            }
        }
    }
    println!("{platform:?} selama {detik} detik: {jumlah:?}");
}
