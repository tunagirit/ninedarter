//! What several screens write the same way
use crate::js;
use nd_core::{i18n::{is_tr, t}, jo, json::J};

/// "501 · First to 3 legs"
pub fn mode_name(kind: &str, c: &J) -> String {
    let teams = if c["teams"].yes() { format!(" · {}", t("setup.teams")) } else { String::new() };
    match kind {
        "x01" => {
            // "best of" shows the number of legs/sets played (Best of 5), "first to" the number to win
            let sets = c["sets"].yes();
            let played = &c[if sets { "setsN" } else { "legsN" }];
            let best = c["fmt"].s() == "best" && played.yes();
            let n = if best { played } else { &c[if sets { "setsToWin" } else { "legsToWin" }] };
            let unit = t(if sets { "setup.sets" } else if n.num() == Some(1.0) { "setup.leg" } else { "setup.legs" });
            format!("{} · {} {} {unit}{teams}", c["start"].text(), t(if best { "setup.bestOf" } else { "setup.firstTo" }), n.text())
        }
        "cricket" => {
            let mode = c["mode"].or_no("cricket");
            let mut s = t(&format!("cricket.{}", mode.s())).to_string();
            if c["no1011"].yes() {
                s += &format!(" · {}", t("setup.no1011Short"));
            }
            let sc = c["scoring"].s();
            if !sc.is_empty() && sc != "points" && c["mode"].s() != "akyaka" {
                s += &format!(" · {}", t(&format!("scoring.{sc}")));
            } else if sc.is_empty() && (c["cutthroat"].yes() || c["variant"].s() == "cutthroat") {
                s += &format!(" · {}", t("scoring.penalty"));
            }
            s + &teams
        }
        "atc" if c["mode"].s() != "any" => format!("{} · {}", t("mode.atc"), t(&format!("setup.atc.{}", c["mode"].s()))),
        "checkout" => format!("{} · {}–{}", t("mode.checkout"), c["min"].text(), c["max"].text()),
        _ => t(&format!("mode.{kind}")).into(),
    }
}
/// The language for dates
pub fn locale() -> &'static str {
    if is_tr() { "tr-TR" } else { "en-GB" }
}
pub fn hm() -> J {
    jo! { "hour": "2-digit", "minute": "2-digit" }
}
/// 14:05 today, 3 May on other days
pub fn ago(when: &J) -> String {
    let ms = js::time_of(when);
    let day = |ms: f64| js::date(ms, "toDateString", "", &J::Null);
    if day(ms) == day(js::now()) {
        js::date(ms, "toLocaleTimeString", locale(), &hm())
    } else {
        js::date(ms, "toLocaleDateString", locale(), &jo! { "day": "numeric", "month": "short" })
    }
}
