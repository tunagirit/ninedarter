//! Following the board over time. (js/cam/vision.js: Tracker and what belongs to it)
use crate::{darts, geo::*, picture, tip, u8c, EXT, N, SIZE};
use nd_core::darts::Dart;
use std::cell::RefCell;
use std::rc::Rc;

/// A reference picture with the darkest and brightest value around each pixel, so a 1 px shake does not count as a change.
pub struct Reference {
    pub rgb: Pic,
    lo: Vec<u8>,
    hi: Vec<u8>,
}
pub fn make_ref(rgb: &Pic) -> Rc<Reference> {
    let (mut lo, mut hi) = (vec![0; N * 3], vec![0; N * 3]);
    picture::spread(rgb, &mut lo, &mut hi);
    Rc::new(Reference { rgb: rgb.clone(), lo, hi })
}
/// 9 when the picture maths works on this device
pub fn check() -> u8 {
    make_ref(&vec![9; N * 3].into()).lo[5]
}
/// How the stored picture would look now, for each of the 256 tones of red, green and blue (one after the other)
fn tones(r: &Reference, cur: &[u8]) -> Vec<f32> {
    let mut lut = vec![0.0; 768];
    picture::tones(&r.rgb, &r.lo, &r.hi, cur, &mut lut);
    lut
}
/// Amount of change per pixel (0..255). out: shadows toned down, raw: untouched, kind: 1 only a dart, 2 dart or shadow, 3 only a shadow
pub struct Diff {
    pub out: Vec<u8>,
    pub raw: Vec<u8>,
    kind: Vec<u8>,
    bed: Pic,
}
pub fn difference(r: &Reference, cur: &[u8]) -> Diff {
    let mut d = Diff { out: vec![0; N], raw: vec![0; N], kind: vec![0; N], bed: r.rgb.clone() };
    picture::difference(&r.rgb, &r.lo, &r.hi, cur, &tones(r, cur), &mut d.out, &mut d.raw, &mut d.kind);
    d
}

/// A dart the camera saw
#[derive(Clone, Debug, Default)]
pub struct CamDart {
    pub id: i64,
    pub x: f64,
    pub y: f64,
    pub k: f64,
    pub dir: (f64, f64),
    pub seg: Dart,
    pub alts: Vec<Dart>,
    pub sure: bool,
    pub guess: bool,
    pub hidden: bool,
    pub size: f64,
    pub n: f64,
    pub support: f64,
    pub light: Option<(f64, f64)>,
    /// how sure the search is that this is the dart (0..1)
    pub p: f64,
}
struct Found {
    dart: CamDart,
    px: Vec<u32>,
}
/// What the darts so far taught: where the shadows fall and how long this player's darts are
#[derive(Clone, Debug, Default)]
pub struct Taught {
    lights: Vec<(f64, f64)>,
    pub size: f64,
}

thread_local!(static TOOLS: RefCell<Option<(tip::Net, darts::Weights)>> = const { RefCell::new(None) });
/// Find newly arrived darts in a difference picture. h0: learned correction of the tip (mm).
fn find_darts(d: &Diff, t: f64, pose: Option<Pose>, h0: f64, taken: Option<&[u8]>, state: &Taught) -> Vec<Found> {
    let (fx, fy, h) = pose.map_or((0.0, -1.0, 4000.0), |p| (p.x, p.y, p.h));
    let look = darts::Look { fx, fy, h: h.max(300.0), h0, t, size: if state.size == 0.0 { 1.0 } else { state.size }, lights: state.lights.clone() };
    let diff = darts::Diff { raw: &d.raw, kind: &d.kind, bed: &d.bed };
    let l = TOOLS.with_borrow_mut(|q| {
        let (net, w) = q.get_or_insert_with(|| (tip::Net::new(), darts::Weights::new()));
        darts::find(&diff, &look, taken, net, w)
    });
    l.into_iter()
        .map(|f| {
            let [x, y, k, dx, dy, _len, n, support, _body, lit, lx, ly, size, p, hid, clear] = f.numbers;
            let hidden = hid != 0.0;
            let j = judge(x, y, hidden);
            let sure = j.sure && clear != 0.0 && support > 24.0 && (p > 0.85 || (p > 0.5 && j.margin > 8.0));
            let light = (lit != 0.0).then_some((lx, ly));
            Found { px: f.px, dart: CamDart { id: 0, x, y, k, dir: (dx, dy), seg: j.seg, alts: j.alts, sure, guess: false, hidden, size, n, support, light, p } }
        })
        .collect()
}
/// Carry what one dart taught to the next.
fn remember(s: &mut Taught, d: &CamDart) {
    if d.guess || d.support < 24.0 {
        return;
    }
    if let Some(l) = d.light {
        match s.lights.iter_mut().find(|q| (q.0 - l.0).hypot(q.1 - l.1) < 0.16) {
            Some(q) => *q = (q.0 + (l.0 - q.0) * 0.3, q.1 + (l.1 - q.1) * 0.3),
            None => {
                s.lights.insert(0, l);
                s.lights.truncate(4);
            }
        }
    }
    if !d.hidden {
        s.size = if s.size != 0.0 { s.size * 0.8 + d.size * 0.2 } else { 1.0 + (d.size - 1.0) * 0.5 };
    }
}
/// The tip is behind another dart and only a flight shows: estimate the tip from where the flight is.
fn guess_from_flight(diff: &[u8], t: f64, pose: Option<Pose>) -> Option<Found> {
    let pose = pose?;
    let px: Vec<u32> = (0..N).filter(|p| f64::from(diff[*p]) >= t).map(|p| p as u32).collect();
    if px.len() < 130 {
        return None;
    }
    let n = px.len() as f64;
    let at = |p: &u32| ((*p as usize % SIZE) as f64, (*p as usize / SIZE) as f64);
    let (sx, sy) = px.iter().map(at).fold((0.0, 0.0), |s, q| (s.0 + q.0, s.1 + q.1));
    let (sx, sy) = (sx / n, sy / n);
    let v: f64 = px.iter().map(at).map(|q| (q.0 - sx).powi(2) + (q.1 - sy).powi(2)).sum();
    if (v / n).sqrt() > 34.0 {
        return None; // too spread out for one flight
    }
    let (fx, fy, q) = (sx + 0.5 - EXT, EXT - sy - 0.5, 1.0 - 128.0 / pose.h);
    let (x, y) = (pose.x + (fx - pose.x) * q, pose.y + (fy - pose.y) * q);
    let j = judge(x, y, true);
    Some(Found { px, dart: CamDart { x, y, n, seg: j.seg, alts: j.alts, guess: true, hidden: true, ..CamDart::default() } })
}

struct Board {
    on: Vec<bool>,
    pub n: f64,
}
thread_local!(static BOARD: &'static Board = {
    let on: Vec<bool> = (0..N).map(|p| ((p % SIZE) as f64 + 0.5 - EXT).hypot((p / SIZE) as f64 + 0.5 - EXT) < 240.0).collect();
    Box::leak(Box::new(Board { n: on.iter().filter(|q| **q).count() as f64, on }))
});
fn board() -> &'static Board {
    BOARD.with(|b| *b)
}
/// Number of clearly changed pixels on the board.
pub fn changed(diff: &[u8], t: f64) -> f64 {
    diff.iter().zip(&board().on).filter(|(d, on)| **on && f64::from(**d) >= t).count() as f64
}

const LONG: u32 = 10; // pictures averaged for a dart that is hard to read
pub enum Event {
    /// empty board stored, throw away
    Ready,
    Dart { dart: CamDart, picture: Pic, before: Pic },
    /// the same dart after a longer look
    Better { dart: CamDart, picture: Pic },
    /// the board is empty again
    Takeout,
    /// a dart fell out
    Fell(i64),
    /// a dart hit a wire and did not stay
    Bounce(Pic),
    /// something small changed that is no dart: worth measuring the camera again
    Odd,
    /// the picture changed for good: the camera was bumped or the light switched
    Moved,
}
struct OnBoard {
    dart: CamDart,
    core: Vec<u32>,
}
/// What moved between two calm pictures
#[derive(Default)]
struct Episode {
    max: f64,
    seen: Vec<(f64, f64, f64)>, // when, height, size
}
struct Hold {
    id: i64,
    reference: Rc<Reference>,
    taken: Vec<u8>,
    sum: Vec<f32>,
    n: u32,
}
#[derive(Debug, PartialEq)]
pub enum Rebased {
    Empty,
    /// the darts are still in
    Same,
    Pulled,
    /// something new is on the board
    Unknown,
}
pub struct Tracker {
    pose: Option<Pose>,
    pub h0: f64,
    state: Taught,
    ids: i64,
    begun: bool,
    blank: Option<Rc<Reference>>,
    reference: Option<Rc<Reference>>,
    prev: Option<Pic>,
    darts: Vec<OnBoard>,
    still: u32,
    pub moving: bool,
    sum: Option<Vec<f32>>,
    sum_n: u32,
    noise: f64,
    odd: f64,
    check_at: f64,
    dirty: bool,
    taken: Vec<u8>, // empty: nothing taken
    gone: u32,
    settle: bool,
    warned: bool,
    ep: Option<Episode>,
    hold: Option<Hold>,
}
fn average(sum: &[f32], n: u32) -> Pic {
    Rc::new(sum.iter().map(|v| u8c(f64::from(*v) / f64::from(n))).collect())
}
fn add(sum: &mut [f32], rgb: &[u8]) {
    sum.iter_mut().zip(rgb).for_each(|(s, v)| *s += f32::from(*v));
}
impl Tracker {
    pub fn new(pose: Option<Pose>, h0: f64) -> Tracker {
        Tracker {
            pose, h0, state: Taught::default(), ids: 0, begun: false, blank: None, reference: None, prev: None, darts: vec![], still: 0, moving: false, sum: None, sum_n: 0, noise: 3.0, odd: 0.0, check_at: 0.0,
            dirty: true, taken: vec![], gone: 0, settle: false, warned: false, ep: None, hold: None,
        }
    }
    /// Read the empty board again.
    pub fn reset(&mut self) {
        *self = Tracker { state: std::mem::take(&mut self.state), ids: self.ids, moving: self.moving, ..Tracker::new(self.pose, self.h0) };
    }
    pub fn count(&self) -> usize {
        self.darts.len()
    }
    pub fn pose(&self) -> Option<Pose> {
        self.pose
    }
    /// The straightened empty board
    pub fn empty_board(&self) -> Option<Pic> {
        self.blank.as_ref().map(|b| b.rgb.clone())
    }
    /// What counts as a change, from the noise of this camera (three pictures are averaged).
    fn t(&self) -> f64 {
        (self.noise * 4.5).clamp(14.0, 40.0)
    }
    pub fn calm(&self) -> bool {
        !self.moving && self.still > 1 && !self.dirty && self.hold.is_none()
    }

    fn motion(&mut self, rgb: &[u8]) -> f64 {
        let Some(p) = &self.prev else { return 1.0 };
        let (mut n, mut c, mut hist) = (0.0, 0.0, [0u32; 64]);
        for o in (1..rgb.len()).step_by(21) {
            let d = rgb[o].abs_diff(p[o]);
            hist[usize::from(d.min(63))] += 1;
            n += 1.0;
            if d > 22 {
                c += 1.0;
            }
        }
        let (mut s, mut i) = (0.0, 0);
        while i < 63 && s + f64::from(hist[i]) < n * 0.68 {
            s += f64::from(hist[i]);
            i += 1;
        }
        self.noise = self.noise * 0.9 + (i as f64 * 0.72).max(1.0) * 0.1;
        c / n
    }

    /// One straightened picture (about 10 per second); now: milliseconds
    pub fn feed(&mut self, rgb: &Pic, now: f64) -> Vec<Event> {
        let mut ev = vec![];
        let mv = self.motion(rgb);
        self.prev = Some(rgb.clone());
        self.moving = mv > 0.0012;
        if self.reference.is_some() && (self.moving || self.ep.is_some()) {
            self.watch(rgb, now);
        }
        // darts are pulled: noticed at once, even while the hand is still in front of the board
        if !self.darts.is_empty() && self.blank.is_some() && (self.moving || self.dirty) {
            self.gone = if self.pulled(rgb) { self.gone + 1 } else { 0 };
            if self.gone >= 2 && !(self.darts.len() == 1 && !self.hand()) {
                self.empty();
                ev.push(Event::Takeout);
                return ev;
            }
        }
        if self.moving {
            self.still = 0;
            self.sum = None;
            self.hold = None;
            self.dirty = true;
            return ev;
        }
        self.still += 1;
        if self.still < 2 {
            return ev; // let the dart stop wobbling
        }
        self.longer(rgb, &mut ev);
        if self.sum.is_none() {
            self.sum_n = 0;
        }
        add(self.sum.get_or_insert_with(|| vec![0.0; N * 3]), rgb);
        self.sum_n += 1;
        if self.sum_n < 3 {
            return ev; // average 3 frames: much less camera noise
        }
        let avg = average(&self.sum.take().unwrap_or_default(), self.sum_n);
        if !self.begun {
            self.set_blank(&avg);
            self.begun = true;
            ev.push(Event::Ready);
            return ev;
        }
        if !self.dirty && now < self.check_at {
            return ev; // nothing moved: look again only now and then
        }
        self.check_at = now + 500.0;
        self.look(&avg, now, &mut ev);
        ev
    }
    /// Not sure about the last dart? Then look a little longer: the average of LONG pictures has half the noise.
    fn longer(&mut self, rgb: &[u8], ev: &mut Vec<Event>) {
        let Some(q) = &mut self.hold else { return };
        add(&mut q.sum, rgb);
        q.n += 1;
        if q.n < LONG {
            return;
        }
        let Some(q) = self.hold.take() else { return };
        if self.darts.last().is_none_or(|d| d.dart.id != q.id) {
            return;
        }
        let (avg, t) = (average(&q.sum, q.n), self.t());
        let d = difference(&q.reference, &avg);
        let mut l = find_darts(&d, t, self.pose, self.h0, Some(&q.taken), &self.state);
        if l.len() != 1 {
            return;
        }
        let Some(Found { mut dart, px }) = l.pop() else { return };
        dart.id = q.id;
        self.take(&px);
        let core = core(&px, &d.out, t);
        let Some(last) = self.darts.last_mut() else { return };
        let old = std::mem::replace(last, OnBoard { dart: dart.clone(), core }).dart;
        self.reference = Some(make_ref(&avg));
        if dart.sure != old.sure || (dart.x - old.x).hypot(dart.y - old.y) > 0.5 {
            ev.push(Event::Better { dart, picture: avg });
        }
    }
    fn take(&mut self, px: &[u32]) {
        self.taken.resize(N, 0);
        px.iter().for_each(|p| self.taken[*p as usize] = 1);
    }
    fn set_blank(&mut self, avg: &Pic) {
        self.hold = None;
        self.blank = Some(make_ref(avg));
        self.reference = self.blank.clone();
        self.darts.clear();
        self.taken.clear();
        self.odd = 0.0;
        self.dirty = false;
        self.gone = 0;
        self.settle = false;
        self.warned = false;
    }
    /// All darts are out: count again from the stored empty board.
    fn empty(&mut self) {
        self.hold = None;
        self.reference = self.blank.clone();
        self.darts.clear();
        self.taken.clear();
        self.odd = 0.0;
        self.gone = 0;
        self.dirty = true;
        self.settle = true;
    }

    /// What moves in front of the board between two calm pictures. A hand or a person is big; a dart that hits a wire
    /// is small, is only there for a moment, and falls down.
    fn watch(&mut self, rgb: &[u8], now: f64) {
        let Some(r) = &self.reference else { return };
        let (t, on) = (self.t() + 8.0, &board().on);
        let (mut n, mut sx, mut sy, mut xx, mut yy) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for y in (0..SIZE).step_by(3) {
            for x in (0..SIZE).step_by(3) {
                let p = y * SIZE + x;
                if !on[p] || self.taken.get(p) == Some(&1) {
                    continue;
                }
                let c = (p * 3..p * 3 + 3).fold(0, |c, o| c.max(i32::from(rgb[o]) - i32::from(r.hi[o])).max(i32::from(r.lo[o]) - i32::from(rgb[o])));
                if f64::from(c) > t {
                    let (x, y) = (x as f64, y as f64);
                    n += 1.0;
                    sx += x;
                    sy += y;
                    xx += x * x;
                    yy += y * y;
                }
            }
        }
        let e = self.ep.get_or_insert_with(Episode::default);
        e.max = e.max.max(n * 9.0);
        if n * 9.0 > 250.0 {
            let v: f64 = xx / n - (sx / n).powi(2) + yy / n - (sy / n).powi(2);
            e.seen.push((now, -sy / n, v.max(0.0).sqrt()));
        }
    }
    /// Was something as big as a hand in front of the board since the last calm picture?
    fn hand(&self) -> bool {
        self.ep.as_ref().is_some_and(|e| e.max > board().n * 0.075)
    }
    fn bounced(&self) -> bool {
        let Some(l) = self.ep.as_ref().map(|e| &e.seen).filter(|l| l.len() >= 2 && !self.hand()) else { return false };
        l[l.len() - 1].0 - l[0].0 <= 1200.0 && l.iter().all(|q| q.2 < 105.0) && l[0].1 - l.iter().fold(f64::INFINITY, |m, q| m.min(q.1)) > 20.0
    }

    /// Is the board visible again in every place where a dart was? A hand in front of it is not the board.
    fn pulled(&self, rgb: &[u8]) -> bool {
        self.free(rgb).iter().all(|q| *q >= 0.78)
    }
    /// For each dart: how much of its place looks like the empty board (0..1).
    fn free(&self, rgb: &[u8]) -> Vec<f64> {
        let Some(b) = &self.blank else { return vec![0.0; self.darts.len()] };
        let (l, t) = (tones(b, rgb), self.t() + 6.0);
        let tone = |k: usize, v: u8| f64::from(l[k * 256 + usize::from(v)]);
        self.darts
            .iter()
            .map(|d| {
                if d.core.is_empty() {
                    return 0.0;
                }
                let like = |p: &&u32| {
                    (0..3).all(|k| {
                        let o = **p as usize * 3 + k;
                        let v = f64::from(rgb[o]);
                        v < tone(k, b.hi[o]) + t && v > tone(k, b.lo[o]) - t
                    })
                };
                d.core.iter().filter(like).count() as f64 / d.core.len() as f64
            })
            .collect()
    }

    fn look(&mut self, avg: &Pic, now: f64, ev: &mut Vec<Event>) {
        let (Some(mut reference), Some(blank)) = (self.reference.clone(), self.blank.clone()) else { return };
        let (t, b) = (self.t(), board());
        let mut d = difference(&reference, avg);
        let mut nr = changed(&d.out, t);
        let raw = changed(&d.raw, t);
        if nr < 40.0 {
            if self.bounced() {
                ev.push(Event::Bounce(avg.clone()));
            }
            self.odd = 0.0;
            self.ep = None;
            // new holes, a crooked wire, slow changes of the light: move the stored picture along
            if (!self.dirty || self.settle) && (raw < b.n * 0.03 || !self.settle) {
                let k = if self.settle { 0.8 } else { 0.2 };
                let m = make_ref(&Rc::new(reference.rgb.iter().zip(&**avg).map(|(r, a)| u8c(f64::from(*r) * (1.0 - k) + f64::from(*a) * k)).collect()));
                if Rc::ptr_eq(&reference, &blank) {
                    self.blank = Some(m.clone());
                }
                self.reference = Some(m);
                self.settle = false;
            }
            self.dirty = false;
            return;
        }
        if !self.darts.is_empty() {
            let db = difference(&blank, avg).out;
            let nb = changed(&db, t);
            let small = self.darts.iter().fold(f64::INFINITY, |m, q| m.min(q.dart.n));
            if nb < (small * 0.25).max(60.0) {
                let one = self.darts.len() == 1 && self.ep.is_some() && !self.hand();
                ev.push(if one { Event::Fell(self.darts[0].dart.id) } else { Event::Takeout });
                self.set_blank(avg);
                self.ep = None;
                return;
            }
            // a dart fell out while nobody was at the board: the others stay in
            let mut off = vec![false; self.darts.len()];
            if self.ep.is_some() && !self.hand() {
                let q = self.free(avg);
                off = q.iter().map(|v| *v >= 0.78).collect();
                let i = q.iter().enumerate().fold(0, |m, (i, v)| if *v > q[m] { i } else { m });
                if !off.contains(&true) && q[i] > 0.5 && q.iter().enumerate().all(|(k, v)| k == i || *v < q[i] - 0.3) {
                    off[i] = true; // another dart or its shadow covers a part of its place
                }
            }
            if off.contains(&true) && off.contains(&false) {
                let (fell, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut self.darts).into_iter().zip(off).partition(|q| q.1);
                fell.iter().for_each(|q| ev.push(Event::Fell(q.0.dart.id)));
                self.darts = stay.into_iter().map(|q| q.0).collect();
                let mut m = reference.rgb.to_vec();
                for i in 0..N {
                    if f64::from(d.raw[i]) >= t * 0.5 && f64::from(db[i]) < t * 0.8 {
                        m[i * 3..i * 3 + 3].copy_from_slice(&avg[i * 3..i * 3 + 3]);
                        if let Some(q) = self.taken.get_mut(i) {
                            *q = 0;
                        }
                    }
                }
                reference = make_ref(&Rc::new(m));
                self.reference = Some(reference.clone());
                d = difference(&reference, avg);
                nr = changed(&d.out, t);
                // what is left is the edge of its shadow, unless another dart really came (that one knocked it out)
                let more = (0..N).filter(|i| b.on[*i] && f64::from(d.out[*i]) >= t && f64::from(db[*i]) >= t).count() as f64;
                if more < (small * 0.5).max(60.0) {
                    return self.accept(avg);
                }
            }
            // changed pixels that look like the empty board again: a dart was removed or fell out
            let back = (0..N).filter(|i| b.on[*i] && f64::from(d.out[*i]) >= t && f64::from(db[*i]) < t * 0.8).count() as f64;
            if back > nr * 0.6 {
                return self.accept(avg);
            }
        }
        let taken = (!self.taken.is_empty()).then_some(&self.taken[..]);
        let mut found = if nr < b.n * 0.13 { find_darts(&d, t, self.pose, self.h0, taken, &self.state) } else { vec![] };
        if found.is_empty() && self.odd != 0.0 && now - self.odd > 700.0 && nr < b.n * 0.04 && !self.darts.is_empty() {
            found.extend(guess_from_flight(&d.out, t, self.pose));
        }
        if !found.is_empty() {
            let mut before = self.taken.clone();
            before.resize(N, 0);
            let one = found.len() == 1 && !found[0].dart.sure && !found[0].dart.guess;
            for Found { mut dart, px } in found.into_iter().take(3) {
                self.take(&px);
                remember(&mut self.state, &dart);
                self.ids += 1;
                dart.id = self.ids;
                self.darts.push(OnBoard { dart: dart.clone(), core: core(&px, &d.out, t) });
                ev.push(Event::Dart { dart, picture: avg.clone(), before: reference.rgb.clone() });
            }
            self.settle = false;
            self.accept(avg);
            self.hold = one.then(|| Hold { id: self.ids, reference, taken: before, sum: avg.iter().map(|v| f32::from(*v) * 3.0).collect(), n: 3 });
            return;
        }
        // something else is there (hand, person, bumped camera): wait, and give up on it after a while
        if self.odd == 0.0 {
            self.odd = now;
        }
        if now - self.odd > 1500.0 {
            if nr > b.n * 0.12 {
                if !self.warned {
                    ev.push(Event::Moved);
                }
                self.warned = true;
                self.odd = now;
            } else {
                ev.push(Event::Odd);
                self.settle = false;
                self.accept(avg);
                if self.darts.is_empty() {
                    self.blank = self.reference.clone();
                }
            }
        }
    }
    /// The board as it looks now is what later pictures are compared with.
    fn accept(&mut self, avg: &Pic) {
        self.reference = Some(make_ref(avg));
        self.dirty = false;
        self.odd = 0.0;
        self.ep = None;
    }

    /// The camera was measured again a little more exactly; what is on the board did not change.
    pub fn follow(&mut self, rgb: &Pic, pose: Pose) {
        self.hold = None;
        self.pose = Some(pose);
        self.prev = None;
        self.sum = None;
        if self.darts.is_empty() {
            self.set_blank(rgb);
        } else {
            self.reference = Some(make_ref(rgb));
        }
    }
    /// The camera moved and was measured again. The straightened board looks the same from there, so nothing is lost.
    pub fn rebase(&mut self, rgb: &Pic, pose: Pose) -> Rebased {
        self.pose = Some(pose);
        self.prev = None;
        self.sum = None;
        self.hold = None;
        self.ep = None;
        self.still = 0;
        self.warned = false;
        self.odd = 0.0;
        let Some(blank) = &self.blank else { return Rebased::Empty };
        let t = self.t() + 6.0;
        let nb = changed(&difference(blank, rgb).out, t);
        if nb < 260.0 {
            let had = !self.darts.is_empty();
            self.set_blank(rgb);
            return if had { Rebased::Pulled } else { Rebased::Empty };
        }
        let nr = match &self.reference {
            Some(r) if !self.darts.is_empty() => changed(&difference(r, rgb).out, t),
            _ => 1e9,
        };
        if nr < nb * 0.6 {
            self.reference = Some(make_ref(rgb));
            self.dirty = false;
            return Rebased::Same;
        }
        Rebased::Unknown
    }
}
fn core(px: &[u32], diff: &[u8], t: f64) -> Vec<u32> {
    let on = &board().on;
    px.iter().copied().filter(|p| on[*p as usize] && f64::from(diff[*p as usize]) >= t).collect()
}
