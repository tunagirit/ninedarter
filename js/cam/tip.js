// v1.2.5 camera scoring — where on its line does a dart enter the board? A very small neural network, trained on
// thousands of drawn darts of all makes under all kinds of light, whose exact place is known (tests/shadow-sim.js).
// It looks at the dart and its shadow along the line: thin point, barrel, bed colour, and where the shadow starts.
import { TIP_NET } from './tipnet.js';

const SIZE = 520, EXT = 260;
export const FROM = -62, ROWS = 178, LO = -34, HI = 46;               // mm along the line that are read / that can be the tip
const TB = [-15, -9.5, -5.5, -3, -1, 1, 3, 5.5, 9.5, 15], NT = 9;      // strips beside the line
const SB = [-26, -19, -14, -10, -7, -5, -3, -1.5, 0, 1.5, 3, 5, 7, 10, 14, 19, 26, 34, 43, 54, 66].map((v) => Math.round(v)), NS = SB.length - 1;
export const CH = NT * 2 + 2, NIN = NS * CH + 7;

/** The picture along the line, as ROWS x CH numbers 0..1: dart and shadow in 9 strips, then brightness and colour of the bed. */
export function strips(diff, ox, oy, dx, dy) {
  const o = new Float32Array(ROWS * CH), { raw, kind, bed } = diff;
  for (let i = 0; i < ROWS; i++) {
    const s = FROM + i, X = ox + dx * s, Y = oy + dy * s;
    for (let b = 0; b < NT; b++) {
      let n = 0, a = 0, c = 0;
      for (let t = TB[b] + 0.25; t < TB[b + 1]; t += 0.5) {
        const u = (X - dy * t + EXT) | 0, v = (EXT - Y - dx * t) | 0; n++; if (u < 0 || v < 0 || u >= SIZE || v >= SIZE) continue;
        const p = v * SIZE + u, k = kind[p]; if (k === 1) a += Math.min(1, raw[p] / 45); else if (k) c += Math.min(1, raw[p] / 45);
      }
      o[i * CH + b] = a / n; o[i * CH + NT + b] = c / n;
    }
    const u = Math.max(0, Math.min(SIZE - 1, (X + EXT) | 0)), v = Math.max(0, Math.min(SIZE - 1, (EXT - Y) | 0)), p = (v * SIZE + u) * 3, r = bed[p], g = bed[p + 1], b = bed[p + 2];
    o[i * CH + NT * 2] = (r + g + b) / 765; o[i * CH + NT * 2 + 1] = Math.min(1, Math.abs(r - g) / 120);
  }
  return o;
}
/** Running sums, so that every place can be looked at quickly. */
export function sums(st) { const c = new Float32Array((ROWS + 1) * CH); for (let i = 0; i < ROWS; i++) for (let k = 0; k < CH; k++) c[(i + 1) * CH + k] = c[i * CH + k] + st[i * CH + k]; return c; }
/** What the network sees when the tip is thought to be at s. ex: [scale, length, nearness, shadow along, shadow across, shadow known] */
export function inputs(c, s, ex, out, flip = false) {
  let q = 0;
  for (let i = 0; i < NS; i++) {
    const a = Math.max(0, Math.min(ROWS, SB[i] + s - FROM)), b = Math.max(0, Math.min(ROWS, SB[i + 1] + s - FROM)), n = Math.max(1, b - a);
    for (let k = 0; k < CH; k++) { const f = flip && k < NT * 2 ? (k < NT ? NT - 1 - k : NT * 3 - 1 - k) : k; out[q++] = (c[b * CH + f] - c[a * CH + f]) / n; }
  }
  out[q++] = s / 20; for (let i = 0; i < 6; i++) out[q++] = flip && i === 4 ? -ex[i] : ex[i];
  return out;
}

let W = null;
function net() {
  if (W) return W;
  const bin = atob(TIP_NET.w), v = new Float32Array(bin.length), { h1, h2, scale } = TIP_NET; for (let i = 0; i < v.length; i++) v[i] = ((bin.charCodeAt(i) << 24) >> 24);
  let at = 0; const take = (n, k) => { const r = v.subarray(at, at + n); at += n; for (let i = 0; i < n; i++) r[i] *= scale[k]; return r; };
  return (W = { h1, h2, w1: take(NIN * h1, 0), b1: take(h1, 1), w2: take(h1 * h2, 2), b2: take(h2, 3), w3: take(h2, 4) });
}
/** One number: how much does this look like the place where a dart is stuck? */
export function forward(n, x) {
  const a = new Float32Array(n.h1), b = new Float32Array(n.h2); let o = 0;
  for (let j = 0; j < n.h1; j++) { let v = n.b1[j]; const r = j * NIN; for (let i = 0; i < NIN; i++) v += n.w1[r + i] * x[i]; a[j] = v > 0 ? v : v * 0.05; }
  for (let j = 0; j < n.h2; j++) { let v = n.b2[j]; const r = j * n.h1; for (let i = 0; i < n.h1; i++) v += n.w2[r + i] * a[i]; b[j] = v > 0 ? v : v * 0.05; o += n.w3[j] * b[j]; }
  return o;
}
/** Returns { s: where on the line the tip is, p: how sure (0..1) that it is right to about 4 mm }. */
export const findTip = (st, ex) => findTip2(sums(st), ex, net());
export function findTip2(c, ex, n) {
  const x = new Float32Array(NIN), l = []; let top = -1e9;
  for (let s = LO; s <= HI; s++) { const v = (forward(n, inputs(c, s, ex, x)) + forward(n, inputs(c, s, ex, x, true))) / 2; l.push(v); top = Math.max(top, v); }
  const e = l.map((v) => Math.exp(v - top)), z = e.reduce((a, b) => a + b, 0); let best = -1, at = 0;
  for (let i = 0; i < e.length; i++) { let m = 0; for (let j = Math.max(0, i - 4); j <= Math.min(e.length - 1, i + 4); j++) m += e[j]; if (m > best) { best = m; at = i; } }
  let m = 0, q = 0; for (let j = Math.max(0, at - 4); j <= Math.min(e.length - 1, at + 4); j++) { m += e[j]; q += e[j] * j; }
  return { s: LO + q / m, p: best / z };
}
