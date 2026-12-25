// Fetches the app's fonts into this folder: node fonts/build.mjs   (needed after an icon was added; tests/fonts.test.js tells)
// Roboto Flex: OFL 1.1, Material Symbols: Apache 2.0. The icon font only holds the icons that the code can show: all of them together are 5 MB.
import fs from 'node:fs';
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36', API = 'https://fonts.googleapis.com/css2?family=';
const NAMES = 'https://raw.githubusercontent.com/google/material-design-icons/master/variablefont/MaterialSymbolsRounded%5BFILL%2CGRAD%2Copsz%2Cwght%5D.codepoints';
const root = new URL('../', import.meta.url), here = new URL('./', import.meta.url);
async function load(url) {
  for (let i = 0; ; i++) try { const r = await fetch(url, { headers: { 'User-Agent': UA } }); if (!r.ok) throw new Error(r.status + ' ' + url.slice(0, 200)); return Buffer.from(await r.arrayBuffer()); } catch (e) { if (i > 2) throw e; }
}
const files = (d) => fs.readdirSync(new URL(d, root), { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(`${d}${e.name}/`) : /\.(js|rs)$/.test(e.name) ? [d + e.name] : []));
// every word in quotes that is also the name of an icon: a few too many, but none is missed
const known = new Set((await load(NAMES)).toString().split('\n').map((l) => l.split(' ')[0]).filter(Boolean)), icons = new Set();
for (const f of ['app/page/index.html', ...files('js/'), ...files('app/web/src/')]) for (const [, w] of fs.readFileSync(new URL(f, root), 'utf8').matchAll(/(?<=["'`>])([a-z0-9_]+)(?=["'`<])/g)) if (known.has(w)) icons.add(w);
const list = [...icons].sort();

for (const f of fs.readdirSync(here)) if (/\.(woff2|css)$/.test(f)) fs.rmSync(new URL(f, here));
const sheets = [['roboto-flex', API + 'Roboto+Flex:opsz,wdth,wght@8..144,25..151,100..1000&display=swap'], ['icons', API + 'Material+Symbols+Rounded:opsz,wght,FILL,GRAD@20..48,100..700,0..1,-50..200&display=block&icon_names=' + list.join(',')]];
let out = '/* made by fonts/build.mjs */\n', size = 0;
for (const [name, url] of sheets) for (const [, subset, face] of (await load(url)).toString().matchAll(/(?:\/\* (?:\[\d+\]|([a-z-]+)) \*\/\s*)?(@font-face \{[^}]+\})/g)) {
  const from = face.match(/url\((https:\/\/fonts\.gstatic\.com\/[^)]+)\)/)[1], b = await load(from), file = name + (subset ? '-' + subset : '') + '.woff2';
  if (b.toString('latin1', 0, 4) !== 'wOF2' || fs.existsSync(new URL(file, here))) throw new Error('not a font, or twice: ' + file);
  fs.writeFileSync(new URL(file, here), b); size += b.length; out += face.replace(from, file) + '\n'; console.log(file, b.length);
}
fs.writeFileSync(new URL('fonts.css', here), out); fs.writeFileSync(new URL('icons.txt', here), list.join('\n') + '\n');
console.log(list.length, 'icons,', size, 'bytes');
