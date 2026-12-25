//! Online play: finding an opponent and keeping both devices on the same score.
//! The server only keeps the list of visits; each device works the match out itself (nd_core::rules). A visit is shown at once,
//! is sent until the server has it, and the other device is told over the live channel (or notices within seconds by itself).
//! (js/online/sync.js)
use crate::cloud::{self, db, remove_channel, rpc, Res};
use crate::ui::spawn;
use crate::view::*;
use crate::{js, play};
use nd_core::{game::State, jo, json::J, remote, rules, state};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::JsValue;

thread_local! {
    /// My match that waits for a player: { id, game, cam, who }
    static HOSTING: RefCell<J> = const { RefCell::new(J::Null) };
    /// Friends who asked me: { id, game, cam, player }
    static INVITES: RefCell<Vec<J>> = const { RefCell::new(vec![]) };
    static LINE: RefCell<Option<Rc<Line>>> = const { RefCell::new(None) };
    /// Refused or already answered
    static SEEN: RefCell<Vec<J>> = const { RefCell::new(vec![]) };
    /// Something of the above changed
    pub static NET: Topic = Topic::default();
    /// { type: 'visit' | 'undo' | 'dropped' | 'over' | 'declined' | 'closed', ... }
    pub static NEWS: Wire<News> = Wire::default();
}
pub enum News {
    Visit(Box<State>),
    Undo,
    Dropped,
    Declined,
    Closed,
    Over { win: bool, saved: bool },
}
pub fn hosting() -> J {
    HOSTING.with_borrow(J::clone)
}
pub fn invites() -> Vec<J> {
    INVITES.with_borrow(Vec::clone)
}
pub fn line() -> Option<Rc<Line>> {
    LINE.with_borrow(Option::clone)
}
fn active() -> J {
    state::get()["active"].clone()
}
fn set_hosting(h: J) {
    HOSTING.replace(h);
    tell(&NET);
}
fn drop_invite(id: &J) {
    INVITES.with_borrow_mut(|l| l.retain(|i| i["id"] != *id));
    tell(&NET);
}
fn invited(id: &J) -> bool {
    INVITES.with_borrow(|l| l.iter().any(|i| i["id"] == *id))
}
fn seen(id: &J) {
    SEEN.with_borrow_mut(|l| l.push(id.clone()));
}

const PROF: &str = "id,username,display_name,avatar_url,country,stats";
pub fn profile_player(p: &J) -> J {
    let name: String = p["display_name"].or_no(p["username"].or_no("?")).text().chars().take(24).collect();
    let photo = remote::safe_photo(&p["avatar_url"], cloud::server()).map_or(J::Null, J::from);
    state::friend_player(&jo! { "id": &p["id"], "name": name, "photo": photo, "country": p["country"].or_no(()) }).with("kind", "online")
}

// ---------- lobby ----------
pub async fn lobby() -> Res<Vec<J>> {
    let rows = rpc("online_lobby", J::Null).await?;
    let one = |r: &J| {
        let game = rules::clean_game(&r["game"]);
        let player = profile_player(&jo! { "id": &r["host"], "display_name": &r["name"], "avatar_url": &r["photo"], "country": &r["country"] });
        game.yes().then(|| jo! { "id": &r["id"], "game": game, "cam": r["cam"].yes(), "stats": r["stats"].or_no(J::obj()), "player": player })
    };
    Ok(rows.a().iter().filter_map(one).collect())
}
/// who: null = everybody can join, otherwise the id of a friend or of the last opponent
pub async fn host(game: &J, camera: bool, who: J) -> Res<()> {
    let id = rpc("online_create", jo! { "game": game, "cam": camera, "who": &who }).await?;
    set_hosting(jo! { "id": id, "game": game, "cam": camera, "who": who });
    Ok(())
}
fn leave(id: J) {
    cloud::quietly(rpc("online_leave", jo! { "match": id }));
}
pub fn cancel_host() {
    let h = hosting();
    set_hosting(J::Null);
    if h.yes() {
        leave(h["id"].clone());
    }
}
/// false: somebody else was faster or the player is gone
pub async fn join(id: &J) -> Res<bool> {
    if rpc("online_join", jo! { "match": id }).await?.no() {
        return Ok(false);
    }
    HOSTING.replace(J::Null);
    drop_invite(id);
    open(id).await?;
    Ok(true)
}
pub fn refuse(id: &J) {
    seen(id);
    drop_invite(id);
    leave(id.clone());
}
/// A running match of mine that this device does not show (other phone, cleared app)
pub async fn running() -> Res<J> {
    if cloud::uid().is_none() || active()["online"].yes() {
        return Ok(J::Null);
    }
    let since = js::iso(js::now() - 6.0 * 36e5);
    let q = db("online_matches").await?.c("select", &["id,host,guest,started_at".into()]).eq("status", "playing").c("gt", &["started_at".into(), since.into()]);
    let l = q.c("order", &["started_at".into(), js::from_j(&jo! { "ascending": false })]).c("limit", &[1.into()]).run().await?;
    Ok(l[0]["id"].clone())
}
async fn profile(id: &J) -> Res<J> {
    db("profiles").await?.c("select", &[PROF.into()]).eq("id", id.s()).c("maybeSingle", &[]).run().await
}
async fn get_log(id: &J, from: usize) -> Res<Vec<J>> {
    let q = db("online_log").await?.c("select", &["n,who,act".into()]).eq("match_id", id.s()).c("gte", &["n".into(), (from as f64).into()]);
    Ok(q.c("order", &["n".into()]).run().await?.a().to_vec())
}
fn to_log(rows: &[J], host: &J) -> Vec<J> {
    rows.iter().map(|r| jo! { "b": if r["who"] == *host { 0 } else { 1 }, "a": &r["act"] }).collect()
}
/// Start the match on this device.
pub async fn open(id: &J) -> Res<()> {
    thread_local!(static OPENING: RefCell<J> = const { RefCell::new(J::Null) });
    if OPENING.with_borrow(|o| o == id) || active()["online"]["id"] == *id {
        return Ok(());
    }
    OPENING.replace(id.clone());
    let r = open_now(id).await;
    OPENING.replace(J::Null);
    r
}
async fn open_now(id: &J) -> Res<()> {
    let m = db("online_matches").await?.c("select", &["*".into()]).eq("id", id.s()).c("maybeSingle", &[]).run().await?;
    let (game, me) = (rules::clean_game(&m["game"]), J::from(cloud::uid()));
    if m["status"].s() != "playing" || game.no() || me.no() {
        return Ok(());
    }
    let host = m["host"] == me;
    let opp = if host { &m["guest"] } else { &m["host"] };
    let p = profile(opp).await?;
    if p.no() {
        return Ok(());
    }
    let slim = |x: J| {
        let mut o = jo! { "id": &x["id"], "name": &x["name"], "hue": &x["hue"], "shape": &x["shape"], "kind": &x["kind"] };
        o.set_if("country", x["country"].clone());
        if is_url(&x["photo"]) {
            o.set("photo", &x["photo"]);
        }
        o
    };
    let (mine, his) = (slim(state::me_player(&state::get())), slim(profile_player(&p)));
    let players = J::from(if host { [mine, his] } else { [his, mine] });
    let log = to_log(&get_log(id, 0).await?, &m["host"]);
    let config = rules::config_of(&game, &players, m["first"].i());
    let kind = game["t"].s();
    if hosting()["id"] == *id {
        HOSTING.replace(J::Null);
    }
    let Some(f) = rules::fold(kind, &config, &entries(&log)) else { return Ok(()) };
    let online = jo! { "id": id, "me": if host { 0 } else { 1 }, "opp": opp, "host": &m["host"], "game": &game, "cam": m["cam"].yes(), "log": log, "out": J::arr() };
    let started = Some(js::time_of(&m["started_at"])).filter(|t| t.is_finite()).unwrap_or_else(js::now);
    play::begin(kind, config, Some(jo! { "online": online, "actions": f.actions, "started": started }));
    follow();
    tell(&NET);
    Ok(())
}
pub fn is_url(u: &J) -> bool {
    u.s().starts_with("https:") || u.s().starts_with("http:")
}

// ---------- the running match ----------
fn entries(log: &[J]) -> Vec<(i64, J)> {
    log.iter().map(|r| (r["b"].i(), r["a"].clone())).collect()
}
fn worked_out(a: &J, log: &J, out: &J) -> Option<rules::Fold> {
    let mut l = entries(log.a());
    l.extend(out.a().iter().map(|x| (a["online"]["me"].i(), x.clone())));
    rules::fold(a["type"].s(), &a["config"], &l)
}
fn patch(log: J, out: J) -> Option<rules::Fold> {
    let v = worked_out(&active(), &log, &out)?;
    let actions = v.actions.clone();
    state::update(|s| {
        let a = s.at("active");
        a.at("online").set("log", log).set("out", out);
        a.set("actions", actions);
    });
    Some(v)
}
fn now_of(a: &J) -> Option<rules::Fold> {
    worked_out(a, &a["online"]["log"], &a["online"]["out"])
}
/// A visit of mine. Returns the new state.
pub fn push_mine(action: J) -> Option<State> {
    let a = active();
    if action["undo"].no() && now_of(&a)?.state.current() != a["online"]["me"].u() {
        return None;
    }
    let mut out = a["online"]["out"].clone();
    out.push(action);
    let v = patch(a["online"]["log"].clone(), out)?;
    if let Some(l) = line() {
        flush(&l);
        l.live(&[]);
    }
    Some(v.state)
}
/// My last visit can be taken back until the opponent has thrown.
pub fn can_undo(a: &J) -> bool {
    now_of(a).is_some_and(|v| !v.state.finished() && v.by.last() == Some(&a["online"]["me"].i()))
}
pub fn undo_mine() -> bool {
    can_undo(&active()) && {
        push_mine(jo! { "undo": 1 });
        true
    }
}
/// Give up. The other player wins.
pub fn give_up() {
    let id = active()["online"]["id"].clone();
    play::abandon();
    if id.no() {
        return;
    }
    spawn(async move {
        for _ in 0..4 {
            if rpc("online_leave", jo! { "match": &id }).await.is_ok() {
                break;
            }
            sleep(1500).await;
        }
        if line().is_some_and(|l| l.id == id) {
            stop();
        }
    });
}
pub async fn block(who: &J, on: bool) -> Res<()> {
    rpc("online_block", jo! { "who": who, "block": on }).await.map(drop)
}
pub async fn blocked() -> Res<Vec<J>> {
    let q = db("online_blocks").await?.c("select", &["blocked".into()]).c("order", &["created_at".into(), js::from_j(&jo! { "ascending": false })]);
    let l = q.c("limit", &[100.into()]).run().await?;
    if l.is_empty() {
        return Ok(vec![]);
    }
    let ids: J = l.a().iter().map(|b| b["blocked"].clone()).collect();
    let p = db("profiles").await?.c("select", &[PROF.into()]).c("in", &["id".into(), js::from_j(&ids)]).run().await?;
    Ok(p.a().iter().map(profile_player).collect())
}
/// The opponent has been away for long: ask the server for the win.
pub async fn claim() -> Res<()> {
    let id = active()["online"]["id"].clone();
    if id.yes() && rpc("online_claim", jo! { "match": id }).await?.yes() {
        if let Some(l) = line() {
            check(l).await;
        }
    }
    Ok(())
}

type Signal = Rc<dyn Fn(&J)>;
pub struct Line {
    pub id: J,
    pub me: usize,
    /// seconds since the opponent's device was last heard
    pub away: Cell<f64>,
    pub ok: Cell<bool>,
    /// the darts of the opponent's visit so far
    pub darts: RefCell<Vec<J>>,
    /// for video.rs: { up }, { end } or what the other side says
    pub signal: RefCell<Option<Signal>>,
    pub ready: Cell<bool>,
    ch: RefCell<Option<JsValue>>,
    dead: Cell<bool>,
    retry: Cell<i32>,
    busy: Cell<bool>,
    again: Cell<bool>,
    pinged: Cell<f64>,
    told: RefCell<String>,
    ends: RefCell<Vec<Box<dyn FnOnce()>>>,
}
impl Line {
    /// Tell the other device something.
    pub fn cast(&self, event: &str, mut payload: J) {
        let (true, Some(ch)) = (self.ready.get(), &*self.ch.borrow()) else { return };
        payload.set("b", self.me);
        let p = js::call(ch, "send", &[js::from_j(&jo! { "type": "broadcast", "event": event, "payload": payload })]);
        spawn(async { drop(js::wait(p).await) });
    }
    /// My darts so far, for the other screen
    pub fn live(&self, darts: &[J]) {
        let d: J = darts.iter().map(|d| jo! { "n": &d["n"], "m": &d["m"] }).collect();
        let k = d.to_string();
        if *self.told.borrow() != k {
            self.told.replace(k);
            self.cast("live", jo! { "d": d });
        }
    }
    fn mine(&self) -> bool {
        !self.dead.get() && active()["online"]["id"] == self.id
    }
    fn hears(&self, p: &J) -> bool {
        p["b"].int() == Some(1 - self.me as i64)
    }
    fn video(&self, m: J) {
        let f = self.signal.borrow().clone();
        if let Some(f) = f {
            f(&m);
        }
    }
    fn set_ok(&self, ok: bool) {
        if self.ok.replace(ok) != ok {
            tell(&NET);
        }
    }
    fn close(&self) {
        self.cast("bye", J::obj());
        self.dead.set(true);
        self.ends.take().into_iter().for_each(|f| f());
        stop_later(self.retry.get());
        self.video(jo! { "end": true });
        let ch = self.ch.take();
        self.ready.set(false);
        later(400, move || remove_channel(ch));
    }
}
fn stop() {
    if let Some(l) = LINE.take() {
        l.close();
    }
    tell(&NET);
}
/// The match stopped before somebody won.
fn over(l: &Line, win: bool) {
    let a = active();
    l.dead.set(true);
    let saved = win && !a["actions"].is_empty();
    match worked_out(&a, &a["online"]["log"], &J::Null).filter(|_| saved) {
        Some(v) => play::finish(&v.state, Some(l.me), true),
        None => play::abandon(),
    }
    stop();
    say(&NEWS, &News::Over { win, saved });
    if !saved {
        play::go("#/online");
    }
}
fn end(l: &Line, st: &State) {
    if !st.finished() || !l.mine() {
        return;
    }
    l.dead.set(true);
    cloud::quietly(rpc("online_done", jo! { "match": &l.id }));
    play::finish(st, None, false);
    later(1500, stop); // the last visit is still told to the other side
}
/// New visits from the server
async fn pull(l: &Rc<Line>) -> Res<()> {
    if !l.mine() {
        return Ok(());
    }
    let from = active()["online"]["log"].len();
    let rows = get_log(&l.id, from).await?;
    let a = active();
    if !l.mine() || rows.is_empty() || a["online"]["log"].len() != from || rows[0]["n"].num() != Some(from as f64) {
        return Ok(());
    }
    let add = to_log(&rows, &a["online"]["host"]);
    let mine = add.iter().filter(|r| r["b"].u() == l.me).count();
    let mut out: J = a["online"]["out"].a().iter().skip(mine).cloned().collect(); // the server has these already
    let log: J = a["online"]["log"].a().iter().chain(&add).cloned().collect();
    // what I entered meanwhile may no longer count (the opponent took a visit back)
    let lost = |v: rules::Fold| v.used.iter().skip(log.len()).any(|u| !u);
    if !out.is_empty() && worked_out(&a, &log, &out).is_some_and(lost) {
        out = J::arr();
        say(&NEWS, &News::Dropped);
    }
    l.darts.borrow_mut().clear();
    let f = worked_out(&a, &log, &J::Null);
    patch(log, out);
    let Some(f) = f else { return Ok(()) };
    if let Some(last) = add.iter().rfind(|r| r["b"].u() != l.me) {
        say(&NEWS, &if last["a"]["undo"].yes() { News::Undo } else { News::Visit(Box::new(f.state.clone())) });
    }
    end(l, &f.state);
    Ok(())
}
/// Send what the server does not have yet.
fn flush(l: &Rc<Line>) {
    if l.busy.get() {
        return l.again.set(true);
    }
    l.busy.set(true);
    let l = l.clone();
    spawn(async move {
        match send(&l).await {
            Ok(()) if l.mine() => l.set_ok(true),
            Ok(()) => {}
            Err(_) => l.set_ok(false),
        }
        l.busy.set(false);
        if l.again.replace(false) {
            flush(&l);
        }
    });
}
async fn send(l: &Rc<Line>) -> Res<()> {
    while l.mine() {
        let o = active()["online"].clone();
        let act = &o["out"][0];
        if act.is_null() {
            break;
        }
        let n = rpc("online_push", jo! { "match": &l.id, "at": o["log"].len(), "act": act }).await?;
        if !l.mine() {
            break;
        }
        if n.num() == Some(o["log"].len() as f64 + 1.0) {
            l.cast("n", jo! { "n": n });
            let cur = active()["online"].clone();
            if cur["log"].len() != o["log"].len() {
                continue; // read back in the meantime
            }
            let mut log = cur["log"].clone();
            log.push(jo! { "b": l.me, "a": act });
            let v = patch(log, cur["out"].a().iter().skip(1).cloned().collect());
            if let Some(v) = v.filter(|_| cur["out"].len() < 2) {
                end(l, &v.state);
            }
        } else {
            let had = active()["online"]["log"].len();
            pull(l).await?;
            if l.mine() && active()["online"]["log"].len() == had {
                check(l.clone()).await;
                break;
            }
        }
    }
    Ok(())
}
/// Is everything in order? Also tells the server that I am here.
async fn check(l: Rc<Line>) {
    if !l.mine() {
        return;
    }
    l.pinged.set(js::now());
    let r = async {
        let p = rpc("online_ping", jo! { "match": &l.id }).await?;
        if !l.mine() {
            return Ok(());
        }
        let behind = || p["n"].n() > active()["online"]["log"].len() as f64;
        if behind() {
            pull(&l).await?;
        }
        if !l.mine() || behind() {
            return Ok(());
        }
        match p["status"].s() {
            _ if p.no() => over(&l, false),
            "ended" => over(&l, p["ended_by"] != J::from(cloud::uid())),
            "done" => over(&l, true), // the other side says it is over, but it is not
            _ => {
                let away = p["away"].num().or_else(|| p["away"].s().parse().ok()).unwrap_or(0.0);
                if l.away.replace(away) != away || !l.ok.get() {
                    l.ok.set(true);
                    tell(&NET);
                }
            }
        }
        Res::Ok(())
    };
    if r.await.is_err() {
        l.set_ok(false);
    }
}
/// The live channel of the match, joined again whenever it breaks
fn connect(l: Rc<Line>) {
    if l.dead.get() {
        return;
    }
    spawn(async move {
        let again = |l: &Rc<Line>, ms| {
            stop_later(l.retry.get());
            l.retry.set(later(ms, with!(l; move || connect(l))));
        };
        let Ok(c) = cloud::live_auth().await else { return again(&l, 4000) };
        if l.dead.get() {
            return;
        }
        let Ok(ch) = private_channel(&c, &format!("game:{}", l.id.s())) else { return again(&l, 4000) };
        l.ch.replace(Some(ch.clone()));
        let current = with!(l, ch; move || !l.dead.get() && l.ch.borrow().as_ref() == Some(&ch));
        for event in ["n", "live", "bye", "v"] {
            on_broadcast(&ch, event, with!(l, current; move |p| {
                if !current() || !l.hears(&p) {
                    return;
                }
                match event {
                    "n" => {
                        l.away.set(0.0);
                        spawn(with!(l; async move { drop(pull(&l).await) }));
                    }
                    "live" => {
                        l.darts.replace(rules::clean_darts(&p["d"]).map_or(vec![], |d| d.a().to_vec()));
                        tell(&NET);
                    }
                    "bye" => spawn(check(l.clone())),
                    _ => l.video(p),
                }
            }));
        }
        subscribe(&ch, with!(l; move |status| {
            if !current() {
                return;
            }
            if status == "SUBSCRIBED" {
                l.ready.set(true);
                spawn(with!(l; async move { drop(pull(&l).await) }));
                return l.video(jo! { "up": true });
            }
            l.ready.set(false);
            stop_later(l.retry.get());
            l.retry.set(later(3000, with!(l; move || {
                remove_channel(l.ch.take());
                connect(l);
            })));
        }));
    });
}
pub fn private_channel(c: &JsValue, name: &str) -> Result<JsValue, JsValue> {
    js::call(c, "channel", &[name.into(), js::from_j(&jo! { "config": jo! { "private": true, "broadcast": jo! { "self": false } } })])
}
pub fn on_broadcast(ch: &JsValue, event: &str, f: impl Fn(J) + 'static) {
    let f = js::func(move |p| f(js::to_j(&js::get(&p, "payload"))));
    let _ = js::call(ch, "on", &["broadcast".into(), js::from_j(&jo! { "event": event }), f]);
}
/// Changes of a table on the server
pub fn on_table(ch: &JsValue, table: &str, filter: &str, f: impl Fn(J) + 'static) {
    let f = js::func(move |p| f(js::to_j(&js::get(&p, "new"))));
    let _ = js::call(ch, "on", &["postgres_changes".into(), js::from_j(&jo! { "event": "*", "schema": "public", "table": table, "filter": filter }), f]);
}
pub fn subscribe(ch: &JsValue, f: impl Fn(String) + 'static) {
    let _ = js::call(ch, "subscribe", &[js::func(move |s| f(s.as_string().unwrap_or_default()))]);
}
/// Follow the online match of the saved data (after joining, and after the app was opened again).
pub fn follow() {
    let a = active();
    if a["online"].no() || cloud::uid().is_none() || line().is_some_and(|l| l.id == a["online"]["id"]) {
        return;
    }
    if line().is_some() {
        stop();
    }
    let l = Rc::new(Line {
        id: a["online"]["id"].clone(), me: a["online"]["me"].u().min(1), away: Cell::new(0.0), ok: Cell::new(true), darts: RefCell::default(), signal: RefCell::default(), ready: Cell::new(false), ch: RefCell::default(),
        dead: Cell::new(false), retry: Cell::new(0), busy: Cell::new(false), again: Cell::new(false), pinged: Cell::new(0.0), told: RefCell::default(), ends: RefCell::default(),
    });
    LINE.replace(Some(l.clone()));
    // reported every 10 s; more often while something is not in order
    let clock = every(2000, with!(l; move || {
        if !l.mine() {
            if !l.dead.get() { stop(); }
            return;
        }
        if js::hidden() { return; }
        let wait = if l.away.get() > 25.0 || !l.ok.get() || !l.ready.get() { 4000.0 } else { 10000.0 };
        if js::now() - l.pinged.get() > wait { spawn(check(l.clone())); }
        if !active()["online"]["out"].is_empty() { flush(&l); }
    }));
    let wake = with!(l; move |_| if !js::hidden() {
        spawn(check(l.clone()));
        flush(&l);
    });
    let (a, b) = (listen(&js::document(), "visibilitychange", wake.clone()), listen(&js::window(), "online", wake));
    l.ends.replace(vec![Box::new(move || stop_every(clock)), Box::new(a), Box::new(b)]);
    tell(&NET);
    connect(l.clone());
    spawn(check(l.clone()));
    flush(&l);
}

// ---------- waiting for a player, invitations ----------
async fn changed(r: J) -> Res<()> {
    let me = J::from(cloud::uid());
    if r["id"].no() || me.no() {
        return Ok(());
    }
    let id = &r["id"];
    if r["host"] == me && hosting()["id"] == *id {
        match r["status"].s() {
            "playing" => return open(id).await,
            q @ ("declined" | "ended") => {
                set_hosting(J::Null);
                say(&NEWS, &if q == "declined" { News::Declined } else { News::Closed });
            }
            _ => {}
        }
    }
    if r["target"] != me || r["host"] == me {
        return Ok(());
    }
    if r["status"].s() != "open" {
        if invited(id) {
            drop_invite(id);
        }
        return Ok(());
    }
    let game = rules::clean_game(&r["game"]);
    if SEEN.with_borrow(|l| l.contains(id)) || invited(id) || game.no() {
        return Ok(());
    }
    // both asked each other for the next match: one of the two requests is enough
    if hosting()["who"] == r["host"] {
        if me.s() < r["host"].s() {
            seen(id);
            join(id).await?;
        }
        return Ok(());
    }
    let p = profile(&r["host"]).await?;
    if p.yes() && !invited(id) {
        INVITES.with_borrow_mut(|l| l.push(jo! { "id": id, "game": game, "cam": r["cam"].yes(), "player": profile_player(&p) }));
        tell(&NET);
    }
    Ok(())
}
/// Ask the server, in case the live connection is down.
async fn look() -> Res<()> {
    let Some(me) = cloud::uid().filter(|_| !js::hidden()) else { return Ok(()) };
    let h = hosting();
    if h.yes() {
        let p = rpc("online_ping", jo! { "match": &h["id"] }).await?;
        if hosting().yes() {
            changed(jo! { "id": &h["id"], "host": &me, "status": if p.yes() { p["status"].clone() } else { "ended".into() } }).await?;
        }
    }
    if line().is_none() {
        let since = js::iso(js::now() - 60000.0);
        let q = db("online_matches").await?.c("select", &["*".into()]).eq("target", &me).eq("status", "open").c("gt", &["host_seen".into(), since.into()]);
        let l = q.c("limit", &[5.into()]).run().await?;
        let gone: Vec<J> = invites().into_iter().map(|i| i["id"].clone()).filter(|id| !l.a().iter().any(|r| r["id"] == *id)).collect();
        gone.iter().for_each(drop_invite);
        for r in l.a() {
            changed(r.clone()).await?;
        }
    }
    Ok(())
}
thread_local! {
    static INBOX: RefCell<Option<JsValue>> = const { RefCell::new(None) };
    static INBOX_FOR: RefCell<Option<String>> = const { RefCell::new(None) };
}
async fn open_inbox() -> Res<()> {
    let me = cloud::uid();
    if INBOX_FOR.with_borrow(|q| *q == me) {
        return Ok(());
    }
    INBOX_FOR.replace(me.clone());
    remove_channel(INBOX.take());
    let Some(me) = me else {
        HOSTING.replace(J::Null);
        INVITES.take();
        SEEN.take();
        if line().is_some() {
            stop();
        }
        tell(&NET);
        return Ok(());
    };
    let c = cloud::live_auth().await?;
    if INBOX_FOR.with_borrow(|q| q.as_ref() != Some(&me)) {
        return Ok(());
    }
    let ch = js::call(&c, "channel", &["online-inbox".into()])?;
    for col in ["host", "target"] {
        on_table(&ch, "online_matches", &format!("{col}=eq.{me}"), |r| cloud::quietly(changed(r)));
    }
    subscribe(&ch, |_| {});
    INBOX.replace(Some(ch));
    cloud::quietly(look());
    follow();
    Ok(())
}
/// Called once at start.
pub fn init() {
    if !cloud::enabled() {
        return;
    }
    let run = || {
        spawn(async {
            if open_inbox().await.is_err() {
                INBOX_FOR.replace(None);
            }
        })
    };
    state::subscribe(run);
    run();
    let n = Cell::new(0);
    every(5000, move || {
        n.set(n.get() + 1);
        if n.get() % if hosting().yes() { 2 } else { 6 } == 0 {
            cloud::quietly(look());
        }
    });
    listen_always(&js::document(), "visibilitychange", |_| {
        if !js::hidden() {
            cloud::quietly(look());
        }
    });
    listen_always(&js::window(), "pagehide", |_| {
        if hosting().yes() {
            leave(hosting()["id"].clone());
        }
    });
}
