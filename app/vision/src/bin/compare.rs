//! Used by tests/compare-cam.mjs: plays recorded pictures to the tracker and prints what it says.
use nd_core::{jo, json::J};
use nd_vision::*;
use std::rc::Rc;

fn r(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
fn dart(d: &CamDart) -> J {
    jo! { "id": d.id, "x": r(d.x), "y": r(d.y), "k": r(d.k), "seg": d.seg.label(), "sure": d.sure, "guess": d.guess, "alts": J::from(d.alts.iter().map(|a| J::from(a.label())).collect::<Vec<_>>()) }
}
fn event(e: &Event) -> J {
    match e {
        Event::Ready => jo! { "type": "ready" },
        Event::Dart { dart: d, .. } => jo! { "type": "dart", "dart": dart(d) },
        Event::Better { dart: d, .. } => jo! { "type": "better", "dart": dart(d) },
        Event::Takeout => jo! { "type": "takeout" },
        Event::Fell(id) => jo! { "type": "fell", "id": *id },
        Event::Bounce(_) => jo! { "type": "bounce" },
        Event::Odd => jo! { "type": "odd" },
        Event::Moved => jo! { "type": "moved" },
    }
}
fn main() {
    let dir = std::env::args().nth(1).expect("folder");
    let read = |f: &str| std::fs::read(format!("{dir}/{f}")).expect("file");
    let script = String::from_utf8(read("script.jsonl")).expect("text");
    let mut pics: Vec<Pic> = vec![];
    let mut tr = Tracker::new(None, 0.0);
    let pose = |p: &J| Pose { x: p["x"].n(), y: p["y"].n(), h: p["h"].n(), angle: 0.0 };
    for line in script.lines() {
        let c = J::parse(line).expect("json");
        let pic = |c: &J| pics[c["pic"].u()].clone();
        let out = match c["do"].s() {
            "pics" => {
                pics = read(c["file"].s()).chunks(N * 3).map(|c| Rc::new(c.to_vec())).collect();
                continue;
            }
            "new" => {
                tr = Tracker::new(Some(pose(&c["pose"])), 0.0);
                continue;
            }
            "feed" => J::from(tr.feed(&pic(&c), c["now"].n()).iter().map(event).collect::<Vec<_>>()),
            "rebase" => J::from(format!("{:?}", tr.rebase(&pic(&c), pose(&c["pose"]))).to_lowercase().as_str()),
            "photo" => {
                let data = read(c["file"].s());
                let img = Image { data: &data, w: c["w"].u(), h: c["h"].u() };
                match find_board(&img) {
                    None => J::Null,
                    Some(f) => {
                        let s = snap_corners(&img, &f.pts, &STEPS);
                        let h = from_corners(&s.pts).expect("matrix");
                        let flat = warp(&img, &build_map(&h, None), 0.0, 0.0);
                        let bend = find_bend(&flat);
                        let m = build_map(&h, bend.as_ref());
                        let w = warp(&img, &m, 0.0, 0.0);
                        let sum = w.iter().zip(1u64..).fold(0u64, |a, (v, i)| (a + u64::from(*v) * (i % 1009)) % 1_000_000_007);
                        let p = camera_pose(&h, img.w, img.h);
                        let turned = rotate_corners(&s.pts, 3.0);
                        let flat: Vec<J> = s.pts.iter().chain(&turned).flat_map(|p| [J::from(r(p.0)), J::from(r(p.1))]).collect();
                        jo! { "pts": J::from(flat), "score": r(s.score), "valid": valid_corners(&s.pts, img.w, img.h), "bend": bend.is_some(), "sum": sum as f64, "box": J::from(m.bounds.map(J::from).to_vec()), "pose": J::from(vec![J::from(r(p.x)), J::from(r(p.y)), J::from(r(p.h)), J::from(r(p.angle))]) }
                    }
                }
            }
            q => panic!("{q}"),
        };
        println!("{out}");
    }
}
