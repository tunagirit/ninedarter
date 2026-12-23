// v1.3.0 camera scoring — camera stream, frame loop and shared state. All pictures are processed on this device.
import { useState, useEffect } from '../../vendor/preact-htm.js';
import { getState, update } from '../store.js';
import { Tracker, buildMap, cameraPose, fromCorners, snapCorners, scoreCorners, findBoard, warp, project, EXT, SIZE } from './vision.js';
import { learnedH0 } from './samples.js';

export const camSupported = () => !!navigator.mediaDevices?.getUserMedia;

/** status: off | setup | init (reading the empty board) | throw | takeout (waiting until the darts are pulled) | moved | error */
let S = { status: 'off', live: false, moving: false, dartsOnBoard: 0, error: null };
const subs = new Set(), handlers = new Set();
const set = (p) => { let ch = false; for (const k in p) if (S[k] !== p[k]) ch = true; if (!ch) return; S = { ...S, ...p }; subs.forEach((f) => f(S)); };
export const camState = () => S;
export function useCam() { const [, r] = useState(0); useEffect(() => { const f = () => r((x) => x + 1); subs.add(f); return () => subs.delete(f); }, []); return S; }
/** Events: { type: 'dart', dart, picture } and { type: 'takeout' } */
export function onCam(fn) { handlers.add(fn); return () => handlers.delete(fn); }
const emit = (e) => [...handlers].forEach((f) => f(e));

let stream = null, video = null, timer = 0, session = 0, cal = null, tracker = null, paused = false, waiting = false, restarting = false;
const full = document.createElement('canvas'), crop = document.createElement('canvas');
export const camVideo = () => video;
export const calibration = () => cal;
/** The newest straightened picture (RGB) — for the live view and for adding a dart by hand. */
export let view = null;
export let viewN = 0;

// ---------- camera ----------
export async function openCamera(deviceId) {
  const my = ++session;
  closeStream();
  const base = { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 30 } };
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
  try { if (!(await openCamera(cal?.deviceId))) return; recheck(); } catch (e) { fail(e); } finally { restarting = false; }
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
function calibrate(pts, w, h, score, deviceId) {
  const H = fromCorners(pts), map = buildMap(H), b = map.box;
  const box = { x: Math.max(0, b.x), y: Math.max(0, b.y) };
  box.w = Math.max(2, Math.min(w, b.x1) - box.x); box.h = Math.max(2, Math.min(h, b.y1) - box.y);
  cal = { pts, w, h, score, deviceId, H, map, box, pose: cameraPose(H, w, h) };
}
export function startScoring(pts, w, h, deviceId) {
  const img = grab();
  calibrate(pts, w, h, img ? scoreCorners(img, pts) : 0, deviceId);
  tracker = new Tracker({ pose: cal.pose, h0: learnedH0() });
  waiting = false; paused = false; view = null;
  update((s) => { s.settings.camCal = { pts, w, h }; });
  set({ status: 'init', live: true, dartsOnBoard: 0, moving: false, error: null });
  clearTimeout(timer); loop();
}
export function stopCamera() {
  session++; clearTimeout(timer); closeStream();
  tracker = null; view = null; cal = null;
  set({ status: 'off', live: false, moving: false, dartsOnBoard: 0, error: null });
}
/** Bot's turn: keep the picture, do not count. */
export function pauseCam(v) { paused = v; }
/** The visit is entered. Darts still in the board must be pulled before the next player's darts count. */
export function visitDone() { if (tracker?.darts.length) { waiting = true; set({ status: 'takeout' }); } }
/** "The board is empty now": read the empty board again. */
export function rezero() { if (!tracker) return; tracker.reset(); waiting = false; set({ status: 'init', dartsOnBoard: 0 }); }
export const setLearned = () => { if (tracker) tracker.h0 = learnedH0(); };

function loop() {
  const t0 = performance.now();
  try { tick(); } catch (e) { console.warn('camera', e); }
  if (S.live) timer = setTimeout(loop, Math.max(25, 100 - (performance.now() - t0)));
}
function tick() {
  if (!tracker || !video?.videoWidth || document.hidden || S.status === 'error') return;
  if (video.videoWidth !== cal.w || video.videoHeight !== cal.h) { if (S.status !== 'moved') set({ status: 'moved' }); return; } // phone turned
  const b = cal.box;
  if (crop.width !== b.w || crop.height !== b.h) { crop.width = b.w; crop.height = b.h; }
  const g = crop.getContext('2d', { willReadFrequently: true });
  g.drawImage(video, b.x, b.y, b.w, b.h, 0, 0, b.w, b.h);
  view = warp(g.getImageData(0, 0, b.w, b.h), cal.map, b.x, b.y); viewN++;
  if (paused || S.status === 'moved') return;
  const evs = tracker.feed(view, performance.now());
  for (const e of evs) {
    if (e.type === 'ready') set({ status: 'throw' });
    else if (e.type === 'dart') { if (!waiting) emit(e); }
    else if (e.type === 'takeout') { waiting = false; set({ status: 'throw' }); emit(e); drift(); }
    else if (e.type === 'moved') recheck();
  }
  if (tracker) set({ moving: tracker.moving, dartsOnBoard: tracker.darts.length });
}

const shift = (a, b) => { const H1 = fromCorners(a), H2 = fromCorners(b), Hi = cal.H; let m = 0; for (const [x, y] of [[0, 0], [0, 166], [166, 0], [0, -166], [-166, 0]]) { const p = project(H1, x, y), q = project(H2, x, y), o = project(Hi, x + 10, y), z = project(Hi, x, y); m = Math.max(m, (Math.hypot(p.x - q.x, p.y - q.y) / Math.hypot(o.x - z.x, o.y - z.y)) * 10); } return m; };
/** After every takeout: follow tiny movements of the tripod so the calibration stays exact all evening. */
function drift() {
  if (cal.score < 0.6) return; // unusual board colours: the automatic fit cannot be trusted
  const img = grab(); if (!img) return;
  const r = snapCorners(img, cal.pts, [2, 1, 0.4]);
  if (r.score < cal.score * 0.6) return recheck();
  const mm = shift(cal.pts, r.pts);
  if (mm > 0.8 && mm < 15 && r.score > cal.score * 0.85) { calibrate(r.pts, cal.w, cal.h, cal.score, cal.deviceId); tracker.pose = cal.pose; tracker.reset(); set({ status: 'init' }); }
}
/** The picture changed for good. Still the same view (light switched)? Bumped a little? Otherwise ask for a new calibration. */
function recheck() {
  const img = grab();
  if (img && img.width === cal.w && img.height === cal.h && cal.score >= 0.6) {
    let r = snapCorners(img, cal.pts, [8, 4, 2, 1, 0.4]);
    if (r.score < cal.score * 0.8) { const f = findBoard(img); if (f && f.score > r.score) r = snapCorners(img, f.pts); }
    if (r.score >= cal.score * 0.7) {
      const mm = shift(cal.pts, r.pts);
      if (mm > 0.8) calibrate(r.pts, cal.w, cal.h, cal.score, cal.deviceId);
      tracker.pose = cal.pose;
      // darts may still be in the board: ask to clear it, then read it again
      if (tracker.darts.length || waiting) { set({ status: 'moved' }); return; }
      tracker.reset(); set({ status: 'init' }); return;
    }
  }
  set({ status: 'moved' });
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
export function toJpeg(rgb) {
  return new Promise((res) => { const c = document.createElement('canvas'); c.width = c.height = SIZE; paint(rgb, c); c.toBlob(res, 'image/jpeg', 0.78); });
}
export const shareOn = () => getState().settings.camShare === true;
