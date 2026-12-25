//! Bunyi pendek saat ada chat. Dibuat dari rumus, jadi tidak perlu file suara.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

/// Chat ramai tidak boleh jadi berisik.
const JARAK: Duration = Duration::from_secs(3);
const PER_DETIK: u32 = 22_050;

#[derive(Default)]
pub struct Pembunyi(Option<Instant>);

impl Pembunyi {
    pub fn bunyi(&mut self) {
        if self.0.is_some_and(|t| t.elapsed() < JARAK) {
            return;
        }
        self.0 = Some(Instant::now());
        // Data harus tetap ada selama bunyi diputar, jadi disimpan sampai app ditutup.
        static DATA: OnceLock<Vec<u8>> = OnceLock::new();
        let data = DATA.get_or_init(buat_wav);
        let _ = unsafe { PlaySoundW(PCWSTR(data.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
}

/// WAV mono 16 bit: dua nada lembut yang cepat hilang.
fn buat_wav() -> Vec<u8> {
    let titik = PER_DETIK / 5;
    let ukuran = titik * 2;
    let mut wav = Vec::with_capacity(44 + ukuran as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + ukuran).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(PER_DETIK.to_le_bytes());
    wav.extend((PER_DETIK * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(ukuran.to_le_bytes());
    for i in 0..titik {
        let t = i as f32 / PER_DETIK as f32;
        let nada = |hz: f32| (t * hz * std::f32::consts::TAU).sin();
        // Naik 5 milidetik di awal supaya tidak ada bunyi "tek".
        let keras = (t / 0.005).min(1.0) * (-t * 22.0).exp() * 0.18;
        let nilai = (nada(880.0) * 0.6 + nada(1320.0) * 0.4) * keras;
        wav.extend(((nilai * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_benar_dan_pelan() {
        let wav = buat_wav();
        assert_eq!(wav.len(), 44 + (PER_DETIK / 5 * 2) as usize);
        let keras = wav[44..].chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs()).max();
        assert!((1000..8000).contains(&keras.unwrap()));
    }
}
