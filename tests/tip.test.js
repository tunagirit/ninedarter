// Kamerayla otomatik skor, v1.2.5: ucu bulan küçük ağ ve mercek eğriliği — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as V from '../js/cam/vision.js';
const findBend = V.findBend, bendAt = (c, x, y) => { const u = x / 170, v = y / 170, b = [1, v, v * v, v ** 3, u, u * v, u * v * v, u * u, u * u * v, u ** 3]; return [0, 10].map((k) => b.reduce((a, q, i) => a + q * c[k + i], 0)); };
import { top, anything } from './shadow-sim.js';
import fs from 'node:fs';
await V.ready(fs.readFileSync(new URL('../js/cam/vision.wasm', import.meta.url)));

test('hiç görülmemiş atışlar: uç doğru yerde ve "eminim" dediğinde haklı', () => {
  let all = 0, near = 0, far = 0, sure = 0, wrong = 0; // v1.2.4: about 70 % within 4 mm, 17 % more than 8 mm off
  for (let i = 0; i < 22; i++) {
    const sc = anything(900000 + i), c = sc.cam, state = {}, taken = new Uint8Array(V.SIZE * V.SIZE); let ref = V.makeRef(top({ ...sc, darts: [] }));
    sc.darts.forEach((d, k) => {
      const cur = top({ ...sc, darts: sc.darts.slice(0, k + 1), seed: k + 2 }), f = V.findDarts(V.difference(ref, cur), { T: 22, pose: { x: c[0], y: c[1], h: c[2] }, taken, state })[0]; ref = V.makeRef(cur); all++;
      if (!f) return far++; V.remember(state, f); for (const p of f.px) taken[p] = 1;
      const e = Math.hypot(f.x - d.x, f.y - d.y); if (e < 4) near++; if (e > 8) far++; if (f.p > 0.9) { sure++; if (e > 6) wrong++; }
    });
  }
  assert.ok(near >= all * 0.78, `${near}/${all} ok 4 mm içinde`); assert.ok(far <= all * 0.16, `${far}/${all} ok 8 mm'den uzak`); assert.ok(wrong <= sure * 0.08, `${wrong}/${sure} emin ama yanlış`);
});

test('mercek eğriliği ölçülür ve düzeltilir, düz görüntüye dokunulmaz', () => {
  const flat = top({ cam: [0, -600, 1500], lamps: [], amb: 1, soft: 1 }), H = V.fromCorners(V.CAL_POINTS.map((p) => ({ x: p.x + 259.5, y: 259.5 - p.y })));
  const rgba = (f) => { const d = new Uint8ClampedArray(V.SIZE * V.SIZE * 4); for (let j = 0; j < V.SIZE; j++) for (let i = 0; i < V.SIZE; i++) { const [u, v] = f(i, j), o = (Math.max(0, Math.min(519, Math.round(v))) * V.SIZE + Math.max(0, Math.min(519, Math.round(u)))) * 3; for (let k = 0; k < 3; k++) d[(j * V.SIZE + i) * 4 + k] = flat[o + k]; } return { data: d, width: V.SIZE, height: V.SIZE }; };
  const warp = (f, c) => V.warp(rgba(f), V.buildMap(H, c)), curve = (y) => 3 * (y / 170) ** 2; // up to 3 mm at the top and the bottom
  const c = findBend(warp((i, j) => [i, j + curve(j - 260)])); assert.ok(c, 'eğrilik bulunur');
  for (const [x, y] of [[0, 166], [0, -166], [100, 100], [-100, -100], [0, 0], [166, 0]]) { const [dx, dy] = bendAt(c, x, y); assert.ok(Math.hypot(dx, dy - curve(y)) < 0.8, `${x},${y}: ${dx.toFixed(1)} ${dy.toFixed(1)}, olması gereken ${curve(y).toFixed(1)}`); }
  const none = findBend(flat); if (none) for (const [x, y] of [[0, 166], [0, -166], [166, 0], [-166, 0]]) assert.ok(Math.hypot(...bendAt(none, x, y)) < 0.6, 'düz görüntü bozulmaz');
});
