//! Finding the board in a camera picture and measuring where it is.
use crate::RAD;

pub type Pts = [(f64, f64); 4];
pub type Mat = [f64; 9];
const DOUBLE_OUT: f64 = 170.0;

/// Where the wires 5/20, 13/6, 17/3 and 8/11 meet the outer edge of the double ring.
fn cal_points() -> Pts {
    std::array::from_fn(|i| {
        let g = (-9.0 + i as f64 * 90.0) * RAD;
        (g.sin() * DOUBLE_OUT, g.cos() * DOUBLE_OUT)
    })
}
pub fn project(h: &Mat, x: f64, y: f64) -> (f64, f64) {
    let w = h[6] * x + h[7] * y + h[8];
    ((h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w)
}
fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|o| {
        let (i, j) = (o / 3, o % 3);
        a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j]
    })
}
/// The matrix that maps the calibration points onto these four points.
fn from_corners(src: &Pts, dst: &Pts) -> Option<Mat> {
    let mut m = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ((x, y), (u, v)) = (src[i], dst[i]);
        m[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        m[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }
    for c in 0..8 {
        let mut p = c;
        for r in c + 1..8 {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        if m[p][c].abs() < 1e-9 {
            return None;
        }
        m.swap(c, p);
        let top = m[c];
        for (r, row) in m.iter_mut().enumerate() {
            if r != c && row[c] != 0.0 {
                let f = row[c] / top[c];
                for k in c..9 {
                    row[k] -= f * top[k];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| if i < 8 { m[i][8] / m[i][i] } else { 1.0 }))
}

/// c = red(+)/green(-), l = brightness, about 0..1.
struct Signal {
    c: Vec<f32>,
    l: Vec<f32>,
    w: usize,
    h: usize,
    step: f64,
}
fn signals(d: &[u8], iw: usize, ih: usize, max: f64) -> Signal {
    let step = (iw.max(ih) as f64 / max).max(1.0);
    let (w, h) = ((iw as f64 / step).floor() as usize, (ih as f64 / step).floor() as usize);
    let bx = (step + 0.5).floor().max(1.0) as usize;
    let (mut c, mut l) = (vec![0f32; w * h], vec![0f32; w * h]);
    let n = (bx * bx) as f64;
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = ((x as f64 * step).floor() as usize, (y as f64 * step).floor() as usize);
            let mut t = [0u32; 3];
            for j in 0..bx {
                for i in 0..bx {
                    let o = ((sy + j).min(ih - 1) * iw + (sx + i).min(iw - 1)) * 4;
                    for k in 0..3 {
                        t[k] += u32::from(d[o + k]);
                    }
                }
            }
            let [r, g, b] = t.map(|v| f64::from(v) / n);
            let (s, i) = (r + g + b, y * w + x);
            c[i] = ((r - g) / (s + 60.0)) as f32;
            // orange/brown wood is "reddish" too: only count red that is clearly above both other channels
            if c[i] > 0.0 && r - b < (r - g) * 0.75 {
                c[i] = (f64::from(c[i]) * 0.4) as f32;
            }
            if c[i] > 0.0 && g - b > (r - g) * 0.6 {
                c[i] = (f64::from(c[i]) * 0.4) as f32;
            }
            l[i] = (s / 765.0) as f32;
        }
    }
    Signal { c, l, w, h, step }
}
fn soften(a: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut o = vec![0f32; a.len()];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let q = |i: usize| f64::from(a[i]);
            let s = q(i - w - 1) + q(i - w) + q(i - w + 1) + q(i - 1) + q(i) + q(i + 1) + q(i + w - 1) + q(i + w) + q(i + w + 1);
            o[i] = (s / 9.0) as f32;
        }
    }
    o
}

struct Sample {
    x: f64,
    y: f64,
    t: u8,
    v: f64,
}
/// Points of the ideal board with what we expect to see there: 0 coloured ring, 1 beside it, 2 bed.
struct Set {
    list: Vec<Sample>,
    n: [f64; 3],
    fine: bool,
}
fn samples(das: &[f64], rings: &[f64], outs: &[f64], beds: &[f64], fine: bool) -> Set {
    let mut list = vec![];
    for i in 0..20 {
        let red = if i % 2 == 0 { 1.0 } else { -1.0 }; // 20 is black with red rings, 1 is white with green rings
        for da in das {
            let (s, k) = ((f64::from(i) * 18.0 + da) * RAD).sin_cos();
            list.extend(rings.iter().map(|r| Sample { x: s * r, y: k * r, t: 0, v: red }));
            list.extend(outs.iter().map(|r| Sample { x: s * r, y: k * r, t: 1, v: 0.0 }));
            list.extend(beds.iter().map(|r| Sample { x: s * r, y: k * r, t: 2, v: -red }));
        }
        let (s, k) = (f64::from(i) * 18.0 * RAD).sin_cos();
        list.push(Sample { x: s * 3.0, y: k * 3.0, t: 0, v: 1.0 });
        list.push(Sample { x: s * 11.0, y: k * 11.0, t: 0, v: -1.0 });
    }
    let n = std::array::from_fn(|t| list.iter().filter(|s| usize::from(s.t) == t).count() as f64);
    Set { list, n, fine }
}
fn coarse() -> Set {
    samples(&[-7.0, -3.5, 0.0, 3.5, 7.0], &[100.5, 103.0, 105.5, 163.5, 166.0, 168.5], &[95.0, 111.0, 157.0, 175.0], &[40.0, 65.0, 85.0, 122.0, 145.0], false)
}
/// Close to the edges of every bed: a shift of half a millimetre already costs points.
fn fine() -> Set {
    samples(&[-8.1, -7.0, -4.0, 4.0, 7.0, 8.1], &[100.0, 106.0, 163.0, 169.0], &[97.4, 108.6, 160.4, 171.8], &[50.0, 75.0, 90.0, 115.0, 135.0, 152.0], true)
}

/// How well does the board drawn with `m` match the picture? About 0 = not at all, 1 = perfect.
fn board_score(sig: &Signal, m: &Mat, set: &Set) -> f64 {
    let (w, h, c, l) = (sig.w, sig.h, &sig.c[..], &sig.l[..]);
    let lim = if set.fine { 0.3 } else { 0.16 };
    let (mut ring, mut out, mut sl, mut sll, mut slv, mut sv, mut n) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for s in &set.list {
        let (px, py) = project(m, s.x, s.y);
        let (x, y) = if set.fine { (px.floor(), py.floor()) } else { ((px + 0.5).floor(), (py + 0.5).floor()) };
        if !(x >= 0.0 && y >= 0.0 && x < (w - 1) as f64 && y < (h - 1) as f64) {
            if s.t == 1 {
                out += 0.5;
            }
            continue;
        }
        let i = y as usize * w + x as usize;
        let (vc, vl) = if set.fine {
            let (fx, fy) = (px - x, py - y);
            let q = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
            let at = |a: &[f32]| f64::from(a[i]) * q[0] + f64::from(a[i + 1]) * q[1] + f64::from(a[i + w]) * q[2] + f64::from(a[i + w + 1]) * q[3];
            (at(c), at(l))
        } else {
            (f64::from(c[i]), f64::from(l[i]))
        };
        match s.t {
            0 => ring += (vc * s.v / lim).clamp(-1.0, 1.0),
            1 => out += (vc.abs() / lim).min(1.0),
            _ => {
                sl += vl;
                sll += vl * vl;
                slv += vl * s.v;
                sv += s.v;
                n += 1.0;
            }
        }
    }
    let mut bed = 0.0;
    if n > set.n[2] / 2.0 {
        let (ml, mv) = (sl / n, sv / n);
        let vl = sll / n - ml * ml;
        if vl > 1e-5 {
            bed = (slv / n - ml * mv) / (vl * (1.0 - mv * mv)).sqrt();
        }
    }
    0.55 * (ring / set.n[0]) - 0.2 * (out / set.n[1]) + 0.45 * bed * (n / set.n[2])
}

/// Pull the 4 corners onto the picture so the drawn board fits as well as possible.
fn refine(sig: &Signal, start: Pts, steps: &[f64], set: &Set) -> (Pts, f64) {
    let cal = cal_points();
    let mut best = start;
    let mut sc = from_corners(&cal, &best).map_or(-1.0, |m| board_score(sig, &m, set));
    for st in steps {
        for _ in 0..14 {
            let mut up = false;
            let (cx, cy) = (best.iter().map(|p| p.0).sum::<f64>() / 4.0, best.iter().map(|p| p.1).sum::<f64>() / 4.0);
            let rad = match (best[0].0 - cx).hypot(best[0].1 - cy) {
                0.0 => 1.0,
                r => r,
            };
            for sg in [*st, -*st] {
                let (z, g) = (1.0 + sg / rad, sg / rad);
                for mv in 0..12 {
                    let np: Pts = std::array::from_fn(|k| {
                        let (x, y) = best[k];
                        match mv {
                            0..=7 if mv / 2 != k => (x, y),
                            0..=7 if mv % 2 == 0 => (x + sg, y),
                            0..=7 => (x, y + sg),
                            8 => (x + sg, y),
                            9 => (x, y + sg),
                            10 => (cx + (x - cx) * z, cy + (y - cy) * z),
                            _ => (cx + (x - cx) - (y - cy) * g, cy + (y - cy) + (x - cx) * g),
                        }
                    });
                    if let Some(m) = from_corners(&cal, &np) {
                        let s = board_score(sig, &m, set);
                        if s > sc + 1e-5 {
                            sc = s;
                            best = np;
                            up = true;
                        }
                    }
                }
            }
            if !up {
                break;
            }
        }
    }
    (best, sc)
}

struct Ellipse {
    x: f64,
    y: f64,
    m: [f64; 3],
}
/// Normalised conic A x² + B xy + C y² + D x + E y = 1, trimmed least squares.
fn fit_ellipse(points: &[(f64, f64)]) -> Option<Ellipse> {
    let n = points.len() as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let sc = match (points.iter().map(|p| (p.0 - mx).powi(2) + (p.1 - my).powi(2)).sum::<f64>() / n).sqrt() {
        0.0 => 1.0,
        s => s,
    };
    let all: Vec<_> = points.iter().map(|p| ((p.0 - mx) / sc, (p.1 - my) / sc)).collect();
    let mut keep = all.clone();
    let mut k = [0.0; 5];
    for _ in 0..8 {
        let mut m = [[0.0f64; 6]; 5];
        for p in &keep {
            let v = [p.0 * p.0, p.0 * p.1, p.1 * p.1, p.0, p.1, 1.0];
            for i in 0..5 {
                for j in 0..6 {
                    m[i][j] += v[i] * v[j];
                }
            }
        }
        for c in 0..5 {
            let mut p = c;
            for r in c + 1..5 {
                if m[r][c].abs() > m[p][c].abs() {
                    p = r;
                }
            }
            if m[p][c].abs() < 1e-9 {
                return None;
            }
            m.swap(c, p);
            let top = m[c];
            for (r, row) in m.iter_mut().enumerate() {
                if r != c {
                    let f = row[c] / top[c];
                    for q in c..6 {
                        row[q] -= f * top[q];
                    }
                }
            }
        }
        k = std::array::from_fn(|i| m[i][5] / m[i][i]);
        let e: Vec<f64> = all.iter().map(|p| (k[0] * p.0 * p.0 + k[1] * p.0 * p.1 + k[2] * p.1 * p.1 + k[3] * p.0 + k[4] * p.1 - 1.0).abs()).collect();
        let mut s = e.clone();
        s.sort_by(f64::total_cmp);
        let cut = s[(all.len() as f64 * 0.72).floor() as usize] * 1.6 + 0.01;
        keep = all.iter().zip(&e).filter(|(_, e)| **e <= cut).map(|(p, _)| *p).collect();
        if keep.len() < 12 {
            return None;
        }
    }
    let [a, b, c, d, e] = k;
    let det = 4.0 * a * c - b * b;
    if det <= 1e-6 {
        return None;
    }
    let (x0, y0) = ((b * e - 2.0 * c * d) / det, (b * d - 2.0 * a * e) / det);
    let f = 1.0 + a * x0 * x0 + b * x0 * y0 + c * y0 * y0; // A dx² + B dxdy + C dy² = F
    if f <= 0.0 || a <= 0.0 {
        return None;
    }
    // shape matrix S = Q^-1 with Q = [[A,B/2],[B/2,C]]/F ; symmetric square root of S keeps "up" up
    let q = [a / f, b / 2.0 / f, c / f];
    let dq = q[0] * q[2] - q[1] * q[1];
    let s = [q[2] / dq, -q[1] / dq, q[0] / dq];
    let sd = (s[0] * s[2] - s[1] * s[1]).sqrt();
    let tr = (s[0] + s[2] + 2.0 * sd).sqrt();
    Some(Ellipse { x: x0 * sc + mx, y: y0 * sc + my, m: [(s[0] + sd) / tr * sc, s[1] / tr * sc, (s[2] + sd) / tr * sc] })
}

struct Best {
    s: f64,
    p: f64,
    q: f64,
    rot: f64,
    h: Mat,
    a: Mat,
}
/// The colour pattern repeats every 36°, so the 20 is taken as the bed closest to the top of the picture.
pub fn find_board(img: &[u8], iw: usize, ih: usize) -> Option<(Pts, f64)> {
    let sig = signals(img, iw, ih, 640.0);
    let (w, h) = (sig.w, sig.h);
    if w < 8 || h < 8 {
        return None;
    }
    let c = soften(&sig.c, w, h);
    // red and green close to each other: true for the rings, false for a red surround or a green plant
    let cell = ((w.min(h) as f64 / 40.0 + 0.5).floor() as usize).max(4);
    let (gw, gh) = (w.div_ceil(cell), h.div_ceil(cell));
    let (mut nr, mut ng) = (vec![0u32; gw * gh], vec![0u32; gw * gh]);
    for y in 0..h {
        for x in 0..w {
            let (v, o) = (f64::from(c[y * w + x]), (y / cell) * gw + x / cell);
            if v > 0.1 {
                nr[o] += 1;
            } else if v < -0.085 {
                ng[o] += 1;
            }
        }
    }
    let mut mixed = vec![false; gw * gh];
    let need = (cell * cell) as f64 * 0.12;
    let (mut xs, mut ys) = (vec![], vec![]);
    for y in 0..gh {
        for x in 0..gw {
            let (mut r, mut g) = (0u32, 0u32);
            for yy in y.saturating_sub(2)..(y + 3).min(gh) {
                for xx in x.saturating_sub(2)..(x + 3).min(gw) {
                    r += nr[yy * gw + xx];
                    g += ng[yy * gw + xx];
                }
            }
            let o = y * gw + x;
            if f64::from(r) > need && f64::from(g) > need {
                mixed[o] = true;
                if f64::from(nr[o] + ng[o]) > need / 2.0 {
                    xs.push(x);
                    ys.push(y);
                }
            }
        }
    }
    if xs.len() < 12 {
        return None;
    }
    let med = |a: &mut Vec<usize>| {
        a.sort_unstable();
        (a[a.len() >> 1] as f64 + 0.5) * cell as f64
    };
    let (mut cx, mut cy) = (med(&mut xs), med(&mut ys));
    let mut ell = None;
    for _ in 0..2 {
        let mut edge = vec![];
        for a in (0..360).step_by(3) {
            let (s, k) = (f64::from(a) * RAD).sin_cos();
            let (dx, dy) = (s, -k);
            let mut last = None;
            let mut r = 4.0;
            loop {
                let (x, y) = ((cx + dx * r + 0.5).floor(), (cy + dy * r + 0.5).floor());
                if !(x >= 1.0 && y >= 1.0 && x < (w - 1) as f64 && y < (h - 1) as f64) {
                    break;
                }
                let (xi, yi) = (x as usize, y as usize);
                let v = f64::from(c[yi * w + xi]);
                if (v > 0.1 || v < -0.085) && mixed[(yi / cell) * gw + xi / cell] {
                    last = Some((x, y));
                }
                r += 1.0;
            }
            edge.extend(last);
        }
        if edge.len() < 40 {
            return None;
        }
        let e = fit_ellipse(&edge)?;
        cx = e.x;
        cy = e.y;
        ell = Some(e);
    }
    let ell = ell?;
    // all homographies that map the double ring onto this ellipse: a rotation and a "boost" (the perspective part)
    let a0: Mat = [ell.m[0], -ell.m[1], ell.x, ell.m[1], -ell.m[2], ell.y, 0.0, 0.0, 1.0];
    let norm: Mat = [1.0 / DOUBLE_OUT, 0.0, 0.0, 0.0, 1.0 / DOUBLE_OUT, 0.0, 0.0, 0.0, 1.0];
    let set = coarse();
    let mut best = Best { s: -9.0, p: 0.0, q: 0.0, rot: 0.0, h: a0, a: a0 };
    let attempt = |best: &mut Best, a: &Mat, p: f64, q: f64, rot: f64| {
        let v = p.hypot(q);
        let g = 1.0 / (1.0 - v * v).sqrt();
        let (ux, uy) = if v != 0.0 { (p / v, q / v) } else { (1.0, 0.0) };
        let k = g - 1.0;
        let l = [1.0 + k * ux * ux, k * ux * uy, g * p, k * ux * uy, 1.0 + k * uy * uy, g * q, g * p, g * q, g];
        let (sn, cs) = (rot * RAD).sin_cos();
        let h = mul(&mul(a, &l), &mul(&[cs, -sn, 0.0, sn, cs, 0.0, 0.0, 0.0, 1.0], &norm));
        let s = board_score(&sig, &h, &set);
        if s > best.s {
            *best = Best { s, p, q, rot, h, a: *a };
        }
    };
    let range = |from: f64, to: f64, step: f64| std::iter::successors(Some(from), move |v| Some(v + step)).take_while(move |v| *v <= to);
    for p in range(-0.32, 0.321, 0.04) {
        for q in range(-0.32, 0.321, 0.04) {
            if p.hypot(q) < 0.4 {
                for r in (-18..18).step_by(3) {
                    attempt(&mut best, &a0, p, q, f64::from(r));
                }
            }
        }
    }
    // a coloured surround (or only the treble ring) was taken for the double ring: same centre, other sizes
    if best.s < 0.45 {
        for z in [0.5, 0.56, 0.62, 0.68, 0.74, 0.8, 0.87, 0.94, 1.08, 1.2, 1.4, 1.59] {
            let a: Mat = std::array::from_fn(|i| if i % 3 < 2 && i < 6 { a0[i] * z } else { a0[i] });
            for p in range(-0.24, 0.241, 0.06) {
                for q in range(-0.24, 0.241, 0.06) {
                    if p.hypot(q) < 0.3 {
                        for r in (-15..=15).step_by(5) {
                            attempt(&mut best, &a, p, q, f64::from(r));
                        }
                    }
                }
            }
        }
    }
    let (bp, bq, br, a) = (best.p, best.q, best.rot, best.a);
    for p in range(-0.03, 0.031, 0.01) {
        for q in range(-0.03, 0.031, 0.01) {
            for r in -2..=2 {
                attempt(&mut best, &a, bp + p, bq + q, br + f64::from(r));
            }
        }
    }
    let corners = cal_points().map(|p| project(&best.h, p.0, p.1));
    let (p, score) = refine(&sig, corners, &[6.0, 3.0, 1.5, 0.75, 0.35], &set);
    Some((p.map(|q| up(q, sig.step)), score))
}
fn up(p: (f64, f64), step: f64) -> (f64, f64) {
    ((p.0 + 0.5) * step - 0.5, (p.1 + 0.5) * step - 0.5)
}
fn down(p: (f64, f64), step: f64) -> (f64, f64) {
    ((p.0 + 0.5) / step - 0.5, (p.1 + 0.5) / step - 0.5)
}

/// Snap roughly placed corners (image pixels) onto the board.
pub fn snap(img: &[u8], w: usize, h: usize, p: Pts, steps: &[f64]) -> (Pts, f64) {
    let sig = signals(img, w, h, 960.0);
    let (r, _) = refine(&sig, p.map(|q| down(q, sig.step)), steps, &fine());
    let sc = from_corners(&cal_points(), &r).map_or(-1.0, |m| board_score(&sig, &m, &coarse()));
    (r.map(|q| up(q, sig.step)), sc)
}
pub fn score(img: &[u8], w: usize, h: usize, p: Pts) -> f64 {
    let sig = signals(img, w, h, 960.0);
    from_corners(&cal_points(), &p.map(|q| down(q, sig.step))).map_or(-1.0, |m| board_score(&sig, &m, &coarse()))
}
