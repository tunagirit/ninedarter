//! Another device as the camera: pairing two devices and driving the camera from the other side.
//! The camera phone finds the darts itself; only the darts, its state and small pictures of the board are sent, never video.
//! (js/cam/remote.js)
use super::engine::*;
use super::samples::learned_h0;
use crate::cloud::{self, db, remove_channel, rpc, Fail, Res};
use crate::net::{on_broadcast, on_table, private_channel, subscribe};
use crate::ui::spawn;
use crate::view::*;
use crate::js;
use futures_channel::oneshot;
use nd_core::{env, jo, json::J, state};
use nd_vision::{link::*, Pic, N, SIZE};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use wasm_bindgen::JsValue;

const DEVICE: &str = "ninedarter:device";
const LINK: &str = "nd-cam-link";

// ---------- this device ----------
pub fn device_id() -> String {
    thread_local!(static ID: RefCell<String> = const { RefCell::new(String::new()) });
    let known = ID.with_borrow(String::clone);
    if !known.is_empty() {
        return known;
    }
    let old = js::storage().and_then(|s| s.get_item(DEVICE).ok().flatten()).filter(|s| s.len() >= 8);
    let id = old.unwrap_or_else(|| {
        let id = js::uuid();
        let _ = js::storage().map(|s| s.set_item(DEVICE, &id));
        id
    });
    ID.replace(id.clone());
    id
}
pub fn device_name() -> &'static str {
    let ua = js::user_agent().to_lowercase();
    let has = |w: &str| ua.contains(w);
    let touch = js::navigator("maxTouchPoints").as_f64().unwrap_or(0.0) > 1.0;
    match () {
        _ if has("iphone") => "iPhone",
        _ if has("ipad") || (has("macintosh") && touch) => "iPad",
        _ if has("android") => if has("mobile") { "Android" } else { "Android tablet" },
        _ if has("windows") => "Windows",
        _ if has("macintosh") => "Mac",
        _ => "PC",
    }
}
fn remember(v: J) {
    if let Some(s) = js::session() {
        let _ = if v.yes() { s.set_item(LINK, &v.to_string()) } else { s.remove_item(LINK) };
    }
}

// ---------- shared state ----------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Screen,
    Camera,
}
pub struct Link {
    pub id: String,
    pub role: Role,
    pub peer: J,
    pub own: bool,
    pub lost: Cell<bool>,
    pipe: RefCell<Pipe>,
    ch: RefCell<Option<JsValue>>,
    ready: Cell<bool>,
    dead: Cell<bool>,
    retry: Cell<i32>,
    clock: Cell<i32>,
    chain: RefCell<VecDeque<Pin<Box<dyn Future<Output = ()>>>>>,
    working: Cell<bool>,
    screen: Screen,
    camera: Camera,
}
/// The side where the game runs
#[derive(Default)]
struct Screen {
    beat: RefCell<Option<Beat>>,
    last: RefCell<Option<Pic>>,
    parked: Cell<f64>,
    skip: Cell<bool>,
    /// darts seen before the last entered visit are not counted again after a lost connection
    visit: Cell<i64>,
    started: Cell<bool>,
}
/// The side that watches the board
#[derive(Default)]
struct Camera {
    listener: Cell<u32>,
    h0: Cell<Option<f64>>,
    paused: Cell<bool>,
    view_at: Cell<f64>,
    shown: Cell<u32>,
    key: RefCell<String>,
    visit: Cell<i64>,
    /// messages of the visit that is not entered yet: number in the pipe, message
    open: RefCell<Vec<(i64, J)>>,
}
/// A request for this device: { id, own, peerId, name }
pub type Request = J;
thread_local! {
    static L: RefCell<Option<Rc<Link>>> = const { RefCell::new(None) };
    /// The camera page is open.
    static WAITING: Cell<bool> = const { Cell::new(false) };
    static INCOMING: RefCell<Vec<Request>> = const { RefCell::new(vec![]) };
    static DISMISSED: RefCell<Vec<J>> = const { RefCell::new(vec![]) };
    static IN_GAME: Cell<bool> = const { Cell::new(false) };
    static ASKING: RefCell<Option<Asking>> = const { RefCell::new(None) };
    pub static LINKS: Topic = Topic::default();
    /// The link ended: (which side I was, did I end it)
    pub static CLOSED: Wire<(Role, bool)> = Wire::default();
    /// The screen asks for a new calibration.
    pub static RECAL: Topic = Topic::default();
}
struct Asking {
    id: J,
    own: bool,
    peer: J,
    poll: i32,
    done: oneshot::Sender<String>,
}
pub fn link() -> Option<Rc<Link>> {
    L.with_borrow(Option::clone)
}
pub fn requests() -> Vec<Request> {
    INCOMING.with_borrow(Vec::clone)
}

// ---------- requests ----------
async fn row(id: &str) -> Res<J> {
    db("cam_links").await?.c("select", &["*".into()]).eq("id", id).c("maybeSingle", &[]).run().await
}
fn end_link(id: J) {
    cloud::quietly(rpc("cam_end", jo! { "link": id }));
}
/// Ask my other device (who = my id) or a friend. -> accepted | declined | ended | timeout | cancel
pub async fn ask(who: &str, cancelled: impl Fn() -> bool) -> Res<String> {
    let own = cloud::uid().as_deref() == Some(who);
    let id = rpc("cam_ask", jo! { "who": who, "dev": device_id(), "dev_name": device_name() }).await?;
    if cancelled() {
        end_link(id);
        return Ok("cancel".into());
    }
    let (done, answer) = oneshot::channel();
    let t0 = js::now();
    let poll = every(4000, with!(id; move || {
        if js::now() - t0 > 175_000.0 {
            return finish(&id, "timeout");
        }
        spawn(with!(id; async move {
            if let Ok(r) = row(id.s()).await {
                answered(&r);
            }
        }));
    }));
    ASKING.replace(Some(Asking { id, own, peer: who.into(), poll, done }));
    answer.await.map_err(|_| Fail::from("closed"))
}
fn finish(id: &J, how: &str) {
    if ASKING.with_borrow(|a| a.as_ref().is_none_or(|a| a.id != *id)) {
        return;
    }
    let Some(a) = ASKING.take() else { return };
    stop_every(a.poll);
    if how == "timeout" || how == "cancel" {
        end_link(a.id);
    }
    let _ = a.done.send(how.into());
}
pub fn cancel_ask() {
    if let Some(id) = ASKING.with_borrow(|a| a.as_ref().map(|a| a.id.clone())) {
        finish(&id, "cancel");
    }
}
fn answered(r: &J) {
    let Some((own, peer)) = ASKING.with_borrow(|a| a.as_ref().filter(|a| a.id == r["id"]).map(|a| (a.own, a.peer.clone()))) else { return };
    let status = r["status"].s();
    if status == "pending" || status.is_empty() {
        return;
    }
    if status == "accepted" {
        connect(r["id"].s(), Role::Screen, peer, own);
    }
    finish(&r["id"], status);
}
fn got_request(r: &J) {
    let (me, screen) = (J::from(cloud::uid()), &r["screen"]);
    if r["id"].no() || me.no() || r["camera"] != me || DISMISSED.with_borrow(|l| l.contains(&r["id"])) || (*screen == me && r["screen_dev"].s() == device_id()) {
        return;
    }
    let own = *screen == me;
    if !own && !state::get()["friends"].a().iter().any(|f| f["id"] == *screen) || requests().iter().any(|x| x["id"] == r["id"]) {
        return;
    }
    let q = jo! { "id": &r["id"], "own": own, "peerId": screen, "name": r["screen_name"].or_no("").text() };
    if own && WAITING.get() && link().is_none() {
        return cloud::quietly(async move { accept(&q).await });
    }
    INCOMING.with_borrow_mut(|l| l.push(q));
    tell(&LINKS);
}
fn drop_request(id: &J) {
    if requests().iter().any(|x| x["id"] == *id) {
        INCOMING.with_borrow_mut(|l| l.retain(|x| x["id"] != *id));
        tell(&LINKS);
    }
}
/// false: the request is gone (cancelled, too old, or another device was faster)
pub async fn accept(q: &Request) -> Res<bool> {
    DISMISSED.with_borrow_mut(|l| l.push(q["id"].clone()));
    let r = rpc("cam_answer", jo! { "link": &q["id"], "ok": true, "dev": device_id(), "dev_name": device_name() }).await;
    if r.is_err() {
        DISMISSED.with_borrow_mut(|l| l.retain(|x| *x != q["id"]));
    }
    let ok = r?.yes();
    drop_request(&q["id"]);
    if ok {
        connect(q["id"].s(), Role::Camera, q["peerId"].clone(), q["own"].yes());
    }
    Ok(ok)
}
pub fn decline(q: &Request) {
    DISMISSED.with_borrow_mut(|l| l.push(q["id"].clone()));
    drop_request(&q["id"]);
    if q["own"].no() {
        // my own other devices may still accept
        cloud::quietly(rpc("cam_answer", jo! { "link": &q["id"], "ok": false, "dev": device_id(), "dev_name": device_name() }));
    }
}
pub fn set_waiting(v: bool) {
    WAITING.set(v);
    if v {
        cloud::quietly(check());
    }
}
async fn check() -> Res<()> {
    if cloud::uid().is_none() || js::hidden() {
        return Ok(());
    }
    let l = rpc("cam_pending", J::Null).await?;
    for x in requests().iter().filter(|x| !l.a().iter().any(|r| r["id"] == x["id"])) {
        drop_request(&x["id"]);
    }
    l.a().iter().for_each(got_request);
    Ok(())
}
fn changed(r: J) {
    if r["id"].no() {
        return;
    }
    if r["status"].s() == "pending" {
        return got_request(&r);
    }
    drop_request(&r["id"]);
    answered(&r);
    if r["status"].s() == "ended" && link().is_some_and(|l| l.id == r["id"].s()) {
        close(false);
    }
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
        INCOMING.take();
        DISMISSED.take();
        cancel_ask();
        close(false);
        remember(J::Null);
        tell(&LINKS);
        return Ok(());
    };
    let c = cloud::live_auth().await?;
    if INBOX_FOR.with_borrow(|q| q.as_ref() != Some(&me)) {
        return Ok(());
    }
    let ch = js::call(&c, "channel", &["cam-links".into()])?;
    for col in ["camera", "screen"] {
        on_table(&ch, "cam_links", &format!("{col}=eq.{me}"), changed);
    }
    subscribe(&ch, |_| {});
    INBOX.replace(Some(ch));
    cloud::quietly(check());
    // after a reload: go on with the same camera
    let s = js::session().and_then(|s| s.get_item(LINK).ok().flatten()).and_then(|s| J::parse(&s)).unwrap_or_default();
    if s["id"].yes() && link().is_none() {
        let r = row(s["id"].s()).await?;
        if link().is_none() {
            if r["status"].s() == "accepted" {
                connect(s["id"].s(), if s["role"].s() == "screen" { Role::Screen } else { Role::Camera }, s["peerId"].clone(), s["own"].yes());
            } else {
                remember(J::Null);
            }
        }
    }
    Ok(())
}
/// Called once at start: listens for camera requests while signed in.
pub fn init() {
    if !cloud::enabled() {
        return;
    }
    let go = || {
        spawn(async {
            if open_inbox().await.is_err() && INBOX.with_borrow(Option::is_none) {
                INBOX_FOR.replace(None);
            }
        })
    };
    state::subscribe(go);
    go();
    let n = Cell::new(0);
    // in case the live connection is down
    every(5000, move || {
        n.set(n.get() + 1);
        if WAITING.get() || n.get() % 6 == 0 {
            cloud::quietly(check());
        }
    });
    listen_always(&js::document(), "visibilitychange", |_| {
        if !js::hidden() {
            cloud::quietly(check());
            if let Some(l) = link() {
                l.flush();
            }
        }
    });
}

// ---------- the line ----------
impl Link {
    fn alive(&self) -> bool {
        link().is_some_and(|l| std::ptr::eq(&*l, self))
    }
    fn send(&self, event: &str, payload: J) {
        let (true, Some(ch)) = (self.ready.get(), &*self.ch.borrow()) else { return };
        let p = js::call(ch, "send", &[js::from_j(&jo! { "type": "broadcast", "event": event, "payload": payload })]);
        spawn(async { drop(js::wait(p).await) });
    }
    fn flush(&self) {
        let beat = if self.role == Role::Camera { camera_beat() } else { J::Null };
        let p = self.pipe.borrow_mut().packet(js::now(), beat);
        self.send("m", p);
    }
    fn push(&self, m: J) {
        self.pipe.borrow_mut().push(m);
        self.flush();
    }
    /// Work that must stay in order
    fn queue(self: &Rc<Self>, f: impl Future<Output = ()> + 'static) {
        self.chain.borrow_mut().push_back(Box::pin(f));
        if self.working.replace(true) {
            return;
        }
        let l = self.clone();
        spawn(async move {
            loop {
                let next = l.chain.borrow_mut().pop_front();
                match next {
                    Some(f) => f.await,
                    None => break,
                }
            }
            l.working.set(false);
        });
    }
    fn receive(self: &Rc<Self>, p: &J) {
        let got = self.pipe.borrow_mut().receive(p, js::now());
        let Some(g) = got else { return };
        if g.peer {
            match self.role {
                Role::Screen => {
                    self.push(jo! { "t": "h0", "v": learned_h0() });
                    self.tell_pause();
                }
                Role::Camera => self.again(),
            }
        }
        if let (Role::Screen, Some(b)) = (self.role, g.beat.as_ref().and_then(clean_state)) {
            self.screen.beat.replace(Some(b));
            self.show();
        }
        for m in &g.messages {
            if m["t"].s() == "bye" {
                let l = self.clone();
                later(0, move || if l.alive() { close(false) });
                continue;
            }
            match self.role {
                Role::Screen => self.on_screen(m),
                Role::Camera => self.on_camera(m),
            }
        }
        if g.reply {
            self.flush();
        }
    }

    // ---------- screen: the game runs here ----------
    fn show(&self) {
        if !self.alive() {
            return;
        }
        let b = self.screen.beat.borrow();
        let status = b.as_ref().map_or("setup", |b| known(&b.status));
        // the game only switches to camera entry once the camera has found the board; after that short breaks are just a status
        if b.is_some() && status != "setup" && status != "away" {
            self.screen.started.set(true);
        }
        let s = CamState {
            status: if self.lost.get() { "lost" } else { status },
            live: IN_GAME.get() && self.screen.started.get(),
            moving: b.as_ref().is_some_and(|b| b.moving),
            darts: b.as_ref().map_or(0, |b| b.darts),
            error: b.as_ref().and_then(|b| b.error.as_deref()).map(known),
            remote: true,
        };
        drop(b);
        remote_state(s);
    }
    fn tell_pause(&self) {
        self.push(jo! { "t": "pause", "v": self.screen.skip.get() || !IN_GAME.get(), "n": self.screen.visit.get() });
    }
    fn start_screen(self: &Rc<Self>) {
        let l = || self.clone();
        self.screen.parked.set(js::now());
        let (a, b, c, d, e) = (l(), l(), l(), l(), l());
        set_remote(Some(Remote {
            stop: Box::new(|| close(true)),
            visit: Box::new(move || {
                a.screen.visit.set(a.screen.visit.get() + 1);
                a.push(jo! { "t": "visit", "n": a.screen.visit.get() });
            }),
            pause: Box::new(move |v| {
                b.screen.skip.set(v);
                b.tell_pause();
            }),
            rezero: Box::new(move || c.push(jo! { "t": "rezero" })),
            learned: Box::new(move || d.push(jo! { "t": "h0", "v": learned_h0() })),
            recal: Box::new(move || e.push(jo! { "t": "recal" })),
            share: self.own,
        }));
        self.show();
    }
    fn on_screen(self: &Rc<Self>, m: &J) {
        let (l, m) = (self.clone(), m.clone());
        let kind = m["t"].text();
        if !["dart", "better", "takeout", "bounce", "fell"].contains(&kind.as_str()) || m["n"].num().is_none_or(|n| n < self.screen.visit.get() as f64) {
            return;
        }
        self.queue(async move {
            let ev = match kind.as_str() {
                "dart" => {
                    let Some(dart) = unpack_dart(&m["d"]) else { return };
                    let picture = match clean_pic(&m["p"]) {
                        Some(p) => decode(p).await,
                        None => None,
                    };
                    let picture = picture.or_else(|| l.screen.last.borrow().clone()).unwrap_or_else(|| Rc::new(vec![0; N * 3]));
                    l.screen.last.replace(Some(picture.clone()));
                    set_view(picture.clone());
                    CamEvent::Dart { dart, picture, before: None, h0: m["h"].num().map(|h| h.clamp(-12.0, 12.0)) }
                }
                "better" => match unpack_dart(&m["d"]) {
                    Some(d) => CamEvent::Better(d),
                    None => return,
                },
                "bounce" => CamEvent::Bounce(l.screen.last.borrow().clone()),
                "fell" => match m["i"].int() {
                    Some(i) => CamEvent::Fell(i),
                    None => return,
                },
                _ => CamEvent::Takeout,
            };
            // after a reload the game screen needs a moment
            for _ in 0..100 {
                if !l.alive() || listening() {
                    break;
                }
                sleep(50).await;
            }
            say(&CAM_EVENTS, &ev);
        });
    }
    fn on_view(self: &Rc<Self>, v: J) {
        let l = self.clone();
        self.queue(async move {
            let Some(p) = clean_pic(&v) else { return };
            if let Some(p) = decode(p).await {
                l.screen.last.replace(Some(p.clone()));
                set_view(p);
            }
        });
    }

    // ---------- camera: this phone watches the board ----------
    fn start_camera(self: &Rc<Self>) {
        self.camera.shown.set(u32::MAX);
        let l = Rc::downgrade(self);
        let id = CAM_EVENTS.with(|w| {
            w.join(move |e| {
                let Some(l) = l.upgrade() else { return };
                let n = l.camera.visit.get();
                match e {
                    CamEvent::Dart { dart, picture, .. } => {
                        let (h, d, p, me) = (l.camera.h0.get().unwrap_or_else(learned_h0), pack_dart(dart), picture.clone(), l.clone());
                        l.queue(async move {
                            let p = data_url(&p, 0.6).await;
                            me.camera.view_at.set(js::now());
                            me.report(jo! { "t": "dart", "d": d, "h": h, "n": n, "p": p }, n);
                        });
                    }
                    CamEvent::Takeout => {
                        let me = l.clone();
                        l.queue(async move {
                            me.camera.view_at.set(0.0);
                            me.camera.open.take();
                            me.push(jo! { "t": "takeout", "n": n });
                        });
                    }
                    e => {
                        let (me, m) = (l.clone(), match e {
                            CamEvent::Better(d) => jo! { "t": "better", "d": pack_dart(d), "n": n },
                            CamEvent::Fell(id) => jo! { "t": "fell", "i": *id, "n": n },
                            _ => jo! { "t": "bounce", "n": n },
                        });
                        l.queue(async move { me.report(m, n) });
                    }
                }
            })
        });
        self.camera.listener.set(id);
    }
    fn report(&self, m: J, visit: i64) {
        let seq = {
            let mut p = self.pipe.borrow_mut();
            p.push(m.clone());
            p.q.last().map_or(0, |x| x.0)
        };
        if visit == self.camera.visit.get() {
            self.camera.open.borrow_mut().push((seq, m));
        }
        self.flush();
    }
    /// The screen was opened again: it needs the darts of this visit again.
    fn again(&self) {
        let l = self.camera.open.take();
        self.pipe.borrow_mut().q.retain(|x| !l.iter().any(|o| o.0 == x.0));
        l.into_iter().for_each(|(_, m)| self.report(m, self.camera.visit.get()));
    }
    fn apply(&self) {
        if let Some(h) = self.camera.h0.get() {
            set_learned(Some(h));
        }
        pause_cam(self.camera.paused.get());
    }
    fn on_camera(&self, m: &J) {
        let kind = m["t"].s();
        if let Some(n) = m["n"].int() {
            let mut open = self.camera.open.borrow_mut();
            if kind == "visit" {
                open.clear();
            }
            let mut pipe = self.pipe.borrow_mut();
            for (seq, o) in open.iter_mut() {
                o.set("n", n);
                if let Some(q) = pipe.q.iter_mut().find(|q| q.0 == *seq) {
                    q.1.set("n", n);
                }
            }
            self.camera.visit.set(n);
        }
        match kind {
            "visit" => visit_done(),
            "pause" => {
                self.camera.paused.set(m["v"] == J::Bool(true));
                self.apply();
            }
            "h0" => {
                if let Some(h) = m["v"].num() {
                    self.camera.h0.set(Some(h.clamp(-12.0, 12.0)));
                    self.apply();
                }
            }
            "rezero" => rezero(),
            "recal" => tell(&RECAL),
            _ => {}
        }
    }
    /// Twice a second
    fn tick(self: &Rc<Self>) {
        let now = js::now();
        if self.pipe.borrow().due(now) {
            self.flush();
        }
        let lost = self.pipe.borrow().lost(now);
        if self.lost.replace(lost) != lost {
            if self.role == Role::Screen {
                self.show();
            }
            tell(&LINKS);
        }
        if self.role == Role::Screen {
            if !IN_GAME.get() && now - self.screen.parked.get() > 600_000.0 {
                close(true); // nobody plays any more: let the camera phone rest
            }
            return;
        }
        let (c, k) = (&self.camera, camera_beat().to_string());
        if *c.key.borrow() != k {
            let was_setup = J::parse(&c.key.replace(k)).is_some_and(|o| o["st"].s() == "setup");
            if was_setup {
                self.apply(); // a new calibration starts with the screen's settings
            }
            self.flush();
        }
        if lost || c.paused.get() || js::hidden() || c.shown.get() == view_count() || now - c.view_at.get() < 5000.0 {
            return;
        }
        let Some(v) = view_now() else { return };
        c.view_at.set(now);
        c.shown.set(view_count());
        let l = self.clone();
        spawn(async move {
            let p = data_url(&v, 0.45).await;
            if l.alive() {
                l.send("v", jo! { "r": "c", "v": p });
            }
        });
    }
}
fn camera_beat() -> J {
    let s = cam_state();
    let st = if js::hidden() { "away" } else if s.live || s.status == "error" { s.status } else { "setup" };
    let mut b = jo! { "st": st, "mv": i32::from(s.moving), "d": s.darts };
    if let Some(e) = s.error {
        b.set("er", e);
    }
    b
}
/// The words of `clean_state` as fixed texts
fn known(s: &str) -> &'static str {
    ["setup", "init", "throw", "takeout", "moved", "error", "away", "cam.errDenied", "cam.errNone", "cam.errBusy", "cam.errNoApi"].into_iter().find(|k| *k == s).unwrap_or("cam.errOther")
}
fn connect(id: &str, role: Role, peer: J, own: bool) {
    close(true);
    if role == Role::Screen && cam_state().live {
        stop_camera();
    }
    let name = if role == Role::Screen { "screen" } else { "camera" };
    let l = Rc::new(Link {
        id: id.into(), role, peer: peer.clone(), own, lost: Cell::new(true), pipe: RefCell::new(Pipe::new(if role == Role::Screen { "s" } else { "c" }, env::uid())),
        ch: RefCell::default(), ready: Cell::new(false), dead: Cell::new(false), retry: Cell::new(0), clock: Cell::new(0), chain: RefCell::default(), working: Cell::new(false), screen: Screen::default(), camera: Camera::default(),
    });
    L.replace(Some(l.clone()));
    remember(jo! { "id": id, "role": name, "peerId": peer, "own": own });
    l.clock.set(every(500, with!(l; move || l.tick())));
    match role {
        Role::Screen => l.start_screen(),
        Role::Camera => l.start_camera(),
    }
    tell(&LINKS);
    join(l);
}
fn join(l: Rc<Link>) {
    if l.dead.get() {
        return;
    }
    spawn(async move {
        let again = |l: &Rc<Link>| {
            stop_later(l.retry.get());
            l.retry.set(later(4000, with!(l; move || join(l))));
        };
        let Ok(c) = cloud::live_auth().await else { return again(&l) };
        if l.dead.get() {
            return;
        }
        let Ok(ch) = private_channel(&c, &format!("cam:{}", l.id)) else { return again(&l) };
        l.ch.replace(Some(ch.clone()));
        let current = with!(l, ch; move || !l.dead.get() && l.ch.borrow().as_ref() == Some(&ch));
        on_broadcast(&ch, "m", with!(l, current; move |p| if current() { l.receive(&p) }));
        on_broadcast(&ch, "v", with!(l, current; move |p| if current() && p["r"].s() == "c" && l.role == Role::Screen { l.on_view(p["v"].clone()) }));
        subscribe(&ch, with!(l; move |status| {
            if !current() {
                return;
            }
            if status == "SUBSCRIBED" {
                l.ready.set(true);
                return l.flush();
            }
            l.ready.set(false);
            stop_later(l.retry.get());
            // refused or dropped: a fresh channel, unless the link was ended
            l.retry.set(later(2500, with!(l; move || {
                remove_channel(l.ch.take());
                spawn(async move {
                    match row(&l.id).await {
                        Ok(r) if r["status"].s() != "accepted" => if l.alive() { close(false) },
                        _ => join(l),
                    }
                });
            })));
        }));
    });
}
/// End the link; `say_so` also tells the other device and the server.
pub fn close(say_so: bool) {
    let Some(l) = L.take() else { return };
    remember(J::Null);
    let stop = with!(l; move || {
        l.dead.set(true);
        stop_every(l.clock.get());
        stop_later(l.retry.get());
        l.ready.set(false);
        remove_channel(l.ch.take());
        if l.role == Role::Camera { CAM_EVENTS.with(|w| w.leave(l.camera.listener.get())); }
    });
    if say_so {
        l.push(jo! { "t": "bye" });
        end_link(l.id.as_str().into());
        later(300, stop);
    } else {
        stop();
    }
    if l.role == Role::Screen {
        set_remote(None);
    } else if cam_state().status != "off" {
        stop_camera();
    }
    tell(&LINKS);
    say(&CLOSED, &(l.role, say_so));
}
/// The game screen is open (true) or was left (false). The camera stays paired between matches.
pub fn game_open(v: bool) {
    IN_GAME.set(v);
    if let Some(l) = link().filter(|l| l.role == Role::Screen) {
        l.screen.parked.set(js::now());
        l.tell_pause();
        l.show();
    }
}

// ---------- pictures ----------
async fn decode(url: &str) -> Option<Pic> {
    let im = cloud::load_image(url).await.ok()?;
    let s = SIZE as f64;
    let (_, g) = cloud::canvas(SIZE as u32, SIZE as u32);
    g.draw_image_with_html_image_element_and_dw_and_dh(&im, 0.0, 0.0, s, s).ok()?;
    let d = g.get_image_data(0.0, 0.0, s, s).ok()?.data().0;
    Some(Rc::new(d.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()))
}
/// data:image/jpeg;base64,...
async fn data_url(rgb: &[u8], quality: f64) -> String {
    let (c, _) = cloud::canvas(SIZE as u32, SIZE as u32);
    paint(rgb, &c, 0.0, 0.0, nd_vision::EXT);
    c.to_data_url_with_type_and_encoder_options("image/jpeg", &quality.into()).unwrap_or_default()
}
