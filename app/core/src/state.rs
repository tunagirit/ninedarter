//! The saved data: one JSON object under localStorage 'ninedarter:v1', the same as in the JavaScript version. (js/store.js)
use crate::{env, i18n, jo, json::J};
use std::cell::{Cell, RefCell};

pub const KEY: &str = "ninedarter:v1";
const SHAPES: [&str; 8] = ["cookie", "flower", "clover", "sunny", "burst", "pill", "gem", "puffy"];

/// tr: does the browser speak Turkish?
pub fn defaults(tr: bool) -> J {
    jo! {
        "version": 3,
        "settings": jo! {
            "theme": "system", "hue": 50, "lang": if tr { "tr" } else { "en" }, "caller": true, "callerVoice": "", "vibrate": true, "askDoubles": true, "hints": true, "inputMode": "keypad", "botSpeed": 900, "uiScale": "medium"
        },
        // the person using this device ("me"); linked to an account after sign-in
        "profile": jo! { "localId": env::uid(), "name": "", "photo": (), "hue": 50, "shape": "cookie", "linked": false },
        "players": J::arr(), // offline player database
        "matches": J::arr(),
        "active": (),
        "paused": J::arr(), // matches left with "continue later"
        "lastSetup": J::obj(),
        "account": (), // {uid, email, username, avatar}
        "friends": J::arr(),
        "friendReqs": J::arr(),
        "inbox": jo! { "convs": J::arr(), "unread": 0 },
        "cloud": J::obj()
    }
}
/// Saved text -> state, with the changes older versions need
pub fn load(raw: Option<&str>, tr: bool) -> J {
    let def = defaults(tr);
    let Some(d) = raw.and_then(J::parse).filter(J::is_obj) else { return def };
    let mut s = def.clone();
    s.merge(&d);
    for k in ["settings", "profile"] {
        let mut part = def[k].clone();
        part.merge(&d[k]);
        s.set(k, part);
    }
    s.set("cloud", J::obj());
    // what the rest relies on; the JavaScript version would stop here with an error
    for k in ["players", "matches", "paused", "friends", "friendReqs"] {
        if !s[k].is_arr() {
            s.set(k, J::arr());
        }
    }
    let version = s["version"].or_no(1).n();
    if version < 2.0 {
        // v1.0.2: start with an empty offline player list
        s.set("version", 2).set("players", J::arr()).set("lastSetup", J::obj());
    }
    if version < 3.0 {
        // v1.1.7: orange becomes the default colour; the old purple default turns orange too
        s.set("version", 3);
        for k in ["settings", "profile"] {
            if s[k]["hue"].n() == 285.0 || (k == "profile" && s[k]["hue"].is_null()) {
                s.at(k).set("hue", 50);
            }
        }
    }
    s
}

thread_local! {
    static STATE: RefCell<J> = const { RefCell::new(J::Null) };
    /// Writes the text; false when the storage is full
    static WRITE: Cell<fn(&str) -> bool> = const { Cell::new(|_| true) };
    /// The last text reached the storage
    static KEPT: Cell<bool> = const { Cell::new(true) };
    static CHANGED: RefCell<Vec<(u32, std::rc::Rc<dyn Fn()>)>> = const { RefCell::new(vec![]) };
    static NEXT: Cell<u32> = const { Cell::new(0) };
}
pub fn init(raw: Option<&str>, tr: bool, write: fn(&str) -> bool) {
    let s = load(raw, tr);
    WRITE.set(write);
    i18n::set_lang(s["settings"]["lang"].s());
    KEPT.set(write(&s.to_string()));
    STATE.set(s);
}
/// The state now; cheap to call
pub fn get() -> J {
    STATE.with_borrow(J::clone)
}
/// settings[key]
pub fn setting(key: &str) -> J {
    STATE.with_borrow(|s| s["settings"][key].clone())
}
/// Change the state, save it and tell everyone who listens
pub fn update(f: impl FnOnce(&mut J)) {
    let mut s = get();
    f(&mut s);
    replace(s);
}
pub fn replace(s: J) {
    i18n::set_lang(s["settings"]["lang"].s());
    STATE.set(s);
    save();
    tell();
}
fn tell() {
    let l: Vec<_> = CHANGED.with_borrow(|l| l.iter().map(|x| x.1.clone()).collect());
    l.iter().for_each(|f| f());
}
/// Another tab saved this text: take it over, or the next change here would write the old data over it.
pub fn adopt(raw: &str, tr: bool) {
    let now = get();
    if !KEPT.get() || J::parse(raw).filter(J::is_obj).is_none() || now.to_string() == raw {
        return;
    }
    let s = load(Some(raw), tr).with("cloud", now["cloud"].clone());
    i18n::set_lang(s["settings"]["lang"].s());
    STATE.set(s);
    tell();
}
/// Call f after every change. The number is for unsubscribe.
pub fn subscribe(f: impl Fn() + 'static) -> u32 {
    let id = NEXT.get();
    NEXT.set(id + 1);
    CHANGED.with_borrow_mut(|l| l.push((id, std::rc::Rc::new(f))));
    id
}
pub fn unsubscribe(id: u32) {
    CHANGED.with_borrow_mut(|l| l.retain(|x| x.0 != id));
}
fn save() {
    let write = |s: &str| {
        KEPT.set(WRITE.get()(s));
        KEPT.get()
    };
    if write(&get().to_string()) {
        return;
    }
    // Storage full: free space step by step, keeping the newest games intact, until it fits
    for step in 0..3 {
        let mut s = get();
        let l = s.at("matches").list();
        let synced = |m: &J| m["synced"].yes();
        match step {
            0 => l.iter_mut().skip(50).filter(|m| synced(m)).for_each(|m| m.del("actions")), // in the cloud anyway
            1 => l.iter_mut().skip(20).for_each(|m| m.del("actions")),
            _ => {
                let mut i = 0;
                l.retain(|m| {
                    i += 1;
                    i <= 300 || !synced(m)
                });
            }
        }
        STATE.set(s);
        if write(&get().to_string()) {
            return;
        }
    }
}

// ---------- people ----------
/// The local user as a player
pub fn me_player(s: &J) -> J {
    let (p, a) = (&s["profile"], &s["account"]);
    let name = if a.yes() { a["displayName"].or_no(&a["username"]) } else { p["name"].or_no(if s["settings"]["lang"].s() == "tr" { "Ben" } else { "Me" }) };
    let country = if a.yes() { a["country"].or_no(&p["country"]) } else { p["country"].clone() };
    jo! {
        "id": a["uid"].or_no(&p["localId"]), "name": name, "hue": &p["hue"], "shape": &p["shape"], "photo": a["avatar"].or_no(&p["photo"]).or_no(()), "kind": "me", "country": country.or_no(())
    }
}
pub fn friend_player(f: &J) -> J {
    let id = f["id"].text();
    let head: String = id.chars().take(2).take_while(char::is_ascii_hexdigit).collect();
    let n = u32::from_str_radix(&head, 16).ok().filter(|n| *n != 0).unwrap_or_else(|| id.encode_utf16().map(u32::from).sum());
    let hue = (n as f64 * 1.4 + 0.5).floor() % 360.0;
    jo! { "id": id, "name": &f["name"], "hue": hue, "shape": "flower", "photo": f["photo"].or_no(()), "kind": "friend", "country": f["country"].or_no(()) }
}
pub fn offline_player(p: &J) -> J {
    jo! { "id": &p["id"], "name": &p["name"], "hue": &p["hue"], "shape": &p["shape"], "photo": p["photo"].or_no(()), "kind": "offline" }
}
pub fn bot_player(level: i64) -> J {
    jo! { "id": format!("bot-{level}-{}", env::uid()), "name": format!("Bot {level}"), "bot": level, "hue": 200 + level * 8, "shape": "gem" }
}
pub fn add_player(name: &str) -> J {
    let s = get();
    let used = |h: i64| s["players"].a().iter().any(|p| p["hue"].num() == Some(h as f64));
    let hue = [262, 20, 150, 330, 200, 80, 290, 45, 175, 0].into_iter().find(|h| !used(*h)).unwrap_or_else(|| env::below(360) as i64);
    let p = jo! { "id": env::uid(), "name": name.trim(), "hue": hue, "shape": SHAPES[s["players"].len() % SHAPES.len()], "created": env::now() };
    update(|s| s.at("players").push(&p));
    p
}

// ---------- backup ----------
/// A backup file -> the state after loading it, or None when it is not one.
/// Who is signed in, their friends and messages stay as they are: they belong to the session, not to the file.
pub fn import(json: &str, tr: bool) -> Option<J> {
    let mut d = J::parse(json).filter(|d| d["players"].is_arr() && d["matches"].is_arr())?;
    let some = d["players"].len() + d["matches"].len() > 0;
    let known = |p: &J| p["id"].is_str() && p["name"].is_str();
    let running = |m: &J| m["id"].is_str() && m["type"].is_str() && m["config"]["players"].is_arr() && m["actions"].is_arr();
    d.at("players").list().retain(known);
    d.at("matches").list().retain(|m| m["id"].is_str() && m["type"].is_str() && m["players"].is_arr() && m["stats"].is_arr());
    if some && d["players"].is_empty() && d["matches"].is_empty() {
        return None;
    }
    if d["paused"].is_arr() {
        d.at("paused").list().retain(running);
    } else {
        d.del("paused");
    }
    if !running(&d["active"]) {
        d.del("active");
    }
    let (now, def) = (get(), defaults(tr));
    for k in ["account", "friends", "friendReqs", "inbox", "cloud"] {
        d.del(k);
    }
    if !d["profile"].is_obj() || (now["account"].yes() && d["profile"]["linked"].yes()) {
        d.del("profile");
    }
    let mut s = now.clone();
    s.merge(&def);
    for k in ["account", "friends", "friendReqs", "inbox", "cloud", "profile"] {
        s.set(k, &now[k]);
    }
    s.merge(&d);
    let mut settings = def["settings"].clone();
    settings.merge(&d["settings"]);
    s.set("settings", settings);
    Some(s)
}
