// CI: installs the old test version, serves the update and prints what the app reports about itself.
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs'; import http from 'node:http'; import os from 'node:os'; import path from 'node:path';
const kind = process.argv[2] || process.platform, rep = path.join(fs.realpathSync(os.tmpdir()), 'nd-report.txt'), wait = (ms) => new Promise((r) => setTimeout(r, ms));
const run = (c, ...a) => execFileSync(c, a, { stdio: ['ignore', 'pipe', 'inherit'], encoding: 'utf8' });
fs.rmSync(rep, { force: true });
const NEW = JSON.parse(fs.readFileSync('t/new/latest.json', 'utf8')).version, same = (v) => v.replace('+', '.') === NEW.replace('+', '.'); // Windows writes 1.3.3.1
let spoiled = false; // the first download has one changed byte, the next ones are right
http.createServer((q, r) => {
  const f = 't/new/' + path.basename(q.url); if (!fs.existsSync(f)) { r.writeHead(404); return r.end(); }
  const b = fs.readFileSync(f); if (!f.endsWith('.json') && !spoiled) { spoiled = true; b[b.length >> 1] ^= 1; }
  r.writeHead(200, { 'Content-Length': b.length }); r.end(b);
}).listen(8123, '127.0.0.1');

const start = (c, ...a) => spawn(c, a, { stdio: 'inherit', detached: true }).unref();
let installed;
if (kind === 'win32') {
  run(path.resolve('t/old/ninedarter-windows-setup.exe'), '/S'); const d = path.join(process.env.LOCALAPPDATA, 'ninedarter'); console.log(fs.readdirSync(d).join(' ')); start(path.join(d, 'ninedarter.exe'));
  installed = () => run('powershell', '-NoProfile', '-Command', `(Get-Item '${path.join(d, 'ninedarter.exe')}').VersionInfo.ProductVersion`).trim();
} else if (kind === 'darwin') {
  run('hdiutil', 'attach', '-nobrowse', '-mountpoint', '/tmp/nd', 't/old/ninedarter-mac.dmg'); run('cp', '-R', '/tmp/nd/ninedarter.app', '/Applications/'); run('hdiutil', 'detach', '/tmp/nd');
  const A = '/Applications/ninedarter.app'; run('codesign', '--verify', '--deep', '--strict', A); console.log(run('lipo', '-archs', A + '/Contents/MacOS/ninedarter').trim()); run('open', A);
  installed = () => { run('codesign', '--verify', '--deep', '--strict', A); return run('defaults', 'read', A + '/Contents/Info.plist', 'CFBundleShortVersionString').trim(); };
} else if (kind === 'deb') {
  fs.rmSync(path.join(os.homedir(), '.local/share/com.renstek.ninedarter'), { recursive: true, force: true });
  run('sudo', 'apt-get', 'install', '-y', path.resolve('t/old/ninedarter-linux.deb')); start('ninedarter'); installed = () => run('dpkg-query', '-W', '-f', '${Version}', 'ninedarter');
} else {
  fs.mkdirSync('app', { recursive: true }); fs.copyFileSync('t/old/ninedarter-linux.AppImage', 'app/ninedarter.AppImage'); fs.chmodSync('app/ninedarter.AppImage', 0o755); start(path.resolve('app/ninedarter.AppImage'));
  installed = () => (fs.readFileSync('app/ninedarter.AppImage').equals(fs.readFileSync('t/new/ninedarter-linux.AppImage')) ? NEW : 'old file');
}
const shot = (n) => { const f = path.resolve(`shots/${kind}-${n}.png`); try {
  if (kind === 'darwin') run('screencapture', '-x', f); else if (kind === 'win32') run('powershell', '-NoProfile', '-Command', `Add-Type -A System.Windows.Forms,System.Drawing;$b=[Windows.Forms.Screen]::PrimaryScreen.Bounds;$i=New-Object Drawing.Bitmap $b.Width,$b.Height;[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$i.Save('${f}')`); else run('import', '-window', 'root', f);
} catch (e) { console.log('no picture', e.message); } };
let seen = 0, bad = 0, ends = false;
for (let i = 0; i < 480 && !ends; i++) {
  await wait(500); if (!fs.existsSync(rep)) continue;
  const l = fs.readFileSync(rep, 'utf8').split('\n').slice(0, -1);
  for (; seen < l.length; seen++) { console.log(`${kind}: ${l[seen]}`); if (l[seen].startsWith('FAIL')) bad++; if (l[seen].startsWith('code ')) { const at = `http://127.0.0.1:${+l[seen].slice(5)}/`; const [a, b] = [await fetch(at + 'favicon.ico'), await fetch(at + '?code=test-code-1')].map((r) => r.status); console.log(`${kind}: note hand-over ${a} ${b}`); if (a !== 404 || b !== 200) bad++; } if (l[seen].startsWith('shot ')) shot(l[seen].slice(5)); if (l[seen] === 'end') ends = true; }
}
if (!ends) { shot('stuck'); console.log(`${kind}: FAIL no end`); bad++; }
const v = installed(); console.log(`${kind}: ${same(v) ? 'ok  ' : 'FAIL'} installed file is new ${v}`); if (!same(v)) bad++;
console.log(`${kind}: ${bad ? bad + ' FAILED' : 'ALL OK'}`); process.exit(bad ? 1 : 0);
