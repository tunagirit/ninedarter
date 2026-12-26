//! Settings, backup, updates of the installed apps. (js/screens/settings.js)
use super::players::offline_players;
use crate::cam::samples::delete_samples;
use crate::js::{self, go};
use crate::ui::*;
use crate::view::*;
use crate::{native, voice};
use nd_core::i18n::{is_tr, t, tv};
use nd_core::{json::J, numbers::fixed, state};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlAnchorElement, HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

const HUES: [i64; 10] = [50, 25, 350, 320, 285, 250, 220, 180, 150, 95];

fn row(ic: &str, title: &str, sub: impl Into<AttrValue>, control: Html) -> Html {
    let sub: AttrValue = sub.into();
    html! { <div class="setting">{icon(ic)}<div class="grow"><div class="title-s">{title}</div>if !sub.is_empty() { <div class="body-s muted">{sub}</div> }</div>{control}</div> }
}
fn set(k: &'static str, v: impl Into<J>) {
    state::update(|s| {
        s.at("settings").set(k, v);
    });
}
fn heading(k: &str) -> Html {
    html! { <div class="title-m section-title" style="margin:8px 4px 0">{t(k)}</div> }
}

/// In the Android and desktop apps: look for a newer version, load it and install it.
fn update_card() -> Html {
    if native::by_launcher() {
        return html! {
            <div class="card primary row install-card">
                {icon_s("system_update", 32)}
                <div class="grow"><div class="title-m">{t("upd.title")}</div><div class="body-s">{format!("v{} · {}", native::app_version().unwrap_or_default(), t("upd.launcher"))}</div></div>
            </div>
        };
    }
    view("update", |c: Cx| {
        let (at, found, pct) = (c.sig("idle".to_string()), c.sig(None::<native::Update>), c.sig(0));
        let check = move |quiet: bool| {
            at.set("check".into());
            spawn(async move {
                let r = native::find_update().await;
                at.set(match &r { Ok(Some(_)) => "new", Ok(None) => "latest", Err(_) if quiet => "idle", Err(_) => "offline" }.into());
                found.set(r.ok().flatten());
            });
        };
        c.listen(&js::window(), "nd-native", move |e| {
            let d = native::detail(&e);
            if d["type"].s() == "update" {
                at.set(d["state"].text());
                pct.set(d["pct"].i());
            }
        });
        check(true);
        move || {
            let (a, u) = (at.get(), found.get());
            let busy = ["check", "load", "install", "allow"].contains(&&*a);
            let again = u.clone().filter(|_| ["new", "fail", "denied"].contains(&&*a));
            let sub = match (&*a, &u) {
                ("new", Some(u)) => tv("upd.new", &[("v", &u.version)]) + &if u.size > 0.0 { format!(" ({} MB)", fixed(u.size / 1048576.0, 1)) } else { String::new() },
                ("load", _) => tv("upd.load", &[("p", &pct.get())]),
                ("idle", _) => format!("v{}", native::app_version().unwrap_or_default()),
                ("check", _) => t("upd.checking").into(),
                ("install", _) if native::desk().is_some() => t("upd.installPc").into(),
                (a, _) => t(&format!("upd.{a}")).into(),
            };
            let (ic, label) = if again.is_some() { ("download", "upd.get") } else { ("refresh", "upd.check") };
            let act = move || match &again {
                None => check(false),
                Some(u) => {
                    at.set("load".into());
                    pct.set(0);
                    native::start_update(u);
                }
            };
            html! {
                <div class="card primary row install-card">
                    {icon_s(if a == "latest" { "check_circle" } else { "system_update" }, 32)}
                    <div class="grow"><div class="title-m">{t("upd.title")}</div><div class="body-s" aria-live="polite">{sub}</div></div>
                    {btn_if(!busy, "filled", ic, t(label), act)}
                </div>
            }
        }
    })
}
fn installed() -> bool {
    js::window().match_media("(display-mode: standalone)").ok().flatten().is_some_and(|m| m.matches()) || js::navigator("standalone").as_bool() == Some(true)
}
fn install() {
    spawn(async {
        let p = js::get(&js::global(), "__installPrompt");
        if p.is_truthy() {
            let _ = js::call(&p, "prompt", &[]);
            if let Ok(r) = js::wait(Ok(js::get(&p, "userChoice"))).await {
                if js::get(&r, "outcome").as_string().as_deref() == Some("accepted") {
                    snack(t("install.done"));
                }
            }
            js::set(&js::global(), "__installPrompt", JsValue::NULL);
            return;
        }
        let ua = js::user_agent().to_lowercase();
        let ios = ["iphone", "ipad", "ipod"].iter().any(|w| ua.contains(w));
        open_dialog(move |_, close: Close<()>| move || html! { <>
            <div class="icon-head">{icon_s("install_mobile", 36)}</div>
            <div class="headline-s" style="text-align:center">{t("install.title")}</div>
            <div class="body-m">{t(if ios { "install.ios" } else { "install.other" })}</div>
            <div class="actions">{btn("filled", "", t("common.ok"), move || close.cancel())}</div>
        </> }).await;
    });
}
fn export() {
    let (name, text) = (format!("ninedarter-backup-{}.json", &js::iso(js::now())[..10]), state::get().pretty());
    if native::in_app() {
        return native::save_file(&name, &text);
    }
    let kind = web_sys::BlobPropertyBag::new();
    kind.set_type("application/json");
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&js_sys::Array::of1(&text.into()), &kind) else { return };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
    let a: HtmlAnchorElement = js::element("a");
    a.set_href(&url);
    a.set_download(&name);
    a.click();
    later(1000, move || drop(web_sys::Url::revoke_object_url(&url)));
}
fn import() {
    let f: HtmlInputElement = js::element("input");
    f.set_type("file");
    f.set_accept("application/json,.json");
    let g = f.clone();
    listen_always(&f, "change", move |_| {
        let Some(file) = g.files().and_then(|l| l.get(0)) else { return };
        spawn(async move {
            let text = js::wait(js::call(&file, "text", &[])).await.ok().and_then(|v| v.as_string());
            match text.and_then(|x| state::import(&x, is_tr())) {
                Some(s) => {
                    let ask = tv("settings.importText", &[("n", &s["matches"].len()), ("p", &s["players"].len())]);
                    if confirm(Ask { title: t("settings.importQ").into(), text: ask, ok: t("settings.importBtn"), cancel: t("common.cancel"), icon: "warning", danger: true }).await {
                        state::replace(s);
                        snack(t("settings.imported"));
                    }
                }
                None => snack(t("settings.importFail")),
            }
        });
    });
    f.click();
}
fn reset() {
    spawn(async {
        if confirm(Ask { title: t("settings.resetQ").into(), text: t("settings.resetText").into(), ok: t("settings.reset"), cancel: t("common.cancel"), icon: "warning", danger: true }).await {
            let tr = js::navigator("language").as_string().unwrap_or_default().to_lowercase().starts_with("tr");
            state::replace(state::defaults(tr));
            snack(t("settings.resetDone"));
        }
    });
}
fn forget_pictures() {
    spawn(async {
        if confirm(Ask { title: t("cam.deleteQ").into(), text: t("cam.deleteSub").into(), ok: t("common.delete"), cancel: t("common.cancel"), icon: "delete", danger: true }).await {
            snack(t(if delete_samples().await.is_ok() { "cam.deleted" } else { "cam.deleteFail" }));
        }
    });
}

pub fn settings() -> Html {
    view("settings", |c: Cx| {
        c.store();
        c.listen(&js::window(), "nd-installable", move |_| c.draw());
        c.listen(&js::window(), "nd-native", move |e| match native::detail(&e)["type"].s() {
            "voices" => c.draw(),
            "saved" => snack(t("upd.saved")),
            "saveFail" => snack(t("upd.saveFail")),
            _ => {}
        });
        let clock = c.timer(); // the browser knows its voices a little later
        c.watch(|| state::setting("lang"), move |_| clock.set(400, move || c.draw()));
        move || {
            let st = state::get();
            let s = &st["settings"];
            let toggle = |k: &'static str, label: &'static str| switch(s[k].yes(), t(label), move |v| set(k, v));
            let words = |l: &[(&str, &str)]| l.iter().map(|(v, k)| opt(v.to_string(), t(k))).collect::<Vec<_>>();
            let text = |k: &str| s[k].text();
            let voices = voice::available(s["lang"].s());
            let (hue, there, learned) = (s["hue"].n(), installed(), s["camLearn3"].len());
            let caller = move |v: bool| {
                set("caller", v);
                if v {
                    later(50, || voice::call(voice::Call::Score(180)));
                }
            };
            let pick_voice = |e: Event| {
                set("callerVoice", e.target_unchecked_into::<HtmlSelectElement>().value());
                later(50, || voice::call(voice::Call::Score(180)));
            };
            let referee = voice::has_recorded(s["lang"].s());
            let small = |label: &str, to: &'static str| btn("filled xs", "", t(label), move || go(to));
            html! {
                <div class="screen-enter stack">
                    {top_bar(t("nav.settings"), "", Html::default())}
                    if native::in_app() { {update_card()} } else {
                        <div class="card primary row install-card">
                            {icon_s(if there { "check_circle" } else { "install_mobile" }, 32)}
                            <div class="grow"><div class="title-m">{t(if there { "install.installed" } else { "install.title" })}</div><div class="body-s">{t(if there { "install.installedSub" } else { "install.sub" })}</div></div>
                            if !there {
                                {btn("filled", "download", t("install.btn"), install)}
                                if js::user_agent().to_lowercase().contains("android") { <a class="btn tonal s" href={native::apk_url()}>{icon("android")}{t("upd.apk")}</a> }
                                if let Some(f) = native::desk_file() { <a class="btn tonal s" href={f}>{icon("computer")}{t("upd.pc")}</a> }
                            }
                        </div>
                    }

                    <div class="card stack">
                        <div class="title-m">{t("settings.appearance")}</div>
                        {seg("", &text("theme"), vec![opt_icon("system".to_string(), t("settings.system"), "brightness_auto"), opt_icon("light".into(), t("settings.light"), "light_mode"), opt_icon("dark".into(), t("settings.dark"), "dark_mode")], |v| set("theme", v))}
                        <div class="field"><span class="label-l">{t("settings.color")}</span>
                            <div class="swatches">{ for HUES.map(|h| {
                                let on = h as f64 == hue;
                                html! { <button class={if on { "swatch on" } else { "swatch" }} style={crate::js::hue("--sh", h as f64)} onclick={move |_: MouseEvent| set("hue", h)} aria-label={format!("hue {h}")}>if on { {icon("check")} }</button> }
                            }) }</div>
                            {slider(0.0, 359.0, 1.0, hue, t("settings.color"), |v| set("hue", v))}
                        </div>
                        <div class="field"><span class="label-l">{t("settings.uiScale")}</span><span class="body-s muted">{t("settings.uiScaleSub")}</span>
                            {seg("", &s["uiScale"].or_no("medium").text(), vec![opt_icon("small".to_string(), t("settings.scale.small"), "text_decrease"), opt_icon("medium".into(), t("settings.scale.medium"), "format_size"), opt_icon("large".into(), t("settings.scale.large"), "text_increase")], |v| set("uiScale", v))}</div>
                        <div class="field"><span class="label-l">{t("settings.language")}</span>{seg("", &text("lang"), vec![opt("tr".to_string(), "Türkçe"), opt("en".into(), "English")], |v| set("lang", v))}</div>
                    </div>

                    {heading("settings.game")}
                    <div class="list">
                        {row("record_voice_over", t("settings.caller"), t("settings.callerSub"), switch(s["caller"].yes(), t("settings.caller"), caller))}
                        if s["caller"].yes() && (referee || voices.len() > 1) {
                            <div class="setting">{icon("graphic_eq")}<select class="textfield grow" style="height:44px" onchange={pick_voice}>
                                <option value="" selected={s["callerVoice"].no()}>{t(if referee { "settings.referee" } else { "settings.defaultVoice" })}</option>if referee { <option value={voice::DEVICE} selected={s["callerVoice"].s() == voice::DEVICE}>{t("settings.deviceVoice")}</option> }{ for voices.iter().map(|(name, _)| html! { <option value={name.clone()} selected={s["callerVoice"].s() == name}>{name}</option> }) }</select></div>
                        }
                        {row("vibration", t("settings.vibrate"), "", toggle("vibrate", "settings.vibrate"))}
                        {row("lightbulb", t("settings.hints"), t("settings.hintsSub"), toggle("hints", "settings.hints"))}
                        {row("ads_click", t("settings.askDoubles"), t("settings.askDoublesSub"), toggle("askDoubles", "settings.askDoubles"))}
                        <div class="setting" style="flex-wrap:wrap">{icon("dialpad")}<div class="grow title-s">{t("settings.input")}</div>
                            {seg("s", &text("inputMode"), words(&[("keypad", "settings.keypad"), ("darts", "settings.perDart"), ("keyboard", "settings.keyboard")]), |v| set("inputMode", v))}</div>
                        <div class="setting" style="flex-wrap:wrap">{icon("speed")}<div class="grow title-s">{t("settings.botSpeed")}</div>
                            {seg("s", &s["botSpeed"].i(), vec![opt(1600, t("settings.slow")), opt(900, t("settings.normal")), opt(300, t("settings.fast"))], |v| set("botSpeed", v))}</div>
                    </div>

                    {heading("cam.title")}
                    <div class="list">
                        {row("phonelink", t("link.useThis"), t("link.useThisSub"), small("link.open", "#/camera"))}
                        {row("school", t("train.title"), t("train.sub"), small("link.open", "#/train"))}
                        {row("model_training", t("cam.learned"), tv("cam.learnedSub", &[("n", &learned)]), btn_if(learned > 0, "tonal xs", "", t("settings.reset"), || { set("camLearn3", J::arr()); snack(t("cam.learnReset")) }))}
                        if st["account"].yes() { {row("delete", t("cam.delete"), t("cam.deleteSub"), btn("tonal xs", "", t("common.delete"), forget_pictures))} }
                    </div>

                    {heading("settings.offlinePlayers")}
                    <div class="body-s muted" style="margin:-4px 4px 0">{t("settings.offlinePlayersSub")}</div>
                    {offline_players()}

                    {heading("settings.data")}
                    <div class="list">
                        {row("download", t("settings.export"), t("settings.exportSub"), btn("tonal s", "", t("settings.exportBtn"), export))}
                        {row("upload", t("settings.import"), "", btn("tonal s", "", t("settings.importBtn"), import))}
                        {row("delete_forever", t("settings.reset"), t("settings.resetSub"), btn("danger s", "", t("settings.reset"), reset))}
                    </div>

                    <div class="card stack s" style="align-items:center;text-align:center;margin-top:8px">
                        <span class="brand-word">{"nine"}<b>{"darter"}</b></span>
                        <span class="body-m muted">{"v"}{crate::VERSION}{" · "}{t("settings.about")}</span>
                        <span class="by-renstek">{"by "}<img class="rs-mark" src="icons/renstek-mark.svg" alt="" width="20" height="20" /><b>{"renstek"}</b></span>
                        <div class="row wrap" style="justify-content:center;gap:6px">
                            <a class="btn tonal s" href="https://instagram.com/renstekk" target="_blank" rel="noopener">{icon("photo_camera")}{"@renstekk"}</a>
                            <a class="btn tonal s" href="mailto:info@renstek.com">{icon("mail")}{"info@renstek.com"}</a>
                            <a class="btn text s" href="https://github.com/tunagirit/ninedarter" id="gh-link" target="_blank" rel="noopener">{icon("code")}{"GitHub"}</a>
                        </div>
                        <span class="body-s muted">{t("settings.contact")}</span>
                    </div>
                </div>
            }
        }
    })
}
