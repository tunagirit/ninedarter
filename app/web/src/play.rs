//! The life of a match: start, visits, undo, finish and archive, "continue later". (js/match.js)
use crate::view::later;
use crate::{cloud, js, net, ui};
use nd_core::{env, game, game::State, i18n::t, jo, json::J, state};

pub use crate::js::go;

/// An online match cannot wait: another match starts after it.
fn online_runs() -> bool {
    if state::get()["active"]["online"].no() {
        return false;
    }
    ui::snack(t("online.first"));
    go("#/game");
    true
}
fn park(s: &mut J, m: J, without: &J) {
    let rest: Vec<J> = s["paused"].a().iter().filter(|p| p["id"] != *without && p["id"] != m["id"]).cloned().collect();
    let l: J = std::iter::once(m.with("pausedAt", env::now())).chain(rest).collect();
    s.set("paused", l);
}
pub fn start(kind: &str, config: J) {
    begin(kind, config, None);
}
/// extra: the fields of an online match
pub fn begin(kind: &str, config: J, extra: Option<J>) {
    if online_runs() {
        return;
    }
    let config = if config["mode"].s() == "fullboard" { config.with("houses", true) } else { config };
    state::update(|s| {
        // a match that is still running is kept in the paused list instead of being lost
        let a = s["active"].clone();
        if !a["actions"].is_empty() {
            park(s, a, &J::Null);
        }
        let mut m = jo! { "id": env::uid(), "type": kind, "config": &config, "actions": J::arr(), "started": env::now() };
        match &extra {
            Some(x) => m.merge(x),
            None => {
                s.at("lastSetup").set(if config["mode"].s() == "akyaka" { "akyaka" } else { kind }, &config);
            }
        }
        s.set("active", m);
    });
    // the dart animation plays first, the match opens underneath just before it fades
    let open = js::func(|_| go("#/game"));
    let intro = state::setting("startAnim") != J::Bool(false) && js::call(&js::global(), "ndIntro", &[js::object(&[("beforeOut", open)])]).is_ok();
    if !intro {
        go("#/game");
    }
}
fn set_actions(actions: Vec<J>) {
    state::update(|s| {
        s.at("active").set("actions", actions);
    });
}
/// Add a visit; returns the new state. Archives the match when it is finished.
pub fn push(action: J) -> Option<State> {
    let a = state::get()["active"].clone();
    if a.no() {
        return None;
    }
    if a["online"].yes() {
        return net::push_mine(action); // the match ends when the server has the last visit
    }
    let mut l = a["actions"].a().to_vec();
    l.push(action);
    let st = game::compute(a["type"].s(), &a["config"], &l)?;
    set_actions(l);
    if st.finished() {
        finish(&st, None, false);
    }
    Some(st)
}
pub fn undo() -> bool {
    let a = state::get()["active"].clone();
    if a["actions"].is_empty() {
        return false;
    }
    if a["online"].yes() {
        return net::undo_mine();
    }
    let mut l = a["actions"].a().to_vec();
    l.pop();
    // also roll back bot visits so the human gets their turn back
    while let Some(st) = game::compute(a["type"].s(), &a["config"], &l).filter(|_| !l.is_empty()) {
        if a["config"]["players"][st.current()]["bot"].no() {
            break;
        }
        l.pop();
    }
    set_actions(l);
    true
}
/// won: the side that wins because the online opponent left (forfeit)
pub fn finish(st: &State, won: Option<usize>, forfeit: bool) {
    let (a, now) = (state::get()["active"].clone(), env::now());
    let (c, winner) = (&a["config"], won.or(st.winner()));
    let mut rec = jo! {
        "id": &a["id"], "type": &a["type"], "date": &a["started"], "ended": now, "config": c, "actions": &a["actions"], "players": &c["players"], "stats": st.stats(a["type"].s(), c)
    };
    if a["online"].yes() {
        rec.set("online", &a["online"]["opp"]).set("game", &a["online"]["game"]).set_if("cam", a["online"]["cam"].yes().into());
    }
    rec.set_if("forfeit", forfeit.into()).set_if("tie", st.tie().into());
    if c["teams"].yes() {
        let ids: J = winner.map_or(J::arr(), |w| c["teams"][w].a().iter().map(|i| c["players"][i.u()]["id"].clone()).collect());
        rec.set("winner", ()).set("winners", ids);
    } else {
        rec.set("winner", winner.map_or(J::Null, |w| c["players"][w]["id"].clone()));
    }
    state::update(|s| {
        let l = s.at("matches").list();
        l.retain(|m| m["id"] != rec["id"]);
        l.insert(0, rec.clone());
        s.set("active", ());
    });
    let id = rec["id"].text();
    later(650, move || go(&format!("#/result/{id}")));
    if cloud::uid().is_some() {
        cloud::quietly(cloud::sync_matches());
    }
}
pub fn abandon() {
    state::update(|s| {
        s.set("active", ());
    });
}
pub fn rematch(rec: &J) {
    let (mut c, kind) = (rec["config"].clone(), rec["type"].s());
    // the other side starts the rematch
    if kind == "x01" || kind == "cricket" {
        let n = if c["teams"].yes() { c["teams"].len() } else { c["players"].len() };
        c.set("first", (c["first"].u() + 1) % n.max(1));
    } else {
        let l = c.at(if rec["config"]["teams"].yes() { "teams" } else { "players" }).list();
        if l.len() > 1 {
            l.rotate_left(1);
        }
    }
    if kind == "checkout" {
        c.set("seed", env::below(1_000_000_000));
    }
    start(kind, c);
}
pub fn delete(id: &str) {
    cloud::delete_remote_match(id);
    state::update(|s| s.at("matches").list().retain(|m| m["id"].s() != id));
}

// ---------- paused matches ----------
/// "Continue later": put the running match aside so another one can be played meanwhile.
pub fn pause() {
    state::update(|s| {
        let a = s["active"].clone();
        if a.yes() {
            park(s, a, &J::Null);
            s.set("active", ());
        }
    });
}
/// Bring a paused match back; whatever was running goes to the paused list.
pub fn resume(id: &str) {
    if online_runs() {
        return;
    }
    state::update(|s| {
        let Some(m) = s["paused"].a().iter().find(|p| p["id"].s() == id).cloned() else { return };
        let a = s["active"].clone();
        if a["actions"].is_empty() {
            s.at("paused").list().retain(|p| p["id"].s() != id);
        } else {
            park(s, a, &m["id"]);
        }
        s.set("active", m);
    });
    go("#/game");
}
pub fn discard(id: &str) {
    state::update(|s| s.at("paused").list().retain(|p| p["id"].s() != id));
}
