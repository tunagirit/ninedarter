//! Matches and photos from the server are untrusted data. (js/cloud.js)
use crate::json::J;

const TYPES: [&str; 8] = ["x01", "cricket", "atc", "bobs27", "checkout", "c121", "doubles", "shanghai"];

/// Photos may only be inline images or files in this project's avatar bucket (no third-party URLs that could track viewers).
pub fn safe_photo<'a>(u: &'a J, server: &str) -> Option<&'a str> {
    let s = u.s();
    let inline = ["jpeg", "png", "webp"].iter().any(|k| s.strip_prefix("data:image/").and_then(|r| r.strip_prefix(k)).is_some_and(|r| r.starts_with(";base64,")));
    (inline || (!server.is_empty() && s.strip_prefix(server).is_some_and(|r| r.starts_with("/storage/v1/object/public/avatars/")))).then_some(s)
}
fn hue(h: &J) -> f64 {
    let n = match h {
        J::Str(s) if s.trim().is_empty() => Some(0.0),
        J::Str(s) => s.trim().parse().ok(),
        J::Null => Some(0.0),
        J::Bool(b) => Some(f64::from(u8::from(*b))),
        h => h.num(),
    };
    n.filter(|n| n.is_finite()).map_or(50.0, |n| (n + 0.5).floor().rem_euclid(360.0))
}
/// A match row, only when it has the shape the app needs
pub fn clean_match(d: &J, id: &str, server: &str) -> Option<J> {
    let players = d["players"].a();
    let ok = TYPES.contains(&d["type"].s())
        && (1..=16).contains(&players.len())
        && players.iter().all(|p| p["id"].is_str() && p["name"].is_str())
        && d["stats"].len() == players.len()
        && d["stats"].a().iter().all(|x| x.is_obj() || x.is_arr())
        && d["date"].num().is_some_and(f64::is_finite);
    if !ok {
        return None;
    }
    let players: Vec<J> = players
        .iter()
        .map(|p| {
            let name: Vec<u16> = p["name"].s().encode_utf16().take(40).collect();
            let photo = safe_photo(&p["photo"], server).map_or(J::Null, J::from);
            let mut q = p.clone();
            // what the app shows without asking: only the kinds of values it expects
            q.set("name", String::from_utf16_lossy(&name)).set("hue", hue(&p["hue"])).set("photo", photo);
            q
        })
        .collect();
    let players = J::from(players);
    let config = if d["config"].is_obj() { d["config"].clone() } else { J::obj() };
    Some(d.clone().with("id", id).with("players", &players).with("config", config.with("players", &players)))
}
