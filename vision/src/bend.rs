//! Four corners describe a flat picture, but a phone lens bends it a little. The rings and wires are measured in the
//! straightened picture and the rest is smoothed out.
use crate::SIZE;
use std::f64::consts::PI;

const HALF: f64 = 259.5;
const N: usize = 10;

fn at(im: &[u8], x: f64, y: f64, k: usize) -> f64 {
    let (u, v) = ((x + HALF).clamp(0.0, 518.9), (HALF - y).clamp(0.0, 518.9));
    let (a, b) = (u as usize, v as usize);
    let (f, g) = (u - a as f64, v - b as f64);
    let o = (b * SIZE + a) * 3 + k;
    let p = |o: usize| f64::from(im[o]);
    (p(o) * (1.0 - f) + p(o + 3) * f) * (1.0 - g) + (p(o + 1560) * (1.0 - f) + p(o + 1563) * f) * g
}
struct Mark {
    x: f64,
    y: f64,
    nx: f64,
    ny: f64,
    d: f64,
}
/// How far (d, mm) the rings and the wires between the beds are from where they should be.
fn measure(im: &[u8]) -> Vec<Mark> {
    let colour = |x: f64, y: f64| {
        let (r, g, b) = (at(im, x, y, 0), at(im, x, y, 1), at(im, x, y, 2));
        (r - g) / (r + g + b + 60.0)
    };
    let light = |x: f64, y: f64| (at(im, x, y, 0) + at(im, x, y, 1) + at(im, x, y, 2)) / 765.0;
    let mut out = vec![];
    for r0 in [103.0, 166.0] {
        for s in 0..20 {
            for da in [-5.0, 0.0, 5.0] {
                // the middle of the coloured ring
                let (nx, ny) = ((f64::from(s) * 18.0 + da) * PI / 180.0).sin_cos();
                let v = if s % 2 == 1 { -1.0 } else { 1.0 };
                let p: Vec<f64> = (0..65).map(|i| r0 - 16.0 + f64::from(i) * 0.5).map(|r| colour(nx * r, ny * r) * v).collect();
                let (mut best, mut c) = (-9.0, 0);
                for i in 16..=48 {
                    let q: f64 = p[i - 5..=i + 5].iter().sum();
                    if q > best {
                        best = q;
                        c = i;
                    }
                }
                best /= 11.0;
                let h = best / 2.0;
                let (mut lo, mut hi) = (c, c);
                while lo > 0 && p[lo] > h {
                    lo -= 1;
                }
                while hi < 64 && p[hi] > h {
                    hi += 1;
                }
                if best < 0.1 || lo < 1 || hi > 63 {
                    continue;
                }
                let div = |v: f64| if v == 0.0 { 1.0 } else { v };
                let e1 = lo as f64 + (h - p[lo]) / div(p[lo + 1] - p[lo]);
                let e2 = hi as f64 - 1.0 + (p[hi - 1] - h) / div(p[hi - 1] - p[hi]);
                let (wide, d) = ((e2 - e1) / 2.0, ((e1 + e2) / 2.0 - 32.0) / 2.0);
                if wide > 4.0 && wide < 15.0 && d.abs() < 7.0 {
                    out.push(Mark { x: nx * r0, y: ny * r0, nx, ny, d });
                }
            }
        }
    }
    for r0 in [55.0, 75.0, 125.0, 145.0] {
        for s in 0..20 {
            // black meets white
            let (sx, sy) = ((f64::from(s) * 18.0 + 9.0) * PI / 180.0).sin_cos();
            let (nx, ny) = (sy, -sx);
            let v = if s % 2 == 1 { -1.0 } else { 1.0 };
            // the same places are needed again and again: every quarter millimetre from -12 to 12
            let line: Vec<f64> = (0..=96)
                .map(|i| f64::from(i) * 0.25 - 12.0)
                .map(|t| [r0 - 4.0, r0, r0 + 4.0].iter().map(|r| light(sx * r + nx * t, sy * r + ny * t)).sum())
                .collect();
            let (mut best, mut d) = (-9.0, 0.0);
            for i in 0..=56usize {
                let mid = i + 20;
                let q: f64 = (1..=5).map(|j| (line[mid + j * 4] - line[mid - j * 4]) * v).sum();
                if q > best {
                    best = q;
                    d = i as f64 * 0.25 - 7.0;
                }
            }
            if best > 1.2 && f64::abs(d) < 6.5 {
                out.push(Mark { x: sx * r0, y: sy * r0, nx, ny, d });
            }
        }
    }
    out
}
fn basis(x: f64, y: f64) -> [f64; N] {
    let (u, v) = (x / 170.0, y / 170.0);
    [1.0, v, v * v, v * v * v, u, u * v, u * v * v, u * u, u * u * v, u * u * u]
}
/// Where the point (x, y) of the ideal board really is in the straightened picture: (dx, dy)
pub fn bend_at(c: &[f64; 20], x: f64, y: f64) -> (f64, f64) {
    let r = x.hypot(y);
    let k = if r > 185.0 { 185.0 / r } else { 1.0 };
    let b = basis(x * k, y * k);
    (0..N).fold((0.0, 0.0), |a, i| (a.0 + c[i] * b[i], a.1 + c[N + i] * b[i]))
}
fn left(ms: &[Mark], c: Option<&[f64; 20]>) -> f64 {
    let t: f64 = ms
        .iter()
        .map(|m| {
            let (x, y) = c.map_or((0.0, 0.0), |c| bend_at(c, m.x, m.y));
            (m.d - x * m.nx - y * m.ny).abs().min(4.0)
        })
        .sum();
    t / ms.len() as f64
}
/// The smooth correction, or None when it is not clearly better than none.
pub fn find(im: &[u8]) -> Option<[f64; 20]> {
    let ms = measure(im);
    if ms.len() < 130 {
        return None;
    }
    let rows: Vec<[f64; 20]> = ms
        .iter()
        .map(|m| {
            let b = basis(m.x, m.y);
            std::array::from_fn(|i| if i < N { b[i] * m.nx } else { b[i - N] * m.ny })
        })
        .collect();
    let mut w = vec![1.0; ms.len()];
    let mut c = [0.0; 20];
    for _ in 0..6 {
        let mut m = [[0.0f64; 21]; 20];
        for (i, r) in m.iter_mut().enumerate() {
            r[i] = 0.3;
        }
        for ((mark, r), w) in ms.iter().zip(&rows).zip(&w) {
            for i in 0..20 {
                for j in 0..20 {
                    m[i][j] += w * r[i] * r[j];
                }
                m[i][20] += w * r[i] * mark.d;
            }
        }
        for k in 0..20 {
            let mut p = k;
            for r in k + 1..20 {
                if m[r][k].abs() > m[p][k].abs() {
                    p = r;
                }
            }
            if m[p][k].abs() < 1e-9 {
                return None;
            }
            m.swap(k, p);
            let top = m[k];
            for (r, row) in m.iter_mut().enumerate() {
                if r != k {
                    let f = row[k] / top[k];
                    for j in k..21 {
                        row[j] -= f * top[j];
                    }
                }
            }
        }
        c = std::array::from_fn(|i| m[i][20] / m[i][i]);
        for ((mark, r), w) in ms.iter().zip(&rows).zip(&mut w) {
            let e = (0..20).fold(mark.d, |e, i| e - c[i] * r[i]).abs();
            *w = if e < 1.0 { 1.0 } else { 1.0 / (e * e) };
        }
    }
    let mut far = 0f64;
    for a in (0..360).step_by(15) {
        let (s, k) = f64::from(a).sin_cos();
        for r in [60.0, 120.0, 170.0] {
            let (x, y) = bend_at(&c, s * r, k * r);
            far = far.max(x.hypot(y));
        }
    }
    (far < 5.0 && left(&ms, Some(&c)) < left(&ms, None) * 0.9).then_some(c)
}
