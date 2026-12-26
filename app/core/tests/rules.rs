//! The cases of tests/x01.test.js, cricket.test.js, online.test.js and native.test.js, against the Rust version.
use nd_core::{cricket, darts::d, jo, json::J, numbers::newer, rules, x01};

fn p(n: usize) -> J {
    (0..n).map(|i| jo! { "id": format!("p{i}"), "name": format!("P{i}") }).collect()
}
fn t(n: i32) -> J {
    d(n, 3).into()
}
fn dbl(n: i32) -> J {
    d(n, 2).into()
}
fn s(n: i32) -> J {
    d(n, 1).into()
}
fn miss() -> J {
    s(0)
}
fn v<const N: usize>(l: [J; N]) -> J {
    jo! { "darts": l }
}
fn with(mut c: J, o: J) -> J {
    c.merge(&o);
    c
}
fn xc(o: J) -> J {
    with(jo! { "start": 501, "in": "straight", "out": "double", "legsToWin": 1, "players": p(2) }, o)
}
fn cc(o: J) -> J {
    with(jo! { "mode": "cricket", "scoring": "none", "legsToWin": 1, "players": p(2) }, o)
}
fn pass() -> J {
    v([miss(), miss(), miss()])
}

#[test]
fn nine_darter() {
    let r = x01::compute(&xc(jo! {}), &[v([t(20), t(20), t(20)]), pass(), v([t(20), t(20), t(20)]), pass(), v([t(20), t(19), dbl(12)])]);
    assert!(r.finished);
    assert_eq!(r.winner, Some(0));
    assert_eq!(r.legs[0].visits.iter().filter(|v| v.s == 0).map(|v| v.used).sum::<i64>(), 9);
}
#[test]
fn bust() {
    let r = x01::compute(&xc(jo! { "start": 32 }), &[v([t(20), miss(), miss()])]);
    assert_eq!((r.remaining[0], r.visits[0].bust, r.side), (32, true, 1));
    let one = |start: i32, a: J| x01::compute(&xc(jo! { "start": start }), &[v([a])]);
    assert!(one(21, s(20)).visits[0].bust);
    assert!(one(20, s(20)).visits[0].bust);
    assert!(one(20, dbl(10)).finished);
    assert!(x01::compute(&xc(jo! { "start": 20, "out": "straight" }), &[v([s(20)])]).finished);
}
#[test]
fn double_in() {
    let r = x01::compute(&xc(jo! { "in": "double" }), &[v([t(20), dbl(10), s(20)])]);
    assert_eq!((r.remaining[0], r.opened[0]), (461, true));
}
#[test]
fn typed_scores() {
    assert!(x01::compute(&xc(jo! { "start": 100 }), &[jo! { "score": 100, "dartsUsed": 2 }]).finished);
    let r = x01::compute(&xc(jo! { "start": 100 }), &[jo! { "score": 99 }]);
    assert_eq!((r.visits[0].bust, r.remaining[0]), (true, 100));
}
#[test]
fn legs_and_sets() {
    let c = xc(jo! { "start": 40, "legsToWin": 2 });
    let r = x01::compute(&c, &[v([dbl(20)])]);
    assert_eq!((r.legs_won[0], r.side), (1, 1));
    let r = x01::compute(&c, &[v([dbl(20)]), v([miss()]), v([dbl(20)])]);
    assert_eq!((r.finished, r.winner), (true, Some(0)));
    let r = x01::compute(&xc(jo! { "start": 40, "sets": true, "setsToWin": 2, "legsToWin": 1 }), &[v([dbl(20)])]);
    assert_eq!((r.sets_won[0], r.legs_won[0], r.set), (1, 0, 2));
}
#[test]
fn round_limit_and_bulloff() {
    let c = xc(jo! { "rounds": 1 });
    let m = || v([miss()]);
    let bull = |n: i32| jo! { "bull": n };
    let r = x01::compute(&c, &[m(), m()]);
    assert_eq!((r.rounds_done(), r.bulloff.is_some()), (1, true));
    assert_eq!(x01::compute(&c, &[m(), m(), bull(25), bull(50)]).winner, Some(1));
    let r = x01::compute(&c, &[m(), m(), bull(25), bull(25)]);
    assert_eq!((r.finished, r.bulloff.unwrap().round), (false, 2));
}
#[test]
fn teams_take_turns() {
    let c = xc(jo! { "players": p(4), "teams": vec![vec![0, 2], vec![1, 3]] });
    assert_eq!(x01::compute(&c, &[v([miss()]), v([miss()])]).current, 2);
}

fn close_all() -> Vec<J> {
    vec![v([t(20), t(19), t(18)]), pass(), v([t(17), t(16), t(15)]), pass(), v([s(25), dbl(25)])]
}
#[test]
fn cricket_targets_and_marks() {
    assert_eq!(cricket::targets_of(&jo! { "mode": "cricket" }), [20, 19, 18, 17, 16, 15, 25]);
    assert_eq!(cricket::targets_of(&jo! { "mode": "tactics" }), [20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 10]);
    assert!(!cricket::targets_of(&jo! { "mode": "tactics", "no1011": true }).contains(&10));
    let r = cricket::compute(&cc(jo! {}), &close_all());
    assert_eq!((r.finished, r.winner, r.legs[0].visits.last().unwrap().used), (true, Some(0), 2));
    let r = cricket::compute(&cc(jo! {}), &[v([t(20), s(20), s(20)])]);
    assert_eq!((r.mark_of(0, 20), r.points), (3, vec![0, 0]));
}
#[test]
fn cricket_scoring() {
    let run = |o: J, a: &[J]| cricket::compute(&cc(o), a).points;
    let pen = || jo! { "scoring": "penalty" };
    assert_eq!(run(pen(), &[v([t(20), t(20)])]), [0, 60]);
    assert_eq!(run(pen(), &[v([t(20)]), v([t(20)]), v([t(20)])]), [0, 0]);
    assert_eq!(run(jo! { "scoring": "master" }, &[v([t(20), s(20), t(20)])]), [0, 60]);
    assert_eq!(run(jo! { "scoring": "penalty", "selfScore": true }, &[v([t(20), t(20)])]), [60, 0]);
    let mut a = vec![pass(), v([t(20), t(20), miss()])];
    a.extend(close_all());
    let r = cricket::compute(&cc(pen()), &a);
    assert_eq!((r.points[0], r.finished), (60, false));
}
#[test]
fn fullboard_bull_and_house() {
    let c = cc(jo! { "mode": "fullboard", "houses": true });
    let (dd, tt, h) = (cricket::BED_D, cricket::BED_T, cricket::HOUSE);
    assert_eq!(cricket::targets_of(&c), [20, 19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 25, dd, tt, h]);
    let r = cricket::compute(&c, &[v([s(25), dbl(25)])]);
    assert_eq!((r.mark_of(0, 25), r.mark_of(0, h)), (3, 0));
    let (start, dart) = (cricket::compute(&c, &[]), |n, m| nd_core::darts::d(n, m));
    let kinds = |l: Vec<nd_core::darts::Dart>| l.iter().map(|x| (x.house, x.bed == Some(true))).collect::<Vec<_>>();
    // 20 20 D20: the house, 4 x 20, or 2 x 20 and a double
    assert_eq!(kinds(start.choices(&[dart(20, 1), dart(20, 1)], dart(20, 2))), [(true, false), (false, false), (false, true)]);
    assert_eq!(kinds(start.choices(&[dart(20, 1), dart(20, 3)], dart(20, 1))), [(true, false), (false, false)]);
    assert_eq!(kinds(start.choices(&[dart(5, 1), dart(5, 1)], dart(5, 1))), [(true, false)]); // nothing else to give
    assert_eq!(kinds(start.choices(&[dart(20, 1), dart(19, 1)], dart(20, 1))), [(false, false)]);
    assert_eq!(kinds(start.choices(&[dart(0, 1), dart(0, 1)], dart(0, 1))), [(false, false)]);
    // the red bull is a double too
    assert_eq!(kinds(start.choices(&[], dart(25, 2))), [(false, false), (false, true)]);
    assert_eq!(kinds(start.choices(&[], dart(25, 1))), [(false, false)]);
    assert_eq!(kinds(start.choices(&[dart(25, 1), dart(25, 1)], dart(25, 2))), [(true, false), (false, false), (false, true)]);
    let r = cricket::compute(&c, &[v([jo! { "n": 25, "m": 2, "bed": true }, dbl(25)])]);
    assert_eq!((r.mark_of(0, 25), r.mark_of(0, dd)), (2, 1));
    let house = |n: i32, m: i32| jo! { "n": n, "m": m, "house": true };
    let r = cricket::compute(&c, &[v([t(20), t(20), house(20, 3)])]);
    assert_eq!((r.mark_of(0, h), r.mark_of(0, 20), r.mark_of(0, tt), r.legs.len()), (1, 0, 0, 0));
    let r = cricket::compute(&c, &[v([s(20), s(19), house(20, 1)])]); // not one number: no house
    assert_eq!((r.mark_of(0, h), r.mark_of(0, 20)), (0, 2));
    // a match from before keeps its rules
    let r = cricket::compute(&cc(jo! { "mode": "fullboard" }), &[v([s(25), dbl(25), s(5)])]);
    assert_eq!((r.has(0, 25), r.mark_of(0, h)), (false, 3));
}
#[test]
fn akyaka_and_limit() {
    let r = cricket::compute(&cc(jo! { "mode": "akyaka" }), &[v([t(19), t(20), s(19)])]);
    assert_eq!((r.mark_of(0, 19), r.mark_of(0, 20), r.next_target(0)), (1, 3, Some(19)));
    let r = cricket::compute(&cc(jo! { "rounds": 1 }), &[pass(), pass(), jo! { "bull": 0 }, jo! { "bull": 50 }]);
    assert_eq!((r.finished, r.winner), (true, Some(1)));
}

fn online(log: &[(i64, J)]) -> rules::Fold {
    let g = rules::clean_game(&jo! { "t": "x01", "s": 501, "o": "double", "l": 1 });
    rules::fold("x01", &rules::config_of(&g, &p(2), 0), log).unwrap()
}
fn sc(n: i32) -> J {
    jo! { "score": n }
}
fn remaining(f: &rules::Fold) -> Vec<J> {
    f.state.to_j()["remaining"].a().to_vec()
}
#[test]
fn online_turns_and_undo() {
    let r = online(&[(1, sc(60)), (0, sc(60)), (0, sc(100)), (1, v([t(20), t(20), t(20)]))]);
    assert_eq!(r.used, [false, true, false, true]);
    assert_eq!(remaining(&r), [J::from(441), J::from(321)]);
    let undo = || jo! { "undo": 1 };
    let r = online(&[(0, sc(60)), (1, undo()), (1, sc(45)), (0, undo()), (1, undo()), (1, sc(41))]);
    assert_eq!(r.used, [true, false, true, false, true, true]);
    assert_eq!(remaining(&r), [J::from(441), J::from(460)]);
}
#[test]
fn online_bad_data() {
    for a in ["null", "5", "{}", r#"{"score":179}"#, r#"{"score":181}"#, r#"{"score":"60"}"#, r#"{"score":-3}"#, r#"{"darts":[]}"#, r#"{"darts":[{"n":21,"m":1}]}"#, r#"{"darts":[{"n":25,"m":3}]}"#, r#"{"darts":"x"}"#, r#"{"tap":{"s":0,"n":20,"m":3}}"#, r#"{"bull":50}"#] {
        assert_eq!(online(&[(0, J::parse(a).unwrap())]).used, [false], "{a}");
    }
    assert_eq!(rules::clean_game(&jo! { "t": "x01", "s": 1e9, "o": "<b>", "l": 99, "players": 1 }), jo! { "t": "x01", "s": 501, "o": "double", "l": 1 });
}
#[test]
fn online_finish() {
    let pre = [(0, sc(180)), (1, sc(0)), (0, sc(180)), (1, sc(0))];
    let mut l = pre.to_vec();
    l.extend([(0, jo! { "score": 141, "dartsUsed": 1 }), (1, jo! { "undo": 1 }), (0, jo! { "undo": 1 })]);
    let r = online(&l);
    assert!(r.state.finished());
    assert_eq!(r.state.winner(), Some(0));
    assert_eq!(r.used[4..], [true, false, false]);
    assert_eq!(r.actions.last().unwrap()["dartsUsed"], J::from(3)); // 141 needs three darts
}
#[test]
fn versions() {
    for (a, b) in [("1.2.9", "1.2.8"), ("v1.2.10", "1.2.9"), ("1.2.5a", "1.2.5"), ("1.2.6", "1.2.5a"), ("2.0.0", "1.9.9"), ("0.25.0", "1.3.4"), ("v0.1.0", "1.3.3a"), ("0.1.10", "0.1.9"), ("0.10.0", "0.9.9")] {
        assert!(newer(a, b) && !newer(b, a));
    }
    assert!(!newer("1.2.8", "1.2.8") && !newer("nightly", "1.2.8"));
}
#[test]
fn json_like_javascript() {
    let text = r#"{"a":[1,2.5,-0.001,1e+21,true,null,"ş\n\"\\😀"],"b":{}}"#;
    assert_eq!(J::parse(text).unwrap().to_string(), text);
    assert_eq!(J::parse(r#""\ud83d\ude00 \ud83d""#).unwrap().s(), "😀 \u{FFFD}");
    for bad in ["", "{", "[1,]", "{\"a\"}", "nul", "\"\\x\"", "1 2"] {
        assert!(J::parse(bad).is_none(), "{bad}");
    }
}
