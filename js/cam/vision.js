// v1.2.2 camera scoring — the vision part. Pure maths on pixel arrays (no DOM), so it also runs in the node tests.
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

/**
 * How the stored picture would look now: phones keep changing exposure, white balance and contrast. For every tone of every
 * channel the typical new value is measured over the whole board; darts and shadows are too small to matter.
 */
export function tones(ref, cur) {
  const g = gains(ref, cur), hist = new Uint16Array(256);
  return [0, 1, 2].map((k) => {
    const bins = Array.from({ length: 16 }, () => []), sum = new Float64Array(16), lut = new Float32Array(256), pts = [];
    for (let o = k; o < cur.length; o += 5 * 3) { const r = ref.rgb[o], b = r >> 4; if (ref.hi[o] - ref.lo[o] > 26) continue; bins[b].push(cur[o]); sum[b] += r; } // flat places only, no edges
    bins.forEach((v, b) => {
      if (v.length < 150) return;
      hist.fill(0); for (const c of v) hist[c]++;
      let n = 0, i = 0; while (n + hist[i] < v.length / 2) n += hist[i++];
      const x = sum[b] / v.length, y = i - 0.5 + (v.length / 2 - n) / hist[i], e = x * g[k];
      pts.push([x, Math.max(e * 0.7 - 12, Math.min(e * 1.4 + 12, y))]);
    });
    for (let i = 1; i < pts.length; i++) pts[i][1] = Math.max(pts[i][1], pts[i - 1][1]);
    for (let v = 0; v < 256; v++) {
      if (!pts.length) { lut[v] = v * g[k]; continue; }
      const i = pts.findIndex((p) => p[0] >= v);
      if (i === 0) lut[v] = pts[0][1] * (v / Math.max(1, pts[0][0]));
      else if (i < 0) lut[v] = Math.min(255, pts[pts.length - 1][1] + (v - pts[pts.length - 1][0]) * g[k]);
      else { const [x0, y0] = pts[i - 1], [x1, y1] = pts[i]; lut[v] = y0 + ((y1 - y0) * (v - x0)) / (x1 - x0 || 1); }
    }
    return lut;
  });
}

/**
 * Per pixel amount of change (0..255); shadows are toned down. `.raw` = the untouched change,
 * `.kind` = what the change can be: 1 only a dart, 2 dart or shadow, 3 only a shadow.
 */
export function difference(ref, cur, out = new Uint8ClampedArray(SIZE * SIZE)) {
  const [R0, G0, B0] = tones(ref, cur), { rgb, lo, hi } = ref, raw = new Uint8ClampedArray(out.length), kind = new Uint8Array(out.length);
  for (let p = 0, o = 0; p < out.length; p++, o += 3) {
    const r = cur[o], gg = cur[o + 1], b = cur[o + 2];
    const up = Math.max(r - R0[hi[o]], gg - G0[hi[o + 1]], b - B0[hi[o + 2]]), dn = Math.max(R0[lo[o]] - r, G0[lo[o + 1]] - gg, B0[lo[o + 2]] - b);
    let d = Math.max(up, dn);
    if (d > 6) {
      raw[p] = d;
      const k = up > 9 && up > dn * 0.2 ? 1 : shadowLike(R0[rgb[o]], G0[rgb[o + 1]], B0[rgb[o + 2]], r, gg, b); // light never gets brighter in a shadow
      kind[p] = k;
      if (k > 1) d = Math.min(k === 3 ? 8 : 14, d * 0.3);
    }
    out[p] = d;
  }
  out.raw = raw; out.kind = kind; out.bed = rgb;
  return out;
}
/**
 * Can this darker pixel be the same surface in the shadow? Phones raise the contrast, so dark channels lose much more
 * than bright ones: ln(now/before) = -a (1 + c (1 - v)^2), with c depending on the phone.
 */
function shadowLike(r0, g0, b0, r, g, b) {
  const max = Math.max(r0, g0, b0);
  if (max < 75) return Math.max(r, g, b) < max * 0.5 ? 3 : 2;       // black bed: much darker than black is only a shadow
  const A = [r0, g0, b0], B = [r, g, b];
  let best = 1e9;
  for (const c of [0, 3, 6]) {
    let n = 0, m = 0;
    for (let k = 0; k < 3; k++) if (A[k] > 45) { const f = 1 + c * (1 - A[k] / 255) ** 2; n += -Math.log(Math.max(1, B[k]) / A[k]) * f * A[k]; m += f * f * A[k]; }
    const a = n / m; let e = 0;
    for (let k = 0; k < 3; k++) e = Math.max(e, Math.abs(B[k] - A[k] * Math.exp(-a * (1 + c * (1 - A[k] / 255) ** 2))));
    if (e < best) best = e;
  }
  if (best > 22) return 1;
  const sat = max - Math.min(r0, g0, b0);
  return sat > 110 && Math.max(r, g, b) < max * 0.75 ? 3 : 2;        // red and green beds keep their colour only in a shadow
}

const inBoard = (() => { const m = new Uint8Array(SIZE * SIZE); for (let j = 0; j < SIZE; j++) for (let i = 0; i < SIZE; i++) if (Math.hypot(i + 0.5 - EXT, j + 0.5 - EXT) < 240) m[j * SIZE + i] = 1; return m; })();
const NBOARD = inBoard.reduce((a, b) => a + b, 0);
/** Number of clearly changed pixels on the board. */
export function changed(diff, T) { let n = 0; for (let i = 0; i < diff.length; i++) if (inBoard[i] && diff[i] >= T) n++; return n; }

// ---------- finding darts: a model of the dart AND its shadow is laid over the changed pixels ----------
// The camera sees a point l mm in front of the board pushed away from the camera's foot point; a lamp pushes the shadow
// away from the lamp in the same way. Dart and shadow therefore meet in one place only: where the dart is stuck.
const DART = 148;
const row = (l, ts, w, rim) => ({ l, ts, w: w / ts.length, rim });

const FULL = [], ROUGH = [];
for (let l = 3; l < 148; l += 3) {
  const s = l < 25 ? row(l, [0], 0.9, 4) : l < 72 ? row(l, [-2.4, 0, 2.4], 1.7, 6.8) : l < 106 ? row(l, [-1.2, 1.2], 1, 6) : row(l, [-13, -8, -3, 3, 8, 13], 1.6, 0);
  FULL.push(s); if (l % 6 === 3) ROUGH.push(l < 106 ? { ...s, ts: [0], w: s.w * s.ts.length } : { ...s, ts: [-7, 0, 7], w: s.w * 2 });
}
const HAZE = FULL.filter((s) => s.l > 6 && s.l < 150);

/** Pixel values: what a pixel is worth when the dart / the shadow is laid over it. */
function weights(diff, T, taken) {
  const n = SIZE * SIZE, D = new Float32Array(n), H = new Float32Array(n), C = new Float32Array(n);
  for (let p = 0; p < n; p++) {
    const c = Math.max(0, Math.min(1, (diff.raw[p] - T * 0.4) / (T * 0.6))), k = diff.kind[p]; C[p] = c;
    D[p] = c * (k === 1 ? 1 : k === 2 ? 0.72 : -0.55) - (1 - c) * 0.42;
    H[p] = c * (k === 1 ? -0.1 : k === 2 ? 0.6 : 1) - (1 - c) * 0.4;
    if (taken && taken[p] && c < 0.6) D[p] = H[p] = 0;           // an older dart stands here: the new one may be behind it
  }
  return { D, H, C };
}
/** Worth of the shadow: like lay(), but what the dart itself already explains is not counted twice. */
function layShadow(W, rows, m, tx, ty, fx, fy, h) {
  const L = DART * m.k, q = h / (h - L), ex = fx + (m.x + m.tx * L - fx) * q - m.x, ey = fy + (m.y + m.ty * L - fy) * q - m.y, len = Math.hypot(ex, ey) || 1, ax = ex / len, ay = ey / len;
  const sl = Math.hypot(tx, ty) || 1, nx = -ty / sl, ny = tx / sl; let s = 0;
  for (let i = 0; i < rows.length; i++) {
    const r = rows[i], l = r.l * m.k;
    for (let j = 0; j < r.ts.length; j++) {
      const X = tx * l + nx * r.ts[j], Y = ty * l + ny * r.ts[j], a = (X * ax + Y * ay) / len, t = Math.abs(X * ay - Y * ax);
      if (a > -0.03 && a < 1.08 && t < (a < 0.62 ? 5.5 : 19)) continue;
      const u = (m.x + X + EXT) | 0, v = (EXT - m.y - Y) | 0; s += u < 0 || v < 0 || u >= SIZE || v >= SIZE ? 0 : W[v * SIZE + u] * r.w;
    }
  }
  return s * (sl * L) / 100;
}
/** Worth of a body standing at m = [x, y, tilt x, tilt y, scale] seen from the point (fx, fy) at height h. */
function lay(W, C, rows, x, y, tx, ty, k, fx, fy, h, rimW) {
  const L = DART * k, q = h / (h - L), ex = fx + (x + tx * L - fx) * q - x, ey = fy + (y + ty * L - fy) * q - y, len = Math.hypot(ex, ey) || 1;
  const nx = -ey / len, ny = ex / len; let s = 0;
  for (let i = 0; i < rows.length; i++) {
    const r = rows[i], l = r.l * k, z = h / (h - l), X = fx + (x + tx * l - fx) * z + EXT, Y = EXT - fy - (y + ty * l - fy) * z;
    for (let j = 0; j < r.ts.length; j++) { const t = r.ts[j] * z, u = (X + nx * t) | 0, v = (Y - ny * t) | 0; s += u < 0 || v < 0 || u >= SIZE || v >= SIZE ? -0.1 * r.w : W[v * SIZE + u] * r.w; }
    if (rimW && r.rim) for (let g = -1; g < 2; g += 2) { const t = r.rim * z * g, u = (X + nx * t) | 0, v = (Y - ny * t) | 0; if (u >= 0 && v >= 0 && u < SIZE && v < SIZE) { const w = W[v * SIZE + u]; if (w > 0) s -= rimW * w; } }
  }
  return s * len / 100; // worth per covered length: squeezing the model into a flight does not pay
}
const FAR = 1e5; // a lamp is far away: only its direction counts
const LIGHTS = []; for (const m of [0.12, 0.25, 0.4, 0.6, 0.85, 1.15]) for (let a = 0; a < 24; a++) LIGHTS.push([Math.cos(a * 15 * RAD) * m, Math.sin(a * 15 * RAD) * m]);

/**
 * Find newly arrived darts in a difference picture. pose: from cameraPose. h0: learned correction of the tip (mm).
 * state.lights remembers the direction of the shadows from dart to dart.
 */
export function findDarts(diff, { T = 26, pose = null, h0 = 0, taken = null, state = {} } = {}) {
  const w = weights(diff, T, taken), found = [];
  for (let k = 0; k < 3; k++) {
    const d = findOne(diff, w, T, pose || { x: 0, y: -1, h: 4000 }, h0, taken, state);
    if (!d || (k && d.support < found[0].support * 0.6)) break;
    found.push(d);
    for (const p of d.cover) { w.D[p] = -0.15; w.H[p] = 0; w.C[p] = 0; }
  }
  return found;
}

/** The model is right to a few millimetres; now the exact line through point and barrel, and the exact end of the point. */
function exact(diff, w, m, dx, dy, len, T, fx, fy, h, state) {
  let ox = m.x, oy = m.y; const sx = m.tx + m.sx, sy = m.ty + m.sy, lit = m.sx || m.sy, sl = Math.hypot(sx, sy) || 1;
  const val = (x, y, maybe = 0.3) => { const u = (x + EXT) | 0, v = (EXT - y) | 0; if (u < 0 || v < 0 || u >= SIZE || v >= SIZE) return 0; const p = v * SIZE + u, k = diff.kind[p]; if (k === 3) return 0;
    // what may be shadow counts less on the shadow's side
    if (k === 2 && lit) { const X = x - m.x, Y = y - m.y, a = (X * sx + Y * sy) / sl, t = Math.abs(X * sy - Y * sx) / sl; if (a > 0 && t < 6) return w.C[p] * maybe; }
    return w.C[p]; };
  for (let it = 0; it < 3; it++) {
    let n = 0, a = 0, b = 0, c = 0, d = 0; const lim = it ? 4.5 : 6;
    for (let s = 1; s < len * 0.62; s += 1.5) {
      let v = 0, q = 0; for (let t = -lim; t <= lim; t += 0.5) { const g = val(ox + dx * s - dy * t, oy + dy * s + dx * t); v += g; q += g * t; }
      if (v < 1.5) continue; q /= v; const g = Math.min(v, 6); n += g; a += g * s; b += g * q; c += g * s * s; d += g * s * q;
    }
    const q = n * c - a * a; if (n < 15 || q < 1e-6) break;
    const slope = Math.max(-0.1, Math.min(0.1, (n * d - a * b) / q)), ic = Math.max(-3, Math.min(3, (b - slope * a) / n));
    ox -= dy * ic; oy += dx * ic; const nx = dx - dy * slope, ny = dy + dx * slope, l = Math.hypot(nx, ny); dx = nx / l; dy = ny / l;
  }
  const sure = (x, y) => { const u = (x + EXT) | 0, v = (EXT - y) | 0; return u >= 0 && v >= 0 && u < SIZE && v < SIZE && diff.kind[v * SIZE + u] === 1 ? w.C[v * SIZE + u] : 0; };
  const at = (s) => { const g = s < -3 ? sure : (x, y) => val(x, y, s > 0 ? 0.6 : 0.2); return Math.max(g(ox + dx * s, oy + dy * s), g(ox + dx * s - dy, oy + dy * s + dx) * 0.9, g(ox + dx * s + dy, oy + dy * s - dx) * 0.9); };
  // The first trace of the dart is the tip. Only when it starts thick (barrel) and the model says the dart goes on, the
  // metal point does not show against this bed: then go on by the length of this player's points.
  const grow = Math.max(0.12, Math.hypot(m.tx + (m.x - fx) / h, m.ty + (m.y - fy) / h)), wide = (s) => { let v = 0; for (let t = -6; t <= 6; t++) v += val(ox + dx * s - dy * t, oy + dy * s + dx * t, 0.6); return v; };
  let end = 0, seen = false, point = null, tip = null, gap = 0;
  for (let s = Math.min(34, len * 0.45); s > -16; s -= 0.5) { if (at(s) > 0.3) { tip = s; gap = 0; } else if (tip != null && (gap += 0.5) > 5) break; }
  if (tip != null) {
    const ws = []; for (let s = tip + 26 * grow; s < tip + 58 * grow; s++) ws.push(wide(s)); ws.sort((p, q) => p - q);
    const B = ws.length ? ws[(ws.length * 0.6) | 0] : 0; let v = 0; for (let s = tip + 1.5; s < tip + 6; s++) v += wide(s) / 5;
    if (tip < 6 || (B > 2.5 && v < B * 0.72)) { end = tip; seen = true; point = B > 2.5 && v < B * 0.72 ? 1 : null; }
    else { const q = tip - (state.point || 20) * grow; end = Math.max(-6, Math.min(6, q)) * 0.5; }
  }
  end += 1.7;
  const nd = needle(diff, w, m, { ox, oy, dx, dy, len, fx, fy, h, val, end: end - 1.7 }, state);
  if (nd) return { x: ox + dx * nd.tip, y: oy + dy * nd.tip, dx, dy, seen: nd.seen ?? seen, point, moved: nd.seen !== undefined, needle: { n: nd.n }, clear: nd.clear };
  return { x: ox + dx * end, y: oy + dy * end, dx, dy, seen, point };
}

/**
 * v1.2.4: the thick barrel is the part of a dart that is always seen well, but it is not where the dart is stuck. So: find
 * the front edge of the barrel, then follow the thin metal point from there down to the board. How long that is differs
 * from player to player, so it is measured on the darts whose point shows clearly (remember()) and used for the others.
 */
export const NEEDLE = 20;                                            // mm from the barrel to the board when nothing is known yet
const usual = (state) => { const v = state.visit?.length ? state.visit : state.needles || []; if (!v.length) return NEEDLE; const q = [...v].sort((x, y) => x - y), n = Math.min(3, q.length); return (NEEDLE + q[q.length >> 1] * n) / (1 + n); };
function needle(diff, w, m, { ox, oy, dx, dy, len, val, end }, state) {
  const g = len / (DART * m.k); if (g < 0.3) return null;           // looks straight along the dart
  const A = -46, n = Math.ceil(len * 0.8) - A, wd = new Float32Array(n), at = (s, t) => val(ox + dx * s - dy * t, oy + dy * s + dx * t, 0.75);
  for (let i = 0; i < n; i++) { let v = 0; for (let t = -6; t <= 6; t += 0.5) v += at(i + A, t) + at(i + A + 0.5, t); wd[i] = v / 4; }
  const W = (s) => { const i = Math.round(s) - A; return i > 0 && i < n - 1 ? (wd[i - 1] + wd[i] * 2 + wd[i + 1]) / 4 : 0; };
  // the front edge of the barrel: from inside a thick, even stretch down to where it gets thin (its far end may not show)
  let best = null;
  for (let c = 16 * g; c <= 50 * g; c += 2) {
    const near = []; for (let s = c - 7 * g; s <= c + 7 * g; s++) near.push(W(s)); near.sort((p, q) => p - q); const B = near[near.length >> 1]; if (B < 3.4) continue;
    let F = c; const thin = B * 0.62; while (F > -34 && !(W(F) < thin && W(F - 1) < thin * 1.05)) F--;
    if (F <= -34 || c - F < 8 * g) continue;
    const q = -Math.abs(F / g - NEEDLE) / 12 - Math.abs(B - 7.5) / 4 - (near[(near.length * 0.8) | 0] - near[(near.length * 0.2) | 0]) / B; if (!best || q > best.q) best = { F, B, q };
  }
  if (!best) return null;
  let { F, B } = best; { const p = W(F), q = W(F + 1); if (q > p) F += Math.max(0, Math.min(1, (B * 0.62 - p) / (q - p))); }
  // how well a thin line stands out in front of it, and on which bed
  const lim = Math.min(46 * g, F - A - 14), e = [], p = [], bed = diff.bed;
  for (let i = 0; i < lim + 6; i++) {
    const s = F - 0.5 - i, c = Math.max(at(s, 0), at(s, 1), at(s, -1), at(s, 0.5), at(s, -0.5)), side = (at(s, 4) + at(s, 5) + at(s, 6)) / 3, other = (at(s, -4) + at(s, -5) + at(s, -6)) / 3;
    e.push(Math.max(0, Math.min(1, c * 1.15 - Math.min(side, other) * 0.75 - Math.max(side, other) * 0.35)));
    const u = Math.max(0, Math.min(SIZE - 1, (ox + dx * s + EXT) | 0)), v = Math.max(0, Math.min(SIZE - 1, (EXT - oy - dy * s) | 0)), o = (v * SIZE + u) * 3, hi = Math.max(bed[o], bed[o + 1], bed[o + 2]), lo = Math.min(bed[o], bed[o + 1], bed[o + 2]);
    p.push(hi < 90 ? 0 : lo > 90 ? 2 : 1);
  }
  // the shadow of the point can lie on one line with it and looks just like it
  let twin = 0; { const X = m.tx + m.sx, Y = m.ty + m.sy, l = Math.hypot(X, Y); if ((m.sx || m.sy) && l > 0.05 && (X * dx + Y * dy) / l < -0.93) twin = l / g; }
  let run = 0, gap = 0, thin = 0;
  for (let i = 0; i < lim; i++) { if (e[i] > 0.33) { run = i + 1; gap = 0; } else if (++gap > (run < 3 ? 5 : 3)) break; }
  if (twin) for (let i = 2, wide = 0; i < lim; i++) { if (W(F - i) > B * 0.6) { if (++wide > 3) { thin = i - 3; break; } } else wide = 0; } // where the shadow of the barrel begins
  const mu = usual(state) * g, old = F - end, LO = 8.5 * g, HI = 40 * g, sees = run >= LO && run <= HI && !twin;
  const cut = (i) => { for (let j = Math.max(1, i - 2); j <= i + 2 && j < p.length; j++) if (p[j] !== p[j - 1]) return true; return false; };
  const done = (N, seen, clear = false) => ({ tip: F - N + 1.2, front: F, n: N / g, seen, clear });
  if (old < LO) { if (run > old + 2.5 && run <= HI) return done(run / (1 + twin * 0.3), !twin, sees); if (run < 5 * g) return done(mu, false); } // that was the front of the barrel
  if ((state.needles || []).length > 1 && old < mu * 0.55 && Math.abs(run - old) < 4 && cut(run)) return done(mu, false); // the point goes on, on a bed of its own colour
  return done(old - 0.5, undefined, sees && Math.abs(run - old) < 3 && !cut(run));
}

function findOne(diff, w, T, pose, h0, taken, state) {
  const { D, H, C } = w, fx = pose.x, fy = pose.y, h = Math.max(300, pose.h), prior = (tx, ty) => 5 * ((tx / 0.22) ** 2 + ((ty - 0.09) / 0.22) ** 2) * 0.5;
  // rough places: every 4 mm with something changed close by
  const cell = 4, nc = Math.ceil(SIZE / cell), cells = new Uint8Array(nc * nc); let mass = 0;
  for (let p = 0; p < C.length; p++) if (C[p] > 0.5) { mass++; cells[((p / SIZE / cell) | 0) * nc + (((p % SIZE) / cell) | 0)]++; }
  if (mass < 60) return null;
  let top = [];
  const keep = (e, n) => { if (top.length < n || e.s > top[top.length - 1].s) { const i = top.findIndex((o) => Math.hypot(o.x - e.x, o.y - e.y) < 5 && Math.abs(o.tx - e.tx) + Math.abs(o.ty - e.ty) < 0.1); if (i >= 0) { if (top[i].s >= e.s) return; top.splice(i, 1); } top.push(e); top.sort((a, b) => b.s - a.s); if (top.length > n) top.pop(); } };
  for (let j = 1; j < nc - 1; j++) for (let i = 1; i < nc - 1; i++) {
    let near = 0; for (let b = -1; b < 2; b++) for (let a = -1; a < 2; a++) near += cells[(j + b) * nc + i + a];
    if (near < 4) continue;
    const x = (i + 0.5) * cell - EXT, y = EXT - (j + 0.5) * cell; if (Math.hypot(x, y) > 232) continue;
    for (let ty = -0.26; ty < 0.45; ty += 0.07) for (let tx = -0.35; tx < 0.36; tx += 0.07) keep({ x, y, tx, ty, k: 1, sx: 0, sy: 0, s: lay(D, C, ROUGH, x, y, tx, ty, 1, fx, fy, h, 0) - prior(tx, ty) }, 40);
  }
  if (!top.length) return null;
  const known = state.lights || [];
  const total = (m) => {
    const a = lay(D, C, FULL, m.x, m.y, m.tx, m.ty, m.k, fx, fy, h, 0.35) - prior(m.tx, m.ty) - ((m.k - (state.size || 1)) / 0.07) ** 2 * 1.2;
    const b = m.sx || m.sy ? layShadow(H, HAZE, m, m.tx + m.sx, m.ty + m.sy, fx, fy, h) : 0;
    return a + Math.max(0, b) * 0.8;
  };
  // the shadow that fits best to each of them
  const cand = top.map((m) => {
    let b = 1, sx = 0, sy = 0;
    const test = (x, y, plus) => { const v = layShadow(H, ROUGH, m, m.tx + x, m.ty + y, fx, fy, h) + plus; if (v > b) { b = v; sx = x; sy = y; } };
    for (const [x, y] of LIGHTS) test(x, y, 0);
    for (const [x, y] of known) test(x, y, 5);
    const e = { ...m, sx, sy }; e.s = total(e); return e;
  }).sort((a, b) => b.s - a.s).slice(0, 14);
  // fine fit
  const climb = (m, steps) => {
    for (const q of steps) for (let it = 0; it < 6; it++) {
      let better = false;
      const L = DART * m.k, z = h / (h - L), ex = fx + (m.x + m.tx * L - fx) * z - m.x, ey = fy + (m.y + m.ty * L - fy) * z - m.y, l = Math.hypot(ex, ey) || 1, ax = ex / l, ay = ey / l, u = q / L;
      const tries = [{ x: q }, { x: -q }, { y: q }, { y: -q }, { tx: u }, { tx: -u }, { ty: u }, { ty: -u }, { sx: u * 1.5 }, { sx: -u * 1.5 }, { sy: u * 1.5 }, { sy: -u * 1.5 }, { k: q * 0.006 }, { k: -q * 0.006 },
        // slide the tip along the dart while the flight stays where it is, or keep the shadow's end too
        ...[1, -1, 2, -2].flatMap((e) => [{ x: ax * q * e, y: ay * q * e, tx: -ax * u * e, ty: -ay * u * e }, { x: ax * q * e, y: ay * q * e }]),
        { x: -ay * q, y: ax * q, tx: ay * u, ty: -ax * u }, { x: ay * q, y: -ax * q, tx: -ay * u, ty: ax * u }];
      for (const d of tries) {
        const o = { ...m }; for (const f in d) o[f] += d[f];
        if (!m.sx && !m.sy && (d.sx || d.sy)) continue;
        if (o.k < 0.86 || o.k > 1.12) continue;
        o.s = total(o); if (o.s > m.s + 1e-6) { m = o; better = true; }
      }
      if (!better) break;
    }
    return m;
  };
  let best = null, second = null;
  for (const c of cand) { const m = climb(c, [6, 3]); if (!best || m.s > best.s) { if (best && Math.hypot(best.x - m.x, best.y - m.y) > 9) second = best; best = m; } else if (Math.hypot(best.x - m.x, best.y - m.y) > 9 && (!second || m.s > second.s)) second = m; }
  best = climb(best, [2, 1, 0.5]);
  const body = lay(D, C, FULL, best.x, best.y, best.tx, best.ty, best.k, fx, fy, h, 0);
  if (body < 14) return null;
  // direction of the dart in the picture
  const L = DART * best.k, z = h / (h - L), ex = fx + (best.x + best.tx * L - fx) * z - best.x, ey = fy + (best.y + best.ty * L - fy) * z - best.y, len = Math.hypot(ex, ey) || 1; let dx = ex / len, dy = ey / len;
  // every pixel that belongs to the dart (px) or to its shadow (cover = both)
  const px = [], cover = []; let strong = 0;
  const reach = (l) => (l < 30 ? 5 : l < 100 ? 7 : 24);
  const paintOver = (tx, ty, gx, gy, gh, list) => { const seen = new Set(); for (let l = -4; l < 158; l += 2) { const a = l * best.k, q = gh / (gh - a), X = gx + (best.x + tx * a - gx) * q + EXT, Y = EXT - gy - (best.y + ty * a - gy) * q, r = reach(l); for (let v = Math.max(0, Math.ceil(Y - r)); v < Math.min(SIZE, Y + r); v++) for (let u = Math.max(0, Math.ceil(X - r)); u < Math.min(SIZE, X + r); u++) { const p = v * SIZE + u; if (!seen.has(p) && (u - X) ** 2 + (v - Y) ** 2 < r * r) { seen.add(p); if (diff.raw[p] > T * 0.4) list.push(p); } } } };
  paintOver(best.tx, best.ty, fx, fy, h, px); for (const p of px) { cover.push(p); if (diff.raw[p] >= T && diff.kind[p] !== 3) strong++; }
  if (strong < 60) return null;
  if (best.sx || best.sy) paintOver(best.tx + best.sx, best.ty + best.sy, 0, 0, FAR, cover);
  const e = exact(diff, w, best, dx, dy, len, T, fx, fy, h, state);
  best = { ...best, x: e.x, y: e.y }; dx = e.dx; dy = e.dy;
  const kk = Math.hypot(best.x - fx, best.y - fy) / h, off = e.moved ? 0 : h0 * kk, x = best.x - dx * off, y = best.y - dy * off;
  let hidden = false;
  if (taken) { const X = Math.round(best.x + dx * 3 + EXT), Y = Math.round(EXT - best.y - dy * 3); for (let j = -3; j <= 3; j++) for (let i = -3; i <= 3; i++) if (X + i >= 0 && Y + j >= 0 && X + i < SIZE && Y + j < SIZE && taken[(Y + j) * SIZE + X + i]) hidden = true; }
  const clear = !second || second.s < best.s * 0.9, j = judge(x, y, hidden);
  return { x, y, k: kk, dir: { x: dx, y: dy }, len, n: strong, px, cover, support: best.s, body, light: best.sx || best.sy ? [best.sx, best.sy] : null, size: best.k, point: e.point, needle: e.needle || null, clearPoint: !!e.clear, hidden, ...j, sure: j.sure && clear && best.s > 24 && (e.seen || j.margin > 7) };
}
/** Carry what one dart taught to the next: where the shadows fall and how long this player's darts are. */
export function remember(state, d) {
  if (d.guess || d.support < 24) return;
  if (d.light) { const l = state.lights ||= [], near = l.find(([x, y]) => Math.hypot(x - d.light[0], y - d.light[1]) < 0.16); if (near) { near[0] += (d.light[0] - near[0]) * 0.3; near[1] += (d.light[1] - near[1]) * 0.3; } else { l.unshift([...d.light]); l.length = Math.min(l.length, 4); } }
  if (d.clearPoint && d.needle) { (state.visit ||= []).push(d.needle.n); (state.needles ||= []).push(d.needle.n); if (state.needles.length > 12) state.needles.shift(); }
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
/**
 * Feed it straightened frames (~10 per second); it answers with events:
 *  { type: 'ready' }            empty board stored, throw away
 *  { type: 'dart', dart }       a new dart
 *  { type: 'takeout' }          the board is empty again
 *  { type: 'odd' }              something small changed that is no dart: worth measuring the camera again
 *  { type: 'moved' }            the picture changed for good: the camera was bumped or the light switched
 */
export class Tracker {
  constructor({ pose = null, h0 = 0, state = {} } = {}) { this.pose = pose; this.h0 = h0; this.state = state; this.ids = 0; this.reset(); }
  reset() { this.mode = 'init'; this.blank = null; this.ref = null; this.prev = null; this.darts = []; this.still = 0; this.sum = null; this.sumN = 0; this.noise = 3; this.odd = 0; this.checkAt = 0; this.dirty = true; this.taken = null; this.gone = 0; this.settle = false; this.warned = false; this.ep = null; }
  /** What counts as a change, from the noise of this camera (three pictures are averaged). */
  get T() { return Math.max(14, Math.min(40, this.noise * 4.5)); }

  get calm() { return !this.moving && this.still > 1 && !this.dirty; }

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
    if (this.moving) { this.still = 0; this.sum = null; this.dirty = true; return ev; }
    this.still++;
    if (this.still < 2) return ev;                       // let the dart stop wobbling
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
  setBlank(avg) { this.state.visit = []; this.blank = makeRef(avg); this.ref = this.blank; this.darts = []; this.taken = null; this.odd = 0; this.dirty = false; this.gone = 0; this.settle = false; this.warned = false; }
  /** All darts are out: count again from the stored empty board. */
  empty() { this.state.visit = []; this.ref = this.blank; this.darts = []; this.taken = null; this.odd = 0; this.gone = 0; this.dirty = true; this.settle = true; }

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
      this.taken = this.taken || new Uint8Array(SIZE * SIZE);
      for (const d of found.slice(0, 3)) {
        for (const p of d.px) this.taken[p] = 1;
        remember(this.state, d);
        const { px, cover, ...dart } = d;
        dart.id = ++this.ids; this.darts.push({ ...dart, core: px.filter((p) => inBoard[p] && dR[p] >= T) }); ev.push({ type: 'dart', dart, picture: avg });
      }
      this.ref = makeRef(avg); this.dirty = false; this.odd = 0; this.settle = false; this.ep = null; return;
    }
    // something else is there (hand, person, bumped camera): wait, and give up on it after a while
    if (!this.odd) this.odd = now;
    const t = now - this.odd;
    if (nR > NBOARD * 0.12) { if (t > 1500) { if (!this.warned) ev.push({ type: 'moved' }); this.warned = true; this.odd = now; } }
    else if (t > 1500) { ev.push({ type: 'odd' }); this.ref = makeRef(avg); if (!this.darts.length) this.blank = this.ref; this.odd = 0; this.dirty = false; this.settle = false; this.ep = null; }
  }

  /** The camera was measured again a little more exactly; what is on the board did not change. */
  follow(rgb, pose) { this.pose = pose; this.prev = null; this.sum = null; if (this.darts.length) this.ref = makeRef(rgb); else this.setBlank(rgb); }

  /**
   * The camera moved and was measured again. The straightened board looks the same from there, so nothing is lost:
   * returns 'empty', 'same' (the darts are still in) or 'unknown' (something new is on the board).
   */
  rebase(rgb, pose) {
    this.pose = pose; this.prev = null; this.sum = null; this.ep = null; this.still = 0; this.warned = false; this.odd = 0;
    if (!this.blank) return 'empty';
    const T = this.T + 6, nB = changed(difference(this.blank, rgb), T);
    if (nB < 260) { const had = this.darts.length; this.setBlank(rgb); return had ? 'pulled' : 'empty'; }
    const nR = this.darts.length ? changed(difference(this.ref, rgb), T) : 1e9;
    if (nR < nB * 0.6) { this.ref = makeRef(rgb); this.dirty = false; return 'same'; }
    return 'unknown';
  }
}
export { BOARD_ORDER };
