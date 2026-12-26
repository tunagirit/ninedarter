//! CPU opponents. Each level is a throwing spread (mm, standard deviation) that gives an approximate 3-dart average. (js/bot.js)
use crate::cricket::{Cricket, Mode, BED_D, BED_T, HOUSE};
use crate::darts::{checkout_route, d, evaluate, throw_at, Dart, Rule, Rules};

pub struct Level {
    pub level: i64,
    /// spread when scoring
    pub sigma: f64,
    /// spread on doubles and the bull: tighter, so weak bots still close legs in reasonable time
    pub dsig: f64,
    pub avg: i64,
}
const fn l(level: i64, sigma: f64, dsig: f64, avg: i64) -> Level {
    Level { level, sigma, dsig, avg }
}
pub const LEVELS: [Level; 11] = [
    l(1, 70.0, 14.0, 25), l(2, 48.0, 13.0, 31), l(3, 33.0, 11.0, 38), l(4, 24.0, 9.0, 44), l(5, 18.0, 8.0, 54), l(6, 15.0, 7.0, 62),
    l(7, 12.5, 6.5, 69), l(8, 10.5, 6.0, 78), l(9, 9.0, 5.5, 87), l(10, 7.0, 4.8, 97), l(11, 6.0, 4.2, 107),
];
/// Cricket bots throw a little wider so marks per round stay realistic (world class about 4 MPR)
pub const CRICKET_SPREAD: f64 = 1.3;
/// Approximate Cricket marks per round for each level
pub const CRICKET_MPR: [f64; 11] = [0.5, 0.75, 1.2, 1.5, 1.9, 2.2, 2.5, 3.1, 3.5, 4.2, 4.6];

pub fn level(n: i64) -> &'static Level {
    LEVELS.iter().find(|l| l.level == n).unwrap_or(&LEVELS[4])
}
const PREF_DOUBLES: [i64; 10] = [20, 16, 18, 8, 10, 12, 4, 14, 6, 2];

pub fn x01_target(rem: i64, left: usize, rules: Rules, opened: bool) -> Dart {
    if !opened && rules.inn != Rule::Straight {
        return d(20, 2);
    }
    if let Some(r) = checkout_route(rem, left, rules.out) {
        return r[0];
    }
    if rules.out == Rule::Straight {
        return d(20, 3);
    }
    if rem <= 60 {
        if let Some(s) = PREF_DOUBLES.iter().map(|x| rem - 2 * x).find(|s| (1..=20).contains(s)) {
            return d(s as i32, 1);
        }
        if rem > 40 {
            return d((rem - 40).min(20) as i32, 1);
        }
    }
    if rem - 60 >= 2 {
        return d(20, 3);
    }
    if rem - 57 >= 2 {
        return d(19, 3);
    }
    d(20, 1)
}

/// A full X01 visit for a bot
pub fn x01_visit(rem: i64, rules: Rules, opened: bool, lv: i64) -> Vec<Dart> {
    let lv = level(lv);
    let (mut darts, mut r, mut op) = (vec![], rem, opened);
    for i in 0..3 {
        let t = x01_target(r, 3 - i, rules, op);
        darts.push(throw_at(&t, if t.m == 2 || t.n == 25 { lv.dsig } else { lv.sigma }));
        let e = evaluate(rem, &darts, rules, opened);
        if e.bust || e.checkout {
            break;
        }
        r = rem - e.score;
        op = e.opened;
    }
    darts
}

pub fn cricket_visit(s: &Cricket, me: usize, lv: i64) -> Vec<Dart> {
    let lv = level(lv);
    let mut darts = vec![];
    for _ in 0..3 {
        let st = s.preview(&darts);
        if st.leg_over {
            break;
        }
        let key = cricket_key(&st, me);
        let t = if key == HOUSE && st.has(me, 25) { d(darts.first().map_or(closed(&st, me), |x: &Dart| if x.n > 0 { x.n } else { 20 }), 1) } else { aim_for(&st, me, key) };
        let mut x = throw_at(&t, lv.sigma * CRICKET_SPREAD);
        // Fullboard: a double/treble on an active number goes to the bed when the number itself is already closed
        if st.mode == Mode::Fullboard && x.m >= 2 && x.n != 25 && st.has(me, x.n) && x.n != 0 {
            let bed = if x.m == 2 { BED_D } else { BED_T };
            x.bed = Some(if st.mark_of(me, x.n) >= 3 { st.mark_of(me, bed) < 3 } else { t.n == x.n && t.m == x.m && key == bed });
        }
        darts.push(x);
    }
    // three in one number: the house, when the darts bring little otherwise or only the house is missing
    if let [a, b, c] = darts[..] {
        let l = s.choices(&[a, b], c);
        let little = s.preview(&darts).gain(s, me) <= 1;
        if l[0].house && (little || s.targets.iter().all(|k| *k == HOUSE || s.mark_of(me, *k) >= 3)) {
            darts[2].house = true;
        }
    }
    darts
}
/// The highest number I closed
fn closed(st: &Cricket, me: usize) -> i32 {
    st.targets.iter().copied().find(|x| *x < 25 && st.mark_of(me, *x) >= 3).unwrap_or(20)
}
fn aim_for(st: &Cricket, me: usize, key: i32) -> Dart {
    // Fullboard: aim the bed at a number I already closed so the dart is booked on the bed;
    // other modes: aim at a number I still need so one dart counts twice.
    let bed = || st.targets.iter().copied().filter(|x| *x < 25).find(|x| (st.mark_of(me, *x) >= 3) == (st.mode == Mode::Fullboard)).unwrap_or(20);
    match key {
        25 | HOUSE => d(25, 2),
        BED_D => d(bed(), 2),
        BED_T => d(bed(), 3),
        k => d(k, 3),
    }
}
/// Which target the bot goes for next
pub fn cricket_key(st: &Cricket, me: usize) -> i32 {
    let find = |ok: &dyn Fn(i32) -> bool| st.targets.iter().copied().find(|k| ok(*k));
    let open = |k: i32| (0..st.n).any(|o| o != me && st.mark_of(o, k) < 3);
    let mine = |k: i32| st.mark_of(me, k) < 3;
    if st.seq() {
        return find(&mine).unwrap_or(25);
    }
    let others = || (0..st.n).filter(|o| *o != me).map(|o| st.points[o]);
    // Behind on points (classic: below the leader; penalty: not the lowest): score on a target I own.
    let behind = st.scoring != "none" && if st.cut { others().min().is_some_and(|x| st.points[me] > x) } else { others().max().is_some_and(|x| st.points[me] < x) };
    behind
        .then(|| find(&|k| !mine(k) && open(k)))
        .flatten()
        // Otherwise close the highest target still live, then any remaining (dead) one.
        .or_else(|| find(&|k| mine(k) && open(k)))
        .or_else(|| find(&mine))
        .or_else(|| find(&open))
        .unwrap_or(20)
}
/// Bull-off dart for a bot: 50 (inner bull), 25 (outer bull) or 0
pub fn bull_off(lv: i64) -> i64 {
    match throw_at(&d(25, 2), level(lv).dsig * 1.6) {
        Dart { n: 25, m: 2, .. } => 50,
        Dart { n: 25, .. } => 25,
        _ => 0,
    }
}
