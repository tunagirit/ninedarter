// v1.2.5 camera scoring — four corners describe a flat picture, but a phone lens bends it a little: up to 2 mm on the board,
// a quarter of a double. Here the rings and wires are measured in the straightened picture and the rest is smoothed out.
const SIZE = 520, HALF = 259.5, DEG = 3, N = 10, SHIFT = 5;
const at = (im, x, y, k) => { const u = Math.max(0, Math.min(518.9, x + HALF)), v = Math.max(0, Math.min(518.9, HALF - y)), a = u | 0, b = v | 0, f = u - a, g = v - b, o = (b * SIZE + a) * 3 + k; return (im[o] * (1 - f) + im[o + 3] * f) * (1 - g) + (im[o + 1560] * (1 - f) + im[o + 1563] * f) * g; };

/** How far (d, mm) the rings and the wires between the beds are from where they should be: [{ x, y, nx, ny, d }] */
export function measure(im) {
  const C = (x, y) => { const r = at(im, x, y, 0), g = at(im, x, y, 1), b = at(im, x, y, 2); return (r - g) / (r + g + b + 60); }, L = (x, y) => (at(im, x, y, 0) + at(im, x, y, 1) + at(im, x, y, 2)) / 765, out = [];
  for (const R0 of [103, 166]) for (let s = 0; s < 20; s++) for (const da of [-5, 0, 5]) { // the middle of the coloured ring
    const a = ((s * 18 + da) * Math.PI) / 180, nx = Math.sin(a), ny = Math.cos(a), v = s % 2 ? -1 : 1, p = [];
    for (let r = -16; r <= 16; r += 0.5) p.push(C(nx * (R0 + r), ny * (R0 + r)) * v);
    let best = -9, c = 0; for (let i = 16; i <= 48; i++) { let q = 0; for (let j = -5; j <= 5; j++) q += p[i + j]; if (q > best) { best = q; c = i; } }
    best /= 11; const h = best / 2; let lo = c, hi = c; while (lo > 0 && p[lo] > h) lo--; while (hi < 64 && p[hi] > h) hi++;
    if (best < 0.1 || lo < 1 || hi > 63) continue;
    const e1 = lo + (h - p[lo]) / (p[lo + 1] - p[lo] || 1), e2 = hi - 1 + (p[hi - 1] - h) / (p[hi - 1] - p[hi] || 1), wide = (e2 - e1) / 2, d = ((e1 + e2) / 2 - 32) / 2;
    if (wide > 4 && wide < 15 && Math.abs(d) < 7) out.push({ x: nx * R0, y: ny * R0, nx, ny, d });
  }
  for (const R0 of [55, 75, 125, 145]) for (let s = 0; s < 20; s++) { // black meets white
    const a = ((s * 18 + 9) * Math.PI) / 180, sx = Math.sin(a), sy = Math.cos(a), nx = sy, ny = -sx, v = s % 2 ? -1 : 1; let best = -9, d = 0;
    for (let t = -7; t <= 7; t += 0.25) { let q = 0; for (let j = 1; j <= 5; j++) for (const r of [R0 - 4, R0, R0 + 4]) q += (L(sx * r + nx * (t + j), sy * r + ny * (t + j)) - L(sx * r + nx * (t - j), sy * r + ny * (t - j))) * v; if (q > best) { best = q; d = t; } }
    if (best > 1.2 && Math.abs(d) < 6.5) out.push({ x: sx * R0, y: sy * R0, nx, ny, d });
  }
  return out;
}
const basis = (x, y) => { const u = x / 170, v = y / 170, o = []; for (let i = 0; i <= DEG; i++) for (let j = 0; i + j <= DEG; j++) o.push(u ** i * v ** j); return o; };
/** Where the point (x, y) of the ideal board really is in the straightened picture: [dx, dy] */
export function bendAt(c, x, y) { const r = Math.hypot(x, y), k = r > 185 ? 185 / r : 1, b = basis(x * k, y * k); let X = 0, Y = 0; for (let i = 0; i < N; i++) { X += c[i] * b[i]; Y += c[N + i] * b[i]; } return [X, Y]; }
const left = (ms, c) => { const a = ms.map((m) => { const [X, Y] = c ? bendAt(c, m.x, m.y) : [0, 0]; return Math.abs(m.d - X * m.nx - Y * m.ny); }).sort((p, q) => p - q); return a.reduce((p, q) => p + Math.min(q, 4), 0) / a.length; };

/** The smooth correction for a straightened picture, or null when it is not clearly better than none. */
export function findBend(im) {
  const ms = measure(im); if (ms.length < 130) return null;
  let w = ms.map(() => 1), c = null; const n = N * 2, rows = ms.map((m) => { const b = basis(m.x, m.y); return [...b.map((v) => v * m.nx), ...b.map((v) => v * m.ny)]; });
  for (let it = 0; it < 6; it++) {
    const M = Array.from({ length: n }, (_, i) => { const r = new Float64Array(n + 1); r[i] = 0.3; return r; });
    ms.forEach((m, q) => { const r = rows[q]; for (let i = 0; i < n; i++) { for (let j = 0; j < n; j++) M[i][j] += w[q] * r[i] * r[j]; M[i][n] += w[q] * r[i] * m.d; } });
    for (let k = 0; k < n; k++) { let p = k; for (let r = k + 1; r < n; r++) if (Math.abs(M[r][k]) > Math.abs(M[p][k])) p = r; if (Math.abs(M[p][k]) < 1e-9) return null; [M[k], M[p]] = [M[p], M[k]]; for (let r = 0; r < n; r++) if (r !== k) { const f = M[r][k] / M[k][k]; for (let j = k; j <= n; j++) M[r][j] -= f * M[k][j]; } }
    c = M.map((r, i) => r[n] / r[i]);
    w = ms.map((m, q) => { let e = m.d; for (let i = 0; i < n; i++) e -= c[i] * rows[q][i]; e = Math.abs(e); return e < 1 ? 1 : 1 / (e * e); });
  }
  let far = 0; for (let a = 0; a < 360; a += 15) for (const r of [60, 120, 170]) far = Math.max(far, Math.hypot(...bendAt(c, Math.sin(a) * r, Math.cos(a) * r)));
  return far < SHIFT && left(ms, c) < left(ms, null) * 0.9 ? c : null;
}
