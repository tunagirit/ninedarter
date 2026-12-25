//! Online play: both devices work out the match from the same list of visits. (js/online/rules.js)
//! Everything that comes from the other player is untrusted: odd games and visits are ignored, on both sides in the same way.
use crate::darts::{is_valid_visit_score, min_checkout_darts};
use crate::{game, game::State, jo, json::J};

pub const STARTS: [i64; 3] = [301, 501, 701];
pub const OUTS: [&str; 3] = ["double", "straight", "master"];
pub const CMODES: [&str; 2] = ["cricket", "tactics"];
pub const MAX_LEGS: i64 = 7;

fn pick(v: &J, list: &[&'static str]) -> &'static str {
    list.iter().find(|x| **x == v.s()).unwrap_or(&list[0])
}
/// The short form that is stored on the server: { t, s, o, l } or { t, m, l }. Null when it is not a game.
pub fn clean_game(g: &J) -> J {
    let l = g["l"].int().filter(|l| (1..=MAX_LEGS).contains(l)).unwrap_or(1);
    match g["t"].s() {
        "x01" => jo! { "t": "x01", "s": g["s"].int().filter(|s| STARTS.contains(s)).unwrap_or(501), "o": pick(&g["o"], &OUTS), "l": l },
        "cricket" => jo! { "t": "cricket", "m": pick(&g["m"], &CMODES), "l": l },
        _ => J::Null,
    }
}
/// The match configuration both sides use. players: [host, guest]
pub fn config_of(g: &J, players: &J, first: i64) -> J {
    let (l, first) = (&g["l"], (first == 1) as i32);
    if g["t"].s() == "x01" {
        jo! { "players": players, "first": first, "start": &g["s"], "in": "straight", "out": &g["o"], "sets": false, "fmt": "first", "legsN": l, "setsN": 1, "legsToWin": l, "setsToWin": 1, "rounds": 0 }
    } else {
        jo! { "players": players, "first": first, "mode": &g["m"], "scoring": "penalty", "no1011": false, "rounds": 0, "legsToWin": l, "selfScore": true }
    }
}
fn dart(d: &J) -> Option<J> {
    let n = d["n"].int()?;
    if n == 0 {
        return Some(jo! { "n": 0, "m": 1 });
    }
    let m = d["m"].int()?;
    ((1..=20).contains(&n) || n == 25).then_some(())?;
    (1..=if n == 25 { 2 } else { 3 }).contains(&m).then(|| jo! { "n": n, "m": m })
}
pub fn clean_darts(l: &J) -> Option<J> {
    (1..=3).contains(&l.len()).then(|| l.a().iter().map(dart).collect::<Option<Vec<J>>>())?.map(J::from)
}
/// A visit as the engines expect it. s: the state it is played in.
pub fn clean_act(kind: &str, a: &J, s: &State) -> Option<J> {
    if a["darts"].yes() {
        return clean_darts(&a["darts"]).map(|d| jo! { "darts": d });
    }
    let State::X01(s) = s else { return None };
    let score = a["score"].int().filter(|s| kind == "x01" && is_valid_visit_score(*s))?;
    let before = s.remaining[s.side];
    let mut out = jo! { "score": score, "dbl": a["dbl"].int().filter(|d| (0..=3).contains(d)).unwrap_or(0) };
    if score == before {
        let min = min_checkout_darts(before, s.rules.out)?;
        out.set("dartsUsed", a["dartsUsed"].int().map_or(3, |u| u.max(min).min(3)));
    }
    Some(out)
}

pub struct Fold {
    pub actions: Vec<J>,
    pub by: Vec<i64>,
    pub state: State,
    /// used[i]: did entry i count?
    pub used: Vec<bool>,
}
/// log: (0 | 1 who sent it, action)
pub fn fold(kind: &str, config: &J, log: &[(i64, J)]) -> Option<Fold> {
    let (mut actions, mut by, mut used): (Vec<J>, Vec<i64>, Vec<bool>) = Default::default();
    let mut state = game::compute(kind, config, &actions)?;
    for (b, a) in log {
        let mut ok = false;
        if state.finished() {
        } else if a["undo"].yes() {
            if by.last() == Some(b) {
                actions.pop();
                by.pop();
                ok = true;
            }
        } else if state.current() as i64 == *b {
            if let Some(c) = clean_act(kind, a, &state) {
                actions.push(c);
                by.push(*b);
                ok = true;
            }
        }
        if ok {
            state = game::compute(kind, config, &actions)?;
        }
        used.push(ok);
    }
    Some(Fold { actions, by, state, used })
}
