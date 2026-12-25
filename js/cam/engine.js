// v1.2.3 camera scoring — camera stream, frame loop and shared state. All pictures are processed on this device.
import { useState, useEffect } from '../../vendor/preact-htm.js';
import { getState, update } from '../store.js';
import { ready, findBend, Tracker, buildMap, cameraPose, fromCorners, snapCorners, scoreCorners, findBoard, validCorners, warp, project, EXT, SIZE } from './vision.js';
import { learnedH0 } from './samples.js';

export const camSupported = () => !!navigator.mediaDevices?.getUserMedia;

/** status: off | setup | init (reading the empty board) | throw | takeout (waiting until the darts are pulled) | moved | error; another device as camera: also lost | away */
let S = { status: 'off', live: false, moving: false, dartsOnBoard: 0, error: null, remote: false };
const subs = new Set(), handlers = new Set();
const set = (p) => { let ch = false; for (const k in p) if (S[k] !== p[k]) ch = true; if (!ch) return; S = { ...S, ...p }; subs.forEach((f) => f(S)); };
export const camState = () => S;
export function useCam() { const [, r] = useState(0); useEffect(() => { const f = () => r((x) => x + 1); subs.add(f); return () => subs.delete(f); }, []); return S; }
/** Events: { type: 'dart', dart, picture } and { type: 'takeout' } */
export function onCam(fn) { handlers.add(fn); return () => handlers.delete(fn); }
export const listening = () => handlers.size > 0;
export const emit = (e) => [...handlers].forEach((f) => f(e));

let stream = null, video = null, timer = 0, session = 0, cal = null, tracker = null, paused = false, waiting = false, restarting = false, check = false, retryAt = 0, lost = null, oddSince = 0;
const full = document.createElement('canvas'), crop = document.createElement('canvas');
export const camVideo = () => video;
export const calibration = () => (R ? null : cal);
/** The newest straightened picture (RGB) — for the live view and for adding a dart by hand. */
export let view = null;
export let viewN = 0;

// ---------- v1.2.3: the camera is another device (cam/remote.js); the game keeps using the same functions ----------
let R = null;
export const remote = () => R;
export function setRemote(r) { if (r && S.live && !R) stopCamera(); R = r; view = null; if (!r) set({ status: 'off', live: false, moving: false, dartsOnBoard: 0, error: null, remote: false }); }
export const remoteState = (p) => { if (R) set(p); };
export function setView(rgb) { view = rgb; viewN++; }

// ---------- camera ----------
let asks = 0;
/** v1.2.7: the camera is being opened right now; the running stream (the opponent of an online match can watch it). */
export const opening = () => asks > 0;
export const camStream = () => stream;
export async function openCamera(deviceId) {
  asks++; dispatchEvent(new Event('nd-cam-opening'));
  try { return await openStream(deviceId); } finally { asks--; }
}
async function openStream(deviceId) {
  const my = ++session;
  closeStream();
  await ready();
  if (my !== session) return null;
  const base = { width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 30 } };
  const s = await navigator.mediaDevices.getUserMedia({ audio: false, video: { ...base, ...(deviceId ? { deviceId: { exact: deviceId } } : { facingMode: { ideal: 'environment' } }) } });
  if (my !== session) { s.getTracks().forEach((t) => t.stop()); return null; } // closed or switched while the permission dialog was open
  stream = s;
  if (!video) {
    video = document.createElement('video');
    video.muted = true; video.playsInline = true; video.setAttribute('playsinline', ''); video.setAttribute('aria-hidden', 'true');
    video.className = 'cam-src';
  }
  document.body.appendChild(video); // iOS only keeps decoding a video that is part of the page
  video.srcObject = s;
  await video.play().catch(() => {});
  for (let i = 0; i < 60 && !video.videoWidth; i++) await new Promise((r) => setTimeout(r, 50));
  if (my !== session) return null;
  const track = s.getVideoTracks()[0];
  track.addEventListener('ended', () => { if (stream === s) revive(); });
  if (!S.live) set({ status: 'setup', error: null });
  const caps = track.getCapabilities?.() || {};
  let cams = [];
  try { cams = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'videoinput'); } catch {}
  return { id: track.getSettings?.().deviceId || deviceId || '', cams, torch: !!caps.torch, zoom: caps.zoom && caps.zoom.max > caps.zoom.min ? { min: caps.zoom.min, max: Math.min(caps.zoom.max, 5), step: caps.zoom.step || 0.1, value: track.getSettings().zoom || 1 } : null };
}
export const camOption = (o) => stream?.getVideoTracks()[0]?.applyConstraints({ advanced: [o] }).catch(() => {});
function closeStream() { const s = stream; stream = null; s?.getTracks().forEach((t) => t.stop()); if (video) { video.srcObject = null; video.remove(); } }

/** The phone was locked or another app took the camera: open it again and check that it still sees the board. */
async function revive() {
  if (!S.live || restarting) return;
  restarting = true;
  try { if (!(await openCamera(cal?.deviceId))) return; lost = null; retryAt = 0; oddSince = performance.now(); set({ status: 'moved', error: null }); } catch (e) { fail(e); } finally { restarting = false; }
}
document.addEventListener('visibilitychange', () => {
  if (document.hidden || !S.live) return;
  const t = stream?.getVideoTracks()[0];
  if (!t || t.readyState === 'ended') revive(); else video?.play().catch(() => {});
});
const fail = (e) => set({ status: 'error', error: errorKey(e) });
export const errorKey = (e) => (e?.name === 'NotAllowedError' || e?.name === 'SecurityError' ? 'cam.errDenied' : e?.name === 'NotFoundError' || e?.name === 'OverconstrainedError' ? 'cam.errNone' : e?.name === 'NotReadableError' ? 'cam.errBusy' : 'cam.errOther');

/** One complete camera frame as ImageData. */
export function grab() {
  if (!video?.videoWidth) return null;
  if (full.width !== video.videoWidth || full.height !== video.videoHeight) { full.width = video.videoWidth; full.height = video.videoHeight; }
  const g = full.getContext('2d', { willReadFrequently: true });
  g.drawImage(video, 0, 0);
  return g.getImageData(0, 0, full.width, full.height);
}

// ---------- scoring ----------
function calibrate(pts, w, h, score, deviceId, img) {
  const H = fromCorners(pts), bend = img ? findBend(warp(img, buildMap(H))) : null, map = buildMap(H, bend), b = map.box;
  const box = { x: Math.max(0, b.x), y: Math.max(0, b.y) };
  box.w = Math.max(2, Math.min(w, b.x1) - box.x); box.h = Math.max(2, Math.min(h, b.y1) - box.y);
  cal = { pts, w, h, score, deviceId, H, map, box, pose: cameraPose(H, w, h) };
}
export function startScoring(pts, w, h, deviceId) {
  const img = grab();
  calibrate(pts, w, h, img ? scoreCorners(img, pts) : 0, deviceId, img);
  tracker = new Tracker({ pose: cal.pose, h0: learnedH0() });
  waiting = false; paused = false; view = null; check = false; lost = null; oddSince = 0;
  update((s) => { s.settings.camCal = { pts, w, h }; });
  set({ status: 'init', live: true, dartsOnBoard: 0, moving: false, error: null });
  clearTimeout(timer); loop();
}
export function stopCamera() {
  if (R) return R.stop();
  session++; clearTimeout(timer); closeStream();
  tracker = null; view = null; cal = null;
  set({ status: 'off', live: false, moving: false, dartsOnBoard: 0, error: null });
}
/** Bot's turn: keep the picture, do not count. */
export function pauseCam(v) { if (R) return R.pause(v); paused = v; }
/** The visit is entered. Darts still in the board must be pulled before the next player's darts count. */
export function visitDone() { if (R) return R.visit(); if (tracker?.darts.length) { waiting = true; set({ status: 'takeout' }); } }
/** "The board is empty now": read the empty board again. */
export function rezero() { if (R) return R.rezero(); if (!tracker) return; tracker.reset(); waiting = false; lost = null; set({ status: 'init', dartsOnBoard: 0 }); }
/** The straightened empty board, for training pictures. */
export const emptyBoard = () => tracker?.blank?.rgb || null;
export const setLearned = (v) => { if (R) return R.learned(); if (tracker) tracker.h0 = typeof v === 'number' ? v : learnedH0(); };

function loop() {
  const t0 = performance.now();
  try { tick(); } catch (e) { console.warn('camera', e); }
  if (S.live) timer = setTimeout(loop, Math.max(25, (tracker?.moving ? 50 : 100) - (performance.now() - t0)));
}
function tick() {
  if (!tracker || !video?.videoWidth || document.hidden || S.status === 'error') return;
  if (video.videoWidth !== cal.w || video.videoHeight !== cal.h) { set({ status: 'moved' }); return retry(); } // phone turned
  const b = cal.box;
  if (crop.width !== b.w || crop.height !== b.h) { crop.width = b.w; crop.height = b.h; }
  const g = crop.getContext('2d', { willReadFrequently: true });
  g.drawImage(video, b.x, b.y, b.w, b.h, 0, 0, b.w, b.h);
  view = warp(g.getImageData(0, 0, b.w, b.h), cal.map, b.x, b.y); viewN++;
  if (S.status === 'moved') return retry();
  if (paused) return;
  const evs = tracker.feed(view, performance.now());
  for (const e of evs) {
    if (e.type === 'ready') set({ status: 'throw' });
    else if (e.type === 'dart') { if (!waiting) emit(e); }
    else if (e.type === 'bounce' || e.type === 'better') { if (!waiting) emit(e); }
    else if (e.type === 'fell' && !waiting) emit(e);
    else if (e.type === 'takeout' || (e.type === 'fell' && !tracker.darts.length)) { waiting = false; check = true; set({ status: 'throw' }); emit({ type: 'takeout' }); }
    else if (e.type === 'odd') check = true;
    else if (e.type === 'moved') { set({ status: 'moved' }); lost = null; retryAt = 0; oddSince = performance.now(); return; }
  }
  // measuring again takes a moment: only while nothing happens in front of the board
  if (check && tracker?.calm) { check = false; drift(); }
  if (tracker) set({ moving: tracker.moving, dartsOnBoard: tracker.darts.length });
}

const shift = (a, b) => { const H1 = fromCorners(a), H2 = fromCorners(b); let m = 0; for (const [x, y] of [[0, 0], [0, 166], [166, 0], [0, -166], [-166, 0]]) { const p = project(H1, x, y), q = project(H2, x, y), o = project(H1, x + 10, y); m = Math.max(m, (Math.hypot(p.x - q.x, p.y - q.y) / Math.hypot(o.x - p.x, o.y - p.y)) * 10); } return m; };
/** How far (mm on the board) two fits are apart. */
export const fitShift = shift;
const straight = () => { const b = cal.box, c = crop.getContext('2d', { willReadFrequently: true }); crop.width = b.w; crop.height = b.h; c.drawImage(video, b.x, b.y, b.w, b.h, 0, 0, b.w, b.h); return warp(c.getImageData(0, 0, b.w, b.h), cal.map, b.x, b.y); };

/** Now and then: follow tiny movements of the tripod so the calibration stays exact all evening. Nobody notices it. */
function drift() {
  if (cal.score < 0.6) return; // unusual board colours: the automatic fit cannot be trusted
  const img = grab(); if (!img) return;
  const r = snapCorners(img, cal.pts, [3, 1.5, 0.6, 0.3]), mm = shift(cal.pts, r.pts);
  if (mm > 0.8 && mm < 25 && r.score > cal.score * 0.85) { calibrate(r.pts, cal.w, cal.h, cal.score, cal.deviceId, img); view = straight(); tracker.follow(view, cal.pose); }
}
/**
 * The camera was bumped, turned or knocked over: look for the board again until the picture is steady, then go on by itself.
 * The straightened board looks the same from the new place, so the stored empty board and the darts in it stay known.
 */
function retry() {
  const now = performance.now(); if (now < retryAt) return;
  retryAt = now + 350;
  const img = grab(); if (!img) return;
  let r = null;
  if (img.width === cal.w && img.height === cal.h) { r = snapCorners(img, lost || cal.pts, [6, 3, 1.5, 0.6, 0.3]); if (r.score < cal.score * 0.8) r = null; }
  if (!r) { const f = findBoard(img); if (f && f.score > 0.5 && validCorners(f.pts, img.width, img.height)) r = snapCorners(img, f.pts); }
  if (!r || r.score < Math.min(0.5, cal.score * 0.7)) { lost = null; return; }
  const steady = lost && shift(lost, r.pts) < 1.2; lost = r.pts;
  if (!steady) return;
  calibrate(r.pts, img.width, img.height, r.score, cal.deviceId, img); view = straight(); resume(tracker.rebase(view, cal.pose));
}
function resume(what) {
  if (what === 'unknown') {
    // other light for good and no darts known: take the board as it is. With darts in it the player empties it first.
    if (S.status === 'moved' && !tracker.darts.length && performance.now() - oddSince > 6000) { tracker.reset(); waiting = false; set({ status: 'init' }); return; }
    if (S.status !== 'moved') { oddSince = performance.now(); lost = null; set({ status: 'moved' }); }
    return;
  }
  lost = null;
  if (what === 'pulled') { waiting = false; set({ status: 'throw' }); emit({ type: 'takeout' }); return; }
  if (what === 'empty') waiting = false;
  if (!tracker.blank) return set({ status: 'init' });
  set({ status: waiting ? 'takeout' : 'throw' });
}

// ---------- drawing ----------
const buf = document.createElement('canvas'); buf.width = buf.height = SIZE;
/** Straightened RGB picture -> canvas (whole picture, scaled). */
export function paint(rgb, canvas, { x = 0, y = 0, span = EXT } = {}) {
  const g = buf.getContext('2d'), im = g.createImageData(SIZE, SIZE), d = im.data;
  for (let i = 0, o = 0; o < rgb.length; i += 4, o += 3) { d[i] = rgb[o]; d[i + 1] = rgb[o + 1]; d[i + 2] = rgb[o + 2]; d[i + 3] = 255; }
  g.putImageData(im, 0, 0);
  const c = canvas.getContext('2d');
  c.fillStyle = '#111'; c.fillRect(0, 0, canvas.width, canvas.height);
  c.drawImage(buf, x - span + EXT, EXT - y - span, span * 2, span * 2, 0, 0, canvas.width, canvas.height);
}
export function toJpeg(rgb, q = 0.78) {
  return new Promise((res) => { const c = document.createElement('canvas'); c.width = c.height = SIZE; paint(rgb, c); c.toBlob(res, 'image/jpeg', q); });
}

/** Training picture: the board before the dart (left) and with the dart (right), so the difference can be learned from. */
export function toJpegPair(before, after, q = 0.85) {
  return new Promise((res) => {
    const c = document.createElement('canvas'), one = document.createElement('canvas'); c.width = SIZE * 2; c.height = one.width = one.height = SIZE;
    [before, after].forEach((p, i) => { paint(p, one); c.getContext('2d').drawImage(one, i * SIZE, 0); });
    // the server takes at most 256 KB
    const make = (k) => c.toBlob((b) => (b && b.size > 250000 && k > 0.4 ? make(k - 0.12) : res(b)), 'image/jpeg', k); make(q);
  });
}
