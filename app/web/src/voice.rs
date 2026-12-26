//! The caller: a recorded referee (caller/tr and caller/en), and when a clip is missing the voice of the device: Web Speech, or the voice of the Android / Linux app.
use crate::ui::spawn;
use crate::view::{later, listen_always, sleep};
use crate::{js, native};
use nd_core::{json::J, jo, state};
use std::{cell::RefCell, collections::HashMap};
use wasm_bindgen::{JsCast, JsValue};

fn speech() -> Option<JsValue> {
    Some(js::get(&js::global(), "speechSynthesis")).filter(|v| v.is_object())
}
/// The voices of this device: (name, language, the voice itself)
fn voices() -> Vec<(String, String, JsValue)> {
    if let Some(a) = native::app() {
        let l = js::call(&a, "voices", &[]).ok().and_then(|v| v.as_string()).and_then(|s| J::parse(&s)).unwrap_or_default();
        return l.a().iter().map(|v| (v["name"].text(), v["lang"].text(), JsValue::NULL)).collect();
    }
    let l = speech().and_then(|s| js::call(&s, "getVoices", &[]).ok()).and_then(|v| v.dyn_into::<js_sys::Array>().ok()).unwrap_or_default();
    let text = |v: &JsValue, k: &str| js::get(v, k).as_string().unwrap_or_default();
    l.iter().map(|v| (text(&v, "name"), text(&v, "lang"), v)).collect()
}
pub fn init() {
    // the list comes a little later in some browsers: ask early
    voices();
    // let the calls mix with music in the background (iOS 16.4+: "ambient" = do not take the audio session)
    let s = js::navigator("audioSession");
    if s.is_object() {
        js::set(&s, "type", "ambient");
    }
    // a browser lets a page make sound only after a touch or a key
    for e in ["pointerup", "touchend", "keydown"] {
        listen_always(&js::window(), e, |_| {
            if level() != "off" {
                wake();
            }
        });
    }
}

/// The recordings are kept by the service worker under their address: a new recording needs a new number here.
const CLIPS: &str = "1";
/// "Game shot, and the first leg": so many are recorded, after that it is only "game shot"
const LEGS: i64 = 24;
const SETS: i64 = 13;
#[derive(Default)]
struct Player {
    ctx: Option<JsValue>,
    clips: HashMap<String, JsValue>,
    playing: Vec<JsValue>,
    /// when the last clip is over, on the clock of ctx
    end: f64,
    /// every call has a number: what comes late is not played any more
    turn: u32,
    /// the language whose clips were fetched
    warmed: &'static str,
}
thread_local!(static PLAYER: RefCell<Player> = RefCell::default());

/// The language of the referee: a setting of its own, at first that of the app
pub fn language() -> &'static str {
    let l = state::setting("callerLang").text();
    if l == "tr" || l != "en" && nd_core::i18n::is_tr() { "tr" } else { "en" }
}
fn number(o: &JsValue, k: &str) -> f64 {
    js::get(o, k).as_f64().unwrap_or(0.0)
}
fn running(ctx: &JsValue) -> bool {
    js::get(ctx, "state").as_string().as_deref() == Some("running")
}
/// The sound output of the page, made at the first use
fn wake() -> Option<JsValue> {
    let ctx = PLAYER.with_borrow_mut(|p| {
        if p.ctx.is_none() {
            let make = ["AudioContext", "webkitAudioContext"].into_iter().find_map(|k| js::get(&js::global(), k).dyn_into::<js_sys::Function>().ok())?;
            p.ctx = js_sys::Reflect::construct(&make, &js_sys::Array::new()).ok();
        }
        p.ctx.clone()
    })?;
    if !running(&ctx) {
        if let Ok(p) = js::call(&ctx, "resume", &[]) {
            spawn(async { drop(js::wait(Ok(p)).await) });
        }
    }
    Some(ctx)
}
/// `id`: language and name, "en/180"
async fn file(id: &str) -> Result<JsValue, JsValue> {
    let r = js::wait(js::call(&js::global(), "fetch", &[format!("caller/{id}.mp3?v={CLIPS}").into()])).await?;
    if !js::get(&r, "ok").is_truthy() {
        return Err(format!("caller: no {id}").into());
    }
    js::wait(js::call(&r, "arrayBuffer", &[])).await
}
async fn clip(ctx: &JsValue, id: &str) -> Result<JsValue, JsValue> {
    if let Some(c) = PLAYER.with_borrow(|p| p.clips.get(id).cloned()) {
        return Ok(c);
    }
    let bytes = file(id).await?;
    // old Safari knows only the form with functions
    let decoded = js_sys::Promise::new(&mut |ok, no| drop(js::call(ctx, "decodeAudioData", &[bytes.clone(), ok.into(), no.into()])));
    let c = js::wait(Ok(decoded.into())).await?;
    PLAYER.with_borrow_mut(|p| p.clips.insert(id.into(), c.clone()));
    Ok(c)
}
/// Play clips one after the other. `after` waits for what is being said, otherwise that is cut off.
/// No clip, no sound output or no network in time: the device says `text`.
fn play(ids: Vec<String>, after: bool, text: String) {
    let turn = PLAYER.with_borrow_mut(|p| {
        p.turn += 1;
        p.turn
    });
    // true once for each call, and never when there is a newer one
    let mine = move || PLAYER.with_borrow_mut(|p| p.turn == turn && { p.turn += 1; true });
    let Some(ctx) = wake() else { return device(&text) };
    let late = text.clone();
    later(2500, move || {
        if mine() {
            device(&late);
        }
    });
    spawn(async move {
        let mut clips = vec![];
        for id in &ids {
            match clip(&ctx, id).await {
                Ok(c) => clips.push(c),
                Err(e) => {
                    js::warn("caller", &e);
                    break;
                }
            }
        }
        for _ in 0..10 {
            if !running(&ctx) {
                sleep(50).await; // it was only just woken up
            }
        }
        if !mine() {
            return;
        }
        if clips.len() < ids.len() || !running(&ctx) {
            return device(&text);
        }
        PLAYER.with_borrow_mut(|p| {
            let now = number(&ctx, "currentTime");
            if !after {
                p.end = 0.0;
                p.playing.drain(..).for_each(|s| drop(js::call(&s, "stop", &[])));
            }
            let mut at = p.end.max(now);
            for c in &clips {
                let Ok(s) = js::call(&ctx, "createBufferSource", &[]) else { return };
                js::set(&s, "buffer", c.clone());
                let _ = js::call(&s, "connect", &[js::get(&ctx, "destination")]);
                let _ = js::call(&s, "start", &[at.into()]);
                at += number(c, "duration");
                p.playing.push(s);
            }
            p.end = at;
        });
    });
}
/// Fetch every clip once, so that the service worker has them for a game without a network.
pub fn warm() {
    let lite = js::get(&js::navigator("connection"), "saveData").is_truthy();
    let lang = language();
    if level() == "off" || lite || native::in_app() || PLAYER.with_borrow_mut(|p| std::mem::replace(&mut p.warmed, lang)) == lang {
        return;
    }
    later(3000, move || {
        spawn(async move {
            // on the first visit the service worker takes its time, and without it nothing is kept
            for n in 0.. {
                if js::get(&js::navigator("serviceWorker"), "controller").is_object() {
                    break;
                }
                if n == 60 {
                    return PLAYER.with_borrow_mut(|p| p.warmed = "");
                }
                sleep(2000).await;
            }
            let scores = (1..=180).filter(|n| ![163, 166, 169, 172, 173, 175, 176, 178, 179].contains(n)).map(|n: i64| n.to_string());
            let said = ["no-score", "game-shot", "match", "draw", "require"].map(String::from);
            let parts = (1..=LEGS).map(|n| format!("leg-{n}")).chain((1..=SETS).map(|n| format!("set-{n}")));
            let left = (1..=170).filter(|n| lang == "tr" && ![163, 166, 169].contains(n)).map(|n| format!("left-{n}"));
            for id in scores.chain(said).chain(parts).chain(left).filter(|id| lang == "en" || id != "require") {
                if file(&format!("{lang}/{id}")).await.is_err() {
                    return PLAYER.with_borrow_mut(|p| p.warmed = ""); // the next game tries again
                }
            }
        })
    });
}
/// settings.callerLevel: 'all' | 'big' (only 100+, checkouts, bust, game shot) | 'off'. The old `caller: false` = off.
fn level() -> String {
    if state::setting("caller") == J::Bool(false) {
        return "off".into();
    }
    state::setting("callerLevel").or_no("all").text()
}
fn say(ids: Vec<String>, after: bool, text: String) {
    if level() != "off" {
        let lang = language();
        play(ids.into_iter().map(|id| format!("{lang}/{id}")).collect(), after, text);
    }
}
fn device(text: &str) {
    let lang = language();
    let code = if lang == "tr" { "tr-TR" } else { "en-GB" };
    if let Some(a) = native::app() {
        let _ = js::call(&a, "speak", &[text.into(), code.into(), "".into()]);
        return;
    }
    if let Some(d) = native::desk().filter(|d| js::get(d, "os").as_string().as_deref() == Some("linux")) {
        return native::desk_do(&d, "speak", &jo! { "words": text, "lang": lang }); // the web view there has no voice
    }
    let (Some(s), Ok(make)) = (speech(), js::get(&js::global(), "SpeechSynthesisUtterance").dyn_into::<js_sys::Function>()) else { return };
    if js::get(&s, "speaking").is_truthy() || js::get(&s, "pending").is_truthy() {
        let _ = js::call(&s, "cancel", &[]); // only stop our own previous call
    }
    let Ok(u) = js_sys::Reflect::construct(&make, &js_sys::Array::of1(&text.into())) else { return };
    js::set(&u, "lang", code);
    let l = voices();
    if let Some(v) = l.iter().find(|x| x.1.to_lowercase().starts_with(lang)) {
        js::set(&u, "voice", v.2.clone());
    }
    js::set(&u, "rate", 1.02);
    js::set(&u, "pitch", 1);
    let _ = js::call(&s, "speak", &[u.into()]);
}

pub enum Call {
    Score(i64),
    Bust,
    /// the checkout that wins this leg of the set
    Leg(i64),
    /// ... and with it this set of the match
    Set(i64),
    /// the end of the match
    Match,
    Draw,
}
/// The clip and, for the voice of the device, its words
pub fn call(c: Call) {
    let tr = language() == "tr";
    let l = |t: &'static str, e: &'static str| (if tr { t } else { e }).to_string();
    let part = |n: i64, what: &str| {
        let th = match (n % 10, n % 100) {
            (_, 11..=13) => "th",
            (1, _) => "st",
            (2, _) => "nd",
            (3, _) => "rd",
            _ => "th",
        };
        let id = format!("{what}-{n}");
        (id, if tr { format!("{n}. {what} bitti!") } else { format!("Game shot, and the {n}{th} {what}!") })
    };
    let (id, text) = match c {
        Call::Leg(n) if n <= LEGS => part(n, "leg"),
        Call::Set(n) if n <= SETS => part(n, "set"),
        Call::Leg(_) | Call::Set(_) => ("game-shot".into(), l("Oyun bitti!", "Game shot!")),
        Call::Match => ("match".into(), l("Oyun ve maç!", "Game shot, and the match!")),
        Call::Draw => ("draw".into(), l("Berabere", "It's a draw")),
        // a referee has no other word for a bust
        Call::Bust => ("no-score".into(), l("Sayı yok", "No score")),
        Call::Score(n) if level() == "big" && n < 100 => return, // "big moments" only
        Call::Score(0) => ("no-score".into(), l("Sayı yok", "No score")),
        Call::Score(180) => ("180".into(), l("Yüz seksen!", "One hundred and eighty!")),
        Call::Score(n) => (n.to_string(), n.to_string()),
    };
    say(vec![id], false, text);
}
pub fn call_require(rem: i64) {
    if level() == "all" {
        later(1200, move || {
            // Turkish says it in one breath: "81 kaldı"
            if language() == "tr" { say(vec![format!("left-{rem}")], true, format!("{rem} kaldı")) } else { say(vec!["require".into(), rem.to_string()], true, format!("You require {rem}")) }
        });
    }
}
