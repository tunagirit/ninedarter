//! Friend detail, messages (inbox and chat) and notifications
use super::common::*;
use super::stats::{hero_tile, tile};
use crate::cloud;
use crate::flags::{country_name, flag};
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use nd_core::i18n::{t, tv};
use nd_core::numbers::{fmt1, fmt_pct};
use nd_core::{jo, json::J, state, teams::is_winner};
use yew::prelude::*;

/// The numbers for the top bar
pub struct Counts {
    pub reqs: i64,
    pub unread: i64,
}
pub fn counts(st: &J) -> Counts {
    if st["account"].no() {
        return Counts { reqs: 0, unread: 0 };
    }
    Counts { reqs: st["friendReqs"].a().iter().filter(|r| r["incoming"].yes()).count() as i64, unread: st["inbox"]["unread"].i() }
}
fn need_account(title: &'static str, back: &'static str) -> Html {
    let more = if cloud::enabled() { btn("filled", "login", t("auth.signIn"), || go("#/profile")) } else { Html::default() };
    html! { <>{top_bar(title, back, Html::default())}{empty_state("cloud_off", t("social.needAccount"), t("social.needAccountText"), more)}</> }
}
fn no_friend(title: &'static str, back: &'static str) -> Html {
    html! { <>{top_bar(title, back, Html::default())}{empty_state("person_off", t("friend.notFound"), "", Html::default())}</> }
}
fn friend(st: &J, id: &J) -> Option<J> {
    st["friends"].a().iter().find(|f| f["id"] == *id).cloned()
}
fn to_chat(id: &J) -> impl Fn() + 'static {
    let to = format!("#/messages/{}", id.s());
    move || go(&to)
}

pub fn friend_page(id: &str) -> Html {
    let id = J::from(id);
    view(format!("friend{}", id.s()), move |c| {
        c.store();
        move || {
            let st = state::get();
            if st["account"].no() {
                return need_account(t("friends.title"), "#/profile");
            }
            let Some(f) = friend(&st, &id) else { return no_friend(t("friends.title"), "#/profile") };
            let (s, me, him) = (&f["stats"], state::me_player(&st), state::friend_player(&f));
            // the matches we both played
            let has = |m: &J, id: &J| m["players"].a().iter().any(|p| p["id"] == *id);
            let shared: Vec<&J> = st["matches"].a().iter().filter(|m| has(m, &me["id"]) && has(m, &id)).collect();
            let wins = |a: &J, b: &J| shared.iter().filter(|m| is_winner(m, a.s()) && !is_winner(m, b.s())).count();
            let unread = st["inbox"]["convs"].a().iter().find(|c| c["id"] == id).map_or(0, |c| c["unread"].i());
            let since = f["since"].yes().then(|| js::time_of(&f["since"]));
            let name = f["name"].text();
            let remove = {
                let (name, fid) = (name.clone(), f["fid"].text());
                move || {
                    let (name, fid) = (name.clone(), fid.clone());
                    spawn(async move {
                        let q = Ask { title: tv("friends.removeQ", &[("name", &name)]), ok: t("friends.remove"), cancel: t("common.cancel"), danger: true, icon: "person_remove", ..Ask::default() };
                        if confirm(q).await {
                            let _ = cloud::remove_friend(&fid).await;
                            go("#/profile");
                        }
                    })
                }
            };
            let or_dash = |k: &str| if s[k].yes() { s[k].text() } else { "–".into() };
            let side = |p: &J| html! { <div class="side">{avatar(p, "l")}<span class="ellipsis">{p["name"].text()}</span></div> };
            let message = html! { <>{t("friend.message")}if unread > 0 { {" "}<span class="count">{unread}</span> }</> };
            html! {
                <div class="screen-enter stack">
                    {top_bar(name.clone(), "#/profile", Html::default())}
                    <section class="profile-hero">
                        {avatar(&him, "xxl")}
                        <div class="display-s">{&name}</div>
                        if f["country"].yes() { <div class="country-line">{flag(f["country"].s())}<span>{country_name(f["country"].s())}</span></div> }
                        if f["username"].yes() && f["username"].s() != name { <div class="body-m">{"@"}{f["username"].text()}</div> }
                        <div class="row wrap" style="justify-content:center;gap:8px">
                            <span class="badge win">{icon_s("handshake", 14)}{" "}{match since {
                                Some(ms) => tv("friend.since", &[("date", &js::date(ms, "toLocaleDateString", locale(), &jo! { "day": "numeric", "month": "long", "year": "numeric" }))]),
                                None => t("kind.friend").into(),
                            }}</span>
                            if let Some(ms) = since { <span class="badge">{tv("friend.days", &[("n", &((js::now() - ms) / 864e5).floor().max(0.0))])}</span> }
                        </div>
                        <div class="row wrap" style="justify-content:center">
                            {btn("filled m", "chat", message, to_chat(&id))}
                            {btn("tonal m", "sports_score", t("friend.play"), || go("#/play/x01"))}
                        </div>
                    </section>

                    <h2 class="title-m section-title" style="margin:8px 4px 0">{t("friend.stats")}</h2>
                    if s["matches"].yes() || s["total"].yes() {
                        <div class="stat-tiles">
                            {hero_tile(t("stats.avg3"), fmt1(s["avg"].n()))}
                            {tile(t("stats.first9"), fmt1(s["f9"].n()))}
                            {tile(t("stats.coPct"), if s["coPct"].yes() { fmt_pct(s["coPct"].n()) } else { "–".into() })}
                            {tile(t("stats.matches"), s["total"].or(&s["matches"]).n())}
                            {tile(t("stats.winPct"), if s["multi"].yes() { fmt_pct(s["wins"].n() / s["multi"].n() * 100.0) } else { "–".into() })}
                            {tile("180", s["t180"].n())}
                            {tile(t("stats.hiCo"), or_dash("hiCo"))}
                            {tile(t("stats.bestLeg"), s["best"].num().map_or("–".into(), |b| b.to_string()))}
                            {tile("MPR", if s["mpr"].yes() { fmt1(s["mpr"].n()) } else { "–".into() })}
                        </div>
                    } else { <div class="card body-m muted" style="text-align:center">{t("friend.noStats")}</div> }

                    <h2 class="title-m section-title" style="margin:8px 4px 0">{t("friend.h2h")}</h2>
                    <div class="card h2h">
                        {side(&me)}
                        <div class="score num">{wins(&me["id"], &id)}<span class="muted">{" – "}</span>{wins(&id, &me["id"])}</div>
                        {side(&him)}
                    </div>
                    <div class="body-s muted" style="text-align:center;margin-top:-8px">{tv("friend.sharedN", &[("n", &shared.len())])}</div>
                    <div>{btn("text", "person_remove", t("friends.remove"), remove)}</div>
                </div>
            }
        }
    })
}

/// The conversations with friends: (conversation, friend)
fn convs(st: &J) -> Vec<(J, J)> {
    st["inbox"]["convs"].a().iter().filter_map(|c| Some((c.clone(), friend(st, &c["id"])?))).collect()
}
pub fn messages() -> Html {
    view("messages", |c| {
        c.store();
        c.watch(cloud::uid, |u| if u.is_some() { cloud::quietly(cloud::load_inbox()) });
        || {
            let st = state::get();
            if st["account"].no() {
                return need_account(t("nav.messages"), "#/");
            }
            let l = convs(&st);
            let others: Vec<&J> = st["friends"].a().iter().filter(|f| !l.iter().any(|c| c.0["id"] == f["id"])).collect();
            let row = |(c, f): &(J, J)| {
                let (open, last, new) = (to_chat(&c["id"]), &c["last"], c["unread"].i());
                let strong = if new > 0 { " strong" } else { "" };
                let you = if last["sender"] == st["account"]["uid"] { format!("{}: ", t("msg.you")) } else { String::new() };
                html! {
                    <button class="list-item conv" key={c["id"].text()} onclick={move |_: MouseEvent| open()}>
                        {avatar(&state::friend_player(f), "l")}
                        <div class="grow" style="min-width:0">
                            <div class="row between"><span class={format!("title-m ellipsis{strong}")}>{f["name"].text()}</span><span class="meta">{ago(&last["created_at"])}</span></div>
                            <div class="row between"><span class={format!("meta ellipsis{strong}")}>{you + last["body"].s()}</span>if new > 0 { <span class="count">{new}</span> }</div>
                        </div>
                    </button>
                }
            };
            let chip = |f: &&J| {
                let open = to_chat(&f["id"]);
                html! { <button class="chip" onclick={move |_: MouseEvent| open()}>{avatar(&state::friend_player(f), "")}{f["name"].text()}</button> }
            };
            html! {
                <div class="screen-enter stack">
                    {top_bar(t("nav.messages"), "#/", Html::default())}
                    if l.is_empty() { {empty_state("forum", t("msg.empty"), t(if st["friends"].is_empty() { "msg.noFriends" } else { "msg.emptyText" }), Html::default())} } else { <div class="list">{ for l.iter().map(row) }</div> }
                    if !others.is_empty() {
                        <h2 class="title-m section-title" style="margin:8px 4px 0">{t("msg.newChat")}</h2>
                        <div class="chips">{ for others.iter().map(chip) }</div>
                    }
                </div>
            }
        }
    })
}

pub fn chat(id: &str) -> Html {
    let id = J::from(id);
    view(format!("chat{}", id.s()), move |c| {
        c.store();
        let msgs = c.sig(None::<Vec<J>>);
        let text = c.sig(String::new());
        let busy = c.sig(false);
        let end = NodeRef::default();
        let who = id.text();
        let known = { let id = id.clone(); move || cloud::uid().filter(|_| friend(&state::get(), &id).is_some()) };
        let refresh = {
            let (who, known) = (who.clone(), known.clone());
            move || {
                let Some(me) = known() else { return };
                let who = who.clone();
                spawn(async move {
                    match cloud::load_thread(&who).await {
                        Ok(l) => {
                            let new = l.iter().any(|m| m["recipient"].s() == me && m["read_at"].no());
                            msgs.set(Some(l));
                            if new {
                                let _ = cloud::mark_read(&who).await;
                            }
                        }
                        Err(_) if msgs.with(Option::is_none) => msgs.set(Some(vec![])),
                        Err(_) => {}
                    }
                });
            }
        };
        c.watch(known, { let refresh = refresh.clone(); move |_| refresh() });
        c.every(5000, move || if !js::hidden() { refresh() });
        let e = end.clone();
        c.watch(move || msgs.with(|m| m.as_ref().map(Vec::len)), move |_| {
            if let Some(n) = e.get() {
                let _ = js::call(&n, "scrollIntoView", &[js::from_j(&jo! { "block": "end" })]);
            }
        });
        let send = move || {
            let body = text.get();
            if body.trim().is_empty() || busy.get() {
                return;
            }
            busy.set(true);
            let who = who.clone();
            spawn(async move {
                match cloud::send_message(&who, &body).await {
                    Ok(m) => {
                        msgs.upd(|l| l.get_or_insert_default().extend(m));
                        text.set(String::new());
                    }
                    Err(e) => snack(t(cloud::err_key(&e))),
                }
                busy.set(false);
            });
        };
        move || {
            let st = state::get();
            if st["account"].no() {
                return need_account(t("nav.messages"), "#/messages");
            }
            let Some(f) = friend(&st, &id) else { return no_friend(t("nav.messages"), "#/messages") };
            let him = state::friend_player(&f);
            let mut last_day = String::new();
            let mut bubble = |m: &J| {
                let ms = js::time_of(&m["created_at"]);
                let day = js::date(ms, "toLocaleDateString", locale(), &jo! { "day": "numeric", "month": "long" });
                let sep = (day != last_day).then(|| html! { <div class="day-sep">{&day}</div> }).unwrap_or_default();
                last_day = day;
                let mine = m["sender"] == st["account"]["uid"];
                html! { <>{sep}<div class={if mine { "bubble mine" } else { "bubble" }}>
                    <span>{m["body"].text()}</span><span class="time">{js::date(ms, "toLocaleTimeString", locale(), &hm())}if mine && m["read_at"].yes() { {" "}{icon_s("done_all", 14)} }</span>
                </div></> }
            };
            let body = match msgs.get() {
                None => html! { <div class="body-m muted" style="text-align:center;padding:24px">{t("auth.wait")}</div> },
                Some(l) if l.is_empty() => html! { <div class="chat-empty">{avatar(&him, "xl")}<div class="body-m muted">{tv("msg.start", &[("name", &f["name"].s())])}</div></div> },
                Some(l) => l.iter().map(&mut bubble).collect(),
            };
            let to = format!("#/friend/{}", id.s());
            let (a, b) = (send.clone(), send.clone());
            html! {
                <div class="chat">
                    <header class="topbar chat-top">
                        <a class="btn icon-btn" href="#/messages" title={t("common.back")}>{icon("arrow_back")}</a>
                        <button class="chat-peer" onclick={move |_: MouseEvent| go(&to)}>{avatar(&him, "")}<span class="title-m ellipsis">{f["name"].text()}</span></button>
                    </header>
                    <div class="chat-body">{body}<div ref={end.clone()}></div></div>
                    <div class="chat-input">
                        <textarea class="textfield" rows="1" maxlength="1000" placeholder={t("msg.placeholder")} value={text.get()} oninput={typed(move |v| text.set(v))}
                            onkeydown={move |e: KeyboardEvent| if e.key() == "Enter" && !e.shift_key() { e.prevent_default(); a() }} />
                        {icon_btn_if(!text.with(|x| x.trim().is_empty()) && !busy.get(), "filled m", "send", t("msg.send"), b)}
                    </div>
                </div>
            }
        }
    })
}

/// Do it and show an error, if there is one.
pub fn attempt<T>(f: impl std::future::Future<Output = cloud::Res<T>> + 'static, good: String) {
    spawn(async move {
        match f.await {
            Ok(_) if good.is_empty() => {}
            Ok(_) => snack(good),
            Err(e) => snack(t(cloud::err_key(&e))),
        }
    });
}
pub fn notifications() -> Html {
    view("notifications", |c| {
        c.store();
        c.watch(cloud::uid, |u| {
            if u.is_some() {
                cloud::quietly(cloud::load_friends());
                cloud::quietly(cloud::load_inbox());
            }
        });
        || {
            let st = state::get();
            if st["account"].no() {
                return need_account(t("nav.notifications"), "#/");
            }
            let reqs: Vec<&J> = st["friendReqs"].a().iter().filter(|r| r["incoming"].yes()).collect();
            let unread: Vec<(J, J)> = convs(&st).into_iter().filter(|c| c.0["unread"].yes()).collect();
            let req = |r: &&J| {
                let (fid, fid2, name) = (r["fid"].text(), r["fid"].text(), r["name"].text());
                let yes = move || {
                    let fid = fid.clone();
                    attempt(async move { cloud::accept_friend(&fid).await }, tv("friends.accepted", &[("name", &name)]));
                };
                let no = move || {
                    let fid = fid2.clone();
                    cloud::quietly(async move { cloud::remove_friend(&fid).await });
                };
                let at = if r["at"].yes() { format!(" · {}", ago(&r["at"])) } else { String::new() };
                html! {
                    <div class="list-item" style="cursor:default" key={r["fid"].text()}>
                        {avatar(&state::friend_player(r), "l")}
                        <div class="grow" style="min-width:0"><div class="title-s ellipsis">{r["name"].text()}if r["username"].yes() { {" "}<span class="meta">{"@"}{r["username"].text()}</span> }</div><div class="meta">{t("notif.wantsFriend")}{at}</div></div>
                        {btn("filled s", "", t("friends.accept"), yes)}
                        {icon_btn("", "close", t("friends.decline"), no)}
                    </div>
                }
            };
            let msg = |(c, f): &(J, J)| {
                let open = to_chat(&c["id"]);
                html! {
                    <button class="list-item" key={c["id"].text()} onclick={move |_: MouseEvent| open()}>
                        {avatar(&state::friend_player(f), "l")}
                        <div class="grow" style="min-width:0"><div class="title-s">{tv("notif.newMessages", &[("name", &f["name"].s()), ("n", &c["unread"].i())])}</div><div class="meta ellipsis">{c["last"]["body"].text()}</div></div>
                        <span class="meta">{ago(&c["last"]["created_at"])}</span>
                    </button>
                }
            };
            let head = |k| html! { <h2 class="title-m section-title" style="margin:8px 4px 0">{t(k)}</h2> };
            html! {
                <div class="screen-enter stack">
                    {top_bar(t("nav.notifications"), "#/", Html::default())}
                    if reqs.is_empty() && unread.is_empty() { {empty_state("notifications_off", t("notif.empty"), t("notif.emptyText"), Html::default())} }
                    if !reqs.is_empty() { {head("friends.incoming")}<div class="list">{ for reqs.iter().map(req) }</div> }
                    if !unread.is_empty() { {head("notif.messages")}<div class="list">{ for unread.iter().map(msg) }</div> }
                </div>
            }
        }
    })
}
