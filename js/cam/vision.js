// v1.2.2 camera scoring — the board, the camera and following the darts. No DOM, so it also runs in the node tests.
// v1.2.10: everything that goes over whole pictures is written in Rust (rust.js).
//
// Coordinates: "board" = millimetres from the bull, x to the right, y up. "image" = pixels of the camera frame.
// "canonical" = the board seen straight from the front, SIZE x SIZE pixels, 1 px = 1 mm.
import { BOARD_ORDER, R, segmentAt, rng } from '../darts.js';
import { SIZE, makeRef, tones, difference, findDarts } from './rust.js';
export { SIZE, ready, findBoard, snapCorners, scoreCorners, buildMap, warp, findBend, makeRef, tones, difference, findDarts } from './rust.js';

export const EXT = SIZE / 2;       // the canonical picture covers -260..260 mm: flights stick out over the edge
const RAD = Math.PI / 180;
/** The four calibration points: where these wires meet the outer edge of the double ring. */
export const CAL_POINTS = [{ a: 5, b: 20 }, { a: 13, b: 6 }, { a: 17, b: 3 }, { a: 8, b: 11 }]
  .map((p, i) => { const g = (-9 + i * 90) * RAD; return { ...p, x: Math.sin(g) * R.doubleOut, y: Math.cos(g) * R.doubleOut }; });

// ---------- homography ----------
/** 3x3 matrix (row major, 9 numbers) that maps the 4 src points onto the 4 dst points; null when degenerate. */
export function homography(src, dst) {
  const m = [];
  for (let i = 0; i < 4; i++) {
    const { x, y } = src[i], u = dst[i].x, v = dst[i].y;
    m.push([x, y, 1, 0, 0, 0, -u * x, -u * y, u], [0, 0, 0, x, y, 1, -v * x, -v * y, v]);
  }
  for (let c = 0; c < 8; c++) {
    let p = c;
    for (let r = c + 1; r < 8; r++) if (Math.abs(m[r][c]) > Math.abs(m[p][c])) p = r;
    if (Math.abs(m[p][c]) < 1e-9) return null;
    [m[c], m[p]] = [m[p], m[c]];
    for (let r = 0; r < 8; r++) {
      if (r === c) continue;
      const f = m[r][c] / m[c][c];
      if (f) for (let k = c; k < 9; k++) m[r][k] -= f * m[c][k];
    }
  }
  return [...m.map((r, i) => r[8] / r[i]), 1];
}
export function mul(a, b) {
  const o = new Array(9);
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) o[i * 3 + j] = a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j];
  return o;
}
export function invert(m) {
  const [a, b, c, d, e, f, g, h, i] = m;
  const A = e * i - f * h, B = f * g - d * i, C = d * h - e * g, det = a * A + b * B + c * C;
  if (Math.abs(det) < 1e-12) return null;
  return [A, c * h - b * i, b * f - c * e, B, a * i - c * g, c * d - a * f, C, b * g - a * h, a * e - b * d].map((v) => v / det);
}
export function project(H, x, y) {
  const w = H[6] * x + H[7] * y + H[8];
  return { x: (H[0] * x + H[1] * y + H[2]) / w, y: (H[3] * x + H[4] * y + H[5]) / w };
}
export const cornersOf = (H) => CAL_POINTS.map((p) => project(H, p.x, p.y));
export const fromCorners = (pts) => homography(CAL_POINTS, pts);

/** Is this set of 4 image points a usable (convex, large enough, not mirrored) board outline? */
export function validCorners(pts, w, h) {
  let sign = 0, area = 0;
  for (let i = 0; i < 4; i++) {
    const a = pts[i], b = pts[(i + 1) % 4], c = pts[(i + 2) % 4];
    const cr = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
    if (Math.abs(cr) < 1 || (sign && Math.sign(cr) !== sign)) return false;
    sign = Math.sign(cr);
    area += a.x * b.y - b.x * a.y;
  }
  return sign > 0 && Math.abs(area) / 2 > Math.min(w * h * 0.015, 2500);
}

/**
 * Where is the camera relative to the board? The focal length is solved from the perspective when possible.
 * Returns { x, y, h (mm in front of the board), angle (degrees away from straight-on) }.
 */
export function cameraPose(H, w, h) {
  const T = [1, 0, -w / 2, 0, 1, -h / 2, 0, 0, 1];
  const M = mul(T, H);
  const c1 = [M[0], M[3], M[6]], c2 = [M[1], M[4], M[7]], c3 = [M[2], M[5], M[8]];
  const big = Math.max(w, h), cand = [];
  const d1 = c1[2] * c2[2], n1 = -(c1[0] * c2[0] + c1[1] * c2[1]);
  const d2 = c1[2] ** 2 - c2[2] ** 2, n2 = c2[0] ** 2 + c2[1] ** 2 - c1[0] ** 2 - c1[1] ** 2;
  // least squares over both constraints for f²
  const den = d1 * d1 + d2 * d2;
  if (den > 0) cand.push((n1 * d1 + n2 * d2) / den);
  let f = cand.length && cand[0] > 0 ? Math.sqrt(cand[0]) : 0;
  if (!(f > big * 0.45 && f < big * 2.6)) f = big * 0.8; // weak perspective: assume a normal phone lens
  const r1 = [c1[0] / f, c1[1] / f, c1[2]], r2 = [c2[0] / f, c2[1] / f, c2[2]], t0 = [c3[0] / f, c3[1] / f, c3[2]];
  let k = 2 / (Math.hypot(...r1) + Math.hypot(...r2));
  if (t0[2] * k < 0) k = -k;
  const a = r1.map((v) => v * k), b = r2.map((v) => v * k), t = t0.map((v) => v * k);
  const n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const dot = (p, q) => p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
  const x = -dot(a, t), y = -dot(b, t), z = Math.abs(dot(n, t));
  return { x, y, h: z, angle: Math.atan2(Math.hypot(x, y), z) / RAD, f };
}

/** Turn the board by `n` beds (when the 20 is not at the top). */
export function rotateCorners(pts, n) {
  const H = fromCorners(pts), g = n * 18 * RAD, c = Math.cos(g), s = Math.sin(g);
  return cornersOf(mul(H, [c, s, 0, -s, c, 0, 0, 0, 1]));
}

// ---------- what changed on the board ----------
const inBoard = (() => { const m = new Uint8Array(SIZE * SIZE); for (let j = 0; j < SIZE; j++) for (let i = 0; i < SIZE; i++) if (Math.hypot(i + 0.5 - EXT, j + 0.5 - EXT) < 240) m[j * SIZE + i] = 1; return m; })();
const NBOARD = inBoard.reduce((a, b) => a + b, 0);
/** Number of clearly changed pixels on the board. */
export function changed(diff, T) { let n = 0; for (let i = 0; i < diff.length; i++) if (inBoard[i] && diff[i] >= T) n++; return n; }

/** Carry what one dart taught to the next: where the shadows fall and how long this player's darts are. */
export function remember(state, d) {
  if (d.guess || d.support < 24) return;
  if (d.light) { const l = state.lights ||= [], near = l.find(([x, y]) => Math.hypot(x - d.light[0], y - d.light[1]) < 0.16); if (near) { near[0] += (d.light[0] - near[0]) * 0.3; near[1] += (d.light[1] - near[1]) * 0.3; } else { l.unshift([...d.light]); l.length = Math.min(l.length, 4); } }
  if (!d.hidden) state.size = state.size ? state.size * 0.8 + d.size * 0.2 : 1 + (d.size - 1) * 0.5;
}

/** The tip is behind another dart and only a flight shows: estimate the tip from where the flight is. */
export function guessFromFlight(diff, T, pose) {
  let n = 0, sx = 0, sy = 0; const px = [];
  for (let p = 0; p < diff.length; p++) if (diff[p] >= T) { n++; sx += p % SIZE; sy += (p / SIZE) | 0; px.push(p); }
  if (n < 130 || !pose) return null;
  sx /= n; sy /= n;
  let v = 0; for (const p of px) v += ((p % SIZE) - sx) ** 2 + (((p / SIZE) | 0) - sy) ** 2;
  if (Math.sqrt(v / n) > 34) return null; // too spread out for one flight
  const fx = sx + 0.5 - EXT, fy = EXT - sy - 0.5, q = 1 - 128 / pose.h, x = pose.x + (fx - pose.x) * q, y = pose.y + (fy - pose.y) * q;
  return { x, y, k: 0, dir: { x: 0, y: 0 }, len: 0, n, px, support: 0, guess: true, hidden: true, ...judge(x, y, true), sure: false };
}

/** Segment, how sure we are, and the neighbours it could also be. */
export function judge(x, y, hidden = false) {
  const seg = segmentAt(x, y), r = Math.hypot(x, y);
  let margin = Math.min(...[R.bull, R.outerBull, R.trebleIn, R.trebleOut, R.doubleIn, R.doubleOut].map((q) => Math.abs(r - q)));
  if (r > R.outerBull && r < R.doubleOut + 4) { const a = ((Math.atan2(x, y) / RAD + 369) % 18); margin = Math.min(margin, r * Math.sin(Math.min(a, 18 - a) * RAD)); }
  const alts = [];
  const same = (a, b) => a.n === b.n && a.m === b.m;
  for (const q of [2, 4, 6, 8]) for (let g = 0; g < 360; g += 30) { const s = segmentAt(x + Math.sin(g * RAD) * q, y + Math.cos(g * RAD) * q); if (!same(s, seg) && !alts.some((o) => same(o, s))) alts.push(s); }
  return { seg, margin, sure: margin > (hidden ? 6 : 2.2), alts: alts.slice(0, 3) };
}

// ---------- following the board over time ----------
const LONG = 10; // pictures averaged for a dart that is hard to read
/**
 * Feed it straightened frames (~10 per second); it answers with events:
 *  { type: 'ready' }            empty board stored, throw away
 *  { type: 'dart', dart }       a new dart
 *  { type: 'better', id, dart } the same dart after a longer look
 *  { type: 'takeout' }          the board is empty again
 *  { type: 'odd' }              something small changed that is no dart: worth measuring the camera again
 *  { type: 'moved' }            the picture changed for good: the camera was bumped or the light switched
 */
export class Tracker {
  constructor({ pose = null, h0 = 0, state = {} } = {}) { this.pose = pose; this.h0 = h0; this.state = state; this.ids = 0; this.reset(); }
  reset() { this.mode = 'init'; this.blank = null; this.ref = null; this.prev = null; this.darts = []; this.still = 0; this.sum = null; this.sumN = 0; this.noise = 3; this.odd = 0; this.checkAt = 0; this.dirty = true; this.taken = null; this.gone = 0; this.settle = false; this.warned = false; this.ep = null; this.hold = null; }
  /** What counts as a change, from the noise of this camera (three pictures are averaged). */
  get T() { return Math.max(14, Math.min(40, this.noise * 4.5)); }

  get calm() { return !this.moving && this.still > 1 && !this.dirty && !this.hold; }

  motion(rgb) {
    const p = this.prev; if (!p) return 1;
    let n = 0, c = 0; const hist = new Uint32Array(64);
    for (let o = 1; o < rgb.length; o += 21) { const d = Math.abs(rgb[o] - p[o]); hist[d < 63 ? d : 63]++; n++; if (d > 22) c++; }
    let s = 0, i = 0; while (i < 63 && s + hist[i] < n * 0.68) s += hist[i++];
    this.noise = this.noise * 0.9 + Math.max(1, i * 0.72) * 0.1;
    return c / n;
  }

  feed(rgb, now) {
    const ev = [], mv = this.motion(rgb);
    this.prev = new Uint8ClampedArray(rgb);
    this.moving = mv > 0.0012;
    if (this.ref && (this.moving || this.ep)) this.watch(rgb, now);
    // darts are pulled: noticed at once, even while the hand is still in front of the board
    if (this.darts.length && this.blank && (this.moving || this.dirty)) {
      if (this.pulled(rgb)) this.gone++; else this.gone = 0;
      if (this.gone >= 2 && !(this.darts.length === 1 && !this.hand)) { this.empty(); ev.push({ type: 'takeout' }); return ev; }
    }
    if (this.moving) { this.still = 0; this.sum = null; this.hold = null; this.dirty = true; return ev; }
    this.still++;
    if (this.still < 2) return ev;                       // let the dart stop wobbling
    if (this.hold) this.longer(rgb, ev);
    if (!this.sum) { this.sum = new Float32Array(rgb.length); this.sumN = 0; }
    for (let i = 0; i < rgb.length; i++) this.sum[i] += rgb[i];
    this.sumN++;
    if (this.sumN < 3) return ev;                        // average 3 frames: much less camera noise
    const avg = new Uint8ClampedArray(rgb.length); for (let i = 0; i < avg.length; i++) avg[i] = this.sum[i] / this.sumN;
    this.sum = null;
    if (this.mode === 'init') { this.setBlank(avg); this.mode = 'ready'; ev.push({ type: 'ready' }); return ev; }
    if (!this.dirty && now < this.checkAt) return ev;    // nothing moved: look again only now and then
    this.checkAt = now + 500;
    this.look(avg, now, ev);
    return ev;
  }
  /** v1.2.7: not sure about the last dart? Then look a little longer: the average of LONG pictures has half the noise. */
  longer(rgb, ev) {
    const q = this.hold; for (let i = 0; i < rgb.length; i++) q.sum[i] += rgb[i];
    if (++q.n < LONG) return;
    this.hold = null; const i = this.darts.length - 1; if (this.darts[i]?.id !== q.id) return;
    const avg = new Uint8ClampedArray(rgb.length); for (let k = 0; k < avg.length; k++) avg[k] = q.sum[k] / q.n;
    const dR = difference(q.ref, avg), l = findDarts(dR, { T: this.T, pose: this.pose, h0: this.h0, taken: q.taken, state: this.state }); if (l.length !== 1) return;
    const { px, cover, ...dart } = l[0], old = this.darts[i]; dart.id = q.id;
    for (const p of px) this.taken[p] = 1;
    this.darts[i] = { ...dart, core: px.filter((p) => inBoard[p] && dR[p] >= this.T) }; this.ref = makeRef(avg);
    if (dart.sure !== old.sure || Math.hypot(dart.x - old.x, dart.y - old.y) > 0.5) ev.push({ type: 'better', id: q.id, dart, picture: avg });
  }
  setBlank(avg) { this.hold = null; this.blank = makeRef(avg); this.ref = this.blank; this.darts = []; this.taken = null; this.odd = 0; this.dirty = false; this.gone = 0; this.settle = false; this.warned = false; }
  /** All darts are out: count again from the stored empty board. */
  empty() { this.hold = null; this.ref = this.blank; this.darts = []; this.taken = null; this.odd = 0; this.gone = 0; this.dirty = true; this.settle = true; }

  /**
   * v1.2.4: what moves in front of the board between two calm pictures. A hand or a person is big; a dart that hits a wire
   * is small, is only there for a moment, and falls down.
   */
  watch(rgb, now) {
    const e = this.ep ||= { max: 0, seen: [] }, { lo, hi } = this.ref, T = this.T + 8; let n = 0, X = 0, Y = 0, XX = 0, YY = 0;
    for (let y = 0; y < SIZE; y += 3) for (let x = 0; x < SIZE; x += 3) {
      const p = y * SIZE + x; if (!inBoard[p] || this.taken?.[p]) continue;
      const o = p * 3; let c = 0; for (let k = 0; k < 3; k++) { const v = rgb[o + k]; c = Math.max(c, v - hi[o + k], lo[o + k] - v); }
      if (c > T) { n++; X += x; Y += y; XX += x * x; YY += y * y; }
    }
    e.max = Math.max(e.max, n * 9);
    if (n * 9 > 250) e.seen.push({ now, y: -Y / n, r: Math.sqrt(Math.max(0, XX / n - (X / n) ** 2 + YY / n - (Y / n) ** 2)) });
  }
  /** Was something as big as a hand in front of the board since the last calm picture? */
  get hand() { return !!this.ep && this.ep.max > NBOARD * 0.075; }
  bounced() {
    const l = this.ep?.seen; if (!l || l.length < 2 || this.hand) return false;
    return l[l.length - 1].now - l[0].now <= 1200 && l.every((q) => q.r < 105) && l[0].y - Math.min(...l.map((q) => q.y)) > 20;
  }

  /** Is the board visible again in every place where a dart was? A hand in front of it is not the board. */
  pulled(rgb) { return this.bare(rgb).length === this.darts.length; }
  /** The darts that are no longer there. */
  bare(rgb) { const q = this.free(rgb); return this.darts.filter((_, i) => q[i] >= 0.78); }
  /** For each dart: how much of its place looks like the empty board (0..1). */
  free(rgb, darts = this.darts) {
    const [A, B, C] = tones(this.blank, rgb), { lo, hi } = this.blank, T = this.T + 6;
    return darts.map((d) => {
      const px = d.core; if (!px?.length) return 0;
      let ok = 0;
      for (const p of px) { const o = p * 3, r = rgb[o], g = rgb[o + 1], b = rgb[o + 2]; if (r < A[hi[o]] + T && r > A[lo[o]] - T && g < B[hi[o + 1]] + T && g > B[lo[o + 1]] - T && b < C[hi[o + 2]] + T && b > C[lo[o + 2]] - T) ok++; }
      return ok / px.length;
    });
  }

  look(avg, now, ev) {
    const T = this.T; let dR = difference(this.ref, avg), nR = changed(dR, T); const raw = changed(dR.raw, T);
    this.last = avg;
    if (nR < 40) {
      if (this.mode === 'ready' && this.bounced()) ev.push({ type: 'bounce', picture: avg });
      this.odd = 0; this.ep = null;
      // new holes, a crooked wire, slow changes of the light: move the stored picture along
      if (!this.dirty || this.settle) {
        const r = this.ref.rgb, k = this.settle ? 0.8 : 0.2, m = new Uint8ClampedArray(r.length); for (let i = 0; i < m.length; i++) m[i] = r[i] * (1 - k) + avg[i] * k;
        if (raw < NBOARD * 0.03 || !this.settle) { const nr = makeRef(m); if (this.ref === this.blank) this.blank = nr; this.ref = nr; this.settle = false; }
      }
      this.dirty = false; return;
    }
    if (this.darts.length) {
      const dB = difference(this.blank, avg), nB = changed(dB, T), small = Math.min(...this.darts.map((d) => d.n));
      if (nB < Math.max(60, small * 0.25)) {
        ev.push(this.darts.length === 1 && this.ep && !this.hand ? { type: 'fell', id: this.darts[0].id } : { type: 'takeout' });
        this.setBlank(avg); this.ep = null; return;
      }
      // a dart fell out while nobody was at the board: the others stay in
      let off = [];
      if (this.ep && !this.hand) {
        const q = this.free(avg), i = q.indexOf(Math.max(...q)); off = this.darts.filter((_, k) => q[k] >= 0.78);
        if (!off.length && q[i] > 0.5 && q.every((v, k) => k === i || v < q[i] - 0.3)) off = [this.darts[i]]; // another dart or its shadow covers a part of its place
      }
      if (off.length && off.length < this.darts.length) {
        for (const d of off) ev.push({ type: 'fell', id: d.id });
        this.darts = this.darts.filter((d) => !off.includes(d));
        const m = new Uint8ClampedArray(this.ref.rgb);
        for (let i = 0; i < dR.length; i++) if (dR.raw[i] >= T * 0.5 && dB[i] < T * 0.8) { for (let k = i * 3; k < i * 3 + 3; k++) m[k] = avg[k]; this.taken[i] = 0; }
        this.ref = makeRef(m); dR = difference(this.ref, avg); nR = changed(dR, T);
        // what is left is the edge of its shadow, unless another dart really came (that one knocked it out)
        let more = 0; for (let i = 0; i < dR.length; i++) if (inBoard[i] && dR[i] >= T && dB[i] >= T) more++;
        if (more < Math.max(60, small * 0.5)) { this.ref = makeRef(avg); this.dirty = false; this.odd = 0; this.ep = null; return; }
      }
      // changed pixels that look like the empty board again: a dart was removed or fell out
      let back = 0; for (let i = 0; i < dR.length; i++) if (inBoard[i] && dR[i] >= T && dB[i] < T * 0.8) back++;
      if (back > nR * 0.6) { this.ep = null; this.ref = makeRef(avg); this.dirty = false; this.odd = 0; return; }
    }
    const found = nR < NBOARD * 0.13 ? findDarts(dR, { T, pose: this.pose, h0: this.h0, taken: this.taken, state: this.state }) : [];
    if (!found.length && this.odd && now - this.odd > 700 && nR < NBOARD * 0.04 && this.darts.length) { const g = guessFromFlight(dR, T, this.pose); if (g) found.push(g); }
    if (found.length) {
      const ref = this.ref, before = this.taken ? new Uint8Array(this.taken) : new Uint8Array(SIZE * SIZE);
      this.taken = this.taken || new Uint8Array(SIZE * SIZE);
      for (const d of found.slice(0, 3)) {
        for (const p of d.px) this.taken[p] = 1;
        remember(this.state, d);
        const { px, cover, ...dart } = d;
        dart.id = ++this.ids; this.darts.push({ ...dart, core: px.filter((p) => inBoard[p] && dR[p] >= T) }); ev.push({ type: 'dart', dart, picture: avg, before: this.ref.rgb });
      }
      this.ref = makeRef(avg); this.dirty = false; this.odd = 0; this.settle = false; this.ep = null;
      this.hold = found.length === 1 && !found[0].sure && !found[0].guess ? { id: this.ids, ref, taken: before, sum: Float32Array.from(avg, (v) => v * 3), n: 3 } : null; return;
    }
    // something else is there (hand, person, bumped camera): wait, and give up on it after a while
    if (!this.odd) this.odd = now;
    const t = now - this.odd;
    if (nR > NBOARD * 0.12) { if (t > 1500) { if (!this.warned) ev.push({ type: 'moved' }); this.warned = true; this.odd = now; } }
    else if (t > 1500) { ev.push({ type: 'odd' }); this.ref = makeRef(avg); if (!this.darts.length) this.blank = this.ref; this.odd = 0; this.dirty = false; this.settle = false; this.ep = null; }
  }

  /** The camera was measured again a little more exactly; what is on the board did not change. */
  follow(rgb, pose) { this.hold = null; this.pose = pose; this.prev = null; this.sum = null; if (this.darts.length) this.ref = makeRef(rgb); else this.setBlank(rgb); }

  /**
   * The camera moved and was measured again. The straightened board looks the same from there, so nothing is lost:
   * returns 'empty', 'same' (the darts are still in) or 'unknown' (something new is on the board).
   */
  rebase(rgb, pose) {
    this.pose = pose; this.prev = null; this.sum = null; this.hold = null; this.ep = null; this.still = 0; this.warned = false; this.odd = 0;
    if (!this.blank) return 'empty';
    const T = this.T + 6, nB = changed(difference(this.blank, rgb), T);
    if (nB < 260) { const had = this.darts.length; this.setBlank(rgb); return had ? 'pulled' : 'empty'; }
    const nR = this.darts.length ? changed(difference(this.ref, rgb), T) : 1e9;
    if (nR < nB * 0.6) { this.ref = makeRef(rgb); this.dirty = false; return 'same'; }
    return 'unknown';
  }
}
export { BOARD_ORDER };
