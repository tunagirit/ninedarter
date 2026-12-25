//! Another device as the camera: choosing it, the request on the other device and the page a camera phone shows.
//! (js/screens/camlink.js)
use super::camera::{cancel_wizard, live_view, open_camera};
use crate::cam::engine::{cam_state, CAM};
use crate::cam::remote::{self, Role};
use crate::cloud;
use crate::js::go;
use crate::ui::*;
use crate::view::*;
use nd_core::i18n::{t, tv};
use nd_core::{jo, json::J, state};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use yew::prelude::*;

fn friend(id: &J) -> J {
    state::get()["friends"].a().iter().find(|f| f["id"] == *id).cloned().unwrap_or_default()
}
fn is_role(r: Role) -> bool {
    remote::link().is_some_and(|l| l.role == r)
}

// ---------- screen: which camera? ----------
/// true: use the camera of this device
pub async fn choose_camera() -> bool {
    if is_role(Role::Screen) {
        wait_for_board().await; // paired, the board is not found yet
        return false;
    }
    let st = state::get();
    let uid = st["account"]["uid"].clone();
    if uid.no() || !cloud::enabled() {
        return true;
    }
    let who = open_dialog(with!(uid; move |_, close: Close<J>| move || {
        let item = |ic: &str, title: &str, sub: &str, v: J| html! {
            <button class="list-item" onclick={move |_: MouseEvent| close.with(v.clone())}><span class="lead">{icon(ic)}</span><div class="grow"><div class="title-s">{t(title)}</div><div class="meta">{t(sub)}</div></div></button>
        };
        let l = state::get()["friends"].clone();
        html! { <>
            <div class="headline-s">{t("link.where")}</div>
            <div class="cam-where">
                {item("photo_camera", "link.here", "link.hereSub", "here".into())}
                {item("phonelink", "link.own", "link.ownSub", uid.clone())}
                <div class="title-s section-title">{t("link.friends")}</div>
                if l.is_empty() { <div class="body-s muted" style="padding:0 4px">{t("link.noFriends")}</div> }
                { for l.a().iter().map(|f| {
                    let id = f["id"].clone();
                    html! { <button class="list-item" key={id.text()} onclick={move |_: MouseEvent| close.with(id.clone())}>{avatar(&state::friend_player(f), "")}<div class="grow"><div class="title-s ellipsis">{f["name"].text()}</div><div class="meta">{t("link.friendSub")}</div></div>{icon("send")}</button> }
                }) }
            </div>
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}</div>
        </> }
    })).await;
    let Some(who) = who else { return false };
    if who.s() == "here" {
        return true;
    }
    let own = who == uid;
    let name = if own { t("link.otherDevice").to_string() } else { friend(&who)["name"].text() };
    let shut = Rc::new(Cell::new(None::<Close<()>>));
    let waiting = open_dialog(with!(shut, name; move |_, close| {
        shut.set(Some(close));
        move || html! { <>
            <div class="icon-head">{icon_s("phonelink_ring", 32)}</div>
            <div class="headline-s" style="text-align:center">{t("link.sentT")}</div>
            <div class="body-m muted" style="text-align:center">{tv(if own { "link.sentOwn" } else { "link.sentFriend" }, &[("name", &name)])}</div>
            <div class="cam-wait"></div>
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}</div>
        </> }
    }));
    let (gone, over) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    spawn(with!(gone, over; async move {
        waiting.await;
        if !over.get() {
            gone.set(true);
            remote::cancel_ask();
        }
    }));
    let r = remote::ask(who.s(), with!(gone; move || gone.get())).await.unwrap_or_else(|_| "fail".into());
    over.set(true);
    if let Some(c) = shut.get() {
        c.cancel();
    }
    if gone.get() {
        return false;
    }
    match &*r {
        "accepted" => {
            haptic(30);
            wait_for_board().await;
        }
        "declined" => snack(tv("link.declined", &[("name", &name)])),
        r => snack(t(match r { "fail" => "link.fail", "timeout" => "link.timeout", _ => "link.ended" })),
    }
    false
}
/// Paired: tell the player what to do on the other phone until the board is found.
async fn wait_for_board() {
    open_dialog(|c, close: Close<()>| {
        c.on(&CAM);
        c.on(&remote::LINKS);
        c.watch(|| (cam_state().live, remote::link().is_none()), move |(live, gone)| {
            if *live {
                haptic(40);
                snack(t("cam.started"));
            }
            if *live || *gone {
                close.cancel();
            }
        });
        let end = move || {
            remote::close(true);
            close.cancel();
        };
        move || {
            let c = cam_state();
            let lost = c.status == "lost";
            html! { <>
                <div class="icon-head">{icon_s(if lost { "sync" } else { "center_focus_strong" }, 32)}</div>
                <div class="headline-s" style="text-align:center">{t(if lost { "link.connecting" } else { "link.connected" })}</div>
                <div class="body-m muted" style="text-align:center">{t(match c.status { "error" => c.error.unwrap_or("cam.errOther"), "away" => "cam.sAway", _ => "link.setupS" })}</div>
                <div class="cam-wait"></div>
                <div class="actions">{btn("text", "", t("link.end"), end)}{btn("tonal", "", t("link.hide"), move || close.cancel())}</div>
            </> }
        }
    }).await;
}

// ---------- the request on the other device ----------
thread_local!(static ASKED: RefCell<Option<(J, Close<()>)>> = const { RefCell::new(None) });
fn requested() {
    let q = remote::requests().first().cloned().unwrap_or_default();
    if let Some((id, close)) = ASKED.with_borrow(Clone::clone) {
        if id == q["id"] {
            return;
        }
        ASKED.set(None); // taken back: the question goes away without an answer
        close.cancel();
    }
    if q.no() {
        return;
    }
    haptic(60);
    let (id, own, peer) = (q["id"].clone(), q["own"].yes(), friend(&q["peerId"]));
    let name = if own { q["name"].or_no(t("link.otherDevice")).text() } else { peer["name"].text() };
    let p = state::friend_player(&if peer.yes() { peer } else { jo! { "id": &q["peerId"], "name": &name } });
    let answer = open_dialog(with!(id; move |_, close| {
        ASKED.set(Some((id, close)));
        move || html! { <>
            if own { <div class="icon-head">{icon_s("phonelink_ring", 32)}</div> } else { <div style="align-self:center">{avatar(&p, "xl")}</div> }
            <div class="headline-s" style="text-align:center">{t("link.askT")}</div>
            <div class="body-m muted" style="text-align:center">{tv(if own { "link.askOwn" } else { "link.askFriend" }, &[("name", &name)])}</div>
            <div class="actions">{btn("text", "", t(if own { "link.notThis" } else { "link.decline" }), move || close.cancel())}{btn("filled", "photo_camera", t("link.accept"), move || close.with(()))}</div>
        </> }
    }));
    spawn(async move {
        let yes = answer.await.is_some();
        if ASKED.with_borrow(|a| a.as_ref().is_none_or(|a| a.0 != id)) {
            return;
        }
        if !yes {
            return remote::decline(&q);
        }
        match remote::accept(&q).await {
            Ok(true) => go("#/camera"),
            Ok(false) => snack(t("link.gone")),
            Err(_) => snack(t("auth.err.network")),
        }
    });
}
pub fn cam_requests() -> Html {
    view("cam-requests", |c: Cx| {
        c.hear(&remote::LINKS, |()| requested());
        c.hear(&remote::CLOSED, |(role, _)| {
            snack(t("link.ended"));
            if *role == Role::Camera {
                cancel_wizard();
            }
        });
        requested();
        Html::default
    })
}

// ---------- the camera phone ----------
pub fn camera_page() -> Html {
    view("camera-page", |c: Cx| {
        c.store();
        c.on(&CAM);
        c.on(&remote::LINKS);
        remote::set_waiting(true);
        c.end(|| {
            remote::set_waiting(false);
            if is_role(Role::Camera) {
                remote::close(true);
            }
        });
        let (tried, r) = (c.sig(false), NodeRef::default());
        let start = move || {
            tried.set(false);
            spawn(async move {
                open_camera().await;
                tried.set(true);
            });
        };
        // paired: open the camera at once
        c.watch(|| remote::link().filter(|l| l.role == Role::Camera).map(|l| l.id.clone()), move |id| {
            if id.is_some() {
                start();
            }
        });
        c.hear(&remote::RECAL, move |()| {
            if is_role(Role::Camera) {
                start();
            }
        });
        live_view(c, &r, 300, |_, _, _| {});
        move || {
            if state::get()["account"].no() {
                let more = if cloud::enabled() { btn("filled", "login", t("auth.signIn"), || go("#/profile")) } else { Html::default() };
                return html! { <div class="cam-page">{top_bar(t("link.page"), "#/settings", Html::default())}{empty_state("phonelink", t("link.useThis"), t("link.needAccount"), more)}</div> };
            }
            let Some(l) = remote::link().filter(|l| l.role == Role::Camera) else {
                return html! { <div class="cam-page">{top_bar(t("link.page"), "#/settings", Html::default())}{empty_state("phonelink_ring", t("link.ready"), t("link.readyS"), html! { <div class="cam-wait"></div> })}</div> };
            };
            let (c, lost) = (cam_state(), l.lost.get());
            let name = if l.own { t("link.otherDevice").to_string() } else { friend(&l.peer)["name"].or_no(t("kind.friend")).text() };
            let status = match c.status {
                _ if lost => "link.connecting",
                _ if !c.live => "link.setup",
                "throw" => "link.watching",
                "takeout" => "cam.sTakeout",
                "moved" => "cam.sMoved",
                "error" => c.error.unwrap_or("cam.errOther"),
                _ => "cam.sInit",
            };
            html! { <div class="cam-page">
                {top_bar(tv("link.for", &[("name", &name)]), "", Html::default())}
                <div class={format!("cam-status {}", if lost { "lost" } else { c.status })} role="status">{icon(if lost { "wifi_off" } else if c.live { "videocam" } else { "photo_camera" })}<span class="grow title-s">{t(status)}</span></div>
                if c.live { <canvas ref={&r} class="cam-page-view"></canvas> } else if tried.get() { {btn("filled m", "photo_camera", t("link.setup"), start)} }
                <div class="body-m muted" style="text-align:center">{t("link.keep")}</div>
                <div class="row" style="justify-content:center;gap:8px">
                    if c.live { {btn("tonal", "tune", t("cam.recal"), start)} }
                    {btn("danger", "link_off", t("link.end"), || remote::close(true))}</div>
            </div> }
        }
    })
}
