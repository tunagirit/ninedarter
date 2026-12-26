//! Core darts logic: board geometry, dart values, checkout routes, visit evaluation. (js/darts.js)
use crate::{env::random, jo, json::J};
use std::cell::RefCell;
use std::collections::HashMap;

pub const BOARD_ORDER: [i32; 20] = [20, 1, 18, 4, 13, 6, 10, 15, 2, 17, 3, 19, 7, 16, 8, 11, 14, 9, 12, 5];
/// Board radii in mm (standard regulation board)
pub mod r {
    pub const BULL: f64 = 6.35;
    pub const OUTER_BULL: f64 = 15.9;
    pub const TREBLE_IN: f64 = 99.0;
    pub const TREBLE_OUT: f64 = 107.0;
    pub const DOUBLE_IN: f64 = 162.0;
    pub const DOUBLE_OUT: f64 = 170.0;
}
pub const IMPOSSIBLE_VISITS: [i64; 9] = [163, 166, 169, 172, 173, 175, 176, 178, 179];
pub const BOGEY: [i64; 7] = [169, 168, 166, 165, 163, 162, 159];

/// n: 0 (miss), 1..20, 25; m: 1..3 (bull only 1..2). bed: Fullboard, count it on the double/treble bed.
/// house: Fullboard, this visit (three darts in one number) counts for the house instead.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Dart {
    pub n: i32,
    pub m: i32,
    pub bed: Option<bool>,
    pub house: bool,
}
pub const fn d(n: i32, m: i32) -> Dart {
    Dart { n, m, bed: None, house: false }
}
pub const MISS: Dart = d(0, 1);
impl Dart {
    pub fn value(&self) -> i64 {
        self.n as i64 * self.m as i64
    }
    pub fn label(&self) -> String {
        match (self.n, self.m) {
            (0, _) => "Miss".into(),
            (25, 2) => "Bull".into(),
            (25, _) => "25".into(),
            (n, 3) => format!("T{n}"),
            (n, 2) => format!("D{n}"),
            (n, _) => n.to_string(),
        }
    }
    pub fn of(v: &J) -> Dart {
        Dart { n: v["n"].i() as i32, m: v["m"].i() as i32, bed: if let J::Bool(b) = v["bed"] { Some(b) } else { None }, house: v["house"].yes() }
    }
    pub fn list(v: &J) -> Vec<Dart> {
        v.a().iter().map(Dart::of).collect()
    }
}
impl From<Dart> for J {
    fn from(d: Dart) -> J {
        let mut o = jo! { "n": d.n, "m": d.m };
        if let Some(b) = d.bed {
            o.set("bed", b);
        }
        o.set_if("house", d.house.into());
        o
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rule {
    Straight,
    Double,
    Master,
}
impl Rule {
    pub fn of(v: &J, d: Rule) -> Rule {
        match v.s() {
            "straight" => Rule::Straight,
            "double" => Rule::Double,
            "master" => Rule::Master,
            _ => d,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Rule::Straight => "straight",
            Rule::Double => "double",
            Rule::Master => "master",
        }
    }
    fn fits(self, d: &Dart) -> bool {
        match self {
            Rule::Straight => true,
            Rule::Master => d.m >= 2,
            Rule::Double => d.m == 2,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rules {
    pub inn: Rule,
    pub out: Rule,
}

pub fn is_valid_visit_score(s: i64) -> bool {
    (0..=180).contains(&s) && !IMPOSSIBLE_VISITS.contains(&s)
}

/// Is `rem` finishable with a single dart under the out-rule?
pub fn is_one_dart_finish(rem: i64, out: Rule) -> bool {
    match out {
        Rule::Straight => (1..=20).contains(&rem) || rem == 25 || rem == 50 || (rem <= 60 && (rem % 2 == 0 && rem <= 40 || rem % 3 == 0)),
        Rule::Master => (rem <= 40 && rem % 2 == 0 && rem > 0) || rem == 50 || (rem <= 60 && rem % 3 == 0 && rem > 0),
        Rule::Double => (rem <= 40 && rem % 2 == 0 && rem > 0) || rem == 50,
    }
}

// ---------- checkout table ----------
fn all_darts() -> Vec<Dart> {
    let mut l: Vec<Dart> = (1..=20).flat_map(|n| (1..=3).map(move |m| d(n, m))).collect();
    l.extend([d(25, 1), d(25, 2)]);
    l
}
const DOUBLE_PREF: [i32; 21] = [20, 16, 18, 8, 10, 12, 4, 14, 6, 2, 25, 19, 17, 15, 13, 11, 9, 7, 5, 3, 1];
fn finish_penalty(d: &Dart) -> f64 {
    let base = match d.m {
        2 => 0.0,
        3 => 6.0,
        _ => 8.0,
    };
    base + DOUBLE_PREF.iter().position(|n| *n == d.n).map_or(10.0, |rank| rank as f64 * 0.7)
}
fn setup_penalty(d: &Dart) -> f64 {
    match (d.n, d.m) {
        (25, 2) => 6.0,
        (25, _) => 3.5,
        (n, 1) => 0.4 + (20 - n) as f64 * 0.01,
        (20, 3) => 1.0,
        (19, 3) => 1.2,
        (18, 3) => 1.6,
        (17, 3) => 1.9,
        (16, 3) => 2.2,
        (15, 3) => 2.6,
        (n, 3) => 3.2 + (15 - n) as f64 * 0.05,
        _ => 4.5,
    }
}
type Table = [Vec<Option<Vec<Dart>>>; 3];
fn build_table(out: Rule) -> Table {
    let all = all_darts();
    let mut single: HashMap<i64, (Vec<Dart>, f64)> = HashMap::new();
    let better = |map: &mut HashMap<i64, (Vec<Dart>, f64)>, v: i64, darts: Vec<Dart>, p: f64| {
        if map.get(&v).is_none_or(|c| p < c.1) {
            map.insert(v, (darts, p));
        }
    };
    for x in &all {
        better(&mut single, x.value(), vec![*x], setup_penalty(x));
    }
    let mut pair = HashMap::new();
    for a in &all {
        for b in &all {
            // highest value first
            let darts = if a.value() >= b.value() { vec![*a, *b] } else { vec![*b, *a] };
            better(&mut pair, a.value() + b.value(), darts, setup_penalty(a) + setup_penalty(b));
        }
    }
    let finishers: Vec<Dart> = all.iter().copied().filter(|x| out.fits(x)).collect();
    let mut t: Table = std::array::from_fn(|_| vec![None; 181]);
    for v in 1..=180i64 {
        let mut best: [Option<(Vec<Dart>, f64)>; 3] = [None, None, None];
        let keep = |b: &mut Option<(Vec<Dart>, f64)>, darts: &[Dart], f: Dart, p: f64| {
            if b.as_ref().is_none_or(|c| p < c.1) {
                let mut l = darts.to_vec();
                l.push(f);
                *b = Some((l, p));
            }
        };
        for f in &finishers {
            let (rest, fp) = (v - f.value(), finish_penalty(f));
            if rest == 0 {
                keep(&mut best[0], &[], *f, fp);
            }
            if rest <= 0 {
                continue;
            }
            if let Some((s, p)) = single.get(&rest) {
                keep(&mut best[1], s, *f, p + fp);
            }
            if let Some((s, p)) = pair.get(&rest) {
                keep(&mut best[2], s, *f, p + fp);
            }
        }
        let [a, b, c] = best.map(|b| b.map(|b| b.0));
        let v = v as usize;
        t[0][v] = a.clone();
        t[1][v] = a.or(b);
        t[2][v] = t[1][v].clone().or(c);
    }
    if out == Rule::Double {
        // classic chart overrides where taste matters
        for (v, r) in [
            (170, "T20 T20 Bull"), (167, "T20 T19 Bull"), (164, "T20 T18 Bull"), (161, "T20 T17 Bull"), (160, "T20 T20 D20"), (100, "T20 D20"), (50, "Bull"), (41, "9 D16"), (49, "17 D16"),
            (57, "17 D20"), (81, "T19 D12"), (82, "Bull D16"), (62, "T10 D16"), (63, "T13 D12"), (61, "T15 D8"), (87, "T17 D18"), (84, "T20 D12"), (101, "T17 Bull"), (110, "T20 Bull"),
        ] {
            let route: Vec<Dart> = r.split(' ').map(parse_label).collect();
            for (k, row) in t.iter_mut().enumerate() {
                if k + 1 >= route.len() {
                    row[v] = Some(route.clone());
                }
            }
        }
    }
    t
}
pub fn parse_label(s: &str) -> Dart {
    let n = |s: &str| s.parse().unwrap_or(0);
    match s {
        "Bull" => d(25, 2),
        "25" => d(25, 1),
        _ if s.starts_with('T') => d(n(&s[1..]), 3),
        _ if s.starts_with('D') => d(n(&s[1..]), 2),
        _ => d(n(s), 1),
    }
}

/// Best checkout route for `rem` within `left` darts
pub fn checkout_route(rem: i64, left: usize, out: Rule) -> Option<Vec<Dart>> {
    thread_local!(static TABLES: RefCell<[Option<Table>; 3]> = const { RefCell::new([None, None, None]) });
    if !(1..=180).contains(&rem) || left < 1 {
        return None;
    }
    TABLES.with_borrow_mut(|t| t[out as usize].get_or_insert_with(|| build_table(out))[left.min(3) - 1][rem as usize].clone())
}
pub fn min_checkout_darts(rem: i64, out: Rule) -> Option<i64> {
    (1..=3).find(|k| checkout_route(rem, *k, out).is_some()).map(|k| k as i64)
}

/// Can the first scoring visit under this in-rule be worth `score`? (double in: 170 at most) It is a finish thrown the other way round.
pub fn can_open(score: i64, inn: Rule) -> bool {
    inn == Rule::Straight || score == 0 || checkout_route(score, 3, inn).is_some()
}

// ---------- visit evaluation ----------
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eval {
    pub bust: bool,
    pub score: i64,
    pub used: i64,
    pub dbl: i64,
    pub opened: bool,
    pub checkout: bool,
}
/// Darts thrown from `before` remaining. opened: has the player already "doubled in".
pub fn evaluate(before: i64, darts: &[Dart], rules: Rules, opened: bool) -> Eval {
    let (mut rem, mut e) = (before, Eval { bust: false, score: 0, used: 0, dbl: 0, opened, checkout: false });
    for (i, x) in darts.iter().enumerate() {
        e.used = i as i64 + 1;
        if rules.out != Rule::Straight && is_one_dart_finish(rem, rules.out) {
            e.dbl += 1;
        }
        if !e.opened {
            if rules.inn == Rule::Straight || (x.n != 0 && rules.inn.fits(x)) {
                e.opened = true;
            } else {
                continue;
            }
        }
        let nr = rem - x.value();
        if nr < 0 || (nr == 1 && rules.out != Rule::Straight) || (nr == 0 && !rules.out.fits(x)) {
            return Eval { bust: true, ..e };
        }
        if nr == 0 {
            return Eval { score: before, checkout: true, ..e };
        }
        rem = nr;
    }
    e.score = before - rem;
    e
}

// ---------- throw simulation (for bots) ----------
pub fn aim_point(t: &Dart) -> (f64, f64) {
    let Some(i) = BOARD_ORDER.iter().position(|n| *n == t.n) else { return (0.0, 0.0) };
    let ang = (i as f64 * 18.0) * std::f64::consts::PI / 180.0;
    let r = match t.m {
        3 => 103.0,
        2 => 166.0,
        _ => 135.0,
    };
    (ang.sin() * r, ang.cos() * r)
}
pub fn segment_at(x: f64, y: f64) -> Dart {
    let dist = x.hypot(y);
    if dist <= r::BULL {
        return d(25, 2);
    }
    if dist <= r::OUTER_BULL {
        return d(25, 1);
    }
    if !(dist <= r::DOUBLE_OUT) {
        return MISS;
    }
    let ang = (x.atan2(y).to_degrees() + 360.0) % 360.0;
    let n = BOARD_ORDER[((((ang + 9.0) % 360.0) / 18.0) as usize).min(19)];
    let m = if dist > r::TREBLE_IN && dist <= r::TREBLE_OUT {
        3
    } else if dist > r::DOUBLE_IN {
        2
    } else {
        1
    };
    d(n, m)
}
pub fn gauss() -> f64 {
    let some = || loop {
        let u = random();
        if u != 0.0 {
            break u;
        }
    };
    let (u, v) = (some(), some());
    (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
}
pub fn throw_at(target: &Dart, sigma: f64) -> Dart {
    let (x, y) = aim_point(target);
    segment_at(x + gauss() * sigma, y + gauss() * sigma)
}
/// Seeded chance (mulberry32) for training sequences that can be repeated
pub fn rng(seed: f64) -> impl FnMut() -> f64 {
    let mut a = seed.rem_euclid(4294967296.0) as u32;
    move || {
        a = a.wrapping_add(0x6d2b79f5);
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f64 / 4294967296.0
    }
}
