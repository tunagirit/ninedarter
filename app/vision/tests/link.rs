//! The same cases as tests/link.test.js
use nd_core::{jo, json::J};
use nd_vision::{link::*, CamDart};

struct World {
    seed: u32,
    t: f64,
    loss: f64,
    air: Vec<(f64, usize, String)>,
    ends: Vec<Pipe>,
    got: [Vec<i64>; 2],
    peers: [u32; 2],
}
impl World {
    fn new(seed: u32, loss: f64) -> World {
        World { seed, t: 0.0, loss, air: vec![], ends: vec![Pipe::new("s", "s1".into()), Pipe::new("c", "c1".into())], got: [vec![], vec![]], peers: [0, 0] }
    }
    fn rnd(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(self.seed) / 4294967296.0
    }
    fn send(&mut self, who: usize) {
        let p = self.ends[who].packet(self.t, J::Null).to_string();
        for _ in 0..if self.rnd() < 0.1 { 2 } else { 1 } {
            if self.rnd() >= self.loss {
                let at = self.t + self.rnd() * 900.0;
                self.air.push((at, 1 - who, p.clone()));
            }
        }
    }
    fn push(&mut self, who: usize, i: i64) {
        self.ends[who].push(jo! { "i": i });
        self.send(who);
    }
    fn step(&mut self) {
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.air).into_iter().partition(|a| a.0 <= self.t);
        self.air = rest;
        for (_, to, s) in due {
            if let Some(g) = self.ends[to].receive(&J::parse(&s).unwrap(), self.t) {
                self.peers[to] += u32::from(g.peer);
                self.got[to].extend(g.messages.iter().map(|m| m["i"].i()));
                if g.reply {
                    self.send(to);
                }
            }
        }
        if self.t % 500.0 == 0.0 {
            for who in 0..2 {
                if self.ends[who].due(self.t) {
                    self.send(who);
                }
            }
        }
        self.t += 50.0;
    }
    fn run(&mut self, ms: f64) {
        let end = self.t + ms;
        while self.t < end {
            self.step();
        }
    }
}
fn upto(n: i64) -> Vec<i64> {
    (0..n).collect()
}

#[test]
fn every_dart_once_and_in_order_when_40_percent_is_lost() {
    for seed in 1..=25 {
        let (mut w, mut i, mut j) = (World::new(seed, 0.4), 0, 0);
        while w.t < 20000.0 {
            if w.t % 700.0 == 0.0 {
                w.push(1, i);
                i += 1;
            }
            if w.t % 1900.0 == 0.0 {
                w.push(0, j);
                j += 1;
            }
            w.step();
        }
        w.loss = 0.0;
        w.run(6000.0);
        assert_eq!((&w.got[0], &w.got[1], w.ends[1].q.len()), (&upto(i), &upto(j), 0));
    }
}
#[test]
fn waits_while_the_line_is_down() {
    let mut w = World::new(3, 0.0);
    w.push(1, 0);
    w.run(3000.0);
    assert!(!w.ends[0].lost(w.t));
    w.loss = 1.0;
    w.push(1, 1);
    w.run(15000.0);
    assert!(w.ends[0].lost(w.t));
    assert_eq!(w.got[0], [0]);
    w.loss = 0.0;
    w.run(5000.0);
    assert!(!w.ends[0].lost(w.t));
    assert_eq!(w.got[0], [0, 1]);
}
#[test]
fn old_darts_do_not_count_again_after_a_reload() {
    let mut w = World::new(5, 0.0);
    w.push(1, 0);
    w.push(1, 1);
    w.run(3000.0);
    w.peers = [0, 0];
    w.ends[0] = Pipe::new("s", "s2".into());
    w.run(6000.0);
    w.push(1, 2);
    w.run(3000.0);
    assert_eq!((&w.got[0][..], w.peers[1]), (&[0, 1, 2][..], 1));
}
#[test]
fn broken_data_from_the_other_device_is_refused() {
    let mut p = Pipe::new("s", "me".into());
    for x in ["null", "5", "{}", r#"{"r":"c","e":1,"q":[],"a":[]}"#, r#"{"r":"s","e":"x","q":[[1,{}]],"a":[]}"#, r#"{"r":"c","e":"x","q":[null,3,["1",{}],[0.5,{}]],"a":[null,0]}"#] {
        assert!(p.receive(&J::parse(x).unwrap(), 0.0).is_none_or(|g| g.messages.is_empty()), "{x}");
    }
    for x in [jo! { "x": "a", "y": 1 }, jo! { "x": 1e9, "y": 1 }, J::Null] {
        assert!(unpack_dart(&x).is_none());
    }
    let d = unpack_dart(&pack_dart(&CamDart { x: 0.0, y: 103.0, k: 0.5, dir: (0.0, 1.0), sure: true, id: 4, ..CamDart::default() })).unwrap();
    assert_eq!((d.id, d.seg.n, d.seg.m, d.sure), (4, 20, 3, true));
    assert!(clean_state(&jo! { "st": "<b>" }).is_none());
    assert_eq!(clean_state(&jo! { "st": "error", "er": "x" }).unwrap().error, None);
    for (s, ok) in [("https://evil.example/a.jpg", false), ("data:image/svg+xml;base64,AAAA", false), ("data:image/jpeg;base64,AAAA", true)] {
        assert_eq!(clean_pic(&J::from(s)).is_some(), ok);
    }
}
