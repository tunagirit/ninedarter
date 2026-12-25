// Collects the page for the desktop app, with its web fonts inside: node desktop/web.mjs out/
// Roboto Flex: OFL 1.1, Material Symbols: Apache 2.0.
import fs from 'node:fs';
import { createHash } from 'node:crypto';
const out = process.argv[2], UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36';
async function load(url) {
  for (let i = 0; ; i++) try { const r = await fetch(url, { headers: { 'User-Agent': UA } }); if (!r.ok) throw new Error(r.status + ' ' + url); return Buffer.from(await r.arrayBuffer()); } catch (e) { if (i > 2) throw e; }
}
fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out + '/fonts', { recursive: true });
for (const f of ['manifest.webmanifest', 'css', 'js', 'icons', 'vendor']) fs.cpSync(f, `${out}/${f}`, { recursive: true });
let page = fs.readFileSync('index.html', 'utf8'), n = 0;
for (const [, h] of [...page.matchAll(/href="(https:\/\/fonts\.googleapis\.com\/css2[^"]+)"/g)]) {
  let css = (await load(h.replace(/&amp;/g, '&'))).toString(), name = `fonts/${++n}.css`;
  for (const [, f] of [...css.matchAll(/url\((https:\/\/fonts\.gstatic\.com\/[^)]+\.woff2)\)/g)]) {
    const b = await load(f), k = createHash('sha256').update(f).digest('hex').slice(0, 16) + '.woff2';
    if (b.toString('latin1', 0, 4) !== 'wOF2') throw new Error('not a font ' + f);
    fs.writeFileSync(`${out}/fonts/${k}`, b); css = css.replaceAll(f, k);
  }
  if (css.includes('https://fonts.')) throw new Error('font left out');
  fs.writeFileSync(`${out}/${name}`, css); page = page.replace(h, name);
}
if (n !== 2) throw new Error('fonts missing');
page = page.replace(/\s*<link rel="preconnect"[^>]*>/g, '');
if (page.includes('fonts.g')) throw new Error('font address left');
fs.writeFileSync(out + '/index.html', page); console.log('page ready, font files', fs.readdirSync(out + '/fonts').length);
