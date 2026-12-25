// Kamerayla otomatik skor testleri: gerçek kamera yerine tests/board-sim.js ile çizilen tahta — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as V from '../js/cam/vision.js';
import { segmentAt, dartLabel } from '../js/darts.js';
import { camera, render } from './board-sim.js';
import fs from 'node:fs';
await V.ready(fs.readFileSync(new URL('../js/cam/vision.wasm', import.meta.url)));

const W = 1280, H = 720;
const cam = camera({ pos: [470, -160, 760], w: W, h: H, roll: 0.04 });
const O = { ss: 1, noise: 4, shadow: [-0.3, -0.35, 0] };
const calibrate = (img) => { const f = V.findBoard(img), r = V.snapCorners(img, f.pts), M = V.fromCorners(r.pts); return { ...r, M, map: V.buildMap(M), pose: V.cameraPose(M, W, H) }; };
const empty = render(cam, [], O), cal = calibrate(empty);

test('homografi: 4 nokta birebir eşlenir, tersi geri getirir', () => {
  const pts = V.CAL_POINTS.map((p) => cam.proj([p.x, p.y, 0])), M = V.fromCorners(pts), q = V.project(M, 60, -80), b = V.project(V.invert(M), q.x, q.y);
  assert.ok(Math.hypot(b.x - 60, b.y + 80) < 1e-6);
  const t = cam.proj([60, -80, 0]); assert.ok(Math.hypot(q.x - t.x, q.y - t.y) < 1e-6);
});

test('tahtayı kendisi bulur: her noktada hata 1,5 mm altında, kamera konumu doğru', () => {
  const inv = V.invert(cal.M);
  for (const [x, y] of [[0, 0], [103, 0], [-103, 0], [0, 166], [0, -166], [117, 117]]) { const p = cam.proj([x, y, 0]), b = V.project(inv, p.x, p.y); assert.ok(Math.hypot(b.x - x, b.y - y) < 1.5, `${x},${y}: ${Math.hypot(b.x - x, b.y - y)}`); }
  assert.ok(Math.hypot(cal.pose.x - 470, cal.pose.y + 160, cal.pose.h - 760) < 60);
});

test('tahta olmayan görüntüde tahta bulmaz', () => {
  const data = new Uint8ClampedArray(W * H * 4).fill(130); for (let i = 0; i < data.length; i += 4) { data[i] = 90 + (i / 4 % W) / 12; data[i + 2] = 80 + (i % 977) / 20; }
  const f = V.findBoard({ data, width: W, height: H }); assert.ok(!f || f.score < 0.4);
});

test('üç ok, el, ışık değişimi ve okların çekilmesi', () => {
  const tr = new V.Tracker({ pose: cal.pose }), ev = []; let now = 0;
  const show = (img, n = 9) => { const w = V.warp(img, cal.map); for (let i = 0; i < n; i++) { now += 100; ev.push(...tr.feed(w, now)); } };
  const take = () => ev.splice(0).map((e) => (e.type === 'dart' ? dartLabel(e.dart.seg) : e.type));
  show(empty); assert.deepEqual(take(), ['ready']);
  const d = [{ x: 3, y: 103, tilt: [0.02, 0.15] }, { x: -62, y: -84, tilt: [-0.03, 0.12], flight: [30, 60, 170] }, { x: 120, y: 40, tilt: [0.04, 0.1], flight: [20, 20, 24] }];
  for (let k = 0; k < 3; k++) { show(render(cam, d.slice(0, k + 1), { ...O, seed: k + 2 })); assert.deepEqual(take(), [dartLabel(segmentAt(d[k].x, d[k].y))]); }
  show(render(cam, d, { ...O, seed: 9, light: 0.8 }), 12); assert.deepEqual(take(), [], 'ışık değişince ok sayılmaz');
  show(render(cam, d, { ...O, seed: 10, hand: { x: 60, y: 40, r: 110 } }), 8); assert.deepEqual(take(), [], 'el ok sayılmaz');
  show(render(cam, [], { ...O, seed: 11 })); assert.deepEqual(take(), ['takeout']);
  show(render(cam, [d[1]], { ...O, seed: 12 })); assert.deepEqual(take(), [dartLabel(segmentAt(d[1].x, d[1].y))], 'yeni tur sayılmaya devam eder');
});

