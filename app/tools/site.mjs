// Puts the site together: node tools/site.mjs <wasm-bindgen output> <dist>
// The page and the service worker are made from those of the JavaScript version, so there is one source for both.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';

const [from, dist] = process.argv.slice(2);
const root = new URL('../../', import.meta.url).pathname;
const read = (f) => readFileSync(join(root, f), 'utf8');
/** Replace exactly one place, or stop: the original changed and this script has to follow. */
const swap = (text, a, b) => {
  const parts = text.split(a);
  if (parts.length !== 2) throw new Error(`expected once: ${a}`);
  return parts.join(b);
};

rmSync(dist, { recursive: true, force: true });
mkdirSync(join(dist, 'vendor'), { recursive: true });
for (const d of ['css', 'fonts', 'icons']) cpSync(join(root, d), join(dist, d), { recursive: true });
for (const f of ['manifest.webmanifest', 'vendor/supabase.js']) cpSync(join(root, f), join(dist, f));
for (const f of ['ninedarter.js', 'ninedarter_bg.wasm']) cpSync(join(from, f), join(dist, f));

let page = read('index.html');
page = swap(page, '  <link rel="stylesheet" href="fonts/fonts.css" />\n', `  <link rel="modulepreload" href="ninedarter.js" />
  <link rel="preload" href="ninedarter_bg.wasm" as="fetch" type="application/wasm" crossorigin />
  <link rel="stylesheet" href="fonts/fonts.css" />\n`);
page = swap(page, '<script type="module" src="js/main.js"></script>', `<script type="module">import start from './ninedarter.js'; start({ module_or_path: './ninedarter_bg.wasm' });</script>`);
writeFileSync(join(dist, 'index.html'), page);

const shell = ['./', './index.html', './manifest.webmanifest', './css/app.css', './fonts/fonts.css', './fonts/icons.woff2', './fonts/roboto-flex-latin.woff2', './fonts/roboto-flex-latin-ext.woff2',
  './icons/icon.svg', './icons/renstek-mark.svg', './icons/icon-v3-192.png', './vendor/supabase.js', './ninedarter.js', './ninedarter_bg.wasm'];
const hash = createHash('sha256');
for (const f of shell.slice(1)) hash.update(readFileSync(join(dist, f)));
let sw = read('sw.js');
const [, version] = sw.match(/const VERSION = 'nd-(v[^']+)'/);
sw = swap(sw, `'nd-${version}'`, `'nd-rust-${version}-${hash.digest('hex').slice(0, 8)}'`);
sw = swap(sw, /const SHELL = \[[^\]]*\];/, `const SHELL = ${JSON.stringify(shell, null, 1).replaceAll('"', "'")};`);
// next to the JavaScript version on the same origin: leave its offline copy alone
sw = swap(sw, 'k !== VERSION && k !== FLAGS', "k.startsWith('nd-rust-') && k !== VERSION");
writeFileSync(join(dist, 'sw.js'), sw);

const size = (d) => readdirSync(d, { withFileTypes: true }).reduce((n, e) => n + (e.isDirectory() ? size(join(d, e.name)) : statSync(join(d, e.name)).size), 0);
console.log(`${dist}: ${version}, ${(size(dist) / 1024).toFixed(0)} KB in all, ${(statSync(join(dist, 'ninedarter_bg.wasm')).size / 1024).toFixed(0)} KB wasm`);
