// v1.2.3 another device as the camera — pairing two devices and driving the camera engine from the other side.
// The camera phone finds the darts itself; only the darts, its state and small pictures of the board are sent, never video.
import { useState, useEffect } from '../../vendor/preact-htm.js';
import { getState, subscribe } from '../store.js';
import { sb, cloudEnabled } from '../cloud.js';
import * as cam from './engine.js';
import { SIZE } from './vision.js';
import { learnedH0 } from './samples.js';
import { Pipe, packDart, unpackDart, cleanState, cleanPic } from './link.js';

// ---------- this device ----------
const DEV_KEY = 'ninedarter:device', LINK_KEY = 'nd-cam-link';
let devId = null;
export function deviceId() {
  if (devId) return devId;
  try { devId = localStorage.getItem(DEV_KEY); } catch {}
  if (!devId || devId.length < 8) { devId = crypto.randomUUID(); try { localStorage.setItem(DEV_KEY, devId); } catch {} }
  return devId;
}
export function deviceName() {
  const u = navigator.userAgent;
  if (/iphone/i.test(u)) return 'iPhone';
  if (/ipad/i.test(u) || (/macintosh/i.test(u) && navigator.maxTouchPoints > 1)) return 'iPad';
  if (/android/i.test(u)) return /mobile/i.test(u) ? 'Android' : 'Android tablet';
  return /windows/i.test(u) ? 'Windows' : /macintosh/i.test(u) ? 'Mac' : 'PC';
}
const remember = (v) => { try { v ? sessionStorage.setItem(LINK_KEY, JSON.stringify(v)) : sessionStorage.removeItem(LINK_KEY); } catch {} };
const recall = () => { try { return JSON.parse(sessionStorage.getItem(LINK_KEY)); } catch { return null; } };

// ---------- shared state ----------
/** L: null | { id, role: 'screen' | 'camera', peerId, own, lost }  waiting: the camera page is open; incoming: requests for me */
let L = null, waiting = false, incoming = [];
const subs = new Set(), tell = () => subs.forEach((f) => f());
export const link = () => L;
export const requests = () => incoming;
export function useLink() { const [, r] = useState(0); useEffect(() => { const f = () => r((x) => x + 1); subs.add(f); return () => subs.delete(f); }, []); return L; }

// ---------- requests ----------
const rpc = async (fn, args) => { const { data, error } = await (await sb()).rpc(fn, args); if (error) throw error; return data; };
const row = async (id) => { const { data, error } = await (await sb()).from('cam_links').select('*').eq('id', id).maybeSingle(); if (error) throw error; return data; };

let asking = null; // { id, own, peerId, done }
/** Ask my other device (who = my id) or a friend. Resolves to 'accepted' | 'declined' | 'ended' | 'timeout'. */
export async function ask(who, cancelled = () => false) {
  const own = who === getState().account.uid;
  const id = await rpc('cam_ask', { who, dev: deviceId(), dev_name: deviceName() });
  if (cancelled()) { rpc('cam_end', { link: id }).catch(() => {}); return 'cancel'; }
  return new Promise((res) => {
    const t0 = Date.now();
    const poll = setInterval(async () => {
      if (Date.now() - t0 > 175000) return finish('timeout');
      try { const r = await row(id); if (r) answered(r); } catch {}
    }, 4000);
    const finish = (v) => { if (asking?.id !== id) return; asking = null; clearInterval(poll); if (v === 'timeout' || v === 'cancel') rpc('cam_end', { link: id }).catch(() => {}); res(v); };
    asking = { id, own, peerId: who, done: finish };
  });
}
export const cancelAsk = () => asking?.done('cancel');
function answered(r) {
  if (!asking || r.id !== asking.id || r.status === 'pending') return;
  const { own, peerId, done } = asking;
  if (r.status === 'accepted') connect({ id: r.id, role: 'screen', peerId, own });
  done(r.status);
}

const dismissed = new Set();
function gotRequest(r) {
  const me = getState().account?.uid;
  if (!r || r.camera !== me || dismissed.has(r.id) || (r.screen === me && r.screen_dev === deviceId())) return;
  const own = r.screen === me;
  if (!own && !getState().friends.some((f) => f.id === r.screen)) return;
  if (incoming.some((x) => x.id === r.id)) return;
  if (own && waiting && !L) return void accept({ id: r.id, own, peerId: r.screen, name: r.screen_name }).catch(() => {});
  incoming = [...incoming, { id: r.id, own, peerId: r.screen, name: String(r.screen_name || '') }]; tell();
}
const drop = (id) => { if (incoming.some((x) => x.id === id)) { incoming = incoming.filter((x) => x.id !== id); tell(); } };
/** Returns false when the request is gone (cancelled, too old, or another device was faster). */
export async function accept(q) {
  dismissed.add(q.id);
  let ok; try { ok = await rpc('cam_answer', { link: q.id, ok: true, dev: deviceId(), dev_name: deviceName() }); } catch (e) { dismissed.delete(q.id); throw e; }
  drop(q.id);
  if (ok) connect({ id: q.id, role: 'camera', peerId: q.peerId, own: q.own });
  return !!ok;
}
export function decline(q) {
  dismissed.add(q.id); drop(q.id);
  if (!q.own) rpc('cam_answer', { link: q.id, ok: false, dev: deviceId(), dev_name: deviceName() }).catch(() => {}); // my own other devices may still accept
}
export function setWaiting(v) { waiting = v; if (v) check(); }

async function check() {
  if (!getState().account || document.hidden) return;
  try {
    const list = (await rpc('cam_pending')) || [], ids = new Set(list.map((r) => r.id));
    incoming.filter((x) => !ids.has(x.id)).forEach((x) => drop(x.id));
    list.forEach(gotRequest);
  } catch {}
}
function changed(r) {
  if (!r?.id) return;
  if (r.status === 'pending') return gotRequest(r);
  drop(r.id); answered(r);
  if (r.status === 'ended' && L?.id === r.id) close(false);
}

let inbox = null, inboxFor = null;
async function auth(c) { const { data } = await c.auth.getSession(); if (data?.session) c.realtime.setAuth(data.session.access_token); }
async function openInbox() {
  const uid = getState().account?.uid || null;
  if (uid === inboxFor) return;
  inboxFor = uid;
  if (inbox) { (await sb()).removeChannel(inbox).catch(() => {}); inbox = null; }
  if (!uid) { incoming = []; dismissed.clear(); cancelAsk(); if (L) close(false); remember(null); return tell(); }
  const c = await sb(); await auth(c);
  if (inboxFor !== uid) return;
  const on = (col) => ({ event: '*', schema: 'public', table: 'cam_links', filter: `${col}=eq.${uid}` });
  inbox = c.channel('cam-links').on('postgres_changes', on('camera'), (p) => changed(p.new)).on('postgres_changes', on('screen'), (p) => changed(p.new)).subscribe();
  check(); restore();
}
/** Called once at start: listens for camera requests while signed in. */
export function initRemote() {
  if (!cloudEnabled()) return;
  const go = () => openInbox().catch(() => { inboxFor = null; });
  subscribe(go); go();
  let n = 0;
  setInterval(() => { if (++n % (waiting ? 1 : 6) === 0) check(); }, 5000); // in case the live connection is down
  document.addEventListener('visibilitychange', () => { if (!document.hidden) { check(); L?.pipe?.flush(); } });
}
/** After a reload: go on with the same camera. */
async function restore() {
  const s = recall(); if (!s?.id || L) return;
  try { const r = await row(s.id); if (r?.status === 'accepted' && !L) connect(s); else if (!L) remember(null); } catch {}
}

// ---------- the line ----------
function connect({ id, role, peerId, own }) {
  if (L) close(true);
  if (role === 'screen' && cam.camState().live) cam.stopCamera();
  const me = L = { id, role, peerId, own, lost: true, pipe: null, stop: () => {} };
  remember({ id, role, peerId, own });
  let ch = null, ready = false, retry = 0, dead = false;
  const send = (payload, event = 'm') => { if (ready) ch.send({ type: 'broadcast', event, payload }).catch(() => {}); };
  const side = role === 'screen' ? screenSide(me) : cameraSide(me);
  me.pipe = new Pipe({ role: role === 'screen' ? 's' : 'c', send, ...side });
  me.view = (v) => send({ r: 'c', v }, 'v');
  const join = async () => {
    if (dead) return;
    try {
      const c = await sb(); await auth(c);
      if (dead) return;
      const mine = ch = c.channel('cam:' + id, { config: { private: true, broadcast: { self: false } } });
      mine.on('broadcast', { event: 'm' }, (p) => { if (ch === mine) me.pipe.receive(p.payload); })
        .on('broadcast', { event: 'v' }, (p) => { if (ch === mine && p.payload?.r === 'c' && side.onView) side.onView(p.payload.v); })
        .subscribe((s) => {
          if (ch !== mine || dead) return;
          if (s === 'SUBSCRIBED') { ready = true; me.pipe.flush(); return; }
          ready = false;
          clearTimeout(retry); retry = setTimeout(async () => { // refused or dropped: a fresh channel, unless the link was ended
            const old = ch; ch = null; c.removeChannel(old).catch(() => {});
            try { const r = await row(id); if (r?.status !== 'accepted') return close(false); } catch {}
            join();
          }, 2500);
        });
    } catch { clearTimeout(retry); retry = setTimeout(join, 4000); }
  };
  const timer = setInterval(() => { me.pipe.tick(); if (me.lost !== me.pipe.lost) { me.lost = me.pipe.lost; side.onLost(me.lost); tell(); } side.every?.(); }, 500);
  me.stop = () => { dead = true; clearInterval(timer); clearTimeout(retry); ready = false; const old = ch; ch = null; if (old) sb().then((c) => c.removeChannel(old)).catch(() => {}); side.stop?.(); };
  side.start?.(); tell(); join();
}
/** End the link; `say` also tells the other device and the server. */
export function close(say = true) {
  const me = L; if (!me) return;
  L = null; remember(null);
  if (say) { me.pipe.push({ t: 'bye' }); rpc('cam_end', { link: me.id }).catch(() => {}); setTimeout(me.stop, 300); } else me.stop();
  if (me.role === 'screen') cam.setRemote(null); else if (cam.camState().status !== 'off') cam.stopCamera();
  tell();
  dispatchEvent(new CustomEvent('nd-cam-closed', { detail: { role: me.role, say } }));
}

// ---------- screen: the game runs here ----------
let inGame = false;
function screenSide(me) {
  let st = null, last = null, chain = Promise.resolve(), parkedAt = Date.now(), skip = false, visit = 0; // visit: darts seen before the last entered visit are not counted again after a lost connection
  const show = () => {
    if (L !== me) return;
    // the game only switches to camera entry once the camera has found the board; after that short breaks are just a status
    if (st && st.status !== 'setup' && st.status !== 'away') me.started = true;
    cam.remoteState({ ...(st || { error: null, moving: false, dartsOnBoard: 0 }), status: me.lost ? 'lost' : st?.status || 'setup', live: inGame && !!me.started, remote: true });
  };
  const queue = (fn) => { chain = chain.then(fn).catch((e) => console.warn('camera link', e)); };
  const push = (m) => me.pipe.push(m);
  const ready = async () => { for (let i = 0; i < 100 && L === me && !cam.listening(); i++) await new Promise((r) => setTimeout(r, 50)); }; // after a reload the game screen needs a moment
  const pause = () => push({ t: 'pause', v: skip || !inGame, n: visit });
  me.enter = (v) => { inGame = v; parkedAt = Date.now(); pause(); show(); };
  return {
    start() {
      cam.setRemote({
        stop: () => close(true), visit: () => push({ t: 'visit', n: ++visit }), pause: (v) => { skip = v; pause(); }, rezero: () => push({ t: 'rezero' }),
        learned: () => push({ t: 'h0', v: learnedH0() }), recal: () => push({ t: 'recal' }), share: me.own,
      });
      show();
    },
    onPeer() { push({ t: 'h0', v: learnedH0() }); pause(); },
    onBeat(b) { const s = cleanState(b); if (s) { st = s; show(); } },
    onLost: show,
    onMessage(m) {
      if (m.t === 'bye') return setTimeout(() => L === me && close(false), 0);
      if (['dart', 'better', 'takeout', 'bounce', 'fell'].includes(m.t) && !(m.n >= visit)) return;
      if (m.t === 'dart') queue(async () => {
        const dart = unpackDart(m.d); if (!dart) return;
        const picture = (await decode(cleanPic(m.p))) || last || new Uint8ClampedArray(SIZE * SIZE * 3);
        last = picture; cam.setView(picture); await ready(); cam.emit({ type: 'dart', dart, picture, h0: Number.isFinite(m.h) ? Math.max(-12, Math.min(12, m.h)) : undefined });
      });
      if (m.t === 'better') queue(async () => { const dart = unpackDart(m.d); if (!dart) return; await ready(); cam.emit({ type: 'better', id: dart.id, dart }); });
      if (m.t === 'bounce') queue(async () => { await ready(); cam.emit({ type: 'bounce', picture: last || undefined }); });
      if (m.t === 'fell' && Number.isInteger(m.i)) queue(async () => { await ready(); cam.emit({ type: 'fell', id: m.i }); });
      if (m.t === 'takeout') queue(async () => { await ready(); cam.emit({ type: 'takeout' }); });
    },
    onView(v) { queue(async () => { const p = await decode(cleanPic(v)); if (p) { last = p; cam.setView(p); } }); },
    every() { if (!inGame && Date.now() - parkedAt > 600000) close(true); }, // nobody plays any more: let the camera phone rest
  };
}
/** The game screen is open (true) or was left (false). The camera stays paired between matches. */
export function gameOpen(v) { if (L?.role === 'screen') L.enter(v); else inGame = v; }

async function decode(url) {
  if (!url) return null;
  try {
    const im = await new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = rej; i.src = url; });
    const c = document.createElement('canvas'); c.width = c.height = SIZE;
    const g = c.getContext('2d', { willReadFrequently: true }); g.drawImage(im, 0, 0, SIZE, SIZE);
    const d = g.getImageData(0, 0, SIZE, SIZE).data, o = new Uint8ClampedArray(SIZE * SIZE * 3);
    for (let i = 0, j = 0; j < o.length; i += 4, j += 3) { o[j] = d[i]; o[j + 1] = d[i + 1]; o[j + 2] = d[i + 2]; }
    return o;
  } catch { return null; }
}

// ---------- camera: this phone watches the board ----------
const VIEW_EVERY = 5000;
function cameraSide(me) {
  let off = () => {}, h0 = null, paused = false, chain = Promise.resolve(), viewAt = 0, shown = -1, key = '', visit = 0, open = []; // open: darts of the visit that is not entered yet
  const state = () => { const s = cam.camState(); return { st: document.hidden ? 'away' : s.live ? s.status : s.status === 'error' ? 'error' : 'setup', er: s.error || undefined, mv: s.moving ? 1 : 0, d: s.dartsOnBoard }; };
  const queue = (fn) => { chain = chain.then(fn).catch((e) => console.warn('camera link', e)); };
  const apply = () => { if (h0 != null) cam.setLearned(h0); cam.pauseCam(paused); };
  return {
    beat: state,
    start() {
      off = cam.onCam((e) => {
        if (e.type === 'dart') { const h = h0 ?? learnedH0(), n = visit; queue(async () => { const p = await jpeg(e.picture, 0.6); viewAt = Date.now(); const m = { t: 'dart', d: packDart(e.dart), h, n, p }; if (n === visit) open.push(m); me.pipe.push(m); }); }
        if (e.type === 'better') { const n = visit; queue(() => { const m = { t: 'better', d: packDart(e.dart), n }; if (n === visit) open.push(m); me.pipe.push(m); }); }
        if (e.type === 'bounce' || e.type === 'fell') { const n = visit; queue(() => { const m = e.type === 'fell' ? { t: 'fell', i: e.id, n } : { t: 'bounce', n }; if (n === visit) open.push(m); me.pipe.push(m); }); }
        if (e.type === 'takeout') { const n = visit; queue(() => { viewAt = 0; open = []; me.pipe.push({ t: 'takeout', n }); }); }
      });
    },
    stop() { off(); },
    onLost() {},
    onPeer() { const l = open; me.pipe.q = me.pipe.q.filter(([, m]) => !l.includes(m)); l.forEach((m) => me.pipe.push(m)); }, // the screen was reloaded: it needs the darts of this visit again
    onMessage(m) {
      if (m.t === 'bye') return setTimeout(() => L === me && close(false), 0);
      if (Number.isInteger(m.n)) { if (m.t === 'visit') open = []; else open.forEach((o) => { o.n = m.n; }); visit = m.n; }
      if (m.t === 'visit') cam.visitDone();
      if (m.t === 'pause') { paused = m.v === true; apply(); }
      if (m.t === 'h0' && Number.isFinite(m.v)) { h0 = Math.max(-12, Math.min(12, m.v)); apply(); }
      if (m.t === 'rezero') cam.rezero();
      if (m.t === 'recal') dispatchEvent(new Event('nd-cam-recal'));
    },
    every() {
      const k = JSON.stringify(state());
      if (k !== key) { if (key.split('"')[3] === 'setup') apply(); key = k; me.pipe.flush(); } // a new calibration starts with the screen's settings
      if (me.lost || paused || !cam.view || document.hidden || shown === cam.viewN || Date.now() - viewAt < VIEW_EVERY) return;
      viewAt = Date.now(); shown = cam.viewN; const v = cam.view;
      jpeg(v, 0.45).then((p) => L === me && me.view(p)).catch(() => {});
    },
  };
}
async function jpeg(rgb, q) {
  const b = await cam.toJpeg(rgb, q);
  return new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = rej; r.readAsDataURL(b); });
}
