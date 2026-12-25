//! The straightened picture and what changed in it.
use crate::{bend::bend_at, board::project, u8c, EXT, N, SIZE};

pub fn build_map(h: &[f64; 9], bend: Option<&[f64; 20]>, mx: &mut [f32], my: &mut [f32]) -> [f64; 4] {
    let mut q = [1e9, 1e9, -1e9, -1e9f64];
    for j in 0..SIZE {
        for i in 0..SIZE {
            let (x, y) = (i as f64 + 0.5 - EXT, EXT - j as f64 - 0.5);
            let (px, py) = match bend {
                Some(b) => {
                    let (dx, dy) = bend_at(b, x, y);
                    project(h, x + dx, y + dy)
                }
                None => project(h, x, y),
            };
            let o = j * SIZE + i;
            mx[o] = px as f32;
            my[o] = py as f32;
            q = [q[0].min(px), q[1].min(py), q[2].max(px), q[3].max(py)];
        }
    }
    q
}

#[allow(clippy::too_many_arguments)]
pub fn warp(d: &[u8], w: usize, h: usize, mx: &[f32], my: &[f32], ox: f64, oy: f64, out: &mut [u8]) {
    let (rx, ry) = (w as f64 - 1.001, h as f64 - 1.001);
    let d = &d[..w * h * 4];
    for ((q, mx), my) in out.as_chunks_mut::<3>().0.iter_mut().zip(mx).zip(my) {
        let x = (f64::from(*mx) - ox).max(0.0).min(rx);
        let y = (f64::from(*my) - oy).max(0.0).min(ry);
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = ((x - xi as f64) as f32, (y - yi as f64) as f32);
        let a = (yi * w + xi) * 4;
        let (Some(p), Some(r)) = (d.get(a..a + 8), d.get(a + w * 4..a + w * 4 + 8)) else { continue };
        let (w00, w10, w01, w11) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
        for k in 0..3 {
            let v = f32::from(p[k]) * w00 + f32::from(p[k + 4]) * w10 + f32::from(r[k]) * w01 + f32::from(r[k + 4]) * w11;
            q[k] = v.round_ties_even() as u8;
        }
    }
}

/// The darkest and brightest value around each pixel, so a 1 px shake does not count as a change.
pub fn spread(rgb: &[u8], lo: &mut [u8], hi: &mut [u8]) {
    let s = SIZE * 3;
    let (mut tl, mut th) = (vec![0u8; N * 3], vec![0u8; N * 3]);
    for ((r, l), h) in rgb.chunks_exact(s).zip(tl.chunks_exact_mut(s)).zip(th.chunks_exact_mut(s)) {
        for o in 3..s - 3 {
            l[o] = r[o - 3].min(r[o]).min(r[o + 3]);
            h[o] = r[o - 3].max(r[o]).max(r[o + 3]);
        }
        for k in 0..3 {
            let e = s - 3 + k;
            l[k] = r[k].min(r[k + 3]);
            h[k] = r[k].max(r[k + 3]);
            l[e] = r[e].min(r[e - 3]);
            h[e] = r[e].max(r[e - 3]);
        }
    }
    for j in 0..SIZE {
        let (m, u, d) = (j * s, j.saturating_sub(1) * s, (j + 1).min(SIZE - 1) * s);
        let row = |a: &[u8], o: usize, f: fn(u8, u8) -> u8, out: &mut [u8]| {
            let (a0, a1, a2) = (&a[m..m + s], &a[u..u + s], &a[d..d + s]);
            for i in 0..s {
                out[o + i] = f(f(a0[i], a1[i]), a2[i]);
            }
        };
        row(&tl, m, u8::min, lo);
        row(&th, m, u8::max, hi);
    }
}

/// Where the middle of a histogram lies (n values, in steps of one).
fn middle(hist: &[u32], n: f64) -> f64 {
    let (mut s, mut i) = (0.0, 0);
    while s + f64::from(hist[i]) < n / 2.0 {
        s += f64::from(hist[i]);
        i += 1;
    }
    i as f64 - 0.5 + (n / 2.0 - s) / f64::from(hist[i])
}

/// Brightness change per channel, so clouds and auto exposure are ignored.
fn gain(rgb: &[u8], cur: &[u8], k: usize) -> f64 {
    let mut hist = [0u32; 400];
    let mut n = 0u32;
    for o in (k..cur.len()).step_by(63) {
        let r = rgb[o];
        if !(45..=245).contains(&r) || cur[o] > 250 {
            continue;
        }
        let v = (f64::from(cur[o]) / f64::from(r) * 100.0 + 0.5).floor() as usize;
        hist[v.min(399)] += 1;
        n += 1;
    }
    if n < 200 {
        return 1.0;
    }
    let m = middle(&hist, f64::from(n)) / 100.0;
    if m > 0.4 && m < 2.5 {
        m
    } else {
        1.0
    }
}

/// How the stored picture would look now, for every tone of every channel.
pub fn tones(rgb: &[u8], lo: &[u8], hi: &[u8], cur: &[u8], lut: &mut [f32]) {
    for k in 0..3 {
        let g = gain(rgb, cur, k);
        let mut hist = vec![[0u32; 256]; 16];
        let (mut sum, mut len) = ([0.0f64; 16], [0u32; 16]);
        for o in (k..cur.len()).step_by(15) {
            if hi[o] - lo[o] > 26 {
                continue;
            }
            let b = usize::from(rgb[o] >> 4);
            hist[b][usize::from(cur[o])] += 1;
            len[b] += 1;
            sum[b] += f64::from(rgb[o]);
        }
        let mut p: Vec<(f64, f64)> = vec![];
        for b in 0..16 {
            if len[b] < 150 {
                continue;
            }
            let n = f64::from(len[b]);
            let (x, y) = (sum[b] / n, middle(&hist[b], n));
            let e = x * g;
            p.push((x, (e * 0.7 - 12.0).max((e * 1.4 + 12.0).min(y))));
        }
        for i in 1..p.len() {
            p[i].1 = p[i].1.max(p[i - 1].1);
        }
        for v in 0..256 {
            let x = v as f64;
            lut[k * 256 + v] = match (p.iter().position(|q| q.0 >= x), p.last()) {
                (_, None) => x * g,
                (Some(0), _) => p[0].1 * (x / p[0].0.max(1.0)),
                (None, Some(l)) => 255f64.min(l.1 + (x - l.0) * g),
                (Some(i), _) => {
                    let ((x0, y0), (x1, y1)) = (p[i - 1], p[i]);
                    y0 + ((y1 - y0) * (x - x0)) / if x1 - x0 == 0.0 { 1.0 } else { x1 - x0 }
                }
            } as f32;
        }
    }
}

/// Amount of change per pixel; shadows are toned down. kind: 1 only a dart, 2 dart or shadow, 3 only a shadow.
#[allow(clippy::too_many_arguments)]
pub fn difference(rgb: &[u8], lo: &[u8], hi: &[u8], cur: &[u8], lut: &[f32], out: &mut [u8], raw: &mut [u8], kind: &mut [u8]) {
    let t = |k: usize, v: u8| f64::from(lut[k * 256 + usize::from(v)]);
    for p in 0..N {
        let o = p * 3;
        let c = [f64::from(cur[o]), f64::from(cur[o + 1]), f64::from(cur[o + 2])];
        let up = (c[0] - t(0, hi[o])).max(c[1] - t(1, hi[o + 1])).max(c[2] - t(2, hi[o + 2]));
        let dn = (t(0, lo[o]) - c[0]).max(t(1, lo[o + 1]) - c[1]).max(t(2, lo[o + 2]) - c[2]);
        let mut d = up.max(dn);
        raw[p] = 0;
        kind[p] = 0;
        if d > 6.0 {
            raw[p] = u8c(d);
            // light never gets brighter in a shadow
            let k = if up > 9.0 && up > dn * 0.2 { 1 } else { shadow_like([t(0, rgb[o]), t(1, rgb[o + 1]), t(2, rgb[o + 2])], c) };
            kind[p] = k;
            if k > 1 {
                d = (d * 0.3).min(if k == 3 { 8.0 } else { 14.0 });
            }
        }
        out[p] = u8c(d);
    }
}

/// Can this darker pixel be the same surface in the shadow? Phones raise the contrast, so dark channels lose much more
/// than bright ones: ln(now/before) = -a (1 + c (1 - v)^2), with c depending on the phone.
fn shadow_like(a: [f64; 3], b: [f64; 3]) -> u8 {
    let max = a[0].max(a[1]).max(a[2]);
    let now = b[0].max(b[1]).max(b[2]);
    if max < 75.0 {
        return if now < max * 0.5 { 3 } else { 2 }; // black bed: much darker than black is only a shadow
    }
    let mut lost = [0.0; 3];
    for k in 0..3 {
        if a[k] > 45.0 {
            lost[k] = -(b[k].max(1.0) / a[k]).ln();
        }
    }
    let mut best = 1e9f64;
    for c in [0.0, 3.0, 6.0] {
        let f = a.map(|v| 1.0 + c * (1.0 - v / 255.0) * (1.0 - v / 255.0));
        let (mut n, mut m) = (0.0, 0.0);
        for k in 0..3 {
            if a[k] > 45.0 {
                n += lost[k] * f[k] * a[k];
                m += f[k] * f[k] * a[k];
            }
        }
        let q = n / m;
        let e = (0..3).fold(0.0f64, |e, k| e.max((b[k] - a[k] * (-q * f[k]).exp()).abs()));
        best = best.min(e);
    }
    if best > 22.0 {
        return 1;
    }
    let sat = max - a[0].min(a[1]).min(a[2]);
    if sat > 110.0 && now < max * 0.75 {
        3
    } else {
        2
    } // red and green beds keep their colour only in a shadow
}
