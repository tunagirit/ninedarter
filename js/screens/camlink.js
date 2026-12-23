// v1.2.3 another device as the camera — choosing it, the request on the other device and the page a camera phone shows.
import { html, useState, useEffect, useRef } from '../../vendor/preact-htm.js';
import { useStore, getState, friendPlayer } from '../store.js';
import { t } from '../i18n.js';
import { Icon, Btn, Avatar, EmptyState, openDialog, snack, haptic } from '../ui.js';
import { go } from '../match.js';
import { cloudEnabled } from '../cloud.js';
import { TopBar } from './common.js';
import * as cam from '../cam/engine.js';
import * as remote from '../cam/remote.js';
import { openCamera, cancelWizard } from './camera.js';

const friend = (id) => getState().friends.find((f) => f.id === id);
const peerName = (l) => (l.own ? t('link.otherDevice') : friend(l.peerId)?.name || t('kind.friend'));

// ---------- screen: which camera? ----------
/** Returns 'here' (use this device) or nothing (another device was asked, or cancelled). */
export async function chooseCamera() {
  const st = getState();
  if (remote.link()?.role === 'screen') return void waitForBoard(); // paired, the board is not found yet
  if (!st.account || !cloudEnabled()) return 'here';
  const who = await openDialog((close) => html`
    <div class="headline-s">${t('link.where')}</div>
    <div class="cam-where">
      <button class="list-item" onClick=${() => close('here')}><span class="lead"><${Icon} n="photo_camera" /></span><div class="grow"><div class="title-s">${t('link.here')}</div><div class="meta">${t('link.hereSub')}</div></div></button>
      <button class="list-item" onClick=${() => close(st.account.uid)}><span class="lead"><${Icon} n="phonelink" /></span><div class="grow"><div class="title-s">${t('link.own')}</div><div class="meta">${t('link.ownSub')}</div></div></button>
      <div class="title-s section-title">${t('link.friends')}</div>
      ${st.friends.length ? st.friends.map((f) => html`<button class="list-item" key=${f.id} onClick=${() => close(f.id)}><${Avatar} p=${friendPlayer(f)} /><div class="grow"><div class="title-s ellipsis">${f.name}</div><div class="meta">${t('link.friendSub')}</div></div><${Icon} n="send" /></button>`)
        : html`<div class="body-s muted" style="padding:0 4px">${t('link.noFriends')}</div>`}
    </div>
    <div class="actions"><${Btn} kind="text" onClick=${() => close()}>${t('common.cancel')}<//></div>`);
  if (!who || who === 'here') return who;
  const own = who === st.account.uid, name = own ? t('link.otherDevice') : friend(who)?.name || '';
  let shut = null;
  const waiting = openDialog((close) => { shut = close; return html`
    <div class="icon-head"><${Icon} n="phonelink_ring" size=${32} /></div>
    <div class="headline-s" style="text-align:center">${t('link.sentT')}</div>
    <div class="body-m muted" style="text-align:center">${t(own ? 'link.sentOwn' : 'link.sentFriend', { name })}</div>
    <div class="cam-wait"></div>
    <div class="actions"><${Btn} kind="text" onClick=${() => close('cancel')}>${t('common.cancel')}<//></div>`; });
  let gone = false, over = false;
  waiting.then(() => { if (!over) { gone = true; remote.cancelAsk(); } });
  let r; try { r = await remote.ask(who, () => gone); } catch { r = 'fail'; }
  over = true; shut?.();
  if (gone) return;
  if (r === 'accepted') { haptic(30); return void waitForBoard(); }
  snack(r === 'declined' ? t('link.declined', { name }) : t(r === 'fail' ? 'link.fail' : r === 'timeout' ? 'link.timeout' : 'link.ended'));
}

/** Paired: tell the player what to do on the other phone until the board is found. */
function waitForBoard() {
  return openDialog((close) => {
    const Inner = () => {
      const c = cam.useCam(), l = remote.useLink();
      useEffect(() => { if (c.live) { haptic(40); snack(t('cam.started')); close(true); } else if (!l) close(false); }, [c.live, !l]);
      return html`<div class="icon-head"><${Icon} n=${c.status === 'lost' ? 'sync' : 'center_focus_strong'} size=${32} /></div>
        <div class="headline-s" style="text-align:center">${t(c.status === 'lost' ? 'link.connecting' : 'link.connected')}</div>
        <div class="body-m muted" style="text-align:center">${t(c.status === 'error' ? c.error || 'cam.errOther' : c.status === 'away' ? 'cam.sAway' : 'link.setupS')}</div>
        <div class="cam-wait"></div>
        <div class="actions"><${Btn} kind="text" onClick=${() => { remote.close(); close(false); }}>${t('link.end')}<//><${Btn} kind="tonal" onClick=${() => close(false)}>${t('link.hide')}<//></div>`;
    };
    return html`<${Inner} />`;
  });
}

// ---------- the request on the other device ----------
let asking = null;
export function CamRequests() {
  remote.useLink();
  const q = remote.requests()[0];
  useEffect(() => {
    if (asking && asking.id !== q?.id) { asking.gone = true; asking.close?.(); asking = null; }
    if (!q || asking) return;
    const me = asking = { id: q.id };
    haptic(60);
    const name = q.own ? q.name || t('link.otherDevice') : friend(q.peerId)?.name || '';
    openDialog((close) => { me.close = close; return html`
      ${q.own ? html`<div class="icon-head"><${Icon} n="phonelink_ring" size=${32} /></div>` : html`<div style="align-self:center"><${Avatar} p=${friendPlayer(friend(q.peerId) || { id: q.peerId, name })} size="xl" /></div>`}
      <div class="headline-s" style="text-align:center">${t('link.askT')}</div>
      <div class="body-m muted" style="text-align:center">${t(q.own ? 'link.askOwn' : 'link.askFriend', { name })}</div>
      <div class="actions"><${Btn} kind="text" onClick=${() => close('no')}>${t(q.own ? 'link.notThis' : 'link.decline')}<//><${Btn} kind="filled" icon="photo_camera" onClick=${() => close('yes')}>${t('link.accept')}<//></div>`; })
      .then(async (r) => {
        if (me.gone) return;
        if (r !== 'yes') return remote.decline(q);
        try { if (await remote.accept(q)) go('#/camera'); else snack(t('link.gone')); } catch { snack(t('auth.err.network')); }
      });
  }, [q?.id]);
  useEffect(() => {
    const on = (e) => { snack(t('link.ended')); if (e.detail.role === 'camera') cancelWizard(); };
    addEventListener('nd-cam-closed', on); return () => removeEventListener('nd-cam-closed', on);
  }, []);
  return null;
}

// ---------- the camera phone ----------
export function CameraPage() {
  const st = useStore(), c = cam.useCam(), l = remote.useLink(), on = l?.role === 'camera';
  const view = useRef(null), [tried, setTried] = useState(false);
  useEffect(() => { remote.setWaiting(true); return () => { remote.setWaiting(false); if (remote.link()?.role === 'camera') remote.close(); }; }, []);
  const start = async () => { setTried(false); await openCamera(); setTried(true); };
  useEffect(() => { // paired: open the camera at once
    if (!on) return;
    start();
    const again = () => start();
    addEventListener('nd-cam-recal', again); return () => removeEventListener('nd-cam-recal', again);
  }, [on && l.id]);
  useEffect(() => {
    if (!c.live) return;
    let last = -1;
    const id = setInterval(() => {
      const el = view.current; if (!el || !cam.view || last === cam.viewN || document.hidden) return;
      last = cam.viewN; const w = Math.round(el.getBoundingClientRect().width * Math.min(2, devicePixelRatio || 1)); if (el.width !== w) el.width = el.height = w;
      cam.paint(cam.view, el, { span: 215 });
    }, 300);
    return () => clearInterval(id);
  }, [c.live]);
  if (!st.account) return html`<div class="cam-page"><${TopBar} title=${t('link.page')} back="#/settings" /><${EmptyState} icon="phonelink" title=${t('link.useThis')} text=${t('link.needAccount')}>
    ${cloudEnabled() && html`<${Btn} kind="filled" icon="login" onClick=${() => go('#/profile')}>${t('auth.signIn')}<//>`}<//></div>`;
  if (!on) return html`<div class="cam-page"><${TopBar} title=${t('link.page')} back="#/settings" />
    <${EmptyState} icon="phonelink_ring" title=${t('link.ready')} text=${t('link.readyS')}><div class="cam-wait"></div><//></div>`;
  const status = l.lost ? 'link.connecting' : !c.live ? 'link.setup' : { init: 'cam.sInit', throw: 'link.watching', takeout: 'cam.sTakeout', moved: 'cam.sMoved', error: c.error || 'cam.errOther' }[c.status] || 'cam.sInit';
  return html`<div class="cam-page">
    <${TopBar} title=${t('link.for', { name: peerName(l) })} back=${false} />
    <div class=${'cam-status ' + (l.lost ? 'lost' : c.status)} role="status"><${Icon} n=${l.lost ? 'wifi_off' : c.live ? 'videocam' : 'photo_camera'} /><span class="grow title-s">${t(status)}</span></div>
    ${c.live ? html`<canvas ref=${view} class="cam-page-view"></canvas>` : tried && html`<${Btn} kind="filled" size="m" icon="photo_camera" onClick=${start}>${t('link.setup')}<//>`}
    <div class="body-m muted" style="text-align:center">${t('link.keep')}</div>
    <div class="row" style="justify-content:center;gap:8px">
      ${c.live && html`<${Btn} kind="tonal" icon="tune" onClick=${start}>${t('cam.recal')}<//>`}
      <${Btn} kind="danger" icon="link_off" onClick=${() => remote.close()}>${t('link.end')}<//></div>
  </div>`;
}
