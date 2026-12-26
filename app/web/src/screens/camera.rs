//! Camera scoring: the setup, the panel shown during a game and the "where did it land?" dialog. (js/screens/camera.js)
use super::camlink::choose_camera;
use crate::cam::engine::{self as cam, CamEvent, CAM, CAM_EVENTS};
use crate::cam::remote::game_open;
use crate::cam::samples::{flush, learn, learned_h0, load_prior, Lesson};
use crate::js;
use crate::ui::*;
use crate::view::*;
use nd_core::darts::{r, segment_at, Dart, BOARD_ORDER, MISS};
use nd_core::i18n::{t, tv};
use nd_core::state;
use nd_vision::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::f64::consts::PI;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{CanvasRenderingContext2d as G, HtmlCanvasElement};
use yew::prelude::*;

pub fn label_of(d: &Dart) -> String {
    if d.n == 0 { t("game.miss").into() } else { d.label() }
}

// ---------- drawing ----------
fn paper(c: &HtmlCanvasElement) -> Option<G> {
    c.get_context("2d").ok()??.dyn_into().ok()
}
fn ratio() -> f64 {
    js::window().device_pixel_ratio().clamp(0.5, 2.0)
}
/// As many pixels as the canvas has on the screen
fn fit(c: &HtmlCanvasElement) -> f64 {
    let (b, k) = (c.get_bounding_client_rect(), ratio());
    let px = |v: f64| (v * k).round().max(2.0) as u32;
    let (w, h) = (px(b.width()), px(b.height()));
    if c.width() != w || c.height() != h {
        c.set_width(w);
        c.set_height(h);
    }
    k
}
fn size(c: &HtmlCanvasElement) -> P {
    (c.width().into(), c.height().into())
}
fn dot(g: &G, x: f64, y: f64, r: f64) {
    g.begin_path();
    let _ = g.arc(x, y, r, 0.0, 7.0);
}
/// The wires of the board. at: board (mm) -> canvas
fn wires(g: &G, at: impl Fn(f64, f64) -> P, color: &str, width: f64, numbers: f64) {
    let ray = |a: f64, r: f64| at((a * PI / 180.0).sin() * r, (a * PI / 180.0).cos() * r);
    let path = || {
        g.begin_path();
        for r in [r::BULL, r::OUTER_BULL, r::TREBLE_IN, r::TREBLE_OUT, r::DOUBLE_IN, r::DOUBLE_OUT] {
            for a in 0..=60 {
                let p = ray(f64::from(a) * 6.0, r);
                if a > 0 { g.line_to(p.0, p.1) } else { g.move_to(p.0, p.1) }
            }
        }
        for i in 0..20 {
            let a = f64::from(i) * 18.0 + 9.0;
            let (p, q) = (ray(a, r::OUTER_BULL), ray(a, r::DOUBLE_OUT));
            g.move_to(p.0, p.1);
            g.line_to(q.0, q.1);
        }
        g.stroke();
    };
    g.set_line_join("round");
    for (c, w) in [("rgba(0,0,0,.55)", width * 2.0), (color, width)] {
        g.set_stroke_style_str(c);
        g.set_line_width(w);
        path();
    }
    if numbers > 0.0 {
        g.set_font(&format!("800 {numbers}px \"Roboto Flex\", sans-serif"));
        g.set_text_align("center");
        g.set_text_baseline("middle");
        for (i, n) in BOARD_ORDER.iter().enumerate() {
            let p = ray(i as f64 * 18.0, 195.0);
            g.set_line_width(numbers / 4.0);
            g.set_stroke_style_str("rgba(0,0,0,.8)");
            let _ = g.stroke_text(&n.to_string(), p.0, p.1);
            g.set_fill_style_str(if *n == 20 { "#fff" } else { color });
            let _ = g.fill_text(&n.to_string(), p.0, p.1);
        }
    }
}
/// Run `f` before every picture the screen shows, until it says false.
pub fn frames(f: impl Fn() -> bool + 'static) {
    fn next(f: Rc<dyn Fn() -> bool>) {
        let again = Closure::once_into_js(move || if f() { next(f) });
        let _ = js::window().request_animation_frame(again.unchecked_ref());
    }
    next(Rc::new(f));
}
/// The straightened live picture on a square canvas; `more` draws on top.
pub fn live_view(c: Cx, r: &NodeRef, ms: i32, more: impl Fn(&G, f64, f64) + 'static) {
    let (r, last) = (r.clone(), Cell::new(0));
    c.every(ms, move || {
        let (Some(el), Some(v)) = (r.cast::<HtmlCanvasElement>(), cam::view_now()) else { return };
        if last.get() == cam::view_count() || js::hidden() {
            return;
        }
        last.set(cam::view_count());
        let k = fit(&el);
        cam::paint(&v, &el, 0.0, 0.0, SPAN);
        if let Some(g) = paper(&el) {
            more(&g, k, size(&el).0 / (SPAN * 2.0));
        }
    });
}
const SPAN: f64 = 215.0;
fn at_pointer(c: &HtmlCanvasElement, e: &PointerEvent) -> (P, P) {
    let b = c.get_bounding_client_rect();
    let (x, y) = js::pointer(e);
    ((x - b.left(), y - b.top()), (b.width(), b.height()))
}
fn far(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

// ---------- setup ----------
fn place_pic() -> Html {
    html! { <svg class="cam-pic" viewBox="0 0 320 150" aria-hidden="true">
        <rect x="18" y="14" width="8" height="122" rx="4" class="wall" /><rect x="26" y="32" width="12" height="86" rx="4" class="board" />
        <path d="M38 75 L150 128 L170 96 Z" class="beam" /><g transform="rotate(27 164 116)"><rect x="150" y="98" width="14" height="38" rx="4" class="phone" /></g>
        <path d="M38 75 H300" class="dash" /><path d="M96 75 A58 58 0 0 1 91 99" class="arc" />
        <circle cx="286" cy="62" r="9" class="man" /><path d="M286 74 v34 M286 84 l-22 -8 M286 108 l-9 26 M286 108 l9 26" class="manl" />
        <text x="112" y="93">{"20–45°"}</text><text x="182" y="132">{"60–120 cm"}</text></svg> }
}
const STEADY: i32 = 6; // looks in a row without movement (about two seconds) before the camera starts by itself

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Intro,
    Aim,
    Fit,
}
/// The memory of the setup that is not drawn as HTML
#[derive(Default)]
struct Hand {
    pts: Cell<Option<Pts>>,
    /// where the lines are drawn while they glide to the board
    shown: Cell<Option<Pts>>,
    score: Cell<f64>,
    hits: Cell<i32>,
    /// close-up of the board: middle and radius
    focus: Cell<Option<(P, f64)>>,
    zoomed: Cell<bool>,
    /// the zoom the picture has now (the camera may be behind the slider)
    at: Cell<f64>,
    started: Cell<bool>,
    drag: Cell<Option<usize>>,
    last: Cell<P>,
    /// size of the picture when it was looked at last: a phone that is turned swaps it
    dim: Cell<Option<P>>,
    turns: Cell<u32>,
    /// scale and offset of the picture on the canvas, size of the picture
    place: Cell<Option<(f64, P, P)>>,
}
#[derive(Clone, Copy)]
struct Wizard {
    step: Sig<Step>,
    info: Sig<Option<cam::Opened>>,
    err: Sig<Option<&'static str>>,
    busy: Sig<bool>,
    /// the angle of the board that was found
    found: Sig<Option<f64>>,
    torch: Sig<bool>,
    zoom: Sig<f64>,
    /// the camera is on, but its picture is black
    dark: Sig<bool>,
    /// the board is only a few pixels: rings get mixed up
    small: Sig<bool>,
    hold: Sig<i32>,
    h: &'static Hand,
    close: Close<()>,
}
fn video_size() -> Option<P> {
    cam::cam_video().filter(|v| v.video_width() > 0).map(|v| (v.video_width().into(), v.video_height().into()))
}
fn valid(p: &Pts, (w, h): P) -> bool {
    valid_corners(p, w as usize, h as usize)
}
impl Wizard {
    fn lose(&self) {
        self.h.hits.set(0);
        self.h.pts.set(None);
        self.found.set(None);
        self.hold.set(0);
    }
    fn open(self, id: String) {
        spawn(async move {
            self.busy.set(true);
            self.err.set(None);
            self.lose();
            self.h.zoomed.set(false);
            self.h.shown.set(None);
            self.h.dim.set(None);
            self.dark.set(false);
            match cam::open_camera(&id).await {
                Ok(Some(i)) => {
                    self.zoom.set(i.zoom.value);
                    self.h.at.set(if i.zoom.value > 0.0 { i.zoom.value } else { i.zoom.one() });
                    self.info.set(Some(i));
                    self.torch.set(false);
                    self.step.set(Step::Aim);
                    if state::setting("camSeen").no() {
                        state::update(|s| {
                            s.at("settings").set("camSeen", true);
                        });
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.err.set(Some(cam::error_key(&e)));
                    self.step.set(Step::Intro);
                }
            }
            self.busy.set(false);
        });
    }
    /// A board that looks small is brought closer with the zoom of the camera: more detail, more exact tips.
    fn closer(&self, p: &Pts, (w, h): P) -> bool {
        let (Some(z), Some(m)) = (self.info.get().map(|i| i.zoom).filter(|z| !z.soft), from_corners(p)) else { return false };
        if self.h.zoomed.replace(true) {
            return false;
        }
        let k = (0..12).fold(9.0f64, |k, a| {
            let a = f64::from(a) * 0.5236;
            let q = project(&m, a.sin() * 250.0, a.cos() * 250.0);
            k.min(w * 0.49 / (q.0 - w / 2.0).abs()).min(h * 0.49 / (q.1 - h / 2.0).abs())
        });
        let now = if z.value > 0.0 { z.value } else { z.one() };
        let v = z.max.min(3.0 * z.one()).min(now * k);
        if v < now * 1.2 {
            return false;
        }
        self.set_zoom(v);
        true
    }
    fn set_zoom(&self, v: f64) {
        self.zoom.set(v);
        if !self.info.with(|i| i.as_ref().is_some_and(|i| i.zoom.soft)) {
            cam::cam_option("zoom", v);
        }
    }
    /// The camera answered: points set by hand move with the picture; a zoom it refuses is done by the app.
    fn answered(&self, (k, v, ok): (&str, f64, bool)) {
        let (h, soft) = (self.h, self.info.with(|i| i.as_ref().is_none_or(|i| i.zoom.soft)));
        match (k, ok) {
            ("zoom", true) if v > 0.0 && !soft => {
                let by = v / h.at.replace(v);
                if let (Step::Fit, Some(p), Some((w, ht))) = (self.step.get(), h.pts.get(), video_size()) {
                    let to = |q: P| (w / 2.0 + (q.0 - w / 2.0) * by, ht / 2.0 + (q.1 - ht / 2.0) * by);
                    let p = p.map(to);
                    if valid(&p, (w, ht)) {
                        h.pts.set(Some(p));
                        h.focus.set(h.focus.get().map(|(m, r)| (to(m), r * by)));
                    }
                }
            }
            ("zoom", false) if !soft => {
                let v = (v / h.at.get().max(0.01)).clamp(1.0, 4.0);
                self.info.upd(|i| if let Some(i) = i {
                    i.zoom = cam::Zoom { min: 1.0, max: 4.0, step: 0.1, value: 1.0, soft: true };
                });
                h.hits.set(0);
                self.zoom.set(v);
            }
            ("torch", false) => self.torch.set(false),
            _ => {}
        }
    }
    /// The slider: the board is not taken while a finger is still on it.
    fn slide(&self, v: f64) {
        let h = self.h;
        h.hits.set(0);
        h.zoomed.set(true);
        self.hold.set(0);
        if let Some((m, _)) = h.focus.get().filter(|_| self.step.get() == Step::Fit && self.info.with(|i| i.as_ref().is_some_and(|i| i.zoom.soft))) {
            h.focus.set(Some((m, f64::INFINITY))); // the slider decides instead of the close-up
        }
        self.set_zoom(v);
    }
    /// How much the app itself enlarges the picture (1: the camera does it)
    fn enlarged(&self) -> f64 {
        if self.info.with(|i| i.as_ref().is_some_and(|i| i.zoom.soft)) { self.zoom.get().max(1.0) } else { 1.0 }
    }
    /// Hands-free: look for the board, wait until the phone is let go and stands still, start. Any movement starts the wait again.
    fn look(&self) {
        let h = self.h;
        if self.step.get() == Step::Intro || self.info.with(Option::is_none) || h.started.get() || self.busy.get() {
            return;
        }
        if cam::camera_gone() {
            // say it and offer to open it again, instead of a picture that stands still
            cam::stop_camera();
            self.lose();
            self.info.set(None);
            self.err.set(Some("cam.errNoPic"));
            return self.step.set(Step::Intro);
        }
        let Some(dim) = video_size() else { return };
        if h.dim.replace(Some(dim)).is_some_and(|d| d != dim) {
            self.lose(); // the phone was turned: the points belong to the old picture
            if self.step.get() == Step::Fit {
                self.manual();
            }
        }
        if self.step.get() != Step::Aim {
            return;
        }
        // a board far away is only a few pixels in the search: every other look goes closer to the middle
        let near = if h.pts.get().is_none() && h.turns.replace(h.turns.get() + 1) % 2 == 1 { 2.0 } else { 1.0 };
        let Some((img, from)) = cam::grab_middle(self.enlarged() * near) else { return };
        if near == 1.0 {
            self.dark.set(cam::black(&img));
        }
        let im = img.image();
        let part = (f64::from(img.w), f64::from(img.h));
        let old = h.pts.get().map(|p| p.map(|q| (q.0 - from.0, q.1 - from.1)));
        let r = old.map(|p| snap_corners(&im, &p, &[4.0, 2.0, 1.0, 0.4])).filter(|r| r.score >= f64::max(0.5, h.score.get() * 0.88));
        let r = r.or_else(|| find_board(&im).filter(|f| f.score > 0.5 && valid(&f.pts, part)).map(|f| snap_corners(&im, &f.pts, &STEPS)));
        let Some(r) = r.filter(|r| valid(&r.pts, part)) else { return self.lose() };
        // a small board: one pixel is more than the usual 1.6 mm
        let still = old.is_some_and(|p| fit_shift(&p, &r.pts) < f64::max(1.6, 170.0 / (far(r.pts[0], r.pts[2]) / 2.0)));
        let pts = r.pts.map(|q| (q.0 + from.0, q.1 + from.1)); // in the complete picture, as the scoring needs them
        let Some(m) = from_corners(&pts) else { return self.lose() };
        h.score.set(r.score);
        h.pts.set(Some(pts));
        h.hits.set(if still && r.score > 0.55 { h.hits.get() + 1 } else { 0 });
        if h.hits.get() == 2 && self.closer(&pts, dim) {
            h.hits.set(0);
            h.pts.set(None);
        }
        self.small.set(far(pts[0], pts[2]) < 200.0);
        self.found.set(Some(camera_pose(&m, dim.0 as usize, dim.1 as usize).angle));
        self.hold.set(h.hits.get());
        if h.hits.get() >= STEADY {
            self.begin();
        }
    }
    fn begin(&self) {
        if self.h.started.get() {
            return;
        }
        let Some(dim) = video_size() else { return snack(t("cam.errNoPic")) };
        let Some(p) = self.h.pts.get() else { return snack(t("cam.badFit")) };
        if !valid(&p, dim) {
            return snack(t("cam.badFit"));
        }
        self.h.started.set(true);
        haptic(40);
        // the hint of the setup is gone as soon as it starts: say it once more when most darts would be missed
        match self.found.get().filter(|a| *a < 15.0) {
            Some(a) => snack(tv("cam.angleFlat", &[("n", &a.round())])),
            None => snack(t("cam.started")),
        }
        cam::start_scoring(p, dim.0 as u32, dim.1 as u32, &self.info.get().map(|i| i.id).unwrap_or_default());
        self.close.with(());
    }
    fn manual(&self) {
        let (h, Some((w, ht))) = (self.h, video_size()) else { return snack(t("cam.errNoPic")) };
        if let Some(p) = h.pts.get() {
            let m = (p.iter().map(|q| q.0).sum::<f64>() / 4.0, p.iter().map(|q| q.1).sum::<f64>() / 4.0);
            h.focus.set(Some((m, p.iter().map(|q| far(*q, m)).fold(0.0, f64::max))));
        } else {
            // nothing found yet: the last setup or a guess, on the whole picture
            let (c, q) = (state::setting("camCal"), w.min(ht) * 0.32 / self.enlarged() / r::DOUBLE_OUT);
            let saved: Option<Pts> = (c["w"].n() == w && c["h"].n() == ht).then(|| c["pts"].a().iter().map(|p| (p["x"].n(), p["y"].n())).collect::<Vec<P>>()).and_then(|l| l.try_into().ok());
            h.pts.set(Some(saved.filter(|p| valid(p, (w, ht))).unwrap_or_else(|| cal_points().map(|p| (w / 2.0 + p.0 * q, ht / 2.0 - p.1 * q)))));
            h.focus.set(None);
        }
        self.step.set(Step::Fit);
    }
    fn auto(&self) {
        let (Some(img), Some(p)) = (cam::grab(), self.h.pts.get()) else { return };
        let im = img.image();
        let r = snap_corners(&im, &p, &[10.0, 5.0, 2.5, 1.0, 0.4, 0.15]);
        let new = if r.score > score_corners(&im, &p) - 0.02 && r.score > 0.4 { Some(r) } else { find_board(&im).filter(|f| f.score > 0.5).map(|f| snap_corners(&im, &f.pts, &STEPS)) };
        match new {
            Some(r) => {
                self.h.pts.set(Some(r.pts));
                haptic(15);
                snack(t("cam.snapped"));
            }
            None => snack(t("cam.snapFail")),
        }
    }
    fn turn(&self, n: f64) {
        self.h.pts.set(self.h.pts.get().map(|p| rotate_corners(&p, n)));
    }
    fn flip(self) {
        if let Some(i) = self.info.get() {
            let k = i.cams.iter().position(|c| c.0 == i.id).map_or(0, |k| k + 1) % i.cams.len().max(1);
            self.open(i.cams[k].0.clone());
        }
    }
    /// Live picture with the wires on top
    fn draw(&self, c: &HtmlCanvasElement, loupe: Option<HtmlCanvasElement>) {
        let (h, Some(v), Some((vw, vh)), Some(g)) = (self.h, cam::cam_video(), video_size(), paper(c)) else { return };
        let (k, fitting) = (fit(c), self.step.get() == Step::Fit);
        let (cw, ch) = size(c);
        let mut z = (cw / vw).min(ch / vh) * self.enlarged();
        let (mut ox, mut oy) = ((cw - vw * z) / 2.0, (ch - vh * z) / 2.0);
        if let Some((m, r)) = h.focus.get().filter(|_| fitting) {
            z = z.max(cw.min(ch) / (r * 2.7));
            (ox, oy) = (cw / 2.0 - m.0 * z, ch / 2.0 - m.1 * z);
        }
        h.place.set(Some((z / k, (ox / k, oy / k), (vw, vh))));
        g.set_fill_style_str("#000");
        g.fill_rect(0.0, 0.0, cw, ch);
        let _ = g.draw_image_with_html_video_element_and_dw_and_dh(&v, ox, oy, vw * z, vh * z);
        let Some(mut p) = h.pts.get() else { return h.shown.set(None) };
        if !fitting {
            // the lines glide to the board instead of jumping from fit to fit
            if let Some(o) = h.shown.get().filter(|o| far(o[0], p[0]) <= vw * 0.08) {
                p = std::array::from_fn(|i| (o[i].0 + (p[i].0 - o[i].0) * 0.12, o[i].1 + (p[i].1 - o[i].1) * 0.12));
            }
            h.shown.set(Some(p));
        }
        let Some(m) = from_corners(&p) else { return };
        let on = |q: P| (ox + (q.0 + 0.5) * z, oy + (q.1 + 0.5) * z);
        let at = |x, y| on(project(&m, x, y));
        let radius = far(at(0.0, 0.0), at(0.0, 170.0));
        wires(&g, at, if !fitting && h.hits.get() > 1 { "#5be37d" } else { "#ffd54a" }, 1.2 * k, (9.0 * k).max(radius * 0.12));
        if !fitting {
            return;
        }
        for (i, q) in p.iter().enumerate() {
            let q = on(*q);
            dot(&g, q.0, q.1, if h.drag.get() == Some(i) { 20.0 } else { 14.0 } * k);
            g.set_line_width(3.0 * k);
            g.set_stroke_style_str("#fff");
            g.stroke();
            g.set_fill_style_str("rgba(255,140,40,.35)");
            g.fill();
            dot(&g, q.0, q.1, 2.2 * k);
            g.set_fill_style_str("#fff");
            g.fill();
        }
        // magnifying glass
        let (Some(l), Some(i)) = (loupe, h.drag.get()) else { return };
        let (kk, Some(g)) = (fit(&l), paper(&l)) else { return };
        let ((w, hh), q) = (size(&l), p[i]);
        let span = f64::max(24.0, radius / z * 0.16);
        let zz = w / (span * 2.0);
        g.set_fill_style_str("#000");
        g.fill_rect(0.0, 0.0, w, hh);
        let _ = g.draw_image_with_html_video_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&v, q.0 - span, q.1 - span, span * 2.0, span * 2.0, 0.0, 0.0, w, hh);
        wires(&g, |x, y| {
            let m = project(&m, x, y);
            ((m.0 - q.0 + span) * zz, (m.1 - q.1 + span) * zz)
        }, "#ffd54a", 1.3 * kk, 0.0);
        g.set_stroke_style_str("#fff");
        g.set_line_width(kk);
        g.begin_path();
        g.move_to(w / 2.0, 0.0);
        g.line_to(w / 2.0, hh);
        g.move_to(0.0, hh / 2.0);
        g.line_to(w, hh / 2.0);
        g.stroke();
    }
    /// Dragging: the finger does not cover the point, it moves by the same distance.
    fn down(&self, m: P) -> bool {
        let (h, Some(p), Some((z, o, _))) = (self.h, self.h.pts.get(), self.h.place.get()) else { return false };
        if self.step.get() != Step::Fit {
            return false;
        }
        let d = p.map(|q| far((o.0 + q.0 * z, o.1 + q.1 * z), m));
        let Some(i) = (0..4).min_by(|a, b| d[*a].total_cmp(&d[*b])).filter(|i| d[*i] <= 90.0) else { return false };
        h.drag.set(Some(i));
        h.last.set(m);
        haptic(8);
        true
    }
    fn drag(&self, m: P) {
        let (h, Some(i), Some(mut p), Some((z, _, dim))) = (self.h, self.h.drag.get(), self.h.pts.get(), self.h.place.get()) else { return };
        let l = h.last.replace(m);
        let sp = if far(m, l) < 3.0 { 0.5 } else { 1.0 }; // slow finger = fine movement
        p[i] = (p[i].0 + (m.0 - l.0) / z * sp, p[i].1 + (m.1 - l.1) / z * sp);
        if from_corners(&p).is_some() && valid(&p, dim) {
            h.pts.set(Some(p));
        }
    }
}

fn wizard(c: Cx, close: Close<()>) -> impl Fn() -> Html + 'static {
    let seen = state::setting("camSeen").yes(); // the explanation is only needed once: next time the camera opens at once
    let w = Wizard {
        step: c.sig(if seen { Step::Aim } else { Step::Intro }), info: c.sig(None), err: c.sig(None), busy: c.sig(false), found: c.sig(None), torch: c.sig(false), zoom: c.sig(1.0), dark: c.sig(false), small: c.sig(false), hold: c.sig(0),
        h: Box::leak(Box::default()), close,
    };
    if seen {
        w.open(String::new());
    }
    c.every(260, move || w.look());
    c.hear(&cam::CAM_OPTION, move |e| w.answered(*e));
    let (canvas, loupe) = (NodeRef::default(), NodeRef::default());
    frames(with!(canvas, loupe; move || {
        if let Some(c) = canvas.cast::<HtmlCanvasElement>().filter(|_| w.step.get() != Step::Intro) {
            w.draw(&c, loupe.cast());
        }
        c.alive()
    }));
    let glass = with!(loupe; move |on: bool| if let Some(l) = loupe.cast::<web_sys::Element>() {
        let _ = l.class_list().toggle_with_force("on", on);
    });
    move || {
        let busy = w.busy.get();
        if w.step.get() == Step::Intro {
            return html! { <div class="cam-wiz intro">
                <div class="row between"><div class="headline-s">{t("cam.title")}</div>{icon_btn("", "close", t("common.close"), move || close.cancel())}</div>
                {place_pic()}
                <div class="body-m">{t("cam.intro")}</div>
                <div class="cam-tips">{ for [("phone_android", "cam.tip1"), ("crop_free", "cam.tip2"), ("light_mode", "cam.tip3"), ("back_hand", "cam.tip4")].map(|(i, k)| html! { <div>{icon(i)}<span class="body-m">{t(k)}</span></div> }) }</div>
                <div class="body-s muted">{t("cam.beta")}</div>
                if let Some(e) = w.err.get() { <div class="cam-err">{icon("error")}{" "}{t(e)}</div> }
                {btn_if(!busy, "filled m", "photo_camera", t(if busy { "cam.opening" } else { "cam.open" }), move || w.open(String::new()))}
            </div> };
        }
        let (dark, small) = (w.dark.get(), w.small.get());
        let (fitting, info, found, hold, torch) = (w.step.get() == Step::Fit, w.info.get(), w.found.get(), w.hold.get(), w.torch.get());
        let down = with!(canvas, glass; move |e: PointerEvent| if let Some(c) = canvas.cast::<HtmlCanvasElement>() {
            if w.down(at_pointer(&c, &e).0) {
                let _ = c.set_pointer_capture(e.pointer_id());
                glass(true);
            }
        });
        let drag = with!(canvas; move |e: PointerEvent| if let Some(c) = canvas.cast::<HtmlCanvasElement>() {
            w.drag(at_pointer(&c, &e).0);
        });
        let up = with!(glass; move |_: PointerEvent| {
            w.h.drag.set(None);
            glass(false);
        });
        let back = move || {
            if fitting {
                w.lose();
                w.step.set(Step::Aim);
            } else {
                cam::stop_camera();
                w.step.set(Step::Intro);
            }
        };
        let light = move || {
            cam::cam_option("torch", !torch);
            w.torch.set(!torch);
        };
        let tip = found.map(|a| if a < 15.0 { "cam.angleFlat" } else if a > 58.0 { "cam.angleSteep" } else { "cam.angleGood" });
        let good = tip.is_none_or(|k| k == "cam.angleGood");
        let zoom = info.as_ref().map(|i| i.zoom.clone()).map(|z| html! {
            <label class="cam-zoom">{icon("zoom_in")}<input type="range" min={z.min.to_string()} max={z.max.to_string()} step={z.step.to_string()} value={w.zoom.get().to_string()} aria-label="Zoom" oninput={typed(move |v| w.slide(v.parse().unwrap_or(1.0)))} /></label>
        }).unwrap_or_default();
        html! { <div class="cam-wiz live">
            <div class="cam-stage"><canvas ref={&canvas} class={if fitting { "drag" } else { "" }} onpointerdown={down} onpointermove={drag} onpointerup={up.clone()} onpointercancel={up}></canvas>
                <canvas ref={&loupe} class="cam-loupe"></canvas>
                <div class="cam-top">{icon_btn("tonal", "arrow_back", t("common.back"), back)}
                    <span class="grow"></span>
                    if info.as_ref().is_some_and(|i| i.torch) { {icon_btn("tonal", if torch { "flashlight_on" } else { "flashlight_off" }, t("cam.torch"), light)} }
                    if !fitting && info.as_ref().is_some_and(|i| i.cams.len() > 1) { {icon_btn_if(!busy, "tonal", "cameraswitch", t("cam.switch"), move || w.flip())} }</div>
            </div>
            <div class="cam-sheet">
                if !fitting {
                    <div class="title-l">{t(if info.is_none() { "cam.opening" } else if found.is_none() { "cam.searchT" } else if hold > 1 { "cam.holdT" } else { "cam.foundT" })}</div>
                    <div class={if good && !dark && !(small && found.is_some()) { "body-m muted" } else { "body-m cam-warn" }}>{match (found, tip) { _ if dark => t("cam.errNoPic").into(), (Some(a), _) if small && a >= 15.0 => t("cam.small").into(), (Some(a), Some(k)) if !good => tv(k, &[("n", &a.round())]), (Some(_), _) => t("cam.holdS").into(), _ => t("cam.searchS").into() }}</div>
                    <div class="cam-hold" role="progressbar" aria-valuemin="0" aria-valuemax={STEADY.to_string()} aria-valuenow={hold.to_string()}><i style={format!("transform:scaleX({})", f64::min(1.0, f64::from(hold) / f64::from(STEADY)))}></i></div>
                    {zoom}
                    <div class="actions">{btn("text", "touch_app", t("cam.manual"), move || w.manual())}{btn_if(found.is_some(), "tonal", "play_arrow", t("cam.startNow"), move || w.begin())}</div>
                } else {
                    <div class="title-m">{t("cam.fitT")}</div>
                    <div class="body-m muted">{t("cam.fitS")}</div>
                    {zoom}
                    <div class="cam-tools">{btn("tonal s", "center_focus_strong", t("cam.auto"), move || w.auto())}
                        {icon_btn("tonal", "rotate_left", t("cam.rotL"), move || w.turn(-1.0))}
                        {icon_btn("tonal", "rotate_right", t("cam.rotR"), move || w.turn(1.0))}</div>
                    <div class="actions">{btn("filled", "play_arrow", t("cam.start"), move || w.begin())}</div>
                }
            </div>
        </div> }
    }
}

thread_local!(static WIZARD: RefCell<Option<Close<()>>> = const { RefCell::new(None) });
pub fn cancel_wizard() {
    if let Some(c) = WIZARD.with_borrow(Clone::clone) {
        c.cancel();
    }
}
/// The setup. When it ends the camera counts, or it is off.
pub async fn open_camera() {
    if let Some(r) = cam::remote() {
        return (r.recal)(); // the camera is another device: it opens its own setup
    }
    if WIZARD.with_borrow(Option::is_some) {
        return;
    }
    if !cam::supported() {
        return snack(t("cam.errNoApi"));
    }
    spawn(load_prior());
    if cam::cam_state().live {
        cam::stop_camera();
    }
    let ok = open_dialog(|c, close| {
        WIZARD.set(Some(close));
        wizard(c, close)
    }).await;
    WIZARD.set(None);
    if ok.is_none() {
        cam::stop_camera();
    }
}
pub fn close_camera() {
    if cam::cam_state().status != "off" {
        cam::stop_camera();
        spawn(flush());
    }
}
/// The match is left: my own camera goes off, another device stays paired for the next match.
pub fn leave_game() {
    game_open(false);
    if cam::remote().is_none() { close_camera() } else { spawn(flush()) }
}
pub fn cam_button() -> Html {
    let live = cam::cam_state().live;
    let title = t(if live { "cam.turnOff" } else { "cam.title" });
    let onclick = move |_: MouseEvent| {
        if live {
            close_camera();
            snack(t("cam.off"));
        } else {
            spawn(async {
                if choose_camera().await {
                    open_camera().await;
                }
            });
        }
    };
    html! { <button class={if live { "btn icon-btn tonal" } else { "btn icon-btn" }} {onclick} {title} aria-label={title}>{if live { icon_f("videocam") } else { icon("photo_camera") }}</button> }
}

// ---------- "where did it land?" ----------
pub struct Fix {
    pub det: Option<CamDart>,
    pub dart: Option<Dart>,
    pub picture: Pic,
    pub can_remove: bool,
    /// Training: dart i of n; every tip is confirmed, also an untouched one
    pub train: Option<(usize, usize)>,
}
pub enum Fixed {
    Remove,
    /// The exact point is what the detection learns from.
    Is { dart: Dart, tip: Option<P>, touched: bool },
}
fn cross(g: &G, (x, y): P, r: f64, k: f64) {
    for (color, w) in [("rgba(0,0,0,.7)", 4.0), ("#ff9d3c", 2.0)] {
        g.set_stroke_style_str(color);
        g.set_line_width(w * k);
        dot(g, x, y, r);
        for (a, b) in [(-1.7, -0.5), (0.5, 1.7)] {
            g.move_to(x + r * a, y);
            g.line_to(x + r * b, y);
            g.move_to(x, y + r * a);
            g.line_to(x, y + r * b);
        }
        g.stroke();
    }
}
pub fn fix_dialog(f: Fix) -> impl Future<Output = Option<Fixed>> {
    open_dialog(move |c, close: Close<Fixed>| {
        let (p, touched) = (c.sig(f.det.as_ref().map_or((0.0, 0.0), |d| (d.x, d.y))), c.sig(false));
        let (big, zoom) = (NodeRef::default(), NodeRef::default());
        let picture = f.picture.clone();
        c.watch(move || p.get(), with!(big, zoom; move |p: &P| {
            let (Some(b), Some(z)) = (big.cast::<HtmlCanvasElement>(), zoom.cast::<HtmlCanvasElement>()) else { return };
            let (Some(g), Some(gz)) = (paper(&b), paper(&z)) else { return };
            let k = fit(&b);
            cam::paint(&picture, &b, 0.0, 0.0, SPAN);
            let sc = size(&b).0 / (SPAN * 2.0);
            cross(&g, ((p.0 + SPAN) * sc, (SPAN - p.1) * sc), 9.0 * k, k);
            const Z: f64 = 34.0;
            let (kz, (w, h)) = (fit(&z), size(&z));
            cam::paint(&picture, &z, p.0, p.1, Z);
            let s2 = w / (Z * 2.0);
            gz.set_global_alpha(0.75);
            wires(&gz, |x, y| ((x - p.0 + Z) * s2, (Z - y + p.1) * s2), "#ffd54a", kz, 0.0);
            gz.set_global_alpha(1.0);
            cross(&gz, (w / 2.0, h / 2.0), 8.0 * kz, kz);
        }));
        let from = c.sig(None::<(P, P, bool)>); // finger, point, moved
        let put = move |x: f64, y: f64| {
            touched.put(true);
            p.set((x.clamp(-212.0, 212.0), y.clamp(-212.0, 212.0)));
        };
        let pos = with!(big; move |e: &PointerEvent| big.cast::<HtmlCanvasElement>().map(|c| {
            let ((x, y), (w, h)) = at_pointer(&c, e);
            (c, (x / w * 430.0 - 215.0, 215.0 - y / h * 430.0))
        }));
        move || {
            let (q, moved) = (p.get(), touched.get());
            let seg = f.dart.filter(|_| !moved).unwrap_or_else(|| segment_at(q.0, q.1));
            let down = with!(pos; move |e: PointerEvent| if let Some((c, q)) = pos(&e) {
                from.put(Some((q, p.get(), false)));
                let _ = c.set_pointer_capture(e.pointer_id());
            });
            let drag = with!(pos; move |e: PointerEvent| if let (Some((a, o, was)), Some((_, q))) = (from.get(), pos(&e)) {
                if was || far(a, q) >= 5.0 {
                    from.put(Some((a, o, true)));
                    put(o.0 + (q.0 - a.0) * 0.6, o.1 + (q.1 - a.1) * 0.6);
                }
            });
            let up = move |_: PointerEvent| {
                let last = from.get();
                from.put(None);
                if let Some((a, _, false)) = last {
                    put(a.0, a.1);
                    haptic(8);
                }
            };
            let alts = match &f.det {
                Some(d) if !moved => d.alts.clone(),
                _ => judge(q.0, q.1, false).alts,
            };
            let as_is = move |d: Dart| close.with(Fixed::Is { dart: d, tip: None, touched: moved });
            let ok = move || if moved || f.train.is_some() { close.with(Fixed::Is { dart: seg, tip: Some(p.get()), touched: moved }) } else { close.cancel() };
            html! { <div class="cam-fix">
                <div class="row between"><div><div class="title-l">{match &f.train { Some((i, of)) => tv("train.dart", &[("i", i), ("of", of)]), None => t("cam.where").into() }}</div><div class="body-s muted">{t(if f.train.is_some() { "train.dartSub" } else { "cam.whereSub" })}</div></div><div class="cam-seg">{label_of(&seg)}</div></div>
                <div class="cam-board"><canvas ref={&big} onpointerdown={down} onpointermove={drag} onpointerup={up} onpointercancel={move |_: PointerEvent| from.put(None)}></canvas>
                    <canvas ref={&zoom} class={if q.0 > 0.0 { "cam-zoomed l" } else { "cam-zoomed r" }}></canvas></div>
                <div class="cam-nudge">{ for [("west", -1.0, 0.0), ("north", 0.0, 1.0), ("south", 0.0, -1.0), ("east", 1.0, 0.0)].map(|(i, x, y)| icon_btn("tonal", i, i, move || put(p.get().0 + x, p.get().1 + y))) }</div>
                if f.train.is_none() {
                    <div class="cam-alts">{ for alts.iter().map(|s| { let s = *s; html! { <button class="key" onclick={move |_: MouseEvent| as_is(s)}>{label_of(&s)}</button> } }) }
                        if seg.n != 0 && !alts.iter().any(|s| s.n == 0) { <button class="key alt" onclick={move |_: MouseEvent| as_is(MISS)}>{t("game.miss")}</button> }</div>
                }
                <div class="actions">if f.can_remove { {btn("text", "delete", t("cam.notDart"), move || close.with(Fixed::Remove))} }
                    {btn_if(moved || f.dart.is_some(), "filled", "check", t(if f.train.is_some() { "train.ok" } else { "common.ok" }), ok)}</div>
            </div> }
        }
    })
}

// ---------- the panel in the game ----------
const HOLD: i32 = 4000; // after the last dart: time to correct it before the visit is entered

pub type AskDart = Rc<dyn Fn(Vec<Dart>, Dart) -> Pin<Box<dyn Future<Output = Option<Dart>>>>>;
/// What a game screen tells the camera
#[derive(Clone)]
pub struct Rules {
    /// number of entered visits
    pub visits: Rc<dyn Fn() -> usize>,
    /// nobody throws now (bot's turn, match over)
    pub skip: Rc<dyn Fn() -> bool>,
    /// bull-off: `on_bull` gets 0 / 25 / 50 for the next dart
    pub bull: Rc<dyn Fn() -> bool>,
    pub on_bull: Rc<dyn Fn(i64)>,
    /// is the visit over (third dart, bust, checkout)?
    pub done: Rc<dyn Fn(&[Dart]) -> bool>,
    pub submit: Rc<dyn Fn(Vec<Dart>)>,
    /// for darts that need a choice (Fullboard): the other darts of the visit, the dart
    pub ask: Option<AskDart>,
}
#[derive(Clone, Default)]
struct Shot {
    l: Lesson,
    bed: bool,
    house: bool,
    sure: bool,
    /// it is a miss because it bounced / fell
    why: Option<&'static str>,
}
impl Shot {
    fn miss(sure: bool, why: Option<&'static str>, picture: Option<Pic>) -> Shot {
        Shot { l: Lesson { n: 0, m: 1, h0: learned_h0(), picture, ..Default::default() }, sure, why, bed: false, house: false }
    }
    fn dart(&self) -> Dart {
        Dart { n: self.l.n, m: self.l.m, bed: self.bed.then_some(true), house: self.house }
    }
    fn is(&mut self, d: Dart) {
        (self.l.n, self.l.m, self.bed, self.house) = (d.n, d.m, d.bed == Some(true), d.house);
    }
}
fn plain(l: &[Shot]) -> Vec<Dart> {
    l.iter().map(Shot::dart).collect()
}
type Task = Pin<Box<dyn Future<Output = ()>>>;
#[derive(Clone)]
pub struct Cam {
    rules: Rules,
    shots: Sig<Vec<Shot>>,
    fixing: Sig<bool>,
    /// the player stopped the countdown
    held: Sig<bool>,
    /// the darts were taken out meanwhile
    pulled: Sig<bool>,
    live: NodeRef,
    /// what the camera says is worked on one after another
    tasks: Rc<RefCell<VecDeque<Task>>>,
    working: Rc<Cell<bool>>,
}
impl Cam {
    pub fn on(&self) -> bool {
        cam::cam_state().live
    }
    pub fn darts(&self) -> Vec<Dart> {
        self.shots.with(|l| plain(l))
    }
    /// Undo: the last dart that is not entered yet. False: there is none.
    pub fn take_back(&self) -> bool {
        match self.shots.with(Vec::len) {
            0 => return false,
            1 => self.clear(),
            _ => self.shots.upd(|l| l.truncate(l.len() - 1)),
        }
        true
    }
    fn over(&self) -> bool {
        let l = self.darts();
        !l.is_empty() && (self.rules.done)(&l)
    }
    fn skip(&self) -> bool {
        (self.rules.skip)()
    }
    fn bull(&self) -> bool {
        (self.rules.bull)()
    }
    fn clear(&self) {
        self.shots.set(vec![]);
        self.held.set(false);
        self.pulled.set(false);
    }
    fn queue(&self, f: impl Future<Output = ()> + 'static) {
        self.tasks.borrow_mut().push_back(Box::pin(f));
        if self.working.replace(true) {
            return;
        }
        let me = self.clone();
        spawn(async move {
            loop {
                let next = me.tasks.borrow_mut().pop_front();
                let Some(f) = next else { break };
                f.await;
            }
            me.working.set(false);
        });
    }
    /// Enter the visit; missing darts count as misses.
    fn enter(&self) {
        if self.skip() {
            return;
        }
        let mut l = self.shots.get();
        if !self.over() {
            l.resize_with(3, || Shot { l: Lesson { n: 0, m: 1, ..Default::default() }, ..Default::default() });
        }
        let (pose, may) = (cam::calibration().map(|c| c.pose), cam::remote().is_none_or(|r| r.share));
        let lessons = l.iter().map(|s| s.l.clone()).collect();
        spawn(async move {
            learn(lessons, pose, may, false).await;
            cam::set_learned(None);
        });
        self.clear();
        (self.rules.submit)(plain(&l));
    }
    /// Button or countdown
    fn commit(&self) {
        if self.skip() || self.bull() {
            return;
        }
        let pulled = self.pulled.get();
        self.enter();
        if !pulled {
            cam::visit_done(); // else the board is empty already
        }
    }
    async fn add(self, mut s: Shot) {
        if self.skip() || self.pulled.get() {
            return; // this visit has to be confirmed first
        }
        if self.bull() {
            haptic(15);
            (self.rules.on_bull)(match (s.l.n, s.l.m) { (25, 2) => 50, (25, _) => 25, _ => 0 });
            return cam::visit_done();
        }
        if self.shots.with(Vec::len) >= 3 || self.over() {
            return;
        }
        haptic(20);
        if let Some(ask) = &self.rules.ask {
            let Some(d) = ask(self.darts(), s.dart()).await else { return };
            s.is(d);
        }
        self.shots.upd(|l| l.push(s));
    }
    fn at(&self, id: i64) -> Option<usize> {
        self.shots.with(|l| l.iter().position(|s| s.l.det.as_ref().is_some_and(|d| d.id == id)))
    }
    /// It fell out before it was pulled: the dart is thrown, but it does not score.
    fn drop_out(&self, id: i64) {
        let Some(i) = self.at(id).filter(|_| !self.skip()) else { return };
        haptics([20, 60, 20]);
        snack(tv("cam.fellMsg", &[("n", &label_of(&self.darts()[i]))]));
        self.shots.upd(|l| {
            let h0 = l[i].l.h0;
            l[i] = Shot::miss(false, Some("fell"), l[i].l.picture.take());
            l[i].l.h0 = h0;
        });
    }
    /// The camera looked longer at a dart it was not sure about; what the player corrected stays.
    fn better(&self, d: &CamDart) {
        let Some(i) = self.at(d.id) else { return };
        if self.skip() || self.bull() || self.rules.ask.is_some() || self.held.get() || self.fixing.get() || self.shots.with(|l| l[i].l.fixed) {
            return;
        }
        self.shots.upd(|l| {
            l[i].is(d.seg);
            l[i].sure = d.sure;
            l[i].l.det = Some(d.clone());
        });
    }
    fn hear(&self, e: &CamEvent) {
        let me = self.clone();
        match e {
            CamEvent::Dart { dart, picture, h0, .. } => {
                let l = Lesson { n: dart.seg.n, m: dart.seg.m, det: Some(dart.clone()), picture: Some(picture.clone()), h0: h0.unwrap_or_else(learned_h0), ..Default::default() };
                let s = Shot { l, sure: dart.sure, ..Default::default() };
                self.queue(me.add(s));
            }
            CamEvent::Bounce(p) => {
                let s = Shot::miss(false, Some("bounce"), p.clone());
                self.queue(async move {
                    if !me.bull() {
                        me.add(s).await;
                    }
                });
            }
            CamEvent::Better(d) => {
                let d = d.clone();
                self.queue(async move { me.better(&d) });
            }
            CamEvent::Fell(id) => {
                let id = *id;
                self.queue(async move {
                    if !me.bull() {
                        me.drop_out(id);
                    }
                });
            }
            CamEvent::Takeout => self.queue(async move {
                if me.shots.with(Vec::is_empty) || me.skip() || me.bull() {
                    return;
                }
                if me.held.get() || me.fixing.get() {
                    return me.pulled.set(true); // the player is correcting: nothing is entered behind their back
                }
                me.enter();
            }),
        }
    }
    /// Correct dart i, or add one that was not seen (None).
    async fn fix(self, i: Option<usize>) {
        if self.skip() || self.fixing.get() {
            return;
        }
        let old = i.and_then(|i| self.shots.with(|l| l.get(i).cloned()));
        let Some(picture) = old.as_ref().and_then(|s| s.l.picture.clone()).or_else(cam::view_now) else { return };
        self.fixing.set(true);
        let r = fix_dialog(Fix { det: old.as_ref().and_then(|s| s.l.det.clone()), dart: old.as_ref().map(Shot::dart), picture: picture.clone(), can_remove: old.is_some(), train: None }).await;
        self.fixing.set(false);
        let mut l = self.shots.get();
        let mut new = old.clone().unwrap_or_else(|| Shot::miss(true, None, Some(picture)));
        match (r, i) {
            (None, _) => return,
            (Some(Fixed::Remove), i) => {
                if let Some(i) = i.filter(|i| *i < l.len()) {
                    l.remove(i);
                }
                return self.shots.set(l);
            }
            (Some(Fixed::Is { mut dart, tip, .. }), _) => {
                (dart.bed, dart.house) = (None, false);
                l.iter_mut().for_each(|s| s.house = false);
                if let Some(ask) = &self.rules.ask {
                    let Some(d) = ask(l.iter().enumerate().filter(|(k, _)| Some(*k) != i).map(|(_, s)| s.dart()).collect(), dart).await else { return };
                    dart = d;
                }
                new.is(dart);
                (new.l.tip, new.l.fixed, new.sure, new.why) = (tip, true, true, None);
            }
        }
        match i.filter(|i| old.is_some() && *i < l.len()) {
            Some(i) => l[i] = new,
            None if l.len() < 3 => l.push(new),
            None => {}
        }
        // a corrected dart can end the visit earlier (bust/checkout): drop what came after it
        let darts = plain(&l);
        if let Some(k) = (1..l.len()).find(|k| (self.rules.done)(&darts[..*k])) {
            l.truncate(k);
        }
        self.shots.set(l);
    }
    fn fix_it(&self, i: Option<usize>) {
        spawn(self.clone().fix(i));
    }
    pub fn panel(&self) -> Html {
        let c = cam::cam_state();
        if !c.live {
            return Html::default();
        }
        let (shots, skip, bull, over, held) = (self.shots.get(), self.skip(), self.bull(), self.over(), self.held.get());
        let (pulled, fixing) = (self.pulled.get(), self.fixing.get());
        let closing = over || pulled;
        let status = match c.status {
            _ if skip => "cam.sWait",
            _ if held => "cam.sHeld",
            _ if pulled => "cam.sDone",
            "throw" if over => "cam.sDone",
            "throw" => "cam.sThrow",
            "takeout" => "cam.sTakeout",
            "moved" => "cam.sMoved",
            "error" => c.error.unwrap_or("cam.errOther"),
            "setup" => "cam.sSetup",
            "lost" => "cam.sLost",
            "away" => "cam.sAway",
            _ => "cam.sInit",
        };
        let ic = match c.status {
            _ if held && !skip => "pause_circle",
            "init" => "hourglass_top",
            "throw" => if over { "done_all" } else { "sports_score" },
            "takeout" => "back_hand",
            "moved" => "warning",
            "error" => "error",
            "setup" => "center_focus_strong",
            "lost" => "wifi_off",
            "away" => "phone_locked",
            _ => "photo_camera",
        };
        let n = shots.len();
        let slot = |i: usize| {
            let me = self.clone();
            let onclick = move |_: MouseEvent| me.fix_it(Some(i));
            match shots.get(i) {
                Some(s) => {
                    let l = label_of(&s.dart());
                    let hint = match s.why { Some(w) => t(&format!("cam.{w}")), None => t(if s.sure { "cam.tapFix" } else { "cam.unsure" }) };
                    html! { <button class={if s.sure { "cam-slot filled" } else { "cam-slot filled unsure" }} {onclick} aria-label={l.clone()}><b>{l}</b><small>{hint}</small></button> }
                }
                None => html! { <button class={if i == n && !over { "cam-slot next" } else { "cam-slot" }} disabled=true aria-label={(i + 1).to_string()}>{icon("arrow_upward")}</button> },
            }
        };
        let (a, b, m, h, ok) = (self.clone(), self.clone(), self.clone(), self.held, self.clone());
        let counting = closing && !fixing && !held;
        let recal = || spawn(open_camera());
        let by_hand = |_: MouseEvent| {
            close_camera();
            snack(t("cam.off"));
        };
        let hold = move |_: MouseEvent| {
            haptic(10);
            h.set(!held);
        };
        html! { <div class="cam-panel">
            <div class={format!("cam-status {}{}{}", c.status, if closing && !held { " over" } else { "" }, if held { " held" } else { "" })} role="status">{icon(ic)}<span class="grow title-s">{t(status)}</span>
                if matches!(c.status, "takeout" | "moved") { {btn("filled xs", "", t("cam.empty"), cam::rezero)} }
                if matches!(c.status, "moved" | "error") { {icon_btn("", "center_focus_strong", t("cam.recal"), recal)} }</div>
            <div class="cam-main">
                <canvas ref={&self.live} class="cam-view" onclick={move |_: MouseEvent| if !bull && !over && n < 3 { a.fix_it(None) }}></canvas>
                <div class="cam-slots">{ for (0..3).map(slot) }</div>
            </div>
            if !bull { <div class="cam-actions">
                if !closing {
                    <button class="key alt" disabled={skip || n > 2} onclick={move |_: MouseEvent| b.fix_it(None)}>{icon("add_location_alt")}{" "}{t("cam.addDart")}</button>
                    <button class="key alt" disabled={skip || n > 2} onclick={move |_: MouseEvent| m.queue(m.clone().add(Shot::miss(true, None, None)))}>{t("game.miss")}</button>
                }
                <button class={format!("key alt hold{}{}", if closing { " wide" } else { "" }, if held { " on" } else { "" })} disabled={skip || n == 0} aria-pressed={held.to_string()} aria-label={t(if held { "cam.resume" } else { "cam.hold" })} onclick={hold}>{icon_f(if held { "play_arrow" } else { "pause" })}if closing { {" "}{t(if held { "cam.resume" } else { "cam.hold" })} }</button>
                <button key={if counting { format!("go{n}") } else { "ok".into() }} class={if counting { "key ok count" } else { "key ok" }} disabled={skip} onclick={move |_: MouseEvent| ok.commit()}>{icon("check")}{" "}{t(if n > 0 { "cam.next" } else { "cam.noScore" })}</button></div> }
            <div class="cam-foot"><button class="btn text xs" onclick={move |_: MouseEvent| recal()}>{icon_s("tune", 18)}{" "}{t("cam.recal")}</button><button class="btn text xs" onclick={by_hand}>{icon_s("dialpad", 18)}{" "}{t("cam.byHand")}</button></div>
        </div> }
    }
}

/// Camera scoring for one game screen
pub fn use_camera(c: Cx, rules: Rules) -> Cam {
    c.on(&CAM);
    let me = Cam { rules, shots: c.sig(vec![]), fixing: c.sig(false), held: c.sig(false), pulled: c.sig(false), live: NodeRef::default(), tasks: Rc::default(), working: Rc::default() };
    c.hear(&CAM_EVENTS, with!(me; move |e| me.hear(e)));
    let visits = Cell::new((me.rules.visits)());
    c.after(with!(me; move || {
        let n = (me.rules.visits)();
        if visits.replace(n) != n {
            me.clear();
        }
    }));
    c.watch(with!(me; move || (me.skip(), me.on())), |(skip, _)| cam::pause_cam(*skip));
    // after the last dart: enter the visit by itself, unless the player is correcting something
    let clock = c.timer();
    c.watch(
        with!(me; move || {
            let runs = me.on() && (me.over() || me.pulled.get()) && !me.fixing.get() && !me.held.get();
            (runs, me.shots.with(|l| l.iter().map(|s| (s.l.n, s.l.m, s.bed, s.house, s.l.fixed)).collect::<Vec<_>>()))
        }),
        with!(me; move |(runs, _)| {
            clock.stop();
            if *runs {
                let me = me.clone();
                clock.set(HOLD, move || me.commit());
            }
        }),
    );
    // small live picture of the straightened board
    let shots = me.shots;
    live_view(c, &me.live, 200, move |g, k, sc| {
        for (i, s) in shots.get().iter().enumerate() {
            let Some(q) = s.l.tip.or_else(|| s.l.det.as_ref().map(|d| (d.x, d.y))) else { continue };
            let (x, y) = ((q.0 + SPAN) * sc, (SPAN - q.1) * sc);
            dot(g, x, y, 8.0 * k);
            g.set_fill_style_str("rgba(255,140,40,.9)");
            g.fill();
            g.set_fill_style_str("#fff");
            g.set_font(&format!("800 {}px sans-serif", 11.0 * k));
            g.set_text_align("center");
            g.set_text_baseline("middle");
            let _ = g.fill_text(&(i + 1).to_string(), x, y);
        }
    });
    me
}
