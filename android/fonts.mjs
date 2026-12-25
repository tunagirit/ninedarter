// Puts the web fonts that index.html uses into a folder for the APK: node android/fonts.mjs index.html out/
// A font is stored under the SHA-256 of its address (see Files.java). Roboto Flex: OFL 1.1, Material Symbols: Apache 2.0.
import fs from 'node:fs';
import { createHash } from 'node:crypto';
const [, , page, out] = process.argv, UA = 'Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36';
async function load(url) {
  for (let i = 0; ; i++) try { const r = await fetch(url, { headers: { 'User-Agent': UA } }); if (!r.ok) throw new Error(r.status + ' ' + url); return Buffer.from(await r.arrayBuffer()); } catch (e) { if (i > 2) throw e; }
}
const keep = (url, b) => fs.writeFileSync(out + '/' + createHash('sha256').update(url).digest('hex'), b);
fs.mkdirSync(out, { recursive: true }); let n = 0, size = 0;
for (const [, h] of fs.readFileSync(page, 'utf8').matchAll(/href="(https:\/\/fonts\.googleapis\.com\/css2[^"]+)"/g)) {
  const url = h.replace(/&amp;/g, '&'), css = await load(url); keep(url, css);
  for (const [, f] of css.toString().matchAll(/url\((https:\/\/fonts\.gstatic\.com\/[^)]+\.woff2)\)/g)) { const b = await load(f); if (b.toString('latin1', 0, 4) !== 'wOF2') throw new Error('not a font ' + f); keep(f, b); n++; size += b.length; }
}
if (n < 2) throw new Error('fonts missing'); console.log('fonts', n, size, 'bytes');
