// A small software renderer: a dartboard with darts seen by a phone camera. Used to test the camera scoring without a camera.
import { BOARD_ORDER, R, rng } from '../js/darts.js';

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a) => { const l = Math.hypot(...a); return a.map((v) => v / l); };

/** Camera at pos (mm, board = plane z 0, bull = origin, y up), looking at `at`. */
export function camera({ pos, at = [0, 0, 0], f = 950, w = 1280, h = 720, roll = 0 }) {
  const z = norm(sub(at, pos)); let x = norm(cross(z, [0, 1, 0])), y = cross(z, x);
  const c = Math.cos(roll), s = Math.sin(roll); [x, y] = [x.map((v, i) => v * c + y[i] * s), y.map((v, i) => v * c - x[i] * s)];
  return { pos, x, y, z, f, w, h, proj(p) { const d = sub(p, pos), k = dot(d, z); return { x: w / 2 + (f * dot(d, x)) / k, y: h / 2 + (f * dot(d, y)) / k, k }; } };
}

function boardColor(x, y) {
  const r = Math.hypot(x, y), a = ((Math.atan2(x, y) * 180) / Math.PI + 369) % 360, i = Math.floor(a / 18), e = i % 2 === 0;
  const wire = Math.min(...[R.bull, R.outerBull, R.trebleIn, R.trebleOut, R.doubleIn, R.doubleOut].map((q) => Math.abs(q - r)));
  const off = r * Math.sin((Math.min(a % 18, 18 - (a % 18)) * Math.PI) / 180);
  if (r < 172 && (wire < 0.7 || (r > R.outerBull && off < 0.7))) return [165, 165, 160];
  if (r < R.bull) return [185, 35, 40];
  if (r < R.outerBull) return [25, 110, 60];
  if (r < R.doubleOut) { const ring = (r > R.trebleIn && r < R.trebleOut) || r > R.doubleIn; return ring ? (e ? [185, 35, 40] : [25, 110, 60]) : e ? [32, 30, 30] : [222, 205, 168]; }
  if (r < 225) { const t = Math.abs(r - 192), b = Math.abs(((a % 18) - 9) * r * 0.01745); return t < 11 && b < (BOARD_ORDER[i] > 9 ? 11 : 6) && ((x * 0.35 + y * 0.2) | 0) % 2 ? [225, 225, 225] : [22, 22, 24]; }
  return ((x + 9999) / 90 | 0) % 2 ? [150, 118, 84] : [138, 106, 74];
}

/** Dart: { x, y, tilt: [tx, ty] (lean, mm sideways per mm out), flight: [r,g,b] } */
function parts(d) {
  const at = (l) => [d.x + d.tilt[0] * l, d.y + d.tilt[1] * l, l];
  return [
    { a: at(-1), b: at(27), r: 1.1, c: [150, 152, 158] }, { a: at(27), b: at(75), r: 3.4, c: [118, 116, 120], knurl: true },
    { a: at(75), b: at(112), r: 2.2, c: d.shaft || [30, 30, 34] }, { a: at(108), b: at(148), r: 17, c: d.flight || [210, 120, 30], flat: true, shaftR: 2 },
  ];
}

export function render(cam, darts = [], { seed = 1, noise = 4, light = 1, shadow = [0.35, -0.55, 0.32], cast = [1, 1, 1], ss = 2, hand = null, brightTilt = 0.1 } = {}) {
  const { w, h } = cam, rand = rng(seed), W = w * ss, H = h * ss, acc = new Float32Array(w * h * 3);
  // project the dart pieces to 2D tapered strips
  const strips = darts.flatMap((d) => parts(d).map((p) => { const a = cam.proj(p.a), b = cam.proj(p.b); return { ...p, a, b, ra: ((p.flat && p.shaftR ? 9 : p.r) * cam.f) / a.k, rb: (p.r * cam.f) / b.k, depth: (a.k + b.k) / 2 }; })).sort((p, q) => q.depth - p.depth);
  const shad = darts.map((d) => ({ x: d.x, y: d.y, ex: d.x + (d.tilt[0] + shadow[0]) * 140, ey: d.y + (d.tilt[1] + shadow[1]) * 140 }));
  const over = new Array(H);
  for (const s of strips) {
    const m = Math.max(s.ra, s.rb) + 1, y0 = Math.max(0, Math.floor((Math.min(s.a.y, s.b.y) - m) * ss)), y1 = Math.min(H - 1, Math.ceil((Math.max(s.a.y, s.b.y) + m) * ss));
    for (let y = y0; y <= y1; y++) (over[y] ||= []).push(s);
  }
  for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) {
    const u = (i + 0.5) / ss, v = (j + 0.5) / ss; let c = null, sh = 0;
    if (over[j]) for (const s of over[j]) {
      const dx = s.b.x - s.a.x, dy = s.b.y - s.a.y, L2 = dx * dx + dy * dy || 1, t = ((u - s.a.x) * dx + (v - s.a.y) * dy) / L2;
      if (t < 0 || t > 1) continue;
      const q = ((u - s.a.x) * dy - (v - s.a.y) * dx) / Math.sqrt(L2), r = s.ra + (s.rb - s.ra) * Math.min(1, s.flat ? t * 3 : t);
      if (Math.abs(q) > r) continue;
      sh = 0.65 + 0.5 * (1 - Math.abs(q / r - 0.3)); c = s.c.map((k) => k * sh * (s.knurl && ((t * 16) | 0) % 2 ? 0.7 : 1));
    }
    if (!c) {
      const d = [0, 1, 2].map((k) => cam.z[k] * cam.f + cam.x[k] * (u - w / 2) + cam.y[k] * (v - h / 2)), k = -cam.pos[2] / d[2], x = cam.pos[0] + d[0] * k, y = cam.pos[1] + d[1] * k;
      c = boardColor(x, y);
      let m = 1;
      for (const s of shad) { const dx = s.ex - s.x, dy = s.ey - s.y, t = Math.max(0, Math.min(1, ((x - s.x) * dx + (y - s.y) * dy) / (dx * dx + dy * dy))), q = Math.hypot(x - s.x - dx * t, y - s.y - dy * t), r = t < 0.5 ? 4 : t < 0.75 ? 3 : 14; if (q < r + 4) m = Math.min(m, 0.68 + 0.32 * Math.max(0, (q - r) / 4)); }
      const g = m * (1 + brightTilt * (x / 200)); c = [c[0] * g, c[1] * g, c[2] * g];
      if (hand && Math.hypot(x - hand.x, (y - hand.y) * 0.5) < hand.r) c = [200, 150, 125];
    }
    const o = (((j / ss) | 0) * w + ((i / ss) | 0)) * 3; acc[o] += c[0]; acc[o + 1] += c[1]; acc[o + 2] += c[2];
  }
  const data = new Uint8ClampedArray(w * h * 4), n = ss * ss;
  for (let p = 0; p < w * h; p++) { for (let k = 0; k < 3; k++) data[p * 4 + k] = (acc[p * 3 + k] / n) * light * cast[k] + (rand() + rand() + rand() - 1.5) * 2 * noise; data[p * 4 + 3] = 255; }
  return { data, width: w, height: h };
}
