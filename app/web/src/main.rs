//! ninedarter: start, addresses, navigation, theme. (js/main.js)
#[macro_use]
mod view;
mod cam;
mod cloud;
mod flags;
mod js;
mod native;
mod net;
mod play;
mod screens;
mod ui;
mod video;
mod voice;

use nd_core::{env, i18n::{self, t, tv}, jo, state};
use screens::*;
use std::cell::{Cell, RefCell};
use ui::*;
use view::*;
use wasm_bindgen::{prelude::*, JsCast};
use yew::prelude::*;

pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"), ".", env!("CARGO_PKG_VERSION_PATCH"), env!("CARGO_PKG_VERSION_PRE"));

struct NavItem(&'static str, &'static str, &'static str);
const NAV: [NavItem; 4] = [NavItem("", "target", "nav.play"), NavItem("profile", "account_circle", "nav.profile"), NavItem("arena", "stadium", "nav.arena"), NavItem("settings", "settings", "nav.settings")];

fn nav(current: &str) -> Html {
    let top = match current {
        "play" | "game" | "result" | "messages" | "notifications" => "",
        "friend" | "stats" | "history" => "profile",
        "online" => "arena",
        x => x,
    };
    html! {
        <nav class="navbar" aria-label="Main">
            <a class="rail-fab" href="#/play" title={t("home.newGame")}>{icon("sports_score")}</a>
            { for NAV.iter().map(|n| html! {
                <a class={if top == n.0 { "nav-item active" } else { "nav-item" }} href={format!("#/{}", n.0)} aria-current={(top == n.0).then_some("page")}>
                    <span class="pill">{icon(n.1)}</span><span class="label-m">{t(n.2)}</span>
                </a>
            }) }
        </nav>
    }
}

/// Settings, display size: small / medium (default) / large
fn scale(name: &str) -> f64 {
    match name {
        "small" => 0.88,
        "large" => 1.14,
        _ => 1.0,
    }
}
fn root_style(k: &str, v: &str) {
    let _ = root().style().set_property(k, v);
}
fn root() -> web_sys::HtmlElement {
    js::document().document_element().expect("html").unchecked_into()
}

// ---------- the screen stays on while a match is played ----------
thread_local! {
    static LOCK: RefCell<Option<JsValue>> = const { RefCell::new(None) };
    static WANT: Cell<bool> = const { Cell::new(false) };
}
fn locked() -> bool {
    LOCK.with_borrow(|l| l.as_ref().is_some_and(|l| js::get(l, "released").is_falsy()))
}
fn take_wake_lock() {
    let w = js::navigator("wakeLock");
    if !WANT.get() || !w.is_object() || js::hidden() || locked() {
        return;
    }
    spawn(async move {
        if let Ok(l) = js::wait(js::call(&w, "request", &["screen".into()])).await {
            LOCK.replace(Some(l));
        }
    });
}
fn keep_awake(on: bool) {
    WANT.set(on);
    if let Some(a) = native::app() {
        let _ = js::call(&a, "keepAwake", &[on.into()]);
    } else if let Some(d) = native::desk() {
        native::desk_do(&d, "keep_awake", &jo! { "on": on });
    } else if on {
        take_wake_lock();
    } else if let Some(l) = LOCK.take() {
        let p = js::call(&l, "release", &[]);
        spawn(async { drop(js::wait(p).await) });
    }
}

/// The colour of the browser around the page = the colour of the navigation bar, as #rrggbb: some browsers (iOS) ignore
/// oklch() here and fall back to the manifest colour.
fn sync_theme_color() {
    later(0, || {
        let hex = bar_color().unwrap_or_else(|| "#f1f0f7".into());
        let meta = js::document().query_selector("meta[name=theme-color]").ok().flatten().unwrap_or_else(|| {
            let m: web_sys::Element = js::element("meta");
            let _ = m.set_attribute("name", "theme-color");
            let _ = js::document().head().map(|h| h.append_child(&m));
            m
        });
        let _ = meta.set_attribute("content", &hex);
        if let Some(a) = native::app() {
            let _ = js::call(&a, "bars", &[hex.as_str().into()]);
        }
        root_style("background-color", &hex); // the areas outside match too
    });
}
fn bar_color() -> Option<String> {
    let probe: web_sys::HtmlElement = js::element("div");
    probe.style().set_css_text("position:absolute;width:1px;height:1px;opacity:0;pointer-events:none;background:var(--surface-container)");
    js::document().body()?.append_child(&probe).ok()?;
    let css = js::window().get_computed_style(&probe).ok().flatten().and_then(|s| s.get_property_value("background-color").ok());
    probe.remove();
    let (_, g) = cloud::canvas(1, 1);
    g.set_fill_style_str(&css?);
    g.fill_rect(0.0, 0.0, 1.0, 1.0);
    let d = g.get_image_data(0.0, 0.0, 1.0, 1.0).ok()?.data();
    Some(format!("#{:02x}{:02x}{:02x}", d[0], d[1], d[2]))
}

fn route() -> Vec<String> {
    let h = js::hash();
    h.trim_start_matches('#').split('/').filter(|s| !s.is_empty()).map(String::from).collect()
}
fn app() -> Html {
    view("app", |c| {
        c.store();
        let r = c.sig(route());
        c.listen(&js::window(), "hashchange", move |_| {
            r.set(route());
            js::window().scroll_to_with_x_and_y(0.0, 0.0);
        });
        c.watch(|| state::get()["cloud"]["recovery"].yes(), |on| if *on { profile::new_password_dialog() });
        c.watch(|| state::get()["cloud"]["pickName"].yes(), |on| if *on { profile::pick_name_dialog() });
        let look = || {
            let s = state::get()["settings"].clone();
            (s["theme"].text(), s["hue"].text(), s["lang"].text(), s["uiScale"].text())
        };
        c.watch(look, |(theme, hue, lang, size)| {
            let e = root();
            let _ = if theme == "system" { e.remove_attribute("data-theme") } else { e.set_attribute("data-theme", theme) };
            root_style("--h", hue);
            let _ = e.set_attribute("lang", lang);
            let z = scale(size);
            root_style("zoom", &if z == 1.0 { String::new() } else { z.to_string() });
            root_style("--zoom", &z.to_string());
            sync_theme_color();
        });
        // follow the light / dark switch of the device
        if let Ok(Some(q)) = js::window().match_media("(prefers-color-scheme: dark)") {
            c.listen(&q, "change", |_| sync_theme_color());
        }
        let at = move || r.with(|r| r.first().cloned().unwrap_or_default());
        c.watch(move || (at(), state::setting("keepAwake") != false.into()), |(a, keep)| {
            let _ = root().class_list().toggle_with_force("locked", a == "game");
            keep_awake(a == "camera" || a == "train" || (a == "game" && *keep));
        });
        move || {
            let r = r.get();
            let part = |i: usize| r.get(i).map_or("", String::as_str);
            let (a, b) = (part(0), part(1));
            let full = matches!(a, "game" | "train" | "camera") || (a == "messages" && !b.is_empty());
            let screen = match a {
                "play" if b == "akyaka" => setup::setup("cricket", true),
                "play" if !b.is_empty() => setup::setup(b, false),
                "play" => setup::play_hub(),
                "game" if state::get()["active"].yes() => game::game(state::get()["active"]["id"].s()),
                "result" => results::result(b),
                "history" => profile::profile("history", ""),
                "arena" => arena::arena(),
                "online" => online::online_page(),
                "stats" => profile::profile("stats", b),
                "players" | "profile" => profile::profile("", ""),
                "settings" => settings::settings(),
                "friend" => social::friend_page(b),
                "messages" if b.is_empty() => social::messages(),
                "messages" => social::chat(b),
                "train" => train::train_page(),
                "camera" => camlink::camera_page(),
                "notifications" => social::notifications(),
                _ => home::home(),
            };
            html! { <>
                <div class={if full { "shell fullscreen" } else { "shell" }}>
                    if !full { {nav(a)} }
                    <main class="main">{screen}</main>
                </div>
                {dialog_host()}{snack_host()}{camlink::cam_requests()}{online::online_requests()}
            </> }
        }
    })
}
#[component]
fn App() -> Html {
    app()
}

/// New versions of the page
fn start_worker() {
    let sw = js::navigator("serviceWorker");
    if native::in_app() || !sw.is_object() || !js::window().location().protocol().is_ok_and(|p| p.starts_with("http")) {
        return;
    }
    // When a new version takes over, load once more so the fresh files are used (not at the very first visit).
    let had = js::get(&sw, "controller").is_truthy();
    let done = Cell::new(false);
    listen_always(sw.unchecked_ref(), "controllerchange", move |_| {
        if had && !js::document().query_selector(".scrim").is_ok_and(|s| s.is_some()) && !done.replace(true) {
            let _ = js::window().location().reload();
        }
    });
    let register = move || {
        spawn(async move {
            let o = js::from_j(&jo! { "updateViaCache": "none" });
            if let Ok(reg) = js::wait(js::call(&sw, "register", &["./sw.js".into(), o])).await {
                listen_always(&js::document(), "visibilitychange", move |_| {
                    if !js::hidden() {
                        let p = js::call(&reg, "update", &[]);
                        spawn(async { drop(js::wait(p).await) });
                    }
                });
            }
        })
    };
    if js::get(&js::document(), "readyState") == "complete" {
        register();
    } else {
        let mut f = Some(register);
        listen_always(&js::window(), "load", move |_| if let Some(f) = f.take() { f() });
    }
}

/// Keeps the invitation of the browser to install the app; the settings show a button then.
fn install_prompt() {
    let w = js::window();
    let news = || if let Ok(e) = web_sys::Event::new("nd-installable") { let _ = js::window().dispatch_event(&e); };
    listen_always(&w, "beforeinstallprompt", move |e| {
        e.prevent_default();
        js::set(&js::global(), "__installPrompt", e);
        news();
    });
    listen_always(&w, "appinstalled", move |_| {
        js::set(&js::global(), "__installPrompt", JsValue::NULL);
        news();
    });
}

/// A fault in the program: say so and offer to load again. The saved data is written after every change, so nothing is lost.
fn show_fault(what: &str) {
    js::warn("fault", &what.into());
    let Some(b) = js::document().body() else { return };
    if js::document().get_element_by_id("nd-fault").is_some() {
        return;
    }
    let d: web_sys::Element = js::element("div");
    d.set_id("nd-fault");
    d.set_class_name("snackbar");
    let _ = d.set_attribute("style", "z-index:9999");
    let (say, again) = if i18n::is_tr() { ("Bir hata oluştu.", "Yenile") } else { ("Something went wrong.", "Reload") };
    d.set_inner_html(&format!("{say}<button class=\"btn text xs\" style=\"color:var(--inverse-primary)\" onclick=\"location.reload()\">{again}</button>"));
    let _ = b.append_child(&d);
}

/// For the tests of the installed apps: 9 when the camera maths work there.
#[wasm_bindgen]
pub fn camera_check() -> u8 {
    nd_vision::check()
}

fn main() {
    std::panic::set_hook(Box::new(|p| show_fault(&p.to_string())));
    env::plug(js_sys::Math::random, js::now);
    let raw = js::storage().and_then(|s| s.get_item(state::KEY).ok().flatten());
    let tr = js::navigator("language").as_string().unwrap_or_default().to_lowercase().starts_with("tr");
    state::init(raw.as_deref(), tr, |s| {
        // false: the storage is full
        js::storage().is_none_or(|q| q.set_item(state::KEY, s).is_ok())
    });
    // the same app in another tab: what it saves is taken over at once, or when this one is looked at again
    let other = move || {
        if let Some(raw) = js::storage().and_then(|s| s.get_item(state::KEY).ok().flatten()) {
            state::adopt(&raw, tr);
        }
    };
    install_prompt();
    let d = js::document();
    listen_always(&js::window(), "storage", move |e| if js::get(&e, "key").as_string().as_deref() == Some(state::KEY) { other() });
    listen_always(&d, "visibilitychange", move |_| if !js::hidden() { other() });
    listen_always(&d, "visibilitychange", |_| take_wake_lock());
    // some browsers only grant it after a tap
    listen_always(&d, "pointerdown", |_| take_wake_lock());
    // iOS Safari only shows pressed buttons when the page has a touch listener
    let passive = web_sys::AddEventListenerOptions::new();
    passive.set_passive(true);
    let _ = d.add_event_listener_with_callback_and_add_event_listener_options("touchstart", js::func(|_| {}).unchecked_ref(), &passive);
    // iOS: no pinch-zoom of the app (the display size setting replaces it)
    listen_always(&d, "gesturestart", |e| e.prevent_default());
    listen_always(&d, "gesturechange", |e| e.prevent_default());

    native::init();
    voice::init();
    cam::engine::init();
    video::init();
    yew::Renderer::<App>::with_root(d.get_element_by_id("app").expect("#app")).render();
    cloud::init();
    cam::remote::init();
    net::init();

    // the Android and desktop apps: say it when a newer version is out (the settings install it)
    if native::in_app() {
        later(6000, || spawn(async {
            if let Ok(Some(u)) = native::find_update().await {
                if !js::hash().starts_with("#/game") {
                    snack(tv("upd.found", &[("n", &u.version), ("v", &u.version)]));
                }
            }
        }));
    }
    start_worker();
}
