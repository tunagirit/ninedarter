// Puts the site together: node tools/site.mjs <bindgen output> <dist>, and copies the made files to the top of the repository, which is the live site.
// The page and the service worker are made from page/, which is what the JavaScript version uses, so there is one source for both.
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const [from, dist] = process.argv.slice(2);
const root = fileURLToPath(new URL('../../', import.meta.url));
const read = (f) => readFileSync(join(root, f), 'utf8').replace(/\r/g, '');
const version = 'v' + read('app/web/Cargo.toml').match(/^version = "([^"]+)"/m)[1].replace('-', '');
if (!/^v\d+\.\d+\.\d+$/.test(version)) throw new Error(`${version}: a version is three numbers without a letter, see CLAUDE.md`);
/** Replace exactly one place, or stop: the original changed and this script has to follow. */
const swap = (text, a, b) => {
  const parts = text.split(a);
  if (parts.length !== 2) throw new Error(`expected once: ${a}`);
  return parts.join(b);
};

rmSync(dist, { recursive: true, force: true });
mkdirSync(join(dist, 'vendor'), { recursive: true });
for (const d of ['css', 'fonts', 'icons', 'caller']) cpSync(join(root, d), join(dist, d), { recursive: true });
for (const f of ['manifest.webmanifest', 'vendor/supabase.js']) cpSync(join(root, f), join(dist, f));
const made = ['ninedarter.js', 'ninedarter_bg.wasm'], code = createHash('sha256');
for (const f of made) { cpSync(join(from, f), join(dist, f)); code.update(readFileSync(join(dist, f))); }
// the two files belong together: with this mark a browser never takes one of them from an older version
const mark = '?v=' + code.digest('hex').slice(0, 10), [glue, wasm] = made.map((f) => f + mark);

let page = read('app/page/index.html');
page = swap(page, '  <link rel="stylesheet" href="fonts/fonts.css" />\n', `  <link rel="modulepreload" href="${glue}" />
  <link rel="preload" href="${wasm}" as="fetch" type="application/wasm" crossorigin />
  <link rel="stylesheet" href="fonts/fonts.css" />\n`);
page = swap(page, '<script type="module" src="js/main.js"></script>', `<script type="module">import start, { camera_check } from './${glue}'; Promise.resolve(window.ndWait).then(() => start({ module_or_path: './${wasm}' })).then(() => { window.ndCameraCheck = camera_check; });</script>`);
writeFileSync(join(dist, 'index.html'), page);

const shell = ['./', './index.html', './manifest.webmanifest', './css/app.css', './css/old.js', './fonts/fonts.css', './fonts/icons.woff2', './fonts/roboto-flex-latin.woff2', './fonts/roboto-flex-latin-ext.woff2',
  './icons/icon.svg', './icons/renstek-mark.svg', './icons/icon-v3-192.png', './vendor/supabase.js', `./${glue}`, `./${wasm}`];
const hash = createHash('sha256');
for (const f of shell.slice(1)) hash.update(readFileSync(join(dist, f.split('?')[0])));
let sw = read('app/page/sw.js');
sw = swap(sw, /'nd-v[^']+'/, `'nd-rust-${version}-${hash.digest('hex').slice(0, 8)}'`);
sw = swap(sw, /const SHELL = \[[^\]]*\];/, `const SHELL = ${JSON.stringify(shell, null, 1).replaceAll('"', "'")};`);
writeFileSync(join(dist, 'sw.js'), sw);
for (const f of ['index.html', 'sw.js', ...made]) cpSync(join(dist, f), join(root, f));

const size = (d) => readdirSync(d, { withFileTypes: true }).reduce((n, e) => n + (e.isDirectory() ? size(join(d, e.name)) : statSync(join(d, e.name)).size), 0);
console.log(`${dist}: ${version}, ${(size(dist) / 1024).toFixed(0)} KB in all, ${(statSync(join(dist, 'ninedarter_bg.wasm')).size / 1024).toFixed(0)} KB wasm`);
