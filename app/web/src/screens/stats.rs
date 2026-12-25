use crate::js::go;
use crate::ui::*;
use crate::view::*;
use nd_core::i18n::{t, tv};
use nd_core::numbers::{aggregate_x01, fixed, fmt1, fmt_pct, player_matches};
use nd_core::{json::J, state, teams::is_winner};
use yew::prelude::*;

pub fn tile(k: impl Into<Html>, v: impl Into<Html>) -> Html {
    html! { <div class="tile"><span class="k">{k.into()}</span><span class="v">{v.into()}</span></div> }
}
pub fn hero_tile(k: impl Into<Html>, v: impl Into<Html>) -> Html {
    html! { <div class="tile hero-tile"><span class="k">{k.into()}</span><span class="v">{v.into()}</span></div> }
}
/// A dash when there is nothing to say
fn dash(some: bool, v: impl FnOnce() -> String) -> String {
    if some { v() } else { "–".into() }
}
fn max(l: impl Iterator<Item = f64>) -> f64 {
    l.fold(f64::NEG_INFINITY, f64::max)
}
fn chart(data: &[f64], label: &'static str) -> Html {
    let d = &data[data.len().saturating_sub(30)..];
    if d.len() < 2 {
        return html! { <div class="body-m muted" style="padding:24px;text-align:center">{t("stats.needMore")}</div> };
    }
    let (w, h, p) = (600.0, 200.0, 28.0);
    let top = (max(d.iter().copied()) / 10.0).ceil() * 10.0;
    let top = if top == 0.0 { 10.0 } else { top };
    let low = f64::max(0.0, (d.iter().copied().fold(f64::INFINITY, f64::min) / 10.0).floor() * 10.0 - 10.0);
    let x = |i: usize| p + i as f64 / (d.len() - 1) as f64 * (w - p - 8.0);
    let y = |v: f64| 8.0 + (1.0 - (v - low) / if top == low { 1.0 } else { top - low }) * (h - 28.0);
    let points = d.iter().enumerate().map(|(i, v)| format!("{},{}", fixed(x(i), 1), fixed(y(*v), 1))).collect::<Vec<_>>().join(" ");
    let base = h - 20.0;
    html! {
        <svg class="chart" viewBox={format!("0 0 {w} {h}")} preserveAspectRatio="none" role="img" aria-label={label}>
            { for [low, (low + top) / 2.0, top].into_iter().map(|v| html! { <>
                <line class="grid-l" x1={p.to_string()} x2={w.to_string()} y1={y(v).to_string()} y2={y(v).to_string()} /><text x="0" y={(y(v) + 4.0).to_string()}>{(v + 0.5).floor()}</text>
            </> }) }
            <polygon class="area" points={format!("{},{base} {points} {},{base}", x(0), x(d.len() - 1))} />
            <polyline class="ln" {points} />
            { for d.iter().enumerate().map(|(i, v)| html! { <circle class="dot" cx={x(i).to_string()} cy={y(*v).to_string()} r="4"><title>{fmt1(*v)}</title></circle> }) }
        </svg>
    }
}
fn x01(st: &J, id: &str) -> Option<Html> {
    let a = aggregate_x01(&st["matches"], id);
    (a.n > 0).then(|| html! { <>
        <div class="stat-tiles">
            {hero_tile(t("stats.avg3"), fmt1(a.avg))}
            {tile(t("stats.first9"), fmt1(a.f9))}
            {tile(t("stats.coPct"), dash(a.dbl > 0.0, || fmt_pct(a.co_pct)))}
            {tile(t("stats.matches"), a.n)}
            {tile(t("stats.winPct"), dash(a.multi > 0, || fmt_pct(a.wins as f64 / a.multi as f64 * 100.0)))}
            {tile("180", a.t180)}{tile("140+", a.t140)}{tile("100+", a.t100)}
            {tile(t("stats.hiCo"), dash(a.hi_co > 0.0, || a.hi_co.to_string()))}
            {tile(t("stats.bestLeg"), a.best.map_or("–".into(), |b| b.to_string()))}
            {tile(t("stats.high"), a.high)}
        </div>
        <div class="card"><div class="title-m" style="margin-bottom:8px">{t("stats.avgTrend")}</div>{chart(&a.series, t("stats.avgTrend"))}</div>
    </> })
}
fn cricket(st: &J, id: &str) -> Option<Html> {
    let l = player_matches(&st["matches"], id, &["cricket"]);
    let sum = |k: &str| l.iter().map(|(_, s)| s[k].n()).sum::<f64>();
    let marks: f64 = l.iter().map(|(_, s)| s["turnMarks"].or(&s["marks"]).n()).sum();
    let multi = l.iter().filter(|(m, _)| m["players"].len() > 1).count();
    let wins = l.iter().filter(|(m, _)| m["players"].len() > 1 && is_winner(m, id)).count();
    let mpr: Vec<f64> = l.iter().filter_map(|(_, s)| s["mpr"].num()).collect();
    (!l.is_empty()).then(|| html! { <>
        <div class="stat-tiles">
            {hero_tile(t("stats.mpr"), dash(sum("rounds") > 0.0, || fmt1(marks / sum("rounds"))))}
            {tile(t("stats.matches"), l.len())}
            {tile(t("stats.winPct"), dash(multi > 0, || fmt_pct(wins as f64 / multi as f64 * 100.0)))}
            {tile(t("stats.fivePlus"), sum("fivePlus"))}
            { for (5..=9).map(|k| tile(tv("stats.nMarks", &[("n", &k)]), sum(&format!("m{k}")))) }
        </div>
        <div class="card"><div class="title-m" style="margin-bottom:8px">{"MPR"}</div>{chart(&mpr, "MPR")}</div>
    </> })
}
fn training(st: &J, id: &str) -> Option<Html> {
    let of = |k: &str| player_matches(&st["matches"], id, &[k]).into_iter().map(|x| x.1).collect::<Vec<_>>();
    let (atc, bob, ck, c1, db, sh) = (of("atc"), of("bobs27"), of("checkout"), of("c121"), of("doubles"), of("shanghai"));
    if [&atc, &bob, &ck, &c1, &db, &sh].iter().all(|l| l.is_empty()) {
        return None;
    }
    let sum = |l: &[&J], k: &str| l.iter().map(|s| s[k].n()).sum::<f64>();
    let mean_pct = |l: &[&J], k: &str| dash(!l.is_empty(), || fmt_pct(sum(l, k) / l.len() as f64));
    let best = |l: &[&J], k: &str| dash(!l.is_empty(), || max(l.iter().map(|s| s[k].n())).to_string());
    let best_0 = |l: &[&J], k: &str| dash(max(l.iter().map(|s| s[k].n())) > 0.0, || best(l, k));
    let head = |k: &str| html! { <div class="title-m section-title">{t(k)}</div> };
    let fastest = atc.iter().filter(|s| s["done"].yes()).map(|s| s["darts"].n()).reduce(f64::min);
    let tries = sum(&ck, "attempts");
    Some(html! { <>
        {head("mode.c121")}
        <div class="stat-tiles">{tile(t("stats.played"), c1.len())}{tile(t("stats.best"), best_0(&c1, "best"))}{tile(t("stats.successRate"), mean_pct(&c1, "pct"))}</div>
        {head("mode.doubles")}
        <div class="stat-tiles">{tile(t("stats.played"), db.len())}{tile(t("stats.bestScore"), best(&db, "hits"))}{tile(t("stats.hitPct"), mean_pct(&db, "hitPct"))}</div>
        {head("mode.shanghai")}
        <div class="stat-tiles">{tile(t("stats.played"), sh.len())}{tile(t("stats.bestScore"), best(&sh, "score"))}{tile("Shanghai", sh.iter().map(|s| s["shanghai"].num().unwrap_or(f64::from(s["shanghai"].yes()))).sum::<f64>().abs())}</div>
        {head("mode.atc")}
        <div class="stat-tiles">{tile(t("stats.played"), atc.len())}{tile(t("stats.bestDarts"), fastest.map_or("–".into(), |b| b.to_string()))}{tile(t("stats.hitPct"), mean_pct(&atc, "hitPct"))}</div>
        {head("mode.bobs27")}
        <div class="stat-tiles">{tile(t("stats.played"), bob.len())}{tile(t("stats.bestScore"), best(&bob, "score"))}{tile(t("stats.avgScore"), dash(!bob.is_empty(), || (sum(&bob, "score") / bob.len() as f64 + 0.5).floor().to_string()))}</div>
        if bob.len() > 1 { <div class="card" style="margin-top:8px">{chart(&bob.iter().map(|s| s["score"].n()).collect::<Vec<_>>(), t("mode.bobs27"))}</div> }
        {head("mode.checkout")}
        <div class="stat-tiles">{tile(t("stats.successRate"), dash(tries > 0.0, || fmt_pct(sum(&ck, "hits") / tries * 100.0)))}{tile(t("stats.attempts"), tries.abs())}{tile(t("stats.bestCo"), best_0(&ck, "best"))}</div>
    </> })
}
/// pid: the player, "" for me. mine: without the list of players
pub fn stats(pid: &str, mine: bool) -> Html {
    let pid = pid.to_string();
    view(format!("stats{pid}"), move |c| {
        c.store();
        let kind = c.sig("x01");
        move || {
            let st = state::get();
            let friends = st["friends"].a().iter().map(state::friend_player).filter(|f| st["matches"].a().iter().any(|m| m["players"].a().iter().any(|p| p["id"] == f["id"])));
            let players: Vec<J> = std::iter::once(state::me_player(&st)).chain(st["players"].a().iter().map(state::offline_player)).chain(friends).collect();
            let sel = players.iter().find(|p| p["id"].s() == pid).unwrap_or(&players[0])["id"].text();
            let body = match kind.get() {
                "x01" => x01(&st, &sel),
                "cricket" => cricket(&st, &sel),
                _ => training(&st, &sel),
            };
            let chip = |p: &J| {
                let id = p["id"].text();
                html! { <button class={if id == sel { "chip on" } else { "chip" }} onclick={move |_: MouseEvent| go(&format!("#/stats/{id}"))}>{avatar(p, "")}{p["name"].text()}</button> }
            };
            html! {
                <div class="stack">
                    if !mine { <div class="chips">{ for players.iter().map(chip) }</div> }
                    {seg("", &kind.get(), vec![opt("x01", "X01"), opt("cricket", t("mode.cricket")), opt("training", t("history.training"))], move |v| kind.set(v))}
                    {body.unwrap_or_else(|| empty_state("query_stats", t("stats.noData"), t("stats.noDataText"), Html::default()))}
                </div>
            }
        }
    })
}
