//! Camera scoring: the heavy maths on pictures, in WebAssembly. js/cam/vision.js talks to it.
//! "board" = millimetres from the bull, x right, y up. "image" = camera pixels. "canonical" = the board from the front, 520 x 520, 1 px = 1 mm.
mod bend;
mod board;
mod darts;
mod picture;
mod tip;

pub const SIZE: usize = 520;
pub const N: usize = SIZE * SIZE;
pub const EXT: f64 = 260.0;
pub const RAD: f64 = std::f64::consts::PI / 180.0;

/// What a Uint8ClampedArray does with a number.
#[inline(always)]
pub fn u8c(v: f64) -> u8 {
    v.round_ties_even() as u8
}

/// The pictures both sides work on. JavaScript writes to and reads from these places (see `slot`).
pub struct Slots {
    pub img: Vec<u8>,
    pub mx: Vec<f32>,
    pub my: Vec<f32>,
    pub cur: Vec<u8>,
    pub rgb: Vec<u8>,
    pub lo: Vec<u8>,
    pub hi: Vec<u8>,
    pub out: Vec<u8>,
    pub raw: Vec<u8>,
    pub kind: Vec<u8>,
    pub taken: Vec<u8>,
    pub lut: Vec<f32>,
    pub num: Vec<f64>,
    pub list: Vec<u32>,
    pub w: darts::Weights,
    pub tip: tip::Net,
}

static mut SLOTS: Option<Slots> = None;

fn slots() -> &'static mut Slots {
    // SAFETY: WebAssembly runs this on one thread, and no exported function calls another one.
    unsafe {
        (*std::ptr::addr_of_mut!(SLOTS)).get_or_insert_with(|| Slots {
            img: vec![],
            mx: vec![0.0; N],
            my: vec![0.0; N],
            cur: vec![0; N * 3],
            rgb: vec![0; N * 3],
            lo: vec![0; N * 3],
            hi: vec![0; N * 3],
            out: vec![0; N],
            raw: vec![0; N],
            kind: vec![0; N],
            taken: vec![0; N],
            lut: vec![0.0; 768],
            num: vec![0.0; 256],
            list: vec![],
            w: darts::Weights::new(),
            tip: tip::Net::new(),
        })
    }
}

/// Address of a slot. For `img`, `len` bytes are made ready first.
#[no_mangle]
pub extern "C" fn slot(i: u32, len: usize) -> *const u8 {
    let s = slots();
    match i {
        0 => {
            s.img.resize(len, 0);
            s.img.as_ptr()
        }
        1 => s.mx.as_ptr().cast(),
        2 => s.my.as_ptr().cast(),
        3 => s.cur.as_ptr(),
        4 => s.rgb.as_ptr(),
        5 => s.lo.as_ptr(),
        6 => s.hi.as_ptr(),
        7 => s.out.as_ptr(),
        8 => s.raw.as_ptr(),
        9 => s.kind.as_ptr(),
        10 => s.taken.as_ptr(),
        11 => s.lut.as_ptr().cast(),
        12 => s.num.as_ptr().cast(),
        13 => s.list.as_ptr().cast(),
        _ => std::ptr::null(),
    }
}

fn pts(num: &[f64]) -> board::Pts {
    std::array::from_fn(|i| (num[i * 2], num[i * 2 + 1]))
}
fn give(num: &mut [f64], p: &board::Pts, score: f64) {
    for (i, q) in p.iter().enumerate() {
        num[i * 2] = q.0;
        num[i * 2 + 1] = q.1;
    }
    num[8] = score;
}

/// img (RGBA, w x h) -> num: 4 corners and the score. 0 when there is no board.
#[no_mangle]
pub extern "C" fn find_board(w: usize, h: usize) -> u32 {
    let s = slots();
    match board::find_board(&s.img, w, h) {
        Some((p, sc)) => {
            give(&mut s.num, &p, sc);
            1
        }
        None => 0,
    }
}
/// num: 4 corners, then `n` step sizes -> num: better corners and the score.
#[no_mangle]
pub extern "C" fn snap_corners(w: usize, h: usize, n: usize) {
    let s = slots();
    let steps = s.num[8..8 + n].to_vec();
    let (p, sc) = board::snap(&s.img, w, h, pts(&s.num), &steps);
    give(&mut s.num, &p, sc);
}
/// num: 4 corners -> how well they fit.
#[no_mangle]
pub extern "C" fn score_corners(w: usize, h: usize) -> f64 {
    let s = slots();
    board::score(&s.img, w, h, pts(&s.num))
}
/// num: matrix (9), bend (20, only when `bent`) -> mx, my; num: x0 y0 x1 y1.
#[no_mangle]
pub extern "C" fn build_map(bent: u32) {
    let s = slots();
    let h: [f64; 9] = std::array::from_fn(|i| s.num[i]);
    let b: Option<[f64; 20]> = (bent != 0).then(|| std::array::from_fn(|i| s.num[9 + i]));
    let q = picture::build_map(&h, b.as_ref(), &mut s.mx, &mut s.my);
    s.num[..4].copy_from_slice(&q);
}
/// img, mx, my -> cur
#[no_mangle]
pub extern "C" fn warp(w: usize, h: usize, ox: f64, oy: f64) {
    let s = slots();
    picture::warp(&s.img, w, h, &s.mx, &s.my, ox, oy, &mut s.cur);
}
/// cur -> rgb, lo, hi
#[no_mangle]
pub extern "C" fn make_ref() {
    let s = slots();
    s.rgb.copy_from_slice(&s.cur);
    picture::spread(&s.cur, &mut s.lo, &mut s.hi);
}
/// rgb, lo, hi, cur -> lut
#[no_mangle]
pub extern "C" fn tones() {
    let s = slots();
    picture::tones(&s.rgb, &s.lo, &s.hi, &s.cur, &mut s.lut);
}
/// rgb, lo, hi, cur -> out, raw, kind
#[no_mangle]
pub extern "C" fn difference() {
    let s = slots();
    picture::tones(&s.rgb, &s.lo, &s.hi, &s.cur, &mut s.lut);
    picture::difference(&s.rgb, &s.lo, &s.hi, &s.cur, &s.lut, &mut s.out, &mut s.raw, &mut s.kind);
}
/// cur -> num: 20 numbers. 0 when there is nothing to correct.
#[no_mangle]
pub extern "C" fn find_bend() -> u32 {
    let s = slots();
    match bend::find(&s.cur) {
        Some(c) => {
            s.num[..20].copy_from_slice(&c);
            1
        }
        None => 0,
    }
}
/// raw, kind, rgb, taken (when `has_taken`); num: camera x y h, h0, T, size, number of lights, lights.
/// -> number of darts; num: 18 numbers for each; list: their pixels.
#[no_mangle]
pub extern "C" fn find_darts(has_taken: u32) -> u32 {
    let s = slots();
    let q = &s.num;
    let lights: Vec<(f64, f64)> = (0..q[6] as usize).map(|i| (q[7 + i * 2], q[8 + i * 2])).collect();
    let look = darts::Look { fx: q[0], fy: q[1], h: q[2].max(300.0), h0: q[3], t: q[4], size: q[5], lights };
    let diff = darts::Diff { raw: &s.raw, kind: &s.kind, bed: &s.rgb };
    let taken = (has_taken != 0).then_some(&s.taken[..]);
    let found = darts::find(&diff, &look, taken, &s.tip, &mut s.w);
    s.list.clear();
    for (i, d) in found.iter().enumerate() {
        s.num[i * 18..i * 18 + 16].copy_from_slice(&d.numbers);
        s.num[i * 18 + 16] = d.px.len() as f64;
        s.num[i * 18 + 17] = d.cover.len() as f64;
        s.list.extend_from_slice(&d.px);
        s.list.extend_from_slice(&d.cover);
    }
    found.len() as u32
}
