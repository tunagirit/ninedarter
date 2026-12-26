//! The screen of a running match: x01, cricket and the training games. (js/screens/game.js)
use super::camera::{cam_button, leave_game, use_camera, Cam, Rules as CamRules};
use super::common::mode_name;
use super::online::{leave_dialog, need_cam, online_bar, opp_turn};
use super::statstable::stats_table;
use crate::cam::remote::game_open;
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use crate::{native, net, play, video, voice};
use nd_core::cricket::{self, Cricket, Mode};
use nd_core::darts::{can_open, checkout_route, d, evaluate, is_one_dart_finish, is_valid_visit_score, min_checkout_darts, Dart, Rule, MISS};
use nd_core::game::State;
use nd_core::i18n::{t, tv};
use nd_core::numbers::fmt1;
use nd_core::teams::{is_team_game, side_name};
use nd_core::x01::{self, X01};
use nd_core::{jo, json::J, state, training as tr};
use std::future::Future;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use yew::prelude::*;

pub fn game(id: &str) -> Html {
    view(format!("game-{id}"), |c: Cx| {
        let a = state::get()["active"].clone();
        game_open(true);
        voice::warm();
        c.end(leave_game); // leaving the match switches the camera off; another device stays paired
        // the opponent's visits are announced like my own
        if a["online"].yes() {
            let a = a.clone();
            c.hear(&net::NEWS, move |e| match e {
                net::News::Visit(s) => after_push(&a, Some((**s).clone())),
                net::News::Undo => snack(tv("online.undone", &[("name", &a["config"]["players"][1 - a["online"]["me"].u()]["name"].text())])),
                _ => {}
            });
        }
        move || match a["type"].s() {
            "x01" => view("x01", x01_game),
            "cricket" => view("cricket", cricket_game),
            "atc" => view("atc", atc_game),
            "bobs27" => view("bobs27", bobs_game),
            "checkout" => view("checkout", checkout_game),
            "c121" => view("c121", c121_game),
            "doubles" => view("doubles", doubles_game),
            "shanghai" => view("shanghai", shanghai_game),
            _ => Html::default(),
        }
    })
}

// ---------- shared pieces ----------
/// What every state can tell
trait Turn {
    fn turn(&self) -> (usize, bool);
}
impl Turn for X01 {
    fn turn(&self) -> (usize, bool) {
        (self.current, self.finished)
    }
}
impl Turn for Cricket {
    fn turn(&self) -> (usize, bool) {
        (self.current, self.finished)
    }
}
impl Turn for J {
    fn turn(&self) -> (usize, bool) {
        (self["current"].u(), self["finished"].yes())
    }
}
/// The running match with its state, worked out again only when the visits changed. After the end it stays as it was.
struct Match<T: 'static> {
    last: Sig<(J, Rc<T>)>,
    calc: fn(&J, &[J]) -> T,
    locked: Sig<bool>,
    /// the clock behind `locked`
    wait: Sig<i32>,
}
/// What "undo" does before it takes back a visit
struct Back {
    /// there is something that is not entered yet
    on: bool,
    f: Rc<dyn Fn() -> bool>,
}
impl<T> Clone for Match<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Match<T> {}
impl<T: Turn + 'static> Match<T> {
    fn new(c: Cx, calc: fn(&J, &[J]) -> T) -> Self {
        c.store();
        let a = state::get()["active"].clone();
        let s = Rc::new(calc(&a["config"], a["actions"].a()));
        Match { last: c.sig((a, s)), calc, locked: c.sig(false), wait: c.sig(0) }
    }
    fn both(&self) -> (J, Rc<T>) {
        let a = state::get()["active"].clone();
        let (old, s) = self.last.get();
        if a["id"] != old["id"] {
            return (old, s);
        }
        let s = if a["actions"] == old["actions"] { s } else { Rc::new((self.calc)(&a["config"], a["actions"].a())) };
        self.last.put((a.clone(), s.clone()));
        (a, s)
    }
    fn a(&self) -> J {
        self.both().0
    }
    fn s(&self) -> Rc<T> {
        self.both().1
    }
    fn visits(&self) -> usize {
        self.a()["actions"].len()
    }
    fn finished(&self) -> bool {
        self.s().turn().1
    }
    /// The next input waits until this one is shown.
    fn lock(&self, ms: i32, f: impl FnOnce() + 'static) {
        let l = self.locked;
        l.set(true);
        self.wait.put(later(ms, move || {
            l.set(false);
            f();
        }));
    }
    /// Undo first stops a visit that is shown but not entered yet and takes back its last dart (`pop`: false when there is none).
    fn back(self, on: bool, pop: impl Fn() -> bool + 'static) -> Back {
        let f = Rc::new(move || {
            let waits = self.locked.get();
            if waits {
                stop_later(self.wait.get());
                self.locked.set(false);
            }
            pop() || waits
        });
        Back { on: on || self.locked.get(), f }
    }
    fn push(&self, action: J) {
        after_push(&self.a(), play::push(action));
    }
    /// Bots throw by themselves.
    fn bots(self, c: Cx, act: fn(&T, &J) -> Option<J>) {
        let clock = c.timer();
        c.watch(move || (self.visits(), self.s().turn()), move |(_, (cur, over))| {
            clock.stop();
            if self.a()["config"]["players"][*cur]["bot"].no() || *over {
                return;
            }
            clock.set(state::setting("botSpeed").i() as i32, move || {
                let (a, s) = self.both();
                if let Some(x) = act(&s, &a["config"]) {
                    self.push(x);
                }
            });
        });
    }
    /// Run `f` when a visit was entered or taken back.
    fn on_visit(self, c: Cx, f: impl Fn() + 'static) {
        let n = c.sig(self.visits());
        c.after(move || {
            if n.get() != self.visits() {
                n.put(self.visits());
                f();
            }
        });
    }
    /// Online: is it not my turn (opponent throws, or my last visit is still on its way)?
    fn theirs(&self) -> bool {
        let (a, s) = self.both();
        let (cur, over) = s.turn();
        a["online"].yes() && (over || cur != a["online"]["me"].u())
    }
    /// Camera match without my camera
    fn need(&self) -> bool {
        let a = self.a();
        a["online"]["cam"].yes() && !self.theirs() && !video::state().mine
    }
    /// Nobody can enter anything here now: bot, opponent, or no camera in a camera match
    fn closed(&self) -> bool {
        let (a, s) = self.both();
        a["config"]["players"][s.turn().0]["bot"].yes() || self.theirs() || (a["online"]["cam"].yes() && !video::state().mine)
    }
    /// My darts so far go to the opponent's screen.
    fn online(self, c: Cx, darts: impl Fn() -> Vec<Dart> + 'static) {
        if self.a()["online"].no() {
            return;
        }
        c.on(&video::VIDEO);
        c.on(&net::NET);
        c.watch(move || (self.theirs(), darts()), |(theirs, l)| {
            if let Some(line) = net::line().filter(|_| !theirs) {
                line.live(&l.iter().map(|d| J::from(*d)).collect::<Vec<_>>());
            }
        });
    }
    /// What the input area shows instead while it is not my turn online
    fn net_panel(&self) -> Option<Html> {
        let (a, s) = self.both();
        let (cur, over) = s.turn();
        if self.theirs() {
            let p = if over { a["online"]["me"].u() } else { cur };
            Some(opp_turn(&a["config"]["players"][p], over))
        } else {
            self.need().then(need_cam)
        }
    }
}
fn act(k: &str, v: impl Into<J>) -> J {
    J::obj().with(k, v)
}
fn darts_j(l: &[Dart]) -> J {
    l.iter().map(|d| J::from(*d)).collect()
}

async fn exit_dialog() {
    let r = open_dialog(|_, close: Close<&'static str>| {
        move || html! { <>
            <div class="icon-head">{icon_s("pause_circle", 32)}</div>
            <div class="headline-s" style="text-align:center">{t("game.pauseTitle")}</div>
            <div class="body-m muted" style="text-align:center">{t("game.pauseText")}</div>
            <div class="stack s">
                {btn("filled", "play_arrow", t("common.continue"), move || close.with("stay"))}
                {btn("tonal", "home", t("game.later"), move || close.with("later"))}
                {btn("danger", "delete", t("game.abandon"), move || close.with("abandon"))}
            </div>
        </> }
    }).await;
    match r {
        Some("later") => {
            play::pause();
            go("#/");
            snack(t("game.pausedSaved"));
        }
        Some("abandon") => {
            play::abandon();
            go("#/");
        }
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Menu {
    X01,
    Cricket { board: bool },
    Plain,
}
/// Takes the last entry out of a list on the screen.
fn pop<T>(l: Sig<Vec<T>>) -> bool {
    let some = !l.with(Vec::is_empty);
    if some {
        l.upd(|l| l.pop());
    }
    some
}
fn game_top(a: &J, sub: String, more: Html, menu: Menu, before: Back) -> Html {
    let online = a["online"].yes();
    let can = before.on || if online { net::can_undo(a) } else { !a["actions"].is_empty() };
    let leave = with!(a; move || {
        let a = a.clone();
        spawn(async move { if online { leave_dialog(a).await } else { exit_dialog().await } });
    });
    let back = move || {
        haptic(15);
        if !(before.f)() && play::undo() {
            snack(t("game.undone"));
        }
    };
    let b = a.clone();
    html! { <>
        <div class="game-top">
            {icon_btn("", "close", t("common.close"), leave)}
            <div class="info"><div class="title-m">{mode_name(a["type"].s(), &a["config"])}</div>if !sub.is_empty() { <div class="body-s muted">{sub}</div> }</div>
            {icon_btn_if(can, "", "undo", t("game.undo"), back)}
            {more}
            if a["type"].s() != "c121" { {cam_button()} }
            {icon_btn("", "tune", t("game.settings"), move || game_settings(&b, menu))}
        </div>
        if online { {online_bar()} }
    </> }
}

fn set(k: &'static str, v: impl Into<J>) {
    state::update(|s| {
        s.at("settings").set(k, v);
    });
}
fn in_field(ic: &str, label: &str, control: Html) -> Html {
    html! { <div class="field"><span class="label-l">{icon_s(ic, 18)}{" "}{label}</span>{control}</div> }
}
/// Quick settings in the game: caller, vibration, input mode and the game's own options
fn game_settings(a: &J, menu: Menu) {
    let bots = a["config"]["players"].a().iter().any(|p| p["bot"].yes());
    let done = open_dialog(move |c, close: Close<()>| {
        c.store();
        move || {
            let s = state::get()["settings"].clone();
            let caller = if s["caller"] == J::Bool(false) { "off".to_string() } else { s["callerLevel"].or_no("all").text() };
            let row = |ic: &str, title: &str, sub: &str, control: Html| html! {
                <div class="gs-row">{icon(ic)}<div class="grow"><div class="title-s">{title}</div>if !sub.is_empty() { <div class="body-s muted">{sub}</div> }</div>{control}</div>
            };
            let toggle = |k: &'static str, label: &'static str| switch(s[k].yes(), t(label), move |v| set(k, v));
            let call = |v: String| state::update(|x| {
                let on = v != "off";
                let s = x.at("settings").set("caller", on);
                if on {
                    s.set("callerLevel", v);
                }
            });
            let awake = native::in_app() || js::has(&js::navigator_object(), "wakeLock");
            let words = |l: &[(&str, &str)]| l.iter().map(|(v, k)| opt(v.to_string(), t(k))).collect::<Vec<_>>();
            html! { <>
                <div class="row between"><div class="headline-s">{t("game.settings")}</div>{icon_btn("", "close", t("common.close"), move || close.cancel())}</div>
                <div class="field"><span class="label-l">{icon_s("record_voice_over", 18)}{" "}{t("settings.caller")}</span>
                    {seg("", &caller, words(&[("all", "gs.callAll"), ("big", "gs.callBig"), ("off", "gs.callOff")]), call)}
                    <span class="body-s muted">{t(match &*caller { "big" => "gs.callBigSub", "off" => "gs.callOffSub", _ => "gs.callAllSub" })}</span></div>
                if menu == Menu::X01 {
                    {in_field("dialpad", t("game.inputMode"), seg("", &s["inputMode"].text(), words(&[("keypad", "settings.keypad"), ("darts", "settings.perDart"), ("keyboard", "settings.keyboard")]), |v| set("inputMode", v)))}
                }
                if menu == (Menu::Cricket { board: false }) && bots { <div class="body-s muted">{icon_s("info", 16)}{" "}{t("gs.boardNoBots")}</div> }
                if menu == (Menu::Cricket { board: true }) {
                    {in_field("touch_app", t("game.inputMode"), seg("", &(if s["cricketInput"].s() == "board" { "board" } else { "darts" }).to_string(), words(&[("darts", "gs.inputPad"), ("board", "gs.inputBoard")]), |v| set("cricketInput", v)))}
                }
                <div class="list">
                    {row("vibration", t("settings.vibrate"), "", toggle("vibrate", "settings.vibrate"))}
                    {row("light_mode", t("gs.keepAwake"), t(if awake { "gs.keepAwakeSub" } else { "gs.keepAwakeNo" }), switch(s["keepAwake"] != J::Bool(false), t("gs.keepAwake"), |v| set("keepAwake", v)))}
                    if menu == Menu::X01 {
                        {row("lightbulb", t("settings.hints"), t("settings.hintsSub"), toggle("hints", "settings.hints"))}
                        {row("ads_click", t("settings.askDoubles"), t("settings.askDoublesSub"), toggle("askDoubles", "settings.askDoubles"))}
                    }
                </div>
                if bots {
                    {in_field("speed", t("settings.botSpeed"), seg("s", &s["botSpeed"].i(), vec![opt(1600, t("settings.slow")), opt(900, t("settings.normal")), opt(300, t("settings.fast"))], |v| set("botSpeed", v)))}
                }
            </> }
        }
    });
    spawn(async { let _ = done.await; });
}

/// Speak, celebrate and tell after a visit.
fn after_push(a: &J, ns: Option<State>) {
    let Some(ns) = ns else { return };
    let c = &a["config"];
    if let State::X01(s) = &ns {
        let v = match (&s.event, s.legs.last()) {
            (Some(_), Some(l)) => l.visits.last(),
            _ => s.visits.last(),
        };
        if let Some(v) = v.filter(|_| !s.last_bull) {
            let won = s.legs.last().map_or((1, 1), |l| (l.set, l.leg));
            voice::call(if v.checkout { match s.event.as_ref().map(|e| e.kind) { Some("match") => voice::Call::Match, Some("set") => voice::Call::Set(won.0), _ => voice::Call::Leg(won.1) } } else if v.bust { voice::Call::Bust } else { voice::Call::Score(v.score) });
        }
        if s.event.is_none() && !s.finished && s.bulloff.is_none() {
            let rem = s.remaining[s.side];
            if rem <= 170 && checkout_route(rem, 3, Rule::of(&c["out"], Rule::Double)).is_some() && c["players"][s.current]["bot"].no() {
                voice::call_require(rem);
            }
        }
    }
    let (kind, side, bulloff) = match &ns {
        State::X01(X01 { event: Some(e), .. }) | State::Cricket(Cricket { event: Some(e), .. }) => (e.kind, e.side, e.bulloff),
        State::Other(s) if s["event"].yes() => ("match", s["event"]["side"].u(), false),
        _ => return,
    };
    let name = || side_name(c, side);
    match kind {
        "bulloff" | "bulloffTie" => {
            snack(t(if kind == "bulloff" { "game.bulloffStart" } else { "game.bulloffTie" }));
            haptic(40);
        }
        "match" => {
            confetti();
            if a["type"].s() != "x01" {
                voice::call_end(ns.tie(), &if ns.tie() { t("result.draw").into() } else { tv("game.matchWon", &[("name", &name())]) });
            }
        }
        _ => {
            snack(tv(if kind == "set" { "game.setWon" } else if bulloff { "game.bulloffWon" } else { "game.legWon" }, &[("name", &name())]));
            haptic(40);
        }
    }
}

fn numbers(from: i64, to: i64) -> Vec<Opt<i64>> {
    (from..=to).map(|n| opt_plain(n, n.to_string())).collect()
}
/// (darts used, darts at a double)
fn checkout_dialog(min: i64, ask_dbl: bool) -> impl Future<Output = Option<(i64, i64)>> {
    open_dialog(move |c, close| {
        let (used, dbl) = (c.sig(min), c.sig(1));
        move || html! { <>
            <div class="icon-head">{icon_s("celebration", 32)}</div>
            <div class="headline-s" style="text-align:center">{t("game.checkoutQ")}</div>
            <div class="field"><span class="label-l">{t("game.dartsUsed")}</span>{seg("", &used.get(), numbers(min, 3), move |v| { used.set(v); dbl.set(dbl.get().min(v)) })}</div>
            if ask_dbl { <div class="field"><span class="label-l">{t("game.dartsAtDouble")}</span>{seg("", &dbl.get(), numbers(1, used.get()), move |v| dbl.set(v))}</div> }
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn("filled", "check", t("common.ok"), move || close.with((used.get(), dbl.get())))}</div>
        </> }
    })
}
fn double_dialog() -> impl Future<Output = Option<i64>> {
    open_dialog(|_, close| {
        move || html! { <>
            <div class="headline-s">{t("game.dartsAtDoubleQ")}</div>
            <div class="grid" style="grid-template-columns:repeat(4,1fr)">{ for (0..4).map(|n| html! { <button class="key" onclick={move |_: MouseEvent| close.with(n)}>{n}</button> }) }</div>
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}</div>
        </> }
    })
}
fn dart_slots(labels: Vec<Html>) -> Html {
    let n = labels.len();
    let mut l = labels.into_iter();
    html! { <div class="dart-slots">{ for (0..3).map(|i| match l.next() {
        Some(x) => html! { <div class="slot filled">{x}</div> },
        None => html! { <div class={if i == n { "slot next" } else { "slot" }}>{icon_s("arrow_upward", 18)}</div> },
    }) }</div> }
}
fn mult_seg(mult: Sig<i32>) -> Html {
    seg("", &mult.get(), vec![opt(1, t("game.single")), opt(2, t("game.double")), opt(3, t("game.treble"))], move |v| mult.set(v))
}
fn thinking(p: &J) -> Html {
    html! { <>{avatar_x(p, "", true, false)}<span class="title-m">{tv("game.botThinking", &[("name", &p["name"].text())])}</span></> }
}
fn bull_label(v: i64) -> &'static str {
    match v {
        50 => t("game.redBull"),
        25 => "Bull",
        _ => t("game.bullMiss"),
    }
}
fn bull_thrown(bo: &x01::Bulloff, side: usize) -> &'static str {
    match bo.throws.iter().find(|x| x.0 == side) {
        Some(x) => bull_label(x.1),
        None => if bo.order.contains(&side) { "…" } else { "–" },
    }
}
fn bull_head(p: &J) -> Html {
    html! { <div class="bulloff-head"><div class="title-l">{t("game.bulloff")}{" · "}{p["name"].text()}</div><div class="body-s muted">{t("game.bulloffSub")}</div></div> }
}
fn bull_keys(on: impl Fn(i64) + Copy + 'static) -> Html {
    html! { <>
        <button class="alt" onclick={move |_: MouseEvent| on(0)}>{t("game.bullMiss")}</button>
        <button class="b" onclick={move |_: MouseEvent| on(25)}>{"Bull"}</button>
        <button class="b red" onclick={move |_: MouseEvent| on(50)}>{t("game.redBull")}</button>
    </> }
}

// ====================== X01 ======================
/// Header of a side card: one avatar + name, or the team's members with the current thrower highlighted
fn side_head(c: &J, side: usize, s: &X01, active: bool) -> Html {
    let p = |i: usize| &c["players"][i];
    if !is_team_game(c) {
        let p = p(s.sides[side][0]);
        return html! { <>{avatar_x(p, "", active && p["bot"].yes(), !active)}<span class="title-m grow ellipsis">{p["name"].text()}</span></> };
    }
    html! {
        <div class="grow" style="min-width:0">
            <div class="label-l">{side_name(c, side)}</div>
            <div class="team-members">{ for s.sides[side].iter().map(|i| {
                let (p, on) = (p(*i), active && *i == s.current);
                html! { <span class={if on { "tm on" } else { "tm" }}>{avatar_x(p, "", on && p["bot"].yes(), !on)}<span class="ellipsis">{p["name"].text()}</span></span> }
            }) }</div>
        </div>
    }
}

/// The input of an x01 game
#[derive(Clone, Copy)]
struct X01In {
    m: Match<X01>,
    entry: Sig<String>,
    err: Sig<bool>,
    darts: Sig<Vec<Dart>>,
    mult: Sig<i32>,
}
impl X01In {
    fn clear(&self) {
        self.darts.set(vec![]);
        self.entry.set(String::new());
        self.mult.set(1);
    }
    fn before(&self) -> i64 {
        let s = self.m.s();
        s.remaining[s.side]
    }
    fn fail(&self) {
        let e = self.err;
        e.set(true);
        haptic(60);
        later(400, move || e.set(false));
    }
    fn busy(&self) -> bool {
        self.m.closed() || self.m.locked.get()
    }
    fn bull(&self, v: i64) {
        if !self.busy() {
            haptic(12);
            let m = self.m;
            m.lock(120, move || m.push(act("bull", v)));
        }
    }
    fn press(&self, k: &str) {
        if self.busy() {
            return;
        }
        haptic(6);
        let mut e = self.entry.get();
        if k == "del" {
            e.pop();
            return self.entry.set(e);
        }
        e += k;
        self.accept(e);
    }
    /// A number as typed; never more than 180. Answers what stays in the field.
    fn accept(&self, typed: String) -> String {
        let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
        let short = digits.trim_start_matches('0');
        let e = if short.is_empty() && !digits.is_empty() { "0".to_string() } else { short.to_string() };
        if e.parse::<u64>().unwrap_or(if e.is_empty() { 0 } else { 999 }) > 180 {
            self.fail();
        } else {
            self.entry.set(e);
        }
        self.entry.get()
    }
    async fn ok(self, quick: Option<i64>) {
        let (a, s) = self.m.both();
        let (c, set) = (&a["config"], state::get()["settings"].clone());
        if self.m.closed() || s.finished || s.bulloff.is_some() {
            return;
        }
        let (score, before) = (quick.unwrap_or_else(|| self.entry.get().parse().unwrap_or(0)), s.remaining[s.side]);
        if !is_valid_visit_score(score) || (!s.opened[s.side] && !can_open(score, s.rules.inn)) {
            return self.fail();
        }
        let (after, out) = (before - score, s.rules.out);
        haptic(12);
        let ask = set["askDoubles"].yes() && out != Rule::Straight;
        if after == 0 {
            let Some(min) = min_checkout_darts(before, out) else { return self.fail() };
            let (mut used, mut dbl) = (3, 1);
            if min < 3 || ask {
                let Some(r) = checkout_dialog(min, ask).await else { return };
                (used, dbl) = r;
            }
            // not asked: no double data (keeps the checkout % honest)
            self.m.push(jo! { "score": score, "dartsUsed": used, "dbl": if ask { dbl } else { 0 } });
        } else {
            let mut dbl = 0;
            // darts at a double were possible when starting on a finish, or when the visit ended on one (e.g. 81: T19 leaves 24, then D12 missed)
            let could = before <= 50 || (before <= 170 && is_one_dart_finish(after, Rule::of(&c["out"], Rule::Double)));
            if ask && could && before >= 2 && s.opened[s.side] {
                let Some(r) = double_dialog().await else { return };
                dbl = r;
            }
            self.m.push(jo! { "score": score, "dbl": dbl });
        }
        self.entry.set(String::new());
    }
    /// The last dart or digit that is not entered yet
    fn take_back(&self) -> bool {
        let digit = self.entry.with(|e| !e.is_empty());
        if digit {
            self.entry.upd(|e| e.pop());
        }
        pop(self.darts) || digit
    }
    fn enter(self, quick: Option<i64>) {
        spawn(self.ok(quick));
    }
    fn add(&self, n: i32) {
        if self.busy() || self.darts.with(Vec::len) >= 3 {
            return;
        }
        haptic(8);
        let m = self.mult.get();
        let mut l = self.darts.get();
        l.push(d(n, match n { 0 => 1, 25 => m.min(2), _ => m }));
        self.darts.set(l.clone());
        self.mult.set(1);
        let s = self.m.s();
        let e = evaluate(self.before(), &l, s.rules, s.opened[s.side]);
        let over = e.bust || e.checkout;
        if over || l.len() == 3 {
            let m = self.m;
            m.lock(if over { 600 } else { 350 }, move || m.push(act("darts", darts_j(&l))));
        }
    }
    /// 26, 45, ... : often thrown scores
    fn quick(self) -> Html {
        let (bot, before) = (self.m.closed(), self.before());
        html! { <div class="quick">{ for [26, 45, 60, 81, 100, 140, 180].map(|q| html! {
            <button disabled={bot || q > before} onclick={move |_: MouseEvent| if !self.busy() { self.enter(Some(q)) }}>{q}</button>
        }) }</div> }
    }
    /// What would be left after the typed number
    fn rest(&self) -> Option<i64> {
        self.entry.get().parse::<i64>().ok().map(|e| self.before() - e).filter(|r| *r >= 0)
    }
}
fn scrim() -> bool {
    js::document().query_selector(".scrim").ok().flatten().is_some()
}

fn x01_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, x01::compute);
    let i = X01In { m, entry: c.sig(String::new()), err: c.sig(false), darts: c.sig(vec![]), mult: c.sig(1) };
    let cam = use_camera(c, CamRules {
        visits: Rc::new(move || m.visits()),
        skip: Rc::new(move || m.closed() || m.finished()),
        bull: Rc::new(move || m.s().bulloff.is_some()),
        on_bull: Rc::new(move |v| i.bull(v)),
        done: Rc::new(move |l| {
            let s = m.s();
            let e = evaluate(i.before(), l, s.rules, s.opened[s.side]);
            l.len() >= 3 || e.bust || e.checkout
        }),
        submit: Rc::new(move |l| m.push(act("darts", darts_j(&l)))),
        ask: None,
    });
    let pending = with!(cam; move || if cam.on() { cam.darts() } else { i.darts.get() });
    m.online(c, pending.clone());
    m.bots(c, x01::bot_action);
    m.on_visit(c, move || i.clear());
    let mode = c.sig(state::setting("inputMode"));
    c.after(move || {
        let now = state::setting("inputMode");
        if mode.get() != now {
            mode.put(now);
            i.clear();
        }
    });
    let field = NodeRef::default();
    c.watch(with!(cam; move || (mode.get(), cam.on(), m.visits(), m.closed())), with!(field; move |(mode, cam, _, bot)| {
        if mode.s() == "keyboard" && !cam && !bot && !scrim() {
            if let Some(e) = field.cast::<web_sys::HtmlElement>() {
                let _ = e.focus();
            }
        }
    }));
    c.listen(&js::window(), "keydown", with!(cam; move |e| {
        if scrim() || cam.on() || !matches!(mode.get().s(), "keypad" | "keyboard") {
            return;
        }
        // the field of the keyboard mode handles its own typing
        if e.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()).is_some_and(|x| x.closest(".kb-bar").ok().flatten().is_some()) {
            return;
        }
        match js::get(&e, "key").as_string().as_deref() {
            Some("Backspace") => i.press("del"),
            Some("Enter") => i.enter(None),
            Some(k) if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() => i.press(k),
            _ => {}
        }
    }));
    move || {
        let (a, s) = m.both();
        let (cf, set) = (&a["config"], state::get()["settings"].clone());
        let (side, pl, bot, darts) = (s.side, &cf["players"][s.current], m.closed(), pending());
        let per_dart = cam.on() || !matches!(mode.get().s(), "keypad" | "keyboard");
        let ev = (!darts.is_empty()).then(|| evaluate(i.before(), &darts, s.rules, s.opened[side]));
        let live = i.before() - ev.filter(|e| !e.bust).map_or(0, |e| e.score);
        let left = if per_dart { 3 - darts.len() } else { 3 };
        let bo = s.bulloff.as_ref();
        let rounds = cf["rounds"].i();
        let mut sub = if cf["sets"].yes() { format!("{} {} · {} {}", t("game.set"), s.set, t("game.leg"), s.leg) } else { format!("{} {}", t("game.leg"), s.leg) };
        if rounds > 0 {
            sub += &format!(" · {} {}/{rounds}", t("game.round"), if bo.is_some() { rounds } else { rounds.min(s.rounds_done() as i64 + 1) });
        }
        if bo.is_some() {
            sub += &format!(" · {}", t("game.bulloff"));
        } else if is_team_game(cf) {
            sub += &format!(" · {}", tv("game.throwing", &[("name", &pl["name"].text())]));
        }
        let many = s.n > 2;
        let stats = with!(a, s; move || {
            let (p, st) = (a["config"]["players"].clone(), x01::stats(&s, &a["config"]));
            let done = open_dialog(move |_, close: Close<()>| move || html! { <>
                <div class="headline-s">{t("game.liveStats")}</div>{stats_table("x01", &p, &st)}<div class="actions">{btn("filled", "", t("common.close"), move || close.cancel())}</div>
            </> });
            spawn(async { let _ = done.await; });
        });
        let card = |k: usize| {
            let active = k == side && !s.finished;
            let rem = if active && per_dart { live } else { s.remaining[k] };
            let route = if active && bo.is_none() && set["hints"].yes() && rem <= 170 { checkout_route(rem, left, s.rules.out) } else { None };
            let mine: Vec<&x01::Visit> = s.visits.iter().filter(|v| v.s == k).collect();
            html! {
                <div class={format!("pcard{}{}{}", if active { " active" } else { "" }, if is_team_game(cf) { " team" } else { "" }, if s.sides[k].len() > 2 { " crowd" } else { "" })} key={format!("side{k}")}>
                    <span class="turn-dot"></span>
                    <div class="pname">{side_head(cf, k, &s, active)}
                        <div class="legs">if cf["sets"].yes() { <span class="pip" title={t("setup.sets")}>{s.sets_won[k]}</span> }<span class="pip" title={t("setup.legs")}>{s.legs_won[k]}</span></div>
                    </div>
                    <div class="rem" key={rem.to_string()}><span class="bump" style="display:inline-block">{rem}</span></div>
                    <div class="sub"><span>{"⌀ "}{fmt1(s.side_match_avg(k))}</span><span>{tv("game.dartsN", &[("n", &s.side_darts(k))])}</span>
                        if let Some(v) = mine.last() { <span>{t("game.last")}{": "}{if v.bust { t("game.bust").to_string() } else { v.score.to_string() }}</span> }</div>
                    if let Some(bo) = bo { <div class="bo-throw">{icon_s("adjust", 18)}{" "}{t("game.bulloff")}{": "}<b>{bull_thrown(bo, k)}</b></div> }
                    if let Some(r) = route { <div class="hint" style={format!("--hn:{}", r.len())}>{ for r.iter().map(|d| html! { <b>{d.label()}</b> }) }</div> }
                    else if !many { <div class="visits">{ for mine[mine.len().saturating_sub(6)..].iter().map(|v| html! {
                        <span class={if v.bust { "bust" } else if v.score >= 100 { "hi" } else { "" }}>{if v.bust { "✕".to_string() } else { v.score.to_string() }}</span> }) }</div> }
                </div>
            }
        };
        let botting = pl["bot"].yes() && !s.finished;
        let net_panel = m.net_panel();
        let entry = i.entry.get();
        let empty = entry.is_empty();
        let enter_label = |size| if empty { html! { <span class="label-l">{t("game.noScore")}</span> } } else { icon_s("check", size) };
        let rest = |class: &'static str| i.rest().map(|r| html! { <span {class}>{"→ "}{r}</span> }).unwrap_or_default(); // an empty piece, not none: without it the pieces before it would be made anew
        let input = if net_panel.is_some() {
            Html::default()
        } else if bo.is_some() {
            if bot { Html::default() } else { html! { <>{bull_head(pl)}<div class="dartpad bulloff-pad">{bull_keys(move |v| i.bull(v))}{cam.panel()}</div></> } }
        } else if cam.on() {
            cam.panel()
        } else if mode.get().s() == "keyboard" {
            let oninput = move |e: InputEvent| {
                let f = e.target_unchecked_into::<web_sys::HtmlInputElement>();
                let v = i.accept(f.value());
                if f.value() != v {
                    f.set_value(&v);
                }
            };
            let onsubmit = move |e: SubmitEvent| {
                e.prevent_default();
                i.enter(None);
            };
            html! { <>
                {i.quick()}
                <form class="kb-bar" {onsubmit}>
                    <input ref={&field} id="kb-score" class={if i.err.get() { "kb-input err" } else { "kb-input" }} type="text" inputmode="numeric" pattern="[0-9]*" enterkeyhint="done" autocomplete="off" maxlength="3"
                        placeholder={t("game.typeScore")} aria-label={t("game.typeScore")} value={entry.clone()} disabled={bot} {oninput} />
                    {rest("kb-rest")}
                    <button type="submit" class="key ok kb-ok" disabled={bot} aria-label="OK">{enter_label(28)}</button>
                </form>
            </> }
        } else if mode.get().s() == "keypad" {
            html! { <>
                <div class="entry"><span class={format!("value{}{}", if empty { " placeholder" } else { "" }, if i.err.get() { " err" } else { "" })}>{if empty { t("game.enterScore").to_string() } else { entry.clone() }}</span>{rest("body-m muted")}</div>
                {i.quick()}
                <div class="keypad">
                    { for ["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(|k| html! { <button class="key" onclick={move |_: MouseEvent| i.press(k)}>{k}</button> }) }
                    <button class="key alt" onclick={move |_: MouseEvent| i.press("del")} aria-label={t("game.delete")}>{icon("backspace")}</button>
                    <button class="key" onclick={move |_: MouseEvent| i.press("0")}>{"0"}</button>
                    <button class="key ok" onclick={move |_: MouseEvent| i.enter(None)} aria-label="OK" disabled={bot}>{enter_label(32)}</button>
                </div>
            </> }
        } else {
            let mult = i.mult.get();
            let send = move |_: MouseEvent| {
                let l = i.darts.get();
                if !l.is_empty() {
                    m.lock(10, move || m.push(act("darts", darts_j(&l))));
                }
            };
            html! { <>
                {dart_slots(darts.iter().map(|d| d.label().into()).collect())}
                {mult_seg(i.mult)}
                <div class={format!("dartpad m{mult}")}>
                    { for (1..=20).map(|n| html! { <button class="n" onclick={move |_: MouseEvent| i.add(n)}>{n}</button> }) }
                    <button class="n" onclick={move |_: MouseEvent| i.add(25)} disabled={mult == 3}>{if mult == 2 { "Bull" } else { "25" }}</button>
                    <button onclick={move |_: MouseEvent| i.add(0)}>{t("game.miss")}</button>
                    <button class="wide alt" onclick={move |_: MouseEvent| i.darts.upd(|l| { l.pop(); })} disabled={darts.is_empty()}>{icon("backspace")}</button>
                    <button class="go" onclick={send} disabled={darts.is_empty()}>{icon("check")}</button>
                </div>
            </> }
        };
        html! {
            <div class="game">
                {game_top(&a, sub, icon_btn("", "leaderboard", t("game.liveStats"), stats), Menu::X01, m.back(!darts.is_empty() || !empty, with!(cam; move || if cam.on() { cam.take_back() } else { i.take_back() })))}
                <div class="game-body">
                    <div class={match s.n { 0..=2 => "players", 3..=6 => "players many", _ => "players many full" }}>{ for (0..s.n).map(card) }</div>
                    <div class={if botting { "input-panel waiting" } else { "input-panel" }}>
                        {net_panel}
                        if botting { <div class="entry botmsg" style="justify-content:center;gap:12px">{thinking(pl)}</div> }
                        {input}
                    </div>
                </div>
            </div>
        }
    }
}

// ====================== Cricket ======================
fn mark(n: i32) -> Html {
    if n <= 0 {
        return Html::default();
    }
    html! { <svg class="mark" viewBox="0 0 28 28" aria-label={n.to_string()}>
        <path d="M7 21 L21 7" />if n >= 2 { <path d="M7 7 L21 21" /> }if n >= 3 { <circle cx="14" cy="14" r="11" /> }
    </svg> }
}
fn key_label(x: i32) -> String {
    match x {
        25 => "Bull".into(),
        cricket::HOUSE => "House".into(),
        _ => cricket::target_name(x),
    }
}
/// What the darts of a visit are written as: marks on the number, on the double and on the treble bed
fn written(l: &[Dart], active: bool) -> Vec<(String, i32)> {
    let bed = |m| l.iter().filter(|d| d.m == m && (d.bed == Some(true) || !active)).count() as i32;
    let num = l.iter().filter(|d| active && d.bed != Some(true)).map(|d| d.m).sum();
    [(key_label(l[0].n), num), (t("game.double").to_string(), bed(2)), (t("game.treble").to_string(), bed(3))].into_iter().filter(|x| x.1 > 0).collect()
}
/// Fullboard, three darts in one number: the house, or the marks they would give?
fn house_choice(rest: Vec<Dart>, l: Vec<Dart>, active: bool) -> impl Future<Output = Option<Dart>> {
    open_dialog(move |_, close| {
        let (rest, l) = (rest.clone(), l.clone());
        move || html! { <>
            <div class="icon-head">{icon_s("call_split", 32)}</div>
            <div class="headline-s" style="text-align:center">{rest.iter().chain([&l[0]]).map(|d| crick_label(&Dart { house: false, ..*d })).collect::<Vec<_>>().join(" · ")}</div>
            <div class="body-m muted" style="text-align:center">{tv("fb.houseQ", &[("n", &key_label(l[0].n))])}</div>
            <div class="bed-choice list">
                { for l.iter().map(|x| {
                    let (x, close) = (*x, close.clone());
                    let w = if x.house { vec![("House".to_string(), 1)] } else { written(&rest.iter().copied().chain([x]).collect::<Vec<_>>(), active) };
                    html! { <button class={if x.house { "key ok" } else { "key alt" }} onclick={move |_: MouseEvent| close.with(x)}>
                        <span class="big">{w.iter().map(|x| x.0.clone()).collect::<Vec<_>>().join(" + ")}</span>
                        <span>{w.iter().map(|x| tv("fb.marks", &[("n", &x.0), ("m", &x.1)]).to_string()).collect::<Vec<_>>().join(" + ")}</span>
                    </button> }
                }) }
            </div>
            <div class="actions">{btn("text", "", t("common.cancel"), { let close = close.clone(); move || close.cancel() })}</div>
        </> }
    })
}
/// The dart as the player wants it counted; None: taken back
async fn count_as(s: Rc<Cricket>, rest: Vec<Dart>, d: Dart) -> Option<Dart> {
    let l = s.choices(&rest, d);
    if l.len() == 1 {
        return Some(l[0]);
    }
    if l[0].house {
        return house_choice(rest, l, s.has(0, d.n)).await;
    }
    bed_choice(d).await.map(|bed| Dart { bed: bed.then_some(true), ..d })
}
/// Fullboard double/treble: marks on the number, or one mark on the double/treble bed? true = the bed
fn bed_choice(d: Dart) -> impl Future<Output = Option<bool>> {
    open_dialog(move |_, close| {
        let (bed, letter) = (t(if d.m == 2 { "game.double" } else { "game.treble" }), if d.m == 3 { "T" } else { "D" });
        move || html! { <>
            <div class="icon-head">{icon_s("call_split", 32)}</div>
            <div class="headline-s" style="text-align:center">{if d.n == 25 { t("game.redBull").to_string() } else { format!("{letter}{}", d.n) }}</div>
            <div class="body-m muted" style="text-align:center">{tv("fb.choiceQ", &[("n", &key_label(d.n)), ("m", &d.m), ("bed", &bed)])}</div>
            <div class="bed-choice">
                <button class="key ok" onclick={move |_: MouseEvent| close.with(false)}><span class="big">{key_label(d.n)}</span><span>{if d.n == 25 { tv("fb.marks", &[("n", &key_label(25)), ("m", &d.m)]) } else { tv("fb.toNumber", &[("m", &d.m)]) }}</span></button>
                <button class="key alt" onclick={move |_: MouseEvent| close.with(true)}><span class="big">{letter}</span><span>{tv("fb.toBed", &[("bed", &bed)])}</span></button>
            </div>
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}</div>
        </> }
    })
}
fn crick_label(d: &Dart) -> String {
    let l = match d.m { 3 => "T", 2 => "D", _ => "" };
    match (d.n, d.m) {
        (0, _) => "–".into(),
        _ if d.house => format!("{}→H", crick_label(&Dart { house: false, ..*d })),
        (25, 2) => if d.bed == Some(true) { "RB→D" } else { "RB" }.into(),
        (25, _) => "B".into(),
        (n, _) => format!("{l}{n}{}", if d.bed == Some(true) { format!("→{l}") } else { String::new() }),
    }
}

fn cricket_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, cricket::compute);
    let (manual, mult, asking) = (c.sig(Vec::<Dart>::new()), c.sig(1), c.sig(false));
    let full = m.s().mode == Mode::Fullboard;
    let bull = move |v: i64| {
        if !m.closed() && !m.finished() && !m.locked.get() {
            haptic(12);
            m.lock(120, move || m.push(act("bull", v)));
        }
    };
    let submit = move |l: Vec<Dart>| m.push(act("darts", darts_j(&l)));
    let cam: Cam = use_camera(c, CamRules {
        visits: Rc::new(move || m.visits()),
        skip: Rc::new(move || m.closed() || m.finished()),
        bull: Rc::new(move || m.s().bulloff.is_some()),
        on_bull: Rc::new(bull),
        done: Rc::new(move |l| l.len() >= 3 || m.s().preview(l).leg_over),
        submit: Rc::new(submit),
        ask: full.then(|| Rc::new(move |rest: Vec<Dart>, d: Dart| Box::pin(async move {
            // the camera saw the dart: without an answer it counts for the number
            Some(count_as(m.s(), rest, d).await.unwrap_or(d))
        }) as std::pin::Pin<Box<dyn Future<Output = Option<Dart>>>>) as super::camera::AskDart),
    });
    let pending = with!(cam; move || if cam.on() { cam.darts() } else { manual.get() });
    m.online(c, pending.clone());
    m.bots(c, cricket::bot_action);
    let clear = move || {
        manual.set(vec![]);
        mult.set(1);
    };
    m.on_visit(c, clear);
    let input = c.sig(state::setting("cricketInput"));
    c.after(move || {
        let now = state::setting("cricketInput");
        if input.get() != now {
            input.put(now);
            clear();
        }
    });
    // fixed: the Bull / Red Bull keys ignore the Single/Double/Triple selector
    let add = move |n: i32, fixed: i32| {
        if m.closed() || m.locked.get() || asking.get() || manual.with(Vec::len) >= 3 {
            return;
        }
        haptic(8);
        let mut x = d(n, if fixed > 0 { fixed } else if n == 0 { 1 } else { mult.get() });
        if fixed == 0 {
            mult.set(1);
        }
        spawn(async move {
            if full {
                asking.set(true);
                let r = count_as(m.s(), manual.get(), x).await;
                asking.set(false);
                let Some(r) = r else { return };
                x = r;
            }
            manual.upd(|l| l.push(x));
            let l = manual.get();
            let over = m.s().preview(&l).leg_over;
            if over || l.len() == 3 {
                m.lock(if over { 600 } else { 350 }, move || submit(l));
            }
        });
    };
    // "board" input: tap the marks straight onto the scoreboard, without turns
    let tap = move |side: usize, x: i32| {
        let s = m.s();
        if s.bulloff.is_some() || s.finished {
            return;
        }
        // Akyaka: only the next target in order counts; say so instead of ignoring the tap silently
        if let Some(nx) = s.next_target(side).filter(|nx| s.seq() && x != *nx) {
            haptic(60);
            return snack(tv("game.akyakaNext", &[("n", &key_label(nx))]));
        }
        haptic(8);
        let k = if x == 25 { mult.get().min(2) } else { mult.get() };
        mult.set(1);
        let n: J = if x <= 25 { x.into() } else { cricket::target_name(x).into() };
        m.push(act("tap", jo! { "s": side, "n": n, "m": k, "p": s.sides[side][0] }));
    };
    move || {
        let (a, s) = m.both();
        let cf = &a["config"];
        let players = &cf["players"];
        let (side, cur, pl, darts, teams) = (s.side, s.current, &players[s.current], pending(), is_team_game(cf));
        let bot = m.closed();
        let v = if darts.is_empty() { s.clone() } else { Rc::new(s.preview(&darts)) };
        let bo = s.bulloff.as_ref();
        // tapping the board has no turns, so it is offered only without bots
        let can_board = !full && !players.a().iter().any(|p| p["bot"].yes()) && a["online"].no();
        let board = can_board && state::setting("cricketInput").s() == "board" && !cam.on();
        let closed_by = |i: usize, x: i32| v.mark_of(i, x) >= 3;
        let row_dead = |x: i32| v.has(0, x) && (0..s.n).all(|i| closed_by(i, x));
        // keys: dim what the thrower no longer needs (Akyaka: their own closed targets)
        let dead = |x: i32| if s.seq() { closed_by(side, x) } else { row_dead(x) };
        let mirror = board && s.n == 2;
        let cols: AttrValue = if mirror { "grid-template-columns:minmax(0,1fr) var(--numcol) minmax(0,1fr)".into() } else { format!("grid-template-columns:var(--numcol) repeat({}, minmax(0,1fr))", s.n).into() };
        let targets = &s.targets;
        let nums: Vec<i32> = if full { (1..=20).collect() } else {
            let mut l: Vec<i32> = targets.iter().copied().filter(|x| *x <= 20).collect();
            l.sort_by_key(|x| if targets.len() <= 7 { -x } else { *x });
            l
        };
        let has_bull = targets.contains(&25) || targets.contains(&cricket::HOUSE);
        let show_pts = s.seq() || s.scoring != "none";
        let rounds = cf["rounds"].i();
        let round = s.rounds_done() as i64 + 1;
        let round = if rounds > 0 { round.min(rounds) } else { round };
        // the Enter key fills the rest of the last row
        let pad_cols = if nums.len() > 6 { 5 } else { 4 };
        let before = nums.len() + if has_bull { 3 } else { 1 };
        let mut go_span = pad_cols - before % pad_cols;
        let alt_wide = go_span == 1;
        if alt_wide {
            go_span = pad_cols - (before + 1) % pad_cols;
        }
        let mut sub = format!("{} {}", t("game.leg"), s.leg);
        if cf["legsToWin"].i() > 1 {
            sub += &format!(" · {} {}", t("setup.firstTo"), cf["legsToWin"].i());
        }
        if bo.is_none() && !board {
            sub += &format!(" · {}", tv("game.throwing", &[("name", &pl["name"].text())]));
        }
        let corner = html! {
            <div class={if bo.is_some() { "cell corner bo" } else { "cell corner" }}>
                if board { {icon("touch_app")}<span>{t("game.freeTap")}</span> }
                else if bo.is_some() { {icon("adjust")}<span>{t("game.bulloff")}</span> }
                else { <span>{t("game.round")}</span><b>{round}</b>if rounds > 0 { <span>{"/ "}{rounds}</span> } }
            </div>
        };
        let closed_n = |i: usize| targets.iter().filter(|x| closed_by(i, **x)).count();
        let head = |i: usize| {
            let on = i == side && !board;
            let first = &players[s.sides[i][0]];
            html! {
                <div class={if on { "cell head activecol" } else { "cell head" }}>if on && !s.finished { <span class="turn-dot"></span> }
                    if teams {
                        <span class="nm tm-name">{side_name(cf, i)}</span>
                        <div class={if board { "tm-list free" } else { "tm-list" }}>{ for s.sides[i].iter().enumerate().map(|(k, pi)| {
                            let (p, now) = (&players[*pi], on && *pi == cur && !s.finished);
                            html! { <div class={if now { "tm-row on" } else { "tm-row" }}><span class="tm-no">{k + 1}</span>{avatar_x(p, "", now && p["bot"].yes(), !now)}<span class="ellipsis">{p["name"].text()}</span></div> }
                        }) }</div>
                    } else {
                        {avatar_x(first, "", i == side && first["bot"].yes(), !on)}
                        <span class="nm">{side_name(cf, i)}</span>
                        if on && !s.finished { <span class="thrower">{icon_s("sports_score", 14)}<span class="ellipsis">{pl["name"].text()}</span></span> }
                    }
                    if let Some(bo) = bo { <span class="pts bo">{bull_thrown(bo, i)}</span> }
                    else if show_pts { <span class="pts">{if s.seq() { format!("{}/{}", closed_n(i), targets.len()) } else { v.points[i].to_string() }}</span> }
                    <span class="legs-won" title={t("stats.legsWon")}>{t("game.legsWon")}{" "}<b>{s.legs_won[i]}</b></span>
                </div>
            }
        };
        let row = |x: i32| {
            let num = html! { <div class={format!("cell num{}{}", if x >= 25 { " txt" } else { "" }, if s.seq() && v.next_target(side) == Some(x) { " next" } else { "" })}>{key_label(x)}</div> };
            let cell = |i: usize| {
                let class = format!("cell{}{}{}", if i == side && !board { " activecol" } else { "" }, if closed_by(i, x) { " closed" } else { "" }, if board && bo.is_none() { " tap" } else { "" });
                let onclick = board.then(|| Callback::from(move |_: MouseEvent| tap(i, x)));
                html! { <div {class} {onclick}>{mark(v.mark_of(i, x))}</div> }
            };
            html! {
                <div class={if row_dead(x) { "crow dead" } else { "crow" }} style={cols.clone()}>
                    if !mirror { {num.clone()} }
                    { for (0..s.n).map(|i| html! { <>if mirror && i == 1 { {num.clone()} }{cell(i)}</> }) }
                </div>
            }
        };
        let panel = if let Some(p) = m.net_panel() {
            p
        } else if bot {
            html! { <div class="entry" style="justify-content:center;gap:12px">{thinking(pl)}</div> }
        } else if bo.is_some() {
            html! { <>{bull_head(pl)}<div class="dartpad bulloff-pad">{bull_keys(bull)}</div>{cam.panel()}</> }
        } else if cam.on() {
            cam.panel()
        } else if board {
            html! { <>
                <div class="board-stats">
                    <div class="label-l">{tv("game.legStats", &[("n", &s.leg)])}</div>
                    { for (0..s.n).map(|i| html! {
                        <div class="bs-side">
                            <div class="bs-head"><span class="title-s ellipsis">{side_name(cf, i)}</span><span class="bs-legs">{t("game.legsWon")}{" "}<b>{s.legs_won[i]}</b></span></div>
                            <div class="bs-nums">
                                if show_pts && !s.seq() { <div><span>{t("stats.score")}</span><b>{v.points[i]}</b></div> }
                                <div><span>{t("stats.marks")}</span><b>{s.visits.iter().filter(|v| v.s == i).map(|v| v.marks).sum::<i64>()}</b></div>
                                <div><span>{t("game.closed")}</span><b>{closed_n(i)}{"/"}{targets.len()}</b></div>
                            </div>
                        </div>
                    }) }
                </div>
                <div class="board-taps"><span class="body-s muted">{t(if teams { "game.tapHintTeams" } else { "game.tapHintFree" })}</span></div>
                <div class="board-free">{mult_seg(mult)}</div>
            </> }
        } else {
            let bull_dead = if dead(if targets.contains(&25) { 25 } else { cricket::HOUSE }) { " closed" } else { "" };
            let send = move |_: MouseEvent| m.lock(10, move || {
                let mut l = manual.get();
                l.resize(3, MISS);
                submit(l);
            });
            html! { <>
                {dart_slots(darts.iter().map(|d| crick_label(d).into()).collect())}
                {mult_seg(mult)}
                <div class={format!("dartpad m{}{}", mult.get(), if pad_cols == 4 { " cols4" } else { "" })}>
                    { for nums.iter().map(|x| {
                        let x = *x;
                        html! { <button class={format!("n{}{}", if dead(x) { " closed" } else { "" }, if full && !v.has(0, x) { " bedonly" } else { "" })} onclick={move |_: MouseEvent| add(x, 0)}>{x}</button> }
                    }) }
                    if has_bull {
                        <button class={format!("b{bull_dead}")} onclick={move |_: MouseEvent| add(25, 1)}>{"Bull"}</button>
                        <button class={format!("b red{bull_dead}")} onclick={move |_: MouseEvent| add(25, 2)}>{t("game.redBull")}</button>
                    }
                    <button class="alt" style={alt_wide.then_some("grid-column:span 2")} onclick={move |_: MouseEvent| manual.upd(|l| { l.pop(); })} disabled={darts.is_empty()}>{icon("backspace")}</button>
                    <button class={if darts.is_empty() { "go miss" } else { "go" }} style={format!("grid-column:span {go_span}")} onclick={send}>
                        {icon(if darts.is_empty() { "block" } else { "keyboard_return" })}{" "}{t(if darts.is_empty() { "game.missTurn" } else { "game.enter" })}</button>
                </div>
            </> }
        };
        html! {
            <div class={if board { "game cricket-board-mode" } else { "game" }}>
                {game_top(&a, sub, Html::default(), Menu::Cricket { board: can_board }, m.back(!darts.is_empty(), with!(cam; move || if cam.on() { cam.take_back() } else { pop(manual) })))}
                <div class="game-body">
                    <div class={match targets.len() { 13.. => "cricket compact long", 9.. => "cricket compact", _ => "cricket" }}>
                        <div class="crow headrow" style={cols.clone()}>
                            if !mirror { {corner.clone()} }
                            { for (0..s.n).map(|i| html! { <>if mirror && i == 1 { {corner.clone()} }{head(i)}</> }) }
                        </div>
                        { for targets.iter().map(|x| row(*x)) }
                    </div>
                    <div class="input-panel">{panel}</div>
                </div>
            </div>
        }
    }
}

// ====================== training games: shared ======================
fn progress(players: &J, cur: usize, value: impl Fn(usize) -> f64, max: f64, right: impl Fn(usize) -> String) -> Html {
    html! { <div class="stack s">{ for players.a().iter().enumerate().map(|(i, p)| html! {
        <div class={if i == cur { "pcard active" } else { "pcard" }} style="padding:12px 16px" key={p["id"].text()}>
            <div class="pname">{avatar_x(p, "", false, i != cur)}<span class="title-m grow">{p["name"].text()}</span><span class="title-l num">{right(i)}</span></div>
            {wavy(&format!("wv{i}"), value(i), max)}
        </div>
    }) }</div> }
}
fn frame(a: &J, sub: String, side: Html, panel: Html, back: Back) -> Html {
    html! {
        <div class="game">
            {game_top(a, sub, Html::default(), Menu::Plain, back)}
            <div class="game-body"><div class="stack train-side">{side}</div><div class="input-panel">{panel}</div></div>
        </div>
    }
}
fn big_target(deco: &str, label: String, v: String, more: Html) -> Html {
    html! { <div class="big-target">{shape(deco, "deco", "")}<div class="label-l">{label}</div><div class="v">{v}</div>{more}</div> }
}
/// The camera of a training game: no bull-off and no questions
fn train_cam(c: Cx, m: Match<J>, done: impl Fn(&[Dart]) -> bool + 'static, submit: impl Fn(Vec<Dart>) + 'static) -> Cam {
    use_camera(c, CamRules {
        visits: Rc::new(move || m.visits()),
        skip: Rc::new(move || m.finished()),
        bull: Rc::new(|| false),
        on_bull: Rc::new(|_| {}),
        done: Rc::new(done),
        submit: Rc::new(submit),
        ask: None,
    })
}
/// Games where one tap is the whole visit: only the camera has single darts.
fn cam_back(m: Match<J>, cam: &Cam) -> Back {
    m.back(cam.on() && !cam.darts().is_empty(), with!(cam; move || cam.on() && cam.take_back()))
}
/// One tap ends the visit.
fn one_tap(m: Match<J>, good: bool, ms: u32, action: J) {
    if !m.locked.get() {
        haptic(if good { ms } else { 8 });
        m.lock(120, move || m.push(action));
    }
}
fn hit_keys(m: Match<J>) -> Html {
    html! { <>
        <div class="label-l muted" style="text-align:center">{t("game.hitsQ")}</div>
        <div class="keypad row1 cols4">{ for (0..4).map(|h| html! { <button class={if h > 0 { "key big ok" } else { "key big alt" }} onclick={move |_: MouseEvent| one_tap(m, h > 0, 20, act("hits", h))}>{h}</button> }) }</div>
    </> }
}
fn missed_key(m: Match<J>, darts: i64) -> Html {
    html! { <button class="key alt" onclick={move |_: MouseEvent| one_tap(m, false, 25, jo! { "ok": false, "darts": darts })}><span class="row">{icon("close")}{" "}{t("game.missed")}</span></button> }
}
fn on_double(l: &[Dart], target: i64) -> usize {
    l.iter().filter(|d| i64::from(d.n) == target && d.m == 2).count()
}
fn double_label(n: i64) -> String {
    if n == 25 { "Bull".into() } else { format!("D{n}") }
}
fn result_badges(s: &J) -> Html {
    html! { <div class="row wrap" style="gap:6px;margin-top:12px">{ for s["results"].a().iter().map(|r| html! { <span class={if r["ok"].yes() { "badge win" } else { "badge" }}>{r["target"].text()}</span> }) }</div> }
}
fn route_badges(route: &[Dart]) -> Html {
    html! { <div class="row" style="justify-content:center;gap:6px">{ for route.iter().map(|d| html! { <span class="badge" style="height:28px;font-size:14px;padding:0 12px">{d.label()}</span> }) }</div> }
}

// ====================== Around the Clock ======================
fn target_label(n: i64, mode: &str) -> String {
    match (n, mode) {
        (25, "double" | "treble") => "Bull".into(),
        (_, "double") => format!("D{n}"),
        (_, "treble") => format!("T{n}"),
        _ => n.to_string(),
    }
}
/// A hit is true (one step) or a number of steps.
fn step_of(h: &J) -> i64 {
    if let J::Bool(b) = h { i64::from(*b) } else { h.i() }
}
fn atc_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::atc::compute);
    let manual = c.sig(Vec::<J>::new());
    let at = move || {
        let s = m.s();
        s["pos"][s["current"].u()].i()
    };
    let steps = move |l: &[J]| at() + l.iter().map(step_of).sum::<i64>();
    let total = move || m.s()["targets"].len() as i64;
    // camera: compare each dart with the target it was thrown at
    let to_hits = move |l: &[Dart]| -> Vec<J> {
        let (a, s) = m.both();
        let (cf, mut pos) = (&a["config"], at());
        let any = cf["mode"].s() == "any";
        l.iter().map(|d| {
            let g = s["targets"][pos as usize].i() as i32;
            let bed = if cf["mode"].s() == "treble" && g != 25 { 3 } else { 2 };
            if g == 0 || d.n != g || !(any || d.m == bed) {
                return false.into();
            }
            let st = if cf["skip"].yes() && any && g != 25 { d.m } else { 1 };
            pos += i64::from(st);
            if cf["skip"].yes() { st.into() } else { true.into() }
        }).collect()
    };
    let cam = train_cam(c, m, move |l| l.len() >= 3 || steps(&to_hits(l)) >= total(), move |l| m.push(act("hits", to_hits(&l))));
    m.on_visit(c, move || manual.set(vec![]));
    let add = move |hit: J| {
        if m.locked.get() || manual.with(Vec::len) >= 3 {
            return;
        }
        haptic(if hit.yes() { 20 } else { 8 });
        manual.upd(|l| l.push(hit));
        let l = manual.get();
        if steps(&l) >= total() || l.len() == 3 {
            m.lock(400, move || m.push(act("hits", l)));
        }
    };
    move || {
        let (a, s) = m.both();
        let (cf, cur) = (&a["config"], s["current"].u());
        let mode = cf["mode"].s();
        let hits = if cam.on() { to_hits(&cam.darts()) } else { manual.get() };
        let skip = cf["skip"].yes() && mode == "any"; // double = 2 targets, treble = 3
        let max = total();
        let pos = steps(&hits).min(max);
        let target = |p: i64| s["targets"][p.min(max - 1) as usize].i();
        let tgt = target(pos);
        let (thrown, hit) = (s["darts"][cur].n(), s["hits"][cur].n());
        let side = html! { <>
            {big_target("sunny", format!("{} · {}", cf["players"][cur]["name"].text(), t("game.target")), target_label(tgt, mode), Html::default())}
            if cf["players"].len() > 1 { {progress(&cf["players"], cur, |i| s["pos"][i].n(), max as f64, |i| target_label(target(s["pos"][i].i()), mode))} }
            else { <div class="card">{wavy("wv0", pos as f64, max as f64)}<div class="row between body-m muted" style="margin-top:8px"><span>{pos}{"/"}{max}</span><span>{t("stats.hitPct")}{": "}{if thrown > 0.0 { (hit / thrown * 100.0).round() } else { 0.0 }}{"%"}</span></div></div> }
        </> };
        let label = |h: &J| if skip && h.yes() { Html::from(["", "S", "D", "T"][step_of(h).clamp(0, 3) as usize]) } else { icon(if h.yes() { "check" } else { "close" }) };
        let panel = if cam.on() { cam.panel() } else { html! { <>
            {dart_slots(hits.iter().map(label).collect())}
            <div class="hit-row">
                <button class="key big" onclick={move |_: MouseEvent| add(false.into())}><span class="row">{icon("close")}{" "}{t("game.miss")}</span></button>
                if skip {
                    { for [(1, "game.single"), (2, "game.double"), (3, "game.treble")].map(|(k, l)| html! {
                        <button class={format!("key ok big step{k}")} disabled={k > 1 && tgt == 25} onclick={move |_: MouseEvent| add(k.into())}>{t(l)}<small>{"+"}{k}</small></button> }) }
                } else { <button class="key ok big" onclick={move |_: MouseEvent| add(true.into())}><span class="row">{icon("check")}{" "}{t("game.hit")}</span></button> }
            </div>
            <button class="key alt slim" aria-label={t("game.delete")} onclick={move |_: MouseEvent| { pop(manual); }} disabled={hits.is_empty() || m.locked.get()}>{icon("backspace")}</button>
        </> } };
        frame(&a, tv("game.dartsN", &[("n", &(thrown + hits.len() as f64))]), side, panel, m.back(!hits.is_empty(), with!(cam; move || if cam.on() { cam.take_back() } else { pop(manual) })))
    }
}

// ====================== Bob's 27 ======================
fn bobs_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::bobs::compute);
    let target = move || {
        let s = m.s();
        s["targets"][s["round"][s["current"].u()].u()].num().unwrap_or(25.0) as i64
    };
    let cam = train_cam(c, m, |l| l.len() >= 3, move |l| m.push(act("hits", on_double(&l, target()))));
    move || {
        let (a, s) = m.both();
        let (players, cur, tgt) = (&a["config"]["players"], s["current"].u(), target());
        let side = html! { <>
            {big_target("flower", format!("{} · {} {}", players[cur]["name"].text(), t("stats.score"), s["score"][cur].i()), double_label(tgt), html! { <div class="body-m">{"±"}{if tgt == 25 { 50 } else { tgt * 2 }}</div> })}
            {progress(players, cur, |i| s["round"][i].n(), 21.0, |i| format!("{}{}", if s["out"][i].yes() { "✕ " } else { "" }, s["score"][i].i()))}
        </> };
        frame(&a, format!("{} {}/21", t("game.round"), (s["round"][cur].i() + 1).min(21)), side, if cam.on() { cam.panel() } else { hit_keys(m) }, cam_back(m, &cam))
    }
}

// ====================== Checkout practice ======================
fn checkout_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::checkout::compute);
    let target = move || {
        let s = m.s();
        s["seq"][s["idx"].u().min(s["seq"].len().saturating_sub(1))].i()
    };
    let rules = nd_core::darts::Rules { inn: Rule::Straight, out: Rule::Double };
    let cam = train_cam(c, m, move |l| {
        let e = evaluate(target(), l, rules, false);
        l.len() >= 3 || e.bust || e.checkout
    }, move |l| {
        let e = evaluate(target(), &l, rules, false);
        m.push(jo! { "ok": e.checkout, "darts": if e.checkout { e.used } else { 3 } });
    });
    move || {
        let (a, s) = m.both();
        let (tgt, idx, n) = (target(), s["idx"].i(), s["seq"].len() as i64);
        let route = checkout_route(tgt, 3, Rule::Double).unwrap_or_default();
        let hits = s["results"].a().iter().filter(|r| r["ok"].yes()).count();
        let side = html! { <>
            {big_target("burst", t("game.checkoutThis").into(), tgt.to_string(), route_badges(&route))}
            <div class="card">{wavy("wv0", idx as f64, n as f64)}{result_badges(&s)}</div>
        </> };
        let panel = if cam.on() { cam.panel() } else { html! { <>
            <div class="label-l muted" style="text-align:center">{t("game.finishedWith")}</div>
            <div class="keypad row1">{ for (1..=3).map(|k| html! {
                <button class="key ok" onclick={move |_: MouseEvent| one_tap(m, true, 25, jo! { "ok": true, "darts": k })} disabled={route.len() > k}>{k}{" "}<span class="label-l" style="margin-left:4px">{t("stats.dartsShort")}</span></button> }) }</div>
            {missed_key(m, 3)}
        </> } };
        frame(&a, format!("{}/{n} · ✓ {hits}", (idx + 1).min(n)), side, panel, cam_back(m, &cam))
    }
}

// ====================== 121 Checkout ======================
fn c121_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::c121::compute);
    move || {
        let (a, s) = m.both();
        let (tgt, done, rounds) = (s["target"].i(), s["results"].len() as i64, a["config"]["rounds"].i());
        let route = if tgt <= 170 { checkout_route(tgt, 3, Rule::Double).unwrap_or_default() } else { vec![] };
        let side = html! { <>
            {big_target("burst", t("game.nineDarts").into(), tgt.to_string(), route_badges(&route))}
            <div class="card">{wavy("wv0", done as f64, rounds as f64)}{result_badges(&s)}</div>
        </> };
        let panel = html! { <>
            <div class="label-l muted" style="text-align:center">{t("game.finishedVisit")}</div>
            <div class="keypad row1">{ for (1..=3).map(|v| html! {
                <button class="key ok" onclick={move |_: MouseEvent| one_tap(m, true, 25, jo! { "ok": true, "darts": v * 3 })}>{tv("game.visitN", &[("n", &v)])}</button> }) }</div>
            {missed_key(m, 9)}
        </> };
        frame(&a, format!("{}/{rounds} · {} {}", (done + 1).min(rounds), t("stats.best"), s["best"].or_no("–").text()), side, panel, m.back(false, || false))
    }
}

// ====================== Doubles training ======================
fn doubles_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::doubles::compute);
    let target = move || {
        let s = m.s();
        s["targets"][s["round"][s["current"].u()].u().min(20)].i()
    };
    let cam = train_cam(c, m, |l| l.len() >= 3, move |l| m.push(act("hits", on_double(&l, target()))));
    move || {
        let (a, s) = m.both();
        let (players, cur) = (&a["config"]["players"], s["current"].u());
        let side = html! { <>
            {big_target("clover", format!("{} · {} {}", players[cur]["name"].text(), t("stats.hits"), s["hits"][cur].i()), double_label(target()), Html::default())}
            {progress(players, cur, |i| s["round"][i].n(), 21.0, |i| s["hits"][i].text())}
        </> };
        frame(&a, format!("{}/21", (s["round"][cur].i() + 1).min(21)), side, if cam.on() { cam.panel() } else { hit_keys(m) }, cam_back(m, &cam))
    }
}

// ====================== Shanghai ======================
fn shanghai_game(c: Cx) -> impl Fn() -> Html + 'static {
    let m = Match::new(c, tr::shanghai::compute);
    let manual = c.sig(Vec::<i32>::new());
    let target = move || {
        let s = m.s();
        (s["round"][s["current"].u()].i() + 1).min(s["rounds"].i()) as i32
    };
    let to_m = move |l: &[Dart]| -> Vec<i32> { l.iter().map(|d| if d.n == target() { d.m } else { 0 }).collect() };
    let send = move |l: Vec<i32>| m.push(act("darts", l.iter().map(|k| jo! { "m": *k }).collect::<J>()));
    let cam = train_cam(c, m, |l| l.len() >= 3, move |l| send(to_m(&l)));
    m.on_visit(c, move || manual.set(vec![]));
    let add = move |k: i32| {
        if m.locked.get() || manual.with(Vec::len) >= 3 {
            return;
        }
        haptic(if k > 0 { 15 } else { 8 });
        manual.upd(|l| l.push(k));
        let l = manual.get();
        if l.len() == 3 {
            m.lock(400, move || send(l));
        }
    };
    move || {
        let (a, s) = m.both();
        let (players, cur, tgt) = (&a["config"]["players"], s["current"].u(), target());
        let ms = if cam.on() { to_m(&cam.darts()) } else { manual.get() };
        let live: i32 = ms.iter().map(|k| k * tgt).sum();
        let side = html! { <>
            {big_target("sunny", format!("{} · {} {}", players[cur]["name"].text(), t("stats.score"), s["score"][cur].i() + i64::from(live)), tgt.to_string(), html! { <div class="body-m">{t("game.shanghaiHint")}</div> })}
            {progress(players, cur, |i| s["round"][i].n(), s["rounds"].n(), |i| s["score"][i].text())}
        </> };
        let label = |k: &i32| Html::from(match k { 0 => "–".to_string(), 3 => format!("T{tgt}"), 2 => format!("D{tgt}"), _ => format!("S{tgt}") });
        let panel = if cam.on() { cam.panel() } else { html! { <>
            {dart_slots(ms.iter().map(label).collect())}
            <div class="keypad row1 cols4">
                <button class="key alt" onclick={move |_: MouseEvent| add(0)}>{t("game.miss")}</button>
                <button class="key" onclick={move |_: MouseEvent| add(1)}>{"S"}{tgt}</button>
                <button class="key" style="background:var(--secondary-container);color:var(--on-secondary-container)" onclick={move |_: MouseEvent| add(2)}>{"D"}{tgt}</button>
                <button class="key" style="background:var(--tertiary-container);color:var(--on-tertiary-container)" onclick={move |_: MouseEvent| add(3)}>{"T"}{tgt}</button>
            </div>
            <button class="key alt slim" onclick={move |_: MouseEvent| manual.upd(|l| { l.pop(); })} disabled={ms.is_empty()}>{icon("backspace")}</button>
        </> } };
        frame(&a, format!("{} {tgt}/{}", t("game.round"), s["rounds"].i()), side, panel, m.back(!ms.is_empty(), with!(cam; move || if cam.on() { cam.take_back() } else { pop(manual) })))
    }
}
