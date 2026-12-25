// Mengumpulkan teks lisensi semua library yang masuk ke exe.
// Jalankan: node aset/kumpul-lisensi.js > LISENSI-PIHAK-KETIGA.txt
const { execFileSync } = require('child_process'), fs = require('fs'), path = require('path');
const jalan = (...a) => execFileSync('cargo', a, { encoding: 'utf8', maxBuffer: 1 << 28 });
const target = 'x86_64-pc-windows-msvc';
const dipakai = new Set(jalan('tree', '--target', target, '-e', 'normal', '--prefix', 'none', '-f', '{p}')
  .split('\n').map(b => b.trim().split(' ').slice(0, 2).join(' ')).filter(Boolean));
const { packages } = JSON.parse(jalan('metadata', '--format-version', '1', '--filter-platform', target));
let keluar = 'Library pihak ketiga di dalam Yapis Overlay\n';
const kosong = [];
for (const p of packages.sort((a, b) => a.name.localeCompare(b.name))) {
  if (p.name === 'yapis-overlay' || !dipakai.has(`${p.name} v${p.version}`)) continue;
  const folder = path.dirname(p.manifest_path);
  const berkas = fs.readdirSync(folder).filter(f => /^(licen[sc]e|copying|notice|copyright)/i.test(f) && fs.statSync(path.join(folder, f)).isFile());
  keluar += `\n${'='.repeat(72)}\n${p.name} ${p.version}\nLisensi: ${p.license || '-'}\nSumber: ${p.repository || '-'}\n`;
  if (!berkas.length) kosong.push(p.name);
  for (const f of berkas) keluar += `\n--- ${f}\n${fs.readFileSync(path.join(folder, f), 'utf8').replace(/\r\n/g, '\n').trim()}\n`;
}
process.stdout.write(keluar);
if (kosong.length) console.error('Tanpa file lisensi: ' + kosong.join(', '));
