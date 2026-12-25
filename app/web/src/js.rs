//! The browser's own objects by name: for things web-sys does not have, and for supabase.js.
use js_sys::{Array, Function, Reflect, JSON};
use nd_core::json::J;
use wasm_bindgen::{prelude::*, JsCast};

pub fn window() -> web_sys::Window {
    web_sys::window().expect("window")
}
pub fn document() -> web_sys::Document {
    window().document().expect("document")
}
pub fn global() -> JsValue {
    js_sys::global().into()
}
/// oklch(l c h) as this web engine understands it: old ones get rgb() from css/old.js
pub fn color(l: f64, c: f64, h: f64) -> String {
    let old = get(&global(), "ndOld");
    call(&old, "color", &[l.into(), c.into(), h.into()]).ok().and_then(|v| v.as_string()).unwrap_or_else(|| format!("oklch({l} {c} {h})"))
}
/// The style that gives an element its own hue ("--ph" players, "--sh" swatches), for old web engines with the ready colours
pub fn hue(name: &str, h: f64) -> String {
    let old = get(&global(), "ndOld");
    format!("{name}:{h}{}", call(&old, "hue", &[name.into(), h.into()]).ok().and_then(|v| v.as_string()).unwrap_or_default())
}
pub fn now() -> f64 {
    js_sys::Date::now()
}
/// Milliseconds since the page was opened
pub fn clock() -> f64 {
    window().performance().map_or_else(now, |p| p.now())
}
/// o[k], undefined when there is no such thing
/// Where the pointer is. client_x() of web-sys cuts off the fraction, which high-resolution screens have.
pub fn pointer(e: &web_sys::MouseEvent) -> (f64, f64) {
    let v = |k| get(e, k).as_f64().unwrap_or(0.0);
    (v("clientX"), v("clientY"))
}
pub fn get(o: &JsValue, k: &str) -> JsValue {
    if o.is_null() || o.is_undefined() {
        return JsValue::UNDEFINED;
    }
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
/// get(get(o, a), b) ... for "a.b.c"
pub fn path(o: &JsValue, p: &str) -> JsValue {
    p.split('.').fold(o.clone(), |o, k| get(&o, k))
}
pub fn set(o: &JsValue, k: &str, v: impl Into<JsValue>) {
    let _ = Reflect::set(o, &k.into(), &v.into());
}
/// o.k(...args)
pub fn call(o: &JsValue, k: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: Function = get(o, k).dyn_into().map_err(|_| JsValue::from(format!("no function {k}")))?;
    Reflect::apply(&f, o, &args.iter().collect::<Array>())
}
pub fn has(o: &JsValue, k: &str) -> bool {
    !get(o, k).is_undefined() && !get(o, k).is_null()
}
/// await v
pub async fn wait(v: Result<JsValue, JsValue>) -> Result<JsValue, JsValue> {
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&v?)).await
}
pub fn to_j(v: &JsValue) -> J {
    match JSON::stringify(v) {
        Ok(s) => s.as_string().and_then(|s| J::parse(&s)).unwrap_or(J::Null),
        Err(_) => J::Null,
    }
}
pub fn from_j(v: &J) -> JsValue {
    JSON::parse(&v.to_string()).unwrap_or(JsValue::NULL)
}
pub fn object(fields: &[(&str, JsValue)]) -> JsValue {
    let o = js_sys::Object::new().into();
    fields.iter().for_each(|(k, v)| set(&o, k, v.clone()));
    o
}
/// A function for JavaScript that stays for as long as the page is open
pub fn func(f: impl FnMut(JsValue) + 'static) -> JsValue {
    Closure::<dyn FnMut(JsValue)>::new(f).into_js_value()
}
/// What an error says
pub fn message(e: &JsValue) -> String {
    get(e, "message").as_string().or_else(|| e.as_string()).unwrap_or_default()
}
pub fn warn(what: &str, e: &JsValue) {
    let _ = call(&get(&global(), "console"), "warn", &[what.into(), e.clone()]);
}

pub fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}
pub fn session() -> Option<web_sys::Storage> {
    window().session_storage().ok().flatten()
}
pub fn hash() -> String {
    window().location().hash().unwrap_or_default()
}
pub fn go(hash: &str) {
    let _ = window().location().set_hash(hash);
}
pub fn hidden() -> bool {
    document().hidden()
}
pub fn navigator(k: &str) -> JsValue {
    path(&global(), &format!("navigator.{k}"))
}
pub fn navigator_object() -> JsValue {
    get(&global(), "navigator")
}
pub fn user_agent() -> String {
    navigator("userAgent").as_string().unwrap_or_default()
}
pub fn online() -> bool {
    navigator("onLine").as_bool().unwrap_or(true)
}
/// dispatchEvent(new CustomEvent(name, { detail }))
pub fn dispatch(name: &str, detail: JsValue) {
    let o = web_sys::CustomEventInit::new();
    o.set_detail(&detail);
    if let Ok(e) = web_sys::CustomEvent::new_with_event_init_dict(name, &o) {
        let _ = window().dispatch_event(&e);
    }
}
pub fn element<T: JsCast>(name: &str) -> T {
    document().create_element(name).expect("element").unchecked_into()
}
/// A date the way the browser writes it. how: toLocaleDateString, toLocaleTimeString or toLocaleString
pub fn date(ms: f64, how: &str, locale: &str, options: &J) -> String {
    let d: JsValue = js_sys::Date::new(&ms.into()).into();
    let l = if locale.is_empty() { Array::new().into() } else { JsValue::from(locale) };
    let o = if options.is_null() { JsValue::UNDEFINED } else { from_j(options) };
    call(&d, how, &[l, o]).ok().and_then(|v| v.as_string()).unwrap_or_default()
}
/// new Date(text or number) as milliseconds; NaN when it is no date
pub fn time_of(v: &J) -> f64 {
    js_sys::Date::new(&if let Some(n) = v.num() { n.into() } else { JsValue::from(v.s()) }).get_time()
}
pub fn iso(ms: f64) -> String {
    js_sys::Date::new(&ms.into()).to_iso_string().into()
}
pub fn uuid() -> String {
    call(&get(&global(), "crypto"), "randomUUID", &[]).ok().and_then(|v| v.as_string()).unwrap_or_else(nd_core::env::uid)
}
/// localeCompare in this language
pub fn compare(a: &str, b: &str, lang: &str) -> std::cmp::Ordering {
    js_sys::JsString::from(a).locale_compare(b, &Array::of1(&lang.into()), &js_sys::Object::new()).cmp(&0)
}
