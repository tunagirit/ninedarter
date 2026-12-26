//! The faults of the test report of 2026-12-26: each case failed before it was repaired.
use nd_core::darts::{self, d, Rule};
use nd_core::{jo, json::J, numbers, rules, state};

fn x01_config(n: usize, more: J) -> J {
    let players: J = (0..n).map(|i| jo! { "id": format!("p{i}"), "name": format!("P{i}") }).collect();
    let mut c = jo! { "players": players, "start": 501, "in": "straight", "out": "double", "sets": false, "legsToWin": 1, "setsToWin": 1, "rounds": 0 };
    c.merge(&more);
    c
}
fn score(n: i64) -> J {
    jo! { "score": n }
}
#[test]
fn one_left_can_be_finished_straight_out() {
    assert_eq!(darts::min_checkout_darts(1, Rule::Straight), Some(1));
    assert_eq!(darts::checkout_route(1, 3, Rule::Straight), Some(vec![d(1, 1)]));
    for out in [Rule::Double, Rule::Master] {
        assert_eq!(darts::min_checkout_darts(1, out), None);
    }
    // online: the other side takes it too
    let c = x01_config(2, jo! { "start": 61, "out": "straight" });
    let f = rules::fold("x01", &c, &[(0, score(60)), (1, score(0)), (0, score(1))]).unwrap();
    assert_eq!((f.used, f.state.winner()), (vec![true; 3], Some(0)));
}
#[test]
fn a_bust_counts_three_darts_however_it_was_typed() {
    let c = x01_config(1, jo! { "start": 40 });
    let darts = nd_core::x01::compute(&c, &[jo! { "darts": J::from([jo! { "n": 20, "m": 3 }]) }]);
    let pad = nd_core::x01::compute(&c, &[score(60)]);
    assert!(darts.visits[0].bust && pad.visits[0].bust);
    assert_eq!((darts.visits[0].used, pad.visits[0].used), (3, 3));
}
fn saved(c: &J, l: &[J]) -> J {
    let s = nd_core::x01::compute(c, l);
    assert!(s.finished);
    jo! { "id": "m", "type": "x01", "config": c, "players": &c["players"], "stats": nd_core::x01::stats(&s, c), "winner": "p0" }
}
#[test]
fn checkout_percentage_counts_only_what_was_aimed_at_a_double() {
    let straight = saved(&x01_config(1, jo! { "start": 60, "out": "straight" }), &[score(60).with("dbl", 0)]);
    let double = saved(&x01_config(1, jo! { "start": 40 }), &[score(0).with("dbl", 3), score(40).with("dbl", 1)]);
    let silent = saved(&x01_config(1, jo! { "start": 40 }), &[score(40).with("dbl", 0)]); // "ask for doubles" is off
    let sum = |l: Vec<J>| numbers::aggregate_x01(&J::from(l), "p0").co_pct;
    assert_eq!(sum(vec![straight.clone(), straight.clone(), straight.clone(), double.clone()]), 25.0);
    assert_eq!(sum(vec![silent.clone(), silent, double.clone()]), 25.0);
    // matches saved by older versions do not say how many finishes were counted
    let old = |m: &J| {
        let mut m = m.clone();
        m.at("stats").list()[0].del("coDbl");
        m
    };
    assert_eq!(sum(vec![old(&straight), old(&straight), old(&double)]), 25.0);
}
#[test]
fn a_leg_won_at_the_bull_is_no_best_leg() {
    let c = x01_config(2, jo! { "rounds": 1 });
    let l = [score(100), score(60), jo! { "bull": 50 }, jo! { "bull": 0 }];
    let m = saved(&c, &l);
    assert!(m["stats"][0]["bestLeg"].is_null());
    let mut old = m;
    old.at("stats").list()[0].set("bestLeg", 3);
    assert_eq!(numbers::aggregate_x01(&J::from([old]), "p0").best, None);
}
#[test]
fn a_double_in_has_a_highest_first_visit() {
    for (n, inn, ok) in [(180, Rule::Double, false), (171, Rule::Double, false), (170, Rule::Double, true), (1, Rule::Double, false), (0, Rule::Double, true), (2, Rule::Double, true), (180, Rule::Master, true), (1, Rule::Master, false), (180, Rule::Straight, true)] {
        assert_eq!(darts::can_open(n, inn), ok, "{n} {inn:?}");
    }
}
#[test]
fn bobs_27_can_end_level() {
    let c = x01_config(2, jo! { "outAtZero": false });
    let l: Vec<J> = (0..42).map(|_| jo! { "hits": 1 }).collect();
    let s = nd_core::game::compute("bobs27", &c, &l).unwrap();
    assert!(s.finished() && s.tie());
    assert_eq!(s.winner(), None);
    let mut l = l;
    l[41] = jo! { "hits": 2 };
    let s = nd_core::game::compute("bobs27", &c, &l).unwrap();
    assert!(!s.tie());
    assert_eq!(s.winner(), Some(1));
}
#[test]
fn a_backup_does_not_bring_an_account() {
    state::init(None, true, |_| true);
    state::update(|s| {
        s.set("account", jo! { "uid": "me" }).set("friends", J::from([jo! { "id": "f" }]));
        s.at("profile").set("localId", "me").set("linked", true);
    });
    let file = jo! {
        "players": J::from([jo! { "id": "a", "name": "Ada" }, J::Null]), "matches": J::from([jo! { "id": "m", "type": "x01", "players": J::arr(), "stats": J::arr() }, 5.into()]),
        "account": jo! { "uid": "other" }, "friends": J::arr(), "inbox": jo! { "convs": J::from([1]) }, "cloud": jo! { "x": 1 }, "profile": jo! { "localId": "other", "linked": true }, "settings": jo! { "theme": "dark" }
    };
    let s = state::import(&file.to_string(), true).unwrap();
    assert_eq!((s["account"]["uid"].s(), s["profile"]["localId"].s(), s["friends"].len(), s["settings"]["theme"].s()), ("me", "me", 1, "dark"));
    assert!(s["cloud"]["x"].is_null() && s["inbox"]["convs"].is_empty());
    assert_eq!((s["players"].len(), s["matches"].len()), (1, 1)); // the broken entries are left out
    assert!(state::import(r#"{"players":[null],"matches":[null,5]}"#, true).is_none());
    assert!(state::import(r#"{"players":[],"matches":[]}"#, true).is_some());
}
#[test]
fn another_tab_changes_the_state() {
    state::init(None, true, |_| true);
    let mut other = state::get();
    other.set("matches", J::from([jo! { "id": "new" }]));
    state::update(|s| {
        s.at("cloud").set("syncing", true);
    });
    state::adopt(&other.to_string(), true);
    let s = state::get();
    assert_eq!((s["matches"].len(), s["cloud"]["syncing"].yes()), (1, true));
    // the storage is full: what only this tab has must not be dropped
    state::init(None, true, |_| false);
    state::update(|s| s.at("matches").push(jo! { "id": "mine" }));
    state::adopt(&other.to_string(), true);
    assert_eq!(state::get()["matches"][0]["id"].s(), "mine");
}
