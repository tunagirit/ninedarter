//! One JSON question per line in, one JSON answer per line out. tests/compare.mjs asks the JavaScript version the same.
use nd_core::{bot, cricket, darts, darts::Rule, env, game, i18n, jo, json::J, numbers, rules, state, teams, x01};
use std::io::{BufRead, Write};

thread_local!(static SEEDED: std::cell::RefCell<Option<Box<dyn FnMut() -> f64>>> = const { std::cell::RefCell::new(None) });
fn answer(q: &J) -> J {
    let rule = |k: &str| Rule::of(&q[k], Rule::Double);
    match q["f"].s() {
        "game" => {
            let (t, c, a) = (q["type"].s(), &q["config"], q["actions"].a());
            // every state on the way, not only the last one
            let step = q["steps"].yes();
            let states: J = (if step { 0 } else { a.len() }..=a.len()).filter_map(|n| game::compute(t, c, &a[..n])).map(|s| s.to_j()).collect();
            let last = game::compute(t, c, a);
            jo! { "states": states, "stats": last.map(|s| s.stats(t, c)) }
        }
        "side" => {
            let s = x01::compute(&q["config"], q["actions"].a());
            (0..s.n).map(|i| J::from([s.side_avg(i), s.side_darts(i) as f64, s.side_match_avg(i), s.rounds_done() as f64])).collect()
        }
        "aim" => {
            let s = cricket::compute(&q["config"], q["actions"].a());
            let p = s.preview(&darts::Dart::list(&q["partial"]));
            jo! { "preview": J::from(&p), "key": cricket::target_name(bot::cricket_key(&p, s.side)) }
        }
        // a whole match between bots, with the same chance on both sides
        "bots" => {
            SEEDED.with_borrow_mut(|r| *r = Some(Box::new(darts::rng(q["seed"].n()))));
            env::plug(|| SEEDED.with_borrow_mut(|r| r.as_mut().map_or(0.5, |r| r())), || 0.0);
            let (t, c, mut actions) = (q["type"].s(), &q["config"], vec![]);
            for _ in 0..q["max"].u() {
                match game::compute(t, c, &actions).and_then(|s| s.bot(c)) {
                    Some(a) => actions.push(a),
                    None => break,
                }
            }
            J::from(actions)
        }
        "x01target" => J::from(bot::x01_target(q["rem"].i(), q["left"].u(), darts::Rules { inn: rule("in"), out: rule("out") }, q["opened"].yes())),
        "route" => jo! { "route": darts::checkout_route(q["rem"].i(), q["left"].u(), rule("out")), "min": darts::min_checkout_darts(q["rem"].i(), rule("out")), "one": darts::is_one_dart_finish(q["rem"].i(), rule("out")) },
        "segment" => darts::segment_at(q["x"].n(), q["y"].n()).into(),
        "rng" => {
            let mut r = darts::rng(q["seed"].n());
            (0..20).map(|_| J::from(r())).collect()
        }
        "fold" => {
            let log: Vec<(i64, J)> = q["log"].a().iter().map(|e| (e["b"].i(), e["a"].clone())).collect();
            match rules::fold(q["type"].s(), &q["config"], &log) {
                Some(r) => jo! { "actions": r.actions, "by": r.by, "state": r.state.to_j(), "used": r.used },
                None => J::Null,
            }
        }
        "clean" => jo! { "game": rules::clean_game(&q["v"]), "darts": rules::clean_darts(&q["v"]) },
        "remote" => nd_core::remote::clean_match(&q["d"], q["id"].s(), q["server"].s()).unwrap_or(J::Null),
        "photo" => nd_core::remote::safe_photo(&q["u"], q["server"].s()).map_or(J::Null, J::from),
        "config" => rules::config_of(&q["g"], &q["players"], q["first"].i()),
        "newer" => numbers::newer(q["a"].s(), q["b"].s()).into(),
        "load" => {
            let s = state::load(Some(q["raw"].s()), false);
            let people: J = s["friends"].a().iter().map(state::friend_player).collect();
            jo! { "me": state::me_player(&s), "friends": people, "text": s.to_string(), "state": s }
        }
        "sum" => {
            let a = numbers::aggregate_x01(&q["matches"], q["pid"].s());
            jo! {
                "n": a.n, "wins": a.wins, "multi": a.multi, "points": a.points, "darts": a.darts, "t180": a.t180, "t140": a.t140, "t100": a.t100, "t60": a.t60, "dbl": a.dbl, "co": a.co,
                "hiCo": a.hi_co, "best": a.best, "high": a.high, "series": a.series, "avg": a.avg, "f9": a.f9, "coPct": a.co_pct,
                "won": q["matches"].a().iter().map(|m| J::from(teams::is_winner(m, q["pid"].s()))).collect::<J>(), "names": q["matches"].a().iter().map(|m| J::from(teams::winner_names(m))).collect::<J>()
            }
        }
        "text" => {
            i18n::set_lang(q["lang"].s());
            q["keys"].a().iter().map(|k| J::from(i18n::t(k.s()))).collect()
        }
        "num" => J::from([numbers::fmt1(q["x"].n()), numbers::fmt_pct(q["x"].n()), numbers::fixed(q["x"].n(), 1), numbers::fixed(q["x"].n(), 0), nd_core::json::num_str(q["x"].n())]),
        "echo" => q["v"].text().into(),
        f => panic!("unknown question {f}"),
    }
}
fn main() {
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for line in std::io::stdin().lock().lines() {
        let q = J::parse(&line.expect("a line")).expect("JSON");
        writeln!(out, "{}", answer(&q)).expect("stdout");
    }
}
