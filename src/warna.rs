//! Palet warna dan aturan supaya nama tetap terbaca di latar gelap.

pub const KUNING: u32 = 0xFFFA00;
pub const PUTIH_KERTAS: u32 = 0xF5F5F0;
pub const HITAM: u32 = 0x171717;
pub const HIJAU: u32 = 0x53C678;
pub const JINGGA: u32 = 0xF2B632;
pub const MERAH: u32 = 0xFF6B60;

/// Warna nama kalau platform tidak mengirim warna.
const PALET: [u32; 6] = [0xFF8FA3, 0x7BE495, 0x8FC7FF, 0xE3B5FF, 0xFFB38A, 0x7FE3E0];
const TERANG_MINIMAL: f32 = 0.4;

fn saluran(rgb: u32) -> [f32; 3] {
    [16, 8, 0].map(|geser| ((rgb >> geser) & 0xFF) as f32 / 255.0)
}

/// Terang relatif menurut WCAG, 0 sampai 1.
fn terang(rgb: u32) -> f32 {
    let [r, g, b] = saluran(rgb).map(|k| if k <= 0.04045 { k / 12.92 } else { ((k + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn campur_putih(rgb: u32, bagian: f32) -> u32 {
    saluran(rgb).iter().fold(0, |hasil, k| hasil << 8 | ((k + (1.0 - k) * bagian) * 255.0).round() as u32)
}

pub fn warna_nama(dari_platform: Option<u32>, nama: &str) -> u32 {
    let asal = dari_platform.unwrap_or_else(|| {
        let kunci = nama.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        PALET[kunci % PALET.len()]
    });
    (0..=10).map(|i| campur_putih(asal, i as f32 / 10.0)).find(|w| terang(*w) >= TERANG_MINIMAL).unwrap_or(PUTIH_KERTAS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warna_gelap_dibuat_terang() {
        for gelap in [0x000000, 0x0000FF, 0x171717, 0x8A2BE2] {
            assert!(terang(warna_nama(Some(gelap), "uji")) >= TERANG_MINIMAL);
        }
    }

    #[test]
    fn warna_terang_tidak_diubah_dan_palet_tetap() {
        assert_eq!(warna_nama(Some(0x7BE495), "uji"), 0x7BE495);
        assert_eq!(warna_nama(None, "budi"), warna_nama(None, "budi"));
    }
}
