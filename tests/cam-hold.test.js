import test from 'node:test';
import assert from 'node:assert/strict';
import { Tracker, ready } from '../js/cam/vision.js';
import { top, scene } from './shadow-sim.js';
import fs from 'node:fs';
await ready(fs.readFileSync(new URL('../js/cam/vision.wasm', import.meta.url)));

// v1.2.7: a dart next to a wire is hard to read, so the camera looks at it a little longer
const cam = [-450, 500, 1100], sc = scene(5, 'one', cam);
const near = { ...sc.darts[0], x: 0.4 + Math.sin(Math.PI / 20) * 130, y: Math.cos(Math.PI / 20) * 130 };
const blank = top({ ...sc, darts: [], noise: 0.5 }), one = top({ ...sc, darts: [near], noise: 0.5, seed: 4 });
const start = () => { const t = new Tracker({ pose: { x: cam[0], y: cam[1], h: cam[2] } }); let now = 0; const feed = (im, n) => { const ev = []; while (n--) ev.push(...t.feed(im, now += 100)); return ev.filter((e) => e.type === 'dart' || e.type === 'better'); }; feed(blank, 8); return feed; };

test('an uncertain dart is reported at once and looked at again', () => {
  const feed = start(), a = feed(one, 6);
  assert.deepEqual(a.map((e) => e.type), ['dart']);
  assert.equal(a[0].dart.sure, false);
  const b = feed(one, 16);
  assert.ok(b.length <= 1 && b.every((e) => e.type === 'better' && e.id === a[0].dart.id));
  const last = (b[0] || a[0]).dart;
  assert.ok(Math.hypot(last.x - near.x, last.y - near.y) < 4);
});
test('the longer look ends when something moves', () => {
  const feed = start(); assert.equal(feed(one, 6).length, 1);
  const hand = new Uint8ClampedArray(one); for (let y = 300; y < 520; y++) for (let x = 200; x < 330; x++) hand.set([200, 150, 120], (y * 520 + x) * 3);
  assert.equal(feed(hand, 1).length, 0);
  assert.equal(feed(one, 16).length, 0);
});
