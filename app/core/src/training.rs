//! Training games. Their states are plain JSON objects with the same fields as in the JavaScript version. (js/engines/training.js)
use crate::darts::{checkout_route, rng, Rule, BOGEY};
use crate::x01::reached;
use crate::{jo, json::J};

fn players(config: &J) -> usize {
    config["players"].len().max(1)
}
fn pct(a: f64, b: f64) -> f64 {
    if b != 0.0 {
        (a / b) * 100.0
    } else {
        0.0
    }
}
/// 1..20 and the bull
pub fn board() -> Vec<i64> {
    (1..=20).chain([25]).collect()
}
/// Most points wins; equal points at the top = draw
fn top(l: &[i64]) -> (J, bool) {
    let best = l.iter().max();
    let tie = l.iter().filter(|x| Some(*x) == best).count() > 1;
    (if tie { J::Null } else { l.iter().position(|x| Some(x) == best).into() }, tie)
}

// ---------------- Around the Clock ----------------
pub mod atc {
    use super::*;
    pub fn targets(config: &J) -> Vec<i64> {
        (1..=20).chain(config["bull"].yes().then_some(25)).collect()
    }
    pub fn compute(config: &J, actions: &[J]) -> J {
        let (n, targets) = (players(config), targets(config));
        let (mut pos, mut darts, mut hits) = (vec![0usize; n], vec![0; n], vec![0; n]);
        let (mut cur, mut visits, mut winner) = (0, J::arr(), None);
        for a in actions {
            let p = cur;
            let mut used = vec![];
            for h in a["hits"].a() {
                used.push(h.clone());
                darts[p] += 1;
                // h: false (miss), true (hit = 1 step) or 1/2/3 steps (single / double / treble with config.skip)
                let step = if let J::Bool(b) = h { *b as usize } else { h.n().clamp(0.0, 3.0) as usize };
                if step > 0 {
                    hits[p] += 1;
                    pos[p] = targets.len().min(pos[p] + step);
                }
                if pos[p] >= targets.len() {
                    break;
                }
            }
            visits.push(jo! { "p": p, "hits": used });
            if pos[p] >= targets.len() {
                winner = Some(p);
                break;
            }
            cur = (p + 1) % n;
        }
        jo! {
            "n": n, "targets": targets, "pos": pos, "darts": darts, "hits": hits, "current": cur, "visits": visits, "finished": winner.is_some(), "winner": winner,
            "event": winner.map(|p| jo! { "type": "match", "side": p, "p": p })
        }
    }
    pub fn stats(s: &J, config: &J) -> J {
        (0..config["players"].len())
            .map(|p| {
                let (d, h, pos, total) = (s["darts"][p].n(), s["hits"][p].n(), s["pos"][p].n(), s["targets"].len());
                jo! { "darts": d, "hits": h, "hitPct": pct(h, d), "progress": pos, "total": total, "done": pos >= total as f64 }
            })
            .collect()
    }
}

// ---------------- Bob's 27 ----------------
pub mod bobs {
    use super::*;
    pub fn compute(config: &J, actions: &[J]) -> J {
        let (n, targets) = (players(config), board());
        let (mut score, mut round, mut out, mut hits) = (vec![27i64; n], vec![0usize; n], vec![false; n], vec![0; n]);
        let (mut cur, mut visits, mut winner) = (0, J::arr(), None);
        for a in actions {
            let p = cur;
            let Some(tgt) = targets.get(round[p]).copied() else { break };
            let val = if tgt == 25 { 50 } else { tgt * 2 };
            let h = a["hits"].i();
            let delta = if h > 0 { h * val } else { -val };
            score[p] += delta;
            hits[p] += h;
            visits.push(jo! { "p": p, "target": tgt, "hits": h, "delta": delta });
            round[p] += 1;
            if score[p] < 0 || (config["outAtZero"].yes() && score[p] == 0) {
                out[p] = true;
            }
            // next player who is still in
            match (1..=n).map(|k| (p + k) % n).find(|c| !out[*c] && round[*c] < targets.len()) {
                Some(next) => cur = next,
                None => {
                    let worth = |i: usize| if out[i] { -1_000_000_000 + round[i] as i64 } else { score[i] };
                    winner = Some((1..n).fold(0, |b, i| if worth(i) > worth(b) { i } else { b }));
                    break;
                }
            }
        }
        jo! {
            "n": n, "targets": targets, "score": score, "round": round, "out": out, "hits": hits, "current": cur, "visits": visits, "finished": winner.is_some(), "winner": winner,
            "event": winner.map(|p| jo! { "type": "match", "side": p, "p": p })
        }
    }
    pub fn stats(s: &J, config: &J) -> J {
        (0..config["players"].len())
            .map(|p| {
                let (r, h) = (s["round"][p].n(), s["hits"][p].n());
                jo! { "score": &s["score"][p], "out": &s["out"][p], "rounds": r, "hits": h, "darts": r * 3.0, "hitPct": pct(h, r * 3.0) }
            })
            .collect()
    }
}

// ---------------- 121 Checkout ----------------
/// Start on 121 with 9 darts (3 visits) to check out on a double. Success: next target +1. Miss: target -1 (never below the start).
pub mod c121 {
    use super::*;
    pub fn compute(config: &J, actions: &[J]) -> J {
        let start = config["start"].or_no(121).i();
        let (mut target, mut best, mut results, mut fin) = (start, 0, J::arr(), false);
        for a in actions {
            let ok = a["ok"].yes();
            results.push(jo! { "target": target, "ok": &a["ok"], "darts": if ok { a["darts"].clone() } else { 9.into() } });
            if ok {
                best = best.max(target);
                target += 1;
            } else {
                target = if config["failReset"].s() == "start" { start } else { start.max(target - 1) };
            }
            if reached(results.len() as i64, &config["rounds"]) {
                fin = true;
                break;
            }
        }
        jo! { "n": 1, "target": target, "best": best, "results": results, "current": 0, "finished": fin, "winner": 0, "event": fin.then(|| jo! { "type": "match", "side": 0 }) }
    }
    pub fn stats(s: &J) -> J {
        let all = s["results"].len() as f64;
        let ok: Vec<&J> = s["results"].a().iter().filter(|r| r["ok"].yes()).collect();
        let n = ok.len() as f64;
        let avg = if ok.is_empty() { 0.0 } else { ok.iter().map(|r| r["darts"].n()).sum::<f64>() / n };
        J::from([jo! { "attempts": all, "hits": n, "pct": pct(n, all), "best": &s["best"], "avgDarts": avg, "final": &s["target"] }])
    }
}

// ---------------- Doubles training ----------------
/// 3 darts at each double D1..D20 and Bull, count hits
pub mod doubles {
    use super::*;
    pub fn compute(config: &J, actions: &[J]) -> J {
        let (n, targets) = (players(config), board());
        let (mut round, mut hits, mut per) = (vec![0usize; n], vec![0i64; n], vec![J::obj(); n]);
        let (mut cur, mut visits, mut end) = (0, J::arr(), None);
        for a in actions {
            let p = cur;
            let Some(tgt) = targets.get(round[p]).copied() else { break };
            hits[p] += a["hits"].i();
            per[p].set(&tgt.to_string(), &a["hits"]);
            visits.push(jo! { "p": p, "target": tgt, "hits": &a["hits"] });
            round[p] += 1;
            if round.iter().all(|r| *r >= targets.len()) {
                end = Some(top(&hits));
                break;
            }
            cur = (p + 1) % n;
        }
        finish(jo! { "n": n, "targets": targets, "round": round, "hits": hits, "perTarget": per, "current": cur, "visits": visits }, end)
    }
    pub fn stats(s: &J, config: &J) -> J {
        (0..config["players"].len())
            .map(|p| {
                let (h, r) = (s["hits"][p].n(), s["round"][p].n());
                let best = s["perTarget"][p].o().iter().fold(None, |b: Option<(&str, f64)>, (k, v)| if b.is_none_or(|b| v.n() > b.1) { Some((k, v.n())) } else { b });
                let name = best.filter(|b| b.1 > 0.0).map_or("–".to_string(), |(k, _)| if k == "25" { "Bull".into() } else { format!("D{k}") });
                jo! { "score": h, "hits": h, "darts": r * 3.0, "hitPct": pct(h, r * 3.0), "rounds": r, "bestDouble": name }
            })
            .collect()
    }
}
fn finish(mut s: J, end: Option<(J, bool)>) -> J {
    s.set("finished", end.is_some());
    s.set("winner", end.as_ref().map(|e| e.0.clone()));
    if let Some((w, tie)) = end {
        s.set("tie", tie).set("event", jo! { "type": "match", "side": w });
    } else {
        s.set("event", ());
    }
    s
}

// ---------------- Shanghai ----------------
/// Round r targets number r. Single = r, double = 2r, treble = 3r. All three in one round = Shanghai (instant win).
pub mod shanghai {
    use super::*;
    pub fn compute(config: &J, actions: &[J]) -> J {
        let n = players(config);
        let rounds = config["rounds"].or_no(7).i();
        let (mut round, mut score) = (vec![0i64; n], vec![0i64; n]);
        let (mut cur, mut visits, mut end, mut sh) = (0, J::arr(), None, None);
        for a in actions {
            let p = cur;
            let tgt = round[p] + 1;
            let ms: Vec<i64> = a["darts"].a().iter().map(|d| d["m"].i()).collect();
            let pts: i64 = ms.iter().map(|m| m * tgt).sum();
            score[p] += pts;
            let is = (1..=3).all(|m| ms.contains(&m));
            visits.push(jo! { "p": p, "target": tgt, "ms": ms, "pts": pts, "shanghai": is });
            round[p] += 1;
            if is {
                sh = Some(p);
                break;
            }
            if round.iter().all(|r| *r >= rounds) {
                end = Some(top(&score));
                break;
            }
            cur = (p + 1) % n;
        }
        let s = jo! { "n": n, "rounds": rounds, "round": round, "score": score, "current": cur, "visits": visits, "shanghai": sh };
        match sh {
            Some(p) => s.with("finished", true).with("winner", p).with("event", jo! { "type": "match", "side": p }),
            None => finish(s, end),
        }
    }
    pub fn stats(s: &J, config: &J) -> J {
        (0..config["players"].len())
            .map(|p| {
                let v: Vec<&J> = s["visits"].a().iter().filter(|x| x["p"].u() == p).collect();
                let darts = v.len() as f64 * 3.0;
                let hits = v.iter().flat_map(|x| x["ms"].a()).filter(|m| m.n() > 0.0).count() as f64;
                let high = v.iter().map(|x| x["pts"].i()).max().unwrap_or(0).max(0);
                jo! { "score": &s["score"][p], "rounds": v.len(), "darts": darts, "hits": hits, "hitPct": pct(hits, darts), "shanghai": (s["shanghai"].num() == Some(p as f64)) as i32, "high": high }
            })
            .collect()
    }
}

// ---------------- Random checkout practice ----------------
pub mod checkout {
    use super::*;
    pub fn sequence(config: &J) -> Vec<i64> {
        let mut r = rng(config["seed"].n());
        let (min, max) = (config["min"].n(), config["max"].n());
        let rounds = config["rounds"].u();
        let mut out = vec![];
        for _ in 0..100_000 {
            if out.len() >= rounds {
                break;
            }
            let v = (min + (r() * (max - min + 1.0)).floor()) as i64;
            if !BOGEY.contains(&v) && checkout_route(v, 3, Rule::Double).is_some() {
                out.push(v);
            }
        }
        out
    }
    pub fn compute(config: &J, actions: &[J]) -> J {
        let seq = sequence(config);
        let (mut results, mut idx, mut fin) = (J::arr(), 0, false);
        for a in actions {
            results.push(jo! { "target": seq.get(idx).copied(), "ok": &a["ok"], "darts": a["darts"].or_no(3) });
            idx += 1;
            if idx >= seq.len() {
                fin = true;
                break;
            }
        }
        jo! { "n": 1, "seq": seq, "idx": idx, "results": results, "current": 0, "finished": fin, "winner": 0, "event": fin.then(|| jo! { "type": "match", "side": 0, "p": 0 }) }
    }
    pub fn stats(s: &J) -> J {
        let all = s["results"].len() as f64;
        let ok: Vec<f64> = s["results"].a().iter().filter(|r| r["ok"].yes()).map(|r| r["target"].n()).collect();
        J::from([jo! { "attempts": all, "hits": ok.len(), "pct": pct(ok.len() as f64, all), "best": ok.iter().fold(0.0, |a: f64, b| a.max(*b)), "points": ok.iter().sum::<f64>() }])
    }
}
