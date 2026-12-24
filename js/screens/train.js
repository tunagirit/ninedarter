// v1.2.6 "train the board": throw, check the tip of every dart, and the pictures teach the detection. No match, no score.
import { html, useState, useEffect, useRef } from '../../vendor/preact-htm.js';
import { useStore } from '../store.js';
import { t } from '../i18n.js';
import { Icon, Btn, EmptyState, snack, haptic } from '../ui.js';
import { go } from '../match.js';
import { cloudEnabled } from '../cloud.js';
import { TopBar } from './common.js';
import * as cam from '../cam/engine.js';
import * as remote from '../cam/remote.js';
import { learn, learnedH0, flush, sentPictures, MAX_PICTURES } from '../cam/samples.js';
import { openCamera, closeCamera, fixDialog, labelOf } from './camera.js';

export function TrainPage() {
  const st = useStore(), c = cam.useCam(), uid = st.account?.uid;
  const [darts, setDarts] = useState([]), [busy, setBusy] = useState(false), [sent, setSent] = useState(null), [now, setNow] = useState(0);
  const list = useRef([]), view = useRef(null), checking = useRef(false), alive = useRef(true);
  const put = (d) => { list.current = d; if (alive.current) setDarts(d); };
  const count = () => sentPictures().then((n) => { if (alive.current && n != null) setSent(n); }).catch(() => {});

  useEffect(() => { alive.current = true; return () => { alive.current = false; closeCamera(); }; }, []);
  useEffect(() => { if (uid) flush().then(count); }, [uid]);

  // look at the darts one after another; every tip is confirmed or moved by the player
  const check = async () => {
    if (checking.current || !list.current.length) return;
    checking.current = true; setBusy(true);
    for (let i = 0; i < list.current.length;) {
      const d = list.current[i];
      if (d.tip) { i++; continue; }
      const r = await fixDialog({ det: d.det, dart: d.det ? d.det.seg : null, picture: d.picture, canRemove: true, train: { i: i + 1, of: list.current.length } });
      if (!alive.current) { checking.current = false; return; }
      if (!r) break; // closed: the button continues
      if (r === 'remove') put(list.current.filter((x) => x !== d));
      else { put(list.current.map((x) => (x === d ? { ...d, n: r.n, m: r.m, tip: r.tip, fixed: r.touched } : x))); i++; }
    }
    checking.current = false; setBusy(false);
    if (list.current.every((d) => d.tip)) await save();
  };
  const save = async () => {
    const l = list.current; put([]); cam.visitDone(); // darts still in the board are pulled first
    if (!l.length) return;
    haptic([15, 40, 15]); setNow((n) => n + l.length); snack(t('train.saved', { n: l.length }));
    await learn(l, cam.calibration()?.pose, cam.toJpeg, true, cam.toJpegPair).then(cam.setLearned).catch(() => {});
    flush().then(count);
  };
  const add = () => { // a dart the camera did not see
    if (!cam.view || checking.current || list.current.length > 2) return;
    const last = list.current.at(-1);
    put([...list.current, { det: null, picture: new Uint8ClampedArray(cam.view), before: last?.picture || cam.emptyBoard(), h0: learnedH0() }]);
    check();
  };

  useEffect(() => {
    if (!c.live) { put([]); return; }
    return cam.onCam((e) => {
      if (e.type === 'dart' && list.current.length < 3 && !checking.current) {
        haptic(20); put([...list.current, { det: e.dart, picture: e.picture, before: e.before, h0: e.h0 ?? learnedH0() }]);
        if (list.current.length === 3) setTimeout(check, 700);
      }
      if (e.type === 'better' && !checking.current) put(list.current.map((d) => (d.det?.id === e.id ? { ...d, det: e.dart, picture: e.picture || d.picture } : d)));
      if (e.type === 'takeout' && list.current.length) check(); // fewer than three darts: check them now, the pictures are kept
      if (e.type === 'fell') setTimeout(() => { if (cam.camState().live && !cam.camState().dartsOnBoard) check(); }, 300); // the last one was out before a hand was seen
    });
  }, [c.live]);

  useEffect(() => {
    if (!c.live) return;
    let last = -1;
    const id = setInterval(() => {
      const el = view.current; if (!el || !cam.view || last === cam.viewN || document.hidden) return;
      last = cam.viewN; const w = Math.round(el.getBoundingClientRect().width * Math.min(2, devicePixelRatio || 1)); if (el.width !== w) el.width = el.height = w;
      cam.paint(cam.view, el, { span: 215 });
    }, 250);
    return () => clearInterval(id);
  }, [c.live]);

  const top = html`<${TopBar} title=${t('train.title')} back="#/settings" />`;
  if (!uid) return html`<div class="cam-page">${top}<${EmptyState} icon="model_training" title=${t('train.title')} text=${t('train.needAccount')}>
    ${cloudEnabled() && html`<${Btn} kind="filled" icon="login" onClick=${() => go('#/profile')}>${t('auth.signIn')}<//>`}<//></div>`;

  const start = async () => { if (cam.remote()) remote.close(); await openCamera(); };
  const bar = sent != null && html`<div class="train-bar"><div class="row between"><span class="title-s">${t('train.sent')}</span><b>${Math.min(sent, MAX_PICTURES)} / ${MAX_PICTURES}</b></div>
    <div class="train-track"><i style=${`width:${Math.min(100, (sent / MAX_PICTURES) * 100)}%`}></i></div>
    ${sent >= MAX_PICTURES && html`<div class="body-s muted">${t('train.full')}</div>`}</div>`;
  if (!c.live) return html`<div class="cam-page">${top}
    <div class="body-m">${t('train.intro')}</div>
    <div class="cam-tips">${[['sports_score', 'train.s1'], ['touch_app', 'train.s2'], ['back_hand', 'train.s3'], ['shuffle', 'train.s4']].map(([i, k]) => html`<div><${Icon} n=${i} /><span class="body-m">${t(k)}</span></div>`)}</div>
    ${bar}
    <${Btn} kind="filled" size="m" icon="photo_camera" onClick=${start}>${t('train.start')}<//>
    <div class="body-s muted">${t('train.priv')}</div>
  </div>`;

  const s = busy ? 'train.check' : darts.length ? 'train.more' : { init: 'cam.sInit', throw: 'train.throw', takeout: 'cam.sTakeout', moved: 'cam.sMoved', error: c.error || 'cam.errOther' }[c.status] || 'cam.sInit';
  return html`<div class="cam-page">${top}
    <div class=${'cam-status ' + c.status} role="status"><${Icon} n=${{ throw: 'sports_score', takeout: 'back_hand', init: 'hourglass_top' }[c.status] || 'warning'} /><span class="grow title-s">${t(s, { n: darts.length })}</span>
      ${(c.status === 'takeout' || c.status === 'moved') && html`<${Btn} kind="filled" size="xs" onClick=${() => cam.rezero()}>${t('cam.empty')}<//>`}</div>
    <canvas ref=${view} class="cam-page-view"></canvas>
    <div class="train-darts">${[0, 1, 2].map((i) => html`<div class=${'cam-slot' + (darts[i] ? ' filled' : '')}>${darts[i] ? html`<b>${darts[i].tip ? labelOf(darts[i]) : darts[i].det ? labelOf(darts[i].det.seg) : '?'}</b>` : html`<${Icon} n="arrow_upward" />`}</div>`)}</div>
    <div class="row" style="gap:8px"><${Btn} kind="tonal" icon="add_location_alt" disabled=${busy || darts.length > 2 || c.status !== 'throw'} onClick=${add}>${t('cam.addDart')}<//>
      <span class="grow"></span><${Btn} kind="filled" icon="check" disabled=${busy || !darts.length} onClick=${check}>${t('train.checkBtn')}<//></div>
    ${now > 0 && html`<div class="body-m muted" style="text-align:center">${t('train.now', { n: now })}</div>`}
    ${bar}
    <div class="row" style="justify-content:center;gap:8px"><${Btn} kind="text" icon="tune" onClick=${openCamera}>${t('cam.recal')}<//><${Btn} kind="text" icon="videocam_off" onClick=${closeCamera}>${t('train.finish')}<//></div>
  </div>`;
}
