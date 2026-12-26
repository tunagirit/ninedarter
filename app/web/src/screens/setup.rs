use super::players::new_player;
use super::starter::{choose_starter, Side};
use crate::js::go;
use crate::ui::*;
use crate::view::*;
use crate::{cloud, play};
use nd_core::bot::{level, CRICKET_MPR, LEVELS};
use nd_core::i18n::{t, tv};
use nd_core::{env, jo, json::J, numbers::fixed, state::{self, bot_player}};
use std::collections::HashMap;
use std::rc::Rc;
use yew::prelude::*;

/// x01 and cricket: with bots and teams
fn big(kind: &str) -> bool {
    kind == "x01" || kind == "cricket"
}
fn max_players(kind: &str) -> usize {
    if kind == "checkout" || kind == "c121" { 1 } else { 8 }
}
const MAX_CRICKET: usize = 4;
fn kind_icon(p: &J) -> &'static str {
    match p["kind"].s() {
        _ if p["bot"].yes() => "smart_toy",
        "friend" => "cloud",
        "offline" => "person_outline",
        _ => "person",
    }
}
/// A player of a saved setup as they are now; None for unknown players
fn resolve(p: &J, st: &J) -> Option<J> {
    let me = state::me_player(st);
    if p["bot"].yes() {
        return Some(bot_player(p["bot"].i()));
    }
    if p["kind"].s() == "me" || p["id"] == me["id"] || p["id"] == st["profile"]["localId"] {
        return Some(me);
    }
    let find = |k: &str| st[k].a().iter().find(|x| x["id"] == p["id"]);
    find("players").map(state::offline_player).or_else(|| find("friends").map(state::friend_player))
}
/// The penalty mode of a saved Cricket setup; older versions had other names.
pub fn old_scoring(last: &J) -> Option<J> {
    match last["scoring"].s() {
        "double" => Some("penalty".into()),
        "points" => Some("none".into()),
        "" => (last["cutthroat"].yes() || last["variant"].s() == "cutthroat").then(|| "penalty".into()),
        _ => Some(last["scoring"].clone()),
    }
}
/// The last setup of a game. Akyaka is played on the Cricket page but keeps its own: it has no scoring.
pub fn last_setup(st: &J, kind: &str, akyaka: bool) -> J {
    let l = &st["lastSetup"];
    if akyaka && l["akyaka"].yes() {
        return l["akyaka"].clone();
    }
    let mut last = l[kind].clone();
    if !akyaka && last["mode"].s() == "akyaka" {
        // saved by an older version over the one of Cricket
        last.del("mode");
        last.del("scoring");
    }
    last
}
fn bot_strength(lv: i64, cricket: bool) -> String {
    if cricket { format!("~{} MPR", fixed(CRICKET_MPR[(lv - 1).clamp(0, 10) as usize], 1)) } else { format!("~{} {}", level(lv).avg, t("stats.avgShort")) }
}
fn level_slider(lv: i64, on: impl Fn(i64) + 'static) -> Html {
    slider(1.0, LEVELS.len() as f64, 1.0, lv as f64, t("setup.level"), move |v| on(v as i64))
}

async fn add_players(roster: Vec<J>, room: usize, kind: String) -> Vec<J> {
    let r = open_dialog(move |c, close: Close<Vec<J>>| {
        c.store();
        let picked = c.sig(Vec::<J>::new());
        let tab = c.sig(if state::get()["friends"].is_empty() { "offline" } else { "friends" });
        let lv = c.sig(5);
        let left = move || room.saturating_sub(picked.with(Vec::len));
        let pick = move |p: J| {
            if left() == 0 {
                return snack(t("setup.full"));
            }
            haptic(10);
            picked.upd(|l| l.push(p));
        };
        move || {
            let st = state::get();
            let me = state::me_player(&st);
            let there = |p: &J| roster.iter().any(|r| r["id"] == p["id"]);
            let row = |p: J, sub: String| {
                let on = picked.with(|l| l.iter().any(|x| x["id"] == p["id"]));
                let q = p.clone();
                let onclick = move |_: MouseEvent| if on { picked.upd(|l| l.retain(|x| x["id"] != q["id"])) } else { pick(q.clone()) };
                html! {
                    <button class={if on { "pick-row on" } else { "pick-row" }} {onclick}>
                        {avatar(&p, "l")}<div class="grow"><div class="title-m">{p["name"].text()}</div>if !sub.is_empty() { <div class="body-s muted">{sub}</div> }</div>
                        <span class="pick-check">{icon(if on { "check" } else { "add" })}</span>
                    </button>
                }
            };
            let to_profile = move || {
                close.with(picked.get());
                go("#/profile");
            };
            let mut tabs = vec![opt_icon("friends", t("setup.tabFriends"), "cloud"), opt_icon("offline", t("setup.tabOffline"), "person_outline")];
            if big(&kind) {
                tabs.push(opt_icon("bot", t("setup.bot"), "smart_toy"));
            }
            let list = match tab.get() {
                "friends" if st["account"].no() => html! {
                    <div class="pick-empty">if cloud::enabled() { {t("setup.signInForFriends")}{btn("tonal s", "login", t("auth.signIn"), to_profile)} } else { {t("profile.noCloud")} }</div>
                },
                "friends" => {
                    let l: Vec<Html> = st["friends"].a().iter().filter(|f| !there(f)).map(|f| {
                        let avg = &f["stats"]["avg"];
                        row(state::friend_player(f), if avg.yes() { format!("⌀ {}", fixed(avg.n(), 2)) } else { t("kind.friend").into() })
                    }).collect();
                    if l.is_empty() { html! { <div class="pick-empty">{t("setup.noFriends")}{btn("text s", "", t("nav.profile"), to_profile)}</div> } } else { l.into_iter().collect() }
                }
                "offline" => {
                    let taken: Vec<J> = roster.iter().chain(&picked.get()).map(|p| p["id"].clone()).collect();
                    let new = move |_: MouseEvent| {
                        let taken = taken.clone();
                        spawn(async move {
                            if let Some(p) = new_player().await.filter(|p| !taken.contains(&p["id"])) {
                                pick(state::offline_player(&p));
                            }
                        });
                    };
                    html! { <>
                        { for st["players"].a().iter().filter(|p| !there(p)).map(|p| row(state::offline_player(p), t("kind.offline").into())) }
                        <button class="pick-row add" onclick={new}>
                            <div class="avatar l" style={crate::js::hue("--ph", 285.0)}>{icon_s("person_add", 28)}</div><div class="grow title-m">{t("players.newOffline")}</div></button>
                    </> }
                }
                _ => {
                    let (l, bots) = (lv.get(), picked.with(|p| p.iter().filter(|p| p["bot"].yes()).count()));
                    html! {
                        <div class="card high stack">
                            <div class="row">{avatar(&bot_player(l), "l")}<div class="grow"><div class="title-m">{t("setup.bot")}{" · "}{t("setup.level")}{" "}{l}</div><div class="body-s muted">{bot_strength(l, kind == "cricket")}</div></div></div>
                            {level_slider(l, move |v| lv.set(v))}
                            {btn("tonal", "add", t("setup.addBot"), move || pick(bot_player(l)))}
                            if bots > 0 { <div class="body-s muted">{tv("setup.botsPicked", &[("n", &bots)])}</div> }
                        </div>
                    }
                }
            };
            let n = picked.with(Vec::len);
            html! { <>
                <div class="row between"><div class="headline-s">{t("setup.addPlayers")}</div><span class="badge">{tv("setup.slotsLeft", &[("n", &left())])}</span></div>
                if !there(&me) { {row(me, t("kind.me").into())} }
                {seg("", &tab.get(), tabs, move |v| tab.set(v))}
                <div class="pick-list">{list}</div>
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn_if(n > 0, "filled", "check", if n > 0 { tv("setup.addN", &[("n", &n)]) } else { t("common.add").into() }, move || close.with(picked.get()))}</div>
            </> }
        }
    });
    r.await.unwrap_or_default()
}

/// Everything that can be set
#[derive(Clone)]
struct Opts {
    start: i64,
    /// the own start score as it is typed
    typed: String,
    custom: bool,
    in_: String,
    out: String,
    fmt: String,
    sets: bool,
    legs: i64,
    sets_n: i64,
    /// the leg is decided by a bull-off after this many rounds
    limit: bool,
    rounds: i64,
    mode: String,
    scoring: String,
    no1011: bool,
    cricket_legs: i64,
    atc: String,
    bull: bool,
    skip: bool,
    out_at_zero: bool,
    fail: String,
    c121_rounds: i64,
    shanghai_rounds: i64,
    range: String,
    checkout_rounds: i64,
}
impl Opts {
    fn of(kind: &str, last: &J, akyaka: bool) -> Opts {
        let text = |k: &str, d: &str| last[k].or_no(d).text();
        let only = |k: &str, v: i64| if kind == k { last["rounds"].or_no(v).i() } else { v };
        let start = last["start"].or_no(501).i();
        let limit = kind == "x01" && last["rounds"].n() > 0.0;
        let odd = |n: i64| if kind == "x01" && text("fmt", "best") == "best" { n | 1 } else { n };
        Opts {
            start,
            typed: start.to_string(),
            custom: ![301, 501, 701, 1001].contains(&start),
            in_: text("in", "straight"),
            out: text("out", "double"),
            fmt: text("fmt", "best"),
            sets: last["sets"].yes(),
            legs: odd(last["legsN"].or_no(3).i()),
            sets_n: odd(last["setsN"].or_no(3).i()),
            limit,
            rounds: if limit { last["rounds"].i() } else { 20 },
            mode: if akyaka { "akyaka".into() } else { text("mode", "cricket") },
            scoring: old_scoring(last).unwrap_or("penalty".into()).text(),
            no1011: last["no1011"].yes(),
            cricket_legs: last["legsToWin"].or_no(1).i(),
            atc: text("mode", "any"),
            bull: last["bull"].or(true).yes(),
            skip: last["skip"].yes(),
            out_at_zero: last["outAtZero"].or(true).yes(),
            fail: text("failReset", "down"),
            c121_rounds: only("c121", 10),
            shanghai_rounds: only("shanghai", 7),
            range: if last["min"].yes() { format!("{}-{}", last["min"].text(), last["max"].text()) } else { "41-100".into() },
            checkout_rounds: last["rounds"].or_no(10).i(),
        }
    }
    fn to_win(&self, n: i64) -> i64 {
        if self.fmt == "best" { n / 2 + 1 } else { n }
    }
    fn config(&self, kind: &str, players: Vec<J>) -> J {
        let one = || J::from(players[..1].to_vec());
        let no1011 = (self.mode == "fullboard" || self.mode == "tactics") && self.no1011;
        match kind {
            "x01" => jo! { "players": players, "start": self.start, "in": &self.in_, "out": &self.out, "sets": self.sets, "fmt": &self.fmt, "legsN": self.legs, "setsN": self.sets_n, "legsToWin": self.to_win(self.legs), "setsToWin": self.to_win(self.sets_n), "rounds": if self.limit { self.rounds } else { 0 } },
            "cricket" => jo! { "players": players, "mode": &self.mode, "scoring": if self.mode == "akyaka" { "none" } else { &self.scoring }, "no1011": no1011, "rounds": 0, "legsToWin": self.cricket_legs, "selfScore": true },
            "atc" => jo! { "players": players, "mode": &self.atc, "bull": self.bull, "skip": self.atc == "any" && self.skip },
            "bobs27" => jo! { "players": players, "outAtZero": self.out_at_zero },
            "c121" => jo! { "players": one(), "start": 121, "rounds": self.c121_rounds, "failReset": &self.fail },
            "shanghai" => jo! { "players": players, "rounds": self.shanghai_rounds },
            "checkout" => {
                let (min, max) = self.range.split_once('-').unwrap_or(("41", "100"));
                jo! { "players": one(), "min": min.parse().unwrap_or(41), "max": max.parse().unwrap_or(100), "rounds": self.checkout_rounds, "seed": env::below(1_000_000_000) }
            }
            _ => jo! { "players": players },
        }
    }
}
/// Who plays, in which order and in which team
#[derive(Clone)]
struct Who {
    roster: Vec<J>,
    team_mode: bool,
    teams: usize,
    team_of: HashMap<String, usize>,
}
impl Who {
    fn team(&self, i: usize) -> usize {
        self.team_of.get(self.roster[i]["id"].s()).copied().unwrap_or(i % self.teams) % self.teams
    }
    /// Fix every player's team, so that a new order never moves anyone to another team.
    fn pin(&mut self) {
        self.team_of = (0..self.roster.len()).map(|i| (self.roster[i]["id"].text(), self.team(i))).collect();
    }
    fn members(&self, k: usize) -> Vec<usize> {
        (0..self.roster.len()).filter(|&i| self.team(i) == k).collect()
    }
    /// To the neighbouring team, at the bottom
    fn move_team(&mut self, i: usize, right: bool) {
        self.pin();
        let k = self.team(i);
        let p = self.roster.remove(i);
        self.team_of.insert(p["id"].text(), if right { (k + 1).min(self.teams - 1) } else { k.saturating_sub(1) });
        self.roster.push(p);
    }
    /// Up inside the team; the top player represents the team at the start.
    fn move_up(&mut self, i: usize) {
        self.pin();
        if let Some(j) = (0..i).rfind(|&j| self.team(j) == self.team(i)) {
            self.roster.swap(i, j);
        }
    }
    fn set_teams(&mut self, n: usize) {
        self.pin();
        self.team_of.values_mut().for_each(|k| *k = (*k).min(n - 1));
        self.teams = n;
    }
    fn add(&mut self, l: Vec<J>, max: usize) {
        let l: Vec<J> = l.into_iter().filter(|p| !self.roster.iter().any(|x| x["id"] == p["id"])).take(max.saturating_sub(self.roster.len())).collect();
        if self.team_mode {
            // new players join the smallest team
            self.pin();
            for p in &l {
                let k = (0..self.teams).min_by_key(|k| self.team_of.values().filter(|v| *v == k).count()).unwrap_or(0);
                self.team_of.insert(p["id"].text(), k);
            }
        }
        self.roster.extend(l);
    }
    fn shuffle(&mut self) {
        for i in (1..self.roster.len()).rev() {
            self.roster.swap(i, env::below(i + 1));
        }
        if self.team_mode {
            self.team_of = self.roster.iter().enumerate().map(|(i, p)| (p["id"].text(), i % self.teams)).collect();
        }
    }
    fn set_bot(&mut self, i: usize, lv: i64) {
        let id = self.roster[i]["id"].clone();
        self.roster[i] = bot_player(lv).with("id", id);
    }
}

async fn begin(kind: &str, w: Who, o: Opts) {
    if w.roster.iter().all(|p| p["bot"].yes()) {
        return snack(t("setup.needPlayer"));
    }
    // small match records: only the address of a photo is stored, photos of this device are looked up when shown
    let slim = |p: &J| {
        let mut o = jo! { "id": &p["id"], "name": &p["name"], "hue": &p["hue"], "shape": &p["shape"] };
        if !p["kind"].is_null() {
            o.set("kind", &p["kind"]);
        }
        o.set_if("country", p["country"].clone()).set_if("bot", p["bot"].clone());
        if crate::net::is_url(&p["photo"]) {
            o.set("photo", &p["photo"]);
        }
        o
    };
    let mut players: Vec<J> = w.roster.iter().map(slim).collect();
    let team_mode = w.team_mode && big(kind);
    if kind == "cricket" && !w.team_mode && players.len() > MAX_CRICKET {
        return snack(tv("setup.tooMany", &[("n", &MAX_CRICKET)]));
    }
    let teams: Vec<Vec<usize>> = (0..w.teams).map(|k| w.members(k)).filter(|t| !t.is_empty()).collect();
    if team_mode && teams.len() < 2 {
        return snack(t("setup.needTeams"));
    }
    let mut first = None;
    // two or more sides: decide who starts
    let idx: Vec<Vec<usize>> = if team_mode { teams.clone() } else { (0..players.len()).map(|i| vec![i]).collect() };
    if big(kind) && idx.len() > 1 {
        let name = |k: usize, t: &[usize]| if team_mode { tv("team.n", &[("n", &(k + 1))]) } else { w.roster[t[0]]["name"].text() };
        let sides = idx.iter().enumerate().map(|(k, t)| Side { name: name(k, t), members: t.iter().map(|&i| w.roster[i].clone()).collect() }).collect();
        let Some(p) = choose_starter(sides).await else { return };
        first = Some(p.first);
        // the player who threw at the bull for a team becomes its first thrower
        for (t, r) in idx.iter().zip(p.reps) {
            players.swap(t[0], t[r]);
        }
    }
    let mut c = o.config(kind, players);
    if team_mode {
        c.set("teams", teams);
    }
    if let Some(f) = first {
        c.set("first", f);
    }
    play::start(kind, c);
}

/// Game picker of the "new match" screen
#[derive(Clone)]
struct Picker {
    sel: &'static str,
    on: Rc<dyn Fn(&'static str)>,
    /// keeps the players when another game is picked
    carry: Sig<Vec<J>>,
}
pub fn setup(kind: &str, akyaka: bool) -> Html {
    setup_view(kind, akyaka, None)
}
fn setup_view(kind: &str, akyaka: bool, picker: Option<Picker>) -> Html {
    let kind: Rc<str> = kind.into();
    view(format!("setup-{kind}{akyaka}{}", picker.is_some()), move |c| {
        c.store();
        let st = state::get();
        let last = last_setup(&st, &kind, akyaka);
        let max = max_players(&kind);
        let fits = |p: &J| p["bot"].no() || big(&kind);
        let mut roster: Vec<J> = picker.as_ref().map(|p| p.carry.get()).unwrap_or_default().into_iter().filter(fits).collect();
        if roster.is_empty() {
            for p in last["players"].a().iter().filter_map(|p| resolve(p, &st)).filter(fits) {
                if !roster.iter().any(|x| x["id"] == p["id"]) {
                    roster.push(p);
                }
            }
        }
        if roster.is_empty() {
            roster.push(state::me_player(&st));
        }
        roster.truncate(max);
        let team_of = last["teams"].a().iter().enumerate().flat_map(|(k, t)| t.a().iter().map(move |i| (k, i.u()))).map(|(k, i)| (last["players"][i]["id"].text(), k)).collect();
        let who = c.sig(Who { roster, team_mode: big(&kind) && last["teams"].yes(), teams: last["teams"].len().max(2), team_of });
        let o = c.sig(Opts::of(&kind, &last, akyaka));
        let had_scoring = last["scoring"].yes();
        let change = move |ms: u32, f: &dyn Fn(&mut Who)| {
            who.upd(f);
            haptic(ms);
        };
        move || {
            let (w, q) = (who.get(), o.get());
            if let Some(p) = picker.as_ref().filter(|_| max > 1) {
                p.carry.put(w.roster.clone());
            }
            let total = w.roster.len();
            let cricket = &*kind == "cricket";
            let kind_label = |p: &J| if p["bot"].yes() { format!("{} {} · {}", t("setup.level"), p["bot"].i(), bot_strength(p["bot"].i(), cricket)) } else { t(&format!("kind.{}", p["kind"].s())).into() };
            let bot_slider = |i: usize| w.roster[i]["bot"].yes().then(|| level_slider(w.roster[i]["bot"].i(), move |v| who.upd(|w| w.set_bot(i, v))));
            let team = |k: usize| {
                let mem = w.members(k);
                let slot = |(pos, &i): (usize, &usize)| {
                    let p = &w.roster[i];
                    html! {
                        <div class="team-slot" key={p["id"].text()}>
                            <div class="ts-main">
                                {avatar(p, "")}
                                <div class="grow" style="min-width:0"><div class="title-s ellipsis">{p["name"].text()}</div>
                                    <div class="kind ellipsis">if pos == 0 { {icon_s("flag", 14)}{t("setup.teamFirst")} } else { {icon_s(kind_icon(p), 14)}{kind_label(p)} }</div></div>
                            </div>
                            {bot_slider(i)}
                            <div class="ts-btns">
                                {icon_btn_if(k > 0, "", "chevron_left", t("setup.prevTeam"), move || change(10, &|w| w.move_team(i, false)))}
                                {icon_btn_if(pos > 0, "", "keyboard_arrow_up", t("setup.moveUp"), move || change(8, &|w| w.move_up(i)))}
                                {icon_btn("", "close", t("common.remove"), move || who.upd(|w| { w.pin(); w.roster.remove(i); }))}
                                {icon_btn_if(k + 1 < w.teams, "", "chevron_right", t("setup.nextTeam"), move || change(10, &|w| w.move_team(i, true)))}
                            </div>
                        </div>
                    }
                };
                html! {
                    <div class={format!("team-col k{k}")} key={k}>
                        <div class="team-head"><span class={format!("team-chip k{k}")}>{k + 1}</span><span class="title-s grow">{tv("team.n", &[("n", &(k + 1))])}</span><span class="badge">{mem.len()}</span></div>
                        { for mem.iter().enumerate().map(slot) }
                        if mem.is_empty() { <div class="team-empty">{t("setup.teamEmpty")}</div> }
                    </div>
                }
            };
            let row = |i: usize| {
                let p = &w.roster[i];
                html! {
                    <div class="roster-row" key={p["id"].text()}>
                        <span class="order">{i + 1}</span>
                        {avatar(p, "l")}
                        <div class="grow" style="min-width:0">
                            <div class="title-m ellipsis">{p["name"].text()}</div>
                            <div class="kind">{icon_s(kind_icon(p), 16)}{kind_label(p)}</div>
                            {bot_slider(i)}
                        </div>
                        if total > 1 {
                            <div class="col-btns">
                                {icon_btn_if(i > 0, "", "keyboard_arrow_up", t("setup.moveUp"), move || change(8, &|w| w.roster.swap(i - 1, i)))}
                                {icon_btn_if(i + 1 < total, "", "keyboard_arrow_down", t("setup.moveDown"), move || change(8, &|w| w.roster.swap(i, i + 1)))}
                            </div>
                        }
                        {icon_btn("", "close", t("common.remove"), move || who.upd(|w| { w.roster.remove(i); }))}
                    </div>
                }
            };
            let add = {
                let kind = kind.clone();
                move || {
                    let (l, kind) = (who.with(|w| w.roster.clone()), kind.to_string());
                    spawn(async move {
                        let room = max - l.len().min(max);
                        let l = add_players(l, room, kind).await;
                        if !l.is_empty() {
                            who.upd(|w| w.add(l, max));
                        }
                    });
                }
            };
            let shuffle = move || {
                who.upd(Who::shuffle);
                snack(t("setup.shuffled"));
            };
            let start = {
                let kind = kind.clone();
                move || {
                    let kind = kind.clone();
                    spawn(async move { begin(&kind, who.get(), o.get()).await });
                }
            };
            let title = if picker.is_some() { t("home.newGame") } else if cricket && q.mode == "akyaka" { t("cricket.akyaka") } else { t(&format!("mode.{kind}")) };
            html! {
                <div class="screen-enter">
                    {top_bar(title, "#/", Html::default())}
                    <div class="setup-grid setup-pad">
                        <div class="card stack">
                            <div class="row between">
                                <div class="title-l">{t("setup.players")}{" "}<span class="muted title-m">{total}{"/"}{max}</span></div>
                                if total > 1 { {btn("text s", "shuffle", t("setup.shuffle"), shuffle)} }
                            </div>
                            if big(&kind) {
                                <div class="grid cols-2">
                                    {seg("s", &w.team_mode, vec![opt_icon(false, t("setup.solo"), "person"), opt_icon(true, t("setup.teams"), "groups")], move |v| who.upd(|w| w.team_mode = v))}
                                    if w.team_mode { {seg("s", &w.teams, [2, 3, 4].map(|n| opt_plain(n, tv("setup.nTeams", &[("n", &n)]))).into(), move |n| who.upd(|w| w.set_teams(n)))} }
                                </div>
                            }
                            if total > 1 { <div class="body-s muted" style="margin-top:-8px">{t(if w.team_mode { "setup.teamHint" } else { "setup.orderHint" })}</div> }
                            if w.team_mode {
                                <div class={format!("team-board n{}", w.teams)}>{ for (0..w.teams).map(team) }</div>
                            } else {
                                <div class="roster">{ for (0..total).map(row) }
                                    if total == 0 { <div class="body-m muted" style="text-align:center;padding:16px">{t("setup.needPlayer")}</div> }</div>
                            }
                            if total < max { {btn("tonal m block", "group_add", t("setup.addPlayers"), add)} }
                        </div>
                        <div class="card stack">
                            if let Some(p) = &picker { {pick_game(p)} }
                            {options(&kind, &q, o, had_scoring)}
                        </div>
                    </div>
                    <div class="start-bar">{btn("filled l", "play_arrow", t("setup.start"), start)}</div>
                </div>
            }
        }
    })
}
fn setting(ic: &str, title: &'static str, sub: &'static str, on: bool, f: impl Fn(bool) + 'static) -> Html {
    let text = if sub.is_empty() { html! { <div class="grow">{t(title)}</div> } } else { html! { <div class="grow"><div class="title-s">{t(title)}</div><div class="body-s muted">{t(sub)}</div></div> } };
    html! { <div class="setting" style="border-radius:var(--r-l)">{icon(ic)}{text}{switch(on, t(title), f)}</div> }
}
fn field(label: &'static str, body: Html) -> Html {
    html! { <div class="field"><span class="label-l">{t(label)}</span>{body}</div> }
}
/// Choices whose texts are "prefix.value"
fn named(prefix: &str, l: &[&str], plain: bool) -> Vec<Opt<String>> {
    let one = |v: &&str| {
        let label = t(&format!("{prefix}.{v}"));
        if plain { opt_plain(v.to_string(), label) } else { opt(v.to_string(), label) }
    };
    l.iter().map(one).collect()
}
fn numbers(l: &[i64]) -> Vec<Opt<i64>> {
    l.iter().map(|v| opt_plain(*v, v.to_string())).collect()
}
fn options(kind: &str, q: &Opts, o: Sig<Opts>, had_scoring: bool) -> Html {
    let legs = |n: i64, one, many| format!("{n} {}", t(if n == 1 { one } else { many }));
    match kind {
        "x01" => {
            let starts = [301, 501, 701, 1001].map(|v| opt_plain(v, v.to_string())).into_iter().chain([opt_plain(0, t("setup.custom"))]).collect();
            let set_start = move |v| o.upd(|o| {
                o.custom = v == 0;
                if v > 0 { o.start = v } else { o.typed = o.start.to_string() }
            });
            // the limits count when the match starts; the field keeps what is typed until it is left
            let typed_start = typed(move |s| o.upd(|o| {
                o.start = s.trim().parse::<f64>().ok().filter(|v| *v != 0.0).map_or(501, |v| v.clamp(2.0, 9999.0) as i64);
                o.typed = s;
            }));
            let left = move |_: FocusEvent| o.upd(|o| o.typed = o.start.to_string());
            // "best of" an even number could end level: 3, 5, 7, ...
            let best = q.fmt == "best";
            let set_fmt = move |v: String| o.upd(|o| {
                if v == "best" {
                    (o.legs, o.sets_n) = (o.legs | 1, o.sets_n | 1);
                }
                o.fmt = v;
            });
            let first = t("setup.firstTo");
            let win_legs = legs(q.to_win(q.legs), "setup.leg", "setup.legs");
            let sum = if q.sets { format!("{first} {} · {} {win_legs}", legs(q.to_win(q.sets_n), "setup.set", "setup.sets"), t("setup.eachSet")) } else { format!("{first} {win_legs}") };
            html! { <>
                <div class="field"><span class="label-l">{t("setup.startScore")}</span>
                    {seg("", &if q.custom { 0 } else { q.start }, starts, set_start)}
                    if q.custom { <input class="textfield" type="number" min="2" max="9999" value={q.typed.clone()} oninput={typed_start} onblur={left} /> }
                </div>
                <div class="grid resp">
                    {field("setup.in", seg("s", &q.in_, named("rule", &["straight", "double", "master"], true), move |v| o.upd(|o| o.in_ = v)))}
                    {field("setup.out", seg("s", &q.out, named("rule", &["double", "straight", "master"], true), move |v| o.upd(|o| o.out = v)))}
                </div>
                {field("setup.format", html! {
                    <div class="grid cols-2">
                        {seg("s", &q.fmt, vec![opt("first".to_string(), t("setup.firstTo")), opt("best".to_string(), t("setup.bestOf"))], set_fmt)}
                        {seg("s", &q.sets, vec![opt(false, "Leg"), opt(true, "Set")], move |v| o.upd(|o| o.sets = v))}
                    </div>
                })}
                <div class="row wrap" style="justify-content:space-around">
                    if q.sets { <div class="stack s" style="align-items:center"><span class="label-l muted">{t("setup.sets")}</span>{stepper_by(if best { 2 } else { 1 }, q.sets_n, 25, t("setup.sets"), move |v| o.upd(|o| o.sets_n = v))}</div> }
                    <div class="stack s" style="align-items:center"><span class="label-l muted">{t(if q.sets { "setup.legsPerSet" } else { "setup.legs" })}</span>{stepper_by(if best { 2 } else { 1 }, q.legs, 25, t("setup.legs"), move |v| o.upd(|o| o.legs = v))}</div>
                </div>
                <div class="body-m muted" style="text-align:center">{sum}</div>
                {setting("timer", "setup.roundLimit", "setup.roundLimitSub", q.limit, move |v| o.upd(|o| o.limit = v))}
                if q.limit { {seg("", &q.rounds, [10, 15, 20, 25].map(|v| opt_plain(v, tv("setup.roundsN", &[("n", &v)]))).into(), move |v| o.upd(|o| o.rounds = v))} }
            </> }
        }
        "cricket" => {
            let set_mode = move |m| o.upd(|o| {
                o.mode = m;
                if !had_scoring { o.scoring = "penalty".into() }
            });
            html! { <>
                {field("setup.game", seg("wrap", &q.mode, named("cricket", &["cricket", "tactics", "fullboard", "akyaka"], false), set_mode))}
                <div class="body-s muted">{t(&format!("cricket.{}.desc", q.mode))}</div>
                if q.mode == "fullboard" || q.mode == "tactics" { {setting("filter_list_off", "setup.no1011", "setup.no1011Sub", q.no1011, move |v| o.upd(|o| o.no1011 = v))} }
                if q.mode != "akyaka" {
                    {field("setup.scoring", html! { <>
                        {seg("wrap", &q.scoring, named("scoring", &["none", "penalty", "master"], false), move |v| o.upd(|o| o.scoring = v))}
                        <div class="body-s muted">{t(&format!("scoring.{}.desc", q.scoring))}</div>
                    </> })}
                }
                <div class="row between"><span class="label-l muted">{t("setup.firstTo")}{" ("}{t("setup.legs")}{")"}</span>{stepper(q.cricket_legs, 15, t("setup.legs"), move |v| o.upd(|o| o.cricket_legs = v))}</div>
            </> }
        }
        "atc" => html! { <>
            {field("setup.target", seg("", &q.atc, named("setup.atc", &["any", "double", "treble"], false), move |v| o.upd(|o| o.atc = v)))}
            {setting("radio_button_checked", "setup.includeBull", "", q.bull, move |v| o.upd(|o| o.bull = v))}
            if q.atc == "any" { {setting("fast_forward", "setup.atcSkip", "setup.atcSkipSub", q.skip, move |v| o.upd(|o| o.skip = v))} }
            <div class="body-s muted">{t("mode.atc.long")}</div>
        </> },
        "bobs27" => html! { <>
            <div class="body-m">{t("mode.bobs27.long")}</div>
            {setting("block", "setup.outAtZero", "setup.outAtZeroSub", q.out_at_zero, move |v| o.upd(|o| o.out_at_zero = v))}
        </> },
        "doubles" => html! { <div class="body-m">{t("mode.doubles.long")}</div> },
        "c121" => html! { <>
            {field("setup.rounds", seg("", &q.c121_rounds, numbers(&[10, 20, 30]), move |v| o.upd(|o| o.c121_rounds = v)))}
            {field("setup.failRule", seg("", &q.fail, vec![opt("down".to_string(), t("setup.failDown")), opt("start".to_string(), t("setup.failStart"))], move |v| o.upd(|o| o.fail = v)))}
            <div class="body-m">{t("mode.c121.long")}</div>
        </> },
        "shanghai" => html! { <>
            {field("setup.rounds", seg("", &q.shanghai_rounds, vec![opt_plain(7, "1–7"), opt_plain(20, "1–20")], move |v| o.upd(|o| o.shanghai_rounds = v)))}
            <div class="body-m">{t("mode.shanghai.long")}</div>
        </> },
        "checkout" => html! { <>
            {field("setup.range", seg("wrap", &q.range, ["2-40", "41-100", "101-130", "131-170", "2-170"].map(|v| opt_plain(v.to_string(), v.replace('-', "–"))).into(), move |v| o.upd(|o| o.range = v)))}
            {field("setup.rounds", seg("", &q.checkout_rounds, numbers(&[10, 20, 30]), move |v| o.upd(|o| o.checkout_rounds = v)))}
            <div class="body-s muted">{t("mode.checkout.long")}</div>
        </> },
        _ => Html::default(),
    }
}

// ---------- New match: first the game, then its settings ----------
const MAIN: [(&str, &str, &str); 2] = [("x01", "sports_score", "c-primary"), ("cricket", "grid_view", "c-tertiary")];
const PRACTICE: [&str; 7] = ["c121", "atc", "bobs27", "doubles", "checkout", "shanghai", "akyaka"];

fn pick_game(p: &Picker) -> Html {
    let choose = |id: &'static str| {
        let (on, sel) = (p.on.clone(), p.sel);
        move |_: MouseEvent| if sel != id { on(id) }
    };
    let main = |&(id, ic, colour): &(&'static str, &str, &str)| {
        let on = p.sel == id;
        html! {
            <button class={format!("gp-main {colour}{}", if on { " on" } else { "" })} onclick={choose(id)}>
                {icon_s(ic, 28)}<span class="title-m">{if id == "x01" { "X01" } else { t(&format!("mode.{id}")) }}</span>if on { {icon_s("check_circle", 20)} }</button>
        }
    };
    html! {
        <div class="field game-pick-field"><span class="label-l">{t("setup.pickGame")}</span>
            <div class="game-pick">{ for MAIN.iter().map(main) }</div>
            <span class="label-m muted">{t("home.practice")}</span>
            <div class="chips">{ for PRACTICE.iter().map(|id| html! { <button class={if p.sel == *id { "chip on" } else { "chip" }} onclick={choose(id)}>{t(&format!("mode.{id}"))}</button> }) }</div>
        </div>
    }
}
pub fn play_hub() -> Html {
    view("hub", |c| {
        let last = state::setting("lastGame").text();
        let sel = c.sig(MAIN.iter().map(|m| m.0).chain(PRACTICE).find(|id| *id == last).unwrap_or("x01"));
        let carry = c.sig(vec![]);
        let on: Rc<dyn Fn(&'static str)> = Rc::new(move |id| {
            haptic(10);
            sel.set(id);
            state::update(|s| {
                s.at("settings").set("lastGame", id);
            });
        });
        move || {
            let s = sel.get();
            setup_view(if s == "akyaka" { "cricket" } else { s }, s == "akyaka", Some(Picker { sel: s, on: on.clone(), carry }))
        }
    })
}
