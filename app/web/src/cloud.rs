//! Accounts on Supabase: sign-in, password reset, photo, matches, friends and messages. Everything goes on working without a
//! connection or an account. The Supabase library itself stays JavaScript (vendor/supabase.js) and is called by name. (js/cloud.js)
use crate::js;
use crate::native;
use crate::ui::{snack, spawn};
use crate::view::*;
use nd_core::{env, i18n::t, jo, json::J, numbers, remote, state};
use std::cell::{Cell, RefCell};
use std::future::Future;
use wasm_bindgen::{prelude::*, JsCast};

/// The public address and key of the server, from the same file the JavaScript version uses
const CONFIG: &str = include_str!("../../../js/config.js");
fn config(name: &str) -> &'static str {
    CONFIG.split_once(name).and_then(|(_, r)| r.split('\'').nth(1)).unwrap_or("")
}
pub fn server() -> &'static str {
    config("SUPABASE_URL")
}
pub fn enabled() -> bool {
    !server().is_empty() && !config("SUPABASE_ANON_KEY").is_empty()
}
pub fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() })
}
pub fn username_ok(s: &str) -> bool {
    (3..=20).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
}
fn site() -> String {
    if native::desk().is_some() {
        return "https://tunagirit.github.io/ninedarter/".into();
    }
    let l = js::window().location();
    l.origin().unwrap_or_default() + &l.pathname().unwrap_or_default()
}
pub fn uid() -> Option<String> {
    let s = state::get();
    s["account"]["uid"].is_str().then(|| s["account"]["uid"].text())
}

// ---------- the library ----------
#[derive(Clone, Debug, Default)]
pub struct Fail {
    pub message: String,
    pub code: String,
}
impl From<JsValue> for Fail {
    fn from(e: JsValue) -> Fail {
        Fail { message: js::message(&e), code: js::get(&e, "code").as_string().unwrap_or_default() }
    }
}
impl From<&str> for Fail {
    fn from(m: &str) -> Fail {
        Fail { message: m.into(), code: String::new() }
    }
}
pub type Res<T> = Result<T, Fail>;

/// The client; loads the library the first time
pub async fn sb() -> Res<JsValue> {
    thread_local!(static CLIENT: RefCell<Option<js_sys::Promise>> = const { RefCell::new(None) });
    if !enabled() {
        return Err("not-configured".into());
    }
    let p = CLIENT.with_borrow_mut(|c| c.get_or_insert_with(|| wasm_bindgen_futures::future_to_promise(make_client())).clone());
    let r = wasm_bindgen_futures::JsFuture::from(p).await;
    if r.is_err() {
        CLIENT.replace(None); // offline at the first try: load it again later
    }
    Ok(r?)
}
async fn make_client() -> Result<JsValue, JsValue> {
    client_with(jo! { "persistSession": true, "autoRefreshToken": true, "detectSessionInUrl": true, "flowType": "implicit", "storageKey": "ninedarter-auth" }).await
}
async fn client_with(auth: J) -> Result<JsValue, JsValue> {
    if !js::has(&js::global(), "supabase") {
        load_script("vendor/supabase.js").await?;
    }
    js::call(&js::get(&js::global(), "supabase"), "createClient", &[server().into(), config("SUPABASE_ANON_KEY").into(), js::object(&[("auth", js::from_j(&auth))])])
}
async fn load_script(src: &str) -> Result<(), JsValue> {
    let s: web_sys::HtmlScriptElement = js::element("script");
    s.set_src(src);
    let p = js_sys::Promise::new(&mut |ok, no| {
        s.set_onload(Some(&ok));
        s.set_onerror(Some(&no));
        if let Some(h) = js::document().head() {
            let _ = h.append_child(&s);
        }
    });
    wasm_bindgen_futures::JsFuture::from(p).await.map(drop)
}
/// A chain of calls: db("matches").await?.c("select", &["*".into()]).run().await?
pub struct Q(Result<JsValue, JsValue>);
impl Q {
    pub fn of(v: JsValue) -> Q {
        Q(Ok(v))
    }
    pub fn c(self, name: &str, args: &[JsValue]) -> Q {
        Q(self.0.and_then(|o| js::call(&o, name, args)))
    }
    pub fn eq(self, col: &str, v: &str) -> Q {
        self.c("eq", &[col.into(), v.into()])
    }
    /// The whole answer: { data, error, ... }; Err when there is an error in it
    pub async fn raw(self) -> Res<JsValue> {
        let r = js::wait(self.0).await?;
        let e = js::get(&r, "error");
        if e.is_truthy() {
            return Err(e.into());
        }
        Ok(r)
    }
    pub async fn run(self) -> Res<J> {
        Ok(js::to_j(&js::get(&self.raw().await?, "data")))
    }
}
pub async fn db(table: &str) -> Res<Q> {
    Ok(Q::of(sb().await?).c("from", &[table.into()]))
}
pub async fn rpc(name: &str, args: J) -> Res<J> {
    Q::of(sb().await?).c("rpc", &[name.into(), js::from_j(&args.or(J::obj()))]).run().await
}
async fn auth() -> Res<Q> {
    Ok(Q::of(js::get(&sb().await?, "auth")))
}
pub async fn bucket(name: &str) -> Res<Q> {
    Ok(Q::of(js::get(&sb().await?, "storage")).c("from", &[name.into()]))
}
/// The signed-in user of the library (not of the saved data)
pub async fn session_user() -> Res<Option<String>> {
    let r = auth().await?.c("getSession", &[]).raw().await?;
    Ok(js::path(&r, "data.session.user.id").as_string())
}
/// The live connection uses the rights of this account.
pub async fn live_auth() -> Res<JsValue> {
    let c = sb().await?;
    let r = auth().await?.c("getSession", &[]).raw().await?;
    if let Some(t) = js::path(&r, "data.session.access_token").as_string() {
        let _ = js::call(&js::get(&c, "realtime"), "setAuth", &[t.into()]);
    }
    Ok(c)
}
pub fn remove_channel(ch: Option<JsValue>) {
    if let Some(ch) = ch {
        spawn(async move {
            if let Ok(c) = sb().await {
                let _ = js::wait(js::call(&c, "removeChannel", &[ch])).await;
            }
        });
    }
}
/// Do it, and never mind if it does not work.
pub fn quietly<T>(f: impl Future<Output = Res<T>> + 'static) {
    spawn(async { drop(f.await) });
}

const COLS: &str = "id,username,display_name,avatar_url,country,stats";
fn set_cloud(patch: J) {
    state::update(|s| s.at("cloud").merge(&patch));
}
fn photo(u: &J) -> J {
    remote::safe_photo(u, server()).map_or(J::Null, J::from)
}
fn stamp() -> String {
    js::iso(js::now())
}
async fn change_profile(patch: J) -> Res<()> {
    let id = uid().ok_or("not-signed-in")?;
    db("profiles").await?.c("update", &[js::from_j(&patch)]).eq("id", &id).run().await.map(drop)
}
/// Fields of the account and of the local profile
fn set_me(account: J, profile: J) {
    state::update(|s| {
        if s["account"].yes() {
            s.at("account").merge(&account);
        }
        s.at("profile").merge(&profile);
    });
}

// ---------- start ----------
pub fn init() {
    if !enabled() {
        return;
    }
    google_listen();
    let hash = js::hash();
    let from_mail = ["access_token=", "error_description=", "type=recovery"].iter().any(|k| hash.contains(k));
    spawn(async move {
        let on = Closure::<dyn FnMut(JsValue, JsValue)>::new(|event: JsValue, session: JsValue| match event.as_string().as_deref() {
            Some("PASSWORD_RECOVERY") => set_cloud(jo! { "recovery": true }),
            Some("SIGNED_OUT") => forget(),
            Some("SIGNED_IN" | "INITIAL_SESSION") if session.is_truthy() => {
                let user = js::to_j(&js::get(&session, "user"));
                later(0, move || quietly(load_account(user)));
            }
            _ => {}
        })
        .into_js_value();
        let r = async { js::call(&js::get(&sb().await?, "auth"), "onAuthStateChange", &[on]).map_err(Fail::from) }.await;
        if let Err(e) = r {
            return set_cloud(jo! { "lastError": e.message });
        }
        if from_mail {
            let q = web_sys::UrlSearchParams::new_with_str(hash.trim_start_matches('#'));
            if let Some(e) = q.ok().and_then(|q| q.get("error_description")) {
                set_cloud(jo! { "lastError": e });
            }
            later(50, || {
                if let Ok(h) = js::window().history() {
                    let _ = h.replace_state_with_url(&JsValue::NULL, "", Some(&(site() + "#/profile")));
                }
                if let Ok(e) = web_sys::Event::new("hashchange") {
                    let _ = js::window().dispatch_event(&e);
                }
            });
        }
    });
}
thread_local!(static LEAVING: Cell<bool> = const { Cell::new(false) }); // the player asked for it
/// My matches that the server does not have: waiting for the next try, or refused for good
pub fn only_here() -> usize {
    let (st, me) = (state::get(), uid().unwrap_or_default());
    st["matches"].a().iter().filter(|m| m["remote"].no() && (m["synced"].no() || m["local"].yes()) && m["players"].a().iter().any(|p| p["id"].s() == me)).count()
}
/// Signed out: back to a clean guest, no account identity, no saved players on this device.
/// A session that ran out by itself takes nothing with it that exists only here.
fn forget() {
    let asked = LEAVING.take();
    state::update(|s| {
        let uid = s["account"]["uid"].clone();
        s.set("account", ()).set("friends", J::arr()).set("friendReqs", J::arr()).set("inbox", jo! { "convs": J::arr(), "unread": 0 });
        // the next person on this device must not see this account's games (they stay in the cloud)
        if uid.yes() {
            s.at("matches").list().retain(|m| m["remote"].no() && (!m["players"].a().iter().any(|p| p["id"] == uid) || (!asked && (m["synced"].no() || m["local"].yes()))));
        }
        if asked {
            s.set("players", J::arr()).set("lastSetup", J::obj()).set("paused", J::arr()).set("active", ());
        }
        s.set("profile", jo! { "localId": format!("g{}", env::uid()), "name": "", "photo": (), "hue": 50, "shape": "cookie", "linked": false });
    });
}

async fn load_account(user: J) -> Res<()> {
    let id = user["id"].text();
    let prof = db("profiles").await?.c("select", &[COLS.into()]).eq("id", &id).c("maybeSingle", &[]).run().await.unwrap_or(J::Null);
    let mut acc = jo! {
        "uid": &user["id"], "email": &user["email"], "username": prof["username"].or_no(user["user_metadata"]["username"].or_no("player")),
        "noPw": no_password(&user), "displayName": prof["display_name"].or_no(""), "avatar": photo(&prof["avatar_url"]), "country": prof["country"].or_no(())
    };
    let local = state::get()["profile"].clone();
    // a nationality picked before signing in is uploaded once
    if acc["country"].no() && local["country"].yes() {
        let up = db("profiles").await?.c("update", &[js::from_j(&jo! { "country": &local["country"] })]).eq("id", &id).run().await;
        if up.is_ok() {
            acc.set("country", &local["country"]);
        }
    }
    let swap = |l: &mut J, old: &J, acc: &J| {
        for p in l.list().iter_mut().filter(|p| p["id"] == *old) {
            p.set("id", &acc["uid"]).set("name", &acc["username"]).set("kind", "me");
        }
    };
    state::update(|s| {
        let p = s["profile"].clone();
        s.set("account", &acc);
        // Link the local "me" to this account (first time only) and take the local matches along.
        let old = &p["localId"];
        if p["linked"].no() && *old != acc["uid"] {
            for m in s.at("matches").list().iter_mut().filter(|m| m["players"].a().iter().any(|x| x["id"] == *old)) {
                swap(m.at("players"), old, &acc);
                if m["winner"] == *old {
                    m.set("winner", &acc["uid"]);
                }
                m.set("synced", false);
            }
            if s["active"].yes() {
                swap(s.at("active").at("config").at("players"), old, &acc);
            }
            let kinds: Vec<_> = s["lastSetup"].o().iter().map(|x| x.0.clone()).collect();
            for k in kinds {
                swap(s.at("lastSetup").at(&k).at("players"), old, &acc);
            }
        }
        let mut q = p.clone();
        q.set("localId", &acc["uid"]).set("linked", true).set("name", acc["displayName"].or_no(&acc["username"]));
        q.set("photo", acc["avatar"].or_no(&p["photo"])).set("country", acc["country"].or_no(p["country"].or_no(())));
        s.set("profile", q);
    });
    // A photo picked before signing in only lived on this device: upload it so friends can see it.
    if acc["avatar"].no() && local["photo"].s().starts_with("data:") {
        let url = local["photo"].text();
        quietly(async move {
            let r = js::wait(js::call(&js::global(), "fetch", &[url.into()])).await?;
            upload_avatar(js::wait(js::call(&r, "blob", &[])).await?).await
        });
    }
    if js::storage().is_some_and(|s| s.get_item(ASKED).ok().flatten().is_some() && s.remove_item(ASKED).is_ok()) && *acc["username"].s() == *made_up(&id) {
        set_cloud(jo! { "pickName": true });
    }
    purge_bad();
    spawn(sync_all());
    start_polling();
    Ok(())
}
/// Friends, photos and messages are looked up now and then.
fn start_polling() {
    thread_local!(static ON: Cell<bool> = const { Cell::new(false) });
    if ON.replace(true) {
        return;
    }
    let tick = || {
        if uid().is_some() && !js::hidden() {
            quietly(load_inbox());
            quietly(load_friends());
        }
    };
    every(30000, tick);
    listen_always(&js::document(), "visibilitychange", move |_| tick());
}
pub async fn sync_all() {
    if uid().is_none() {
        return;
    }
    set_cloud(jo! { "syncing": true });
    // at the same time
    let run = |f: std::pin::Pin<Box<dyn Future<Output = Res<()>>>>| wasm_bindgen_futures::future_to_promise(async { f.await.map(|()| JsValue::NULL).map_err(|e| js_sys::Error::new(&e.message).into()) });
    let l: js_sys::Array = [run(Box::pin(sync_matches())), run(Box::pin(load_friends())), run(Box::pin(load_inbox()))].iter().collect();
    match wasm_bindgen_futures::JsFuture::from(js_sys::Promise::all(&l)).await {
        Ok(_) => set_cloud(jo! { "syncing": false, "lastSync": js::now(), "lastError": () }),
        Err(e) => set_cloud(jo! { "syncing": false, "lastError": js::message(&e) }),
    }
}

// ---------- signing in ----------
/// true: the player has to confirm the address first
pub async fn sign_up(email: &str, username: &str, password: &str, display: &str) -> Res<bool> {
    if !username_ok(username) {
        return Err("username-format".into());
    }
    if rpc("username_available", jo! { "u": username }).await?.no() {
        return Err("username-taken".into());
    }
    let o = jo! { "email": email, "password": password, "options": jo! { "data": jo! { "username": username, "display_name": display.trim() }, "emailRedirectTo": site() } };
    let r = auth().await?.c("signUp", &[js::from_j(&o)]).raw().await?;
    Ok(js::path(&r, "data.session").is_falsy())
}
pub async fn sign_in(email: &str, password: &str) -> Res<()> {
    auth().await?.c("signInWithPassword", &[js::from_j(&jo! { "email": email, "password": password })]).raw().await.map(drop)
}

// ---------- Google ----------
/// Set while a sign-in with Google is on its way: a new player then chooses a username.
const ASKED: &str = "ninedarter:google";
const SIDE: &str = "ninedarter-google";
/// The username the server gives somebody who came without one
fn made_up(id: &str) -> String {
    format!("player_{}", id.get(..8).unwrap_or(id))
}
/// Came with Google and never had a password here
fn no_password(user: &J) -> bool {
    let l = user["app_metadata"]["providers"].a();
    !l.is_empty() && !l.iter().any(|p| p.s() == "email")
}
/// Has the project owner switched Google on? The button only shows then.
pub async fn google_on() -> bool {
    let r = async {
        let o = js::from_j(&jo! { "headers": jo! { "apikey": config("SUPABASE_ANON_KEY") } });
        let r = js::wait(js::call(&js::global(), "fetch", &[format!("{}/auth/v1/settings", server()).into(), o])).await?;
        js::wait(js::call(&r, "json", &[])).await
    };
    enabled() && r.await.is_ok_and(|j| js::path(&j, "external.google").as_bool() == Some(true))
}
/// The apps sign in through the browser (Google refuses to do it inside an app) and get a one-time code back.
/// The secret that belongs to the code lies in this client's storage, so it is still there when Android closed the app meanwhile.
async fn side_client() -> Res<Q> {
    let c = client_with(jo! { "persistSession": true, "autoRefreshToken": false, "detectSessionInUrl": false, "flowType": "pkce", "storageKey": SIDE }).await?;
    Ok(Q::of(js::get(&c, "auth")))
}
pub async fn google_start() -> Res<()> {
    let back = native::google_back().await?;
    if let Some(s) = js::storage() {
        let _ = s.set_item(ASKED, "1");
    }
    let ask = jo! { "prompt": "select_account" };
    let Some(back) = back else {
        let o = jo! { "provider": "google", "options": jo! { "redirectTo": site(), "queryParams": ask } };
        return auth().await?.c("signInWithOAuth", &[js::from_j(&o)]).raw().await.map(drop);
    };
    let o = jo! { "provider": "google", "options": jo! { "redirectTo": back, "skipBrowserRedirect": true, "queryParams": ask } };
    let r = side_client().await?.c("signInWithOAuth", &[js::from_j(&o)]).raw().await?;
    let url = js::path(&r, "data.url").as_string().ok_or("no address")?;
    native::open_outside(&url);
    Ok(())
}
async fn google_finish(code: &str) -> Res<()> {
    let r = side_client().await?.c("exchangeCodeForSession", &[code.into()]).raw().await;
    if let Some(s) = js::storage() {
        for k in ["", "-code-verifier", "-user"] {
            let _ = s.remove_item(&format!("{SIDE}{k}"));
        }
    }
    let s = js::path(&r?, "data.session");
    let o = js::object(&[("access_token", js::get(&s, "access_token")), ("refresh_token", js::get(&s, "refresh_token"))]);
    auth().await?.c("setSession", &[o]).raw().await.map(drop)
}
/// The browser hands the code to the app, which tells the page.
fn google_listen() {
    if !native::in_app() {
        return;
    }
    let take = |code: String| {
        spawn(async move {
            let r = if code == "-" { Err(Fail::from("google-stopped")) } else { google_finish(&code).await };
            match r {
                Ok(()) => {
                    snack(t("auth.signedIn"));
                    js::go("#/profile");
                }
                Err(e) => snack(t(match err_key(&e) { "auth.err.network" => "auth.err.network", _ => "auth.err.google" })),
            }
        });
    };
    listen_always(&js::window(), "nd-native", move |e| {
        let d = native::detail(&e);
        if d["type"].s() == "signin" {
            if let Some(c) = d["code"].is_str().then(|| d["code"].text()).or_else(native::google_code) {
                take(c);
            }
        }
    });
    if let Some(c) = native::google_code() {
        take(c); // the app was started again by the browser
    }
}
pub async fn sign_out() -> Res<()> {
    let client = auth().await?;
    LEAVING.set(true);
    let r = client.c("signOut", &[]).raw().await; // SIGNED_OUT arrives before this ends
    LEAVING.set(false);
    // without a connection the session may still be there: then nobody is signed out
    if state::get()["account"].yes() { r.map(drop) } else { Ok(()) }
}
pub async fn send_reset(email: &str) -> Res<()> {
    auth().await?.c("resetPasswordForEmail", &[email.into(), js::from_j(&jo! { "redirectTo": site() })]).raw().await.map(drop)
}
/// Check the current password again before something serious.
async fn verify_password(current: &str) -> Res<()> {
    let email = state::get()["account"]["email"].text();
    if email.is_empty() {
        return Err("not-signed-in".into());
    }
    sign_in(&email, current).await.map_err(|_| "wrong-password".into())
}
/// After a reset by e-mail no current password is needed.
pub async fn set_new_password(password: &str, current: &str) -> Res<()> {
    if state::get()["cloud"]["recovery"].no() {
        verify_password(current).await?;
    }
    auth().await?.c("updateUser", &[js::from_j(&jo! { "password": password })]).raw().await?;
    set_cloud(jo! { "recovery": false });
    Ok(())
}
pub async fn change_username(name: &str) -> Res<()> {
    if !username_ok(name) {
        return Err("username-format".into());
    }
    let free = rpc("username_available", jo! { "u": name }).await.unwrap_or(J::Null).yes();
    let acc = state::get()["account"].clone();
    if !free && name.to_lowercase() != acc["username"].s().to_lowercase() {
        return Err("username-taken".into());
    }
    change_profile(jo! { "username": name, "updated_at": stamp() }).await?;
    set_me(jo! { "username": name }, jo! { "name": acc["displayName"].or_no(name) });
    Ok(())
}
/// The name others see; empty = the username
pub async fn set_display_name(name: &str) -> Res<()> {
    let v: String = name.trim().chars().take(24).collect();
    change_profile(jo! { "display_name": J::from(&v).or_no(()), "updated_at": stamp() }).await?;
    set_me(jo! { "displayName": &v }, jo! { "name": J::from(&v).or_no(&state::get()["account"]["username"]) });
    Ok(())
}

// ---------- photo ----------
/// The middle of a picture as a small square: (file, data URL)
pub async fn square_image(file: &web_sys::File) -> Result<(JsValue, String), JsValue> {
    let size = 256;
    let url = web_sys::Url::create_object_url_with_blob(file)?;
    let img = load_image(&url).await;
    let r = async {
        let img = img?;
        let (w, h) = (f64::from(img.natural_width()), f64::from(img.natural_height()));
        let s = w.min(h);
        let (cv, g) = canvas(size, size);
        g.draw_image_with_html_image_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&img, (w - s) / 2.0, (h - s) / 2.0, s, s, 0.0, 0.0, f64::from(size), f64::from(size))?;
        Ok((to_blob(&cv, 0.85).await, cv.to_data_url_with_type_and_encoder_options("image/jpeg", &0.8.into())?))
    }
    .await;
    let _ = web_sys::Url::revoke_object_url(&url);
    r
}
pub async fn load_image(url: &str) -> Result<web_sys::HtmlImageElement, JsValue> {
    let img = web_sys::HtmlImageElement::new()?;
    let p = js_sys::Promise::new(&mut |ok, no| {
        img.set_onload(Some(&ok));
        img.set_onerror(Some(&no));
        img.set_src(url);
    });
    wasm_bindgen_futures::JsFuture::from(p).await?;
    Ok(img)
}
pub fn canvas(w: u32, h: u32) -> (web_sys::HtmlCanvasElement, web_sys::CanvasRenderingContext2d) {
    let c: web_sys::HtmlCanvasElement = js::element("canvas");
    c.set_width(w);
    c.set_height(h);
    let o = js::from_j(&jo! { "willReadFrequently": true });
    let g = c.get_context_with_context_options("2d", &o).ok().flatten().expect("2d");
    (c, g.unchecked_into())
}
/// A JPEG file of a canvas; null when the browser cannot make one
pub async fn to_blob(c: &web_sys::HtmlCanvasElement, quality: f64) -> JsValue {
    let p = js_sys::Promise::new(&mut |ok, _| {
        let _ = js::call(c, "toBlob", &[ok.into(), "image/jpeg".into(), quality.into()]);
    });
    wasm_bindgen_futures::JsFuture::from(p).await.unwrap_or(JsValue::NULL)
}
pub async fn upload_avatar(blob: JsValue) -> Res<()> {
    let id = uid().ok_or("not-signed-in")?;
    let path = format!("{id}/avatar-{}.jpg", js::now());
    bucket("avatars").await?.c("upload", &[path.as_str().into(), blob, js::from_j(&jo! { "contentType": "image/jpeg", "upsert": false })]).raw().await?;
    let u = bucket("avatars").await?.c("getPublicUrl", &[path.as_str().into()]).run().await?["publicUrl"].clone();
    change_profile(jo! { "avatar_url": &u, "updated_at": stamp() }).await?;
    quietly(async move { remove_photos(&id, Some(&path)).await });
    set_me(jo! { "avatar": &u }, jo! { "photo": &u });
    Ok(())
}
pub async fn remove_avatar() -> Res<()> {
    let _ = change_profile(jo! { "avatar_url": () }).await;
    set_me(jo! { "avatar": () }, J::obj());
    if let Some(id) = uid() {
        let _ = remove_photos(&id, None).await;
    }
    Ok(())
}
/// Delete every photo in my folder except `keep`.
async fn remove_photos(id: &str, keep: Option<&str>) -> Res<()> {
    let l = bucket("avatars").await?.c("list", &[id.into(), js::from_j(&jo! { "limit": 100 })]).run().await?;
    let l: J = l.a().iter().map(|o| format!("{id}/{}", o["name"].s())).filter(|p| Some(p.as_str()) != keep).map(J::from).collect();
    if !l.is_empty() {
        bucket("avatars").await?.c("remove", &[js::from_j(&l)]).raw().await?;
    }
    Ok(())
}
/// Delete the account and everything on the server (photos, friends, messages, matches).
/// `current`: the password, or the username when the account has none (Google)
pub async fn delete_account(current: &str) -> Res<()> {
    let acc = state::get()["account"].clone();
    if acc["noPw"].no() {
        verify_password(current).await?;
    } else if current.trim().trim_start_matches('@').to_lowercase() != acc["username"].s().to_lowercase() {
        return Err("wrong-name".into());
    }
    if let Some(id) = uid() {
        let _ = remove_photos(&id, None).await;
    }
    let _ = crate::cam::samples::delete_samples().await; // camera pictures I shared
    rpc("delete_my_account", J::Null).await?;
    LEAVING.set(true);
    if let Ok(client) = auth().await {
        let _ = client.c("signOut", &[]).raw().await;
    }
    if LEAVING.get() {
        forget(); // the account is gone, whatever the answer was
    }
    Ok(())
}

// ---------- matches ----------
/// Only me and my current friends are listed as participants (the server enforces the same rule).
fn to_row(m: &J, me: &str, friends: &J) -> J {
    let mut who: Vec<&str> = vec![];
    for id in m["players"].a().iter().map(|p| p["id"].s()) {
        // online: both players save their own copy
        if !who.contains(&id) && is_uuid(id) && (id == me || (m["online"].no() && friends.a().iter().any(|f| f["id"].s() == id))) {
            who.push(id);
        }
    }
    let mut data = m.clone();
    data.del("synced");
    data.del("local");
    jo! { "id": &m["id"], "owner": me, "participants": who.into_iter().map(J::from).collect::<J>(), "type": &m["type"], "data": data, "played_at": js::iso(m["date"].n()) }
}
/// The row itself is refused (too large, not allowed): trying again would not help. Anything else (session, server) may pass later.
fn refused(e: &Fail) -> bool {
    ["22", "23", "42501", "54"].iter().any(|c| e.code.starts_with(c)) || e.message.to_lowercase().contains("too large")
}
fn offline_error(e: &Fail) -> bool {
    let m = e.message.to_lowercase();
    m.contains("fetch") || m.contains("network")
}
pub async fn sync_matches() -> Res<()> {
    let Some(me) = uid() else { return Ok(()) };
    let upsert = |v: J| async move { db("matches").await?.c("upsert", &[js::from_j(&v), js::from_j(&jo! { "onConflict": "id" })]).run().await };
    // up: one row at a time when the lot is refused, so one rejected match never blocks the rest
    let st = state::get();
    let mine: Vec<J> = st["matches"].a().iter().filter(|m| m["synced"].no() && m["remote"].no() && m["players"].a().iter().any(|p| p["id"].s() == me)).cloned().collect();
    let mut later = None; // the first fault that may pass
    if !mine.is_empty() {
        if session_user().await?.as_deref() != Some(&*me) {
            return Err("not-signed-in".into());
        }
        let (mut done, mut bad): (Vec<J>, Vec<J>) = Default::default();
        if upsert(mine.iter().map(|m| to_row(m, &me, &st["friends"])).collect()).await.is_ok() {
            done = mine.iter().map(|m| m["id"].clone()).collect();
        } else {
            for m in &mine {
                match upsert(to_row(m, &me, &st["friends"])).await {
                    Ok(_) => done.push(m["id"].clone()),
                    Err(e) if refused(&e) => bad.push(m["id"].clone()), // it stays on this device only
                    Err(e) => {
                        let stop = offline_error(&e);
                        later = later.or(Some(e));
                        if stop {
                            break;
                        }
                    }
                }
            }
        }
        if done.len() + bad.len() > 0 {
            state::update(|s| {
                for m in s.at("matches").list().iter_mut() {
                    if done.contains(&m["id"]) {
                        m.set("synced", true).del("local");
                    } else if bad.contains(&m["id"]) {
                        m.set("synced", true).set("local", true);
                    }
                }
            });
        }
        if let Some(e) = later.take_if(|e| offline_error(e)) {
            return Err(e);
        }
    }
    // down: matches I took part in on other devices or recorded by friends
    let ids = js::from_j(&[J::from(&me)].into_iter().collect());
    let rows = db("matches").await?.c("select", &["id,owner,data".into()]).c("contains", &["participants".into(), ids]);
    let rows = rows.c("order", &["played_at".into(), js::from_j(&jo! { "ascending": false })]).c("limit", &[1000.into()]).run().await?;
    let st = state::get();
    let have: std::collections::HashSet<&str> = st["matches"].a().iter().map(|m| m["id"].s()).collect();
    let fresh: Vec<J> = rows
        .a()
        .iter()
        .filter(|r| !have.contains(r["id"].s()))
        .filter_map(|r| Some(remote::clean_match(&r["data"], r["id"].s(), server())?.with("synced", true).with("remote", r["owner"].s() != me)))
        .collect();
    if !fresh.is_empty() {
        state::update(|s| {
            let l = s.at("matches").list();
            l.extend(fresh);
            l.sort_by(|a, b| b["date"].n().total_cmp(&a["date"].n()));
        });
    }
    push_stats().await?;
    later.map_or(Ok(()), Err)
}
/// Drop broken matches of others that an old version saved on this device.
fn purge_bad() {
    let bad = |m: &J| m["remote"].yes() && remote::clean_match(m, m["id"].s(), server()).is_none();
    if state::get()["matches"].a().iter().any(bad) {
        state::update(|s| s.at("matches").list().retain(|m| !bad(m)));
    }
}
/// A small summary on my profile so friends can see it
async fn push_stats() -> Res<()> {
    let (st, me) = (state::get(), uid().ok_or("not-signed-in")?);
    let a = numbers::aggregate_x01(&st["matches"], &me);
    let f = |v: f64, n: usize| numbers::fixed(v, n).parse::<f64>().unwrap_or(0.0);
    let (mut marks, mut rounds, mut games) = (0.0, 0.0, 0);
    for (_, s) in numbers::player_matches(&st["matches"], &me, &["cricket"]) {
        games += 1;
        marks += s["turnMarks"].or(&s["marks"]).n(); // tapped marks have no rounds
        rounds += s["rounds"].n();
    }
    let total = st["matches"].a().iter().filter(|m| m["players"].a().iter().any(|p| p["id"].s() == me)).count();
    change_profile(jo! { "stats": jo! {
        "avg": f(a.avg, 2), "f9": f(a.f9, 2), "coPct": f(a.co_pct, 1), "matches": a.n, "wins": a.wins, "multi": a.multi, "t180": a.t180, "t140": a.t140, "t100": a.t100, "hiCo": a.hi_co,
        "best": a.best, "high": a.high, "cricket": games, "mpr": if rounds > 0.0 { f(marks / rounds, 2) } else { 0.0 }, "total": total
    } })
    .await
}
pub fn delete_remote_match(id: &str) {
    if uid().is_some() {
        let id = id.to_string();
        quietly(async move { db("matches").await?.c("delete", &[]).eq("id", &id).run().await });
    }
}

// ---------- friends ----------
pub async fn load_friends() -> Res<()> {
    let Some(me) = uid() else { return Ok(()) };
    let rows = db("friendships").await?.c("select", &["*".into()]).run().await?;
    let other = |r: &J| if r["requester"].s() == me { r["addressee"].clone() } else { r["requester"].clone() };
    let mut ids = J::arr();
    for id in rows.a().iter().map(other) {
        if !ids.a().contains(&id) {
            ids.push(id);
        }
    }
    let profs = if ids.is_empty() { J::arr() } else { db("profiles").await?.c("select", &[COLS.into()]).c("in", &["id".into(), js::from_j(&ids)]).run().await? };
    let list = |status: &str| -> Vec<(J, &J)> {
        let of = |r: &J| {
            let p = profs.a().iter().find(|p| p["id"] == other(r))?;
            Some(jo! { "id": &p["id"], "name": p["display_name"].or_no(&p["username"]), "username": &p["username"], "photo": photo(&p["avatar_url"]), "country": p["country"].or_no(()), "stats": p["stats"].or_no(J::obj()), "fid": &r["id"] })
        };
        rows.a().iter().filter(|r| r["status"].s() == status).filter_map(|r| Some((of(r)?, r))).collect()
    };
    let friends: J = list("accepted").into_iter().map(|(f, r)| f.with("since", r["accepted_at"].or_no(&r["created_at"]))).collect();
    let reqs: J = list("pending").into_iter().map(|(f, r)| f.with("incoming", r["addressee"].s() == me).with("at", &r["created_at"])).collect();
    state::update(|s| {
        s.set("friends", friends).set("friendReqs", reqs);
    });
    Ok(())
}
pub async fn find_user(name: &str) -> Res<Option<J>> {
    if !username_ok(name) {
        return Ok(None);
    }
    let l = db("profiles").await?.c("select", &[COLS.into()]).c("ilike", &["username".into(), name.replace('_', "\\_").into()]).c("limit", &[1.into()]).run().await?;
    Ok(l.a().first().cloned())
}
pub async fn send_friend_request(id: &str) -> Res<()> {
    let me = uid().ok_or("not-signed-in")?;
    db("friendships").await?.c("insert", &[js::from_j(&jo! { "requester": me, "addressee": id })]).run().await?;
    load_friends().await
}
pub async fn accept_friend(fid: &str) -> Res<()> {
    db("friendships").await?.c("update", &[js::from_j(&jo! { "status": "accepted" })]).eq("id", fid).run().await?;
    load_friends().await
}
pub async fn remove_friend(fid: &str) -> Res<()> {
    db("friendships").await?.c("delete", &[]).eq("id", fid).run().await?;
    load_friends().await
}

// ---------- messages ----------
const MESSAGE: &str = "id,sender,recipient,body,created_at,read_at";
fn newest(q: Q, n: i32) -> Q {
    q.c("order", &["created_at".into(), js::from_j(&jo! { "ascending": false })]).c("limit", &[n.into()])
}
/// The conversations and how many messages are new
pub async fn load_inbox() -> Res<()> {
    let Some(me) = uid() else { return Ok(()) };
    let l = newest(db("messages").await?.c("select", &[MESSAGE.into()]), 500).run().await?;
    let (mut convs, mut unread): (Vec<J>, i64) = (vec![], 0);
    for m in l.a() {
        let other = if m["sender"].s() == me { &m["recipient"] } else { &m["sender"] };
        let new = i64::from(m["recipient"].s() == me && m["read_at"].no());
        unread += new;
        match convs.iter_mut().find(|c| c["id"] == *other) {
            Some(c) => {
                let n = c["unread"].i() + new;
                c.set("unread", n);
            }
            None => convs.push(jo! { "id": other, "last": m, "unread": new }),
        }
    }
    state::update(|s| {
        s.set("inbox", jo! { "convs": J::from(convs), "unread": unread, "at": js::now() });
    });
    Ok(())
}
/// The newest 300 messages with a friend, oldest first
pub async fn load_thread(fid: &str) -> Res<Vec<J>> {
    let me = uid().unwrap_or_default();
    if !is_uuid(&me) || !is_uuid(fid) {
        return Ok(vec![]);
    }
    let both = format!("and(sender.eq.{me},recipient.eq.{fid}),and(sender.eq.{fid},recipient.eq.{me})");
    let l = newest(db("messages").await?.c("select", &[MESSAGE.into()]).c("or", &[both.into()]), 300).run().await?;
    Ok(l.a().iter().rev().cloned().collect())
}
pub async fn send_message(fid: &str, body: &str) -> Res<Option<J>> {
    let text: String = body.trim().chars().take(1000).collect();
    let me = uid().ok_or("not-signed-in")?;
    if text.is_empty() {
        return Ok(None);
    }
    let m = db("messages").await?.c("insert", &[js::from_j(&jo! { "sender": me, "recipient": fid, "body": text })]).c("select", &[]).c("single", &[]).run().await?;
    quietly(load_inbox());
    Ok(Some(m))
}
pub async fn mark_read(fid: &str) -> Res<()> {
    let Some(me) = uid() else { return Ok(()) };
    let q = db("messages").await?.c("update", &[js::from_j(&jo! { "read_at": stamp() })]).eq("sender", fid).eq("recipient", &me);
    let _ = q.c("is", &["read_at".into(), JsValue::NULL]).run().await;
    quietly(load_inbox());
    Ok(())
}

/// The text for an error of the server or of this file
pub fn err_key(e: &Fail) -> &'static str {
    let m = e.message.to_lowercase();
    let has = |w: &str| m.contains(w);
    match () {
        _ if has("username-format") => "auth.err.usernameFormat",
        _ if has("username-taken") => "auth.err.usernameTaken",
        _ if has("wrong-name") => "auth.err.wrongName",
        _ if has("wrong-password") => "auth.err.wrongPassword",
        _ if has("invalid login") => "auth.err.invalidLogin",
        _ if has("email not confirmed") => "auth.err.notConfirmed",
        _ if has("already registered") || has("already been registered") => "auth.err.emailTaken",
        _ if has("password") && (has("at least") || has("characters") || has("weak")) => "auth.err.weakPassword",
        _ if has("rate limit") || has("security purposes") => "auth.err.rateLimit",
        _ if has("valid email") || has("invalid email") => "auth.err.email",
        _ if has("failed to fetch") || has("network") => "auth.err.network",
        _ if has("duplicate key") && has("friend") => "friends.err.exists",
        _ => "auth.err.generic",
    }
}
/// Save the nationality (ISO code, or None) here and, when signed in, on the profile others see.
pub async fn set_country(code: Option<&str>) -> Res<()> {
    let c = code.map_or(J::Null, J::from);
    set_me(jo! { "country": &c }, jo! { "country": &c });
    if uid().is_some() {
        change_profile(jo! { "country": &c, "updated_at": stamp() }).await?;
    }
    Ok(())
}
