//! A finished match, and the list of all of them. (js/screens/results.js)
use super::common::mode_name;
use super::home::recent_item;
use super::statstable::stats_table;
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use crate::{net, play};
use nd_core::i18n::t;
use nd_core::numbers::{fixed, fmt1};
use nd_core::rules::clean_game;
use nd_core::teams::{side_name, sides_of, winner_names};
use nd_core::x01::{self, Leg};
use nd_core::{json::J, state, training};
use yew::prelude::*;

type Sides = [Vec<usize>];

/// Ask the online opponent for another match.
fn again(m: J) {
    let g = clean_game(&m["game"]);
    if g.no() {
        return go("#/online");
    }
    spawn(async move {
        if net::host(&g, m["cam"].yes(), m["online"].clone()).await.is_err() {
            snack(t("online.refused"));
        }
        go("#/online");
    });
}
fn section(key: &str) -> Html {
    html! { <h2 class="title-m section-title" style="margin-bottom:0">{t(key)}</h2> }
}
fn summary(m: &J, winner: usize) -> String {
    let (s0, w) = (&m["stats"][0], &m["stats"][winner]);
    match m["type"].s() {
        "x01" => format!("⌀ {}", fmt1(w["avg"].or(&s0["avg"]).n())),
        "cricket" => w["mpr"].or(&s0["mpr"]).num().map_or(String::new(), |v| format!("MPR {}", fmt1(v))),
        "atc" => format!("{} {}", s0["darts"].text(), t("stats.dartsShort")),
        "bobs27" => format!("{} {}", t("stats.score"), s0["score"].text()),
        "checkout" => format!("{}/{}", s0["hits"].text(), s0["attempts"].text()),
        "c121" => format!("{} {}", t("stats.best"), s0["best"].or_no("–").text()),
        "doubles" => format!("{} {}", t("stats.hits"), w["hits"].or(&s0["hits"]).text()),
        "shanghai" => format!("{} {}", t("stats.score"), w["score"].or(&s0["score"]).text()),
        _ => String::new(),
    }
}

pub fn result(id: &str) -> Html {
    let id = id.to_string();
    view(format!("result-{id}"), move |c: Cx| {
        c.store();
        move || {
            let Some(m) = state::get()["matches"].a().iter().find(|m| m["id"].s() == id).cloned() else {
                return html! { <>{top_bar(t("nav.history"), "#/history", Html::default())}{empty_state("search_off", t("result.notFound"), "", Html::default())}</> };
            };
            let (cf, players, kind) = (&m["config"], &m["players"], m["type"].s());
            let won = |p: &J| if m["winners"].yes() { m["winners"].a().contains(&p["id"]) } else { p["id"] == m["winner"] };
            let winners: Vec<usize> = (0..players.len()).filter(|i| won(&players[*i])).collect();
            let sides = sides_of(cf);
            let multi = players.len() > 1;
            let mins = ((m["ended"].n() - m["date"].n()) / 60000.0).round().max(1.0);
            let legs = if kind == "x01" && m["actions"].yes() { x01::compute(cf, m["actions"].a()).legs } else { vec![] };
            let score: Vec<String> = sides.iter().map(|s| m["stats"][s[0]]["legsWon"].or(0).text()).collect();
            let row = |l: Html| html! { <div class="row" style="justify-content:center;gap:4px">{l}</div> };
            let head = if multi && !winners.is_empty() {
                let team = sides.iter().position(|s| s.iter().any(|i| winners.contains(i))).filter(|_| m["winners"].yes());
                html! { <>
                    {row(winners.iter().map(|w| avatar_x(&players[*w], if winners.len() > 1 { "l" } else { "xl" }, true, false)).collect())}
                    <div class="label-l">{t("result.winner")}if let Some(s) = team { {" · "}{side_name(cf, s)} }</div>
                    <div class="display-m">{winner_names(&m)}</div>
                </> }
            } else if m["tie"].yes() {
                html! { <>{row(players.a().iter().map(|p| avatar(p, "l")).collect())}<div class="display-m">{t("result.draw")}</div></> }
            } else {
                html! { <><div style="width:96px;height:96px;display:grid;place-items:center;position:relative">{shape("cookie", "", "position:absolute;inset:0;color:var(--tertiary);opacity:.3")}{ico("emoji_events", 48, true)}</div>
                    <div class="display-m">{t("result.done")}</div></> }
            };
            let del = with!(id; move || {
                let id = id.clone();
                spawn(async move {
                    if confirm(Ask { title: t("result.deleteQ").into(), text: t("result.deleteText").into(), ok: t("common.delete"), cancel: t("common.cancel"), icon: "delete", danger: true }).await {
                        play::delete(&id);
                        go("#/history");
                    }
                });
            });
            let re = with!(m; move || if m["online"].yes() { again(m.clone()) } else { play::rematch(&m) });
            html! {
                <div class="screen-enter stack">
                    {top_bar(mode_name(kind, cf), "#/history", html! { <a class="btn icon-btn" href="#/" title={t("nav.play")}>{icon("home")}</a> })}
                    <div class="winner">
                        {shape("burst", "burst", "")}
                        {head}
                        <div class="title-l">{summary(&m, winners.first().copied().unwrap_or(usize::MAX))}</div>
                        if matches!(kind, "x01" | "cricket") && multi && cf["sets"].no() && sides.len() > 1 { <div class="headline-m num">{score.join(" – ")}</div> }
                        if m["forfeit"].yes() { <div class="body-m">{t("online.forfeit")}</div> }
                        <div class="body-m">{js::date(m["date"].n(), "toLocaleString", "", &J::Null)}{" · "}{mins}{" "}{t("result.min")}</div>
                    </div>
                    <div class="row wrap" style="justify-content:center">
                        {btn("filled m", "replay", t("result.rematch"), re)}
                        {btn("tonal m", "home", t("nav.play"), || go("#/"))}
                        {btn("outlined m", "delete", t("common.delete"), del)}
                    </div>
                    {section("result.stats")}
                    {stats_table(kind, players, &m["stats"])}
                    if kind == "doubles" && m["actions"].yes() { {section("result.doublesMap")}{doubles_map(&m)} }
                    if !legs.is_empty() {
                        {section("result.avgChart")}
                        <div class="card">{avg_chart(&m, &legs, &sides)}</div>
                        {section("result.legSummary")}
                        {leg_table(&m, &legs, &sides)}
                    }
                </div>
            }
        }
    })
}

// ---------- X01 match end: leg summary + average chart ----------
fn side_label(m: &J, sides: &Sides, i: usize) -> String {
    if m["config"]["teams"].yes() { side_name(&m["config"], i) } else { m["players"][sides[i][0]]["name"].text() }
}
fn side_hue(m: &J, side: &[usize]) -> f64 {
    let h = &m["players"][side[0]]["hue"];
    h.num().or_else(|| h.s().parse().ok()).filter(|h: &f64| h.is_finite()).unwrap_or(50.0)
}
/// One row per leg: winner, darts and checkout of the winner, and every side's average
fn leg_table(m: &J, legs: &[Leg], sides: &Sides) -> Html {
    let row = |(k, l): (usize, &Leg)| {
        let darts: i64 = l.visits.iter().filter(|v| v.s == l.winner).map(|v| v.used).sum();
        let co = if l.bulloff.is_some() { t("game.bulloff").to_string() } else { l.visits.last().filter(|v| v.checkout).map_or("–".into(), |v| v.score.to_string()) };
        let avg = |i: usize| {
            let (p, d) = l.visits.iter().filter(|v| v.s == i).fold((0, 0), |a, v| (a.0 + v.score, a.1 + v.used));
            html! { <td class={if i == l.winner { "num best" } else { "num" }}>{if d > 0 { fmt1(p as f64 / d as f64 * 3.0) } else { "–".into() }}</td> }
        };
        html! {
            <tr>
                <td class="num">{if m["config"]["sets"].yes() { format!("{}.{}", l.set, l.leg) } else { (k + 1).to_string() }}</td>
                <td><span class="row" style="gap:6px;justify-content:flex-start">{avatar(&m["players"][sides[l.winner][0]], "")}<span class="ellipsis">{side_label(m, sides, l.winner)}</span></span></td>
                <td class="num">{darts}if darts <= 15 && l.bulloff.is_none() { {" "}<span class="badge win">{if darts <= 9 { "9!" } else if darts <= 12 { "12" } else { "15" }}</span> }</td>
                <td class="num">{co}</td>
                { for (0..sides.len()).map(avg) }
            </tr>
        }
    };
    html! {
        <div class="table-wrap"><table class="stats leg-table">
            <thead><tr><th>{t("game.leg")}</th><th>{t("result.winner")}</th><th>{t("stats.darts")}</th><th>{"Checkout"}</th>{ for (0..sides.len()).map(|i| html! { <th>{"⌀ "}{side_label(m, sides, i)}</th> }) }</tr></thead>
            <tbody>{ for legs.iter().enumerate().map(row) }</tbody>
        </table></div>
    }
}
/// Running 3-dart average of every side, visit by visit, across the whole match (leg changes marked)
fn avg_chart(m: &J, legs: &[Leg], sides: &Sides) -> Html {
    let mut series = vec![Vec::<f64>::new(); sides.len()];
    let mut total = vec![(0, 0); sides.len()];
    let mut breaks = vec![];
    let longest = |s: &[Vec<f64>]| s.iter().map(Vec::len).max().unwrap_or(0);
    for (k, l) in legs.iter().enumerate() {
        if k > 0 {
            breaks.push(longest(&series));
        }
        for v in &l.visits {
            if let Some(a) = total.get_mut(v.s) {
                *a = (a.0 + v.score, a.1 + v.used);
                series[v.s].push(a.0 as f64 / a.1 as f64 * 3.0);
            }
        }
    }
    let len = longest(&series);
    if len < 2 {
        return html! { <div class="body-m muted" style="padding:16px;text-align:center">{t("stats.needMore")}</div> };
    }
    let all = || series.iter().flatten().copied();
    let max = match (all().fold(f64::MIN, f64::max) / 10.0).ceil() * 10.0 { 0.0 => 10.0, v => v };
    let min = ((all().fold(f64::MAX, f64::min) / 10.0).floor() * 10.0 - 10.0).max(0.0);
    let (w, h, p) = (600.0, 220.0, 30.0);
    let x = |i: f64| p + i / (len as f64 - 1.0) * (w - p - 10.0);
    let y = |v: f64| 10.0 + (1.0 - (v - min) / if max == min { 1.0 } else { max - min }) * (h - 34.0);
    let stroke = |i: usize| format!("oklch(0.68 0.16 {})", side_hue(m, &sides[i]));
    html! { <>
        <svg class="chart avg-chart" viewBox={format!("0 0 {w} {h}")} preserveAspectRatio="none" role="img" aria-label={t("result.avgChart")}>
            { for [min, (min + max) / 2.0, max].map(|v| html! { <><line class="grid-l" x1={p.to_string()} x2={w.to_string()} y1={y(v).to_string()} y2={y(v).to_string()} /><text x="0" y={(y(v) + 4.0).to_string()}>{(v + 0.5).floor()}</text></> }) }
            { for breaks.iter().map(|b| { let b = x(*b as f64 - 0.5).to_string(); html! { <line class="leg-break" x1={b.clone()} x2={b} y1="6" y2={(h - 22.0).to_string()} /> } }) }
            { for series.iter().enumerate().filter(|(_, s)| s.len() > 1).map(|(i, s)| {
                let points: Vec<String> = s.iter().enumerate().map(|(k, v)| format!("{},{}", fixed(x(k as f64), 1), fixed(y(*v), 1))).collect();
                html! { <polyline class="ln" style={format!("stroke:{}", stroke(i))} points={points.join(" ")} /> }
            }) }
        </svg>
        <div class="chart-legend">{ for series.iter().enumerate().map(|(i, s)| html! { <span><i style={format!("background:{}", stroke(i))}></i>{side_label(m, sides, i)}{" · "}{fmt1(s.last().copied().unwrap_or(0.0))}</span> }) }</div>
    </> }
}
/// Doubles training: hits on every double (0-3 of 3 darts), strongest to weakest at a glance
fn doubles_map(m: &J) -> Html {
    let s = training::doubles::compute(&m["config"], m["actions"].a());
    let label = |x: &i64| if *x == 25 { "Bull".to_string() } else { format!("D{x}") };
    let targets = training::board();
    html! { <div class="stack s">{ for m["players"].a().iter().enumerate().map(|(i, p)| {
        let hit = |x: &i64| s["perTarget"][i][&*x.to_string()].num();
        let top = targets.iter().filter_map(hit).fold(0.0, f64::max);
        let names = |f: &dyn Fn(f64) -> bool| targets.iter().filter(|x| hit(x).is_some_and(f)).map(label).collect::<Vec<_>>().join(", ");
        let (best, worst) = (names(&|h| h > 0.0 && h == top), names(&|h| h == 0.0));
        html! {
            <div class="card">
                if m["players"].len() > 1 { <div class="row" style="gap:8px;margin-bottom:8px">{avatar(p, "")}<span class="title-s">{p["name"].text()}</span></div> }
                <div class="dbl-map">{ for targets.iter().map(|x| {
                    let n = hit(x).map(|h| h.to_string());
                    html! { <div class={format!("dbl-cell h{}", n.as_deref().unwrap_or("x"))} title={label(x)}><span>{label(x)}</span><b>{n.unwrap_or("–".into())}</b></div> }
                }) }</div>
                <div class="body-s muted" style="margin-top:8px">if !best.is_empty() { {t("result.bestDoubles")}{": "}{best} }if !worst.is_empty() { {" · "}{t("result.zeroDoubles")}{": "}{worst} }</div>
            </div>
        }
    }) }</div> }
}

// ---------- history ----------
pub fn history() -> Html {
    view("history", |c: Cx| {
        c.store();
        let f = c.sig("all");
        move || {
            let st = state::get();
            let now = f.get();
            let fits = |k: &str| match now {
                "all" => true,
                "training" => !matches!(k, "x01" | "cricket"),
                _ => k == now,
            };
            let l: Vec<&J> = st["matches"].a().iter().filter(|m| fits(m["type"].s())).collect();
            html! {
                <div class="stack">
                    {seg("s", &now, vec![opt("all", t("history.all")), opt("x01", "X01"), opt("cricket", t("mode.cricket")), opt("training", t("history.training"))], move |v| f.set(v))}
                    if l.is_empty() { {empty_state("history", t("history.empty"), t("history.emptyText"), btn("filled", "play_arrow", t("home.newGame"), || go("#/play")))} }
                    else { <div class="list">{ for l.into_iter().map(recent_item) }</div> }
                </div>
            }
        }
    })
}
