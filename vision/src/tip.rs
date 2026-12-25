//! Where on its line does a dart enter the board? A very small neural network, trained on thousands of drawn darts.
//! It looks at the dart and its shadow along the line: thin point, barrel, bed colour, and where the shadow starts.
use crate::{darts::Diff, EXT, SIZE};

const FROM: i32 = -62;
const ROWS: usize = 178;
const LO: i32 = -34;
const HI: i32 = 46;
const NT: usize = 9;
const TB: [f64; NT + 1] = [-15.0, -9.5, -5.5, -3.0, -1.0, 1.0, 3.0, 5.5, 9.5, 15.0];
const NS: usize = 20;
const SB: [i32; NS + 1] = [-26, -19, -14, -10, -7, -5, -3, -1, 0, 2, 3, 5, 7, 10, 14, 19, 26, 34, 43, 54, 66];
const CH: usize = NT * 2 + 2;
const NIN: usize = NS * CH + 7;

/// Its size, its weights as signed bytes, and the scale of each of the five parts.
const H1: usize = 48;
const H2: usize = 12;
const SCALE: [f64; 5] = [0.0424294, 0.00593035, 0.00880255, 0.00582679, 0.00527327];
static WEIGHTS: &[u8] = include_bytes!("net.bin");

pub struct Net {
    w1: Vec<f32>,
    b1: Vec<f32>,
    w2: Vec<f32>,
    b2: Vec<f32>,
    w3: Vec<f32>,
}
impl Net {
    pub fn new() -> Net {
        let mut at = 0;
        let mut take = |n: usize, k: usize| {
            let r = WEIGHTS[at..at + n].iter().map(|b| (f64::from(*b as i8) * SCALE[k]) as f32).collect();
            at += n;
            r
        };
        Net { w1: take(NIN * H1, 0), b1: take(H1, 1), w2: take(H1 * H2, 2), b2: take(H2, 3), w3: take(H2, 4) }
    }
    /// How much does this look like the place where a dart is stuck?
    fn forward(&self, x: &[f32; NIN]) -> f64 {
        let leak = |v: f32| if v > 0.0 { v } else { v * 0.05 };
        let mut a = [0f32; H1];
        for j in 0..H1 {
            a[j] = leak(self.b1[j] + dot(&self.w1[j * NIN..(j + 1) * NIN], x));
        }
        let mut o = 0.0;
        for j in 0..H2 {
            o += f64::from(self.w3[j] * leak(self.b2[j] + dot(&self.w2[j * H1..(j + 1) * H1], &a[..H1])));
        }
        o
    }
}
/// Eight sums side by side: the compiler turns this into vector instructions.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut s = [0f32; 8];
    let ((ca, ra), (cb, rb)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let rest: f32 = ra.iter().zip(rb).map(|(x, y)| x * y).sum();
    for (x, y) in ca.iter().zip(cb) {
        for i in 0..8 {
            s[i] += x[i] * y[i];
        }
    }
    s.iter().sum::<f32>() + rest
}

/// Running sums of the picture along the line: dart and shadow in 9 strips, then brightness and colour of the bed.
fn strips(d: &Diff, ox: f64, oy: f64, dx: f64, dy: f64) -> Vec<f32> {
    let mut c = vec![0f32; (ROWS + 1) * CH];
    for i in 0..ROWS {
        let s = f64::from(FROM + i as i32);
        let (x, y) = (ox + dx * s, oy + dy * s);
        let mut o = [0f32; CH];
        for b in 0..NT {
            let (mut n, mut a, mut h) = (0.0, 0.0, 0.0);
            let mut t = TB[b] + 0.25;
            while t < TB[b + 1] {
                let (u, v) = ((x - dy * t + EXT) as i32, (EXT - y - dx * t) as i32);
                n += 1.0;
                t += 0.5;
                if u < 0 || v < 0 || u >= SIZE as i32 || v >= SIZE as i32 {
                    continue;
                }
                let p = v as usize * SIZE + u as usize;
                let r = (f64::from(d.raw[p]) / 45.0).min(1.0);
                match d.kind[p] {
                    0 => {}
                    1 => a += r,
                    _ => h += r,
                }
            }
            o[b] = (a / n) as f32;
            o[NT + b] = (h / n) as f32;
        }
        let (u, v) = (((x + EXT) as i32).clamp(0, SIZE as i32 - 1) as usize, ((EXT - y) as i32).clamp(0, SIZE as i32 - 1) as usize);
        let p = (v * SIZE + u) * 3;
        let [r, g, b] = [d.bed[p], d.bed[p + 1], d.bed[p + 2]].map(f64::from);
        o[NT * 2] = ((r + g + b) / 765.0) as f32;
        o[NT * 2 + 1] = ((r - g).abs() / 120.0).min(1.0) as f32;
        for k in 0..CH {
            c[(i + 1) * CH + k] = c[i * CH + k] + o[k];
        }
    }
    c
}
/// What the network sees when the tip is thought to be at s.
fn inputs(c: &[f32], s: i32, ex: &[f64; 6], x: &mut [f32; NIN], flip: bool) {
    for i in 0..NS {
        let row = |b: i32| (b + s - FROM).clamp(0, ROWS as i32) as usize;
        let (a, b) = (row(SB[i]), row(SB[i + 1]));
        let n = (b as f64 - a as f64).max(1.0);
        for k in 0..CH {
            let f = if flip && k < NT * 2 {
                if k < NT {
                    NT - 1 - k
                } else {
                    NT * 3 - 1 - k
                }
            } else {
                k
            };
            x[i * CH + k] = ((f64::from(c[b * CH + f]) - f64::from(c[a * CH + f])) / n) as f32;
        }
    }
    x[NS * CH] = (f64::from(s) / 20.0) as f32;
    for i in 0..6 {
        x[NS * CH + 1 + i] = if flip && i == 4 { -ex[i] } else { ex[i] } as f32;
    }
}
/// (where on the line the tip is, how sure 0..1 that it is right to about 4 mm)
pub fn find(net: &Net, d: &Diff, line: [f64; 4], ex: &[f64; 6]) -> (f64, f64) {
    let c = strips(d, line[0], line[1], line[2], line[3]);
    let mut x = [0f32; NIN];
    let l: Vec<f64> = (LO..=HI)
        .map(|s| {
            inputs(&c, s, ex, &mut x, false);
            let a = net.forward(&x);
            inputs(&c, s, ex, &mut x, true);
            (a + net.forward(&x)) / 2.0
        })
        .collect();
    let top = l.iter().fold(-1e9f64, |a, b| a.max(*b));
    let e: Vec<f64> = l.iter().map(|v| (v - top).exp()).collect();
    let z: f64 = e.iter().sum();
    let around = |i: usize| i.saturating_sub(4)..(i + 5).min(e.len());
    let (mut best, mut at) = (-1.0, 0);
    for i in 0..e.len() {
        let m: f64 = e[around(i)].iter().sum();
        if m > best {
            best = m;
            at = i;
        }
    }
    let (m, q) = around(at).fold((0.0, 0.0), |(m, q), j| (m + e[j], q + e[j] * j as f64));
    (f64::from(LO) + q / m, best / z)
}
