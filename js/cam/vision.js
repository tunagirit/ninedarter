// v1.3.0 camera scoring — the vision part. Pure maths on pixel arrays (no DOM), so it also runs in the node tests.
//
// Coordinates: "board" = millimetres from the bull, x to the right, y up. "image" = pixels of the camera frame.
// "canonical" = the board seen straight from the front, SIZE x SIZE pixels, 1 px = 1 mm.
import { BOARD_ORDER, R, segmentAt, rng } from '../darts.js';

export const EXT = 260;            // the canonical picture covers -260..260 mm: flights stick out over the edge
export const SIZE = EXT * 2;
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
  return sign > 0 && Math.abs(area) / 2 > w * h * 0.015;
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

// ---------- finding the board ----------
/** Colour signal of a frame: c = red(+)/green(-), l = brightness; both 0..1-ish floats. Optionally shrunk to `max` px. */
export function signals(img, max = 640) {
  const step = Math.max(1, Math.max(img.width, img.height) / max);
  const w = Math.floor(img.width / step), h = Math.floor(img.height / step);
  const c = new Float32Array(w * h), l = new Float32Array(w * h), d = img.data;
  const box = Math.max(1, Math.round(step));
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    let r = 0, g = 0, b = 0, n = 0;
    const sx = Math.floor(x * step), sy = Math.floor(y * step);
    for (let j = 0; j < box; j++) for (let i = 0; i < box; i++) {
      const o = (Math.min(sy + j, img.height - 1) * img.width + Math.min(sx + i, img.width - 1)) * 4;
      r += d[o]; g += d[o + 1]; b += d[o + 2]; n++;
    }
    r /= n; g /= n; b /= n;
    const s = r + g + b, i = y * w + x;
    c[i] = (r - g) / (s + 60);
    // orange/brown wood is "reddish" too: only count red that is clearly above both other channels
    if (c[i] > 0 && r - b < (r - g) * 0.75) c[i] *= 0.4;
    if (c[i] > 0 && (g - b) > (r - g) * 0.6) c[i] *= 0.4;
    l[i] = s / 765;
  }
  return { c, l, w, h, step };
}

/** 3x3 average: calms camera noise in dark rooms before thresholding. */
function soften(a, w, h) {
  const o = new Float32Array(a.length);
  for (let y = 1; y < h - 1; y++) for (let x = 1; x < w - 1; x++) { const i = y * w + x; o[i] = (a[i - w - 1] + a[i - w] + a[i - w + 1] + a[i - 1] + a[i] + a[i + 1] + a[i + w - 1] + a[i + w] + a[i + w + 1]) / 9; }
  return o;
}

// Sample points of the ideal board with what we expect to see there
const samples = (das, rings, outs, beds) => {
  const out = [];
  for (let i = 0; i < 20; i++) {
    const red = i % 2 === 0 ? 1 : -1; // 20 is black with red rings, 1 is white with green rings
    for (const da of das) {
      const g = (i * 18 + da) * RAD, s = Math.sin(g), k = Math.cos(g);
      for (const r of rings) out.push({ x: s * r, y: k * r, t: 0, v: red });
      for (const r of outs) out.push({ x: s * r, y: k * r, t: 1, v: 0 });
      for (const r of beds) out.push({ x: s * r, y: k * r, t: 2, v: -red });
    }
    const g = i * 18 * RAD;
    out.push({ x: Math.sin(g) * 3, y: Math.cos(g) * 3, t: 0, v: 1 }, { x: Math.sin(g) * 11, y: Math.cos(g) * 11, t: 0, v: -1 });
  }
  return { list: out, n: [0, 1, 2].map((t) => out.filter((s) => s.t === t).length) };
};
const COARSE = samples([-7, -3.5, 0, 3.5, 7], [100.5, 103, 105.5, 163.5, 166, 168.5], [95, 111, 157, 175], [40, 65, 85, 122, 145]);
// close to the edges of every bed: a shift of half a millimetre already costs points
const FINE = samples([-8.1, -7, -4, 4, 7, 8.1], [100, 106, 163, 169], [97.4, 108.6, 160.4, 171.8], [50, 75, 90, 115, 135, 152]);

/** How well does the board drawn with H (board -> signal pixels) match the picture? ~0 = not at all, ~1 = perfect. */
export function boardScore(sig, H, set = COARSE) {
  const { c, l, w, h } = sig;
  let ring = 0, out = 0, sl = 0, sll = 0, slv = 0, sv = 0, n = 0;
  const fine = set === FINE, [NRING, NOUT, NBED] = set.n, lim = fine ? 0.3 : 0.16;
  for (const s of set.list) {
    const q = H[6] * s.x + H[7] * s.y + H[8];
    const px = (H[0] * s.x + H[1] * s.y + H[2]) / q, py = (H[3] * s.x + H[4] * s.y + H[5]) / q;
    const x = fine ? Math.floor(px) : Math.round(px), y = fine ? Math.floor(py) : Math.round(py);
    if (!(x >= 0 && y >= 0 && x < w - 1 && y < h - 1)) { if (s.t === 1) out += 0.5; continue; }
    const i = y * w + x;
    let C = c[i], L = l[i];
    if (fine) {
      const fx = px - x, fy = py - y, a = (1 - fx) * (1 - fy), b = fx * (1 - fy), e = (1 - fx) * fy, g = fx * fy;
      C = C * a + c[i + 1] * b + c[i + w] * e + c[i + w + 1] * g; L = L * a + l[i + 1] * b + l[i + w] * e + l[i + w + 1] * g;
    }
    if (s.t === 0) ring += Math.max(-1, Math.min(1, (C * s.v) / lim));
    else if (s.t === 1) out += Math.min(1, Math.abs(C) / lim);
    else { sl += L; sll += L * L; slv += L * s.v; sv += s.v; n++; }
  }
  let bed = 0;
  if (n > NBED / 2) {
    const ml = sl / n, mv = sv / n, vl = sll / n - ml * ml;
    if (vl > 1e-5) bed = (slv / n - ml * mv) / Math.sqrt(vl * (1 - mv * mv));
  }
  return 0.55 * (ring / NRING) - 0.2 * (out / NOUT) + 0.45 * bed * (n / NBED);
}

/** Pull the 4 corners onto the picture so the drawn board fits as well as possible. `sig` pixels in and out. */
export function refineCorners(sig, pts, steps = [6, 3, 1.5, 0.75, 0.35], set = COARSE) {
  let best = pts.map((p) => ({ ...p })), H = fromCorners(best), sc = H ? boardScore(sig, H, set) : -1;
  const moves = [];
  for (let i = 0; i < 4; i++) moves.push([i, 1, 0], [i, 0, 1]);
  const attempt = (np) => { const h = fromCorners(np); if (!h) return false; const s = boardScore(sig, h, set); if (s > sc + 1e-5) { sc = s; best = np; return true; } return false; };
  for (const st of steps) for (let it = 0; it < 14; it++) {
    let up = false;
    const cx = best.reduce((a, p) => a + p.x, 0) / 4, cy = best.reduce((a, p) => a + p.y, 0) / 4;
    const rad = Math.hypot(best[0].x - cx, best[0].y - cy) || 1;
    for (const sg of [st, -st]) {
      for (const [i, dx, dy] of moves) up = attempt(best.map((p, k) => (k === i ? { x: p.x + dx * sg, y: p.y + dy * sg } : p))) || up;
      up = attempt(best.map((p) => ({ x: p.x + sg, y: p.y }))) || up;
      up = attempt(best.map((p) => ({ x: p.x, y: p.y + sg }))) || up;
      const z = 1 + sg / rad, g = sg / rad;
      up = attempt(best.map((p) => ({ x: cx + (p.x - cx) * z, y: cy + (p.y - cy) * z }))) || up;
      up = attempt(best.map((p) => ({ x: cx + (p.x - cx) - (p.y - cy) * g, y: cy + (p.y - cy) + (p.x - cx) * g }))) || up;
    }
    if (!up) break;
  }
  return { pts: best, score: sc };
}

function fitEllipse(points) {
  // normalised conic A x² + B xy + C y² + D x + E y = 1, trimmed least squares
  const mx = points.reduce((a, p) => a + p.x, 0) / points.length, my = points.reduce((a, p) => a + p.y, 0) / points.length;
  const sc = Math.sqrt(points.reduce((a, p) => a + (p.x - mx) ** 2 + (p.y - my) ** 2, 0) / points.length) || 1;
  let use = points.map((p) => ({ x: (p.x - mx) / sc, y: (p.y - my) / sc })), all = use, k = null;
  for (let it = 0; it < 8; it++) {
    const M = Array.from({ length: 5 }, () => new Array(6).fill(0));
    for (const p of use) { const v = [p.x * p.x, p.x * p.y, p.y * p.y, p.x, p.y, 1]; for (let i = 0; i < 5; i++) for (let j = 0; j < 6; j++) M[i][j] += v[i] * v[j]; }
    for (let c = 0; c < 5; c++) {
      let p = c; for (let r = c + 1; r < 5; r++) if (Math.abs(M[r][c]) > Math.abs(M[p][c])) p = r;
      if (Math.abs(M[p][c]) < 1e-9) return null;
      [M[c], M[p]] = [M[p], M[c]];
      for (let r = 0; r < 5; r++) if (r !== c) { const f = M[r][c] / M[c][c]; for (let q = c; q < 6; q++) M[r][q] -= f * M[c][q]; }
    }
    k = M.map((r, i) => r[5] / r[i]);
    const err = (p) => Math.abs(k[0] * p.x * p.x + k[1] * p.x * p.y + k[2] * p.y * p.y + k[3] * p.x + k[4] * p.y - 1);
    const e = all.map(err), cut = [...e].sort((a, b) => a - b)[Math.floor(all.length * 0.72)] * 1.6 + 0.01;
    use = all.filter((_, i) => e[i] <= cut);
    if (use.length < 12) return null;
  }
  const [A, B, C, D, E] = k, det = 4 * A * C - B * B;
  if (det <= 1e-6) return null;
  const x0 = (B * E - 2 * C * D) / det, y0 = (B * D - 2 * A * E) / det;
  const F = 1 + A * x0 * x0 + B * x0 * y0 + C * y0 * y0; // A dx² + B dxdy + C dy² = F
  if (F <= 0 || A <= 0) return null;
  // shape matrix S = Q^-1 with Q = [[A,B/2],[B/2,C]]/F ; symmetric square root of S keeps "up" up
  const q = [A / F, B / 2 / F, C / F], dq = q[0] * q[2] - q[1] * q[1];
  const s = [q[2] / dq, -q[1] / dq, q[0] / dq], sd = Math.sqrt(s[0] * s[2] - s[1] * s[1]), tr = Math.sqrt(s[0] + s[2] + 2 * sd);
  return { x: x0 * sc + mx, y: y0 * sc + my, m: [(s[0] + sd) / tr * sc, s[1] / tr * sc, (s[2] + sd) / tr * sc], used: use.length };
}

/**
 * Find the dartboard in a frame. Returns { pts: 4 image points, score } or null.
 * The colour pattern repeats every 36°, so the 20 is taken as the bed closest to the top of the picture.
 */
export function findBoard(img) {
  const sig = signals(img, 640), { w, h } = sig, c = soften(sig.c, w, h);
  // red and green close to each other: true for the rings, false for a red surround or a green plant
  const cell = Math.max(4, Math.round(Math.min(w, h) / 40)), gw = Math.ceil(w / cell), gh = Math.ceil(h / cell);
  const nr = new Uint16Array(gw * gh), ng = new Uint16Array(gw * gh);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const v = c[y * w + x], o = ((y / cell) | 0) * gw + ((x / cell) | 0); if (v > 0.1) nr[o]++; else if (v < -0.085) ng[o]++; }
  const mixed = new Uint8Array(gw * gh);
  const need = cell * cell * 0.12;
  let xs = [], ys = [];
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) {
    let r = 0, g = 0;
    for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) { const X = x + i, Y = y + j; if (X >= 0 && Y >= 0 && X < gw && Y < gh) { r += nr[Y * gw + X]; g += ng[Y * gw + X]; } }
    if (r > need && g > need) { mixed[y * gw + x] = 1; if (nr[y * gw + x] + ng[y * gw + x] > need / 2) { xs.push(x); ys.push(y); } }
  }
  if (xs.length < 12) return null;
  const med = (a) => [...a].sort((p, q) => p - q)[a.length >> 1];
  let cx = (med(xs) + 0.5) * cell, cy = (med(ys) + 0.5) * cell, ell = null;
  for (let pass = 0; pass < 2; pass++) {
    const edge = [];
    for (let a = 0; a < 360; a += 3) {
      const dx = Math.sin(a * RAD), dy = -Math.cos(a * RAD);
      let last = null;
      for (let r = 4; ; r++) {
        const x = Math.round(cx + dx * r), y = Math.round(cy + dy * r);
        if (x < 1 || y < 1 || x >= w - 1 || y >= h - 1) break;
        const v = c[y * w + x];
        if ((v > 0.1 || v < -0.085) && mixed[((y / cell) | 0) * gw + ((x / cell) | 0)]) last = { x, y };
      }
      if (last) edge.push(last);
    }
    if (edge.length < 40) return null;
    ell = fitEllipse(edge);
    if (!ell) return null;
    cx = ell.x; cy = ell.y;
  }
  // all homographies that map the double ring onto this ellipse: a rotation and a "boost" (the perspective part)
  let A = [ell.m[0], -ell.m[1], ell.x, ell.m[1], -ell.m[2], ell.y, 0, 0, 1];
  const N = [1 / R.doubleOut, 0, 0, 0, 1 / R.doubleOut, 0, 0, 0, 1];
  let best = { s: -9 };
  const tryH = (p, q, rot) => {
    const v = Math.hypot(p, q), g = 1 / Math.sqrt(1 - v * v), ux = v ? p / v : 1, uy = v ? q / v : 0, k = g - 1;
    const L = [1 + k * ux * ux, k * ux * uy, g * p, k * ux * uy, 1 + k * uy * uy, g * q, g * p, g * q, g];
    const cs = Math.cos(rot * RAD), sn = Math.sin(rot * RAD);
    const H = mul(mul(A, L), mul([cs, -sn, 0, sn, cs, 0, 0, 0, 1], N));
    const s = boardScore(sig, H);
    if (s > best.s) best = { s, p, q, rot, H, A };
  };
  for (let p = -0.32; p <= 0.321; p += 0.04) for (let q = -0.32; q <= 0.321; q += 0.04) if (Math.hypot(p, q) < 0.4) for (let r = -18; r < 18; r += 3) tryH(p, q, r);
  // a coloured surround (or only the treble ring) was taken for the double ring: same centre, other sizes
  if (best.s < 0.45) {
    const A0 = A;
    for (const z of [0.5, 0.56, 0.62, 0.68, 0.74, 0.8, 0.87, 0.94, 1.08, 1.2, 1.4, 1.59]) {
      A = A0.map((v, i) => (i % 3 < 2 && i < 6 ? v * z : v));
      for (let p = -0.24; p <= 0.241; p += 0.06) for (let q = -0.24; q <= 0.241; q += 0.06) if (Math.hypot(p, q) < 0.3) for (let r = -15; r <= 15; r += 5) tryH(p, q, r);
    }
    A = best.A;
  }
  const b0 = best;
  for (let p = -0.03; p <= 0.031; p += 0.01) for (let q = -0.03; q <= 0.031; q += 0.01) for (let r = -2; r <= 2; r++) tryH(b0.p + p, b0.q + q, b0.rot + r);
  const r1 = refineCorners(sig, cornersOf(best.H));
  const up = (pts) => pts.map((p) => ({ x: (p.x + 0.5) * sig.step - 0.5, y: (p.y + 0.5) * sig.step - 0.5 }));
  const pts = up(r1.pts);
  return { pts, score: r1.score };
}

/** Snap roughly placed corners (image pixels) onto the board. */
export function snapCorners(img, pts, steps = [1.5, 0.7, 0.3, 0.12]) {
  const sig = signals(img, 960);
  const r = refineCorners(sig, pts.map((p) => ({ x: (p.x + 0.5) / sig.step - 0.5, y: (p.y + 0.5) / sig.step - 0.5 })), steps, FINE);
  return { pts: r.pts.map((p) => ({ x: (p.x + 0.5) * sig.step - 0.5, y: (p.y + 0.5) * sig.step - 0.5 })), score: boardScore(sig, fromCorners(r.pts)) };
}
export function scoreCorners(img, pts) {
  const sig = signals(img, 960), H = fromCorners(pts.map((p) => ({ x: (p.x + 0.5) / sig.step - 0.5, y: (p.y + 0.5) / sig.step - 0.5 })));
  return H ? boardScore(sig, H) : -1;
}
/** Turn the board by `n` beds (when the 20 is not at the top). */
export function rotateCorners(pts, n) {
  const H = fromCorners(pts), g = n * 18 * RAD, c = Math.cos(g), s = Math.sin(g);
  return cornersOf(mul(H, [c, s, 0, -s, c, 0, 0, 0, 1]));
}

// ---------- straightened picture ----------
/** Lookup table canonical pixel -> camera pixel. */
export function buildMap(H) {
  const mx = new Float32Array(SIZE * SIZE), my = new Float32Array(SIZE * SIZE);
  let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
  for (let j = 0; j < SIZE; j++) for (let i = 0; i < SIZE; i++) {
    const p = project(H, i + 0.5 - EXT, EXT - j - 0.5), o = j * SIZE + i;
    mx[o] = p.x; my[o] = p.y;
    if (p.x < x0) x0 = p.x; if (p.x > x1) x1 = p.x; if (p.y < y0) y0 = p.y; if (p.y > y1) y1 = p.y;
  }
  return { mx, my, box: { x: Math.floor(x0), y: Math.floor(y0), x1: Math.ceil(x1) + 1, y1: Math.ceil(y1) + 1 } };
}
/** Straighten a frame (RGBA; `ox, oy` = where its top-left sits in the full frame) into an RGB canonical picture. */
export function warp(img, map, ox = 0, oy = 0, out = new Uint8ClampedArray(SIZE * SIZE * 3)) {
  const { data: d, width: w, height: h } = img, { mx, my } = map;
  for (let o = 0, q = 0; o < mx.length; o++, q += 3) {
    let x = mx[o] - ox, y = my[o] - oy;
    if (x < 0) x = 0; else if (x > w - 1.001) x = w - 1.001;
    if (y < 0) y = 0; else if (y > h - 1.001) y = h - 1.001;
    const xi = x | 0, yi = y | 0, fx = x - xi, fy = y - yi, a = (yi * w + xi) * 4, b = a + w * 4;
    const w00 = (1 - fx) * (1 - fy), w10 = fx * (1 - fy), w01 = (1 - fx) * fy, w11 = fx * fy;
    out[q] = d[a] * w00 + d[a + 4] * w10 + d[b] * w01 + d[b + 4] * w11;
    out[q + 1] = d[a + 1] * w00 + d[a + 5] * w10 + d[b + 1] * w01 + d[b + 5] * w11;
    out[q + 2] = d[a + 2] * w00 + d[a + 6] * w10 + d[b + 2] * w01 + d[b + 6] * w11;
  }
  return out;
}

// ---------- what changed on the board ----------
/** A reference picture with the darkest/brightest value around each pixel, so a 1 px shake does not count as a change. */
export function makeRef(rgb) {
  const n = SIZE, lo = new Uint8ClampedArray(rgb.length), hi = new Uint8ClampedArray(rgb.length), tl = new Uint8ClampedArray(rgb.length), th = new Uint8ClampedArray(rgb.length);
  for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) for (let k = 0; k < 3; k++) {
    const o = (j * n + i) * 3 + k, a = rgb[o], b = i ? rgb[o - 3] : a, c = i < n - 1 ? rgb[o + 3] : a;
    tl[o] = Math.min(a, b, c); th[o] = Math.max(a, b, c);
  }
  const s = n * 3;
  for (let o = 0; o < rgb.length; o++) {
    const u = o >= s ? o - s : o, d = o < rgb.length - s ? o + s : o;
    lo[o] = Math.min(tl[o], tl[u], tl[d]); hi[o] = Math.max(th[o], th[u], th[d]);
  }
  return { rgb: new Uint8ClampedArray(rgb), lo, hi };
}

/** Brightness change between two pictures per channel (median ratio), so clouds and auto exposure are ignored. */
export function gains(ref, cur) {
  return [0, 1, 2].map((k) => {
    const hist = new Uint32Array(400); let n = 0;
    for (let o = k; o < cur.length; o += 21 * 3) { const r = ref.rgb[o]; if (r < 45 || r > 245 || cur[o] > 250) continue; hist[Math.min(399, Math.round((cur[o] / r) * 100))]++; n++; }
    if (n < 200) return 1;
    let s = 0, i = 0; while (s + hist[i] < n / 2) s += hist[i++];
    const m = (i - 0.5 + (n / 2 - s) / hist[i]) / 100;
    return m > 0.4 && m < 2.5 ? m : 1;
  });
}

/** Per pixel amount of change (0..255); soft shadows are toned down. */
export function difference(ref, cur, out = new Uint8ClampedArray(SIZE * SIZE)) {
  const g = gains(ref, cur).map((v) => 1 / v), { rgb, lo, hi } = ref;
  for (let p = 0, o = 0; p < out.length; p++, o += 3) {
    const r = cur[o] * g[0], gg = cur[o + 1] * g[1], b = cur[o + 2] * g[2];
    let d = Math.max(r - hi[o], lo[o] - r, gg - hi[o + 1], lo[o + 1] - gg, b - hi[o + 2], lo[o + 2] - b);
    if (d > 6) {
      // a shadow makes every channel darker by the same factor; a dart also changes the colour
      const q = (r + gg + b) / (rgb[o] + rgb[o + 1] + rgb[o + 2] + 1);
      if (q > 0.4 && q < 0.97 && r > q * lo[o] - 8 && r < q * hi[o] + 8 && gg > q * lo[o + 1] - 8 && gg < q * hi[o + 1] + 8 && b > q * lo[o + 2] - 8 && b < q * hi[o + 2] + 8) d = Math.min(8, d * 0.3);
    }
    out[p] = d;
  }
  return out;
}

const inBoard = (() => { const m = new Uint8Array(SIZE * SIZE); for (let j = 0; j < SIZE; j++) for (let i = 0; i < SIZE; i++) if (Math.hypot(i + 0.5 - EXT, j + 0.5 - EXT) < 240) m[j * SIZE + i] = 1; return m; })();
const NBOARD = inBoard.reduce((a, b) => a + b, 0);
/** Number of clearly changed pixels on the board. */
export function changed(diff, T) { let n = 0; for (let i = 0; i < diff.length; i++) if (inBoard[i] && diff[i] >= T) n++; return n; }

/**
 * Find newly arrived darts in a difference picture.
 * pose: from cameraPose. A dart sticks out of the board, so in the straightened picture it always points AWAY from the
 * camera, and we know roughly how long it looks; the end nearest the camera's foot point is the tip.
 * h0 = learned length (mm) of the metal point that stays invisible.
 */
export function findDarts(diff, { T = 26, pose = null, h0 = 0, taken = null } = {}) {
  const left = new Uint8ClampedArray(diff), found = [];
  let first = 0;
  for (let k = 0; k < 3; k++) {
    const d = findOne(left, diff, T, pose, h0, taken);
    if (!d || (k && d.support < first * 0.6)) break;
    if (!k) first = d.support;
    found.push(d);
    for (const p of d.px) left[p] = 0;
  }
  return found;
}

const DART_LEN = 148; // steel darts with flights: 140-160 mm
/** Direction and length a dart at board point (x, y) should have in the straightened picture (y down). */
function expected(pose, x, y) {
  const f = DART_LEN / Math.max(200, pose.h - DART_LEN), ex = (x - pose.x) * f, ey = -(y - pose.y) * f, l = Math.hypot(ex, ey);
  return { dx: ex / (l || 1), dy: ey / (l || 1), l };
}

function findOne(D, full, T, pose, h0, taken) {
  const N = SIZE, pts = [];
  for (let p = 0; p < D.length; p++) if (D[p] >= T) {
    // ignore lonely specks
    const x = p % N, y = (p / N) | 0; if (x < 2 || y < 2 || x > N - 3 || y > N - 3) continue;
    let c = 0; for (let j = -2; j <= 2; j++) for (let i = -2; i <= 2; i++) if (D[p + j * N + i] >= T * 0.6) c++;
    if (c >= 5) pts.push(x, y);
  }
  const n = pts.length / 2;
  if (n < 45) return null;
  const rnd = rng(n * 7 + pts[0]), stride = Math.max(1, Math.floor(n / 700)), bins = new Uint8Array(900), one = new Uint8Array(900);
  const px = (i) => pts[i * 2], py = (i) => pts[i * 2 + 1];
  let best = null;
  const evalLine = (x0, y0, dx, dy) => {
    bins.fill(0);
    let lo = 900, hi = 0;
    for (let i = 0; i < n; i += stride) {
      const x = px(i) - x0, y = py(i) - y0, t = -x * dy + y * dx; if (t > 2.6 || t < -2.6) continue;
      const b = Math.round((x * dx + y * dy) / 3) + 300; if (b < 0 || b >= 900) continue;
      bins[b] = 1; if (b < lo) lo = b; if (b > hi) hi = b;
    }
    if (hi <= lo) return null;
    // the best stretch of the line: hits count, holes cost (a black shaft over a black bed is a hole)
    let bs = 0, a0 = 0, a1 = 0, cur = 0, st = lo;
    for (let b = lo; b <= hi; b++) { const v = bins[b] ? 1 : -0.34; if (cur <= 0) { cur = 0; st = b; } cur += v; if (cur > bs) { bs = cur; a0 = st; a1 = b; } }
    return { s: bs * 3, s0: (a0 - 300) * 3, s1: (a1 - 300) * 3 };
  };
  for (let it = 0; it < 900; it++) {
    const i = (rnd() * n) | 0, j = (rnd() * n) | 0;
    let dx = px(j) - px(i), dy = py(j) - py(i); const l = Math.hypot(dx, dy);
    if (l < 10 || l > 230) continue;
    dx /= l; dy /= l;
    let pen = 0, L = 0;
    if (pose) {
      const e = expected(pose, px(i) - EXT, EXT - py(i)); L = e.l;
      const c = dx * e.dx + dy * e.dy;
      if (c < 0) { dx = -dx; dy = -dy; }
      // leaning darts turn the picture of the dart; the longer it should look, the less it can turn
      const free = Math.atan2(62, e.l), a = Math.acos(Math.min(1, Math.abs(c)));
      if (a > free) continue;
      pen = (a / free) ** 2 * 0.22;
    }
    const r = evalLine(px(i), py(i), dx, dy); if (!r) continue;
    let s = r.s; if (L) s = Math.min(s, Math.max(L * 1.35, 45));
    s *= 1 - pen;
    if (!best || s > best.s) best = { ...r, s, x: px(i), y: py(i), dx, dy };
  }
  if (!best) return null;
  let { x: ox, y: oy, dx, dy, s0, s1 } = best;
  const support = best.s;
  let exp = pose ? expected(pose, ox + dx * s0 - EXT, EXT - oy - dy * s0) : null;
  if (support < Math.max(14, exp ? Math.min(60, exp.l * 0.42) : 24)) return null;
  // which end is the tip? The camera position decides; seen almost straight-on, the wide flight end decides
  const width = [0, 0], cnt = [0, 0], mid = (s0 + s1) / 2;
  for (let i = 0; i < n; i++) { const x = px(i) - ox, y = py(i) - oy, s = x * dx + y * dy, t = Math.abs(-x * dy + y * dx); if (s < s0 - 12 || s > s1 + 12 || t > 30) continue; const q = s < mid ? 0 : 1; width[q] += t; cnt[q]++; }
  const w0 = width[0] / (cnt[0] || 1), w1 = width[1] / (cnt[1] || 1), lead = exp ? Math.min(1, exp.l / 60) * (dx * exp.dx + dy * exp.dy) : 0;
  if (lead * 1.3 + (w1 - w0) / (w1 + w0 + 1) < 0) { dx = -dx; dy = -dy; [s0, s1] = [-s1, -s0]; }
  // straight line through the front part (point and barrel): the flight would pull the line sideways
  for (let it = 0; it < 4; it++) {
    const front = s0 + Math.max(18, (s1 - s0) * 0.6), lim = it ? 5 : 7, rows = new Map();
    for (let p = 0; p < n; p++) {
      const x = px(p) - ox, y = py(p) - oy, s = x * dx + y * dy, t = -x * dy + y * dx;
      if (s < s0 - 2 || s > front || Math.abs(t) > lim) continue;
      const v = full[py(p) * N + px(p)], r = Math.round(s / 2); let e = rows.get(r); if (!e) rows.set(r, e = [0, 0]); e[0] += t * v; e[1] += v;
    }
    if (rows.size < 5) break;
    let m = 0, a = 0, b = 0, c = 0, d = 0;
    for (const [r, [t, v]] of rows) { const s = r * 2, w = Math.min(v, 300), q = t / v; m += w; a += w * s; b += w * q; c += w * s * s; d += w * s * q; }
    const q = m * c - a * a; if (Math.abs(q) < 1e-6) break;
    const sl = Math.max(-0.12, Math.min(0.12, (m * d - a * b) / q)), ic = Math.max(-4, Math.min(4, (b - sl * a) / m));
    ox -= dy * ic; oy += dx * ic;
    const nx = dx - dy * sl, ny = dy + dx * sl, l = Math.hypot(nx, ny); dx = nx / l; dy = ny / l;
  }
  // walk along the line: exact start of the dart, then on while there is still a faint trace of the metal point
  const at = (s) => { let m = 0; for (let t = -1; t <= 1; t++) { const X = Math.round(ox + dx * s - dy * t), Y = Math.round(oy + dy * s + dx * t); if (X >= 0 && Y >= 0 && X < N && Y < N) m = Math.max(m, full[Y * N + X]); } return m; };
  let tip = s0 + 4; while (tip < s0 + 14 && at(tip) < T) tip++;
  for (let s = tip - 1, gap = 0; s > s0 - 34 && gap < 5; s--) { if (at(s) >= T * 0.45) { gap = 0; if (at(s - 1) >= T * 0.45 || s > s0 - 3) tip = s; } else gap++; }
  // everything that belongs to this dart (used for counting, and to hide it from the next round)
  const own = [];
  let strong = 0;
  for (let p = 0; p < D.length; p++) if (D[p] >= T * 0.5) {
    const x = (p % N) - ox, y = ((p / N) | 0) - oy, s = x * dx + y * dy, t = Math.abs(-x * dy + y * dx);
    if (s > tip - 6 && s < s1 + 26 && t < 9 + 26 * Math.max(0, Math.min(1, (s - mid) / Math.max(20, (s1 - s0) * 0.3)))) { own.push(p); if (D[p] >= T) strong++; }
  }
  if (strong < 45) return null;
  const bx = ox + dx * tip + 0.5 - EXT, by = EXT - (oy + dy * tip) - 0.5;
  const k = pose ? Math.hypot(bx - pose.x, by - pose.y) / pose.h : 0;
  const x = bx - dx * h0 * k, y = by + dy * h0 * k;
  let hidden = false;
  if (taken) for (let j = -3; j <= 3; j++) for (let i = -3; i <= 3; i++) { const X = Math.round(ox + dx * (tip - 4)) + i, Y = Math.round(oy + dy * (tip - 4)) + j; if (X >= 0 && Y >= 0 && X < N && Y < N && taken[Y * N + X]) hidden = true; }
  return { x, y, k, dir: { x: dx, y: -dy }, len: s1 - tip, n: strong, px: own, support, hidden, ...judge(x, y, hidden) };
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
/**
 * Feed it straightened frames (~10 per second); it answers with events:
 *  { type: 'ready' }            empty board stored, throw away
 *  { type: 'dart', dart }       a new dart
 *  { type: 'takeout' }          the board is empty again
 *  { type: 'moved' }            the picture changed for good: the camera was bumped or the light switched
 */
export class Tracker {
  constructor({ pose = null, h0 = 0, sensitivity = 1 } = {}) { this.pose = pose; this.h0 = h0; this.sensitivity = sensitivity; this.reset(); }
  reset() { this.state = 'init'; this.blank = null; this.ref = null; this.prev = null; this.darts = []; this.still = 0; this.sum = null; this.sumN = 0; this.noise = 4; this.odd = 0; this.checkAt = 0; this.dirty = true; this.taken = null; }
  get T() { return Math.max(20, Math.min(48, this.noise * 5.5)) / this.sensitivity; }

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
    if (this.moving) { this.still = 0; this.sum = null; this.dirty = true; return ev; }
    this.still++;
    if (this.still < 3) return ev;                       // let the dart stop wobbling
    if (!this.sum) { this.sum = new Float32Array(rgb.length); this.sumN = 0; }
    for (let i = 0; i < rgb.length; i++) this.sum[i] += rgb[i];
    this.sumN++;
    if (this.sumN < 3) return ev;                        // average 3 frames: much less camera noise
    const avg = new Uint8ClampedArray(rgb.length); for (let i = 0; i < avg.length; i++) avg[i] = this.sum[i] / this.sumN;
    this.sum = null;
    if (this.state === 'init') { this.setBlank(avg); this.state = 'ready'; ev.push({ type: 'ready' }); return ev; }
    if (!this.dirty && now < this.checkAt) return ev;    // nothing moved: look again only now and then
    this.checkAt = now + 500;
    this.look(avg, now, ev);
    return ev;
  }
  setBlank(avg) { this.blank = makeRef(avg); this.ref = this.blank; this.darts = []; this.taken = null; this.odd = 0; this.dirty = false; }

  look(avg, now, ev) {
    const T = this.T, dR = difference(this.ref, avg), nR = changed(dR, T);
    this.last = avg;
    if (nR < 40) {
      this.odd = 0;
      if (!this.dirty) { // slow light changes: move the reference along
        const r = this.ref.rgb, m = new Uint8ClampedArray(r.length); for (let i = 0; i < m.length; i++) m[i] = r[i] * 0.8 + avg[i] * 0.2;
        const nr = makeRef(m); if (this.ref === this.blank) this.blank = nr; this.ref = nr;
      }
      this.dirty = false; return;
    }
    if (this.darts.length) {
      const dB = difference(this.blank, avg), nB = changed(dB, T);
      const small = Math.min(...this.darts.map((d) => d.n));
      if (nB < Math.max(40, small * 0.22)) { this.setBlank(avg); ev.push({ type: 'takeout' }); return; }
      // changed pixels that look like the empty board again: a dart was removed or fell out
      let back = 0; for (let i = 0; i < dR.length; i++) if (inBoard[i] && dR[i] >= T && dB[i] < T * 0.7) back++;
      if (back > nR * 0.6) { this.ref = makeRef(avg); this.dirty = false; this.odd = 0; return; }
    }
    const found = nR < NBOARD * 0.1 ? findDarts(dR, { T, pose: this.pose, h0: this.h0, taken: this.taken }) : [];
    if (!found.length && this.odd && now - this.odd > 900 && nR < NBOARD * 0.04) { const g = guessFromFlight(dR, T, this.pose); if (g) found.push(g); }
    if (found.length) {
      this.taken = this.taken || new Uint8Array(SIZE * SIZE);
      for (const d of found.slice(0, 3)) {
        for (const p of d.px) this.taken[p] = 1;
        const { px, ...dart } = d;
        this.darts.push(dart); ev.push({ type: 'dart', dart, picture: avg });
      }
      this.ref = makeRef(avg); this.dirty = false; this.odd = 0; return;
    }
    // something else is there (hand, person, bumped camera): wait, and give up on it after a while
    if (!this.odd) this.odd = now;
    if (now - this.odd > 3500) {
      if (nR > NBOARD * 0.12) { if (!this.warned) ev.push({ type: 'moved' }); this.warned = true; this.odd = now; }
      else { this.ref = makeRef(avg); if (!this.darts.length) this.blank = this.ref; this.odd = 0; this.dirty = false; }
    }
  }
}
export { BOARD_ORDER };
