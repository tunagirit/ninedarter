//! My profile: name, picture, country, account, friends, statistics and history. (js/screens/profile.js)
use super::common::hm;
use super::results::history;
use super::social::attempt;
use super::stats::stats;
use crate::cloud::{self, err_key, username_ok};
use crate::flags::{country_list, country_name, flag};
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use nd_core::i18n::{lang, t, tv};
use nd_core::{json::J, numbers::fmt1, state};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement};
use yew::prelude::*;

// ---------- small form helpers ----------
struct Field {
    label: &'static str,
    /// text, email or password
    kind: &'static str,
    icon: &'static str,
    auto: &'static str,
    hint: &'static str,
    error: String,
}
impl Field {
    fn new(label: &'static str, kind: &'static str, icon: &'static str, auto: &'static str) -> Field {
        Field { label, kind, icon, auto, hint: "", error: String::new() }
    }
    fn hint(self, k: &str) -> Field {
        Field { hint: t(k), ..self }
    }
    fn error(self, e: impl Into<String>) -> Field {
        Field { error: e.into(), ..self }
    }
    /// clean: what of the typed text is taken
    fn draw(self, v: Sig<String>, show: Sig<bool>, clean: fn(&str) -> String, enter: impl Fn() + 'static) -> Html {
        let (secret, visible) = (self.kind == "password", show.get());
        let oninput = move |e: InputEvent| {
            let f = e.target_unchecked_into::<HtmlInputElement>();
            let x = clean(&f.value());
            if x != f.value() {
                f.set_value(&x);
            }
            v.set(x);
        };
        let bad = !self.error.is_empty();
        let below = if bad { self.error.clone() } else { self.hint.into() };
        html! {
            <label class="field" style="gap:6px">
                <span class="label-l">{t(self.label)}</span>
                <div class="tf-wrap">
                    if !self.icon.is_empty() { {tf_icon(self.icon)} }
                    <input class={format!("textfield{}{}", if self.icon.is_empty() { "" } else { " with-icon" }, if bad { " err" } else { "" })} type={if secret && visible { "text" } else { self.kind }} value={v.get()} autocomplete={Some(self.auto).filter(|a| !a.is_empty())}
                        {oninput} onkeydown={on_enter(enter)} />
                    if secret { <button type="button" class="btn icon-btn tf-eye" onclick={move |_: MouseEvent| show.set(!visible)} aria-label={t("auth.showPw")}>{icon(if visible { "visibility_off" } else { "visibility" })}</button> }
                </div>
                if !below.is_empty() { <span class={if bad { "body-s err-text" } else { "body-s muted" }} style="padding-left:4px">{below}</span> }
            </label>
        }
    }
}
fn tf_icon(n: &str) -> Html {
    html! { <span class="msr tf-icon" aria-hidden="true">{n}</span> }
}
fn as_is(s: &str) -> String {
    s.into()
}
fn no_space(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}
fn short(s: &str) -> String {
    s.chars().take(24).collect()
}
fn email_ok(e: &str) -> bool {
    let e = e.trim();
    let Some((a, b)) = e.split_once('@') else { return false };
    let dot = b.char_indices().any(|(i, c)| c == '.' && i > 0 && i + 1 < b.len());
    !a.is_empty() && !b.contains('@') && dot && !e.contains(char::is_whitespace)
}
fn head(ic: &str, title: &str) -> Html {
    html! { <><div class="icon-head">{icon_s(ic, 36)}</div><div class="headline-s" style="text-align:center">{t(title)}</div></> }
}
fn note(text: impl Into<Html>) -> Html {
    html! { <div class="body-m muted" style="text-align:center">{text.into()}</div> }
}

fn forgot_dialog(first: String) {
    let done = open_dialog(move |c, close: Close<()>| {
        let (email, show, busy, sent, err) = (c.sig(first), c.sig(false), c.sig(false), c.sig(false), c.sig(String::new()));
        let send = move || {
            if !email_ok(&email.get()) {
                return err.set(t("auth.err.email").into());
            }
            busy.set(true);
            err.set(String::new());
            spawn(async move {
                match cloud::send_reset(email.get().trim()).await {
                    Ok(()) => sent.set(true),
                    Err(e) => err.set(t(err_key(&e)).into()),
                }
                busy.set(false);
            });
        };
        move || if sent.get() {
            html! { <>{head("mark_email_read", "auth.resetSentTitle")}{note(tv("auth.resetSent", &[("email", &email.get())]))}<div class="actions">{btn("filled", "", t("common.ok"), move || close.cancel())}</div></> }
        } else {
            html! { <>
                {head("lock_reset", "auth.forgotTitle")}{note(t("auth.forgotText"))}
                {Field::new("auth.email", "email", "mail", "email").error(err.get()).draw(email, show, as_is, send)}
                <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn_if(!busy.get(), "filled", "send", t("auth.sendLink"), send)}</div>
            </> }
        }
    });
    spawn(async { let _ = done.await; });
}
pub fn new_password_dialog() {
    let done = open_dialog(|c, close: Close<()>| {
        let recovery = state::get()["cloud"]["recovery"].yes();
        let (cur, pw, pw2, err, busy) = (c.sig(String::new()), c.sig(String::new()), c.sig(String::new()), c.sig(String::new()), c.sig(false));
        let eyes = [c.sig(false), c.sig(false), c.sig(false)];
        let save = move || {
            let say = |k: &str| err.set(t(k).into());
            if !recovery && cur.with(String::is_empty) {
                return say("auth.err.required");
            }
            if pw.with(|p| p.encode_utf16().count() < 6) {
                return say("auth.err.weakPassword");
            }
            if pw.get() != pw2.get() {
                return say("auth.err.mismatch");
            }
            busy.set(true);
            spawn(async move {
                match cloud::set_new_password(&pw.get(), &cur.get()).await {
                    Ok(()) => {
                        snack(t("auth.pwChanged"));
                        close.with(());
                    }
                    Err(e) => {
                        err.set(t(err_key(&e)).into());
                        busy.set(false);
                    }
                }
            });
        };
        let cancel = move || {
            state::update(|s| {
                s.at("cloud").set("recovery", false);
            });
            close.cancel();
        };
        move || html! { <>
            {head("password", "auth.newPwTitle")}
            if !recovery { {Field::new("auth.currentPw", "password", "", "current-password").draw(cur, eyes[0], as_is, || {})} }
            {Field::new("auth.newPw", "password", "", "new-password").hint("auth.pwHint").draw(pw, eyes[1], as_is, || {})}
            {Field::new("auth.newPw2", "password", "", "new-password").error(err.get()).draw(pw2, eyes[2], as_is, save)}
            <div class="actions">{btn("text", "", t("common.cancel"), cancel)}{btn_if(!busy.get(), "filled", "", t("common.save"), save)}</div>
        </> }
    });
    spawn(async { let _ = done.await; });
}
/// Delete the account for good (asks for the password, or for the username when there is no password).
fn delete_account_dialog() {
    let done = open_dialog(|c, close: Close<()>| {
        let (pw, show, err, busy) = (c.sig(String::new()), c.sig(false), c.sig(String::new()), c.sig(false));
        let google = state::get()["account"]["noPw"].yes();
        let del = move || {
            if pw.with(String::is_empty) {
                return err.set(t("auth.err.required").into());
            }
            busy.set(true);
            spawn(async move {
                match cloud::delete_account(&pw.get()).await {
                    Ok(()) => {
                        snack(t("profile.deleted"));
                        close.with(());
                    }
                    Err(e) => {
                        err.set(t(err_key(&e)).into());
                        busy.set(false);
                    }
                }
            });
        };
        move || html! { <>
            {head("person_remove", "profile.deleteQ")}{note(t(if google { "profile.deleteGoogle" } else { "profile.deleteText" }))}
            {if google { Field::new("auth.username", "text", "alternate_email", "off") } else { Field::new("auth.currentPw", "password", "", "current-password") }.error(err.get()).draw(pw, show, as_is, del)}
            <div class="actions">{btn("text", "", t("common.cancel"), move || close.cancel())}{btn_if(!busy.get(), "danger", "", t("profile.deleteAccount"), del)}</div>
        </> }
    });
    spawn(async { let _ = done.await; });
}
fn username_dialog() {
    name_dialog(false);
}
/// The first time with Google: the account has no username of its own yet.
pub fn pick_name_dialog() {
    state::update(|s| {
        s.at("cloud").set("pickName", false);
    });
    name_dialog(true);
}
fn name_dialog(first: bool) {
    let done = open_dialog(move |c, close: Close<()>| {
        let (v, show, err) = (c.sig(if first { String::new() } else { state::get()["account"]["username"].text() }), c.sig(false), c.sig(String::new()));
        let save = move || spawn(async move {
            match cloud::change_username(v.get().trim()).await {
                Ok(()) => {
                    snack(t("profile.usernameSaved"));
                    close.with(());
                }
                Err(e) => err.set(t(err_key(&e)).into()),
            }
        });
        move || html! { <>
            if first { {head("alternate_email", "auth.pickName")}{note(t("auth.pickNameText"))} } else { <div class="headline-s">{t("auth.username")}</div> }
            {Field::new("auth.username", "text", "alternate_email", "").hint("auth.usernameHint").error(err.get()).draw(v, show, no_space, save)}
            <div class="actions">{btn("text", "", t(if first { "auth.later" } else { "common.cancel" }), move || close.cancel())}{btn("filled", "", t("common.save"), save)}</div>
        </> }
    });
    spawn(async { let _ = done.await; });
}

// ---------- sign in / sign up ----------
fn google_label() -> Html {
    html! { <>
        <svg width="20" height="20" viewBox="0 0 48 48" aria-hidden="true">
            <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
            <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
            <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
            <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
        </svg>
        {t("auth.google")}
    </> }
}
fn auth_card() -> Html {
    view("auth", |c: Cx| {
        let text = || c.sig(String::new());
        let (email, username, display, pw, pw2) = (text(), text(), text(), text(), text());
        let (up, err, busy, done) = (c.sig(false), c.sig(Vec::<(&'static str, &'static str)>::new()), c.sig(false), c.sig(None::<String>));
        let eyes = [c.sig(false), c.sig(false), c.sig(false)];
        let google = c.sig(false);
        spawn(async move {
            if cloud::google_on().await {
                google.set(true);
            }
        });
        let with_google = move || {
            if busy.get() {
                return;
            }
            busy.set(true);
            err.set(vec![]);
            spawn(async move {
                match cloud::google_start().await {
                    Ok(()) if crate::native::in_app() => snack(t("auth.googleGo")),
                    Ok(()) => {}
                    Err(e) => err.set(vec![("form", err_key(&e))]),
                }
                busy.set(false);
            });
        };
        let submit = move || {
            let mut e = vec![];
            if !email.with(|x| email_ok(x)) {
                e.push(("email", "auth.err.email"));
            }
            if up.get() {
                if !username.with(|x| username_ok(x)) {
                    e.push(("username", "auth.err.usernameFormat"));
                }
                if pw.with(|p| p.encode_utf16().count() < 6) {
                    e.push(("pw", "auth.err.weakPassword"));
                } else if pw.get() != pw2.get() {
                    e.push(("pw2", "auth.err.mismatch"));
                }
            } else if pw.with(String::is_empty) {
                e.push(("pw", "auth.err.required"));
            }
            let ok = e.is_empty();
            err.set(e);
            if !ok || busy.get() {
                return;
            }
            busy.set(true);
            spawn(async move {
                let (mail, user, name) = (email.get().trim().to_string(), username.get(), display.get());
                let r = if up.get() {
                    cloud::sign_up(&mail, user.trim(), &pw.get(), &name).await.map(|confirm| if confirm { done.set(Some(mail)) } else { snack(tv("auth.welcome", &[("name", &if name.trim().is_empty() { &user } else { name.trim() })])) })
                } else {
                    cloud::sign_in(&mail, &pw.get()).await.map(|()| snack(t("auth.signedIn")))
                };
                if let Err(e) = r {
                    let k = err_key(&e);
                    err.set(vec![(if k.contains("username") { "username" } else if matches!(k, "auth.err.email" | "auth.err.emailTaken") { "email" } else { "form" }, k)]);
                }
                busy.set(false);
            });
        };
        move || {
            if let Some(mail) = done.get() {
                let back = move || {
                    done.set(None);
                    up.set(false);
                };
                return html! { <div class="card stack" style="align-items:center;text-align:center">
                    {icon_s("mark_email_unread", 40)}
                    <div class="title-l">{t("auth.confirmTitle")}</div>
                    <div class="body-m muted">{tv("auth.confirmText", &[("email", &mail)])}</div>
                    {btn("tonal", "", t("auth.toSignIn"), back)}
                </div> };
            }
            let (new, wait) = (up.get(), busy.get());
            let e = |k: &str| err.with(|l| l.iter().find(|x| x.0 == k).map_or("", |x| t(x.1)));
            let first = Field::new("auth.password", "password", "lock", if new { "new-password" } else { "current-password" }).error(e("pw"));
            let switch_to = move |v: bool| {
                up.set(v);
                err.set(vec![]);
            };
            html! { <div class="card stack">
                <div class="row">{icon("cloud_sync")}<div class="grow"><div class="title-m">{t("auth.cardTitle")}</div><div class="body-s muted">{t("auth.cardText")}</div></div></div>
                {seg("", &new, vec![opt(false, t("auth.signIn")), opt(true, t("auth.signUp"))], switch_to)}
                if google.get() {
                    {btn_if(!wait, "tonal m block", "", google_label(), with_google)}
                    <div class="body-s muted" style="text-align:center">{t("auth.or")}</div>
                }
                {Field::new("auth.email", "email", "mail", "email").error(e("email")).draw(email, eyes[2], as_is, || {})}
                if new {
                    {Field::new("auth.username", "text", "alternate_email", "username").hint("auth.usernameHint").error(e("username")).draw(username, eyes[2], no_space, || {})}
                    {Field::new("auth.displayName", "text", "badge", "nickname").hint("auth.displayNameHint").draw(display, eyes[2], short, || {})}
                }
                {if new { first.hint("auth.pwHint") } else { first }.draw(pw, eyes[0], as_is, move || if !up.get() { submit() })}
                if new { {Field::new("auth.password2", "password", "lock", "new-password").error(e("pw2")).draw(pw2, eyes[1], as_is, submit)} }
                if !e("form").is_empty() { <div class="err-box">{icon("error")}{e("form")}</div> }
                {btn_if(!wait, "filled m block", if new { "person_add" } else { "login" }, t(if wait { "auth.wait" } else if new { "auth.createAccount" } else { "auth.signIn" }), submit)}
                if !new { {btn("text block", "", t("auth.forgot"), move || forgot_dialog(email.get()))} }
            </div> }
        }
    })
}

// ---------- friends ----------
fn friends() -> Html {
    view("friends", |c: Cx| {
        c.store();
        let (q, busy) = (c.sig(String::new()), c.sig(false));
        let add = move || {
            let name = q.get().trim().to_string();
            let st = state::get();
            if name.is_empty() || busy.get() {
                return;
            }
            if name.to_lowercase() == st["account"]["username"].s().to_lowercase() {
                return snack(t("friends.self"));
            }
            busy.set(true);
            spawn(async move {
                let r = async {
                    let Some(u) = cloud::find_user(&name).await? else {
                        snack(tv("friends.notFound", &[("name", &name)]));
                        return Ok(());
                    };
                    if ["friends", "friendReqs"].iter().any(|k| st[*k].a().iter().any(|f| f["id"] == u["id"])) {
                        snack(t("friends.err.exists"));
                        return Ok(());
                    }
                    cloud::send_friend_request(u["id"].s()).await?;
                    snack(tv("friends.sent", &[("name", &u["username"].text())]));
                    q.set(String::new());
                    cloud::Res::Ok(())
                }.await;
                if let Err(e) = r {
                    snack(t(err_key(&e)));
                }
                busy.set(false);
            });
        };
        move || {
            let st = state::get();
            let l = st["friends"].a();
            let (incoming, outgoing): (Vec<&J>, Vec<&J>) = st["friendReqs"].a().iter().partition(|r| r["incoming"].yes());
            let ask = |f: &J| {
                let (fid, no, name) = (f["fid"].text(), f["fid"].text(), f["name"].text());
                let accept = move || {
                    let fid = fid.clone();
                    attempt(async move { cloud::accept_friend(&fid).await }, tv("friends.accepted", &[("name", &name)]));
                };
                let decline = move || {
                    let no = no.clone();
                    cloud::quietly(async move { cloud::remove_friend(&no).await });
                };
                html! { <div class="list-item" style="cursor:default">
                    {avatar(&state::friend_player(f), "")}<div class="grow" style="min-width:0"><div class="title-s ellipsis">{f["name"].text()}</div>if f["username"].yes() { <div class="meta ellipsis">{"@"}{f["username"].text()}</div> }</div>
                    {btn("filled s", "", t("friends.accept"), accept)}
                    {icon_btn("", "close", t("friends.decline"), decline)}
                </div> }
            };
            let one = |f: &J| {
                let (id, fid, name, s) = (f["id"].text(), f["fid"].text(), f["name"].text(), &f["stats"]);
                let open = move |e: MouseEvent| {
                    // the button in the row has its own job
                    let on_button = e.target().and_then(|x| x.dyn_into::<web_sys::Element>().ok()).is_some_and(|x| x.closest("button").ok().flatten().is_some());
                    if !on_button {
                        go(&format!("#/friend/{id}"));
                    }
                };
                let remove = move || {
                    let (fid, title) = (fid.clone(), tv("friends.removeQ", &[("name", &name)]));
                    spawn(async move {
                        if confirm(Ask { title, text: String::new(), ok: t("friends.remove"), cancel: t("common.cancel"), icon: "", danger: true }).await {
                            cloud::quietly(async move { cloud::remove_friend(&fid).await });
                        }
                    });
                };
                let sub = if s["matches"].yes() {
                    format!("⌀ {} · {} {}{}", fmt1(s["avg"].n()), s["matches"].text(), t("stats.matchesShort"), if s["t180"].yes() { format!(" · 180×{}", s["t180"].text()) } else { String::new() })
                } else { t("players.noGames").into() };
                html! { <div class="list-item" onclick={open}>
                    {avatar(&state::friend_player(f), "l")}
                    <div class="grow"><div class="title-m">{f["name"].text()}</div><div class="meta">{sub}</div></div>
                    {icon_btn("", "person_remove", t("friends.remove"), remove)}
                </div> }
            };
            html! { <div class="card stack">
                <div class="row between"><div class="title-m">{t("friends.title")}{" "}<span class="muted body-m">{l.len()}</span></div>
                    {icon_btn("", "refresh", t("profile.sync"), || cloud::quietly(cloud::load_friends()))}</div>
                <div class="row" style="gap:8px">
                    <div class="tf-wrap grow">{tf_icon("person_search")}<input class="textfield with-icon" placeholder={t("friends.searchPh")} value={q.get()} oninput={typed(move |v| q.set(no_space(&v)))} onkeydown={on_enter(add)} /></div>
                    {btn_if(!busy.get() && !q.with(String::is_empty), "filled", "person_add", t("common.add"), add)}
                </div>
                if !incoming.is_empty() { <div class="label-l muted">{t("friends.incoming")}</div><div class="list">{ for incoming.into_iter().map(ask) }</div> }
                if l.is_empty() { <div class="body-m muted" style="text-align:center;padding:8px">{t("friends.empty")}</div> } else { <div class="list">{ for l.iter().map(one) }</div> }
                if !outgoing.is_empty() { <div class="body-s muted">{t("friends.pending")}{": "}{outgoing.iter().map(|f| f["name"].text()).collect::<Vec<_>>().join(", ")}</div> }
            </div> }
        }
    })
}

// ---------- country ----------
/// Lower case without accents
fn plain(s: &str) -> String {
    let n = String::from(js_sys::JsString::from(s).to_locale_lower_case(Some(lang())).normalize("NFD"));
    n.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect()
}
/// The country of this device, as far as the browser tells
fn home_country() -> String {
    let l: Vec<String> = js::to_j(&js::navigator("languages")).a().iter().map(J::text).collect();
    let l = if l.is_empty() { vec![js::navigator("language").as_string().unwrap_or_default()] } else { l };
    if let Some(c) = l.iter().find_map(|l| l.split('-').nth(1)) {
        return c.to_uppercase();
    }
    match l[0].to_lowercase().get(..2).unwrap_or("") { "en" => "GB".into(), k @ ("tr" | "de" | "nl" | "fr" | "es" | "it" | "pl" | "pt") => k.to_uppercase(), _ => String::new() }
}
/// Searchable country list; answers the code, "" to clear it
fn country_dialog(current: String) -> impl std::future::Future<Output = Option<String>> {
    open_dialog(move |c, close: Close<String>| {
        let (q, r, home) = (c.sig(String::new()), NodeRef::default(), home_country());
        focus_soon(&r);
        let all: Vec<_> = country_list().into_iter().map(|(code, name)| (code, plain(&name), name)).collect();
        move || {
            let (typed_text, n) = (q.get(), plain(&q.get()));
            let mut l: Vec<_> = all.iter().filter(|c| n.is_empty() || c.1.contains(&n) || c.0.eq_ignore_ascii_case(&typed_text)).collect();
            // the phone's own region first, then names that start with the search, then the rest
            l.sort_by_key(|c| if c.0 == home { 0 } else if !n.is_empty() && c.1.starts_with(&n) { 1 } else { 2 });
            html! { <>
                <div class="row between"><div class="headline-s">{t("profile.country")}</div>{icon_btn("", "close", t("common.close"), move || close.cancel())}</div>
                <div class="field-wrap">{icon("search")}<input ref={&r} class="textfield" placeholder={t("profile.countrySearch")} value={typed_text} oninput={typed(move |v| q.set(v))} /></div>
                <div class="country-list">
                    if !current.is_empty() { <button class="country-row clear" onclick={move |_: MouseEvent| close.with(String::new())}>{icon("block")}<span class="grow">{t("profile.countryNone")}</span></button> }
                    { for l.iter().map(|(code, _, name)| {
                        let (code, on) = (*code, *code == current);
                        html! { <button class={if on { "country-row on" } else { "country-row" }} onclick={move |_: MouseEvent| close.with(code.into())}>{flag(code)}<span class="grow">{name}</span>if on { {icon("check")} }</button> }
                    }) }
                    if l.is_empty() { <div class="body-m muted" style="padding:16px;text-align:center">{t("profile.countryNoMatch")}</div> }
                </div>
            </> }
        }
    })
}
fn pick_country() {
    spawn(async {
        let Some(code) = country_dialog(state::me_player(&state::get())["country"].text()).await else { return };
        snack(match cloud::set_country(Some(&*code).filter(|c| !c.is_empty())).await {
            Ok(()) if code.is_empty() => t("profile.countryCleared").into(),
            Ok(()) => tv("profile.countrySaved", &[("name", &country_name(&code))]),
            Err(_) => t("profile.countryCloudErr").into(),
        });
    });
}

// ---------- picture ----------
fn set_photo(v: J) {
    state::update(|s| {
        s.at("profile").set("photo", v);
    });
}
fn pick_photo(e: Event) {
    let f = e.target_unchecked_into::<HtmlInputElement>();
    let file = f.files().and_then(|l| l.get(0));
    f.set_value("");
    let Some(file) = file else { return };
    spawn(async move {
        let r = async {
            let (blob, url) = cloud::square_image(&file).await?;
            set_photo(url.into());
            if state::get()["account"].yes() {
                cloud::upload_avatar(blob).await?;
            }
            cloud::Res::Ok(())
        }.await;
        snack(t(match &r { Ok(()) => "profile.photoSaved", Err(e) => err_key(e) }));
    });
}
fn remove_photo() {
    set_photo(J::Null);
    if state::get()["account"].yes() {
        cloud::quietly(cloud::remove_avatar());
    }
}
fn sync() {
    spawn(async {
        cloud::sync_all().await;
        snack(t("profile.synced"));
    });
}
fn sign_out() {
    spawn(async {
        let text = format!("{} {}", t("profile.signOutText"), t("profile.signOutAlso"));
        if confirm(Ask { title: t("profile.signOutQ").into(), text, ok: t("profile.signOut"), cancel: t("common.cancel"), icon: "", danger: false }).await {
            let _ = cloud::sync_matches().await; // upload what is left before the device forgets this account's games
            let n = cloud::only_here();
            if n > 0 && !confirm(Ask { title: tv("profile.unsentQ", &[("n", &n)]), text: t("profile.unsentText").into(), ok: t("profile.unsentOk"), cancel: t("common.cancel"), icon: "warning", danger: true }).await {
                return;
            }
            if let Err(e) = cloud::sign_out().await {
                return snack(t(err_key(&e)));
            }
            snack(t("profile.signedOut"));
        }
    });
}
fn account_list(acc: &J, c: &J) -> Html {
    let row = |ic: &str, title: &str, sub: String, control: Html| html! {
        <div class="setting">{icon(ic)}if sub.is_empty() { <div class="grow title-s">{t(title)}</div> } else { <div class="grow"><div class="title-s">{t(title)}</div><div class="body-s muted">{sub}</div></div> }{control}</div>
    };
    let last = if c["lastSync"].yes() { tv("profile.lastSync", &[("t", &js::date(js::time_of(&c["lastSync"]), "toLocaleTimeString", "", &hm()))]) } else { "–".into() };
    let last = if c["lastError"].yes() { format!("{last} · {}", t("auth.err.network")) } else { last };
    html! { <div class="list">
        {row("sync", "profile.sync", last, btn_if(c["syncing"].no(), "tonal s", "", t("profile.syncNow"), sync))}
        {row("alternate_email", "auth.username", format!("@{} · {}", acc["username"].text(), t("profile.usernameSub")), btn("tonal s", "", t("common.edit"), username_dialog))}
        if acc["noPw"].no() { {row("password", "profile.changePw", String::new(), btn("tonal s", "", t("common.edit"), new_password_dialog))} }
        {row("logout", "profile.signOut", String::new(), btn("danger s", "", t("profile.signOut"), sign_out))}
        {row("person_remove", "profile.deleteAccount", t("profile.deleteSub").into(), btn("danger s", "", t("common.delete"), delete_account_dialog))}
    </div> }
}

/// tab: "stats", "history", "account", or "" for the usual one. pid: whose statistics
pub fn profile(tab: &'static str, pid: &str) -> Html {
    let pid = pid.to_string();
    view(format!("profile-{tab}-{pid}"), move |c: Cx| {
        c.store();
        let me_in = move || state::get()["account"]["uid"].text();
        let tab = c.sig(if !tab.is_empty() { tab } else if me_in().is_empty() && cloud::enabled() { "account" } else { "stats" });
        let (name, file) = (c.sig(None::<String>), NodeRef::default());
        c.watch(me_in, |id| if !id.is_empty() {
            cloud::quietly(cloud::load_friends());
        });
        // wide screens: friends on the left, my stats/history in the middle, my profile on the right
        let mq = js::window().match_media("(min-width: 1180px)").ok().flatten().map(Rc::new);
        if let Some(m) = &mq {
            c.listen(m, "change", move |_| c.draw());
        }
        let save_name = move || {
            let v = name.get().unwrap_or_default().trim().to_string();
            let acc = state::get()["account"].yes();
            if v.is_empty() && !acc {
                return name.set(None);
            }
            spawn(async move {
                if acc {
                    if let Err(e) = cloud::set_display_name(&v).await {
                        return snack(t(err_key(&e)));
                    }
                } else {
                    state::update(|s| {
                        s.at("profile").set("name", v);
                    });
                }
                name.set(None);
            });
        };
        move || {
            let st = state::get();
            let (me, acc, cl) = (state::me_player(&st), &st["account"], &st["cloud"]);
            let wide = mq.as_ref().is_some_and(|m| m.matches());
            let cur = if wide && tab.get() == "account" { "stats" } else { tab.get() };
            let mut tabs = vec![opt_icon("stats", t("nav.stats"), "monitoring"), opt_icon("history", t("nav.history"), "history")];
            if !wide {
                tabs.push(opt_icon("account", t("profile.accountTab"), "group"));
            }
            let click = with!(file; move |_: MouseEvent| if let Some(f) = file.cast::<HtmlElement>() {
                f.click();
            });
            let first = if acc.yes() { acc["displayName"].text() } else { st["profile"]["name"].text() };
            let small = |ic: &str| icon_s(ic, 13);
            let card = html! {
                <section class="me-card">
                    <div class="me-top">
                        <div class="avatar-edit">
                            {avatar(&me, "xl")}
                            <button class="btn icon-btn filled s cam" title={t("profile.changePhoto")} onclick={click}>{icon_s("photo_camera", 18)}</button>
                            <input type="file" accept="image/*" ref={&file} hidden=true onchange={pick_photo} />
                        </div>
                        <div class="me-id">
                            if let Some(v) = name.get() {
                                <div class="row" style="gap:6px">
                                    <input class="textfield" value={v} maxlength="24" placeholder={if acc.yes() { acc["username"].text() } else { t("players.name").into() }} oninput={typed(move |v| name.set(Some(v)))} onkeydown={on_enter(save_name)} />
                                    {icon_btn("filled", "check", t("common.save"), save_name)}</div>
                            } else { <button class="name-btn" onclick={move |_: MouseEvent| name.set(Some(first.clone()))}><span class="headline-s">{me["name"].text()}</span>{icon_s("edit", 18)}</button> }
                            if acc.yes() {
                                <div class="me-meta"><span>{"@"}{acc["username"].text()}</span><span class="badge win">{small("verified")}{" "}{t("profile.online")}</span></div>
                                <div class="me-mail ellipsis">{acc["email"].text()}</div>
                            } else { <div class="me-meta"><span class="badge">{small("cloud_off")}{" "}{t("profile.offline")}</span></div> }
                        </div>
                    </div>
                    <div class="me-actions">
                        <button class="country-btn" onclick={|_: MouseEvent| pick_country()}>if me["country"].yes() { {flag(me["country"].s())}<span>{country_name(me["country"].s())}</span> } else { {icon_s("flag", 18)}<span>{t("profile.pickCountry")}</span> }{icon_s("expand_more", 18)}</button>
                        if me["photo"].yes() { {btn("text s", "hide_image", t("profile.removePhoto"), remove_photo)} }
                    </div>
                </section>
            };
            let account = || if acc.yes() { account_list(acc, cl) } else { Html::default() };
            // friends (or sign-in); friends open their own page with their stats
            let social = || if !cloud::enabled() { html! { <div class="card row">{icon("cloud_off")}<div class="grow body-m">{t("profile.noCloud")}</div></div> } } else if acc.yes() { friends() } else { auth_card() };
            let pick = move |v: &'static str| {
                tab.set(v);
                if v != "stats" && js::hash().starts_with("#/stats") {
                    let _ = js::window().history().and_then(|h| h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("#/profile")));
                }
            };
            let main = html! {
                <div class="pl-main stack">
                    {seg("", &cur, tabs, pick)}
                    { match cur { "stats" => stats(&pid, true), "history" => history(), _ => html! { <>{social()}{account()}</> } } }
                </div>
            };
            html! {
                <div class="screen-enter stack profile-screen">
                    {top_bar(t("nav.profile"), "", if acc.yes() { icon_btn("", if cl["syncing"].yes() { "sync" } else { "cloud_done" }, t("profile.sync"), sync) } else { Html::default() })}
                    if wide {
                        <div class="profile-layout">
                            <aside class="pl-side pl-friends stack">{social()}</aside>
                            {main}
                            <aside class="pl-side pl-me stack">{card}{account()}</aside>
                        </div>
                    } else { {card}{main} }
                </div>
            }
        }
    })
}
