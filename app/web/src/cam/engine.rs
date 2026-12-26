//! The camera, the picture loop and the shared state. All pictures are worked on on this device. (js/cam/engine.js)
use super::samples::learned_h0;
use crate::cloud::{canvas, to_blob};
use crate::js;
use crate::ui::spawn;
use crate::view::*;
use nd_core::{jo, json::J, state};
use nd_vision::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{prelude::*, Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement, MediaStream, MediaStreamTrack};

/// status: off | setup | init (reading the empty board) | throw | takeout (waiting until the darts are pulled) | moved | error;
/// another device as camera: also lost | away
#[derive(Clone, PartialEq, Default, Debug)]
pub struct CamState {
    pub status: &'static str,
    pub live: bool,
    pub moving: bool,
    pub darts: i64,
    pub error: Option<&'static str>,
    pub remote: bool,
}
const OFF: CamState = CamState { status: "off", live: false, moving: false, darts: 0, error: None, remote: false };
pub enum CamEvent {
    Dart { dart: CamDart, picture: Pic, before: Option<Pic>, h0: Option<f64> },
    Better(CamDart),
    Bounce(Option<Pic>),
    Fell(i64),
    Takeout,
}
/// Another device is the camera: what the game asks of it (remote.rs)
pub struct Remote {
    pub stop: Box<dyn Fn()>,
    pub visit: Box<dyn Fn()>,
    pub pause: Box<dyn Fn(bool)>,
    pub rezero: Box<dyn Fn()>,
    pub learned: Box<dyn Fn()>,
    pub recal: Box<dyn Fn()>,
    /// my own device: its pictures may be used for learning
    pub share: bool,
}
pub struct Cal {
    pub pts: Pts,
    pub w: u32,
    pub h: u32,
    pub score: f64,
    pub pose: Pose,
    device: String,
    map: Map,
    /// the part of the picture that is needed: x y w h
    part: [f64; 4],
}
#[derive(Default)]
struct Engine {
    stream: Option<MediaStream>,
    video: Option<HtmlVideoElement>,
    cal: Option<Rc<Cal>>,
    tracker: Option<Tracker>,
    lost: Option<Pts>,
    retry_at: f64,
    odd_since: f64,
    paused: bool,
    waiting: bool,
    check: bool,
    remote: Option<Rc<Remote>>,
    /// what the camera was asked for: { zoom, torch }
    options: J,
    sending: bool,
    again: bool,
    /// The newest straightened picture, for the live view and for adding a dart by hand
    view: Option<Pic>,
    view_n: u32,
}
thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::default();
    static STATE: RefCell<CamState> = const { RefCell::new(OFF) };
    static SESSION: Cell<u32> = const { Cell::new(0) };
    static ASKS: Cell<u32> = const { Cell::new(0) };
    static CLOCK: Cell<i32> = const { Cell::new(0) };
    static RESTARTING: Cell<bool> = const { Cell::new(false) };
    /// whole frame, part of a frame, canonical picture
    static PAPER: [(HtmlCanvasElement, CanvasRenderingContext2d); 3] = [canvas(1, 1), canvas(1, 1), canvas(SIZE as u32, SIZE as u32)];
    /// The state changed
    pub static CAM: Topic = Topic::default();
    pub static CAM_EVENTS: Wire<CamEvent> = Wire::default();
    /// An option was taken (true) or refused: name, value
    pub static CAM_OPTION: Wire<(&'static str, f64, bool)> = Wire::default();
    /// The camera is about to be opened: whoever else uses it lets go.
    pub static CAM_OPENING: Topic = Topic::default();
}
/// Never call something that speaks to other parts from inside `f`.
fn eng<R>(f: impl FnOnce(&mut Engine) -> R) -> R {
    ENGINE.with_borrow_mut(f)
}
pub fn supported() -> bool {
    js::has(&js::navigator("mediaDevices"), "getUserMedia")
}
pub fn cam_state() -> CamState {
    STATE.with_borrow(CamState::clone)
}
fn change(f: impl FnOnce(&mut CamState)) {
    let mut s = cam_state();
    f(&mut s);
    if STATE.with_borrow(|o| *o != s) {
        STATE.replace(s);
        tell(&CAM);
    }
}
fn set_status(status: &'static str) {
    change(|s| s.status = status);
}
pub fn listening() -> bool {
    CAM_EVENTS.with(Wire::heard)
}
pub fn cam_video() -> Option<HtmlVideoElement> {
    eng(|e| e.video.clone())
}
pub fn cam_stream() -> Option<MediaStream> {
    eng(|e| e.stream.clone())
}
pub fn calibration() -> Option<Rc<Cal>> {
    eng(|e| if e.remote.is_some() { None } else { e.cal.clone() })
}
pub fn view_now() -> Option<Pic> {
    eng(|e| e.view.clone())
}
pub fn view_count() -> u32 {
    eng(|e| e.view_n)
}
pub fn set_view(p: Pic) {
    eng(|e| {
        e.view = Some(p);
        e.view_n += 1;
    });
}

// ---------- another device is the camera ----------
pub fn remote() -> Option<Rc<Remote>> {
    eng(|e| e.remote.clone())
}
pub fn set_remote(r: Option<Remote>) {
    if r.is_some() && cam_state().live && remote().is_none() {
        stop_camera();
    }
    let off = r.is_none();
    eng(|e| {
        e.remote = r.map(Rc::new);
        e.view = None;
    });
    if off {
        change(|s| *s = OFF);
    }
}
pub fn remote_state(new: CamState) {
    if remote().is_some() {
        change(|s| *s = new);
    }
}

// ---------- camera ----------
/// The camera is being opened right now.
pub fn opening() -> bool {
    ASKS.get() > 0
}
#[derive(Clone, PartialEq, Default)]
pub struct Zoom {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    /// The camera cannot zoom itself: the app enlarges the middle of the picture.
    pub soft: bool,
}
impl Zoom {
    /// What the camera calls "not enlarged": 1 on a phone, often 100 on a computer
    pub fn one(&self) -> f64 {
        if self.min > 10.0 { self.min } else { 1.0 }
    }
}
#[derive(Clone, PartialEq, Default)]
pub struct Opened {
    pub id: String,
    /// (id, name)
    pub cams: Vec<(String, String)>,
    pub torch: bool,
    pub zoom: Zoom,
}
/// None: closed or switched while the permission question was open
pub async fn open_camera(device: &str) -> Result<Option<Opened>, JsValue> {
    ASKS.set(ASKS.get() + 1);
    tell(&CAM_OPENING);
    let r = open_stream(device).await;
    ASKS.set(ASKS.get() - 1);
    r
}
fn new_session() -> u32 {
    SESSION.set(SESSION.get() + 1);
    SESSION.get()
}
pub async fn user_media(video: J) -> Result<MediaStream, JsValue> {
    let p = js::call(&js::navigator("mediaDevices"), "getUserMedia", &[js::from_j(&jo! { "audio": false, "video": video })]);
    Ok(js::wait(p).await?.unchecked_into())
}
pub fn first_track(s: &MediaStream) -> Option<MediaStreamTrack> {
    s.get_tracks().iter().next().map(JsCast::unchecked_into)
}
pub fn stop_stream(s: &MediaStream) {
    s.get_tracks().iter().for_each(|t| t.unchecked_into::<MediaStreamTrack>().stop());
}
/// Was the camera itself forbidden (not only its zoom)? Then asking again is pointless.
async fn blocked(e: &JsValue) -> bool {
    if error_key(e) != "cam.errDenied" {
        return false;
    }
    let p = js::call(&js::navigator("permissions"), "query", &[js::from_j(&jo! { "name": "camera" })]);
    js::wait(p).await.is_ok_and(|s| js::get(&s, "state") == "denied")
}
async fn open_stream(device: &str) -> Result<Option<Opened>, JsValue> {
    let my = new_session();
    close_stream();
    let mut want = jo! { "width": jo! { "ideal": 1920 }, "height": jo! { "ideal": 1080 }, "frameRate": jo! { "ideal": 30 } };
    if device.is_empty() {
        want.set("facingMode", jo! { "ideal": "environment" });
    } else {
        want.set("deviceId", jo! { "exact": device });
    }
    // without this right some browsers let nobody use the zoom of the camera
    let asks = js::call(&js::navigator("mediaDevices"), "getSupportedConstraints", &[]).is_ok_and(|c| js::get(&c, "zoom").is_truthy());
    let s = if asks {
        match user_media(want.clone().with("zoom", true)).await {
            Err(e) if my == SESSION.get() && !blocked(&e).await => user_media(want).await?,
            r => r?,
        }
    } else {
        user_media(want).await?
    };
    if my != SESSION.get() {
        stop_stream(&s);
        return Ok(None);
    }
    let video = cam_video().unwrap_or_else(|| {
        let v: HtmlVideoElement = js::element("video");
        v.set_muted(true);
        for (k, x) in [("playsinline", ""), ("aria-hidden", "true")] {
            let _ = v.set_attribute(k, x);
        }
        v.set_class_name("cam-src");
        v
    });
    eng(|e| {
        e.options = J::obj();
        e.stream = Some(Clone::clone(&s)); // s.clone() would be the function of the browser: a second camera stream
        e.video = Some(video.clone());
    });
    if let Some(b) = js::document().body() {
        let _ = b.append_child(&video); // iOS only keeps decoding a video that is part of the page
    }
    video.set_src_object(Some(&s));
    let start = js::call(&video, "play", &[]);
    spawn(async move { drop(js::wait(start).await) }); // without a picture this never ends
    for _ in 0..80 {
        if video.video_width() > 0 {
            break;
        }
        sleep(50).await;
    }
    if my != SESSION.get() {
        return Ok(None);
    }
    if video.video_width() == 0 {
        close_stream();
        return Err(js::from_j(&jo! { "name": "NoPicture" }));
    }
    let track = first_track(&s).ok_or("no track")?;
    listen_always(&track, "ended", move |_| {
        if cam_stream().as_ref() == Some(&s) {
            revive();
        }
    });
    if !cam_state().live {
        change(|s| {
            s.status = "setup";
            s.error = None;
        });
    }
    let ask = |k: &str| js::call(&track, k, &[]).unwrap_or(JsValue::UNDEFINED);
    let (caps, now) = (ask("getCapabilities"), js::to_j(&ask("getSettings")));
    let mut cams = vec![];
    if let Ok(l) = js::wait(js::call(&js::navigator("mediaDevices"), "enumerateDevices", &[])).await {
        let text = |d: &JsValue, k: &str| js::get(d, k).as_string().unwrap_or_default();
        cams = js_sys::Array::from(&l).iter().filter(|d| text(d, "kind") == "videoinput").map(|d| (text(&d, "deviceId"), text(&d, "label"))).collect();
    }
    // read one by one: in some engines the range is an object that JSON writes as {}
    let range = js::get(&caps, "zoom");
    let z = |k: &str| js::get(&range, k).as_f64().unwrap_or(0.0);
    let zoom = if z("max") > z("min") {
        let mut r = Zoom { min: z("min"), max: z("max"), step: if z("step") > 0.0 { z("step") } else { 0.1 }, ..Zoom::default() };
        r.max = r.max.min(5.0 * r.one());
        r.value = now["zoom"].or_no(r.one()).n();
        r
    } else {
        Zoom { min: 1.0, max: 4.0, step: 0.1, value: 1.0, soft: true }
    };
    Ok(Some(Opened { id: now["deviceId"].or_no(device).text(), cams, torch: js::get(&caps, "torch").is_truthy(), zoom }))
}
/// Light and zoom. Always sent together: what a new request leaves out goes back to normal.
pub fn cam_option(k: &'static str, v: impl Into<J>) {
    eng(|e| {
        e.options.set(k, v);
    });
    send_options(k);
}
/// One request at a time, then the newest values: a slider moves faster than a camera.
fn send_options(k: &'static str) {
    if eng(|e| {
        e.again = true;
        std::mem::replace(&mut e.sending, true)
    }) {
        return;
    }
    spawn(async move {
        while eng(|e| std::mem::take(&mut e.again)) {
            let (o, Some(t)) = (eng(|e| e.options.clone()), cam_stream().as_ref().and_then(first_track)) else { break };
            let r = js::wait(js::call(&t, "applyConstraints", &[js::from_j(&jo! { "advanced": [o.clone()] })])).await;
            if cam_stream().as_ref().and_then(first_track).as_ref() != Some(&t) {
                continue; // another camera meanwhile
            }
            for name in ["zoom", "torch"].into_iter().filter(|n| !o[*n].is_null() && (r.is_ok() || *n == k)) {
                if r.is_err() {
                    eng(|e| e.options.del(name));
                }
                say(&CAM_OPTION, &(name, if o[name].yes() { o[name].num().unwrap_or(1.0) } else { 0.0 }, r.is_ok()));
            }
            sleep(60).await;
        }
        eng(|e| e.sending = false);
    });
}
fn close_stream() {
    let (s, v) = eng(|e| (e.stream.take(), e.video.clone()));
    if let Some(s) = s {
        stop_stream(&s);
    }
    if let Some(v) = v {
        v.set_src_object(None);
        v.remove();
    }
}
/// The phone was locked or another app took the camera: open it again and check that it still sees the board.
fn revive() {
    if !cam_state().live || RESTARTING.replace(true) {
        return;
    }
    let device = eng(|e| e.cal.as_ref().map(|c| c.device.clone())).unwrap_or_default();
    let options = eng(|e| e.options.clone());
    spawn(async move {
        match open_camera(&device).await {
            Ok(None) => {}
            Ok(Some(_)) => {
                if !options.o().is_empty() {
                    eng(|e| e.options = options); // the light and the zoom it had
                    send_options("zoom");
                }
                moved();
                change(|s| s.error = None);
            }
            Err(e) => change(|s| {
                s.status = "error";
                s.error = Some(error_key(&e));
            }),
        }
        RESTARTING.set(false);
    });
}
fn moved() {
    eng(|e| {
        e.lost = None;
        e.retry_at = 0.0;
        e.odd_since = js::clock();
    });
    set_status("moved");
}
pub fn init() {
    listen_always(&js::document(), "visibilitychange", |_| {
        if js::hidden() || !cam_state().live {
            return;
        }
        match cam_stream().as_ref().and_then(first_track) {
            Some(t) if js::get(&t, "readyState") != "ended" => {
                if let Some(v) = cam_video() {
                    spawn(async move { drop(js::wait(js::call(&v, "play", &[])).await) });
                }
            }
            _ => revive(),
        }
    });
}
pub fn error_key(e: &JsValue) -> &'static str {
    match js::get(e, "name").as_string().as_deref() {
        Some("NotAllowedError" | "SecurityError") => "cam.errDenied",
        Some("NotFoundError" | "OverconstrainedError") => "cam.errNone",
        Some("NotReadableError") => "cam.errBusy",
        Some("NoPicture") => "cam.errNoPic",
        _ => "cam.errOther",
    }
}

/// A camera picture (RGBA)
pub struct Frame {
    data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}
impl Frame {
    pub fn image(&self) -> Image<'_> {
        Image { data: &self.data, w: self.w as usize, h: self.h as usize }
    }
}
fn cut(v: &HtmlVideoElement, paper: usize, [x, y, w, h]: [f64; 4]) -> Option<Frame> {
    PAPER.with(|p| {
        let (c, g) = &p[paper];
        let (cw, ch) = (w as u32, h as u32);
        if c.width() != cw || c.height() != ch {
            c.set_width(cw);
            c.set_height(ch);
        }
        g.draw_image_with_html_video_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(v, x, y, w, h, 0.0, 0.0, w, h).ok()?;
        Some(Frame { data: g.get_image_data(0.0, 0.0, w, h).ok()?.data().0, w: cw, h: ch })
    })
}
/// One complete camera frame
pub fn grab() -> Option<Frame> {
    grab_middle(1.0).map(|f| f.0)
}
/// Did the camera stop for good (unplugged, taken by the system)?
pub fn camera_gone() -> bool {
    cam_stream().as_ref().and_then(first_track).is_none_or(|t| js::get(&t, "readyState") == "ended")
}
/// A picture that is black all over: the cover is closed, or another program keeps the camera.
pub fn black(f: &Frame) -> bool {
    let (mut n, mut max) = (0u32, 0u8);
    for p in f.data.chunks_exact(4).step_by(997) {
        n += 1;
        max = max.max(p[0]).max(p[1]).max(p[2]);
    }
    n > 0 && max < 16
}
/// The middle of the camera frame, `zoom` times smaller than all of it, and where it begins
pub fn grab_middle(zoom: f64) -> Option<(Frame, (f64, f64))> {
    let v = cam_video().filter(|v| v.video_width() > 0)?;
    let (w, h) = (f64::from(v.video_width()), f64::from(v.video_height()));
    let (x, y) = ((w * (1.0 - 1.0 / zoom) / 2.0).floor(), (h * (1.0 - 1.0 / zoom) / 2.0).floor());
    cut(&v, 0, [x, y, w - 2.0 * x, h - 2.0 * y]).map(|f| (f, (x, y)))
}

// ---------- scoring ----------
fn calibrate(pts: Pts, w: u32, h: u32, score: f64, device: String, img: Option<&Frame>) -> Option<Rc<Cal>> {
    let m = from_corners(&pts)?;
    let bend = img.and_then(|i| find_bend(&warp(&i.image(), &build_map(&m, None), 0.0, 0.0)));
    let map = build_map(&m, bend.as_ref());
    let b = map.bounds;
    let (x, y) = (b[0].max(0.0), b[1].max(0.0));
    let part = [x, y, (b[2].min(w.into()) - x).max(2.0), (b[3].min(h.into()) - y).max(2.0)];
    let c = Rc::new(Cal { pts, w, h, score, device, pose: camera_pose(&m, w as usize, h as usize), map, part });
    eng(|e| e.cal = Some(c.clone()));
    Some(c)
}
pub fn start_scoring(pts: Pts, w: u32, h: u32, device: &str) {
    let img = grab();
    let score = img.as_ref().map_or(0.0, |i| score_corners(&i.image(), &pts));
    let Some(c) = calibrate(pts, w, h, score, device.into(), img.as_ref()) else { return };
    eng(|e| {
        e.tracker = Some(Tracker::new(Some(c.pose), learned_h0()));
        e.waiting = false;
        e.paused = false;
        e.view = None;
        e.check = false;
        e.lost = None;
        e.odd_since = 0.0;
    });
    let l: J = pts.iter().map(|p| jo! { "x": p.0, "y": p.1 }).collect();
    state::update(|s| {
        s.at("settings").set("camCal", jo! { "pts": l, "w": w, "h": h });
    });
    change(|s| *s = CamState { status: "init", live: true, ..OFF });
    stop_later(CLOCK.get());
    run();
}
pub fn stop_camera() {
    if let Some(r) = remote() {
        return (r.stop)();
    }
    new_session();
    stop_later(CLOCK.get());
    close_stream();
    eng(|e| {
        e.tracker = None;
        e.view = None;
        e.cal = None;
    });
    change(|s| *s = OFF);
}
/// Bot's turn: keep the picture, do not count.
pub fn pause_cam(v: bool) {
    match remote() {
        Some(r) => (r.pause)(v),
        None => eng(|e| e.paused = v),
    }
}
fn on_board() -> usize {
    eng(|e| e.tracker.as_ref().map_or(0, Tracker::count))
}
/// The visit is entered. Darts still in the board must be pulled before the next player's darts count.
pub fn visit_done() {
    if let Some(r) = remote() {
        return (r.visit)();
    }
    if on_board() > 0 {
        eng(|e| e.waiting = true);
        set_status("takeout");
    }
}
/// "The board is empty now": read the empty board again.
pub fn rezero() {
    if let Some(r) = remote() {
        return (r.rezero)();
    }
    let there = eng(|e| {
        e.waiting = false;
        e.lost = None;
        e.tracker.as_mut().map(Tracker::reset).is_some()
    });
    if there {
        change(|s| {
            s.status = "init";
            s.darts = 0;
        });
    }
}
/// The straightened empty board, for training pictures
pub fn empty_board() -> Option<Pic> {
    eng(|e| e.tracker.as_ref().and_then(Tracker::empty_board))
}
/// What the darts so far taught about the length of the points (None: as learned on this device)
pub fn set_learned(v: Option<f64>) {
    if let Some(r) = remote() {
        return (r.learned)();
    }
    let v = v.unwrap_or_else(learned_h0);
    eng(|e| {
        if let Some(t) = &mut e.tracker {
            t.h0 = v;
        }
    });
}

fn run() {
    let t0 = js::clock();
    tick();
    if cam_state().live {
        let moving = eng(|e| e.tracker.as_ref().is_some_and(|t| t.moving));
        let ms = if moving { 50.0 } else { 100.0 } - (js::clock() - t0);
        CLOCK.set(later(ms.max(25.0) as i32, run));
    }
}
fn straight(cal: &Cal, v: &HtmlVideoElement) -> Option<Pic> {
    let f = cut(v, 1, cal.part)?;
    Some(warp(&f.image(), &cal.map, cal.part[0], cal.part[1]))
}
fn tick() {
    let (Some(cal), Some(v), true) = eng(|e| (e.cal.clone(), e.video.clone(), e.tracker.is_some())) else { return };
    let status = cam_state().status;
    if v.video_width() == 0 || js::hidden() || status == "error" {
        return;
    }
    if v.video_width() != cal.w || v.video_height() != cal.h {
        set_status("moved"); // phone turned
        return retry(&cal, &v);
    }
    let Some(pic) = straight(&cal, &v) else { return };
    set_view(pic.clone());
    if status == "moved" {
        return retry(&cal, &v);
    }
    if eng(|e| e.paused) {
        return;
    }
    let events = eng(|e| e.tracker.as_mut().map(|t| t.feed(&pic, js::clock()))).unwrap_or_default();
    for ev in events {
        let (waiting, left) = (eng(|e| e.waiting), on_board());
        match ev {
            Event::Ready => set_status("throw"),
            Event::Moved => return moved(),
            Event::Odd => eng(|e| e.check = true),
            Event::Dart { dart, picture, before } if !waiting => say(&CAM_EVENTS, &CamEvent::Dart { dart, picture, before: Some(before), h0: None }),
            Event::Better { dart, .. } if !waiting => say(&CAM_EVENTS, &CamEvent::Better(dart)),
            Event::Bounce(p) if !waiting => say(&CAM_EVENTS, &CamEvent::Bounce(Some(p))),
            Event::Fell(id) if !waiting => say(&CAM_EVENTS, &CamEvent::Fell(id)),
            Event::Takeout => pulled(true),
            Event::Fell(_) if left == 0 => pulled(true),
            _ => {}
        }
    }
    // measuring again takes a moment: only while nothing happens in front of the board
    if eng(|e| e.check && e.tracker.as_ref().is_some_and(Tracker::calm)) {
        eng(|e| e.check = false);
        drift(&cal, &v);
    }
    if let Some((moving, darts)) = eng(|e| e.tracker.as_ref().map(|t| (t.moving, t.count()))) {
        change(|s| {
            s.moving = moving;
            s.darts = darts as i64;
        });
    }
}
fn pulled(check: bool) {
    eng(|e| {
        e.waiting = false;
        e.check |= check;
    });
    set_status("throw");
    say(&CAM_EVENTS, &CamEvent::Takeout);
}

/// Now and then: follow tiny movements of the tripod so the calibration stays exact all evening. Nobody notices it.
fn drift(cal: &Cal, v: &HtmlVideoElement) {
    if cal.score < 0.6 {
        return; // unusual board colours: the automatic fit cannot be trusted
    }
    let Some(img) = grab() else { return };
    let r = snap_corners(&img.image(), &cal.pts, &[3.0, 1.5, 0.6, 0.3]);
    let mm = fit_shift(&cal.pts, &r.pts);
    if mm > 0.8 && mm < 25.0 && r.score > cal.score * 0.85 {
        let Some(c) = calibrate(r.pts, cal.w, cal.h, cal.score, cal.device.clone(), Some(&img)) else { return };
        if let Some(p) = straight(&c, v) {
            eng(|e| {
                e.view = Some(p.clone());
                if let Some(t) = &mut e.tracker {
                    t.follow(&p, c.pose);
                }
            });
        }
    }
}
/// The camera was bumped, turned or knocked over: look for the board again until the picture is steady, then go on by itself.
/// The straightened board looks the same from the new place, so the stored empty board and the darts in it stay known.
fn retry(cal: &Cal, v: &HtmlVideoElement) {
    let now = js::clock();
    if now < eng(|e| e.retry_at) {
        return;
    }
    eng(|e| e.retry_at = now + 350.0);
    let Some(img) = grab() else { return };
    let (i, lost) = (img.image(), eng(|e| e.lost));
    let mut r = None;
    if img.w == cal.w && img.h == cal.h {
        r = Some(snap_corners(&i, &lost.unwrap_or(cal.pts), &[6.0, 3.0, 1.5, 0.6, 0.3])).filter(|r| r.score >= cal.score * 0.8);
    }
    if r.is_none() {
        r = find_board(&i).filter(|f| f.score > 0.5 && valid_corners(&f.pts, i.w, i.h)).map(|f| snap_corners(&i, &f.pts, &STEPS));
    }
    let r = r.filter(|r| r.score >= f64::min(0.5, cal.score * 0.7));
    eng(|e| e.lost = r.map(|r| r.pts));
    let Some(r) = r.filter(|r| lost.is_some_and(|l| fit_shift(&l, &r.pts) < 1.2)) else { return };
    let Some(c) = calibrate(r.pts, img.w, img.h, r.score, cal.device.clone(), Some(&img)) else { return };
    let Some(p) = straight(&c, v) else { return };
    let what = eng(|e| {
        e.view = Some(p.clone());
        e.tracker.as_mut().map(|t| t.rebase(&p, c.pose))
    });
    match what {
        None => {}
        Some(Rebased::Unknown) => {
            if cam_state().status != "moved" {
                return moved();
            }
            // other light for good and no darts known: take the board as it is. With darts in it the player empties it first.
            if on_board() == 0 && js::clock() - eng(|e| e.odd_since) > 6000.0 {
                eng(|e| {
                    e.waiting = false;
                    e.tracker.as_mut().map(Tracker::reset)
                });
                set_status("init");
            }
        }
        Some(Rebased::Pulled) => {
            eng(|e| e.lost = None);
            pulled(false);
        }
        Some(w) => {
            let status = eng(|e| {
                e.lost = None;
                e.waiting &= w != Rebased::Empty;
                match e.tracker.as_ref().and_then(Tracker::empty_board) {
                    None => "init",
                    Some(_) if e.waiting => "takeout",
                    Some(_) => "throw",
                }
            });
            set_status(status);
        }
    }
}

// ---------- drawing ----------
/// Straightened picture -> canvas. x, y, span: which part of the board, in mm
pub fn paint(rgb: &[u8], c: &HtmlCanvasElement, x: f64, y: f64, span: f64) {
    let mut d = vec![255; N * 4];
    d.as_chunks_mut::<4>().0.iter_mut().zip(rgb.as_chunks::<3>().0).for_each(|(o, i)| o[..3].copy_from_slice(i));
    let Ok(im) = web_sys::ImageData::new_with_u8_clamped_array(Clamped(&d), SIZE as u32) else { return };
    let Some(g) = c.get_context("2d").ok().flatten().map(JsCast::unchecked_into::<CanvasRenderingContext2d>) else { return };
    let (w, h) = (f64::from(c.width()), f64::from(c.height()));
    g.set_fill_style_str("#111");
    g.fill_rect(0.0, 0.0, w, h);
    PAPER.with(|p| {
        let _ = p[2].1.put_image_data(&im, 0.0, 0.0);
        let _ = g.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&p[2].0, x - span + EXT, EXT - y - span, span * 2.0, span * 2.0, 0.0, 0.0, w, h);
    });
}
pub async fn to_jpeg(rgb: &[u8], quality: f64) -> JsValue {
    let (c, _) = canvas(SIZE as u32, SIZE as u32);
    paint(rgb, &c, 0.0, 0.0, EXT);
    to_blob(&c, quality).await
}
/// Training picture: the board before the dart (left) and with the dart (right), so the difference can be learned from
pub async fn to_jpeg_pair(before: &[u8], after: &[u8]) -> JsValue {
    let s = SIZE as u32;
    let ((c, g), (one, _)) = (canvas(s * 2, s), canvas(s, s));
    for (i, p) in [before, after].into_iter().enumerate() {
        paint(p, &one, 0.0, 0.0, EXT);
        let _ = g.draw_image_with_html_canvas_element(&one, (i * SIZE) as f64, 0.0);
    }
    // the server takes at most 256 KB
    let mut q = 0.85;
    loop {
        let b = to_blob(&c, q).await;
        if q <= 0.4 || js::get(&b, "size").as_f64().unwrap_or(0.0) <= 250_000.0 {
            return b;
        }
        q -= 0.12;
    }
}
