use crate::ui::avatar;
use nd_core::i18n::{t, tv};
use nd_core::{json::J, numbers::{fmt1, fmt_pct}};
use yew::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    /// the number itself
    N,
    Avg,
    Pct,
    /// 0 is written as a dash
    Dash,
    /// a leg in darts
    Darts,
    Tick,
}
use Fmt::*;
/// text, field of the statistics, only with this field, how it is written, is more better?
type Row = (&'static str, &'static str, &'static str, Fmt, Option<bool>);
const UP: Option<bool> = Some(true);
const DOWN: Option<bool> = Some(false);
const X01: [Row; 14] = [
    ("stats.avg", "avg", "", Avg, UP),
    ("stats.first9", "f9avg", "", Avg, UP),
    ("stats.coPct", "coPct", "dblDarts", Pct, UP),
    ("stats.checkouts", "checkouts", "", N, UP),
    ("stats.dblDarts", "dblDarts", "", N, None),
    ("stats.hiCo", "hiCo", "", Dash, UP),
    ("stats.bestLeg", "bestLeg", "", Darts, DOWN),
    ("stats.high", "high", "", N, UP),
    ("180", "t180", "", N, UP),
    ("140+", "t140", "", N, UP),
    ("100+", "t100", "", N, UP),
    ("60+", "t60", "", N, UP),
    ("stats.darts", "darts", "", N, None),
    ("stats.busts", "busts", "", N, None),
];
const CRICKET: [Row; 11] = [
    ("stats.mpr", "mpr", "", Avg, UP),
    ("stats.marks", "marks", "", N, UP),
    ("stats.fivePlus", "fivePlus", "", N, UP),
    ("stats.nMarks", "m5", "", N, UP),
    ("stats.nMarks", "m6", "", N, UP),
    ("stats.nMarks", "m7", "", N, UP),
    ("stats.nMarks", "m8", "", N, UP),
    ("stats.nMarks", "m9", "", N, UP),
    ("stats.highMarks", "highMarks", "", N, UP),
    ("stats.rounds", "rounds", "", N, None),
    ("stats.legsWon", "legsWon", "", N, UP),
];
const ATC: [Row; 3] = [("stats.darts", "darts", "", N, DOWN), ("stats.hitPct", "hitPct", "", Pct, UP), ("stats.progress", "progress", "", N, UP)];
const BOBS: [Row; 3] = [("stats.score", "score", "", N, UP), ("stats.hitPct", "hitPct", "", Pct, UP), ("stats.rounds", "rounds", "", N, UP)];
const C121: [Row; 5] = [("stats.best", "best", "", Dash, UP), ("stats.successRate", "pct", "", Pct, UP), ("stats.checkouts", "hits", "", N, UP), ("stats.attempts", "attempts", "", N, None), ("stats.avgDarts", "avgDarts", "hits", Avg, DOWN)];
const DOUBLES: [Row; 4] = [("stats.hits", "hits", "", N, UP), ("stats.hitPct", "hitPct", "", Pct, UP), ("stats.bestDouble", "bestDouble", "", N, None), ("stats.darts", "darts", "", N, None)];
const SHANGHAI: [Row; 4] = [("stats.score", "score", "", N, UP), ("stats.hitPct", "hitPct", "", Pct, UP), ("stats.high", "high", "", N, UP), ("Shanghai", "shanghai", "", Tick, UP)];
const CHECKOUT: [Row; 4] = [("stats.successRate", "pct", "", Pct, UP), ("stats.checkouts", "hits", "", N, UP), ("stats.attempts", "attempts", "", N, None), ("stats.bestCo", "best", "", Dash, UP)];

fn write(v: &J, f: Fmt) -> String {
    match f {
        _ if v.is_null() => "–".into(),
        Avg => fmt1(v.n()),
        Pct => fmt_pct(v.n()),
        Dash if v.no() => "–".into(),
        Darts => format!("{} {}", v.text(), t("stats.dartsShort")),
        Tick => if v.yes() { "✓" } else { "–" }.into(),
        N | Dash => v.text(),
    }
}
pub fn stats_table(kind: &str, players: &J, stats: &J) -> Html {
    let rows: &[Row] = match kind {
        "x01" => &X01,
        "cricket" => &CRICKET,
        "atc" => &ATC,
        "bobs27" => &BOBS,
        "c121" => &C121,
        "doubles" => &DOUBLES,
        "shanghai" => &SHANGHAI,
        "checkout" => &CHECKOUT,
        _ => &[],
    };
    let head = |p: &J| html! { <th><div class="row" style="justify-content:flex-end;gap:8px"><span>{p["name"].text()}</span>{avatar(p, "")}</div></th> };
    let row = |&(key, field, only, f, up): &Row| {
        let of = |s: &J| if only.is_empty() || s[only].yes() { s[field].clone() } else { J::Null };
        let vals: Vec<J> = stats.a().iter().map(of).collect();
        let nums = vals.iter().filter(|v| !v.is_null()).map(num);
        let best = up.filter(|_| players.len() > 1).and_then(|up| nums.reduce(if up { f64::max } else { f64::min }));
        let name = match key {
            "stats.nMarks" => tv(key, &[("n", &&field[1..])]),
            k if k.contains('.') => t(k).into(),
            k => k.into(),
        };
        html! { <tr><td>{name}</td>{ for vals.iter().map(|v| html! { <td class={(!v.is_null() && best == Some(num(v))).then_some("best")}>{write(v, f)}</td> }) }</tr> }
    };
    html! {
        <div class="table-wrap"><table class="stats">
            <thead><tr><th></th>{ for players.a().iter().map(head) }</tr></thead>
            <tbody>{ for rows.iter().map(row) }</tbody>
        </table></div>
    }
}
fn num(v: &J) -> f64 {
    v.num().unwrap_or(f64::from(v.yes()))
}
