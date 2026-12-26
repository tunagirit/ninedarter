//! Cricket / Tactics / Fullboard / Akyaka with selectable scoring, solo or teams. (js/engines/cricket.js)
use crate::darts::Dart;
use crate::x01::{bulloff_j, event_j, history_j, reached, BullDart, Bulloff, Event};
use crate::{bot, jo, json::J, teams};

/// Targets are numbers, 25 (bull) and these three
pub const BED_D: i32 = 26; // double bed
pub const BED_T: i32 = 27; // treble bed
pub const HOUSE: i32 = 28; // three darts of a visit in one number (older matches: the bullseye area)
const NONE: i32 = -1;

pub fn target_name(t: i32) -> String {
    match t {
        BED_D => "D".into(),
        BED_T => "T".into(),
        HOUSE => "H".into(),
        n => n.to_string(),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Cricket,
    Tactics,
    /// a double/treble on an active number is either number marks or 1 bed mark (player's choice)
    Fullboard,
    /// one after the other: only the next open target counts, no points
    Akyaka,
}
impl Mode {
    pub fn of(config: &J) -> Mode {
        match config["mode"].s() {
            "tactics" => Mode::Tactics,
            "fullboard" => Mode::Fullboard,
            "akyaka" => Mode::Akyaka,
            _ => Mode::Cricket,
        }
    }
    pub fn name(self) -> &'static str {
        ["cricket", "tactics", "fullboard", "akyaka"][self as usize]
    }
}

/* config = { mode, scoring, no1011, legsToWin, rounds (0 = unlimited), players, teams? }
   scoring:
     none    = no penalty, first to close everything wins
     penalty = extra marks on a target you closed are penalty points for opponents who still have it open (lowest wins)
     master  = like penalty, but only doubles/trebles write penalty (a single never does): 2 marks on 20 + T20 = 40 penalty
   legacy (older matches): points = extra hits score for yourself (highest wins) · double = penalty x2
   config.selfScore = true (all new matches): penalty / master marks score for YOU instead:
     close everything AND have at least as many points as every opponent to win; highest score wins.
   config.houses = true (all new Fullboard matches): Bull is a target of its own, and three darts of a visit in one number
     (any part of it) can count as 1 mark on the house instead; before that the bull was the house: outer bull 1, inner bull 2.
   Round limit: when `rounds` complete without a winner the leg is decided by a bull-off. */
pub fn targets_of(config: &J) -> Vec<i32> {
    let mode = Mode::of(config);
    let mut t: Vec<i32> = match mode {
        Mode::Cricket | Mode::Akyaka => vec![20, 19, 18, 17, 16, 15, 25],
        Mode::Tactics => (10..=20).rev().collect(),
        Mode::Fullboard => (10..=20).rev().chain(config["houses"].yes().then_some(25)).chain([BED_D, BED_T, HOUSE]).collect(),
    };
    if matches!(mode, Mode::Fullboard | Mode::Tactics) && config["no1011"].yes() {
        t.retain(|x| *x != 10 && *x != 11);
    }
    t
}
pub fn scoring_of(config: &J) -> String {
    if config["mode"].s() == "akyaka" {
        return "none".into();
    }
    if config["scoring"].yes() {
        return config["scoring"].text();
    }
    if config["cutthroat"].yes() || config["variant"].s() == "cutthroat" { "penalty" } else { "points" }.into()
}

#[derive(Clone, PartialEq, Debug)]
pub struct Visit {
    pub p: usize,
    pub s: usize,
    pub darts: Vec<Dart>,
    pub marks: i64,
    pub used: usize,
    pub tap: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Leg {
    pub leg: i64,
    pub winner: usize,
    pub visits: Vec<Visit>,
    pub bulloff: Option<Vec<BullDart>>,
}
type Marks = [i32; 29];
#[derive(Clone, PartialEq, Debug)]
pub struct Cricket {
    pub n: usize,
    pub sides: Vec<Vec<usize>>,
    pub mode: Mode,
    pub scoring: String,
    pub targets: Vec<i32>,
    /// extra marks go to the opponents as penalty
    pub cut: bool,
    pub master: bool,
    pub mult: i64,
    pub marks: Vec<Marks>,
    pub points: Vec<i64>,
    pub legs_won: Vec<i64>,
    pub turns: Vec<usize>,
    pub leg_starter: usize,
    pub side: usize,
    pub current: usize,
    pub leg: i64,
    pub visits: Vec<Visit>,
    pub legs: Vec<Leg>,
    pub finished: bool,
    pub winner: Option<usize>,
    pub event: Option<Event>,
    pub leg_over: bool,
    pub bulloff: Option<Bulloff>,
}

pub fn compute(config: &J, actions: &[J]) -> Cricket {
    let sides = teams::sides_of(config);
    let n = sides.len();
    let first = teams::first_side(config, n);
    let scoring = scoring_of(config);
    let mut s = Cricket {
        n,
        mode: Mode::of(config),
        targets: targets_of(config),
        cut: config["selfScore"].no() && matches!(&*scoring, "penalty" | "double" | "master"),
        master: scoring == "master",
        mult: if scoring == "double" { 2 } else { 1 },
        scoring,
        marks: vec![], points: vec![], legs_won: vec![0; n], turns: vec![0; n],
        leg_starter: first, side: first, current: sides[first][0], leg: 1, visits: vec![], legs: vec![],
        finished: false, winner: None, event: None, leg_over: false, bulloff: None, sides,
    };
    s.new_leg();
    for a in actions {
        s.apply(config, a);
    }
    s
}

impl Cricket {
    pub fn seq(&self) -> bool {
        self.mode == Mode::Akyaka
    }
    pub fn has(&self, side: usize, t: i32) -> bool {
        usize::try_from(t).ok().and_then(|t| self.marks[side].get(t)).is_some_and(|m| *m != NONE)
    }
    pub fn mark_of(&self, side: usize, t: i32) -> i32 {
        self.marks[side][t as usize]
    }
    /// Fullboard: does a double/treble on number n need the number-or-bed choice? The inner bull is a double too.
    pub fn needs_bed_choice(&self, d: &Dart) -> bool {
        self.mode == Mode::Fullboard && d.m >= 2 && d.n > 0 && self.has(0, d.n)
    }
    fn all_same(&self, l: &[Dart]) -> bool {
        self.mode == Mode::Fullboard && self.has(0, 25) && l.len() == 3 && l[0].n > 0 && l.iter().all(|d| d.n == l[0].n)
    }
    /// Fullboard: what dart `d` can count for after the darts `rest` of the same visit; one entry = nothing to ask.
    /// Three darts in one number: the house comes first, and a choice that would give nothing is left out.
    pub fn choices(&self, rest: &[Dart], d: Dart) -> Vec<Dart> {
        let side = self.side;
        let d = Dart { bed: None, house: false, ..d };
        let mut l = vec![d];
        if self.needs_bed_choice(&d) {
            l.push(Dart { bed: Some(true), ..d });
        }
        let visit = |x: Dart| rest.iter().map(|r| Dart { house: false, ..*r }).chain([x]).collect::<Vec<_>>();
        if self.all_same(&visit(d)) && (self.mark_of(side, HOUSE) < 3 || (self.scoring != "none" && (0..self.n).any(|o| self.mark_of(o, HOUSE) < 3))) {
            l.retain(|x| self.clone().throw(side, &visit(*x)).0 > 0);
            l.insert(0, Dart { house: true, ..d });
        }
        l
    }
    /// Akyaka: the next target this side still has to close (in order)
    pub fn next_target(&self, side: usize) -> Option<i32> {
        self.targets.iter().copied().find(|t| self.mark_of(side, *t) < 3)
    }
    fn new_leg(&mut self) {
        let mut m = [NONE; 29];
        for t in &self.targets {
            m[*t as usize] = 0;
        }
        self.marks = vec![m; self.n];
        self.points = vec![0; self.n];
        self.visits.clear();
        self.bulloff = None;
    }
    pub fn closed_all(&self, side: usize) -> bool {
        self.next_target(side).is_none()
    }
    /// Rounds completed in the current leg
    pub fn rounds_done(&self) -> usize {
        self.visits.iter().filter(|v| !v.tap).count() / self.n
    }
    fn leg_winner(&self) -> Option<usize> {
        (0..self.n).filter(|s| self.closed_all(*s)).find(|side| {
            let mine = self.points[*side];
            self.scoring == "none" || self.points.iter().enumerate().filter(|(i, _)| i != side).all(|(_, o)| if self.cut { mine <= *o } else { mine >= *o })
        })
    }
    /// Apply `hits` marks on target `key` for `side`, worth `val` per extra mark; `dm` = the dart's multiplier. Returns counted marks.
    fn mark(&mut self, side: usize, key: i32, hits: i32, val: i64, dm: i32) -> i64 {
        if !self.has(side, key) || hits <= 0 {
            return 0;
        }
        let k = key as usize;
        let cur = self.marks[side][k];
        if self.seq() {
            // Akyaka: only the next target in order counts; extra hits are wasted, there is no scoring
            if self.next_target(side) != Some(key) {
                return 0;
            }
            let add = hits.min(3 - cur);
            self.marks[side][k] += add;
            return add as i64;
        }
        let close = hits.min((3 - cur).max(0));
        let extra = (hits - close) as i64;
        self.marks[side][k] = (cur + hits).min(3);
        let mut counted = close as i64;
        // master penalty: a single dart never writes penalty
        if extra > 0 && self.scoring != "none" && !(self.master && dm < 2) {
            let open: Vec<usize> = (0..self.n).filter(|o| *o != side && self.marks[*o][k] < 3).collect();
            if !open.is_empty() {
                counted += extra;
                if self.cut {
                    for o in open {
                        self.points[o] += extra * val * self.mult;
                    }
                } else {
                    self.points[side] += extra * val;
                }
            }
        }
        counted
    }
    fn dart(&mut self, side: usize, d: &Dart) -> i64 {
        if d.n == 0 {
            return 0;
        }
        let (n, m) = (d.n as i64, d.m as i64);
        match self.mode {
            Mode::Fullboard => {
                if d.n == 25 && !self.has(side, 25) {
                    return self.mark(side, HOUSE, d.m, 25, d.m); // outer bull 1 mark, inner bull 2 marks
                }
                if d.m >= 2 && (d.bed == Some(true) || !self.has(side, d.n)) {
                    return self.mark(side, if d.m == 2 { BED_D } else { BED_T }, 1, n * m, d.m);
                }
                self.mark(side, d.n, d.m, n, d.m)
            }
            _ => self.mark(side, d.n, d.m, n, d.m),
        }
    }
    /// The darts of a visit up to the one that wins the leg: marks, darts used, winner
    fn throw(&mut self, side: usize, darts: &[Dart]) -> (i64, usize, Option<usize>) {
        if self.all_same(darts) && darts.iter().any(|d| d.house) {
            let marks = self.mark(side, HOUSE, 1, darts.iter().map(Dart::value).sum(), 3);
            return (marks, 3, self.leg_winner());
        }
        let mut marks = 0;
        for (i, d) in darts.iter().enumerate() {
            marks += self.dart(side, d);
            if let Some(w) = self.leg_winner() {
                return (marks, i + 1, Some(w));
            }
        }
        (marks, darts.len(), None)
    }
    fn turn_to(&mut self, side: usize) {
        self.side = side;
        self.current = self.sides[side][self.turns[side] % self.sides[side].len()];
    }
    fn end_leg(&mut self, config: &J, w: usize, p: usize) {
        let visits = std::mem::take(&mut self.visits);
        self.legs.push(Leg { leg: self.leg, winner: w, visits, bulloff: self.bulloff.as_ref().map(|b| b.history.clone()) });
        self.legs_won[w] += 1;
        self.event = Some(Event { kind: "leg", side: w, p, bulloff: self.bulloff.is_some() });
        if reached(self.legs_won[w], &config["legsToWin"]) {
            self.finished = true;
            self.winner = Some(w);
            self.event = Some(Event { kind: "match", side: w, p, bulloff: false });
            return;
        }
        self.leg += 1;
        self.leg_starter = (self.leg_starter + 1) % self.n;
        self.new_leg();
        self.turn_to(self.leg_starter);
    }
    fn apply_bulloff(&mut self, config: &J, a: &J) {
        let (side, p) = (self.side, self.current);
        let Some(b) = self.bulloff.as_mut() else { return };
        let r = b.dart(a, side, p, self.leg_starter, self.n);
        self.turns[side] += 1;
        self.event = None;
        match r {
            Ok(w) => self.end_leg(config, w, p),
            Err((next, tie)) => {
                if tie {
                    self.event = Some(Event::new("bulloffTie"));
                }
                self.turn_to(next);
            }
        }
    }
    fn apply(&mut self, config: &J, a: &J) {
        if self.finished {
            return;
        }
        if self.bulloff.is_some() {
            return self.apply_bulloff(config, a);
        }
        if a["tap"].yes() {
            return self.apply_tap(config, &a["tap"]);
        }
        if a["darts"].no() {
            return;
        }
        let (side, p) = (self.side, self.current);
        let mut darts = Dart::list(&a["darts"]);
        let (marks, used, w) = self.throw(side, &darts);
        darts.truncate(used);
        self.visits.push(Visit { p, s: side, darts, marks, used, tap: false });
        self.turns[side] += 1;
        self.event = None;
        if let Some(w) = w {
            return self.end_leg(config, w, p);
        }
        self.turn_to((side + 1) % self.n);
        if config["rounds"].n() > 0.0 && self.visits.len() % self.n == 0 && self.rounds_done() as f64 >= config["rounds"].n() {
            let b = Bulloff::new(self.leg_starter, self.n);
            self.event = Some(Event::new("bulloff"));
            self.turn_to(b.order[0]);
            self.bulloff = Some(b);
        }
    }
    /// Free scoreboard input: { tap: { s: side, n, m } } adds marks for any side at any time; turns do not move.
    fn apply_tap(&mut self, config: &J, tp: &J) {
        let Some(side) = tp["s"].int().filter(|s| *s >= 0 && (*s as usize) < self.n) else { return };
        let side = side as usize;
        let p = tp["p"].int().map(|p| p as usize).filter(|p| self.sides[side].contains(p)).unwrap_or(self.sides[side][0]);
        let d = Dart { n: tp["n"].i() as i32, m: tp["m"].or_no(1).i() as i32, ..Dart::default() };
        let marks = self.dart(side, &d);
        self.visits.push(Visit { p, s: side, darts: vec![d], marks, used: 1, tap: true });
        self.event = None;
        if let Some(w) = self.leg_winner() {
            self.end_leg(config, w, self.sides[w][0]);
        }
    }
    /// How many marks `side` has more than in `before`
    pub fn gain(&self, before: &Cricket, side: usize) -> i32 {
        self.targets.iter().map(|t| self.mark_of(side, *t) - before.mark_of(side, *t)).sum()
    }
    /// The state with a part of a visit added (used by bots and the live screen)
    pub fn preview(&self, partial: &[Dart]) -> Cricket {
        let mut t = self.clone();
        if t.bulloff.is_some() {
            return t;
        }
        if t.throw(self.side, partial).2.is_some() {
            t.leg_over = true;
        }
        t
    }
}

pub fn bot_action(s: &Cricket, config: &J) -> Option<J> {
    let level = config["players"][s.current]["bot"].i();
    if level == 0 || s.finished {
        return None;
    }
    if s.bulloff.is_some() {
        return Some(jo! { "bull": bot::bull_off(level) });
    }
    Some(jo! { "darts": bot::cricket_visit(s, s.side, level) })
}

pub fn stats(s: &Cricket, config: &J) -> J {
    (0..config["players"].len())
        .map(|p| {
            let my = s.sides.iter().position(|sd| sd.contains(&p));
            // turn-based visits drive MPR and the 5-9 mark counts; free taps (no turns) only add to the mark total
            let (mut marks, mut turn_marks, mut darts, mut rounds, mut five, mut high) = (0, 0, 0, 0, 0, 0);
            let mut by = [0; 10];
            for v in s.legs.iter().flat_map(|l| &l.visits).chain(&s.visits).filter(|v| v.p == p) {
                marks += v.marks;
                darts += v.used;
                if v.tap {
                    continue;
                }
                rounds += 1;
                turn_marks += v.marks;
                if v.marks >= 5 {
                    five += 1;
                    if v.marks <= 9 {
                        by[v.marks as usize] += 1;
                    }
                }
                high = high.max(v.marks);
            }
            jo! {
                "marks": marks, "turnMarks": turn_marks, "darts": darts, "rounds": rounds, "mpr": (rounds > 0).then(|| turn_marks as f64 / rounds as f64),
                "fivePlus": five, "m5": by[5], "m6": by[6], "m7": by[7], "m8": by[8], "m9": by[9], "highMarks": high, "legsWon": my.map(|m| s.legs_won[m])
            }
        })
        .collect()
}

impl From<&Cricket> for J {
    fn from(s: &Cricket) -> J {
        let vs = |l: &[Visit]| {
            l.iter()
                .map(|v| {
                    let mut o = jo! { "p": v.p, "s": v.s, "darts": v.darts.clone(), "marks": v.marks, "dartsUsed": v.used };
                    o.set_if("tap", v.tap.into());
                    o
                })
                .collect::<J>()
        };
        let mut marks = J::arr();
        for m in &s.marks {
            let mut o = J::obj();
            for t in &s.targets {
                o.set(&target_name(*t), m[*t as usize]);
            }
            marks.push(o);
        }
        jo! {
            "n": s.n, "sides": s.sides.clone(), "mode": s.mode.name(), "scoring": s.scoring.clone(), "targets": s.targets.iter().map(|t| if *t > 25 { target_name(*t).into() } else { J::from(*t) }).collect::<J>(),
            "cut": s.cut, "master": s.master, "mult": s.mult, "marks": marks, "points": s.points.clone(), "legsWon": s.legs_won.clone(), "turns": s.turns.clone(), "legStarter": s.leg_starter,
            "side": s.side, "current": s.current, "leg": s.leg, "visits": vs(&s.visits),
            "legs": s.legs.iter().map(|l| jo! { "leg": l.leg, "winner": l.winner, "visits": vs(&l.visits), "bulloff": history_j(&l.bulloff) }).collect::<J>(),
            "finished": s.finished, "winner": s.winner, "event": event_j(&s.event), "legOver": s.leg_over, "bulloff": bulloff_j(&s.bulloff)
        }
    }
}
