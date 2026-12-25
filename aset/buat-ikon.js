// Membuat ikon.ico: balon chat kuning. Jalankan: node aset/buat-ikon.js
const fs = require('fs'), path = require('path');
const K = [0x00, 0xFA, 0xFF], H = [0x17, 0x17, 0x17];
function warna(x, y) { // koordinat 0..32
  const dx = Math.max(4 - x, x - 28, 0), dy = Math.max(4 - y, y - 20, 0);
  const badan = x >= 1 && x <= 31 && y >= 1 && y <= 23 && dx * dx + dy * dy <= 9;
  const ekor = y >= 23 && y <= 30 && x >= 6 && x <= 14 - (y - 23);
  if (!badan && !ekor) return null;
  const garis = (y >= 7.5 && y <= 10.5 && x >= 7 && x <= 25) || (y >= 13.5 && y <= 16.5 && x >= 7 && x <= 18);
  return garis ? H : K;
}
function gambar(n) {
  const S = 4, px = Buffer.alloc(n * n * 4);
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    let a = 0, c = [0, 0, 0];
    for (let i = 0; i < S; i++) for (let j = 0; j < S; j++) {
      const w = warna((x + (i + .5) / S) * 32 / n, (y + (j + .5) / S) * 32 / n);
      if (w) { a++; w.forEach((v, k) => c[k] += v); }
    }
    const o = ((n - 1 - y) * n + x) * 4;
    if (a) c.forEach((v, k) => px[o + k] = Math.round(v / a));
    px[o + 3] = Math.round(a * 255 / (S * S));
  }
  const kepala = Buffer.alloc(40);
  kepala.writeUInt32LE(40, 0); kepala.writeInt32LE(n, 4); kepala.writeInt32LE(n * 2, 8);
  kepala.writeUInt16LE(1, 12); kepala.writeUInt16LE(32, 14);
  return Buffer.concat([kepala, px, Buffer.alloc(Math.ceil(n / 32) * 4 * n)]);
}
const ukuran = [16, 20, 24, 32, 48, 64], isi = ukuran.map(gambar);
const kepala = Buffer.alloc(6 + 16 * ukuran.length);
kepala.writeUInt16LE(1, 2); kepala.writeUInt16LE(ukuran.length, 4);
let letak = kepala.length;
ukuran.forEach((n, i) => {
  const o = 6 + 16 * i;
  kepala[o] = n; kepala[o + 1] = n;
  kepala.writeUInt16LE(1, o + 4); kepala.writeUInt16LE(32, o + 6);
  kepala.writeUInt32LE(isi[i].length, o + 8); kepala.writeUInt32LE(letak, o + 12);
  letak += isi[i].length;
});
fs.writeFileSync(path.join(__dirname, 'ikon.ico'), Buffer.concat([kepala, ...isi]));
