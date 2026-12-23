// Kamerayla otomatik skor: sert ışık ve gölge testleri (tests/shadow-sim.js) — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as V from '../js/cam/vision.js';
import { segmentAt } from '../js/darts.js';
import { top, scene } from './shadow-sim.js';

// ---------- v1.3.1: sert ışık, gölgeler, hızlı toplama, çarpılan kamera ----------
const EYES = [[-868, -742, 1921], [907, -404, 1680], [-400, -600, 1200], [600, -100, 900]];
for (const kind of ['one', 'line', 'two']) test(`sert gölgeler (${kind}): gölge ok sanılmaz, uç doğru yerde`, () => {
  let ok = 0, all = 0, far = 0;
  for (let i = 0; i < 12; i++) {
    const c = EYES[i % 4], sc = scene(i + 1, kind, c), state = {}, taken = new Uint8Array(V.SIZE * V.SIZE); let ref = V.makeRef(top({ ...sc, darts: [] }));
    sc.darts.forEach((d, k) => {
      const cur = top({ ...sc, darts: sc.darts.slice(0, k + 1), seed: k + 2 }), f = V.findDarts(V.difference(ref, cur), { T: 14, pose: { x: c[0], y: c[1], h: c[2] }, taken, state });
      assert.equal(f.length, 1, 'tam bir ok bulunur'); V.remember(state, f[0]); for (const p of f[0].px) taken[p] = 1; ref = V.makeRef(cur);
      const a = segmentAt(d.x, d.y), b = f[0].seg; all++; if (a.n === b.n && a.m === b.m) ok++; if (Math.hypot(d.x - f[0].x, d.y - f[0].y) > 8) far++;
    });
  }
  assert.ok(ok >= all * 0.83, `${ok}/${all} doğru`); assert.ok(far <= all * 0.12, `${far} ok 8 mm'den fazla yanlış`);
});

test('oklar çekilince hemen algılanır; kamera oynayınca oklar unutulmaz', () => {
  const c = EYES[0], sc = scene(3, 'one', c), tr = new V.Tracker({ pose: { x: c[0], y: c[1], h: c[2] } }), P = [0, 1, 2, 3].map((k) => top({ ...sc, darts: sc.darts.slice(0, k), seed: k + 1 })); let now = 0; const ev = [];
  const feed = (img, n) => { for (let i = 0; i < n; i++) { now += 100; ev.push(...tr.feed(img, now).map((e) => e.type)); } };
  feed(P[0], 7); for (let k = 1; k < 4; k++) feed(P[k], 7);
  assert.deepEqual(ev.splice(0), ['ready', 'dart', 'dart', 'dart']);
  assert.equal(tr.rebase(P[3], tr.pose), 'same'); assert.equal(tr.darts.length, 3);
  feed(P[0], 3); assert.deepEqual(ev.splice(0), ['takeout'], 'en geç 0,3 saniyede');
  feed(P[0], 12); feed(P[1], 7); assert.deepEqual(ev.splice(0), ['dart'], 'sonraki tur sayılır');
  assert.equal(tr.rebase(P[0], tr.pose), 'pulled');
});
