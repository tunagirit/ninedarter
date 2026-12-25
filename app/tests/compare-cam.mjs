// The camera part: the same drawn pictures for the JavaScript version and for Rust; every event must be the same.
// First: cargo build --release -p nd-vision --features compare
import { fileURLToPath } from 'node:url';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import * as V from '../../js/cam/vision.js';
import { dartLabel } from '../../js/darts.js';
import { camera, render } from '../../tests/board-sim.js';
import { top, scene, varied, falling, anything } from '../../tests/shadow-sim.js';
await V.ready(fs.readFileSync(new URL('../../js/cam/vision.wasm', import.meta.url)));
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'nd-cam-')), part = +(process.argv[2] || 0), parts = +(process.argv[3] || 1);
const script = [], want = [], pics = [], r = (v) => Math.round(v * 100) / 100, say = (c, w) => { script.push(JSON.stringify(c)); if (w !== undefined) want.push(JSON.stringify(w)); };
const dart = (d) => ({ id: d.id, x: r(d.x), y: r(d.y), k: r(d.k), seg: dartLabel(d.seg), sure: !!d.sure, guess: !!d.guess, alts: d.alts.map(dartLabel) });
const event = (e) => (e.dart ? { type: e.type, dart: dart(e.dart) } : e.type === 'fell' ? { type: 'fell', id: e.id } : { type: e.type });
let tr, now, seen = {};
const start = (pose) => { tr = new V.Tracker({ pose }); now = 0; say({ do: 'new', pose }); };
const feed = (img, n, ms = 100) => { const pic = pics.push(Buffer.from(img)) - 1; while (n--) { now += ms; const ev = tr.feed(img, now); ev.forEach((e) => { seen[e.type] = (seen[e.type] || 0) + 1; }); say({ do: 'feed', pic, now }, ev.map(event)); } return pic; };
const rebase = (img, pose) => { const pic = pics.push(Buffer.from(img)) - 1; say({ do: 'rebase', pic, pose }, tr.rebase(img, pose)); };
const EYES = [[-868, -742, 1921], [907, -404, 1680], [-400, -600, 1200], [600, -100, 900]], KINDS = ['one', 'line', 'two'];

for (let i = part; i < 12; i += parts) {
  const c = EYES[i % 4], sc = varied(scene(i + 1, KINDS[i % 3], c)), D = sc.darts, P = (l, seed = 1) => top({ ...sc, darts: l, seed }), pose = { x: c[0], y: c[1], h: c[2] };
  start(pose); feed(P([]), 7);
  D.forEach((_, k) => feed(P(D.slice(0, k + 1), k + 2), 15));
  rebase(P(D, 4), pose); feed(P(D, 5), 4);
  for (const f of falling(sc, D[0], D.slice(1))) feed(f, 1, 50);
  feed(P(D.slice(1), 6), 10); feed(P([], 7), 14); feed(P([D[1]], 8), 7);
  for (const f of falling(sc, D[2], [D[1]])) feed(f, 1, 50);
  feed(P([D[1]], 9), 9);
  const q = P([D[1]], 9), hand = new Uint8ClampedArray(q); for (let y = 200; y < 520; y++) for (let x = 150; x < 390; x++) hand.set([200, 150, 120], (y * 520 + x) * 3);
  feed(hand, 24); feed(q, 5); rebase(P([], 3), pose); feed(P([], 3), 5);
  const s = anything(500 + i); start({ x: s.cam[0], y: s.cam[1], h: s.cam[2] }); feed(top({ ...s, darts: [] }), 7); s.darts.forEach((_, k) => feed(top({ ...s, darts: s.darts.slice(0, k + 1), seed: k + 2 }), 14));
}
const photo = (cam, w, h, i, img) => {
  fs.writeFileSync(`${dir}/p${i}`, img.data); const f = V.findBoard(img); let o = null;
  if (f) { const s = V.snapCorners(img, f.pts), H = V.fromCorners(s.pts), bend = V.findBend(V.warp(img, V.buildMap(H))), m = V.buildMap(H, bend), W = V.warp(img, m), p = V.cameraPose(H, w, h);
    let sum = 0; W.forEach((v, k) => { sum = (sum + v * ((k + 1) % 1009)) % 1000000007; });
    o = { pts: [...s.pts, ...V.rotateCorners(s.pts, 3)].flatMap((q) => [r(q.x), r(q.y)]), score: r(s.score), valid: V.validCorners(s.pts, w, h), bend: !!bend, sum, box: [m.box.x, m.box.y, m.box.x1, m.box.y1], pose: [p.x, p.y, p.h, p.angle].map(r) }; }
  say({ do: 'photo', file: `p${i}`, w, h }, o);
};
[[470, -160, 760], [-300, 250, 900], [100, -500, 1100], [0, -30, 1500]].forEach((pos, i) => { if (i % parts === part) { const w = 1280, h = 720, cam = camera({ pos, w, h, roll: 0.04 * i }); photo(cam, w, h, i, render(cam, [], { ss: 1, noise: 4, shadow: [-0.3, -0.35, 0] })); } });
fs.writeFileSync(`${dir}/pics`, Buffer.concat(pics)); fs.writeFileSync(`${dir}/script.jsonl`, [JSON.stringify({ do: 'pics', file: 'pics' }), ...script].join('\n'));
const got = execFileSync(fileURLToPath(new URL('../target/release/nd-cam-compare', import.meta.url)), [dir], { encoding: 'utf8', maxBuffer: 1e8 }).trim().split('\n');
fs.rmSync(dir, { recursive: true });
let bad = 0; const sorted = (s) => JSON.stringify(JSON.parse(s), (k, v) => (v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort()) : v));
want.forEach((w, i) => { if (sorted(w) !== sorted(got[i] ?? 'null') && bad++ < 5) console.log(`answer ${i}\n js   ${w}\n rust ${got[i]}`); });
console.log(`${want.length} answers, ${bad} different; events: ${JSON.stringify(seen)}`); process.exit(bad ? 1 : 0);
