// v1.2.7 online play — show the opponent my board while I throw. Pictures only, never sound, nothing is stored.
// The video goes straight from device to device (WebRTC). Where a network does not allow that, a small picture every few
// seconds goes over the private channel of the match instead. Nothing is sent before the other player wants to watch.
import * as cam from '../cam/engine.js';
import { online } from './sync.js';

const ICE = [{ urls: ['stun:stun.l.google.com:19302', 'stun:stun.cloudflare.com:3478'] }];
const PIC_EVERY = 3000, DIRECT = 9000; // ms: small pictures; time for the direct way before they are used
/** mine: my camera is shown to the opponent; error; theirs: the opponent shows a camera; watch: I look at it; stream / pic: what to draw */
let S = { mine: false, error: null, theirs: false, watch: false, stream: null, pic: null, seen: false };
const subs = new Set(); const set = (p) => { S = { ...S, ...p }; subs.forEach((f) => f(S)); };
export const videoState = () => S;
export const onVideo = (f) => { subs.add(f); return () => subs.delete(f); };

let L = null, sess = '', peer = null, pc = null, sender = null, out = null, own = null, kind = '', timer = 0, since = 0, picAt = 0, making = false, picking = false, waitIce = [], wants = false, startedAt = 0;
const cast = (m) => L?.cast('v', { ...m, s: sess });
const hello = (re = false) => cast({ k: 'hi', cam: S.mine, watch: S.watch, re });

/** Attach to the running match (called by the game screen; safe to call often). */
export function attach(camMatch) {
  const l = online().line; if (!l || l === L) return;
  detach(); L = l; sess = Math.random().toString(36).slice(2, 10); set({ mine: false, error: null, theirs: false, watch: !!camMatch, stream: null, pic: null, seen: false });
  l.signal = (m) => { if (L !== l) return; if (m.end) return detach(); if (m.up) return hello(true); heard(m).catch((e) => console.warn('video', e)); };
  if (l.ready()) hello(true);
  timer = setInterval(tick, 1000);
}
export function detach() {
  clearInterval(timer); hangUp(); stopOwn(); if (L) L.signal = () => {}; L = null; peer = null; wants = false; out = null; kind = '';
  set({ mine: false, error: null, theirs: false, watch: false, stream: null, pic: null, seen: false });
}
export function setWatch(v) { set({ watch: v, ...(v ? {} : { stream: null, pic: null }) }); hello(); links(); }
export async function shareOn() { set({ mine: true, error: null, watch: S.watch || S.theirs }); startedAt = Date.now(); await pick(); if (S.mine) { hello(); links(); } }
export function shareOff() { set({ mine: false }); stopOwn(); out = null; kind = ''; sender?.replaceTrack(null).catch(() => {}); hello(); links(); }

// ---------- which picture is sent ----------
// The scoring camera of this phone, or the board pictures of another device used as camera, or simply the camera.
let paper = null;
function stopOwn() { own?.getTracks().forEach((t) => t.stop()); own = null; if (paper) { clearInterval(paper.id); paper.track.stop(); paper = null; } }
addEventListener('nd-cam-opening', () => { if (kind === 'own') { stopOwn(); kind = ''; } }); // a phone gives its camera to one user at a time
async function pick() {
  if (picking || !S.mine || cam.opening()) return; picking = true;
  try {
    const st = cam.remote() ? null : cam.camStream(), want = st ? 'score' : cam.remote() && cam.view ? 'far' : 'own', src = st?.getVideoTracks()[0];
    if (kind === want && out && out.readyState === 'live' && (want !== 'score' || paper?.src === src)) return;
    stopOwn(); let track;
    if (want === 'score') { track = src.clone(); paper = { id: 0, track, src }; }
    else if (want === 'far') {
      const c = document.createElement('canvas'); c.width = c.height = 480; cam.paint(cam.view, c, { span: 215 });
      const s = c.captureStream(5); track = s.getVideoTracks()[0]; paper = { track, src: null, id: setInterval(() => cam.view && cam.paint(cam.view, c, { span: 215 }), 500) };
    } else {
      own = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: { ideal: 'environment' }, width: { ideal: 960 }, height: { ideal: 720 }, frameRate: { ideal: 15 } } });
      if (!S.mine || cam.opening()) return stopOwn(); track = own.getVideoTracks()[0];
    }
    kind = want; out = track; if (sender && wants) { await sender.replaceTrack(track).catch(() => {}); tune(); }
    if (S.error) set({ error: null }); set({});
  } catch (e) { stopOwn(); out = null; kind = ''; set({ mine: false, error: cam.errorKey(e) }); hello(); } finally { picking = false; }
}
/** My own picture, for the small preview. */
export const mineStream = () => (out ? new MediaStream([out]) : null);

// ---------- the direct line ----------
const need = () => !!L && !!peer && ((S.mine && wants) || (S.theirs && S.watch));
function links() {
  if (!need()) return hangUp();
  if (pc || typeof RTCPeerConnection === 'undefined') return;
  since = Date.now();
  const my = pc = new RTCPeerConnection({ iceServers: ICE });
  if (L.me === 0) { sender = my.addTransceiver('video', { direction: 'sendrecv' }).sender; if (out && wants) sender.replaceTrack(out).catch(() => {}); tune(); }
  my.onicecandidate = (e) => { if (pc === my && e.candidate) cast({ k: 'ice', c: e.candidate.toJSON(), to: peer }); };
  my.ontrack = (e) => { if (pc === my) { my.their = e.streams[0] || new MediaStream([e.track]); show(); } };
  my.onconnectionstatechange = () => { if (pc !== my) return; if (my.connectionState === 'failed') { hangUp(); if (L?.me === 0) setTimeout(links, 1500); } else show(); };
  // the host always makes the offer, so the two sides never talk at the same time
  if (L.me === 0) offer(my); else cast({ k: 'go', to: peer });
}
/** About 0.7 Mbit/s and 15 pictures a second are enough to see where a dart lands. */
function tune() { try { const p = sender.getParameters(); if (!p.encodings?.length) p.encodings = [{}]; Object.assign(p.encodings[0], { maxBitrate: 700000, maxFramerate: 15, scaleResolutionDownBy: kind === 'score' ? 2 : 1 }); sender.setParameters(p).catch(() => {}); } catch {} }
async function offer(my) { if (making || pc !== my) return; making = true; try { await my.setLocalDescription(await my.createOffer()); if (pc === my) cast({ k: 'sdp', d: { type: 'offer', sdp: my.localDescription.sdp }, to: peer }); } finally { making = false; } }
function hangUp() { const p = pc; pc = null; sender = null; waitIce = []; if (p) { p.onicecandidate = p.ontrack = p.onconnectionstatechange = null; p.close(); } if (S.stream) set({ stream: null }); }
function show() { const on = pc?.connectionState === 'connected' && S.theirs && S.watch ? pc.their : null; if (on !== S.stream) set({ stream: on || null, ...(on ? { pic: null } : {}) }); }

async function heard(m) {
  if (typeof m.s !== 'string' || m.s.length > 12) return;
  if (m.k === 'hi') {
    if (peer !== m.s) { hangUp(); peer = m.s; } // the other device was opened again
    wants = !!m.watch; const cameOn = !S.theirs && !!m.cam;
    set({ theirs: !!m.cam, seen: true, ...(m.cam ? {} : { stream: null, pic: null }) });
    if (cameOn && S.mine && !S.watch) set({ watch: true });
    if (m.re) hello();
    if (S.mine && sender) sender.replaceTrack(wants ? out : null).catch(() => {});
    links(); show(); return;
  }
  if (m.s !== peer || (m.to && m.to !== sess)) return;
  if (m.k === 'pic' && S.theirs && S.watch && typeof m.p === 'string' && m.p.length < 60000 && /^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/.test(m.p)) { if (!S.stream) set({ pic: m.p }); return; }
  if (!need()) return;
  if (m.k === 'go' && L.me === 0) { if (!pc) return links(); if (pc.signalingState === 'have-local-offer') cast({ k: 'sdp', d: { type: 'offer', sdp: pc.localDescription.sdp }, to: peer }); return; }
  if (m.k === 'sdp' && typeof m.d?.sdp === 'string' && m.d.sdp.length < 20000) {
    if (m.d.type === 'offer' && L.me === 1) {
      if (pc && pc.remoteDescription) { if (pc.remoteDescription.sdp === m.d.sdp) return; hangUp(); }
      links(); const my = pc; if (!my) return;
      // answer on the line the offer brought, not on one of my own
      await my.setRemoteDescription({ type: 'offer', sdp: m.d.sdp }); if (pc !== my) return;
      const tr = my.getTransceivers().find((t) => t.mid !== null); if (tr) { tr.direction = 'sendrecv'; sender = tr.sender; if (out && wants) await sender.replaceTrack(out).catch(() => {}); }
      await my.setLocalDescription(await my.createAnswer()); if (pc !== my) return; tune();
      cast({ k: 'sdp', d: { type: 'answer', sdp: my.localDescription.sdp }, to: peer });
    } else if (m.d.type === 'answer' && L.me === 0 && pc?.signalingState === 'have-local-offer') await pc.setRemoteDescription({ type: 'answer', sdp: m.d.sdp });
    const l = waitIce; waitIce = []; for (const c of l) await pc?.addIceCandidate(c).catch(() => {});
  }
  if (m.k === 'ice' && m.c && typeof m.c === 'object') { if (pc?.remoteDescription) await pc.addIceCandidate(m.c).catch(() => {}); else if (waitIce.length < 50) waitIce.push(m.c); }
}

let helloAt = 0;
function tick() {
  if (!L) return; const now = Date.now();
  if (S.mine) pick();
  if (now - helloAt > (S.seen ? 15000 : 4000)) { helloAt = now; hello(!S.seen); } // messages can get lost
  if (need() && !pc) links();
  if (pc && pc.connectionState !== 'connected' && now - since > 5000 && (now - since) % 5000 < 1000) { if (L.me === 1) { if (!pc.remoteDescription) cast({ k: 'go', to: peer }); } else if (pc.signalingState === 'have-local-offer') cast({ k: 'sdp', d: { type: 'offer', sdp: pc.localDescription.sdp }, to: peer }); }
  if (pc && pc.connectionState !== 'connected' && now - since > 45000) hangUp(); // try again from the start
  if (S.mine && wants && out && !document.hidden && now - startedAt > DIRECT && pc?.connectionState !== 'connected' && now - picAt > PIC_EVERY) { picAt = now; sendPic().catch(() => {}); }
}
const eye = document.createElement('video'); eye.muted = true; eye.playsInline = true; let eyeOf = null;
async function sendPic() {
  if (eyeOf !== out) { eyeOf = out; eye.srcObject = new MediaStream([out]); await eye.play().catch(() => {}); }
  if (!eye.videoWidth) return;
  const c = document.createElement('canvas'), k = 360 / Math.max(eye.videoWidth, eye.videoHeight); c.width = Math.round(eye.videoWidth * k); c.height = Math.round(eye.videoHeight * k);
  c.getContext('2d').drawImage(eye, 0, 0, c.width, c.height); const p = c.toDataURL('image/jpeg', 0.5); if (p.length < 60000) cast({ k: 'pic', p, to: peer });
}
