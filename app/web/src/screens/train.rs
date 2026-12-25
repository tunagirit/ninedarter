//! "Train the board": throw, check the tip of every dart, and the pictures teach the detection. No match, no score.
//! (js/screens/train.js)
use super::camera::{close_camera, fix_dialog, label_of, live_view, open_camera, Fix, Fixed};
use crate::cam::engine::{self as cam, cam_state, CamEvent, CAM, CAM_EVENTS};
use crate::cam::remote;
use crate::cam::samples::{flush, learn, learned_h0, sent_pictures, Lesson, MAX_PICTURES};
use crate::cloud;
use crate::js::go;
use crate::ui::*;
use crate::view::*;
use nd_core::darts::d;
use nd_core::i18n::{t, tv};
use nd_core::state;
use yew::prelude::*;

#[derive(Clone, Copy)]
struct Train {
    c: Cx,
    darts: Sig<Vec<Lesson>>,
    busy: Sig<bool>,
    sent: Sig<Option<u32>>,
    now: Sig<usize>,
}
impl Train {
    fn count(self) {
        spawn(async move {
            flush().await;
            if let Some(n) = sent_pictures().await {
                self.sent.set(Some(n));
            }
        });
    }
    /// Look at the darts one after another; every tip is confirmed or moved by the player.
    fn check(self) {
        if self.busy.get() || self.darts.with(Vec::is_empty) {
            return;
        }
        self.busy.set(true);
        spawn(async move {
            loop {
                let l = self.darts.get();
                let Some(i) = l.iter().position(|x| x.tip.is_none()) else { break };
                let Some(picture) = l[i].picture.clone() else { break };
                let (det, of) = (l[i].det.clone(), l.len());
                let r = fix_dialog(Fix { dart: det.as_ref().map(|d| d.seg), det, picture, can_remove: true, train: Some((i + 1, of)) }).await;
                if !self.c.alive() {
                    return;
                }
                match r {
                    None => break, // closed: the button continues
                    Some(Fixed::Remove) => self.darts.upd(|l| drop(l.remove(i))),
                    Some(Fixed::Is { dart, tip, touched }) => self.darts.upd(|l| {
                        (l[i].n, l[i].m, l[i].tip, l[i].fixed) = (dart.n, dart.m, tip, touched);
                    }),
                }
            }
            self.busy.set(false);
            if self.darts.with(|l| l.iter().all(|x| x.tip.is_some())) {
                self.save().await;
            }
        });
    }
    async fn save(self) {
        let l = self.darts.get();
        self.darts.set(vec![]);
        cam::visit_done(); // darts still in the board are pulled first
        if l.is_empty() {
            return;
        }
        haptics([15, 40, 15]);
        self.now.set(self.now.get() + l.len());
        snack(tv("train.saved", &[("n", &l.len())]));
        learn(l, cam::calibration().map(|c| c.pose), true, true).await;
        cam::set_learned(None);
        self.count();
    }
    /// A dart the camera did not see
    fn add(self) {
        let Some(v) = cam::view_now().filter(|_| !self.busy.get() && self.darts.with(Vec::len) < 3) else { return };
        self.darts.upd(|l| {
            let before = l.last().and_then(|x| x.picture.clone()).or_else(cam::empty_board);
            l.push(Lesson { picture: Some(v), before, h0: learned_h0(), ..Default::default() });
        });
        self.check();
    }
    fn hear(self, e: &CamEvent) {
        let n = self.darts.with(Vec::len);
        match e {
            CamEvent::Dart { dart, picture, before, h0 } if n < 3 && !self.busy.get() => {
                haptic(20);
                let x = Lesson { det: Some(dart.clone()), picture: Some(picture.clone()), before: before.clone(), h0: h0.unwrap_or_else(learned_h0), ..Default::default() };
                self.darts.upd(|l| l.push(x));
                if n == 2 {
                    later(700, move || self.check());
                }
            }
            CamEvent::Better(d) if !self.busy.get() => self.darts.upd(|l| {
                if let Some(x) = l.iter_mut().find(|x| x.det.as_ref().is_some_and(|o| o.id == d.id)) {
                    x.det = Some(d.clone());
                }
            }),
            CamEvent::Takeout => self.check(), // fewer than three darts: check them now, the pictures are kept
            CamEvent::Fell(_) => {
                later(300, move || {
                    let s = cam_state();
                    if s.live && s.darts == 0 {
                        self.check(); // the last one was out before a hand was seen
                    }
                });
            }
            _ => {}
        }
    }
}

pub fn train_page() -> Html {
    let uid = state::get()["account"]["uid"].clone();
    view(format!("train-{}", uid.text()), move |c: Cx| {
        c.on(&CAM);
        let x = Train { c, darts: c.sig(vec![]), busy: c.sig(false), sent: c.sig(None), now: c.sig(0) };
        let r = NodeRef::default();
        c.end(close_camera);
        c.hear(&CAM_EVENTS, move |e| x.hear(e));
        c.watch(|| cam_state().live, move |live| {
            if !live && !x.darts.with(Vec::is_empty) {
                x.darts.set(vec![]);
            }
        });
        live_view(c, &r, 250, |_, _, _| {});
        if uid.yes() {
            x.count();
        }
        move || {
            let top = top_bar(t("train.title"), "#/settings", Html::default());
            if uid.no() {
                let more = if cloud::enabled() { btn("filled", "login", t("auth.signIn"), || go("#/profile")) } else { Html::default() };
                return html! { <div class="cam-page">{top}{empty_state("model_training", t("train.title"), t("train.needAccount"), more)}</div> };
            }
            let bar = x.sent.get().map(|n| html! {
                <div class="train-bar"><div class="row between"><span class="title-s">{t("train.sent")}</span><b>{n.min(MAX_PICTURES)}{" / "}{MAX_PICTURES}</b></div>
                    <div class="train-track"><i style={format!("width:{}%", f64::min(100.0, f64::from(n) / f64::from(MAX_PICTURES) * 100.0))}></i></div>
                    if n >= MAX_PICTURES { <div class="body-s muted">{t("train.full")}</div> }</div>
            }).unwrap_or_default();
            let c = cam_state();
            if !c.live {
                let start = || {
                    if cam::remote().is_some() {
                        remote::close(true);
                    }
                    spawn(open_camera());
                };
                return html! { <div class="cam-page">{top}
                    <div class="body-m">{t("train.intro")}</div>
                    <div class="cam-tips">{ for [("sports_score", "train.s1"), ("touch_app", "train.s2"), ("back_hand", "train.s3"), ("shuffle", "train.s4")].map(|(i, k)| html! { <div>{icon(i)}<span class="body-m">{t(k)}</span></div> }) }</div>
                    {bar}
                    {btn("filled m", "photo_camera", t("train.start"), start)}
                    <div class="body-s muted">{t("train.priv")}</div>
                </div> };
            }
            let (darts, busy) = (x.darts.get(), x.busy.get());
            let status = match c.status {
                _ if busy => "train.check",
                _ if !darts.is_empty() => "train.more",
                "throw" => "train.throw",
                "takeout" => "cam.sTakeout",
                "moved" => "cam.sMoved",
                "error" => c.error.unwrap_or("cam.errOther"),
                _ => "cam.sInit",
            };
            let ic = match c.status { "throw" => "sports_score", "takeout" => "back_hand", "init" => "hourglass_top", _ => "warning" };
            let name = |l: &Lesson| if l.tip.is_some() { label_of(&d(l.n, l.m)) } else { l.det.as_ref().map_or("?".into(), |x| label_of(&x.seg)) };
            html! { <div class="cam-page">{top}
                <div class={format!("cam-status {}", c.status)} role="status">{icon(ic)}<span class="grow title-s">{tv(status, &[("n", &darts.len())])}</span>
                    if matches!(c.status, "takeout" | "moved") { {btn("filled xs", "", t("cam.empty"), cam::rezero)} }</div>
                <canvas ref={&r} class="cam-page-view"></canvas>
                <div class="train-darts">{ for (0..3).map(|i| match darts.get(i) {
                    Some(l) => html! { <div class="cam-slot filled"><b>{name(l)}</b></div> },
                    None => html! { <div class="cam-slot">{icon("arrow_upward")}</div> },
                }) }</div>
                <div class="row" style="gap:8px">{btn_if(!busy && darts.len() < 3 && c.status == "throw", "tonal", "add_location_alt", t("cam.addDart"), move || x.add())}
                    <span class="grow"></span>{btn_if(!busy && !darts.is_empty(), "filled", "check", t("train.checkBtn"), move || x.check())}</div>
                if x.now.get() > 0 { <div class="body-m muted" style="text-align:center">{tv("train.now", &[("n", &x.now.get())])}</div> }
                {bar}
                <div class="row" style="justify-content:center;gap:8px">{btn("text", "tune", t("cam.recal"), || spawn(open_camera()))}{btn("text", "videocam_off", t("train.finish"), close_camera)}</div>
            </div> }
        }
    })
}
