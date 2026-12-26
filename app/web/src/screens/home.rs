use super::common::{hm, mode_name};
use super::social::counts;
use crate::cloud;
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use crate::{net, play};
use nd_core::game::{self, State};
use nd_core::i18n::{t, tv};
use nd_core::numbers::{aggregate_x01, fixed, fmt1};
use nd_core::{json::J, state, teams::winner_names};
use yew::prelude::*;

fn greeting() -> &'static str {
    match js_sys::Date::new_0().get_hours() {
        5..=11 => "home.hi.morning",
        12..=17 => "home.hi.day",
        18..=21 => "home.hi.evening",
        _ => "home.hi.night",
    }
}
/// Small line of the last match averages
fn spark(data: &[f64]) -> Html {
    let d = &data[data.len().saturating_sub(8)..];
    if d.len() < 2 {
        return Html::default();
    }
    let (w, h) = (120.0, 34.0);
    let (max, min) = (d.iter().copied().fold(f64::MIN, f64::max), d.iter().copied().fold(f64::MAX, f64::min));
    let x = |i: usize| i as f64 / (d.len() - 1) as f64 * (w - 6.0) + 3.0;
    let y = |v: f64| h - 4.0 - (v - min) / if max > min { max - min } else { 1.0 } * (h - 8.0);
    let points = d.iter().enumerate().map(|(i, v)| format!("{},{}", fixed(x(i), 1), fixed(y(*v), 1))).collect::<Vec<_>>().join(" ");
    let last = d.len() - 1;
    html! { <svg class="spark" viewBox={format!("0 0 {w} {h}")} preserveAspectRatio="none" aria-hidden="true"><polyline {points} /><circle cx={x(last).to_string()} cy={y(d[last]).to_string()} r="3.5" /></svg> }
}
fn welcome(st: &J) -> Html {
    let me = state::me_player(st);
    let a = aggregate_x01(&st["matches"], me["id"].s());
    let played = st["matches"].a().iter().filter(|m| m["players"].a().iter().any(|p| p["id"] == me["id"])).count();
    let friends = &st["friends"];
    let to_profile = |_: MouseEvent| go("#/profile");
    let cta = |ic, key| html! { <button class="welcome-cta" onclick={to_profile}>{icon_s(ic, 18)}{t(key)}</button> };
    html! {
        <section class="welcome">
            <button class="welcome-head" onclick={to_profile}>
                {avatar(&me, "l")}
                <div class="grow" style="min-width:0">
                    <div class="label-m muted">{t(greeting())}</div>
                    <div class="title-l ellipsis">{me["name"].text()}</div>
                    if st["account"].yes() { <div class="body-s muted ellipsis">{"@"}{st["account"]["username"].text()}</div> } else { <div class="body-s muted">{t("profile.offline")}</div> }
                </div>
            </button>
            <div class="welcome-stats">
                <div><span class="v num">{if a.n > 0 { fmt1(a.avg) } else { "–".into() }}</span><span class="k">{t("stats.avgShort")}</span></div>
                <div><span class="v num">{played}</span><span class="k">{t("stats.matchesShort")}</span></div>
                <div><span class="v num">{a.t180}</span><span class="k">{"180"}</span></div>
            </div>
            {spark(&a.series)}
            if st["account"].no() {
                if cloud::enabled() { {cta("login", "home.signInCta")} }
            } else if friends.is_empty() {
                {cta("person_add", "home.addFriends")}
            } else {
                <button class="welcome-friends" onclick={to_profile}>
                    <div class="stackav">{ for friends.a().iter().take(4).map(|f| avatar(&state::friend_player(f), "")) }</div>
                    <span class="body-s">{tv("home.friendsN", &[("n", &friends.len())])}</span></button>
            }
        </section>
    }
}
fn badge_btn(href: &'static str, ic: &str, n: i64, title: &'static str) -> Html {
    html! {
        <a class="btn icon-btn badge-btn" {href} {title} aria-label={title}>{ico(ic, 0, n > 0)}if n > 0 { <span class="dot-badge">{if n > 9 { "9+".to_string() } else { n.to_string() }}</span> }</a>
    }
}

/// id, icon, shape, colour
struct Mode(&'static str, &'static str, &'static str, &'static str);
const MODES: [Mode; 9] = [
    Mode("x01", "sports_score", "cookie", "c-primary"),
    Mode("cricket", "grid_view", "clover", "c-tertiary"),
    Mode("c121", "trending_up", "gem", "c-primary"),
    Mode("atc", "schedule", "sunny", "c-secondary"),
    Mode("bobs27", "adjust", "flower", "c-success"),
    Mode("doubles", "filter_2", "puffy", "c-tertiary"),
    Mode("checkout", "shuffle", "burst", "c-error"),
    Mode("shanghai", "stacks", "clover", "c-secondary"),
    Mode("akyaka", "format_list_numbered", "flower", "c-tertiary"),
];
pub fn mode_icon(kind: &str) -> &'static str {
    MODES.iter().find(|m| m.0 == kind).map_or("sports_score", |m| m.1)
}
fn mode_card(m: &'static Mode, small: bool) -> Html {
    html! {
        <button class={format!("mode-card {}{}", m.3, if small { " small" } else { "" })} onclick={move |_: MouseEvent| go(&format!("#/play/{}", m.0))}>
            <div class="shape">{shape(m.2, "", "")}{icon_f(m.1)}</div>
            <div class="title-l">{t(&format!("mode.{}", m.0))}</div>
            <div class="desc">{t(&format!("mode.{}.desc", m.0))}</div>
            <span class="go">{icon("arrow_outward")}</span>
        </button>
    }
}
fn quick() {
    let last = state::get()["lastSetup"]["x01"].clone();
    if last.no() {
        return go("#/play/x01");
    }
    play::start("x01", last.with("start", 501).with("first", 0));
}
/// Uses the last Cricket setup (players, mode, scoring) or opens the Cricket setup.
fn quick_cricket() {
    let last = super::setup::last_setup(&state::get(), "cricket", false);
    if last.no() {
        return go("#/play/cricket");
    }
    let scoring = super::setup::old_scoring(&last).unwrap_or("none".into());
    play::start("cricket", last.with("scoring", scoring).with("rounds", 0).with("first", 0).with("selfScore", true));
}

pub fn home() -> Html {
    view("home", |c| {
        c.store();
        || {
            let st = state::get();
            let n = counts(&st);
            html! {
                <div class="screen-enter">
                    <header class="topbar">
                        <div class="brand grow"><span class="brand-word">{"nine"}<b>{"darter"}</b></span></div>
                        if st["account"].yes() { {badge_btn("#/messages", "chat", n.unread, t("nav.messages"))} }
                        {badge_btn("#/notifications", "notifications", n.unread + n.reqs, t("nav.notifications"))}
                    </header>
                    if st["active"].yes() || !st["paused"].is_empty() { {paused_list(&st)} }
                    <div class="hero-row">
                        <section class="hero">
                            {shape("cookie", "deco", "")}{shape("flower", "deco2", "")}
                            <div class="label-l" style="opacity:.8">{t("home.kicker")}</div>
                            <h1>{t("home.title")}</h1>
                            <div class="row wrap">
                                {btn("filled m", "play_arrow", t("home.newGame"), || go("#/play"))}
                                {btn("tonal m", "", "501", quick)}
                                {btn("tonal m", "", t("mode.cricket"), quick_cricket)}
                            </div>
                        </section>
                        {welcome(&st)}
                    </div>
                    <h2 class="title-m section-title">{icon_s("sports_score", 20)}{" "}{t("home.games")}</h2>
                    <div class="grid auto games">{ for MODES[..2].iter().map(|m| mode_card(m, false)) }</div>
                    <h2 class="title-m section-title">{icon_s("fitness_center", 20)}{" "}{t("home.practice")}</h2>
                    <div class="grid auto practice">{ for MODES[2..].iter().map(|m| mode_card(m, true)) }</div>
                    if !st["matches"].is_empty() {
                        <h2 class="title-m section-title">{t("home.recent")}</h2>
                        <div class="list">{ for st["matches"].a().iter().take(3).map(recent_item) }</div>
                    }
                    <footer class="home-by"><a href="https://instagram.com/renstekk" target="_blank" rel="noopener">{"ninedarter "}<span>{"by"}</span><img class="rs-mark" src="icons/renstek-mark.svg" alt="" width="16" height="16" /><b>{"renstek"}</b></a></footer>
                </div>
            }
        }
    })
}
pub fn recent_item(m: &J) -> Html {
    let (w, id, at) = (winner_names(m), m["id"].text(), m["date"].n());
    let names: Vec<&str> = m["players"].a().iter().map(|p| p["name"].s()).collect();
    html! {
        <button class="list-item" onclick={move |_: MouseEvent| go(&format!("#/result/{id}"))}>
            <div class="lead">{icon(mode_icon(m["type"].s()))}</div>
            <div class="grow">
                <div class="title-s">{mode_name(m["type"].s(), &m["config"])}</div>
                <div class="meta">{names.join(" · ")}</div>
            </div>
            <div style="text-align:right">
                if !w.is_empty() && names.len() > 1 { <div class="badge win">{w}</div> }
                <div class="meta">{js::date(at, "toLocaleDateString", "", &J::Null)}{" "}{js::date(at, "toLocaleTimeString", "", &hm())}</div>
            </div>
        </button>
    }
}
fn since(at: f64) -> String {
    if at == 0.0 {
        return String::new();
    }
    let min = ((js::now() - at) / 60000.0).round();
    match min {
        ..1.0 => t("home.justNow").into(),
        ..60.0 => tv("home.minAgo", &[("n", &min)]),
        ..1440.0 => tv("home.hourAgo", &[("n", &(min / 60.0).round())]),
        _ => js::date(at, "toLocaleDateString", "", &J::Null),
    }
}
/// Every unfinished match: the running one and the ones left with "continue later"
fn paused_list(st: &J) -> Html {
    let items: Vec<(J, bool)> = st["active"].yes().then(|| (st["active"].clone(), true)).into_iter().chain(st["paused"].a().iter().map(|m| (m.clone(), false))).collect();
    let item = |(m, running): &(J, bool)| {
        let running = *running;
        let list = |l: Vec<String>, sep: &str| l.join(sep);
        let score = match game::of(m) {
            Some(State::X01(s)) => list(s.remaining.iter().map(ToString::to_string).collect(), " · "),
            Some(State::Cricket(s)) => list(s.legs_won.iter().map(ToString::to_string).collect(), " – "),
            _ => String::new(),
        };
        let remove = with!(m; move || {
            spawn(with!(m; async move {
                let on = &m["online"];
                let name = if on.yes() { m["config"]["players"][1 - on["me"].u().min(1)]["name"].text() } else { String::new() };
                let q = Ask { title: t("game.abandonQ").into(), text: tv(if on.yes() { "online.leaveS" } else { "game.abandonText" }, &[("name", &name)]), ok: t("game.abandon"), cancel: t("common.cancel"), icon: "delete", danger: true };
                if !confirm(q).await { return; }
                if on.yes() { net::give_up() } else if running { play::abandon() } else { play::discard(m["id"].s()) }
            }));
        });
        let id = m["id"].text();
        html! {
            <div class="paused-item" key={id.clone()}>
                <div class="grow stack s" style="min-width:0">
                    <div class="title-m ellipsis">{mode_name(m["type"].s(), &m["config"])}</div>
                    <div class="row" style="gap:6px;min-width:0">{ for m["config"]["players"].a().iter().take(4).map(|p| avatar(p, "")) }
                        <span class="body-m ellipsis" style="margin-left:4px">{score}</span></div>
                    <div class="body-s muted">{if running { t("home.running").to_string() } else { since(m["pausedAt"].n()) }}{" · "}{tv("home.visitsN", &[("n", &m["actions"].len())])}</div>
                </div>
                <div class="stack s" style="align-items:flex-end">
                    {btn("filled s", "play_arrow", t("common.continue"), move || if running { go("#/game") } else { play::resume(&id) })}
                    {btn("text s", "delete", t("common.delete"), remove)}
                </div>
            </div>
        }
    };
    let many = items.len() > 1;
    html! {
        <section class="paused-list">
            <div class="row between"><div class="label-l">{t(if many { "home.resumeMany" } else { "home.resume" })}</div>if many { <span class="badge">{items.len()}</span> }</div>
            { for items.iter().map(item) }
        </section>
    }
}
