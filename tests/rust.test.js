// Kamera hesapları (Rust, vision/): derlenmiş dosya kaynakla aynı mı, sınır durumlarda ne yapıyor — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';
import * as V from '../js/cam/vision.js';
const file = (f) => new URL('../' + f, import.meta.url);
await V.ready(fs.readFileSync(file('js/cam/vision.wasm')));
const N = V.SIZE * V.SIZE, flat = (n, v) => new Uint8ClampedArray(n).fill(v);

test('vision.wasm bu kaynaktan derlendi (değilse: bash vision/build.sh)', () => {
  assert.equal(execFileSync(process.execPath, [file('vision/sources.mjs').pathname.replace(/^\/(\w:)/, '$1').replace(/%[0-9A-F]{2}(%[0-9A-F]{2})*/gi, decodeURIComponent)], { encoding: 'utf8' }).trim(), fs.readFileSync(file('vision/built.txt'), 'utf8').trim());
});
test('service worker ve uygulamalar için dosya listesi tam', () => {
  const sw = fs.readFileSync(file('app/page/sw.js'), 'utf8');
  for (const f of fs.readdirSync(file('js/cam/'))) assert.ok(sw.includes(`'./js/cam/${f}'`), f);
  for (const [, f] of sw.matchAll(/'\.\/(js\/[^']+)'/g)) assert.ok(fs.existsSync(file(f)), f);
});
test('tahta olmayan görüntüler: hata yok, sonuç yok', () => {
  for (const [width, height] of [[1, 1], [7, 5], [64, 48], [640, 480]]) for (const v of [0, 128, 255]) assert.equal(V.findBoard({ width, height, data: flat(width * height * 4, v) }), null);
  assert.equal(V.findBend(flat(N * 3, 120)), null);
  const r = V.makeRef(flat(N * 3, 120)), d = V.difference(r, flat(N * 3, 120));
  assert.equal(V.changed(d, 1), 0); assert.deepEqual(V.findDarts(d), []);
  assert.deepEqual(V.findDarts(V.difference(r, flat(N * 3, 0))).map((q) => Number.isFinite(q.x + q.y)).filter((ok) => !ok), []);
});
test('sonuçlar sonraki çağrıda değişmez, saklanan görüntüler karışmaz', () => {
  const a = V.makeRef(flat(N * 3, 100)), b = V.makeRef(flat(N * 3, 200)), d = V.difference(a, flat(N * 3, 100)), copy = d.slice(), dark = flat(N * 3, 200);
  for (let i = 0; i < 9000; i++) dark[i + 300000] = 20;
  const e = V.difference(b, dark), again = V.difference(a, flat(N * 3, 100));
  assert.ok(d.every((v, i) => v === copy[i])); assert.ok(V.changed(e.raw, 60) > 1000); assert.equal(V.changed(again, 1), 0);
  assert.equal(a.rgb[5], 100); assert.equal(b.rgb[5], 200); assert.equal(e.bed, b.rgb);
});
test('yarım kalmış yükleme yeniden denenir', async () => {
  const { ready } = await import('../js/cam/rust.js?again');
  await assert.rejects(ready(new Uint8Array([1, 2, 3]))); await ready(fs.readFileSync(file('js/cam/vision.wasm')));
});
