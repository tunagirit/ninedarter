// Yazı tipleri siteyle birlikte gelir, Google beklenmez; simge dosyasında yalnız kullanılan simgeler var — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
const root = new URL('../', import.meta.url), read = (f) => fs.readFileSync(new URL(f, root), 'utf8');
const files = (d) => fs.readdirSync(new URL(d, root), { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(d + e.name + '/') : e.name.endsWith('.js') ? [d + e.name] : []));

test('koddaki her simge dosyada var (değilse: node fonts/build.mjs)', () => {
  const have = new Set(read('fonts/icons.txt').trim().split('\n')), used = new Map();
  for (const f of files('js/')) {
    const s = read(f);
    for (const re of [/\bicon(?:=|: ?)["']([a-z0-9_]+)["']/g, /\bn="([a-z0-9_]+)"/g]) for (const [, w] of s.matchAll(re)) used.set(w, f);
    for (const [, x] of s.matchAll(/(?:<\$\{Icon\} n|\bicon)=\$\{([^}]*)\}/g)) for (const [, w] of x.replace(/\[[^\]]*\]/g, '').matchAll(/[?:|] ?'([a-z0-9_]+)'/g)) used.set(w, f);
  }
  const rust = (d) => fs.readdirSync(new URL(d, root), { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? rust(d + e.name + '/') : [d + e.name]));
  for (const f of rust('app/web/src/')) for (const [, w] of read(f).matchAll(/\bicon(?:_size|_fill)?\("([a-z0-9_]+)"/g)) used.set(w, f);
  assert.ok(used.size > 90, String(used.size));
  assert.deepEqual([...used].filter(([w]) => !have.has(w)), []);
});
test('açılış başka bir sunucuyu beklemez', () => {
  const page = read('index.html'), css = read('fonts/fonts.css');
  assert.deepEqual([...page.matchAll(/<(?:link|script)[^>]*(?:href|src)="(https?:[^"]+)"/g)].map((m) => m[1]), []);
  assert.ok(!/https?:/.test(css + read('css/app.css').replace(/http:\/\/www\.w3\.org/g, '')));
  for (const [, f] of css.matchAll(/url\(([^)]+)\)/g)) assert.equal(fs.readFileSync(new URL('fonts/' + f, root)).toString('latin1', 0, 4), 'wOF2', f);
  for (const [, f] of page.matchAll(/href="(fonts\/[^"]+)"/g)) assert.ok(read('sw.js').includes(`'./${f}'`), f);
});
