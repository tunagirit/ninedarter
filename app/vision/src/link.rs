//! Another device as the camera: the reliable line between two devices, no network here. (js/cam/link.js)
//! Realtime messages can get lost. Every message is therefore numbered and sent again until the other side confirms it:
//! a dart is never lost and never counted twice, even when the connection drops for a moment or one side reloads.
use crate::{judge, CamDart};
use nd_core::{jo, json::J};

const RESEND: f64 = 1200.0;
const BEAT: f64 = 4000.0;
const LOST: f64 = 11000.0;
const MAX: usize = 170_000; // characters per packet

pub struct Pipe {
    role: &'static str,
    id: String,
    n: i64,
    pub q: Vec<(i64, J)>,
    peer: Option<String>,
    last: i64,
    seen: f64,
    sent: f64,
}
/// What a packet brought
#[derive(Default)]
pub struct Got {
    /// the other side (re)started
    pub peer: bool,
    pub beat: Option<J>,
    pub messages: Vec<J>,
    /// it wants to be confirmed: send a packet now
    pub reply: bool,
}
impl Pipe {
    /// role: "s" (screen) or "c" (camera)
    pub fn new(role: &'static str, id: String) -> Pipe {
        Pipe { role, id, n: 0, q: vec![], peer: None, last: 0, seen: 0.0, sent: -1e9 }
    }
    pub fn lost(&self, now: f64) -> bool {
        self.peer.is_none() || now - self.seen > LOST
    }
    /// Send a packet afterwards.
    pub fn push(&mut self, m: J) {
        self.n += 1;
        self.q.push((self.n, m));
    }
    pub fn packet(&mut self, now: f64, beat: J) -> J {
        let (mut q, mut size) = (J::arr(), 0);
        for (n, m) in &self.q {
            size += m.to_string().encode_utf16().count();
            if !q.is_empty() && size > MAX {
                break;
            }
            q.push(J::from(vec![J::from(*n), m.clone()]));
        }
        self.sent = now;
        let peer = self.peer.as_deref().map_or(J::Null, J::from);
        jo! { "r": self.role, "e": self.id.as_str(), "a": J::from(vec![peer, J::from(self.last)]), "q": q, "b": beat }
    }
    pub fn receive(&mut self, p: &J, now: f64) -> Option<Got> {
        if !p.is_obj() || p["r"].s() == self.role || !p["e"].is_str() || !p["q"].is_arr() || !p["a"].is_arr() {
            return None;
        }
        self.seen = now;
        let mut g = Got { peer: self.peer.as_deref() != Some(p["e"].s()), beat: Some(p["b"].clone()), ..Got::default() };
        if g.peer {
            self.peer = Some(p["e"].s().into());
            self.last = 0;
        }
        if let (true, Some(done)) = (p["a"][0].s() == self.id, p["a"][1].num()) {
            self.q.retain(|x| x.0 as f64 > done);
        }
        for it in p["q"].a() {
            if let Some(n) = it[0].int().filter(|n| *n > self.last) {
                self.last = n;
                g.messages.push(it[1].or_no(J::obj()));
            }
        }
        g.reply = !p["q"].is_empty() || g.peer;
        Some(g)
    }
    /// Asked about twice a second: is it time for a packet?
    pub fn due(&self, now: f64) -> bool {
        let d = now - self.sent;
        d > BEAT || (!self.q.is_empty() && d > RESEND)
    }
}

// ---------- what goes over the line ----------
fn num(v: &J, a: f64, b: f64) -> Option<f64> {
    v.num().filter(|v| *v >= a && *v <= b)
}
fn r2(v: f64) -> f64 {
    (v * 100.0 + 0.5).floor() / 100.0
}
pub fn pack_dart(d: &CamDart) -> J {
    jo! { "x": r2(d.x), "y": r2(d.y), "k": r2(d.k), "dx": r2(d.dir.0), "dy": r2(d.dir.1), "g": d.guess, "s": d.sure, "i": d.id }
}
/// The other device is not trusted: the bed is worked out again from the point, anything odd is dropped.
pub fn unpack_dart(p: &J) -> Option<CamDart> {
    let (x, y) = (num(&p["x"], -400.0, 400.0)?, num(&p["y"], -400.0, 400.0)?);
    let j = judge(x, y, false);
    let dir = |k: &str| num(&p[k], -1.01, 1.01).unwrap_or(0.0);
    Some(CamDart { x, y, k: num(&p["k"], 0.0, 20.0).unwrap_or(0.0), dir: (dir("dx"), dir("dy")), guess: p["g"].yes(), sure: p["s"].yes(), id: num(&p["i"], 0.0, 1e9).unwrap_or(0.0) as i64, seg: j.seg, alts: j.alts, ..CamDart::default() })
}
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    pub status: String,
    pub error: Option<String>,
    pub moving: bool,
    pub darts: i64,
}
pub fn clean_state(b: &J) -> Option<Beat> {
    let st = b["st"].s();
    ["setup", "init", "throw", "takeout", "moved", "error", "away"].contains(&st).then(|| Beat {
        status: st.into(),
        error: Some(b["er"].s()).filter(|e| ["cam.errDenied", "cam.errNone", "cam.errBusy", "cam.errOther", "cam.errNoApi"].contains(e)).map(String::from),
        moving: b["mv"].yes(),
        darts: num(&b["d"], 0.0, 9.0).unwrap_or(0.0) as i64,
    })
}
pub fn clean_pic(s: &J) -> Option<&str> {
    let s = s.s();
    let body = s.strip_prefix("data:image/jpeg;base64,")?;
    (s.len() < MAX && !body.is_empty() && body.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))).then_some(s)
}
