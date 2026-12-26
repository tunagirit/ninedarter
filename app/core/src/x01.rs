//! X01 with solo and team play. The state comes from replaying the list of actions, so undo is trivial.
//! Scores, legs and sets belong to sides (a player or a team); visits are attributed to the thrower. (js/engines/x01.js)
use crate::darts::{evaluate, Dart, Rule, Rules};
use crate::{bot, jo, json::J, teams};

/*
config = { start: 501, in: 'straight'|'double'|'master', out: 'double'|'straight'|'master',
  sets: false, setsToWin: 1, legsToWin: 3 (per set when sets=true), players: [{id, name, hue, shape, bot?: level}], teams?: [[player index...], ...],
  rounds: 0 = no limit; otherwise when that many rounds pass without a checkout a bull-off decides the leg }
action = { darts?: [{n,m}], score?: number, dartsUsed?: 1..3, dbl?: 0..3 } or, during a bull-off, { bull: 0|25|50 }
*/

#[derive(Clone, PartialEq, Debug)]
pub struct Visit {
    pub p: usize,
    pub s: usize,
    pub before: i64,
    pub score: i64,
    pub raw: Option<i64>,
    pub bust: bool,
    pub checkout: bool,
    pub used: i64,
    pub dbl: i64,
    pub darts: Option<Vec<Dart>>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Leg {
    pub set: i64,
    pub leg: i64,
    pub winner: usize,
    pub starter: usize,
    pub visits: Vec<Visit>,
    pub bulloff: Option<Vec<BullDart>>,
}
/// One dart of a bull-off: side, player, 0 | 25 | 50, round
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BullDart {
    pub s: usize,
    pub p: usize,
    pub v: i64,
    pub r: i64,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Bulloff {
    pub order: Vec<usize>,
    pub throws: Vec<(usize, i64)>,
    pub round: i64,
    pub history: Vec<BullDart>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Event {
    pub kind: &'static str,
    pub side: usize,
    pub p: usize,
    pub bulloff: bool,
}
impl Event {
    pub fn new(kind: &'static str) -> Self {
        Event { kind, side: 0, p: 0, bulloff: false }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct X01 {
    pub n: usize,
    pub sides: Vec<Vec<usize>>,
    pub rules: Rules,
    pub remaining: Vec<i64>,
    pub opened: Vec<bool>,
    pub legs_won: Vec<i64>,
    pub sets_won: Vec<i64>,
    pub total_legs_won: Vec<i64>,
    /// visits thrown by each side (drives the rotation inside a team)
    pub turns: Vec<usize>,
    pub leg_starter: usize,
    pub set_starter: usize,
    pub side: usize,
    pub current: usize,
    pub set: i64,
    pub leg: i64,
    pub visits: Vec<Visit>,
    pub legs: Vec<Leg>,
    pub finished: bool,
    pub winner: Option<usize>,
    pub event: Option<Event>,
    pub bulloff: Option<Bulloff>,
    pub last_bull: bool,
}

pub fn compute(config: &J, actions: &[J]) -> X01 {
    let sides = teams::sides_of(config);
    let n = sides.len();
    let first = teams::first_side(config, n);
    let rules = Rules { inn: Rule::of(&config["in"], Rule::Straight), out: Rule::of(&config["out"], Rule::Double) };
    let mut s = X01 {
        n, rules,
        remaining: vec![config["start"].i(); n],
        opened: vec![rules.inn == Rule::Straight; n],
        legs_won: vec![0; n], sets_won: vec![0; n], total_legs_won: vec![0; n], turns: vec![0; n],
        leg_starter: first, set_starter: first, side: first, current: sides[first][0],
        set: 1, leg: 1, visits: vec![], legs: vec![], finished: false, winner: None, event: None, bulloff: None, last_bull: false, sides,
    };
    for a in actions {
        s.apply(config, a);
    }
    s
}

pub(crate) fn reached(have: i64, want: &J) -> bool {
    want.num().is_some_and(|w| have as f64 >= w)
}
/// Bull-off order for the given sides, starting from the side that started the leg
pub(crate) fn bulloff_order(list: impl Iterator<Item = usize>, starter: usize, n: usize) -> Vec<usize> {
    let mut l: Vec<usize> = list.collect();
    l.sort_by_key(|a| (a + n - starter) % n);
    l
}
impl Bulloff {
    pub(crate) fn new(starter: usize, n: usize) -> Self {
        Bulloff { order: bulloff_order(0..n, starter, n), throws: vec![], round: 1, history: vec![] }
    }
    pub fn thrown(&self, side: usize) -> Option<i64> {
        self.throws.iter().rev().find(|t| t.0 == side).map(|t| t.1)
    }
    /// Takes one dart. Ok(side): that side won. Err((side, tie)): that side throws next.
    pub(crate) fn dart(&mut self, a: &J, s: usize, p: usize, starter: usize, n: usize) -> Result<usize, (usize, bool)> {
        let v = match a["bull"].i() {
            50 => 50,
            25 => 25,
            _ => 0,
        };
        self.throws.push((s, v));
        self.history.push(BullDart { s, p, v, r: self.round });
        let i = self.order.iter().position(|x| *x == s).unwrap_or(0);
        if i + 1 < self.order.len() {
            return Err((self.order[i + 1], false));
        }
        // everyone threw: best dart wins, a tie at the top throws again
        let best = self.order.iter().filter_map(|x| self.thrown(*x)).max();
        let top: Vec<usize> = self.order.iter().copied().filter(|x| self.thrown(*x) == best).collect();
        if top.len() == 1 {
            return Ok(top[0]);
        }
        self.order = bulloff_order(top.into_iter(), starter, n);
        self.throws.clear();
        self.round += 1;
        Err((self.order[0], true))
    }
}

impl X01 {
    fn thrower(&self, side: usize) -> usize {
        self.sides[side][self.turns[side] % self.sides[side].len()]
    }
    fn turn_to(&mut self, side: usize) {
        self.side = side;
        self.current = self.thrower(side);
    }
    fn apply(&mut self, config: &J, a: &J) {
        if self.finished {
            return;
        }
        if self.bulloff.is_some() {
            return self.apply_bulloff(config, a);
        }
        self.last_bull = false;
        if a["darts"].no() && !a["score"].is_num() {
            return;
        }
        let (side, p) = (self.side, self.current);
        let before = self.remaining[side];
        let v = if a["darts"].yes() {
            let darts = Dart::list(&a["darts"]);
            let e = evaluate(before, &darts, self.rules, self.opened[side]);
            self.opened[side] = e.opened;
            Visit { p, s: side, before, score: e.score, raw: None, bust: e.bust, checkout: e.checkout, used: if e.bust { 3 } else { e.used }, dbl: e.dbl, darts: Some(darts) }
        } else {
            let sc = a["score"].i();
            let after = before - sc;
            let bust = after < 0 || (after == 1 && self.rules.out != Rule::Straight);
            let checkout = !bust && after == 0;
            if sc > 0 {
                self.opened[side] = true;
            }
            let dbl = a["dbl"].num().map_or(checkout as i64, |d| d as i64);
            let used = if checkout && a["dartsUsed"].yes() { a["dartsUsed"].i() } else { 3 };
            Visit { p, s: side, before, score: if bust { 0 } else { sc }, raw: Some(sc), bust, checkout, used, dbl, darts: None }
        };
        self.turns[side] += 1;
        self.event = None;
        if !v.bust {
            self.remaining[side] = before - v.score;
        }
        let out = v.checkout;
        self.visits.push(v);
        if out {
            return self.win_leg(config, side, p, false);
        }
        self.turn_to((side + 1) % self.n);
        if config["rounds"].n() > 0.0 && self.visits.len() % self.n == 0 && self.rounds_done() as f64 >= config["rounds"].n() {
            // round limit reached without a checkout: a bull-off decides the leg
            let b = Bulloff::new(self.leg_starter, self.n);
            self.event = Some(Event::new("bulloff"));
            self.turn_to(b.order[0]);
            self.bulloff = Some(b);
        }
    }
    /// Rounds completed in the current leg
    pub fn rounds_done(&self) -> usize {
        self.visits.len() / self.n
    }
    /// Bull-off dart: { bull: 0 | 25 | 50 }. Inner bull beats outer bull beats a miss; a tie at the top throws again.
    fn apply_bulloff(&mut self, config: &J, a: &J) {
        let (side, p) = (self.side, self.current);
        let Some(b) = self.bulloff.as_mut() else { return };
        let r = b.dart(a, side, p, self.leg_starter, self.n);
        self.turns[side] += 1;
        self.event = None;
        self.last_bull = true;
        match r {
            Ok(w) => self.win_leg(config, w, p, true),
            Err((next, tie)) => {
                if tie {
                    self.event = Some(Event::new("bulloffTie"));
                }
                self.turn_to(next);
            }
        }
    }
    fn win_leg(&mut self, config: &J, side: usize, p: usize, by_bull: bool) {
        let bulloff = self.bulloff.take().map(|b| b.history);
        self.legs.push(Leg { set: self.set, leg: self.leg, winner: side, starter: self.leg_starter, visits: std::mem::take(&mut self.visits), bulloff });
        self.legs_won[side] += 1;
        self.total_legs_won[side] += 1;
        self.event = Some(Event { kind: "leg", side, p, bulloff: by_bull });
        let mut new_set = false;
        let mut over = false;
        if reached(self.legs_won[side], &config["legsToWin"]) {
            if config["sets"].yes() {
                self.sets_won[side] += 1;
                self.event = Some(Event { kind: "set", side, p, bulloff: false });
                new_set = true;
                over = reached(self.sets_won[side], &config["setsToWin"]);
            } else {
                over = true;
            }
        }
        if over {
            // the last leg is kept in `legs`
            self.finished = true;
            self.winner = Some(side);
            self.event = Some(Event { kind: "match", side, p, bulloff: false });
            return;
        }
        if new_set {
            self.legs_won = vec![0; self.n];
            self.set += 1;
            self.leg = 1;
            self.set_starter = (self.set_starter + 1) % self.n;
            self.leg_starter = self.set_starter;
        } else {
            self.leg += 1;
            self.leg_starter = (self.leg_starter + 1) % self.n;
        }
        self.remaining = vec![config["start"].i(); self.n];
        self.opened = vec![self.rules.inn == Rule::Straight; self.n];
        self.turn_to(self.leg_starter);
    }
    /// Current-leg average for a side
    pub fn side_avg(&self, side: usize) -> f64 {
        avg(self.visits.iter().filter(|v| v.s == side))
    }
    pub fn side_darts(&self, side: usize) -> i64 {
        self.visits.iter().filter(|v| v.s == side).map(|v| v.used).sum()
    }
    /// Match average for a side across all visits
    pub fn side_match_avg(&self, side: usize) -> f64 {
        avg(self.legs.iter().flat_map(|l| &l.visits).chain(&self.visits).filter(|v| v.s == side))
    }
}
fn avg<'a>(l: impl Iterator<Item = &'a Visit>) -> f64 {
    let (p, d) = l.fold((0, 0), |(p, d), v| (p + v.score, d + v.used));
    if d > 0 {
        (p as f64 / d as f64) * 3.0
    } else {
        0.0
    }
}

pub fn bot_action(s: &X01, config: &J) -> Option<J> {
    let level = config["players"][s.current]["bot"].i();
    if level == 0 || s.finished {
        return None;
    }
    if s.bulloff.is_some() {
        return Some(jo! { "bull": bot::bull_off(level) });
    }
    Some(jo! { "darts": bot::x01_visit(s.remaining[s.side], s.rules, s.opened[s.side], level) })
}

/// Per-player statistics for the whole match (by thrower), as they are saved.
pub fn stats(s: &X01, config: &J) -> J {
    let running = Leg { set: 0, leg: 0, winner: usize::MAX, starter: 0, visits: s.visits.clone(), bulloff: None };
    let legs: Vec<&Leg> = s.legs.iter().chain((!s.visits.is_empty()).then_some(&running)).collect();
    (0..config["players"].len())
        .map(|p| {
            let my = s.sides.iter().position(|sd| sd.contains(&p));
            let (mut points, mut darts, mut f9p, mut f9d) = (0, 0, 0, 0);
            let (mut t180, mut t140, mut t100, mut t60) = (0, 0, 0, 0);
            let (mut high, mut hi_co, mut co, mut co_dbl, mut dbl, mut busts, mut visits) = (0, 0, 0, 0, 0, 0, 0);
            let mut best: Option<i64> = None;
            for leg in &legs {
                let (mut k, mut leg_darts) = (0, 0);
                for v in &leg.visits {
                    if Some(v.s) == my {
                        leg_darts += v.used;
                    }
                    if v.p != p {
                        continue;
                    }
                    points += v.score;
                    darts += v.used;
                    visits += 1;
                    if k < 3 {
                        f9p += v.score;
                        f9d += v.used;
                    }
                    k += 1;
                    match v.score {
                        180 => t180 += 1,
                        140.. => t140 += 1,
                        100.. => t100 += 1,
                        60.. => t60 += 1,
                        _ => {}
                    }
                    high = high.max(v.score);
                    busts += v.bust as i64;
                    dbl += v.dbl;
                    if v.checkout {
                        co += 1;
                        co_dbl += (v.dbl > 0) as i64; // a finish without darts at a double says nothing about them
                        hi_co = hi_co.max(v.score);
                    }
                }
                // a leg decided at the bull was not finished: no record
                if Some(leg.winner) == my && leg.bulloff.is_none() && visits > 0 && best.is_none_or(|b| leg_darts < b) {
                    best = Some(leg_darts);
                }
            }
            let per = |a: i64, b: i64, x: f64| if b != 0 { (a as f64 / b as f64) * x } else { 0.0 };
            jo! {
                "points": points, "darts": darts, "f9points": f9p, "f9darts": f9d, "t180": t180, "t140": t140, "t100": t100, "t60": t60, "high": high, "hiCo": hi_co,
                "checkouts": co, "coDbl": co_dbl, "dblDarts": dbl, "bestLeg": best, "legsWon": my.map(|m| s.total_legs_won[m]), "busts": busts, "visits": visits,
                "avg": per(points, darts, 3.0), "f9avg": per(f9p, f9d, 3.0), "coPct": per(co_dbl, dbl, 100.0)
            }
        })
        .collect()
}

// ---------- the state as the JavaScript version has it (for the comparison) ----------
impl From<&Visit> for J {
    fn from(v: &Visit) -> J {
        let mut o = jo! { "p": v.p, "s": v.s, "before": v.before, "score": v.score, "bust": v.bust, "checkout": v.checkout, "dartsUsed": v.used, "dbl": v.dbl };
        if let Some(r) = v.raw {
            o.set("raw", r);
        }
        if let Some(d) = &v.darts {
            o.set("darts", d.clone());
        }
        o
    }
}
pub(crate) fn history_j(h: &Option<Vec<BullDart>>) -> J {
    h.as_ref().map(|h| h.iter().map(|b| jo! { "s": b.s, "p": b.p, "v": b.v, "r": b.r }).collect::<J>()).into()
}
pub(crate) fn bulloff_j(b: &Option<Bulloff>) -> J {
    b.as_ref().map(|b| jo! { "order": b.order.clone(), "round": b.round, "history": history_j(&Some(b.history.clone())) }).into()
}
pub(crate) fn event_j(e: &Option<Event>) -> J {
    e.as_ref().map(|e| if e.kind.starts_with("bulloff") { jo! { "type": e.kind } } else { jo! { "type": e.kind, "side": e.side, "p": e.p } }).into()
}
impl From<&X01> for J {
    fn from(s: &X01) -> J {
        let vs = |l: &[Visit]| l.iter().map(J::from).collect::<J>();
        jo! {
            "n": s.n, "sides": s.sides.clone(), "remaining": s.remaining.clone(), "opened": s.opened.clone(), "legsWon": s.legs_won.clone(), "setsWon": s.sets_won.clone(), "totalLegsWon": s.total_legs_won.clone(),
            "turns": s.turns.clone(), "legStarter": s.leg_starter, "setStarter": s.set_starter, "side": s.side, "current": s.current, "set": s.set, "leg": s.leg, "visits": vs(&s.visits),
            "legs": s.legs.iter().map(|l| jo! { "set": l.set, "leg": l.leg, "winner": l.winner, "starter": l.starter, "visits": vs(&l.visits), "bulloff": history_j(&l.bulloff) }).collect::<J>(),
            "finished": s.finished, "winner": s.winner, "event": event_j(&s.event), "bulloff": bulloff_j(&s.bulloff), "lastBull": s.last_bull
        }
    }
}
