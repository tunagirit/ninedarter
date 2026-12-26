// Kayıtlı anons: hangi kayıtlar var, içinde ne söyleniyor — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { clips, scores, words } from '../app/tools/caller.mjs';

for (const lang of ['tr', 'en']) test(`kayıtların hepsi depoda, fazlası yok, uygulamanın istediği adlarla: ${lang}`, () => {
  const dir = new URL(`../caller/${lang}/`, import.meta.url), have = fs.readdirSync(dir).sort();
  assert.deepEqual(have, clips(lang).map((c) => c.id + '.mp3').sort());
  for (const f of have) { const n = fs.statSync(new URL(f, dir)).size; assert.ok(n > 3000 && n < 60000, `${f}: ${n}`); }
  const rs = fs.readFileSync(new URL('../app/web/src/voice.rs', import.meta.url), 'utf8');
  for (const id of ['no-score', 'game-shot', 'match', 'draw', lang === 'en' && 'require'].filter(Boolean)) assert.ok(rs.includes(`"${id}"`) && have.includes(id + '.mp3'), id);
  for (const [k, w] of [['LEGS', 'leg'], ['SETS', 'set']]) assert.equal(have.filter((f) => f.startsWith(w + '-')).length, +rs.match(new RegExp(`const ${k}: i64 = (\\d+)`))[1]);
  assert.ok(fs.readFileSync(new URL('../desktop/web.mjs', import.meta.url), 'utf8').includes("'caller'"));
});

test('üç dartla atılabilen her skorun kaydı var', () => {
  const s = scores(); assert.equal(s.length, 171);
  assert.deepEqual(Array.from({ length: 180 }, (_, i) => i + 1).filter((n) => !s.includes(n)), [163, 166, 169, 172, 173, 175, 176, 178, 179]);
  for (const l of ['tr', 'en']) { const c = clips(l); const n = l === 'en' ? 213 : 379; assert.equal(c.length, n); assert.equal(new Set(c.map((x) => x.id)).size, n); assert.ok(c.every((x) => !/\d/.test(x.text))); }
});
test('sayılar yazıyla doğru', () => {
  assert.deepEqual([1, 10, 26, 100, 101, 140, 180].map((n) => words(n, 'tr')), ['bir', 'on', 'yirmi altı', 'yüz', 'yüz bir', 'yüz kırk', 'yüz seksen']);
  assert.deepEqual([1, 12, 26, 60, 100, 101, 180].map((n) => words(n, 'en')), ['one', 'twelve', 'twenty-six', 'sixty', 'one hundred', 'one hundred and one', 'one hundred and eighty']);
  assert.equal(clips('tr').find((c) => c.id === '3').text, 'üç.'); assert.equal(clips('tr').find((c) => c.id === '2').text, 'iki.');
});
test('kayıtlar üretilir, yoğunlukta yeniden denenir, var olan ikinci kez istenmez', async () => {
  const seen = [], out = fs.mkdtempSync(path.join(os.tmpdir(), 'nd-caller-'));
  const srv = http.createServer((q, r) => { let b = ''; q.on('data', (d) => (b += d)).on('end', () => { seen.push(JSON.parse(b)); if (seen.length === 1) { r.writeHead(429); return r.end(); } r.end(Buffer.alloc(2000)); }); });
  await new Promise((r) => srv.listen(0, '127.0.0.1', r));
  const run = () => new Promise((ok, no) => execFile(process.execPath, [fileURLToPath(new URL('../app/tools/caller.mjs', import.meta.url)), 'make', 'v1', '--lang', 'tr', '--only', '26,180', '--out', out], { env: { ...process.env, ELEVENLABS_API: `http://127.0.0.1:${srv.address().port}`, NO_PROXY: '127.0.0.1' } }, (e, s) => (e ? no(e) : ok(s))));
  try {
    await run(); assert.deepEqual(fs.readdirSync(path.join(out, 'tr')).sort(), ['180.mp3', '26.mp3']); assert.equal(seen.length, 3);
    assert.ok(seen.some((b) => b.text === '[excited] yüz sekseeeen!' && b.language_code === 'tr')); await run(); assert.equal(seen.length, 3);
  } finally { srv.close(); fs.rmSync(out, { recursive: true, force: true }); }
});
