//! The Android app (window.NDApp) and the desktop app (window.NDDesk) around the page. (js/native.js)
use crate::js;
use crate::view::listen_always;
use nd_core::{json::J, numbers::newer};
use wasm_bindgen::{JsCast, JsValue};

fn object(name: &str) -> Option<JsValue> {
    Some(js::get(&js::global(), name)).filter(|v| v.is_object())
}
/// There the page runs inside the APK, which does what a browser would do.
pub fn app() -> Option<JsValue> {
    object("NDApp")
}
/// { version, os, launcher, call(command, args) }
pub fn desk() -> Option<JsValue> {
    object("NDDesk")
}
/// Renstek Launcher is on this computer: it does the updates
pub fn by_launcher() -> bool {
    desk().is_some_and(|d| js::get(&d, "launcher").as_bool() == Some(true))
}
pub fn in_app() -> bool {
    app().is_some() || desk().is_some()
}
pub fn app_version() -> Option<String> {
    match app() {
        Some(a) => js::call(&a, "version", &[]).ok()?.as_string(),
        None => js::get(&desk()?, "version").as_string(),
    }
}
/// Where the browser hands over after signing in with Google; None: this page itself is the browser.
pub async fn google_back() -> Result<Option<String>, JsValue> {
    const BACK: &str = "https://tunagirit.github.io/ninedarter/back.html";
    if app().is_some() {
        return Ok(Some(BACK.into()));
    }
    let Some(d) = desk() else { return Ok(None) };
    let port = js::wait(js::call(&d, "call", &["google_port".into()])).await?;
    Ok(Some(format!("{BACK}?port={}", port.as_f64().unwrap_or(0.0))))
}
/// Android: the code that the browser brought, once. "-": it came back without one.
pub fn google_code() -> Option<String> {
    js::call(&app()?, "signIn", &[]).ok()?.as_string()
}
pub fn open_outside(url: &str) {
    match desk() {
        Some(d) => desk_do(&d, "open", &J::obj().with("url", url)),
        None => drop(js::window().location().assign(url)), // Android opens other sites in the browser
    }
}
/// Ask the desktop app to do something and forget about it.
pub fn desk_do(d: &JsValue, command: &str, args: &J) {
    let p = js::call(d, "call", &[command.into(), js::from_j(args)]);
    crate::ui::spawn(async { drop(js::wait(p).await) });
}
/// Events from the app: { type: 'update' | 'voices' | 'saved' | 'saveFail' | 'signin', ... }
pub fn detail(e: &web_sys::Event) -> J {
    js::to_j(&js::get(e, "detail"))
}
fn tell(kind: &str, state: Option<&str>) {
    let d = js::object(&[("type", kind.into())]);
    if let Some(s) = state {
        js::set(&d, "state", s);
        js::set(&d, "pct", 0);
    }
    js::dispatch("nd-native", d);
}

const API: &str = "https://api.github.com/repos/tunagirit/ninedarter/releases/latest";
const FILES: &str = "https://github.com/tunagirit/ninedarter/releases/latest/download/";
pub fn apk_url() -> String {
    format!("{FILES}ninedarter.apk")
}
/// The desktop app's file for this computer, or None (phones, tablets).
pub fn desk_file() -> Option<String> {
    let ua = js::user_agent().to_lowercase();
    let has = |w: &str| ua.contains(w);
    if ["android", "iphone", "ipad", "ipod", "cros"].into_iter().any(has) {
        return None;
    }
    let f = if has("windows") {
        "ninedarter-windows-setup.exe"
    } else if has("macintosh") {
        if js::navigator("maxTouchPoints").as_f64().unwrap_or(0.0) > 1.0 {
            return None; // an iPad says Macintosh
        }
        "ninedarter-mac.dmg"
    } else if has("linux") {
        "ninedarter-linux.AppImage"
    } else {
        return None;
    };
    Some(format!("{FILES}{f}"))
}

#[derive(Clone, PartialEq)]
pub struct Update {
    pub version: String,
    url: String,
    sha: String,
    pub size: f64,
}
/// The newest release when it is newer than this app. Err when offline.
pub async fn find_update() -> Result<Option<Update>, JsValue> {
    if let Some(d) = desk() {
        let v = js::wait(js::call(&d, "call", &["update_check".into()])).await?; // looked up and checked in the app
        return Ok(v.as_string().filter(|v| !v.is_empty()).map(|version| Update { version, url: String::new(), sha: String::new(), size: 0.0 }));
    }
    let opts = js::object(&[("headers", js::object(&[("Accept", "application/vnd.github+json".into())])), ("cache", "no-store".into())]);
    let r = js::wait(js::call(&js::global(), "fetch", &[API.into(), opts])).await?;
    if js::get(&r, "ok").as_bool() != Some(true) {
        return Err("http".into());
    }
    let j = js::to_j(&js::wait(js::call(&r, "json", &[])).await?);
    Ok(update_of(&j, &app_version().unwrap_or_default()))
}
fn update_of(j: &J, current: &str) -> Option<Update> {
    let f = j["assets"].a().iter().find(|x| x["name"].s() == "ninedarter.apk")?;
    let sha = f["digest"].s().strip_prefix("sha256:").filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))?;
    let tag = j["tag_name"].s();
    newer(tag, current).then(|| Update { version: tag.trim_start_matches('v').into(), url: f["browser_download_url"].text(), sha: sha.into(), size: f["size"].n() })
}
/// Loads and installs what find_update found; progress comes as events.
pub fn start_update(u: &Update) {
    if let Some(a) = app() {
        let _ = js::call(&a, "update", &[u.url.as_str().into(), u.sha.as_str().into()]);
    } else if let Some(d) = desk() {
        let p = js::call(&d, "call", &["update_install".into()]);
        crate::ui::spawn(async {
            if let Err(e) = js::wait(p).await {
                js::warn("update", &e);
                tell("update", Some("fail"));
            }
        });
    }
}
/// Saves a text file where the player wants it.
pub fn save_file(name: &str, content: &str) {
    if let Some(a) = app() {
        let _ = js::call(&a, "save", &[name.into(), content.into()]);
    } else if let Some(d) = desk() {
        let p = js::call(&d, "call", &["save".into(), js::object(&[("name", name.into()), ("content", content.into())])]);
        crate::ui::spawn(async {
            match js::wait(p).await {
                Ok(v) if v.is_truthy() => tell("saved", None),
                Ok(_) => {}
                Err(_) => tell("saveFail", None),
            }
        });
    }
}
/// In the desktop app links to other sites open in the browser.
pub fn init() {
    let Some(d) = desk() else { return };
    listen_always(&js::document(), "click", move |e| {
        let Some(t) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let Some(a) = t.closest("a[href]").ok().flatten() else { return };
        let href = a.get_attribute("href").unwrap_or_default();
        if href.starts_with("https:") || href.starts_with("mailto:") {
            e.prevent_default();
            desk_do(&d, "open", &J::obj().with("url", js::get(&a, "href").as_string().unwrap_or_default()));
        }
    });
}
