//! Nationality: ISO 3166-1 alpha-2 codes, country names in the player's language (Intl.DisplayNames) and small flag images
//! from the flag-icons package (MIT) on jsDelivr; the service worker keeps them for offline use. (js/flags.js)
use crate::js;
use js_sys::Array;
use nd_core::{i18n, jo};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue};
use yew::prelude::*;

pub const COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ \
CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY \
HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ \
NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ \
TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS XK YE YT ZA ZM ZW";
/// The home nations of darts get their own flags too: code, Turkish, English
const EXTRA: [(&str, &str, &str); 4] = [("GB-ENG", "İngiltere", "England"), ("GB-SCT", "İskoçya", "Scotland"), ("GB-WLS", "Galler", "Wales"), ("GB-NIR", "Kuzey İrlanda", "Northern Ireland")];

pub fn is_country(c: &str) -> bool {
    EXTRA.iter().any(|e| e.0 == c) || (c.len() == 2 && COUNTRIES.split(' ').any(|q| q == c))
}
pub fn country_name(code: &str) -> String {
    thread_local!(static NAMES: RefCell<HashMap<(bool, String), String>> = RefCell::default());
    if let Some(e) = EXTRA.iter().find(|e| e.0 == code) {
        return if i18n::is_tr() { e.1 } else { e.2 }.into();
    }
    let key = (i18n::is_tr(), code.to_string());
    NAMES.with_borrow_mut(|m| m.entry(key).or_insert_with(|| look_up(code).unwrap_or_else(|| code.into())).clone())
}
fn look_up(code: &str) -> Option<String> {
    let make = js::path(&js::global(), "Intl.DisplayNames").dyn_into::<js_sys::Function>().ok()?;
    let args: Array = [Array::of1(&i18n::lang().into()).into(), js::from_j(&jo! { "type": "region" })].iter().collect();
    let names: JsValue = js_sys::Reflect::construct(&make, &args).ok()?;
    js::call(&names, "of", &[code.into()]).ok()?.as_string()
}
/// All countries by name: (code, name)
pub fn country_list() -> Vec<(&'static str, String)> {
    let mut l: Vec<_> = COUNTRIES.split(' ').chain(EXTRA.iter().map(|e| e.0)).map(|c| (c, country_name(c))).collect();
    l.sort_by(|a, b| js::compare(&a.1, &b.1, i18n::lang()));
    l
}
pub fn flag_url(code: &str) -> String {
    format!("https://cdn.jsdelivr.net/npm/flag-icons@7.2.3/flags/1x1/{}.svg", code.to_lowercase())
}
pub fn flag(code: &str) -> Html {
    if !is_country(code) {
        return Html::default();
    }
    html! { <img class="flag" src={flag_url(code)} alt={code.to_string()} crossorigin="anonymous" loading="lazy" decoding="async" draggable="false" /> }
}
