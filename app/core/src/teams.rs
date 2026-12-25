//! Sides: a side is a single player or a team. config.teams = [[player index, ...], ...] (optional). (js/teams.js)
use crate::{i18n::tv, json::J};

pub fn sides_of(config: &J) -> Vec<Vec<usize>> {
    let l: Vec<Vec<usize>> = if config["teams"].yes() { config["teams"].a().iter().map(|t| t.a().iter().map(J::u).collect()).collect() } else { (0..config["players"].len()).map(|i| vec![i]).collect() };
    // broken data must not stop the app
    let l: Vec<Vec<usize>> = l.into_iter().filter(|s| !s.is_empty()).collect();
    if l.is_empty() {
        vec![vec![0]]
    } else {
        l
    }
}
pub fn is_team_game(config: &J) -> bool {
    config["teams"].yes()
}
pub fn side_name(config: &J, s: usize) -> String {
    if is_team_game(config) {
        tv("team.n", &[("n", &(s + 1))])
    } else {
        config["players"][s]["name"].text()
    }
}
pub fn side_of_player(config: &J, p: usize) -> Option<usize> {
    sides_of(config).iter().position(|s| s.contains(&p))
}
/// Did player `pid` win match record `m`? Works for solo and team games.
pub fn is_winner(m: &J, pid: &str) -> bool {
    if m["winners"].yes() {
        m["winners"].a().iter().any(|w| w.s() == pid)
    } else {
        m["winner"].is_str() && m["winner"].s() == pid
    }
}
pub fn winner_names(m: &J) -> String {
    let named = |ok: &dyn Fn(&J) -> bool| m["players"].a().iter().filter(|p| ok(p)).map(|p| p["name"].text()).collect::<Vec<_>>();
    if m["winners"].yes() {
        named(&|p| m["winners"].a().contains(&p["id"])).join(" & ")
    } else {
        named(&|p| p["id"] == m["winner"]).into_iter().next().unwrap_or_default()
    }
}
/// config.first and the like: which side starts
pub(crate) fn first_side(config: &J, n: usize) -> usize {
    config["first"].u() % n
}
