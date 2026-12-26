//! Statistics over many matches, and how numbers are written. (js/screens/stats.js, js/ui.js)
use crate::{json::J, teams::is_winner};

/// toFixed(n): JavaScript rounds an exact half away from zero
pub fn fixed(x: f64, n: usize) -> String {
    let long = format!("{x:.40}");
    let tail = long.split_once('.').map_or("", |p| &p.1[n..]);
    if tail.strip_prefix('5').is_some_and(|r| r.bytes().all(|b| b == b'0')) {
        return format!("{:.n$}", x + x.signum() * 0.1f64.powi(n as i32 + 1));
    }
    let s = format!("{x:.n$}");
    if x == 0.0 { s.trim_start_matches('-').into() } else { s }
}
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}
pub fn fmt1(x: f64) -> String {
    fixed(js_round(x * 100.0) / 100.0, 2)
}
pub fn fmt_pct(x: f64) -> String {
    fixed(js_round(x * 10.0) / 10.0, 1) + "%"
}

/// The matches of a player with their own statistics, oldest first
pub fn player_matches<'a>(matches: &'a J, pid: &str, types: &[&str]) -> Vec<(&'a J, &'a J)> {
    matches
        .a()
        .iter()
        .rev()
        .filter(|m| types.contains(&m["type"].s()))
        .filter_map(|m| Some((m, &m["stats"][m["players"].a().iter().position(|p| p["id"].s() == pid)?])))
        .collect()
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct X01Sum {
    pub n: usize,
    pub wins: i64,
    pub multi: i64,
    pub points: f64,
    pub darts: f64,
    pub f9p: f64,
    pub f9d: f64,
    pub t180: f64,
    pub t140: f64,
    pub t100: f64,
    pub t60: f64,
    pub dbl: f64,
    pub co: f64,
    pub hi_co: f64,
    pub high: f64,
    pub best: Option<f64>,
    pub series: Vec<f64>,
    pub avg: f64,
    pub f9: f64,
    pub co_pct: f64,
}
pub fn aggregate_x01(matches: &J, pid: &str) -> X01Sum {
    let list = player_matches(matches, pid, &["x01"]);
    let mut a = X01Sum { n: list.len(), ..Default::default() };
    let mut co_dbl = 0.0;
    for (m, s) in list {
        if m["players"].len() > 1 {
            a.multi += 1;
            a.wins += is_winner(m, pid) as i64;
        }
        a.points += s["points"].n();
        a.darts += s["darts"].n();
        a.f9p += s["f9points"].n();
        a.f9d += s["f9darts"].n();
        a.t180 += s["t180"].n();
        a.t140 += s["t140"].n();
        a.t100 += s["t100"].n();
        a.t60 += s["t60"].n();
        a.dbl += s["dblDarts"].n();
        a.co += s["checkouts"].n();
        // older versions did not save how many finishes belong to the counted darts
        co_dbl += s["coDbl"].num().unwrap_or(if m["config"]["out"].s() == "straight" { 0.0 } else { s["checkouts"].n().min(s["dblDarts"].n()) });
        a.hi_co = a.hi_co.max(s["hiCo"].n());
        a.high = a.high.max(s["high"].n());
        // older versions also took legs won at the bull; without a finish it can only be one of those
        let finished = s["checkouts"].n() > 0.0 || m["config"]["teams"].yes();
        if let Some(b) = s["bestLeg"].num().filter(|_| finished) {
            a.best = Some(a.best.map_or(b, |x| x.min(b)));
        }
        a.series.push(s["avg"].n());
    }
    let per = |x: f64, y: f64, k: f64| if y != 0.0 { x / y * k } else { 0.0 };
    a.avg = per(a.points, a.darts, 3.0);
    a.f9 = per(a.f9p, a.f9d, 3.0);
    a.co_pct = per(co_dbl, a.dbl, 100.0);
    a
}

/// 1.2.5 < 1.2.5a < 1.2.6 < 0.1.0 < 0.1.1: the numbers started again at 0.1.0 after 1.3.4 (js/native.js)
pub fn newer(a: &str, b: &str) -> bool {
    fn parse(v: &str) -> Option<(bool, u64, u64, u64, u32)> {
        let v = v.trim();
        let v = v.strip_prefix('v').unwrap_or(v);
        let (v, letter) = match v.char_indices().last()? {
            (i, c) if c.is_ascii_lowercase() => (&v[..i], c as u32),
            _ => (v, 0),
        };
        let mut p = v.split('.').map(|x| x.bytes().all(|b| b.is_ascii_digit()).then(|| x.parse().ok())?);
        let (a, b, c) = (p.next()??, p.next()??, p.next()??);
        let r = (a == 0 && b > 0, a, b, c, letter);
        p.next().is_none().then_some(r)
    }
    matches!((parse(a), parse(b)), (Some(x), Some(y)) if x > y)
}
