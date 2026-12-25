//! Show the opponent my board while I throw. Pictures only, never sound, nothing is stored.
//! The video goes straight from device to device (WebRTC). Where a network does not allow that, a small picture every few
//! seconds goes over the private channel of the match instead. Nothing is sent before the other player wants to watch.
//! (js/online/video.js)
use crate::cam::engine as cam;
use crate::cloud::canvas;
use crate::net::{self, Line};
use crate::ui::spawn;
use crate::view::*;
use crate::js;
use nd_core::{env, jo, json::J};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{HtmlVideoElement, MediaStream, MediaStreamTrack};

const PIC_EVERY: f64 = 3000.0; // ms between small pictures
const DIRECT: f64 = 9000.0; // ms the direct way has before they are used
const BROADCAST: &str = "v";

/// mine: my camera is shown to the opponent; theirs: the opponent shows a camera; watch: I look at it; stream / pic: what to draw
#[derive(Clone, Default, PartialEq)]
pub struct Video {
    pub mine: bool,
    pub error: Option<&'static str>,
    pub theirs: bool,
    pub watch: bool,
    pub stream: Option<MediaStream>,
    pub pic: Option<String>,
    seen: bool,
}
#[derive(Clone, Copy, PartialEq, Default)]
enum Kind {
    #[default]
    None,
    /// the scoring camera of this phone
    Score,
    /// the board pictures of another device used as camera
    Far,
    /// simply the camera
    Own,
}
/// What is sent
#[derive(Default)]
struct Source {
    kind: Kind,
    track: Option<MediaStreamTrack>,
    /// the camera stream opened only for this
    own: Option<MediaStream>,
    /// the track it is a copy of
    of: Option<MediaStreamTrack>,
    clock: i32,
}
struct Peer {
    pc: JsValue,
    since: f64,
    their: RefCell<Option<MediaStream>>,
    making: Cell<bool>,
}
#[derive(Default)]
struct Talk {
    line: Option<Rc<Line>>,
    sess: String,
    peer: String,
    wants: bool,
    pc: Option<Rc<Peer>>,
    sender: Option<JsValue>,
    ice: Vec<J>,
    clock: i32,
    started: f64,
    hello_at: f64,
    pic_at: f64,
    source: Source,
    eye: Option<(HtmlVideoElement, MediaStreamTrack)>,
}
thread_local! {
    static S: RefCell<Video> = RefCell::default();
    static T: RefCell<Talk> = RefCell::default();
    static PICKING: Cell<bool> = const { Cell::new(false) };
    pub static VIDEO: Topic = Topic::default();
}
pub fn state() -> Video {
    S.with_borrow(Video::clone)
}
fn change(f: impl FnOnce(&mut Video)) {
    S.with_borrow_mut(f);
    tell(&VIDEO);
}
fn talk<R>(f: impl FnOnce(&mut Talk) -> R) -> R {
    T.with_borrow_mut(f)
}
fn line() -> Option<Rc<Line>> {
    talk(|t| t.line.clone())
}
fn cast(m: J) {
    if let Some(l) = line() {
        l.cast(BROADCAST, m.with("s", talk(|t| t.sess.clone())));
    }
}
fn cast_peer(m: J) {
    cast(m.with("to", talk(|t| t.peer.clone())));
}
fn hello(re: bool) {
    let s = state();
    cast(jo! { "k": "hi", "cam": s.mine, "watch": s.watch, "re": re });
}
/// A promise nobody waits for
fn forget(p: Result<JsValue, JsValue>) {
    spawn(async { drop(js::wait(p).await) });
}
fn replace_track(track: Option<MediaStreamTrack>) {
    if let Some(s) = talk(|t| t.sender.clone()) {
        forget(js::call(&s, "replaceTrack", &[track.map_or(JsValue::NULL, Into::into)]));
    }
}

/// Attach to the running match (called by the game screen; safe to call often).
pub fn attach(cam_match: bool) {
    let Some(l) = net::line() else { return };
    if line().is_some_and(|o| Rc::ptr_eq(&o, &l)) {
        return;
    }
    detach();
    let clock = every(1000, tick);
    talk(|t| {
        t.line = Some(l.clone());
        t.sess = env::uid()[..8].into();
        t.clock = clock;
        t.hello_at = 0.0;
    });
    change(|s| *s = Video { watch: cam_match, ..Video::default() });
    let me = Rc::downgrade(&l);
    l.signal.replace(Some(Rc::new(move |m| {
        if !line().is_some_and(|o| std::ptr::eq(Rc::as_ptr(&o), me.as_ptr())) {
            return;
        }
        if m["end"].yes() {
            detach();
        } else if m["up"].yes() {
            hello(true);
        } else {
            let m = m.clone();
            spawn(async move {
                if let Err(e) = heard(m).await {
                    js::warn("video", &e);
                }
            });
        }
    })));
    if l.ready.get() {
        hello(true);
    }
}
pub fn detach() {
    let old = talk(|t| t.line.take());
    hang_up();
    stop_source();
    stop_every(talk(std::mem::take).clock);
    if let Some(l) = old {
        l.signal.replace(None);
    }
    change(|s| *s = Video::default());
}
pub fn set_watch(v: bool) {
    change(|s| {
        s.watch = v;
        if !v {
            s.stream = None;
            s.pic = None;
        }
    });
    hello(false);
    links();
}
pub async fn share_on() {
    change(|s| {
        s.mine = true;
        s.error = None;
        s.watch |= s.theirs;
    });
    talk(|t| t.started = js::now());
    pick().await;
    if state().mine {
        hello(false);
        links();
    }
}
pub fn share_off() {
    change(|s| s.mine = false);
    stop_source();
    replace_track(None);
    hello(false);
    links();
}

// ---------- which picture is sent ----------
fn stop_source() {
    let s = talk(|t| std::mem::take(&mut t.source));
    if let Some(o) = s.own {
        cam::stop_stream(&o);
    }
    if let Some(t) = s.track {
        t.stop();
    }
    if s.clock != 0 {
        stop_every(s.clock);
    }
}
pub fn init() {
    // a phone gives its camera to one user at a time
    cam::CAM_OPENING.with(|w| {
        w.join(|()| {
            if talk(|t| t.source.kind) == Kind::Own {
                stop_source();
            }
        })
    });
}
async fn pick() {
    if !state().mine || cam::opening() || PICKING.replace(true) {
        return;
    }
    if let Err(e) = pick_now().await {
        stop_source();
        change(|s| {
            s.mine = false;
            s.error = Some(cam::error_key(&e));
        });
        hello(false);
    }
    PICKING.set(false);
}
async fn pick_now() -> Result<(), JsValue> {
    let far = cam::remote().is_some();
    let of = if far { None } else { cam::cam_stream().as_ref().and_then(cam::first_track) };
    let want = if of.is_some() { Kind::Score } else if far && cam::view_now().is_some() { Kind::Far } else { Kind::Own };
    let same = talk(|t| {
        let s = &t.source;
        s.kind == want && s.track.as_ref().is_some_and(|t| js::get(t, "readyState") == "live") && (want != Kind::Score || s.of == of)
    });
    if same {
        return Ok(());
    }
    stop_source();
    let mut s = Source { kind: want, ..Source::default() };
    match want {
        Kind::Score => {
            s.track = of.as_ref().and_then(|t| js::call(t, "clone", &[]).ok()).map(JsCast::unchecked_into);
            s.of = of;
        }
        Kind::Far => {
            let (c, _) = canvas(480, 480);
            let draw = with!(c; move || if let Some(v) = cam::view_now() { cam::paint(&v, &c, 0.0, 0.0, 215.0) });
            draw();
            let m: MediaStream = js::call(&c, "captureStream", &[5.into()])?.unchecked_into();
            s.track = cam::first_track(&m);
            s.clock = every(500, draw);
        }
        _ => {
            let ask = jo! { "facingMode": jo! { "ideal": "environment" }, "width": jo! { "ideal": 960 }, "height": jo! { "ideal": 720 }, "frameRate": jo! { "ideal": 15 } };
            let m = cam::user_media(ask).await?;
            if !state().mine || cam::opening() {
                cam::stop_stream(&m);
                return Ok(());
            }
            s.track = cam::first_track(&m);
            s.own = Some(m);
        }
    }
    let track = s.track.clone();
    let wants = talk(|t| {
        t.source = s;
        t.wants
    });
    if wants {
        replace_track(track);
        tune();
    }
    change(|s| s.error = None);
    Ok(())
}
fn my_track() -> Option<MediaStreamTrack> {
    talk(|t| t.source.track.clone())
}
fn stream_of(t: &MediaStreamTrack) -> Option<MediaStream> {
    MediaStream::new_with_tracks(&js_sys::Array::of1(t)).ok()
}
/// My own picture, for the small preview
pub fn my_stream() -> Option<MediaStream> {
    my_track().as_ref().and_then(stream_of)
}

// ---------- the direct line ----------
fn need() -> bool {
    let s = state();
    talk(|t| t.line.is_some() && !t.peer.is_empty() && ((s.mine && t.wants) || (s.theirs && s.watch)))
}
fn peer() -> Option<Rc<Peer>> {
    talk(|t| t.pc.clone())
}
fn current(p: &Rc<Peer>) -> bool {
    peer().is_some_and(|q| Rc::ptr_eq(&p.clone(), &q))
}
fn connection(p: &Peer) -> String {
    js::get(&p.pc, "connectionState").as_string().unwrap_or_default()
}
fn signaling(p: &Peer) -> String {
    js::get(&p.pc, "signalingState").as_string().unwrap_or_default()
}
fn i_am_host() -> bool {
    line().is_some_and(|l| l.me == 0)
}
fn links() {
    if !need() {
        return hang_up();
    }
    let Ok(make) = js::get(&js::global(), "RTCPeerConnection").dyn_into::<js_sys::Function>() else { return };
    if peer().is_some() {
        return;
    }
    let ice = js::from_j(&jo! { "iceServers": [jo! { "urls": ["stun:stun.l.google.com:19302", "stun:stun.cloudflare.com:3478"] }] });
    let Ok(pc) = js_sys::Reflect::construct(&make, &js_sys::Array::of1(&ice)) else { return };
    let p = Rc::new(Peer { pc: pc.into(), since: js::now(), their: RefCell::default(), making: Cell::new(false) });
    talk(|t| t.pc = Some(p.clone()));
    let host = i_am_host();
    if host {
        if let Ok(tr) = js::call(&p.pc, "addTransceiver", &["video".into(), js::from_j(&jo! { "direction": "sendrecv" })]) {
            let wants = talk(|t| {
                t.sender = Some(js::get(&tr, "sender"));
                t.wants
            });
            if let Some(t) = my_track().filter(|_| wants) {
                replace_track(Some(t));
            }
            tune();
        }
    }
    let q = Rc::downgrade(&p);
    let live = move || q.upgrade().filter(current);
    js::set(&p.pc, "onicecandidate", js::func(with!(live; move |e| {
        let c = js::get(&e, "candidate");
        if live().is_some() && c.is_truthy() {
            cast_peer(jo! { "k": "ice", "c": js::to_j(&c) });
        }
    })));
    js::set(&p.pc, "ontrack", js::func(with!(live; move |e| if let Some(p) = live() {
        let s = js::path(&e, "streams.0");
        let s = if s.is_truthy() { Some(s.unchecked_into()) } else { stream_of(&js::get(&e, "track").unchecked_into()) };
        p.their.replace(s);
        show();
    })));
    js::set(&p.pc, "onconnectionstatechange", js::func(move |_| if let Some(p) = live() {
        if connection(&p) != "failed" {
            return show();
        }
        hang_up();
        if i_am_host() {
            later(1500, links);
        }
    }));
    // the host always makes the offer, so the two sides never talk at the same time
    if host {
        spawn(async move {
            if let Err(e) = offer(p).await {
                js::warn("video", &e);
            }
        });
    } else {
        cast_peer(jo! { "k": "go" });
    }
}
/// About 0.7 Mbit/s and 15 pictures a second are enough to see where a dart lands.
fn tune() {
    let (Some(s), kind) = talk(|t| (t.sender.clone(), t.source.kind)) else { return };
    let Ok(p) = js::call(&s, "getParameters", &[]) else { return };
    if !js::path(&p, "encodings.0").is_object() {
        js::set(&p, "encodings", js_sys::Array::of1(&js_sys::Object::new()));
    }
    let e = js::path(&p, "encodings.0");
    js::set(&e, "maxBitrate", 700_000);
    js::set(&e, "maxFramerate", 15);
    js::set(&e, "scaleResolutionDownBy", if kind == Kind::Score { 2 } else { 1 });
    forget(js::call(&s, "setParameters", &[p]));
}
fn local_sdp(p: &Peer, kind: &str) -> J {
    jo! { "k": "sdp", "d": jo! { "type": kind, "sdp": js::path(&p.pc, "localDescription.sdp").as_string() } }
}
async fn describe(p: &Peer, make: &str) -> Result<(), JsValue> {
    let d = js::wait(js::call(&p.pc, make, &[])).await?;
    js::wait(js::call(&p.pc, "setLocalDescription", &[d])).await.map(drop)
}
async fn set_remote(p: &Peer, kind: &str, sdp: &str) -> Result<(), JsValue> {
    js::wait(js::call(&p.pc, "setRemoteDescription", &[js::from_j(&jo! { "type": kind, "sdp": sdp })])).await.map(drop)
}
async fn offer(p: Rc<Peer>) -> Result<(), JsValue> {
    if !current(&p) || p.making.replace(true) {
        return Ok(());
    }
    let r = describe(&p, "createOffer").await;
    p.making.set(false);
    if current(&p) && r.is_ok() {
        cast_peer(local_sdp(&p, "offer"));
    }
    r
}
fn hang_up() {
    let p = talk(|t| {
        t.sender = None;
        t.ice.clear();
        t.pc.take()
    });
    if let Some(p) = p {
        for k in ["onicecandidate", "ontrack", "onconnectionstatechange"] {
            js::set(&p.pc, k, JsValue::NULL);
        }
        let _ = js::call(&p.pc, "close", &[]);
    }
    if state().stream.is_some() {
        change(|s| s.stream = None);
    }
}
fn show() {
    let s = state();
    let on = peer().filter(|p| connection(p) == "connected" && s.theirs && s.watch).and_then(|p| p.their.borrow().clone());
    if on != s.stream {
        change(|s| {
            if on.is_some() {
                s.pic = None;
            }
            s.stream = on;
        });
    }
}

/// Everything here comes from the other player and is not trusted.
async fn heard(m: J) -> Result<(), JsValue> {
    let from = m["s"].text();
    if !m["s"].is_str() || from.is_empty() || from.len() > 12 {
        return Ok(());
    }
    let s = state();
    if m["k"].s() == "hi" {
        if talk(|t| t.peer != from) {
            hang_up(); // the other device was opened again
            talk(|t| t.peer = from);
        }
        let (wants, cam) = (m["watch"].yes(), m["cam"].yes());
        talk(|t| t.wants = wants);
        change(|v| {
            // both show their boards: look at each other's
            v.watch |= cam && !s.theirs && s.mine;
            v.theirs = cam;
            v.seen = true;
            if !cam {
                v.stream = None;
                v.pic = None;
            }
        });
        if m["re"].yes() {
            hello(false);
        }
        if s.mine {
            replace_track(my_track().filter(|_| wants));
        }
        links();
        show();
        return Ok(());
    }
    if talk(|t| t.peer != from || (m["to"].yes() && m["to"].s() != t.sess)) {
        return Ok(());
    }
    if m["k"].s() == "pic" && s.theirs && s.watch && m["p"].s().len() < 60000 && nd_vision::link::clean_pic(&m["p"]).is_some() {
        if s.stream.is_none() {
            change(|v| v.pic = Some(m["p"].text()));
        }
        return Ok(());
    }
    if !need() {
        return Ok(());
    }
    let host = i_am_host();
    match m["k"].s() {
        "go" if host => match peer() {
            None => links(),
            Some(p) if signaling(&p) == "have-local-offer" => cast_peer(local_sdp(&p, "offer")),
            _ => {}
        },
        "sdp" if m["d"]["sdp"].is_str() && m["d"]["sdp"].s().len() < 20000 => {
            let sdp = m["d"]["sdp"].s();
            match m["d"]["type"].s() {
                "offer" if !host => {
                    if let Some(old) = peer().and_then(|p| js::path(&p.pc, "remoteDescription.sdp").as_string()) {
                        if old == sdp {
                            return Ok(());
                        }
                        hang_up();
                    }
                    links();
                    let Some(p) = peer() else { return Ok(()) };
                    set_remote(&p, "offer", sdp).await?;
                    if !current(&p) {
                        return Ok(());
                    }
                    // answer on the line the offer brought, not on one of my own
                    let l = js_sys::Array::from(&js::call(&p.pc, "getTransceivers", &[])?);
                    if let Some(tr) = l.iter().find(|t| js::has(t, "mid")) {
                        js::set(&tr, "direction", "sendrecv");
                        let s = js::get(&tr, "sender");
                        let wants = talk(|t| {
                            t.sender = Some(s.clone());
                            t.wants
                        });
                        if let Some(t) = my_track().filter(|_| wants) {
                            let _ = js::wait(js::call(&s, "replaceTrack", &[t.into()])).await;
                        }
                    }
                    describe(&p, "createAnswer").await?;
                    if !current(&p) {
                        return Ok(());
                    }
                    tune();
                    cast_peer(local_sdp(&p, "answer"));
                }
                "answer" if host => {
                    if let Some(p) = peer().filter(|p| signaling(p) == "have-local-offer") {
                        set_remote(&p, "answer", sdp).await?;
                    }
                }
                _ => {}
            }
            for c in talk(|t| std::mem::take(&mut t.ice)) {
                add_ice(&c).await;
            }
        }
        "ice" if m["c"].is_obj() => {
            if peer().is_some_and(|p| js::get(&p.pc, "remoteDescription").is_truthy()) {
                add_ice(&m["c"]).await;
            } else {
                talk(|t| if t.ice.len() < 50 { t.ice.push(m["c"].clone()) });
            }
        }
        _ => {}
    }
    Ok(())
}
async fn add_ice(c: &J) {
    if let Some(p) = peer() {
        let _ = js::wait(js::call(&p.pc, "addIceCandidate", &[js::from_j(c)])).await;
    }
}
/// Once a second; messages can get lost.
fn tick() {
    if line().is_none() {
        return;
    }
    let (now, s) = (js::now(), state());
    if s.mine {
        spawn(pick());
    }
    if now - talk(|t| t.hello_at) > if s.seen { 15000.0 } else { 4000.0 } {
        talk(|t| t.hello_at = now);
        hello(!s.seen);
    }
    if need() && peer().is_none() {
        links();
    }
    let p = peer().filter(|p| connection(p) != "connected");
    if let Some(p) = &p {
        let d = now - p.since;
        if d > 45000.0 {
            hang_up(); // try again from the start
        } else if d > 5000.0 && d % 5000.0 < 1000.0 {
            if !i_am_host() {
                if js::get(&p.pc, "remoteDescription").is_falsy() {
                    cast_peer(jo! { "k": "go" });
                }
            } else if signaling(p) == "have-local-offer" {
                cast_peer(local_sdp(p, "offer"));
            }
        }
    }
    let direct = peer().is_some_and(|p| connection(&p) == "connected");
    let due = talk(|t| t.wants && now - t.started > DIRECT && now - t.pic_at > PIC_EVERY);
    if s.mine && !direct && due && !js::hidden() {
        if let Some(t) = my_track() {
            talk(|t| t.pic_at = now);
            spawn(send_pic(t));
        }
    }
}
async fn send_pic(track: MediaStreamTrack) {
    let eye = talk(|t| t.eye.clone()).filter(|e| e.1 == track).map(|e| e.0);
    let eye = match eye {
        Some(e) => e,
        None => {
            let v: HtmlVideoElement = js::element("video");
            v.set_muted(true);
            js::set(&v, "playsInline", true);
            v.set_src_object(stream_of(&track).as_ref());
            let _ = js::wait(js::call(&v, "play", &[])).await;
            talk(|t| t.eye = Some((v.clone(), track)));
            v
        }
    };
    let (w, h) = (f64::from(eye.video_width()), f64::from(eye.video_height()));
    if w == 0.0 {
        return;
    }
    let k = 360.0 / w.max(h);
    let (w, h) = ((w * k).round(), (h * k).round());
    let (c, g) = canvas(w as u32, h as u32);
    let _ = g.draw_image_with_html_video_element_and_dw_and_dh(&eye, 0.0, 0.0, w, h);
    let p = c.to_data_url_with_type_and_encoder_options("image/jpeg", &0.5.into()).unwrap_or_default();
    if p.len() < 60000 {
        cast_peer(jo! { "k": "pic", "p": p });
    }
}
