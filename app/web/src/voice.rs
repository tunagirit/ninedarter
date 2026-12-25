//! The caller: Web Speech, or the voice of the Android / Linux app. (js/voice.js)
use crate::view::later;
use crate::{js, native};
use nd_core::{json::J, jo, state};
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
/// (name, language)
pub fn available(lang: &str) -> Vec<(String, String)> {
    voices().into_iter().filter(|v| v.1.to_lowercase().starts_with(lang)).map(|v| (v.0, v.1)).collect()
}
pub fn init() {
    // the list comes a little later in some browsers: ask early
    voices();
    // let the calls mix with music in the background (iOS 16.4+: "ambient" = do not take the audio session)
    let s = js::navigator("audioSession");
    if s.is_object() {
        js::set(&s, "type", "ambient");
    }
}
/// settings.callerLevel: 'all' | 'big' (only 100+, checkouts, bust, game shot) | 'off'. The old `caller: false` = off.
fn level() -> String {
    if state::setting("caller") == J::Bool(false) {
        return "off".into();
    }
    state::setting("callerLevel").or_no("all").text()
}
pub fn speak(text: &str) {
    if level() == "off" {
        return;
    }
    let lang = state::setting("lang").text();
    let (code, wanted) = (if lang == "tr" { "tr-TR" } else { "en-GB" }, state::setting("callerVoice").text());
    if let Some(a) = native::app() {
        let v = if !wanted.is_empty() && available(&lang).iter().any(|x| x.0 == wanted) { wanted.as_str() } else { "" };
        let _ = js::call(&a, "speak", &[text.into(), code.into(), v.into()]);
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
    if let Some(v) = l.iter().find(|x| x.0 == wanted).or_else(|| l.iter().find(|x| x.1.to_lowercase().starts_with(&lang))) {
        js::set(&u, "voice", v.2.clone());
    }
    js::set(&u, "rate", 1.02);
    js::set(&u, "pitch", 1);
    let _ = js::call(&s, "speak", &[u.into()]);
}

pub enum Call {
    Score(i64),
    Bust,
    Checkout,
}
pub fn call(c: Call) {
    let tr = nd_core::i18n::is_tr();
    match c {
        Call::Checkout => speak(if tr { "Oyun bitti!" } else { "Game shot!" }),
        Call::Bust => speak(if tr { "Bast" } else { "Bust" }),
        Call::Score(n) if level() == "big" && n < 100 => {} // "big moments" only
        Call::Score(0) => speak(if tr { "Sayı yok" } else { "No score" }),
        Call::Score(180) => speak(if tr { "Yüz seksen!" } else { "One hundred and eighty!" }),
        Call::Score(n) => speak(&n.to_string()),
    }
}
pub fn call_require(rem: i64) {
    if level() == "all" {
        let tr = nd_core::i18n::is_tr();
        later(1200, move || speak(&if tr { format!("{rem} gerekiyor") } else { format!("You require {rem}") }));
    }
}
