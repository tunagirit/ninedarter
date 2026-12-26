//! Online play: the lobby (open matches, own match, invitations) and the parts the game screen shows in an online match.
//! (js/screens/online.js)
use crate::cloud::{self, err_key, Fail};
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use crate::{net, video};
use nd_core::darts::Dart;
use nd_core::i18n::{t, tv};
use nd_core::rules::{CMODES, MAX_LEGS, OUTS, STARTS};
use nd_core::{jo, json::J, numbers::fmt1, state};
use std::cell::RefCell;
use std::future::Future;
use wasm_bindgen::JsCast;
use web_sys::{HtmlVideoElement, MediaStream};
use yew::prelude::*;

pub fn game_name(g: &J) -> String {
    let what = if g["t"].s() == "x01" { format!("{} · {}", g["s"].text(), t(&format!("online.out.{}", g["o"].s()))) } else { t(&format!("cricket.{}", g["m"].s())).to_string() };
    format!("{what} · {} {} {}", t("setup.firstTo"), g["l"].text(), t(if g["l"].i() == 1 { "setup.leg" } else { "setup.legs" }))
}
fn fail(e: &Fail) {
    snack(if e.message.contains("rate limit") { t("online.slow") } else if e.code == "42501" { t("online.refused") } else { t(err_key(e)) });
}
fn active_online() -> bool {
    state::get()["active"]["online"].yes()
}

/// Said once: strangers, and what the camera sends
async fn agree() -> bool {
    if state::setting("onlineOk").yes() {
        return true;
    }
    let ok = open_dialog(|_, close| move || html! { <>
        <div class="icon-head">{icon_s("public", 32)}</div>
        <div class="headline-s" style="text-align:center">{t("online.okT")}</div>
        <div class="cam-tips">{ for [("visibility", "online.ok1"), ("videocam", "online.ok2"), ("block", "online.ok3")].map(|(i, k)| html! { <div>{icon(i)}<span class="body-m">{t(k)}</span></div> }) }</div>
        <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn("filled", "", t("online.okB"), move || close.with(()))}</div>
    </> }).await.is_some();
    if ok {
        state::update(|s| {
            s.at("settings").set("onlineOk", true);
        });
    }
    ok
}
async fn ready() -> bool {
    if active_online() {
        snack(t("online.first"));
        go("#/game");
        return false;
    }
    agree().await
}
async fn cam_ask() -> bool {
    confirm(Ask { title: t("online.camAskT").into(), text: t("online.camAskS").into(), ok: t("online.join"), cancel: t("common.cancel"), icon: "videocam", danger: false }).await
}

// ---------- lobby ----------
pub fn online_page() -> Html {
    let me = state::get()["account"]["uid"].clone();
    view(format!("online-{}", me.text()), move |c: Cx| {
        c.store();
        c.on(&net::NET);
        let (list, busy, off, back) = (c.sig(None::<Vec<J>>), c.sig(false), c.sig(false), c.sig(J::Null));
        let load = move || {
            if js::hidden() {
                return;
            }
            spawn(async move {
                match net::lobby().await {
                    Ok(l) => {
                        list.set(Some(l));
                        off.set(false);
                    }
                    Err(_) => off.set(true),
                }
            });
        };
        if me.yes() {
            load();
            spawn(async move {
                if let Ok(id) = net::running().await {
                    back.set(id);
                }
            });
            c.every(5000, load);
        }
        move || {
            let st = state::get();
            let cloud = cloud::enabled();
            if me.no() {
                let more = if cloud { btn("filled", "login", t("auth.signIn"), || go("#/profile")) } else { Html::default() };
                return html! { <div class="screen-enter">{top_bar(t("arena.online"), "#/arena", Html::default())}{empty_state("public", t("online.needT"), t(if cloud { "online.needS" } else { "profile.noCloud" }), more)}</div> };
            }
            let on = st["active"]["online"].yes();
            let hosting = net::hosting();
            let make = move |who: J| run(busy, async move {
                if !ready().await {
                    return Ok(());
                }
                if let Some((game, cam)) = setup_dialog(who.clone()).await {
                    net::host(&game, cam, who["id"].clone()).await?;
                }
                Ok(())
            });
            let quick = move |_: MouseEvent| run(busy, async {
                if !ready().await {
                    return Ok(());
                }
                for m in net::lobby().await?.iter().filter(|m| m["game"]["t"].s() == "x01" && m["cam"].no()) {
                    if net::join(&m["id"]).await? {
                        return Ok(());
                    }
                }
                net::host(&jo! { "t": "x01", "s": 501, "o": "double", "l": 2 }, false, J::Null).await
            });
            let resume = move || if on { go("#/game") } else {
                run(busy, async move {
                    net::open(&back.get()).await?;
                    back.set(J::Null);
                    Ok(())
                });
            };
            let row = |m: &J| {
                let q = m.clone();
                let enter = move |_: MouseEvent| {
                    let m = q.clone();
                    run(busy, async move {
                        if !ready().await || (m["cam"].yes() && !cam_ask().await) {
                            return Ok(());
                        }
                        if !net::join(&m["id"]).await? {
                            snack(t("online.gone"));
                            list.set(Some(net::lobby().await?));
                        }
                        Ok(())
                    });
                };
                html! {
                    <button class="list-item" key={m["id"].text()} disabled={busy.get()} onclick={enter}>{avatar(&m["player"], "l")}
                        <div class="grow" style="min-width:0"><div class="title-m ellipsis">{m["player"]["name"].text()}</div><div class="meta">{game_name(&m["game"])}if m["cam"].yes() { {" · "}{icon_s("videocam", 15)}{" "}{t("online.camMust")} }</div>
                        <div class="meta">{strength(m)}</div></div><span class="online-join">{t("online.join")}</span></button>
                }
            };
            let who = || st["friends"].a().iter().find(|f| f["id"] == hosting["who"]).map(|f| f["name"].text()).filter(|n| !n.is_empty()).unwrap_or_else(|| t("online.opponent").into());
            html! {
                <div class="screen-enter stack">
                    {top_bar(t("arena.online"), "#/arena", icon_btn("", "block", t("online.blocked"), blocked_dialog))}
                    if on || back.with(J::yes) {
                        <div class="card stack online-wait"><div class="title-l">{t("online.running")}</div>{btn("filled m", "play_arrow", t("common.continue"), resume)}</div>
                    }
                    if hosting.yes() {
                        <div class="card stack online-wait"><div class="cam-wait"></div>
                            <div class="title-l">{if hosting["who"].yes() { tv("online.askedT", &[("name", &who())]) } else { t("online.waitT").into() }}</div>
                            <div class="body-m muted">{game_name(&hosting["game"])}if hosting["cam"].yes() { {" · "}{t("online.camMust")} }</div>
                            <div class="body-s muted">{t("online.waitS")}</div>
                            {btn("tonal", "close", t("common.cancel"), net::cancel_host)}</div>
                    } else if !on {
                        <div class="online-go">
                            <button class="arena-card c-primary" disabled={busy.get()} onclick={quick}><span class="arena-icon">{ico("bolt", 36, true)}</span><span class="arena-title">{t("online.quick")}</span><span class="arena-sub">{t("online.quickS")}</span></button>
                            <button class="arena-card c-tertiary" disabled={busy.get()} onclick={move |_: MouseEvent| make(J::Null)}><span class="arena-icon">{icon_s("add", 36)}</span><span class="arena-title">{t("online.make")}</span><span class="arena-sub">{t("online.makeS")}</span></button></div>
                    }
                    <div><h2 class="title-m section-title">{t("online.open")}</h2>
                        { if off.get() { html! { <div class="body-m muted online-none">{icon("wifi_off")}{" "}{t("auth.err.network")}</div> } } else {
                            match list.get() {
                                None => html! { <div class="cam-wait"></div> },
                                Some(l) if l.is_empty() => html! { <div class="body-m muted online-none">{t("online.none")}</div> },
                                Some(l) => html! { <div class="list">{ for l.iter().map(row) }</div> },
                            }
                        } }</div>
                    <div><h2 class="title-m section-title">{t("online.friends")}</h2>
                        if st["friends"].is_empty() { <div class="body-m muted online-none">{t("online.noFriends")}</div> }
                        else { <div class="list">{ for st["friends"].a().iter().map(|f| {
                            let g = f.clone();
                            html! { <button class="list-item" key={f["id"].text()} disabled={busy.get() || hosting.yes()} onclick={move |_: MouseEvent| make(g.clone())}>{avatar(&state::friend_player(f), "l")}<div class="grow title-m ellipsis">{f["name"].text()}</div><span class="online-join">{t("online.invite")}</span></button> }
                        }) }</div> }</div>
                </div>
            }
        }
    })
}
/// One thing at a time; what goes wrong is told.
fn run(busy: Sig<bool>, f: impl Future<Output = cloud::Res<()>> + 'static) {
    if busy.get() {
        return;
    }
    busy.set(true);
    spawn(async move {
        if let Err(e) = f.await {
            fail(&e);
        }
        busy.set(false);
    });
}
fn strength(m: &J) -> String {
    let x01 = m["game"]["t"].s() == "x01";
    match m["stats"][if x01 { "avg" } else { "mpr" }].num().filter(|v| *v > 0.0 && *v < 200.0) {
        Some(v) => format!("{} {}", if x01 { "⌀" } else { "MPR" }, fmt1(v)),
        None => t("online.newbie").into(),
    }
}

/// Answers the game and whether a camera is needed.
fn setup_dialog(who: J) -> impl Future<Output = Option<(J, bool)>> {
    open_dialog(move |c, close| {
        let mut first = jo! { "t": "x01", "s": 501, "o": "double", "m": "cricket", "l": 2 };
        first.merge(&state::setting("onlineLast"));
        let (g, camera) = (c.sig(first), c.sig(false));
        let put = move |k: &'static str, v: J| g.upd(|g| { g.set(k, v); });
        let words = move |k: &'static str, l: &[&'static str], text: &str| seg("", &g.with(|g| g[k].text()), l.iter().map(|v| opt(v.to_string(), t(&format!("{text}{v}")))).collect(), move |v| put(k, v.into()));
        let field = |k: &str, el: Html| html! { <div class="field"><span class="label-l">{t(k)}</span>{el}</div> };
        let ok = move || {
            let g = g.get();
            state::update(|s| {
                s.at("settings").set("onlineLast", &g);
            });
            let game = if g["t"].s() == "x01" { jo! { "t": "x01", "s": &g["s"], "o": &g["o"], "l": &g["l"] } } else { jo! { "t": "cricket", "m": &g["m"], "l": &g["l"] } };
            close.with((game, camera.get()));
        };
        move || {
            let v = g.get();
            html! { <>
                <div class="headline-s">{if who.yes() { tv("online.inviteT", &[("name", &who["name"].text())]) } else { t("online.make").into() }}</div>
                {field("setup.pickGame", seg("", &v["t"].text(), vec![opt("x01".to_string(), "X01"), opt("cricket".to_string(), t("mode.cricket"))], move |v| put("t", v.into())))}
                if v["t"].s() == "x01" {
                    {field("online.start", seg("", &v["s"].i(), STARTS.map(|v| opt(v, v.to_string())).into(), move |v| put("s", v.into())))}
                    {field("online.finish", words("o", &OUTS, "online.out."))}
                } else { {field("online.kind", words("m", &CMODES, "cricket."))} }
                {field("online.legs", stepper(v["l"].i(), MAX_LEGS, "", move |v| put("l", v.into())))}
                <div class="gs-row">{icon("videocam")}<div class="grow"><div class="title-s">{t("online.camMust")}</div><div class="body-s muted">{t("online.camMustS")}</div></div>{switch(camera.get(), t("online.camMust"), move |v| camera.set(v))}</div>
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn("filled", if who.yes() { "send" } else { "public" }, t(if who.yes() { "online.invite" } else { "online.publish" }), ok)}</div>
            </> }
        }
    })
}
fn blocked_dialog() {
    let done = open_dialog(|c, close: Close<()>| {
        let l = c.sig(None::<Vec<J>>);
        spawn(async move { l.set(Some(net::blocked().await.unwrap_or_default())) });
        let free = move |id: J| spawn(async move {
            match net::block(&id, false).await {
                Ok(()) => l.upd(|l| l.iter_mut().for_each(|l| l.retain(|x| x["id"] != id))),
                Err(e) => fail(&e),
            }
        });
        move || html! { <>
            <div class="headline-s">{t("online.blocked")}</div>
            { match l.get() {
                None => html! { <div class="cam-wait"></div> },
                Some(l) if l.is_empty() => html! { <div class="body-m muted">{t("online.noBlocked")}</div> },
                Some(l) => l.iter().map(|p| {
                    let id = p["id"].clone();
                    html! { <div class="row" key={p["id"].text()}>{avatar(p, "")}<span class="grow title-s ellipsis">{p["name"].text()}</span>{btn("text", "", t("online.unblock"), move || free(id.clone()))}</div> }
                }).collect(),
            } }
            <div class="actions">{btn("filled", "", t("common.close"), move || close.cancel())}</div>
        </> }
    });
    spawn(async { let _ = done.await; });
}

// ---------- invitations, on every screen ----------
thread_local!(static ASKED: RefCell<Option<(J, Close<()>)>> = const { RefCell::new(None) });
fn invited() {
    let q = net::invites().first().cloned().unwrap_or_default();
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
    let (id, p) = (q["id"].clone(), q.clone());
    let answer = open_dialog(with!(id; move |_, close| {
        ASKED.set(Some((id, close)));
        move || html! { <>
            <div style="align-self:center">{avatar(&p["player"], "xl")}</div>
            <div class="headline-s" style="text-align:center">{tv("online.callT", &[("name", &p["player"]["name"].text())])}</div>
            <div class="body-m muted" style="text-align:center">{game_name(&p["game"])}if p["cam"].yes() { {" · "}{t("online.camMust")} }</div>
            <div class="actions">{btn("text", "", t("link.decline"), move || close.cancel())}{btn("filled", "sports_score", t("online.accept"), move || close.with(()))}</div>
        </> }
    }));
    spawn(async move {
        let yes = answer.await.is_some();
        if ASKED.with_borrow(|a| a.as_ref().is_none_or(|a| a.0 != id)) {
            return;
        }
        ASKED.set(None);
        if !yes {
            return net::refuse(&id);
        }
        if active_online() {
            snack(t("online.first"));
            return net::refuse(&id);
        }
        if !agree().await || (q["cam"].yes() && !cam_ask().await) {
            return net::refuse(&id);
        }
        match net::join(&id).await {
            Ok(true) => {}
            Ok(false) => snack(t("online.gone")),
            Err(e) => fail(&e),
        }
    });
}
pub fn online_requests() -> Html {
    view("online-requests", |c: Cx| {
        c.hear(&net::NET, |()| invited());
        c.hear(&net::NEWS, |e| match e {
            net::News::Declined => snack(t("online.declined")),
            net::News::Dropped => snack(t("online.dropped")),
            net::News::Over { win, saved } => {
                haptic(60);
                snack(t(if !win { "online.closed" } else if *saved { "online.leftWin" } else { "online.left" }));
            }
            _ => {}
        });
        invited();
        Html::default
    })
}

// ---------- in the match ----------
pub async fn leave_dialog(a: J) {
    let name = a["config"]["players"][1 - a["online"]["me"].u().min(1)]["name"].text();
    let text = tv(if a["actions"].is_empty() { "online.leaveS0" } else { "online.leaveS" }, &[("name", &name)]);
    let r = open_dialog(move |_, close: Close<&'static str>| move || html! { <>
        <div class="icon-head">{icon_s("flag", 32)}</div>
        <div class="headline-s" style="text-align:center">{t("online.leaveT")}</div>
        <div class="body-m muted" style="text-align:center">{&text}</div>
        <div class="stack s">{btn("filled", "play_arrow", t("common.continue"), move || close.cancel())}
            {btn("danger", "flag", t("online.leaveB"), move || close.with("leave"))}
            {btn("text", "block", t("online.blockB"), move || close.with("block"))}</div>
    </> }).await;
    if r.is_none() {
        return;
    }
    if r == Some("block") {
        let q = Ask { title: tv("online.blockT", &[("name", &name)]), text: t("online.blockS").into(), ok: t("online.block"), cancel: t("common.cancel"), icon: "block", danger: true };
        if !confirm(q).await {
            return;
        }
        if let Err(e) = net::block(&a["online"]["opp"], true).await {
            return fail(&e);
        }
    }
    go("#/online");
    net::give_up();
}

/// A running video
fn play(s: &MediaStream) -> Html {
    let s: MediaStream = Clone::clone(s); // s.clone() would be the function of the browser: a second stream
    view(s.id(), move |c: Cx| {
        let r = NodeRef::default();
        let set = with!(r; move |s: Option<&MediaStream>| {
            let Some(v) = r.cast::<HtmlVideoElement>() else { return };
            v.set_muted(true);
            v.set_src_object(s);
            if s.is_some() {
                let p = v.play();
                spawn(async move { drop(js::wait(p.map(JsCast::unchecked_into)).await) });
            }
        });
        c.watch(|| (), with!(set; move |()| set(Some(&s))));
        c.end(move || set(None));
        move || html! { <video ref={&r} muted=true playsinline=true autoplay=true></video> }
    })
}
/// My camera: what the opponent sees, with a switch to turn it off
pub fn camera_dialog() {
    spawn(async {
        if !video::state().mine {
            video::share_on().await;
        }
        if let Some(e) = video::state().error {
            return snack(t(e));
        }
        open_dialog(|c, close: Close<()>| {
            c.on(&video::VIDEO);
            let off = move || {
                video::share_off();
                close.cancel();
            };
            move || html! { <>
                <div class="headline-s">{t("online.myCam")}</div><div class="online-video own">{video::my_stream().map(|s| play(&s))}</div>
                <div class="body-m muted">{t("online.myCamS")}</div>
                <div class="actions">{btn("text", "videocam_off", t("online.camOff"), off)}{btn("filled", "check", t("common.ok"), move || close.cancel())}</div>
            </> }
        }).await;
    });
}

/// Strip under the title: is the opponent there, and my camera
pub fn online_bar() -> Html {
    view("online-bar", |c: Cx| {
        c.store();
        c.on(&net::NET);
        c.on(&video::VIDEO);
        net::follow();
        c.watch(|| net::line().map(|l| std::rc::Rc::as_ptr(&l) as usize), |l| {
            if l.is_some() {
                video::attach(state::get()["active"]["online"]["cam"].yes());
            }
        });
        || {
            let a = state::get()["active"].clone();
            if a["online"].no() {
                return Html::default();
            }
            let (line, mine) = (net::line(), video::state().mine);
            let name = a["config"]["players"][1 - a["online"]["me"].u().min(1)]["name"].text();
            let away = line.as_ref().map_or(0.0, |l| l.away.get());
            let me_off = line.as_ref().is_some_and(|l| !l.ok.get());
            let opp_off = !me_off && away > 25.0;
            let text = if me_off { t("online.meOff").to_string() } else if opp_off {
                let n = if away < 90.0 { format!("{away} {}", t("online.sec")) } else { format!("{} {}", (away / 60.0).round(), t("online.min")) };
                tv("online.oppOff", &[("name", &name), ("n", &n)])
            } else { tv("online.with", &[("name", &name)]) };
            let claim = || spawn(async {
                if let Err(e) = net::claim().await {
                    fail(&e);
                }
            });
            html! {
                <div class={if me_off || opp_off { "online-bar bad" } else { "online-bar" }} role="status">{icon_s(if me_off || opp_off { "wifi_off" } else if a["online"]["out"].is_empty() { "public" } else { "sync" }, 18)}
                    <span class="grow ellipsis body-m">{text}</span>
                    if opp_off && away > 120.0 { {btn("filled xs", "", t("online.claim"), claim)} }
                    <button class={if mine { "btn xs filled" } else { "btn xs tonal" }} aria-pressed={mine.to_string()} onclick={|_: MouseEvent| camera_dialog()}>{ico(if mine { "videocam" } else { "videocam_off" }, 18, mine)}{" "}{t("online.show")}</button></div>
            }
        }
    })
}
/// The input area while the opponent throws: the board, the darts so far
pub fn opp_turn(p: &J, done: bool) -> Html {
    let (v, name) = (video::state(), p["name"].text());
    let darts: Vec<Dart> = net::line().map(|l| l.darts.borrow().iter().map(Dart::of).collect()).unwrap_or_default();
    let hide = || icon_btn("tonal", "visibility_off", t("online.hide"), || video::set_watch(false));
    let picture = if let Some(s) = &v.stream {
        html! { <div class="online-video">{play(s)}{hide()}</div> }
    } else if let Some(p) = &v.pic {
        html! { <div class="online-video"><img src={p.clone()} alt="" />{hide()}</div> }
    } else if v.theirs && !v.watch {
        btn("tonal m", "visibility", tv("online.watch", &[("name", &name)]), || video::set_watch(true))
    } else if v.theirs {
        html! { <div class="online-video wait"><div class="cam-wait"></div></div> }
    } else {
        Html::default()
    };
    html! {
        <div class="online-turn">
            <div class="entry botmsg" style="justify-content:center;gap:12px">{avatar_x(p, "", true, false)}<span class="title-m">{tv(if done { "online.saving" } else { "game.throwing" }, &[("name", &name)])}</span></div>
            if !done {
                {picture}
                <div class="dart-slots">{ for (0..3).map(|i| match darts.get(i) {
                    Some(d) => html! { <div class="slot filled">{if d.n == 0 { t("game.miss").to_string() } else { d.label() }}</div> },
                    None => html! { <div class={if i == darts.len() { "slot next" } else { "slot" }}>{icon_s("arrow_upward", 18)}</div> },
                }) }</div>
            }
        </div>
    }
}
/// Camera match: without my camera I cannot enter a score.
pub fn need_cam() -> Html {
    html! { <div class="online-turn">{empty_state("videocam", t("online.needCamT"), t("online.needCamS"), btn("filled m", "videocam", t("online.camOn"), camera_dialog))}</div> }
}
