//! Finding darts: a model of the dart AND its shadow is laid over the changed pixels.
//! The camera sees a point l mm in front of the board pushed away from the camera's foot point; a lamp pushes the shadow
//! away from the lamp in the same way. Dart and shadow therefore meet in one place only: where the dart is stuck.
use crate::{tip, EXT, N, RAD, SIZE};

const DART: f64 = 148.0;
const FAR: f64 = 1e5; // a lamp is far away: only its direction counts
const S: i32 = SIZE as i32;

pub struct Diff<'a> {
    pub raw: &'a [u8],
    pub kind: &'a [u8],
    pub bed: &'a [u8],
}
/// What is known before looking: the camera, the learned correction, and what earlier darts taught.
pub struct Look {
    pub fx: f64,
    pub fy: f64,
    pub h: f64,
    pub h0: f64,
    pub t: f64,
    pub size: f64,
    pub lights: Vec<(f64, f64)>,
}
pub struct Found {
    /// x, y, k, dir x, dir y, len, n, support, body, has light, light x, light y, size, p, hidden, clear
    pub numbers: [f64; 16],
    pub px: Vec<u32>,
    pub cover: Vec<u32>,
}

/// A slice of the dart l mm away from its point: places beside the axis, their worth, and where the rim is.
#[derive(Clone, Copy)]
struct Row {
    l: f64,
    ts: &'static [f64],
    w: f64,
    rim: f64,
}
struct Models {
    full: Vec<Row>,
    rough: Vec<Row>,
    haze: Vec<Row>,
}
fn models() -> Models {
    let row = |l: f64, ts: &'static [f64], w: f64, rim: f64| Row { l, ts, w: w / ts.len() as f64, rim };
    let (mut full, mut rough) = (vec![], vec![]);
    for i in 1..=49 {
        let l = f64::from(i * 3);
        let s = if l < 25.0 {
            row(l, &[0.0], 0.9, 4.0)
        } else if l < 72.0 {
            row(l, &[-2.4, 0.0, 2.4], 1.7, 6.8)
        } else if l < 106.0 {
            row(l, &[-1.2, 1.2], 1.0, 6.0)
        } else {
            row(l, &[-13.0, -8.0, -3.0, 3.0, 8.0, 13.0], 1.6, 0.0)
        };
        full.push(s);
        if i % 2 == 1 {
            rough.push(if l < 106.0 { Row { ts: &[0.0], w: s.w * s.ts.len() as f64, ..s } } else { Row { ts: &[-7.0, 0.0, 7.0], w: s.w * 2.0, ..s } });
        }
    }
    let haze = full.iter().filter(|s| s.l > 6.0).copied().collect();
    Models { full, rough, haze }
}

/// What a pixel is worth when the dart (d) or the shadow (h) is laid over it; c = how clearly it changed.
pub struct Weights {
    d: Vec<f32>,
    h: Vec<f32>,
    c: Vec<f32>,
    seen: Vec<u32>,
    stamp: u32,
    models: Models,
}
impl Weights {
    pub fn new() -> Self {
        Weights { d: vec![0.0; N], h: vec![0.0; N], c: vec![0.0; N], seen: vec![0; N], stamp: 0, models: models() }
    }
    fn fill(&mut self, diff: &Diff, t: f64, taken: Option<&[u8]>) {
        // the same for every pixel with the same change and kind
        let mut lut = [[(0f32, 0f32, 0f32); 256]; 4];
        for (k, l) in lut.iter_mut().enumerate() {
            let (d, h) = [(-0.55, 1.0), (1.0, -0.1), (0.72, 0.6), (-0.55, 1.0)][k];
            for (v, e) in l.iter_mut().enumerate() {
                let c = ((v as f64 - t * 0.4) / (t * 0.6)).clamp(0.0, 1.0);
                *e = ((c * d - (1.0 - c) * 0.42) as f32, (c * h - (1.0 - c) * 0.4) as f32, c as f32);
            }
        }
        for p in 0..N {
            (self.d[p], self.h[p], self.c[p]) = lut[usize::from(diff.kind[p] & 3)][usize::from(diff.raw[p])];
        }
        if let Some(q) = taken {
            for p in 0..N {
                if q[p] != 0 && self.c[p] < 0.6 {
                    self.d[p] = 0.0; // an older dart stands here: the new one may be behind it
                    self.h[p] = 0.0;
                }
            }
        }
    }
}

/// A dart: point (x, y), lean (tx, ty), size k, and how its shadow leans differently (sx, sy). s = how well it fits.
#[derive(Clone, Copy)]
struct Model {
    x: f64,
    y: f64,
    tx: f64,
    ty: f64,
    k: f64,
    sx: f64,
    sy: f64,
    s: f64,
}
impl Model {
    fn lit(&self) -> bool {
        self.sx != 0.0 || self.sy != 0.0
    }
    /// From the point to the end of the flight, as seen from (fx, fy, h).
    fn axis(&self, l: &Look) -> (f64, f64, f64) {
        let len = DART * self.k;
        let q = l.h / (l.h - len);
        let ex = l.fx + (self.x + self.tx * len - l.fx) * q - self.x;
        let ey = l.fy + (self.y + self.ty * len - l.fy) * q - self.y;
        (ex, ey, nonzero((ex * ex + ey * ey).sqrt()))
    }
}
fn nonzero(v: f64) -> f64 {
    if v == 0.0 {
        1.0
    } else {
        v
    }
}
#[inline(always)]
fn at(u: i32, v: i32) -> Option<usize> {
    (u >= 0 && v >= 0 && u < S && v < S).then(|| v as usize * SIZE + u as usize)
}

/// Worth of a body standing at the model's place, seen from the camera.
fn lay(w: &[f32], rows: &[Row], m: &Model, look: &Look, rim_w: f64) -> f64 {
    let (fx, fy, h) = (look.fx, look.fy, look.h);
    let (ex, ey, len) = m.axis(look);
    let (nx, ny) = (-ey / len, ex / len);
    let mut s = 0.0;
    for r in rows {
        let l = r.l * m.k;
        let z = h / (h - l);
        let x = fx + (m.x + m.tx * l - fx) * z + EXT;
        let y = EXT - fy - (m.y + m.ty * l - fy) * z;
        for t in r.ts {
            let t = t * z;
            s += at((x + nx * t) as i32, (y - ny * t) as i32).map_or(-0.1, |p| f64::from(w[p])) * r.w;
        }
        if rim_w != 0.0 && r.rim != 0.0 {
            for t in [-r.rim * z, r.rim * z] {
                if let Some(p) = at((x + nx * t) as i32, (y - ny * t) as i32) {
                    let v = f64::from(w[p]);
                    if v > 0.0 {
                        s -= rim_w * v;
                    }
                }
            }
        }
    }
    s * len / 100.0 // worth per covered length: squeezing the model into a flight does not pay
}
/// Worth of the shadow: like lay(), but what the dart itself already explains is not counted twice.
fn lay_shadow(w: &[f32], rows: &[Row], m: &Model, axis: (f64, f64, f64), tx: f64, ty: f64) -> f64 {
    let (ex, ey, len) = axis;
    let (ax, ay) = (ex / len, ey / len);
    let sl = nonzero((tx * tx + ty * ty).sqrt());
    let (nx, ny) = (-ty / sl, tx / sl);
    let mut s = 0.0;
    for r in rows {
        let l = r.l * m.k;
        for t in r.ts {
            let (x, y) = (tx * l + nx * t, ty * l + ny * t);
            let a = (x * ax + y * ay) / len;
            let d = (x * ay - y * ax).abs();
            if a > -0.03 && a < 1.08 && d < if a < 0.62 { 5.5 } else { 19.0 } {
                continue;
            }
            if let Some(p) = at((m.x + x + EXT) as i32, (EXT - m.y - y) as i32) {
                s += f64::from(w[p]) * r.w;
            }
        }
    }
    s * (sl * DART * m.k) / 100.0
}
fn prior(tx: f64, ty: f64) -> f64 {
    2.5 * ((tx / 0.22).powi(2) + ((ty - 0.09) / 0.22).powi(2))
}
fn total(w: &Weights, look: &Look, m: &Model) -> f64 {
    let a = lay(&w.d, &w.models.full, m, look, 0.35) - prior(m.tx, m.ty) - ((m.k - look.size) / 0.07).powi(2) * 1.2;
    let b = if m.lit() { lay_shadow(&w.h, &w.models.haze, m, m.axis(look), m.tx + m.sx, m.ty + m.sy) } else { 0.0 };
    a + b.max(0.0) * 0.8
}

/// Move the model in small steps as long as that fits better.
fn climb(w: &Weights, look: &Look, mut m: Model, steps: &[f64]) -> Model {
    for &q in steps {
        for _ in 0..6 {
            let mut better = false;
            let (ex, ey, l) = m.axis(look);
            let (ax, ay, u) = (ex / l, ey / l, q / (DART * m.k));
            let mut tries = [[0.0; 7]; 24]; // x, y, tx, ty, sx, sy, k
            for (i, (f, v)) in [(0, q), (1, q), (2, u), (3, u), (4, u * 1.5), (5, u * 1.5), (6, q * 0.006)].into_iter().enumerate() {
                tries[i * 2][f] = v;
                tries[i * 2 + 1][f] = -v;
            }
            // slide the tip along the dart while the flight stays where it is, or keep the shadow's end too
            for (i, e) in [1.0, -1.0, 2.0, -2.0].into_iter().enumerate() {
                tries[14 + i * 2] = [ax * q * e, ay * q * e, -ax * u * e, -ay * u * e, 0.0, 0.0, 0.0];
                tries[15 + i * 2] = [ax * q * e, ay * q * e, 0.0, 0.0, 0.0, 0.0, 0.0];
            }
            tries[22] = [-ay * q, ax * q, ay * u, -ax * u, 0.0, 0.0, 0.0];
            tries[23] = [ay * q, -ax * q, -ay * u, ax * u, 0.0, 0.0, 0.0];
            for (i, d) in tries.iter().enumerate() {
                if !m.lit() && (8..12).contains(&i) {
                    continue;
                }
                let mut o = Model { x: m.x + d[0], y: m.y + d[1], tx: m.tx + d[2], ty: m.ty + d[3], sx: m.sx + d[4], sy: m.sy + d[5], k: m.k + d[6], s: 0.0 };
                if o.k < 0.86 || o.k > 1.12 {
                    continue;
                }
                o.s = total(w, look, &o);
                if o.s > m.s + 1e-6 {
                    m = o;
                    better = true;
                }
            }
            if !better {
                break;
            }
        }
    }
    m
}

/// The model is right to a few millimetres; now the exact line through point and barrel, and the exact place of the tip on it.
/// Returns x, y, direction x and y, and how sure.
fn exact(diff: &Diff, w: &Weights, m: &Model, dir: (f64, f64), len: f64, look: &Look, net: &tip::Net) -> [f64; 5] {
    let (mut ox, mut oy, (mut dx, mut dy)) = (m.x, m.y, dir);
    let (sx, sy, lit) = (m.tx + m.sx, m.ty + m.sy, m.lit());
    let sl = nonzero(sx.hypot(sy));
    let val = |x: f64, y: f64| {
        let Some(p) = at((x + EXT) as i32, (EXT - y) as i32) else { return 0.0 };
        let c = f64::from(w.c[p]);
        match diff.kind[p] {
            3 => 0.0,
            2 if lit => {
                // what may be shadow counts less on the shadow's side
                let (x, y) = (x - m.x, y - m.y);
                let (a, t) = ((x * sx + y * sy) / sl, (x * sy - y * sx).abs() / sl);
                if a > 0.0 && t < 6.0 {
                    c * 0.3
                } else {
                    c
                }
            }
            _ => c,
        }
    };
    for it in 0..3 {
        let (mut n, mut a, mut b, mut c, mut d) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let lim = if it > 0 { 4.5 } else { 6.0 };
        let mut s = 1.0;
        while s < len * 0.62 {
            let (mut v, mut q) = (0.0, 0.0);
            let mut t = -lim;
            while t <= lim {
                let g = val(ox + dx * s - dy * t, oy + dy * s + dx * t);
                v += g;
                q += g * t;
                t += 0.5;
            }
            if v >= 1.5 {
                q /= v;
                let g = v.min(6.0);
                n += g;
                a += g * s;
                b += g * q;
                c += g * s * s;
                d += g * s * q;
            }
            s += 1.5;
        }
        let q = n * c - a * a;
        if n < 15.0 || q < 1e-6 {
            break;
        }
        let slope = ((n * d - a * b) / q).clamp(-0.1, 0.1);
        let ic = ((b - slope * a) / n).clamp(-3.0, 3.0);
        ox -= dy * ic;
        oy += dx * ic;
        let (nx, ny) = (dx - dy * slope, dy + dx * slope);
        let l = nx.hypot(ny);
        dx = nx / l;
        dy = ny / l;
    }
    // where on this line the dart enters the board: tip.rs
    let (x, y) = if lit { (sx, sy) } else { (0.0, 0.0) };
    let ex = [len / (DART * m.k), len / 150.0, (m.x - look.fx).hypot(m.y - look.fy) / look.h, x * dx + y * dy, -x * dy + y * dx, f64::from(u8::from(lit))];
    let (s, p) = tip::find(net, diff, [ox, oy, dx, dy], &ex);
    [ox + dx * s, oy + dy * s, dx, dy, p]
}

#[allow(clippy::too_many_arguments)]
/// Every changed pixel along a body that leans (tx, ty), seen from g.
fn paint_over(w: &mut Weights, diff: &Diff, t: f64, m: &Model, tx: f64, ty: f64, g: (f64, f64, f64), list: &mut Vec<u32>) {
    w.stamp += 1;
    for i in 0..81 {
        let l = f64::from(i) * 2.0 - 4.0;
        let a = l * m.k;
        let q = g.2 / (g.2 - a);
        let x = g.0 + (m.x + tx * a - g.0) * q + EXT;
        let y = EXT - g.1 - (m.y + ty * a - g.1) * q;
        let r = if l < 30.0 {
            5.0
        } else if l < 100.0 {
            7.0
        } else {
            24.0
        };
        let range = |c: f64| (c - r).ceil().max(0.0) as usize..(c + r).ceil().clamp(0.0, SIZE as f64) as usize;
        for v in range(y) {
            for u in range(x) {
                let p = v * SIZE + u;
                if w.seen[p] != w.stamp && (u as f64 - x).powi(2) + (v as f64 - y).powi(2) < r * r {
                    w.seen[p] = w.stamp;
                    if f64::from(diff.raw[p]) > t * 0.4 {
                        list.push(p as u32);
                    }
                }
            }
        }
    }
}

const TOP: usize = 40;
/// Keep the best places, but not twice almost the same one.
fn keep(top: &mut Vec<Model>, e: Model) {
    if top.len() >= TOP && e.s <= top[top.len() - 1].s {
        return;
    }
    if let Some(i) = top.iter().position(|o| (o.x - e.x).hypot(o.y - e.y) < 5.0 && (o.tx - e.tx).abs() + (o.ty - e.ty).abs() < 0.1) {
        if top[i].s >= e.s {
            return;
        }
        top.remove(i);
    }
    let i = top.partition_point(|o| o.s >= e.s);
    top.insert(i, e);
    top.truncate(TOP);
}

fn find_one(diff: &Diff, w: &mut Weights, look: &Look, taken: Option<&[u8]>, net: &tip::Net) -> Option<Found> {
    // rough places: every 4 mm with something changed close by
    const CELL: usize = 4;
    const NC: usize = SIZE / CELL;
    let mut cells = vec![0u32; NC * NC];
    let mut mass = 0;
    for (j, line) in w.c.as_chunks::<SIZE>().0.iter().enumerate() {
        for (i, c) in line.iter().enumerate() {
            if *c > 0.5 {
                mass += 1;
                cells[j / CELL * NC + i / CELL] += 1;
            }
        }
    }
    if mass < 60 {
        return None;
    }
    let leans = |from: f64, to: f64| std::iter::successors(Some(from), |v| Some(v + 0.07)).take_while(move |v| *v < to);
    let mut top = vec![];
    for j in 1..NC - 1 {
        for i in 1..NC - 1 {
            let near: u32 = (j - 1..j + 2).map(|b| cells[b * NC + i - 1..b * NC + i + 2].iter().sum::<u32>()).sum();
            let (x, y) = ((i as f64 + 0.5) * 4.0 - EXT, EXT - (j as f64 + 0.5) * 4.0);
            if near < 4 || x.hypot(y) > 232.0 {
                continue;
            }
            for ty in leans(-0.26, 0.45) {
                for tx in leans(-0.35, 0.36) {
                    let mut m = Model { x, y, tx, ty, k: 1.0, sx: 0.0, sy: 0.0, s: 0.0 };
                    m.s = lay(&w.d, &w.models.rough, &m, look, 0.0) - prior(tx, ty);
                    keep(&mut top, m);
                }
            }
        }
    }
    if top.is_empty() {
        return None;
    }
    // the shadow that fits best to each of them
    let mut lights = vec![];
    for m in [0.12, 0.25, 0.4, 0.6, 0.85, 1.15] {
        for a in 0..24 {
            let (s, c) = (f64::from(a) * 15.0 * RAD).sin_cos();
            lights.push((c * m, s * m, 0.0));
        }
    }
    lights.extend(look.lights.iter().map(|l| (l.0, l.1, 5.0)));
    for m in &mut top {
        let (mut b, axis) = (1.0, m.axis(look));
        let at = *m;
        for (x, y, plus) in &lights {
            let v = lay_shadow(&w.h, &w.models.rough, &at, axis, at.tx + x, at.ty + y) + plus;
            if v > b {
                b = v;
                m.sx = *x;
                m.sy = *y;
            }
        }
        m.s = total(w, look, m);
    }
    top.sort_by(|a, b| b.s.total_cmp(&a.s));
    top.truncate(14);
    // fine fit
    let far = |a: &Model, b: &Model| (a.x - b.x).hypot(a.y - b.y) > 9.0;
    let (mut best, mut second): (Option<Model>, Option<Model>) = (None, None);
    for c in top {
        let m = climb(w, look, c, &[6.0, 3.0]);
        match best {
            Some(b) if m.s <= b.s => {
                if far(&b, &m) && second.is_none_or(|s| m.s > s.s) {
                    second = Some(m);
                }
            }
            _ => {
                if let Some(b) = best.filter(|b| far(b, &m)) {
                    second = Some(b);
                }
                best = Some(m);
            }
        }
    }
    let mut best = climb(w, look, best?, &[2.0, 1.0, 0.5]);
    let body = lay(&w.d, &w.models.full, &best, look, 0.0);
    if body < 14.0 {
        return None;
    }
    // direction of the dart in the picture
    let (ex, ey, len) = best.axis(look);
    // every pixel that belongs to the dart (px) or to its shadow (cover = both)
    let mut px = vec![];
    paint_over(w, diff, look.t, &best, best.tx, best.ty, (look.fx, look.fy, look.h), &mut px);
    let strong = px.iter().filter(|p| f64::from(diff.raw[**p as usize]) >= look.t && diff.kind[**p as usize] != 3).count();
    if strong < 60 {
        return None;
    }
    let mut cover = px.clone();
    if best.lit() {
        paint_over(w, diff, look.t, &best, best.tx + best.sx, best.ty + best.sy, (0.0, 0.0, FAR), &mut cover);
    }
    let [x, y, dx, dy, p] = exact(diff, w, &best, (ex / len, ey / len), len, look, net);
    best.x = x;
    best.y = y;
    let kk = (x - look.fx).hypot(y - look.fy) / look.h;
    let off = look.h0 * kk;
    let hidden = taken.is_some_and(|q| {
        let (u, v) = ((x + dx * 3.0 + EXT + 0.5).floor() as i32, (EXT - y - dy * 3.0 + 0.5).floor() as i32);
        (-3..=3).any(|j| (-3..=3).any(|i| at(u + i, v + j).is_some_and(|p| q[p] != 0)))
    });
    let clear = second.is_none_or(|s| s.s < best.s * 0.9);
    let f = |b: bool| f64::from(u8::from(b));
    let numbers = [x - dx * off, y - dy * off, kk, dx, dy, len, strong as f64, best.s, body, f(best.lit()), best.sx, best.sy, best.k, p, f(hidden), f(clear)];
    Some(Found { numbers, px, cover })
}

/// Up to three darts that arrived since the stored picture.
pub fn find(diff: &Diff, look: &Look, taken: Option<&[u8]>, net: &tip::Net, w: &mut Weights) -> Vec<Found> {
    w.fill(diff, look.t, taken);
    let mut found: Vec<Found> = vec![];
    while found.len() < 3 {
        let Some(d) = find_one(diff, w, look, taken, net) else { break };
        if found.first().is_some_and(|f| d.numbers[7] < f.numbers[7] * 0.6) {
            break;
        }
        for p in &d.cover {
            w.d[*p as usize] = -0.15;
            w.h[*p as usize] = 0.0;
            w.c[*p as usize] = 0.0;
        }
        found.push(d);
    }
    found
}
