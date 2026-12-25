// One checksum over everything that the site is made of.
import { createHash } from 'node:crypto'; import fs from 'node:fs';
const root = new URL('../../', import.meta.url), h = createHash('sha256');
const files = (d) => fs.readdirSync(new URL(d, root), { withFileTypes: true }).sort((a, b) => (a.name < b.name ? -1 : 1)).flatMap((e) => (e.isDirectory() ? files(d + e.name + '/') : [d + e.name]));
for (const f of ['app/Cargo.toml', 'app/Cargo.lock', 'app/web/Cargo.toml', 'app/core/Cargo.toml', 'app/vision/Cargo.toml', 'app/tools/site.mjs', 'js/config.js', ...['app/page/', 'app/web/src/', 'app/core/src/', 'app/vision/src/', 'vision/src/', 'css/', 'fonts/', 'icons/', 'vendor/'].flatMap(files), 'manifest.webmanifest', 'index.html', 'sw.js', 'ninedarter.js', 'ninedarter_bg.wasm']) {
  const b = fs.readFileSync(new URL(f, root)); h.update(f).update(/\.(png|woff2|wasm|bin)$/.test(f) ? b : b.toString().replace(/\r/g, ''));
}
console.log(h.digest('hex'));
