# Yapis Overlay

Chat live di atas game, untuk streamer yang cuma punya satu layar. Ringan, gratis, dan tidak terlihat penonton.

*Lightweight live chat overlay for single-monitor streamers (Windows). YouTube, Twitch, Kick, and TikTok in one list, click-through, hidden from OBS.*

**[Unduh](https://github.com/FeryEka/yapis-overlay/releases)** · [Cara pakai](#cara-pakai) · [Privasi](#privasi-dan-keamanan) · [Lapor masalah](https://github.com/FeryEka/yapis-overlay/issues) · [Donasi](https://tako.id/Rykara)

| Overlay di atas game | Jendela chat terpisah | Setelan |
|---|---|---|
| ![Overlay chat](gambar/overlay.png) | ![Jendela chat dengan tab per platform](gambar/chat.png) | ![Jendela setelan](gambar/setelan.png) |

> **Versi beta.** Belum banyak dites di game dan PC lain. Ada masalah? Tulis di [Issues](https://github.com/FeryEka/yapis-overlay/issues).

## Yang bisa dilakukan

- Chat YouTube, Twitch, Kick, dan TikTok dalam satu daftar.
- Emote tampil sebagai gambar. Donasi, sub, dan gift tampil kuning, minimal 30 detik.
- Pesan yang dihapus moderator ikut hilang.
- Bot dan kata pilihanmu bisa disembunyikan. Namamu dan kata penting diberi bingkai kuning.
- Bunyi pelan saat ada chat (bawaan: mati).
- Klik tembus ke game.
- Jendela chat terpisah dengan tab Semua, YouTube, Twitch, Kick, dan TikTok. Bisa dinyalakan dan dimatikan.
- Disembunyikan dari rekaman layar, termasuk OBS.
- Mode gelap untuk jendela setelan.
- Dua gaya: Gelembung dan Panel. Ukuran, letak, dan gelap latar bisa diatur.
- Tidak perlu login. Khusus TikTok, butuh kunci gratis (lihat di bawah).

Diukur di laptop i5-8250U dengan 3 platform tersambung: RAM sekitar 16 MB (sekitar 20 MB dengan jendela chat terpisah), CPU di bawah 1%. Pengaruh ke FPS game belum diukur.

## Cara pakai

1. Unduh dari [Releases](https://github.com/FeryEka/yapis-overlay/releases). Pilih salah satu:
   - `Pasang-Yapis-Overlay-....exe`: pemasang, dengan ikon di desktop dan menu Start. Tidak butuh hak admin.
   - `yapis-overlay.exe`: langsung dibuka tanpa dipasang.
2. Buka app-nya. Isi nama channel, lalu klik **Simpan dan sambungkan**.
3. Tekan `Ctrl+Alt+L` untuk menggeser overlay. Tekan lagi untuk mengunci.
4. Tekan `Ctrl+Alt+O` untuk sembunyi atau tampil.
5. Pengaturan dan tombol keluar ada di ikon kuning dekat jam.

Punya layar kedua? Nyalakan **Jendela chat terpisah** di Setelan, tab Channel.

### Saring chat

Buka Setelan, tab **Saring**.

- **Sembunyikan bot**: menyembunyikan bot umum seperti Nightbot dan StreamElements. Bawaan: aktif.
- **Sembunyikan kata**: pesan yang memuat kata itu tidak tampil. Pada donasi, yang disembunyikan hanya tulisannya.
- **Sorot kata**: pesan diberi bingkai kuning. Nama channel-mu otomatis disorot, kecuali kalau yang diisi ID channel atau link video.
- **Suara**: `Penting` berbunyi untuk pesan yang disorot, donasi, sub, dan gift. Suaranya bisa ikut masuk ke stream.

### TikTok (percobaan)

TikTok tidak punya jalur resmi untuk membaca chat live. App ini memakai [Euler Stream](https://www.eulerstream.com/), layanan pihak lain.

1. Daftar gratis di Euler Stream dan buat API key.
2. Buka Setelan, tab **TikTok**. Isi nama channel dan tempel kuncinya.
3. Klik **Simpan dan sambungkan**.

Jatah gratisnya terbatas dan diatur Euler Stream. Gift di bawah 10 koin tampil sebagai chat biasa.

## Syarat

Atur game ke mode **Borderless** atau **Windowed**. Mode fullscreen penuh bisa menutupi overlay.

Butuh Windows 10 versi 2004 atau lebih baru, 64-bit.

## Windows menampilkan peringatan?

App ini belum punya tanda tangan digital, jadi SmartScreen bisa muncul. Unduh hanya dari halaman Releases ini. Untuk memastikan file asli, cocokkan hasil perintah ini dengan `SHA256SUMS.txt`:

```powershell
Get-FileHash .\nama-file.exe
```

Mulai versi 0.2.2, file exe dibuat otomatis oleh GitHub dari kode di repo ini. Versi 0.2.0 dan 0.2.1 dibuat di PC pembuat app. Kalau ragu, kamu bisa [membuatnya sendiri dari kode](#membuat-dari-kode).

## Privasi dan keamanan

- Chat tidak disimpan ke disk. Tidak ada data yang dikirim ke pembuat app.
- App hanya menghubungi YouTube, Twitch, Kick, dan server gambar emote milik platform.
- Kalau TikTok dipakai, nama channel dan kuncimu dikirim ke Euler Stream. Kuncinya disimpan di Windows Credential Manager, bukan di file setelan. Hapus lewat tombol **Hapus kunci** sebelum membuang app.
- App tidak menyuntik kode ke game dan tidak membaca memori game. Tetap baca aturan game yang kamu mainkan; tidak ada jaminan dari pembuat game.
- Setelan disimpan di `%APPDATA%\yapis-overlay\setelan.json`. Untuk membuang app, hapus lewat **Apps & features** (atau hapus exe-nya), lalu hapus folder itu.

## Batasan

- Chat YouTube, Kick, dan TikTok memakai jalur yang tidak resmi. Bisa berhenti kapan saja kalau mereka mengubah situsnya.
- Emote 7TV, BTTV, dan FFZ belum tampil sebagai gambar.
- Hanya untuk membaca. Belum bisa membalas chat.
- Penonton tidak melihat overlay ini. Untuk mengecek sendiri, rekam sebentar dengan OBS sebelum live.

Yapis Overlay tidak terkait dengan YouTube, Twitch, Kick, TikTok, atau Euler Stream. Semua merek milik pemiliknya masing-masing.

## Membuat dari kode

Butuh Rust dan Visual Studio Build Tools (C++).

```
cargo build --release
```

## Dukung

Yapis Overlay gratis. Kalau app ini membantu, kamu bisa donasi lewat [tako.id/Rykara](https://tako.id/Rykara). Terima kasih!

## Lisensi

© 2026 [RykaraLabs](https://github.com/FeryEka). Lisensi [MIT](LICENSE). Lisensi library pihak ketiga ikut di setiap rilis.
