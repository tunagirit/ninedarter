// v1.2.3 camera scoring — setup wizard, the panel shown during a game and the "where did it land?" dialog.
import { html, useState, useEffect, useRef } from '../../vendor/preact-htm.js';
import { useStore, update, getState } from '../store.js';
import { t } from '../i18n.js';
import { Icon, IconBtn, Btn, openDialog, snack, haptic } from '../ui.js';
import { dartLabel, segmentAt, BOARD_ORDER, R } from '../darts.js';
import * as cam from '../cam/engine.js';
import { findBoard, snapCorners, scoreCorners, rotateCorners, validCorners, fromCorners, cameraPose, project, judge, CAL_POINTS } from '../cam/vision.js';
import { learn, learnedH0, loadPrior, flush } from '../cam/samples.js';
import { chooseCamera } from './camlink.js';
import { gameOpen } from '../cam/remote.js';

const MISS = { n: 0, m: 1 };
export const labelOf = (d) => (d.n === 0 ? t('game.miss') : dartLabel(d));

// ---------- drawing the wires ----------
const RINGS = [R.bull, R.outerBull, R.trebleIn, R.trebleOut, R.doubleIn, R.doubleOut];
function wires(g, at, { color = '#ffd54a', width = 2, numbers = 0 } = {}) {
  const path = () => {
    g.beginPath();
    for (const r of RINGS) for (let a = 0; a <= 360; a += 6) { const p = at(Math.sin(a * Math.PI / 180) * r, Math.cos(a * Math.PI / 180) * r); a ? g.lineTo(p.x, p.y) : g.moveTo(p.x, p.y); }
    for (let i = 0; i < 20; i++) { const a = (i * 18 + 9) * Math.PI / 180, p = at(Math.sin(a) * R.outerBull, Math.cos(a) * R.outerBull), q = at(Math.sin(a) * R.doubleOut, Math.cos(a) * R.doubleOut); g.moveTo(p.x, p.y); g.lineTo(q.x, q.y); }
    g.stroke();
  };
  g.lineJoin = 'round';
  g.strokeStyle = 'rgba(0,0,0,.55)'; g.lineWidth = width * 2; path();
  g.strokeStyle = color; g.lineWidth = width; path();
  if (numbers) {
    g.font = `800 ${numbers}px "Roboto Flex", sans-serif`; g.textAlign = 'center'; g.textBaseline = 'middle';
    BOARD_ORDER.forEach((n, i) => { const a = i * 18 * Math.PI / 180, p = at(Math.sin(a) * 195, Math.cos(a) * 195); g.lineWidth = numbers / 4; g.strokeStyle = 'rgba(0,0,0,.8)'; g.strokeText(n, p.x, p.y); g.fillStyle = n === 20 ? '#fff' : color; g.fillText(n, p.x, p.y); });
  }
}
const fit = (c) => { const r = c.getBoundingClientRect(), k = Math.min(2, devicePixelRatio || 1), w = Math.max(2, Math.round(r.width * k)), h = Math.max(2, Math.round(r.height * k)); if (c.width !== w || c.height !== h) { c.width = w; c.height = h; } return k; };

// ---------- setup wizard ----------
const PlacePic = () => html`<svg class="cam-pic" viewBox="0 0 320 150" aria-hidden="true">
  <rect x="18" y="14" width="8" height="122" rx="4" class="wall" /><rect x="26" y="32" width="12" height="86" rx="4" class="board" />
  <path d="M38 75 L150 128 L170 96 Z" class="beam" /><g transform="rotate(27 164 116)"><rect x="150" y="98" width="14" height="38" rx="4" class="phone" /></g>
  <path d="M38 75 H300" class="dash" /><path d="M96 75 A58 58 0 0 1 91 99" class="arc" />
  <circle cx="286" cy="62" r="9" class="man" /><path d="M286 74 v34 M286 84 l-22 -8 M286 108 l-9 26 M286 108 l9 26" class="manl" />
  <text x="112" y="93">20–45°</text><text x="182" y="132">60–120 cm</text></svg>`;

const STEADY = 6; // looks in a row without movement (about two seconds) before the camera starts by itself

function Wizard({ close }) {
  const st = useStore(), s = st.settings;
  const [step, setStep] = useState(s.camSeen ? 'aim' : 'intro'); // intro (first time only) | aim | fit
  const [info, setInfo] = useState(null);
  const [err, setErr] = useState(null);
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState(null);          // { pts, score, angle }
  const [torch, setTorch] = useState(false);
  const [zoom, setZoom] = useState(1);
  const pts = useRef(null), canvas = useRef(null), loupe = useRef(null), drag = useRef(-1), box = useRef(null), stepRef = useRef(step), hits = useRef(0), focus = useRef(null), shown = useRef(null), zoomed = useRef(false), started = useRef(false);
  const [hold, setHold] = useState(0);               // how long the picture has been steady, 0..STEADY
  stepRef.current = step;

  const open = async (id) => {
    setBusy(true); setErr(null); setFound(null); setHold(0); hits.current = 0; zoomed.current = false; pts.current = shown.current = null;
    try { const i = await cam.openCamera(id); if (i) { setInfo(i); setZoom(i.zoom?.value || 1); setTorch(false); setStep('aim'); if (!getState().settings.camSeen) update((x) => { x.settings.camSeen = true; }); } }
    catch (e) { setErr(cam.errorKey(e)); setStep('intro'); }
    setBusy(false);
  };
  useEffect(() => { if (s.camSeen) open(); }, []); // the explanation is only needed once: next time the camera opens at once
  const angleOf = (p, w, h) => cameraPose(fromCorners(p), w, h).angle;

  // A board that looks small is brought closer with the zoom of the camera: more detail, more exact tips.
  const closer = (p, w, h) => {
    const z = info?.zoom; if (!z || zoomed.current) return false;
    zoomed.current = true;
    const H = fromCorners(p); let k = 9;
    for (let a = 0; a < 12; a++) { const q = project(H, Math.sin(a * 0.5236) * 250, Math.cos(a * 0.5236) * 250); k = Math.min(k, (w * 0.49) / Math.abs(q.x - w / 2), (h * 0.49) / Math.abs(q.y - h / 2)); }
    const v = Math.min(z.max, 3, (z.value || 1) * k); if (v < (z.value || 1) * 1.2) return false;
    setZoom(v); cam.camOption({ zoom: v }); return true;
  };
  // Hands-free: look for the board, wait until the phone is let go and stands still, start. Any movement starts the wait again.
  useEffect(() => {
    if (step !== 'aim' || !info) return;
    let on = true, id = 0, score = 0;
    const look = () => {
      if (!on || started.current) return;
      const img = cam.grab();
      if (img) {
        let r = pts.current && snapCorners(img, pts.current, [4, 2, 1, 0.4]);
        if (!r || r.score < Math.max(0.5, score * 0.88)) { const f = findBoard(img); r = f && f.score > 0.5 && validCorners(f.pts, img.width, img.height) ? snapCorners(img, f.pts) : null; }
        if (r && validCorners(r.pts, img.width, img.height)) {
          const angle = angleOf(r.pts, img.width, img.height), still = pts.current && cam.fitShift(pts.current, r.pts) < 1.6;
          score = r.score; pts.current = r.pts;
          hits.current = still && r.score > 0.55 ? hits.current + 1 : 0;
          if (hits.current === 2 && closer(r.pts, img.width, img.height)) { hits.current = 0; pts.current = null; }
          setFound({ score: r.score, angle }); setHold(hits.current);
          if (hits.current >= STEADY) return begin();
        } else { pts.current = null; hits.current = 0; setFound(null); setHold(0); }
      }
      id = setTimeout(look, 260);
    };
    id = setTimeout(look, 250);
    return () => { on = false; clearTimeout(id); };
  }, [step, info]);

  // live picture with the wires on top
  useEffect(() => {
    if (step === 'intro') return;
    let raf = 0;
    const draw = () => {
      raf = requestAnimationFrame(draw);
      const c = canvas.current, v = cam.camVideo(); if (!c || !v?.videoWidth) return;
      const k = fit(c), g = c.getContext('2d'), f = focus.current;
      let z = Math.min(c.width / v.videoWidth, c.height / v.videoHeight), ox = (c.width - v.videoWidth * z) / 2, oy = (c.height - v.videoHeight * z) / 2;
      if (stepRef.current === 'fit' && f) { z = Math.max(z, Math.min(c.width, c.height) / (f.r * 2.7)); ox = c.width / 2 - f.x * z; oy = c.height / 2 - f.y * z; } // close-up of the board
      box.current = { z: z / k, ox: ox / k, oy: oy / k, w: v.videoWidth, h: v.videoHeight };
      g.fillStyle = '#000'; g.fillRect(0, 0, c.width, c.height);
      g.drawImage(v, ox, oy, v.videoWidth * z, v.videoHeight * z);
      let p = pts.current; if (!p) { shown.current = null; return; }
      if (stepRef.current === 'aim') { // the lines glide to the board instead of jumping from fit to fit
        const o = shown.current, far = !o || Math.hypot(o[0].x - p[0].x, o[0].y - p[0].y) > v.videoWidth * 0.08;
        p = shown.current = far ? p : o.map((q, i) => ({ x: q.x + (p[i].x - q.x) * 0.12, y: q.y + (p[i].y - q.y) * 0.12 }));
      }
      const H = fromCorners(p); if (!H) return;
      const at = (x, y) => { const q = project(H, x, y); return { x: ox + (q.x + 0.5) * z, y: oy + (q.y + 0.5) * z }; };
      const R0 = at(0, 0), R1 = at(0, 170), size = Math.hypot(R1.x - R0.x, R1.y - R0.y);
      wires(g, at, { color: stepRef.current === 'aim' && hits.current > 1 ? '#5be37d' : '#ffd54a', width: 1.2 * k, numbers: Math.max(9 * k, size * 0.12) });
      if (stepRef.current === 'fit') p.forEach((q, i) => {
        const x = ox + (q.x + 0.5) * z, y = oy + (q.y + 0.5) * z, on = drag.current === i;
        g.beginPath(); g.arc(x, y, (on ? 20 : 14) * k, 0, 7); g.lineWidth = 3 * k; g.strokeStyle = '#fff'; g.stroke(); g.fillStyle = 'rgba(255,140,40,.35)'; g.fill();
        g.beginPath(); g.arc(x, y, 2.2 * k, 0, 7); g.fillStyle = '#fff'; g.fill();
      });
      const l = loupe.current;
      if (l && drag.current >= 0) {
        const kk = fit(l), gg = l.getContext('2d'), q = p[drag.current], span = Math.max(24, size / z * 0.16), zz = l.width / (span * 2);
        gg.fillStyle = '#000'; gg.fillRect(0, 0, l.width, l.height);
        gg.drawImage(v, q.x - span, q.y - span, span * 2, span * 2, 0, 0, l.width, l.height);
        wires(gg, (x, y) => { const m = project(H, x, y); return { x: (m.x - q.x + span) * zz, y: (m.y - q.y + span) * zz }; }, { width: 1.3 * kk });
        gg.strokeStyle = '#fff'; gg.lineWidth = kk; gg.beginPath(); gg.moveTo(l.width / 2, 0); gg.lineTo(l.width / 2, l.height); gg.moveTo(0, l.height / 2); gg.lineTo(l.width, l.height / 2); gg.stroke();
      }
    };
    draw();
    return () => cancelAnimationFrame(raf);
  }, [step]);

  const toFit = () => {
    const p = pts.current, x = p.reduce((a, q) => a + q.x, 0) / 4, y = p.reduce((a, q) => a + q.y, 0) / 4;
    focus.current = { x, y, r: Math.max(...p.map((q) => Math.hypot(q.x - x, q.y - y))) };
    setStep('fit');
  };
  const manual = () => {
    const had = !!pts.current;
    const v = cam.camVideo(); if (!v?.videoWidth) return;
    if (!pts.current) {
      const w = v.videoWidth, h = v.videoHeight, c = getState().settings.camCal, q = Math.min(w, h) * 0.32;
      pts.current = c && c.w === w && c.h === h && Array.isArray(c.pts) && validCorners(c.pts, w, h) ? c.pts.map((p) => ({ ...p })) : CAL_POINTS.map((p) => ({ x: w / 2 + (p.x / R.doubleOut) * q, y: h / 2 - (p.y / R.doubleOut) * q }));
    }
    if (had) toFit(); else { focus.current = null; setStep('fit'); } // nothing found yet: show the whole picture
  };
  // dragging: the finger does not cover the point, it moves by the same distance
  const last = useRef(null);
  const local = (e) => { const r = canvas.current.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
  const down = (e) => {
    if (step !== 'fit' || !pts.current || !box.current) return;
    const m = local(e), b = box.current; let best = 1e9, i = -1;
    pts.current.forEach((p, n) => { const d = Math.hypot(b.ox + p.x * b.z - m.x, b.oy + p.y * b.z - m.y); if (d < best) { best = d; i = n; } });
    if (best > 90) return;
    drag.current = i; last.current = m; e.currentTarget.setPointerCapture?.(e.pointerId); haptic(8); setBusy((x) => x);
    loupe.current?.classList.add('on');
  };
  const move = (e) => {
    if (drag.current < 0) return;
    const m = local(e), b = box.current, sp = Math.hypot(m.x - last.current.x, m.y - last.current.y) < 3 ? 0.5 : 1; // slow finger = fine movement
    const np = pts.current.map((p, i) => (i === drag.current ? { x: p.x + (m.x - last.current.x) / b.z * sp, y: p.y + (m.y - last.current.y) / b.z * sp } : p));
    last.current = m;
    if (fromCorners(np) && validCorners(np, b.w, b.h)) pts.current = np;
  };
  const up = () => { drag.current = -1; loupe.current?.classList.remove('on'); };
  const auto = () => {
    const img = cam.grab(); if (!img) return;
    const before = scoreCorners(img, pts.current), r = snapCorners(img, pts.current, [10, 5, 2.5, 1, 0.4, 0.15]);
    if (r.score > before - 0.02 && r.score > 0.4) { pts.current = r.pts; haptic(15); snack(t('cam.snapped')); }
    else { const f = findBoard(img); if (f && f.score > 0.5) { pts.current = snapCorners(img, f.pts).pts; haptic(15); snack(t('cam.snapped')); } else snack(t('cam.snapFail')); }
  };
  const begin = () => {
    if (started.current) return;
    const v = cam.camVideo(); if (!pts.current || !v?.videoWidth || !validCorners(pts.current, v.videoWidth, v.videoHeight)) return snack(t('cam.badFit'));
    started.current = true; haptic(40); snack(t('cam.started'));
    cam.startScoring(pts.current, v.videoWidth, v.videoHeight, info?.id);
    close(true);
  };
  const flip = () => { const c = info.cams, i = c.findIndex((d) => d.deviceId === info.id); open(c[(i + 1) % c.length].deviceId); };
  const angleTip = found && (found.angle < 15 ? 'cam.angleFlat' : found.angle > 58 ? 'cam.angleSteep' : 'cam.angleGood');

  if (step === 'intro') return html`<div class="cam-wiz intro">
    <div class="row between"><div class="headline-s">${t('cam.title')}</div><${IconBtn} icon="close" title=${t('common.close')} onClick=${() => close(false)} /></div>
    <${PlacePic} />
    <div class="body-m">${t('cam.intro')}</div>
    <div class="cam-tips">
      ${[['phone_android', 'cam.tip1'], ['crop_free', 'cam.tip2'], ['light_mode', 'cam.tip3'], ['back_hand', 'cam.tip4']].map(([i, k]) => html`<div><${Icon} n=${i} /><span class="body-m">${t(k)}</span></div>`)}
    </div>
    <div class="body-s muted">${t('cam.beta')}</div>
    ${err && html`<div class="cam-err"><${Icon} n="error" /> ${t(err)}</div>`}
    <${Btn} kind="filled" size="m" icon="photo_camera" disabled=${busy} onClick=${() => open()}>${t(busy ? 'cam.opening' : 'cam.open')}<//>
  </div>`;

  return html`<div class="cam-wiz live">
    <div class="cam-stage"><canvas ref=${canvas} class=${step === 'fit' ? 'drag' : ''} onPointerDown=${down} onPointerMove=${move} onPointerUp=${up} onPointerCancel=${up}></canvas>
      <canvas ref=${loupe} class="cam-loupe"></canvas>
      <div class="cam-top"><${IconBtn} icon="arrow_back" kind="tonal" title=${t('common.back')} onClick=${() => { if (step === 'fit') { hits.current = 0; pts.current = null; setFound(null); setHold(0); setStep('aim'); } else { cam.stopCamera(); setStep('intro'); } }} />
        <span class="grow"></span>
        ${info?.torch && html`<${IconBtn} icon=${torch ? 'flashlight_on' : 'flashlight_off'} kind="tonal" title=${t('cam.torch')} onClick=${() => { cam.camOption({ torch: !torch }); setTorch(!torch); }} />`}
        ${step === 'aim' && info?.cams.length > 1 && html`<${IconBtn} icon="cameraswitch" kind="tonal" title=${t('cam.switch')} disabled=${busy} onClick=${flip} />`}</div>
    </div>
    <div class="cam-sheet">
      ${step === 'aim' ? html`
        <div class="title-l">${t(!info ? 'cam.opening' : !found ? 'cam.searchT' : hold > 1 ? 'cam.holdT' : 'cam.foundT')}</div>
        <div class=${'body-m' + (angleTip === 'cam.angleGood' || !found ? ' muted' : ' cam-warn')}>${!found ? t('cam.searchS') : angleTip === 'cam.angleGood' ? t('cam.holdS') : t(angleTip, { n: Math.round(found.angle) })}</div>
        <div class="cam-hold" role="progressbar" aria-valuemin="0" aria-valuemax=${STEADY} aria-valuenow=${hold}><i style=${`transform:scaleX(${Math.min(1, hold / STEADY)})`}></i></div>
        ${info?.zoom && html`<label class="cam-zoom"><${Icon} n="zoom_in" /><input type="range" min=${info.zoom.min} max=${info.zoom.max} step=${info.zoom.step} value=${zoom} aria-label="Zoom" onInput=${(e) => { setZoom(+e.target.value); cam.camOption({ zoom: +e.target.value }); }} /></label>`}
        <div class="actions"><${Btn} kind="text" icon="touch_app" onClick=${manual}>${t('cam.manual')}<//><${Btn} kind="tonal" icon="play_arrow" disabled=${!found} onClick=${begin}>${t('cam.startNow')}<//></div>`
      : html`
        <div class="title-m">${t('cam.fitT')}</div>
        <div class="body-m muted">${t('cam.fitS')}</div>
        <div class="cam-tools"><${Btn} kind="tonal" size="s" icon="center_focus_strong" onClick=${auto}>${t('cam.auto')}<//>
          <${IconBtn} icon="rotate_left" kind="tonal" title=${t('cam.rotL')} onClick=${() => { pts.current = rotateCorners(pts.current, -1); }} />
          <${IconBtn} icon="rotate_right" kind="tonal" title=${t('cam.rotR')} onClick=${() => { pts.current = rotateCorners(pts.current, 1); }} /></div>
        <div class="actions"><${Btn} kind="filled" icon="play_arrow" onClick=${begin}>${t('cam.start')}<//></div>`}
    </div>
  </div>`;
}

let wizardOpen = false, closeWizard = null;
export const cancelWizard = () => closeWizard?.(false);
export async function openCamera() {
  if (cam.remote()) { cam.remote().recal(); return; } // the camera is another device: it opens its own setup
  if (wizardOpen) return;
  if (!cam.camSupported()) return snack(t('cam.errNoApi'));
  wizardOpen = true; loadPrior();
  const wasLive = cam.camState().live;
  if (wasLive) cam.stopCamera();
  const ok = await openDialog((close) => { closeWizard = close; return html`<${Wizard} close=${close} />`; });
  wizardOpen = false; closeWizard = null;
  if (!ok) cam.stopCamera();
  return !!ok;
}
export function closeCamera() { if (cam.camState().status !== 'off') { cam.stopCamera(); flush(); } }

/** The match is left: my own camera goes off, another device stays paired for the next match. */
export function leaveGame() { gameOpen(false); if (!cam.remote()) closeCamera(); else flush(); }

export function CamButton() {
  const c = cam.useCam();
  return html`<${IconBtn} icon=${c.live ? 'videocam' : 'photo_camera'} fill=${c.live} kind=${c.live ? 'tonal' : ''} title=${t(c.live ? 'cam.turnOff' : 'cam.title')} onClick=${async () => {
    if (!c.live) { const w = await chooseCamera(); return w === 'here' ? openCamera() : undefined; }
    closeCamera(); snack(t('cam.off'));
  }} />`;
}

// ---------- "where did it land?" ----------
/** Returns { n, m, tip } | 'remove' | undefined. The exact point is what the detection learns from. */
export function fixDialog({ det, dart, picture, canRemove, train }) { // train: { i, of } — every tip is confirmed, also an untouched one
  return openDialog((close) => {
    const Inner = () => {
      const start = det ? { x: det.x, y: det.y } : { x: 0, y: 0 };
      const [p, setP] = useState(start), [touched, setTouched] = useState(false);
      const big = useRef(null), zoom = useRef(null), from = useRef(null);
      const seg = touched || !dart ? segmentAt(p.x, p.y) : dart;
      useEffect(() => {
        const c = big.current, z = zoom.current; if (!c) return;
        const k = fit(c), g = c.getContext('2d'), S = 215;
        cam.paint(picture, c, { span: S });
        const sc = c.width / (S * 2), at = (x, y) => ({ x: (x + S) * sc, y: (S - y) * sc });
        const q = at(p.x, p.y);
        const cross = (gg, X, Y, r, kk) => { for (const [col, w] of [['rgba(0,0,0,.7)', 4], ['#ff9d3c', 2]]) { gg.strokeStyle = col; gg.lineWidth = w * kk; gg.beginPath(); gg.arc(X, Y, r, 0, 7); gg.moveTo(X - r * 1.7, Y); gg.lineTo(X - r * 0.5, Y); gg.moveTo(X + r * 0.5, Y); gg.lineTo(X + r * 1.7, Y); gg.moveTo(X, Y - r * 1.7); gg.lineTo(X, Y - r * 0.5); gg.moveTo(X, Y + r * 0.5); gg.lineTo(X, Y + r * 1.7); gg.stroke(); } };
        cross(g, q.x, q.y, 9 * k, k);
        const kz = fit(z), gz = z.getContext('2d'), Z = 34, s2 = z.width / (Z * 2);
        cam.paint(picture, z, { x: p.x, y: p.y, span: Z });
        gz.globalAlpha = 0.75; wires(gz, (x, y) => ({ x: (x - p.x + Z) * s2, y: (Z - y + p.y) * s2 }), { width: kz }); gz.globalAlpha = 1;
        cross(gz, z.width / 2, z.height / 2, 8 * kz, kz);
      }, [p]);
      const pos = (e) => { const r = big.current.getBoundingClientRect(); return { x: ((e.clientX - r.left) / r.width) * 430 - 215, y: 215 - ((e.clientY - r.top) / r.height) * 430 }; };
      const lim = (v) => Math.max(-212, Math.min(212, v));
      const down = (e) => { const q = pos(e); from.current = { q, p, moved: false }; e.currentTarget.setPointerCapture?.(e.pointerId); };
      const move = (e) => { const f = from.current; if (!f) return; const q = pos(e), dx = q.x - f.q.x, dy = q.y - f.q.y; if (!f.moved && Math.hypot(dx, dy) < 5) return; f.moved = true; setTouched(true); setP({ x: lim(f.p.x + dx * 0.6), y: lim(f.p.y + dy * 0.6) }); };
      const up = () => { const f = from.current; from.current = null; if (f && !f.moved) { setTouched(true); setP({ x: lim(f.q.x), y: lim(f.q.y) }); haptic(8); } };
      const nudge = (dx, dy) => { setTouched(true); setP((o) => ({ x: lim(o.x + dx), y: lim(o.y + dy) })); };
      const alts = det && !touched ? det.alts : judge(p.x, p.y).alts;
      return html`<div class="cam-fix">
        <div class="row between"><div><div class="title-l">${train ? t('train.dart', train) : t('cam.where')}</div><div class="body-s muted">${t(train ? 'train.dartSub' : 'cam.whereSub')}</div></div><div class="cam-seg">${labelOf(seg)}</div></div>
        <div class="cam-board"><canvas ref=${big} onPointerDown=${down} onPointerMove=${move} onPointerUp=${up} onPointerCancel=${() => { from.current = null; }}></canvas>
          <canvas ref=${zoom} class=${'cam-zoomed' + (p.x > 0 ? ' l' : ' r')}></canvas></div>
        <div class="cam-nudge">${[['west', -1, 0], ['north', 0, 1], ['south', 0, -1], ['east', 1, 0]].map(([i, x, y]) => html`<${IconBtn} icon=${i} kind="tonal" title=${i} onClick=${() => nudge(x, y)} />`)}</div>
        ${!train && html`<div class="cam-alts">${alts.map((s) => html`<button class="key" onClick=${() => close({ n: s.n, m: s.m, tip: null })}>${labelOf(s)}</button>`)}
          ${seg.n !== 0 && !alts.some((s) => s.n === 0) && html`<button class="key alt" onClick=${() => close({ ...MISS, tip: null })}>${t('game.miss')}</button>`}</div>`}
        <div class="actions">${canRemove && html`<${Btn} kind="text" icon="delete" onClick=${() => close('remove')}>${t('cam.notDart')}<//>`}
          <${Btn} kind="filled" icon="check" disabled=${!touched && !dart} onClick=${() => close(touched || train ? { n: seg.n, m: seg.m, tip: p, touched } : undefined)}>${t(train ? 'train.ok' : 'common.ok')}<//></div>
      </div>`;
    };
    return html`<${Inner} />`;
  });
}

// ---------- the panel in the game ----------
const HOLD = 4000; // after the last dart: time to correct it before the visit is entered

/**
 * Camera scoring for one game screen.
 *  skip    nobody throws now (bot's turn, match over)
 *  bull    bull-off: called with 0 / 25 / 50 for the next dart
 *  done    (darts) => is the visit over (third dart, bust, checkout)?
 *  submit  (darts) => enter the visit
 *  ask     optional async (dart) => dart | null, for darts that need a choice (Fullboard)
 *  label   optional label for a dart
 * Returns { on, darts, panel }.
 */
export function useCamera({ a, skip, bull, done, submit, ask, label = labelOf }) {
  const c = cam.useCam();
  const [darts, setDarts] = useState([]);
  const [fixing, setFixing] = useState(false), [held, setHeld] = useState(false), [pulled, setPulled] = useState(false); // held: the player stopped the countdown; pulled: the darts were taken out meanwhile
  const ref = useRef([]), props = useRef(null), chain = useRef(Promise.resolve()), live = useRef(null);
  const put = (d) => { ref.current = d; setDarts(d); };
  const strip = (d) => ({ n: d.n, m: d.m, ...(d.bed ? { bed: true } : {}) });
  props.current = { skip, bull, done, submit, ask, busy: held || fixing, pulled };
  const over = darts.length > 0 && done(darts.map(strip)), closing = over || pulled;

  useEffect(() => { put([]); setHeld(false); setPulled(false); }, [a.actions.length]);
  useEffect(() => { cam.pauseCam(!!skip); }, [skip, c.live]);

  const enter = (list) => {
    const p = props.current; if (p.skip) return;
    learn(list, cam.calibration()?.pose, cam.toJpeg, cam.remote()?.share !== false).then(cam.setLearned).catch(() => {});
    put([]); setHeld(false); setPulled(false);
    p.submit(list.map(strip));
  };
  const commit = () => { // button or timer: missing darts count as misses
    const l = ref.current; if (props.current.skip || props.current.bull) return;
    enter(done(l.map(strip)) ? l : [...l, ...Array.from({ length: 3 - l.length }, () => ({ ...MISS }))]);
    if (!props.current.pulled) cam.visitDone(); // the board is empty already
  };
  const add = async (d) => {
    const p = props.current;
    if (p.skip || p.pulled) return; // this visit has to be confirmed first
    if (p.bull) { haptic(15); p.bull(d.n === 25 ? (d.m === 2 ? 50 : 25) : 0); return cam.visitDone(); }
    if (ref.current.length >= 3 || (ref.current.length && p.done(ref.current.map(strip)))) return;
    haptic(20);
    if (p.ask) { d = await p.ask(d); if (!d) return; }
    put([...ref.current, d]);
  };
  const drop = (id) => { // it fell out before it was pulled: the dart is thrown, but it does not score
    const i = ref.current.findIndex((d) => d.det && d.det.id === id); if (i < 0 || props.current.skip) return;
    haptic([20, 60, 20]); snack(t('cam.fellMsg', { n: label(ref.current[i]) }));
    put(ref.current.map((d, k) => (k === i ? { ...MISS, det: null, picture: d.picture, h0: d.h0, sure: false, why: 'fell' } : d)));
  };
  const better = (e) => { // the camera looked longer at a dart it was not sure about; what the player corrected stays
    const p = props.current, i = ref.current.findIndex((d) => d.det && d.det.id === e.id); if (i < 0 || p.skip || p.bull || p.ask || p.busy || ref.current[i].fixed) return;
    put(ref.current.map((d, k) => (k === i ? { ...d, n: e.dart.seg.n, m: e.dart.seg.m, det: e.dart, picture: e.picture || d.picture, sure: e.dart.sure } : d)));
  };
  const queue = (fn) => { chain.current = chain.current.then(fn).catch((e) => console.warn(e)); };

  useEffect(() => {
    if (!c.live) return;
    return cam.onCam((e) => {
      if (e.type === 'dart') queue(() => add({ n: e.dart.seg.n, m: e.dart.seg.m, det: e.dart, picture: e.picture, h0: e.h0 ?? learnedH0(), sure: e.dart.sure }));
      if (e.type === 'bounce') queue(() => { if (!props.current.bull) return add({ ...MISS, det: null, picture: e.picture, h0: learnedH0(), sure: false, why: 'bounce' }); });
      if (e.type === 'better') queue(() => better(e));
      if (e.type === 'fell') queue(() => { if (!props.current.bull) drop(e.id); });
      if (e.type === 'takeout') queue(() => {
        if (!ref.current.length || props.current.skip || props.current.bull) return;
        if (props.current.busy) return setPulled(true); // the player is correcting: nothing is entered behind their back
        enter(props.current.done(ref.current.map(strip)) ? ref.current : [...ref.current, ...Array.from({ length: 3 - ref.current.length }, () => ({ ...MISS }))]);
      });
    });
  }, [c.live]);

  // after the last dart: enter the visit by itself, unless the player is correcting something
  useEffect(() => {
    if (!c.live || !closing || fixing || held) return;
    const id = setTimeout(commit, HOLD);
    return () => clearTimeout(id);
  }, [c.live, closing, fixing, held, darts]);

  // small live picture of the straightened board
  useEffect(() => {
    if (!c.live) return;
    let last = -1;
    const id = setInterval(() => {
      const el = live.current; if (!el || !cam.view || last === cam.viewN || document.hidden) return;
      last = cam.viewN; const k = fit(el), g = el.getContext('2d'), S = 215, sc = el.width / (S * 2);
      cam.paint(cam.view, el, { span: S });
      ref.current.forEach((d, i) => { const q = d.tip || d.det; if (!q) return; const x = (q.x + S) * sc, y = (S - q.y) * sc; g.beginPath(); g.arc(x, y, 8 * k, 0, 7); g.fillStyle = 'rgba(255,140,40,.9)'; g.fill(); g.fillStyle = '#fff'; g.font = `800 ${11 * k}px sans-serif`; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillText(i + 1, x, y); });
    }, 200);
    return () => clearInterval(id);
  }, [c.live]);

  const fix = async (i) => {
    if (skip || fixing) return;
    const d = ref.current[i], picture = d?.picture || (cam.view && new Uint8ClampedArray(cam.view)); if (!picture) return;
    setFixing(true);
    const r = await fixDialog({ det: d?.det || null, dart: d ? { n: d.n, m: d.m } : null, picture, canRemove: !!d });
    setFixing(false);
    if (!r) return;
    const l = [...ref.current];
    if (r === 'remove') return put(l.filter((_, k) => k !== i));
    let nd = { ...(d || { det: null, h0: learnedH0(), picture }), n: r.n, m: r.m, tip: r.tip, fixed: true, sure: true, why: null, bed: false };
    if (ask) { nd = await ask(nd); if (!nd) return; }
    if (d) l[i] = nd; else if (l.length < 3) l.push(nd);
    // a corrected dart can end the visit earlier (bust/checkout): drop what came after it
    let cut = l.length; for (let k = 1; k < l.length; k++) if (props.current.done(l.slice(0, k).map(strip))) { cut = k; break; }
    put(l.slice(0, cut));
  };

  const status = skip ? 'cam.sWait' : held ? 'cam.sHeld' : pulled ? 'cam.sDone' : c.status === 'throw' && over ? 'cam.sDone' : { init: 'cam.sInit', throw: 'cam.sThrow', takeout: 'cam.sTakeout', moved: 'cam.sMoved', error: c.error || 'cam.errOther', setup: 'cam.sSetup', lost: 'cam.sLost', away: 'cam.sAway' }[c.status] || 'cam.sInit';
  const icon = held && !skip ? 'pause_circle' : { init: 'hourglass_top', throw: over ? 'done_all' : 'sports_score', takeout: 'back_hand', moved: 'warning', error: 'error', setup: 'center_focus_strong', lost: 'wifi_off', away: 'phone_locked' }[c.status] || 'photo_camera';
  const panel = c.live && html`<div class="cam-panel">
    <div class=${'cam-status ' + c.status + (closing && !held ? ' over' : '') + (held ? ' held' : '')} role="status"><${Icon} n=${icon} /><span class="grow title-s">${t(status)}</span>
      ${(c.status === 'takeout' || c.status === 'moved') && html`<${Btn} kind="filled" size="xs" onClick=${() => cam.rezero()}>${t('cam.empty')}<//>`}
      ${(c.status === 'moved' || c.status === 'error') && html`<${IconBtn} icon="center_focus_strong" title=${t('cam.recal')} onClick=${openCamera} />`}</div>
    <div class="cam-main">
      <canvas ref=${live} class="cam-view" onClick=${() => !bull && !over && ref.current.length < 3 && fix(-1)}></canvas>
      <div class="cam-slots">${[0, 1, 2].map((i) => { const d = darts[i]; return html`<button class=${'cam-slot' + (d ? ' filled' : i === darts.length && !over ? ' next' : '') + (d && !d.sure ? ' unsure' : '')} disabled=${!d} onClick=${() => fix(i)} aria-label=${d ? label(d) : String(i + 1)}>
        ${d ? html`<b>${label(d)}</b><small>${d.why ? t('cam.' + d.why) : d.sure ? t('cam.tapFix') : t('cam.unsure')}</small>` : html`<${Icon} n="arrow_upward" />`}</button>`; })}</div>
    </div>
    ${!bull && html`<div class="cam-actions">
      ${!closing && html`<button class="key alt" disabled=${skip || darts.length > 2} onClick=${() => fix(-1)}><${Icon} n="add_location_alt" /> ${t('cam.addDart')}</button>
      <button class="key alt" disabled=${skip || darts.length > 2} onClick=${() => queue(() => add({ ...MISS, det: null, sure: true }))}>${t('game.miss')}</button>`}
      <button class=${'key alt hold' + (closing ? ' wide' : '') + (held ? ' on' : '')} disabled=${skip || !darts.length} aria-pressed=${held} aria-label=${t(held ? 'cam.resume' : 'cam.hold')} onClick=${() => { haptic(10); setHeld(!held); }}><${Icon} n=${held ? 'play_arrow' : 'pause'} fill />${closing && html` ${t(held ? 'cam.resume' : 'cam.hold')}`}</button>
      <button key=${closing && !fixing && !held ? 'go' + darts.length : 'ok'} class=${'key ok' + (closing && !fixing && !held ? ' count' : '')} disabled=${skip} onClick=${commit}><${Icon} n="check" /> ${t(darts.length ? 'cam.next' : 'cam.noScore')}</button></div>`}
    <div class="cam-foot"><button class="btn text xs" onClick=${openCamera}><${Icon} n="tune" size=${18} /> ${t('cam.recal')}</button><button class="btn text xs" onClick=${() => { closeCamera(); snack(t('cam.off')); }}><${Icon} n="dialpad" size=${18} /> ${t('cam.byHand')}</button></div>
  </div>`;
  return { on: c.live, darts, panel };
}
