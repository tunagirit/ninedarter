//! Texts in Turkish and English. The table (texts.rs) is made from js/i18n.js by tools/texts.mjs. (js/i18n.js)
use crate::texts::TEXTS;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Display;

thread_local!(static TR: Cell<bool> = const { Cell::new(false) });
pub fn set_lang(lang: &str) {
    TR.set(lang == "tr");
}
pub fn is_tr() -> bool {
    TR.get()
}
pub fn lang() -> &'static str {
    if is_tr() { "tr" } else { "en" }
}
/// The text for a key in the chosen language (else English, else the key itself)
pub fn t(key: &str) -> &'static str {
    let Ok(i) = TEXTS.binary_search_by(|e| e.0.cmp(key)) else { return keep(key) };
    let (_, tr, en) = TEXTS[i];
    let first = if is_tr() { tr.or(en) } else { en };
    first.unwrap_or_else(|| keep(key))
}
fn keep(key: &str) -> &'static str {
    thread_local!(static KEYS: RefCell<HashMap<String, &'static str>> = RefCell::default());
    KEYS.with_borrow_mut(|m| *m.entry(key.into()).or_insert_with(|| Box::leak(key.to_string().into_boxed_str())))
}
/// With {names} filled in
pub fn tv(key: &str, vars: &[(&str, &dyn Display)]) -> String {
    vars.iter().fold(t(key).to_string(), |s, (k, v)| s.replacen(&format!("{{{k}}}"), &v.to_string(), 1))
}
