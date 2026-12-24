// Fast test pictures: the straightened board (520x520, 1 px = 1 mm) with darts under hard lamps, as a phone shows it.
// A lamp is treated like a second camera: it throws the outline of the dart onto the board, starting exactly at the tip.
import { BOARD_ORDER, R, rng } from '../js/darts.js';
const N = 520, E = 260;
const lin = (v) => (v / 255) ** 2.2;

function albedo(x, y) {
  const r = Math.hypot(x, y), a = ((Math.atan2(x, y) * 180) / Math.PI + 369) % 360, i = Math.floor(a / 18), e = i % 2 === 0;
  const wire = Math.min(...[R.bull, R.outerBull, R.trebleIn, R.trebleOut, R.doubleIn, R.doubleOut].map((q) => Math.abs(q - r)));
  const off = r * Math.sin((Math.min(a % 18, 18 - (a % 18)) * Math.PI) / 180);
  if (r < 172 && (wire < 0.5 || (r > R.outerBull && off < 0.4))) return [190, 180, 165];
  if (r < R.bull) return [215, 20, 45];
  if (r < R.outerBull) return [50, 200, 90];
  if (r < R.doubleOut) { const ring = (r > R.trebleIn && r < R.trebleOut) || r > R.doubleIn; return ring ? (e ? [215, 20, 45] : [50, 200, 90]) : e ? [44, 37, 33] : [230, 205, 160]; }
  if (r < 225) { const t = Math.abs(r - 208), b = Math.abs(((a % 18) - 9) * r * 0.01745); return (t < 9 && b < (BOARD_ORDER[i] > 9 ? 10 : 5) && ((x * 0.35 + y * 0.2) | 0) % 2) || Math.abs(r - 223) < 1 ? [170, 170, 168] : [36, 34, 33]; }
  return [98, 94, 90];
}

/** Dart { x, y, tilt: [tx, ty], len, point, barrel, shaft, flight } -> pieces in space (l = distance from the board). */
function pieces(d) {
  if (d.geo) return real(d);
  const k = (d.len || 150) / 150, p = (l) => [d.x + d.tilt[0] * l * k, d.y + d.tilt[1] * l * k, l * k], out = [
    { a: p(-1), b: p(22), ra: 0.9, rb: 1.1, c: d.point || [150, 150, 155] },
    { a: p(22), b: p(28), ra: 1.6, rb: 3.2, c: d.barrel }, { a: p(28), b: p(70), ra: 3.3, rb: 3.3, c: d.barrel, knurl: true },
    { a: p(70), b: p(108), ra: 2.4, rb: 2.4, c: d.shaft },
  ];
  // the flight: two crossed vanes, turned by d.turn
  for (let v = 0; v < 2; v++) { const t = (d.turn || 0) + (v * Math.PI) / 2; out.push({ vane: [Math.cos(t), Math.sin(t)], p, c: d.flight.map((q) => q * (v ? 0.75 : 1)) }); }
  return out;
}
/** v1.2.4: a dart with its own measures. geo { point (metal outside the board), nose, barrel, shaft, r } in mm */
function real(d) {
  const { point, nose, barrel, shaft, r } = d.geo, p = (l) => [d.x + d.tilt[0] * l, d.y + d.tilt[1] * l, l], b0 = point + nose, b1 = b0 + barrel, s1 = b1 + shaft, f = (l) => p(s1 - 4 + ((l - 104) * 40) / 43);
  const out = [{ a: p(-1), b: p(point), ra: 1, rb: 1.15, c: d.point || [150, 150, 155] }, { a: p(point), b: p(b0), ra: 1.7, rb: r * 0.95, c: d.barrel }, { a: p(b0), b: p(b1), ra: r, rb: r, c: d.barrel, knurl: true }, { a: p(b1), b: p(s1), ra: 2.4, rb: 2.4, c: d.shaft }];
  for (let v = 0; v < 2; v++) { const t = (d.turn || 0) + (v * Math.PI) / 2; out.push({ vane: [Math.cos(t), Math.sin(t)], p: f, c: d.flight.map((q) => q * (v ? 0.75 : 1)) }); }
  return out;
}
/** Outline seen from a point (camera or lamp) as filled shapes on the board plane. */
function outline(darts, eye) {
  const pr = (p) => { const m = eye[2] / (eye[2] - Math.min(p[2], eye[2] * 0.7)); return { x: eye[0] + (p[0] - eye[0]) * m, y: eye[1] + (p[1] - eye[1]) * m, m, l: p[2] }; };
  return darts.flatMap((d) => pieces(d).map((s) => {
    if (!s.vane) { const a = pr(s.a), b = pr(s.b); return { a, b, ra: s.ra * a.m, rb: s.rb * b.m, c: s.c, knurl: s.knurl, l: (a.l + b.l) / 2 }; }
    const at = (l, w) => { const q = s.p(l); return pr([q[0] + s.vane[0] * w, q[1] + s.vane[1] * w, q[2]]); };
    return { poly: [at(104, 0), at(114, 17), at(147, 17), at(142, 0), at(147, -17), at(114, -17)], c: s.c, l: 125 };
  })).sort((a, b) => a.l - b.l);
}
function shade(shapes, put) {
  for (const s of shapes) {
    const pts = s.poly || [s.a, s.b], m = s.poly ? 1 : Math.max(s.ra, s.rb) + 1;
    const x0 = Math.max(-E, Math.min(...pts.map((p) => p.x)) - m), x1 = Math.min(E, Math.max(...pts.map((p) => p.x)) + m), y0 = Math.max(-E, Math.min(...pts.map((p) => p.y)) - m), y1 = Math.min(E, Math.max(...pts.map((p) => p.y)) + m);
    for (let j = Math.max(0, Math.floor((E - y1) * 2)); j < Math.min(N * 2, (E - y0) * 2); j++) for (let i = Math.max(0, Math.floor((x0 + E) * 2)); i < Math.min(N * 2, (x1 + E) * 2); i++) {
      const x = (i + 0.5) / 2 - E, y = E - (j + 0.5) / 2; let q = 0, t = 0;
      if (s.poly) { let on = false; for (let a = 0, b = pts.length - 1; a < pts.length; b = a++) if ((pts[a].y > y) !== (pts[b].y > y) && x < ((pts[b].x - pts[a].x) * (y - pts[a].y)) / (pts[b].y - pts[a].y) + pts[a].x) on = !on; if (!on) continue; }
      else { const dx = s.b.x - s.a.x, dy = s.b.y - s.a.y, L2 = dx * dx + dy * dy || 1; t = ((x - s.a.x) * dx + (y - s.a.y) * dy) / L2; if (t < -0.05 || t > 1.05) { if (Math.hypot(x - s.b.x, y - s.b.y) > s.rb) continue; } q = ((x - s.a.x) * dy - (y - s.a.y) * dx) / Math.sqrt(L2); const r = s.ra + (s.rb - s.ra) * Math.max(0, Math.min(1, t)); if (Math.abs(q) > r) continue; q /= r; }
      put(j * N * 2 + i, s, q, t);
    }
  }
}
const blur = (a, w, h, ch, r) => { // three quick box passes
  if (r < 0.4) return a; const R0 = Math.max(1, Math.round(r)); let s = a;
  for (let it = 0; it < 2; it++) for (const [st, len, lines, ls] of [[ch, w, h, w * ch], [w * ch, h, w, ch]]) { const o = new Float32Array(s.length); for (let l = 0; l < lines; l++) for (let k = 0; k < ch; k++) { const b = l * ls + k; let sum = 0; for (let i = -R0; i <= R0; i++) sum += s[b + Math.max(0, Math.min(len - 1, i)) * st]; for (let i = 0; i < len; i++) { o[b + i * st] = sum / (2 * R0 + 1); sum += s[b + Math.min(len - 1, i + R0 + 1) * st] - s[b + Math.max(0, i - R0) * st]; } } s = o; }
  return s;
};
let base = null;
/** cam: [x, y, h]. lamps: [{ at: [x, y, h], s: strength, soft }], amb: light that reaches everywhere, contrast: phone picture look 0..1 */
export function top({ cam, darts = [], lamps = [], amb = 0.25, contrast = 0.7, soft = 1, noise = 1.5, seed = 1, gain = 1, wb = [1, 1, 1], person = null, board = null }) {
  if (!base) { base = new Float32Array(N * N * 12); for (let j = 0; j < N * 2; j++) for (let i = 0; i < N * 2; i++) { const c = albedo((i + 0.5) / 2 - E, E - (j + 0.5) / 2); for (let k = 0; k < 3; k++) base[(j * N * 2 + i) * 3 + k] = lin(c[k]); } }
  const n2 = N * N * 4, light = new Float32Array(n2).fill(amb), total = amb + lamps.reduce((a, l) => a + l.s, 0), rand = rng(seed);
  for (const l of lamps) { let m = new Float32Array(n2).fill(1); shade(outline(darts, l.at), (p) => { m[p] = 0; }); if (person) for (let p = 0; p < n2; p++) { const x = ((p % (N * 2)) + 0.5) / 2 - E, y = E - ((p / (N * 2) | 0) + 0.5) / 2; if (Math.hypot(x - person.x, (y - person.y) * 0.6) < person.r) m[p] = 0; } m = blur(m, N * 2, N * 2, 1, (l.soft ?? 0.6) * 2); for (let p = 0; p < n2; p++) light[p] += l.s * m[p]; }
  const im = new Float32Array(n2 * 3);
  for (let p = 0; p < n2; p++) { const x = (p % (N * 2)) / (N * 2) - 0.5, g = (light[p] / total) * (1 + 0.12 * x); for (let k = 0; k < 3; k++) im[p * 3 + k] = (board || base)[p * 3 + k] * g; }
  shade(outline(darts, cam), (p, s, q, t) => { const sh = (s.poly ? 0.8 : 0.45 + 0.75 * (1 - Math.abs(q * 0.9 + 0.3))) * (s.knurl && ((t * 14) | 0) % 2 ? 0.75 : 1); for (let k = 0; k < 3; k++) im[p * 3 + k] = lin(s.c[k]) * sh; });
  const small = new Float32Array(N * N * 3);
  for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) for (let k = 0; k < 3; k++) { const o = (j * 2 * N * 2 + i * 2) * 3 + k; small[(j * N + i) * 3 + k] = (im[o] + im[o + 3] + im[o + N * 6] + im[o + N * 6 + 3]) / 4; }
  const s = blur(small, N, N, 3, soft), out = new Uint8ClampedArray(N * N * 3);
  for (let o = 0; o < s.length; o++) { let v = Math.max(0, s[o] * gain * wb[o % 3]) ** (1 / 2.2); v = v + contrast * (v - 0.22) * (v < 0.22 ? 1.1 : 0.55 * (1 - v)); out[o] = v * 255 + (rand() + rand() + rand() - 1.5) * 2 * noise; }
  return out;
}

const G = (r) => Math.sqrt(-2 * Math.log(r() || 0.01)) * Math.cos(6.283 * r());
const METAL = [[150, 128, 88], [165, 165, 170], [70, 68, 70], [120, 118, 122], [190, 165, 110]], COL = [[40, 130, 170], [200, 150, 140], [235, 235, 235], [22, 22, 26], [210, 110, 30], [190, 30, 45], [60, 170, 80]];
/** Random but believable throw: three darts, camera, lamps. kind: 'one' hard lamp, 'line' = lamp such that shadow and dart lie on one line, 'two' lamps, 'soft', 'none' */
export function scene(seed, kind, cam) {
  const r = rng(seed * 7919 + 13), pick = (a) => a[(r() * a.length) | 0], barrel = pick(METAL), flight = pick(COL), shaft = pick([[25, 25, 28], [200, 200, 205], [40, 60, 130], [140, 30, 35]]), len = 140 + r() * 18;
  const side = r() * 6.283, lamp = (a, tilt) => ({ at: [Math.sin(a) * tilt * 1500, Math.cos(a) * tilt * 1500, 1500], s: 0.9, soft: 0.3 + r() * 1.2 });
  const foot = Math.atan2(cam[0], cam[1]), aim = kind === 'line' ? foot + Math.PI + (r() - 0.5) * 0.5 : side;
  const lamps = kind === 'none' ? [] : kind === 'two' ? [lamp(side, 0.35 + r() * 0.4), lamp(side + 1.5 + r() * 2, 0.35 + r() * 0.4)] : [{ ...lamp(kind === 'line' ? foot + (r() < 0.5 ? 0 : Math.PI) + (r() - 0.5) * 0.4 : aim, 0.25 + r() * 0.6), ...(kind === 'soft' ? { soft: 5 } : {}) }];
  const group = [G(r) * 25, 100 + G(r) * 25];
  const darts = [0, 1, 2].map(() => { const wide = r() < 0.6; return { x: wide ? (r() - 0.5) * 230 : group[0] + G(r) * 14, y: wide ? (r() - 0.5) * 230 : group[1] + G(r) * 14, tilt: [G(r) * 0.08, 0.1 + G(r) * 0.08], turn: r() * 1.57, len, barrel, shaft, flight }; });
  return { cam, darts, lamps, amb: kind === 'soft' ? 0.5 : 0.12 + r() * 0.25, contrast: r(), soft: r() < 0.5 ? 0 : 1, seed };
}

/** The same throw with darts of another make: every player's darts differ, and every dart goes in differently deep. */
export function varied(sc) {
  const r = rng(sc.seed * 977 + 5), long = 24 + r() * 14, geo = { nose: 2 + r() * 8, barrel: 36 + r() * 16, shaft: 26 + r() * 22, r: 2.9 + r() * 0.9 }, point = [[150, 150, 155], [62, 57, 50], [105, 98, 84]][(r() * 3) | 0];
  return { ...sc, darts: sc.darts.map((d) => ({ ...d, point, geo: { ...geo, point: Math.max(8, long - 5 - r() * 10) } })) };
}

/** Everything mixed: any camera place, light, make of dart, colour of the point, blur and noise. For training and for tests with unseen throws. */
export function anything(seed) {
  const r = rng(seed * 6151 + 77), a = (r() - 0.5) * 6.283, away = 200 + r() * 950, cam = [Math.sin(a) * away, Math.cos(a) * away * (r() < 0.75 ? -1 : 1) * Math.sign(Math.cos(a)), 850 + r() * 1300];
  const sc = varied(scene(seed + 5e5, ['one', 'line', 'two', 'soft', 'none'][seed % 5], cam)), v = 40 + r() * 150, tint = (r() - 0.4) * 30, point = [v + tint, v, v - tint * 0.8], long = 14 + r() * 24;
  const geo = { nose: 1 + r() * 11, barrel: 32 + r() * 24, shaft: 18 + r() * 34, r: 2.7 + r() * 1.4 };
  return { ...sc, cam, soft: r() * 2.2, noise: 0.6 + r() * 2.4, contrast: r() * 1.1, darts: sc.darts.map((d) => ({ ...d, point, tilt: [d.tilt[0] * 1.2, d.tilt[1] * 1.2], geo: { ...geo, point: Math.max(6, long - r() * 9) } })) };
}

/**
 * A dart that does not hold: pictures of it every `step` s while it falls off the board (the first one `start` s after the hit).
 * darts: what is stuck in the board all the time.
 */
export function falling(sc, d, darts, start = 0.03, step = 0.05) {
  const out = [];
  for (let t = start; t < 0.5; t += step) {
    const y = d.y - 4900 * t * t; if (y < -330) break;
    out.push(top({ ...sc, darts: [...darts, { ...d, y, x: d.x + 90 * t, tilt: [d.tilt[0] + t, d.tilt[1] - 2.2 * t] }], seed: 50 + out.length }));
  }
  return out;
}

/** The same scene as the phone sees it: the straightened picture laid back into the camera frame. H: board (mm) -> pixels */
export function photo(img, H, w = 1280, h = 720) {
  const data = new Uint8ClampedArray(w * h * 4), [a, b, c, d, e, f, g, k, l] = H, i0 = [e * l - f * k, c * k - b * l, b * f - c * e, f * g - d * l, a * l - c * g, c * d - a * f, d * k - e * g, b * g - a * k, a * e - b * d];
  for (let y = 0, o = 0; y < h; y++) for (let x = 0; x < w; x++, o += 4) {
    const q = i0[6] * x + i0[7] * y + i0[8], X = (i0[0] * x + i0[1] * y + i0[2]) / q + E - 0.5, Y = E - (i0[3] * x + i0[4] * y + i0[5]) / q - 0.5, u = Math.floor(X), v = Math.floor(Y);
    data[o + 3] = 255;
    if (u < 0 || v < 0 || u > N - 2 || v > N - 2) { data[o] = data[o + 1] = data[o + 2] = 92 + ((x >> 5) + (y >> 5)) % 2 * 5; continue; }
    const p = (v * N + u) * 3, s = X - u, t = Y - v;
    for (let j = 0; j < 3; j++) data[o + j] = (img[p + j] * (1 - s) + img[p + 3 + j] * s) * (1 - t) + (img[p + N * 3 + j] * (1 - s) + img[p + N * 3 + 3 + j] * s) * t;
  }
  return { data, width: w, height: h };
}
