//! The board in the camera picture: homography, camera position, straightening. (js/cam/vision.js, js/cam/rust.js)
use crate::{bend, board, picture, EXT, N, RAD};
use nd_core::darts::{r, segment_at, Dart};
use std::rc::Rc;

pub type P = (f64, f64);
pub type Pts = [P; 4];
pub type Mat = [f64; 9];
/// A straightened picture: RGB, SIZE x SIZE
pub type Pic = Rc<Vec<u8>>;

/// A camera picture: RGBA
pub struct Image<'a> {
    pub data: &'a [u8],
    pub w: usize,
    pub h: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub pts: Pts,
    pub score: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub x: f64,
    pub y: f64,
    /// mm in front of the board
    pub h: f64,
    /// degrees away from straight-on
    pub angle: f64,
}
pub struct Map {
    mx: Vec<f32>,
    my: Vec<f32>,
    /// x0 y0 x1 y1: the part of the camera picture that is needed
    pub bounds: [f64; 4],
}

/// The beds left and right of the four calibration points: where these wires meet the outer edge of the double ring.
pub const CAL_BEDS: [(i32, i32); 4] = [(5, 20), (13, 6), (17, 3), (8, 11)];
pub fn cal_points() -> Pts {
    std::array::from_fn(|i| {
        let g = (-9.0 + i as f64 * 90.0) * RAD;
        (g.sin() * r::DOUBLE_OUT, g.cos() * r::DOUBLE_OUT)
    })
}

/// The matrix that maps the 4 src points onto the 4 dst points; None when degenerate.
pub fn homography(src: &Pts, dst: &Pts) -> Option<Mat> {
    let mut m = [[0.0; 9]; 8];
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
        if m[p][c].abs() < 1e-9 || m[p][c].is_nan() {
            return None;
        }
        m.swap(c, p);
        let top = m[c];
        for (r, row) in m.iter_mut().enumerate() {
            let f = row[c] / top[c];
            if r != c && f != 0.0 {
                for k in c..9 {
                    row[k] -= f * top[k];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| if i < 8 { m[i][8] / m[i][i] } else { 1.0 }))
}
pub fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|n| (0..3).map(|k| a[n / 3 * 3 + k] * b[k * 3 + n % 3]).sum())
}
pub fn invert(m: &Mat) -> Option<Mat> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let (p, q, r) = (e * i - f * h, f * g - d * i, d * h - e * g);
    let det = a * p + b * q + c * r;
    (det.abs() >= 1e-12).then(|| [p, c * h - b * i, b * f - c * e, q, a * i - c * g, c * d - a * f, r, b * g - a * h, a * e - b * d].map(|v| v / det))
}
pub fn project(h: &Mat, x: f64, y: f64) -> P {
    board::project(h, x, y)
}
pub fn corners_of(h: &Mat) -> Pts {
    cal_points().map(|p| project(h, p.0, p.1))
}
pub fn from_corners(pts: &Pts) -> Option<Mat> {
    homography(&cal_points(), pts)
}

/// Is this set of 4 image points a usable (convex, large enough, not mirrored) board outline?
pub fn valid_corners(pts: &Pts, w: usize, h: usize) -> bool {
    let (mut sign, mut area) = (0.0, 0.0);
    for i in 0..4 {
        let (a, b, c) = (pts[i], pts[(i + 1) % 4], pts[(i + 2) % 4]);
        let cr = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
        if cr.abs() < 1.0 || (sign != 0.0 && cr.signum() != sign) {
            return false;
        }
        sign = cr.signum();
        area += a.0 * b.1 - b.0 * a.1;
    }
    // from the throwing line the board fills less than 1 % of a large picture: 2500 pixels are a radius of 35
    sign > 0.0 && area.abs() / 2.0 > ((w * h) as f64 * 0.015).min(2500.0)
}

/// Where is the camera relative to the board? The focal length is solved from the perspective when possible.
pub fn camera_pose(hm: &Mat, w: usize, h: usize) -> Pose {
    let (w, h) = (w as f64, h as f64);
    let m = mul(&[1.0, 0.0, -w / 2.0, 0.0, 1.0, -h / 2.0, 0.0, 0.0, 1.0], hm);
    let col = |i: usize| [m[i], m[i + 3], m[i + 6]];
    let (c1, c2, c3) = (col(0), col(1), col(2));
    let big = w.max(h);
    let (d1, n1) = (c1[2] * c2[2], -(c1[0] * c2[0] + c1[1] * c2[1]));
    let d2 = c1[2].powi(2) - c2[2].powi(2);
    let n2 = c2[0].powi(2) + c2[1].powi(2) - c1[0].powi(2) - c1[1].powi(2);
    // least squares over both constraints for f²
    let den = d1 * d1 + d2 * d2;
    let mut f = if den > 0.0 { ((n1 * d1 + n2 * d2) / den).max(0.0).sqrt() } else { 0.0 };
    if !(f > big * 0.45 && f < big * 2.6) {
        f = big * 0.8; // weak perspective: assume a normal phone lens
    }
    let len = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let (r1, r2, t0) = ([c1[0] / f, c1[1] / f, c1[2]], [c2[0] / f, c2[1] / f, c2[2]], [c3[0] / f, c3[1] / f, c3[2]]);
    let mut k = 2.0 / (len(r1) + len(r2));
    if t0[2] * k < 0.0 {
        k = -k;
    }
    let (a, b, t) = (r1.map(|v| v * k), r2.map(|v| v * k), t0.map(|v| v * k));
    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let (x, y, z) = (-dot(a, t), -dot(b, t), dot(n, t).abs());
    Pose { x, y, h: z, angle: x.hypot(y).atan2(z) / RAD }
}

/// Turn the board by `n` beds (when the 20 is not at the top).
pub fn rotate_corners(pts: &Pts, n: f64) -> Pts {
    let Some(h) = from_corners(pts) else { return *pts };
    let (s, c) = (n * 18.0 * RAD).sin_cos();
    corners_of(&mul(&h, &[c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0]))
}

/// The colour pattern repeats every 36°, so the 20 is taken as the bed closest to the top of the picture.
pub fn find_board(img: &Image) -> Option<Fit> {
    board::find_board(img.data, img.w, img.h).map(|(pts, score)| Fit { pts, score })
}
/// Snap roughly placed corners (image pixels) onto the board.
pub fn snap_corners(img: &Image, pts: &Pts, steps: &[f64]) -> Fit {
    let (pts, score) = board::snap(img.data, img.w, img.h, *pts, steps);
    Fit { pts, score }
}
pub const STEPS: [f64; 4] = [1.5, 0.7, 0.3, 0.12];
pub fn score_corners(img: &Image, pts: &Pts) -> f64 {
    board::score(img.data, img.w, img.h, *pts)
}
/// Lookup table canonical pixel -> camera pixel. bend: what four corners cannot describe (find_bend).
pub fn build_map(h: &Mat, bend: Option<&[f64; 20]>) -> Map {
    let (mut mx, mut my) = (vec![0.0; N], vec![0.0; N]);
    let q = picture::build_map(h, bend, &mut mx, &mut my);
    Map { mx, my, bounds: [q[0].floor(), q[1].floor(), q[2].ceil() + 1.0, q[3].ceil() + 1.0] }
}
/// Straighten a frame; `ox, oy` = where its top-left sits in the full frame.
pub fn warp(img: &Image, m: &Map, ox: f64, oy: f64) -> Pic {
    let mut out = vec![0; N * 3];
    if img.w > 1 && img.h > 1 && img.data.len() >= img.w * img.h * 4 {
        picture::warp(img.data, img.w, img.h, &m.mx, &m.my, ox, oy, &mut out);
    }
    Rc::new(out)
}
/// The lens bends the picture a little: the smooth correction, or None when it is not clearly better than none.
pub fn find_bend(rgb: &[u8]) -> Option<[f64; 20]> {
    bend::find(rgb)
}

pub struct Judged {
    pub seg: Dart,
    pub margin: f64,
    pub sure: bool,
    pub alts: Vec<Dart>,
}
/// Segment, how sure we are, and the neighbours it could also be.
pub fn judge(x: f64, y: f64, hidden: bool) -> Judged {
    let (seg, q) = (segment_at(x, y), x.hypot(y));
    let mut margin = [r::BULL, r::OUTER_BULL, r::TREBLE_IN, r::TREBLE_OUT, r::DOUBLE_IN, r::DOUBLE_OUT].iter().fold(f64::INFINITY, |m, e| m.min((q - e).abs()));
    if q > r::OUTER_BULL && q < r::DOUBLE_OUT + 4.0 {
        let a = (x.atan2(y) / RAD + 369.0) % 18.0;
        margin = margin.min(q * (a.min(18.0 - a) * RAD).sin());
    }
    let mut alts: Vec<Dart> = vec![];
    for q in [2.0, 4.0, 6.0, 8.0] {
        for g in 0..12 {
            let (s, c) = (f64::from(g * 30) * RAD).sin_cos();
            let o = segment_at(x + s * q, y + c * q);
            if !same(&o, &seg) && !alts.iter().any(|a| same(a, &o)) {
                alts.push(o);
            }
        }
    }
    alts.truncate(3);
    Judged { seg, margin, sure: margin > if hidden { 6.0 } else { 2.2 }, alts }
}
pub(crate) fn same(a: &Dart, b: &Dart) -> bool {
    a.n == b.n && a.m == b.m
}

/// How far (mm on the board) two fits are apart.
pub fn fit_shift(a: &Pts, b: &Pts) -> f64 {
    let (Some(h1), Some(h2)) = (from_corners(a), from_corners(b)) else { return f64::INFINITY };
    [(0.0, 0.0), (0.0, 166.0), (166.0, 0.0), (0.0, -166.0), (-166.0, 0.0)].iter().fold(0.0, |m, &(x, y)| {
        let (p, q, o) = (project(&h1, x, y), project(&h2, x, y), project(&h1, x + 10.0, y));
        f64::max(m, (p.0 - q.0).hypot(p.1 - q.1) / (o.0 - p.0).hypot(o.1 - p.1) * 10.0)
    })
}
/// The pixel of the canonical picture at a point of the board
pub fn pixel(x: f64, y: f64) -> P {
    (x + EXT, EXT - y)
}
