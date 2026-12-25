//! Learning. Every confirmed or corrected dart teaches this device how far the tip really was from the detected one.
//! The straightened board pictures of some darts are also sent to the server of a signed-in player, so that everybody's
//! detection improves (the intro and the settings say so; the player can delete them). A friend's phone used as the camera
//! never sends its pictures. (js/cam/samples.js)
use super::engine::{to_jpeg, to_jpeg_pair};
use crate::cloud::{self, bucket, db, rpc, Fail, Res};
use crate::js;
use nd_core::{env, jo, json::J, state};
use nd_vision::{CamDart, Pic, Pose, P};
use std::cell::Cell;
use wasm_bindgen::prelude::*;

const PRIOR_N: f64 = 12.0;
const KEEP: usize = 60;
/// Pictures the server keeps per player
pub const MAX_PICTURES: u32 = 300;

/// Length (mm) of the metal point the camera does not see: shared starting value + what was learned on this device
pub fn learned_h0() -> f64 {
    let base = state::setting("camPrior")["h0"].n().clamp(-10.0, 10.0);
    let own = state::setting("camLearn3");
    let sum: f64 = own.a().iter().map(J::n).sum();
    ((base * PRIOR_N + sum) / (PRIOR_N + own.len() as f64)).clamp(-12.0, 12.0)
}
/// What h0 would have made this dart exact; None when the dart cannot tell (straight-on view, wild correction).
fn residual(d: &CamDart, h0: f64, tip: P) -> Option<f64> {
    if d.guess || d.k <= 0.25 {
        return None;
    }
    let (dx, dy) = (d.x - tip.0, d.y - tip.1);
    let (along, side) = (dx * d.dir.0 + dy * d.dir.1, (dx * d.dir.1 - dy * d.dir.0).abs());
    let h = h0 + along / d.k;
    (side < 9.0 && h.abs() < 35.0).then_some(h)
}
/// One dart of a finished visit
#[derive(Clone, Default)]
pub struct Lesson {
    pub n: i32,
    pub m: i32,
    /// what the camera saw
    pub det: Option<CamDart>,
    /// the exact point tapped by the player
    pub tip: Option<P>,
    pub fixed: bool,
    pub h0: f64,
    pub picture: Option<Pic>,
    pub before: Option<Pic>,
}
fn r1(v: f64) -> f64 {
    (v * 10.0 + 0.5).floor() / 10.0
}
fn r2(v: f64) -> f64 {
    (v * 100.0 + 0.5).floor() / 100.0
}
/// may: pictures may be sent. train: while training the board every dart is sent, together with the picture before it.
pub async fn learn(darts: Vec<Lesson>, pose: Option<Pose>, may: bool, train: bool) {
    let mut rows = vec![];
    for d in &darts {
        let h = match (&d.det, d.tip) {
            (None, None) => continue,
            (Some(q), tip) => if d.fixed { tip } else { Some((q.x, q.y)) }.and_then(|t| residual(q, d.h0, t)),
            _ => None,
        };
        if let Some(h) = h {
            state::update(|s| {
                let l = s.at("settings").at("camLearn3").list();
                l.push(r1(h.clamp(-20.0, 20.0)).into());
                let cut = l.len().saturating_sub(KEEP);
                l.drain(..cut);
            });
        }
        if !may {
            continue;
        }
        let id = js::uuid();
        let kind = if !train { "" } else if d.before.is_some() { " pair" } else { " train" };
        let guess = d.det.as_ref().map(|q| {
            jo! { "x": r1(q.x), "y": r1(q.y), "n": q.seg.n, "m": q.seg.m, "k": r1(q.k * 10.0) / 10.0, "dx": r2(q.dir.0), "dy": r2(q.dir.1), "h0": r1(d.h0), "guess": q.guess }
        });
        let row = jo! {
            "id": &id, "corrected": d.fixed, "n": d.n, "m": d.m, "h": h.map(r1), "app": format!("{}{kind}", crate::VERSION), "tip_x": d.tip.map(|t| r1(t.0)), "tip_y": d.tip.map(|t| r1(t.1)),
            "guess": guess, "pose": pose.map(|p| jo! { "x": p.x.round(), "y": p.y.round(), "h": p.h.round() })
        };
        // pictures: every corrected dart, and one in six of the correct ones
        let blob = match (&d.picture, &d.before) {
            (None, _) => JsValue::NULL,
            (Some(p), Some(b)) if train => to_jpeg_pair(b, p).await,
            (Some(p), _) if train || d.fixed || env::random() < 1.0 / 6.0 => to_jpeg(p, 0.78).await,
            _ => JsValue::NULL,
        };
        rows.push(js::object(&[("id", id.into()), ("row", js::from_j(&row)), ("blob", blob)]));
    }
    if rows.is_empty() {
        return;
    }
    let _ = queue(rows).await;
    if train {
        flush().await;
    } else {
        crate::ui::spawn(flush());
    }
}

// ---------- waiting pictures (IndexedDB: survives a closed app and works offline) ----------
/// Waits until one of the events of a request arrives.
async fn answer(o: &JsValue, good: &str, bad: &[&str]) -> Result<(), JsValue> {
    let p = js_sys::Promise::new(&mut |ok, no| {
        js::set(o, good, ok);
        bad.iter().for_each(|b| js::set(o, b, no.clone()));
    });
    wasm_bindgen_futures::JsFuture::from(p).await.map(drop)
}
async fn store(mode: &str, f: impl FnOnce(&JsValue) -> Result<JsValue, JsValue>) -> Result<JsValue, JsValue> {
    let r = js::call(&js::get(&js::global(), "indexedDB"), "open", &["ninedarter-cam".into(), 1.into()])?;
    let q = r.clone();
    js::set(&r, "onupgradeneeded", Closure::once_into_js(move || drop(js::call(&js::get(&q, "result"), "createObjectStore", &["q".into(), js::from_j(&jo! { "keyPath": "id" })]))));
    answer(&r, "onsuccess", &["onerror"]).await?;
    let d = js::get(&r, "result");
    let t = js::call(&d, "transaction", &["q".into(), mode.into()])?;
    let q = f(&js::call(&t, "objectStore", &["q".into()])?)?;
    let done = answer(&t, "oncomplete", &["onerror", "onabort"]).await;
    let _ = js::call(&d, "close", &[]);
    done.map(|()| js::get(&q, "result"))
}
async fn queue(rows: Vec<JsValue>) -> Result<(), JsValue> {
    if store("readonly", |o| js::call(o, "count", &[])).await?.as_f64().unwrap_or(0.0) > 150.0 {
        return Ok(()); // offline for long: keep what we have
    }
    store("readwrite", |o| {
        for r in &rows {
            js::call(o, "put", &[r.clone()])?;
        }
        Ok(JsValue::NULL)
    })
    .await
    .map(drop)
}
/// Send what is waiting.
pub async fn flush() {
    thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) });
    if cloud::uid().is_none() || !js::online() || BUSY.replace(true) {
        return;
    }
    let _ = send().await;
    BUSY.set(false);
}
async fn send() -> Res<()> {
    let me = cloud::uid().ok_or("not-signed-in")?;
    let items = js_sys::Array::from(&store("readonly", |o| js::call(o, "getAll", &[])).await?);
    if items.length() == 0 || cloud::session_user().await?.as_ref() != Some(&me) {
        return Ok(()); // the session ran out: refused darts would be lost, keep them
    }
    for it in items.iter().take(40) {
        if cloud::uid().as_ref() != Some(&me) {
            break;
        }
        let (id, blob) = (js::get(&it, "id").as_string().unwrap_or_default(), js::get(&it, "blob"));
        let mut row = js::to_j(&js::get(&it, "row")).with("owner", &me).with("image", ());
        let has = |e: &Fail, w: &str| e.message.to_lowercase().contains(w);
        if blob.is_truthy() {
            let path = format!("{me}/{id}.jpg");
            let up = bucket("cam-samples").await?.c("upload", &[path.as_str().into(), blob, js::from_j(&jo! { "contentType": "image/jpeg", "upsert": false })]).raw().await;
            match up {
                Err(e) if !has(&e, "exist") => {
                    if has(&e, "fetch") || has(&e, "network") {
                        break;
                    }
                }
                _ => drop(row.set("image", path)),
            }
        }
        // 23505 = already stored, 42501 / 23514 = refused for good (quota, bad value); anything else (offline, server not ready): later
        if let Err(e) = db("cam_samples").await?.c("insert", &[js::from_j(&row)]).run().await {
            if !["23505", "42501", "23514"].contains(&e.code.as_str()) {
                break;
            }
            if e.code != "23505" && row["image"].yes() {
                let l = js::from_j(&[row["image"].clone()].into());
                cloud::quietly(async move { bucket("cam-samples").await?.c("remove", &[l]).raw().await });
            }
        }
        store("readwrite", |o| js::call(o, "delete", &[id.into()])).await?;
    }
    Ok(())
}
/// How many of my pictures are on the server; None when it cannot be known now
pub async fn sent_pictures() -> Option<u32> {
    if cloud::uid().is_none() || !js::online() {
        return None;
    }
    let q = db("cam_samples").await.ok()?.c("select", &["id".into(), js::from_j(&jo! { "count": "exact", "head": true })]);
    let r = q.c("not", &["image".into(), "is".into(), JsValue::NULL]).raw().await.ok()?;
    js::get(&r, "count").as_f64().map(|n| n as u32)
}
/// The starting value learned from everybody's corrections (the server only gives it out once enough players took part)
pub async fn load_prior() {
    let p = state::setting("camPrior");
    if p.yes() && js::now() - p["at"].n() < 864e5 {
        return;
    }
    if let Ok(d) = rpc("cam_tuning", J::Null).await {
        let v = jo! { "h0": d["h0"].n().clamp(-10.0, 10.0), "darts": d["darts"].n(), "at": js::now() };
        state::update(|s| {
            s.at("settings").set("camPrior", v);
        });
    }
}
/// Remove everything I sent (called from the settings and before the account is deleted).
pub async fn delete_samples() -> Res<()> {
    let _ = store("readwrite", |o| js::call(o, "clear", &[])).await;
    let Some(me) = cloud::uid() else { return Ok(()) };
    for _ in 0..20 {
        let l = bucket("cam-samples").await?.c("list", &[me.as_str().into(), js::from_j(&jo! { "limit": 100 })]).run().await?;
        if l.is_empty() {
            break;
        }
        let l: J = l.a().iter().map(|o| J::from(format!("{me}/{}", o["name"].s()))).collect();
        bucket("cam-samples").await?.c("remove", &[js::from_j(&l)]).raw().await?;
    }
    db("cam_samples").await?.c("delete", &[]).eq("owner", &me).run().await.map(drop)
}
