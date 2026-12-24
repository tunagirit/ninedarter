// v1.2.7 online play — the lobby (open matches, own match, invitations) and the parts the game screen shows in an online match.
import { html, useState, useEffect, useRef } from '../../vendor/preact-htm.js';
import { useStore, friendPlayer, update, getState } from '../store.js';
import { t } from '../i18n.js';
import { Icon, IconBtn, Btn, Seg, Switch, Avatar, EmptyState, openDialog, confirmDialog, snack, haptic, fmt1 } from '../ui.js';
import { go } from '../match.js';
import { cloudEnabled, errKey } from '../cloud.js';
import { dartLabel } from '../darts.js';
import { TopBar, Stepper } from './common.js';
import { STARTS, OUTS, CMODES, MAX_LEGS } from '../online/rules.js';
import * as net from '../online/sync.js';
import * as video from '../online/video.js';

export const gameName = (g) => (g.t === 'x01' ? `${g.s} · ${t('online.out.' + g.o)}` : t('cricket.' + g.m)) + ` · ${t('setup.firstTo')} ${g.l} ${t(g.l === 1 ? 'setup.leg' : 'setup.legs')}`;
const fail = (e) => snack(/rate limit/.test(e?.message) ? t('online.slow') : e?.code === '42501' ? t('online.refused') : t(errKey(e)));

/** Said once: strangers, and what the camera sends. */
async function agree() {
  if (getState().settings.onlineOk) return true;
  const ok = await openDialog((close) => html`<div class="icon-head"><${Icon} n="public" size=${32} /></div>
    <div class="headline-s" style="text-align:center">${t('online.okT')}</div>
    <div class="cam-tips">${[['visibility', 'online.ok1'], ['videocam', 'online.ok2'], ['block', 'online.ok3']].map(([i, k]) => html`<div><${Icon} n=${i} /><span class="body-m">${t(k)}</span></div>`)}</div>
    <div class="actions"><${Btn} kind="text" onClick=${() => close(false)}>${t('common.cancel')}<//><${Btn} kind="filled" onClick=${() => close(true)}>${t('online.okB')}<//></div>`);
  if (ok) update((s) => { s.settings.onlineOk = true; });
  return !!ok;
}

// ---------- lobby ----------
export function OnlinePage() {
  const st = useStore(), { hosting, line } = net.useOnline(), me = st.account?.uid;
  const [list, setList] = useState(null), [busy, setBusy] = useState(false), [off, setOff] = useState(false), [back, setBack] = useState(null);
  useEffect(() => {
    if (!me) return; let on = true;
    const load = async () => { if (document.hidden) return; try { const l = await net.lobby(); if (on) { setList(l); setOff(false); } } catch { if (on) setOff(true); } };
    load(); net.running().then((id) => on && setBack(id)).catch(() => {});
    const id = setInterval(load, 5000); return () => { on = false; clearInterval(id); };
  }, [me]);
  const run = async (fn) => { if (busy) return; setBusy(true); try { await fn(); } catch (e) { fail(e); } setBusy(false); };
  const ready = async () => { if (getState().active?.online) { snack(t('online.first')); go('#/game'); return false; } return agree(); };
  const enter = (m) => run(async () => { if (!(await ready())) return; if (m.cam && !(await camAsk())) return; if (!(await net.join(m.id))) { snack(t('online.gone')); setList(await net.lobby()); } });
  const make = (who = null) => run(async () => { if (!(await ready())) return; const g = await setupDialog(who); if (g) await net.host(g.game, g.cam, who?.id || null); });
  const quick = () => run(async () => {
    if (!(await ready())) return;
    for (const m of (await net.lobby()).filter((x) => x.game.t === 'x01' && !x.cam)) if (await net.join(m.id)) return;
    await net.host({ t: 'x01', s: 501, o: 'double', l: 2 }, false);
  });

  if (!me) return html`<div class="screen-enter"><${TopBar} title=${t('arena.online')} back="#/arena" />
    <${EmptyState} icon="public" title=${t('online.needT')} text=${t(cloudEnabled() ? 'online.needS' : 'profile.noCloud')}>${cloudEnabled() && html`<${Btn} kind="filled" icon="login" onClick=${() => go('#/profile')}>${t('auth.signIn')}<//>`}<//></div>`;
  return html`<div class="screen-enter stack">
    <${TopBar} title=${t('arena.online')} back="#/arena"><${IconBtn} icon="block" title=${t('online.blocked')} onClick=${blockedDialog} /><//>
    ${(st.active?.online || back) && html`<div class="card stack online-wait"><div class="title-l">${t('online.running')}</div>
      <${Btn} kind="filled" size="m" icon="play_arrow" onClick=${() => (st.active?.online ? go('#/game') : run(async () => { await net.open(back); setBack(null); }))}>${t('common.continue')}<//></div>`}
    ${hosting ? html`<div class="card stack online-wait"><div class="cam-wait"></div>
        <div class="title-l">${hosting.who ? t('online.askedT', { name: st.friends.find((f) => f.id === hosting.who)?.name || t('online.opponent') }) : t('online.waitT')}</div>
        <div class="body-m muted">${gameName(hosting.game)}${hosting.cam ? ' · ' + t('online.camMust') : ''}</div>
        <div class="body-s muted">${t('online.waitS')}</div>
        <${Btn} kind="tonal" icon="close" onClick=${net.cancelHost}>${t('common.cancel')}<//></div>`
      : !st.active?.online && html`<div class="online-go">
        <button class="arena-card c-primary" disabled=${busy} onClick=${quick}><span class="arena-icon"><${Icon} n="bolt" size=${36} fill /></span><span class="arena-title">${t('online.quick')}</span><span class="arena-sub">${t('online.quickS')}</span></button>
        <button class="arena-card c-tertiary" disabled=${busy} onClick=${() => make()}><span class="arena-icon"><${Icon} n="add" size=${36} /></span><span class="arena-title">${t('online.make')}</span><span class="arena-sub">${t('online.makeS')}</span></button></div>`}
    <div><h2 class="title-m section-title">${t('online.open')}</h2>
      ${off ? html`<div class="body-m muted online-none"><${Icon} n="wifi_off" /> ${t('auth.err.network')}</div>` : !list ? html`<div class="cam-wait"></div>` : !list.length ? html`<div class="body-m muted online-none">${t('online.none')}</div>`
        : html`<div class="list">${list.map((m) => html`<button class="list-item" key=${m.id} disabled=${busy} onClick=${() => enter(m)}><${Avatar} p=${m.player} size="l" />
          <div class="grow" style="min-width:0"><div class="title-m ellipsis">${m.player.name}</div><div class="meta">${gameName(m.game)}${m.cam ? html` · <${Icon} n="videocam" size=${15} /> ${t('online.camMust')}` : ''}</div>
          <div class="meta">${level(m)}</div></div><span class="online-join">${t('online.join')}</span></button>`)}</div>`}</div>
    <div><h2 class="title-m section-title">${t('online.friends')}</h2>
      ${st.friends.length ? html`<div class="list">${st.friends.map((f) => html`<button class="list-item" key=${f.id} disabled=${busy || !!hosting} onClick=${() => make(f)}><${Avatar} p=${friendPlayer(f)} size="l" /><div class="grow title-m ellipsis">${f.name}</div><span class="online-join">${t('online.invite')}</span></button>`)}</div>`
        : html`<div class="body-m muted online-none">${t('online.noFriends')}</div>`}</div>
  </div>`;
}
const level = (m) => { const v = m.game.t === 'x01' ? m.stats.avg : m.stats.mpr; return typeof v === 'number' && v > 0 && v < 200 ? (m.game.t === 'x01' ? '⌀ ' : 'MPR ') + fmt1(v) : t('online.newbie'); };
const camAsk = () => confirmDialog({ title: t('online.camAskT'), text: t('online.camAskS'), ok: t('online.join'), cancel: t('common.cancel'), icon: 'videocam' });

function setupDialog(who) {
  return openDialog((close) => {
    const Inner = () => {
      const last = getState().settings.onlineLast || {}, [g, setG] = useState({ t: 'x01', s: 501, o: 'double', m: 'cricket', l: 2, ...last }), [camera, setCam] = useState(false);
      const set = (p) => setG({ ...g, ...p }), f = (k, el) => html`<div class="field"><span class="label-l">${t(k)}</span>${el}</div>`;
      const ok = () => { update((s) => { s.settings.onlineLast = g; }); close({ cam: camera, game: g.t === 'x01' ? { t: 'x01', s: g.s, o: g.o, l: g.l } : { t: 'cricket', m: g.m, l: g.l } }); };
      return html`<div class="headline-s">${who ? t('online.inviteT', { name: who.name }) : t('online.make')}</div>
        ${f('setup.pickGame', html`<${Seg} value=${g.t} onChange=${(v) => set({ t: v })} options=${[{ value: 'x01', label: 'X01' }, { value: 'cricket', label: t('mode.cricket') }]} />`)}
        ${g.t === 'x01' ? html`${f('online.start', html`<${Seg} value=${g.s} onChange=${(v) => set({ s: v })} options=${STARTS.map((v) => ({ value: v, label: String(v) }))} />`)}
          ${f('online.finish', html`<${Seg} value=${g.o} onChange=${(v) => set({ o: v })} options=${OUTS.map((v) => ({ value: v, label: t('online.out.' + v) }))} />`)}`
          : f('online.kind', html`<${Seg} value=${g.m} onChange=${(v) => set({ m: v })} options=${CMODES.map((v) => ({ value: v, label: t('cricket.' + v) }))} />`)}
        ${f('online.legs', html`<${Stepper} value=${g.l} max=${MAX_LEGS} onChange=${(v) => set({ l: v })} />`)}
        <div class="gs-row"><${Icon} n="videocam" /><div class="grow"><div class="title-s">${t('online.camMust')}</div><div class="body-s muted">${t('online.camMustS')}</div></div><${Switch} checked=${camera} onChange=${setCam} label=${t('online.camMust')} /></div>
        <div class="actions"><${Btn} kind="text" onClick=${() => close(null)}>${t('common.cancel')}<//><${Btn} kind="filled" icon=${who ? 'send' : 'public'} onClick=${ok}>${t(who ? 'online.invite' : 'online.publish')}<//></div>`;
    };
    return html`<${Inner} />`;
  });
}
function blockedDialog() {
  return openDialog((close) => {
    const Inner = () => {
      const [l, setL] = useState(null); useEffect(() => { net.blocked().then(setL).catch(() => setL([])); }, []);
      return html`<div class="headline-s">${t('online.blocked')}</div>
        ${!l ? html`<div class="cam-wait"></div>` : !l.length ? html`<div class="body-m muted">${t('online.noBlocked')}</div>` : l.map((p) => html`<div class="row" key=${p.id}><${Avatar} p=${p} /><span class="grow title-s ellipsis">${p.name}</span><${Btn} kind="text" onClick=${() => net.block(p.id, false).then(() => setL(l.filter((x) => x !== p))).catch(fail)}>${t('online.unblock')}<//></div>`)}
        <div class="actions"><${Btn} kind="filled" onClick=${() => close()}>${t('common.close')}<//></div>`;
    };
    return html`<${Inner} />`;
  });
}

// ---------- invitations, on every screen ----------
let asked = null;
export function OnlineRequests() {
  const { invites } = net.useOnline(), q = invites[0];
  useEffect(() => {
    if (asked && asked.id !== q?.id) { asked.gone = true; asked.close?.(); asked = null; }
    if (!q || asked) return; const me = asked = { id: q.id }; haptic(60);
    openDialog((close) => { me.close = close; return html`<div style="align-self:center"><${Avatar} p=${q.player} size="xl" /></div>
      <div class="headline-s" style="text-align:center">${t('online.callT', { name: q.player.name })}</div>
      <div class="body-m muted" style="text-align:center">${gameName(q.game)}${q.cam ? ' · ' + t('online.camMust') : ''}</div>
      <div class="actions"><${Btn} kind="text" onClick=${() => close('no')}>${t('link.decline')}<//><${Btn} kind="filled" icon="sports_score" onClick=${() => close('yes')}>${t('online.accept')}<//></div>`; })
      .then(async (r) => {
        if (me.gone) return; asked = null;
        if (r !== 'yes') return net.refuse(q.id);
        if (getState().active?.online) { snack(t('online.first')); return net.refuse(q.id); }
        try { if (!(await agree()) || (q.cam && !(await camAsk()))) return net.refuse(q.id); if (!(await net.join(q.id))) snack(t('online.gone')); } catch (e) { fail(e); }
      });
  }, [q?.id]);
  useEffect(() => {
    const on = ({ detail: e }) => { if (e.type === 'declined') snack(t('online.declined')); if (e.type === 'dropped') snack(t('online.dropped')); if (e.type === 'over') { haptic(60); snack(t(!e.win ? 'online.closed' : e.saved ? 'online.leftWin' : 'online.left')); } };
    addEventListener('nd-online', on); return () => removeEventListener('nd-online', on);
  }, []);
  return null;
}

// ---------- in the match ----------
export function useVideo() { const [, r] = useState(0); useEffect(() => { const f = () => r((x) => x + 1); f(); return video.onVideo(f); }, []); return video.videoState(); }
export async function leaveDialog(a) {
  const opp = a.config.players[1 - a.online.me];
  const r = await openDialog((close) => html`<div class="icon-head"><${Icon} n="flag" size=${32} /></div>
    <div class="headline-s" style="text-align:center">${t('online.leaveT')}</div>
    <div class="body-m muted" style="text-align:center">${t(a.actions.length ? 'online.leaveS' : 'online.leaveS0', { name: opp.name })}</div>
    <div class="stack s"><${Btn} kind="filled" icon="play_arrow" onClick=${() => close('stay')}>${t('common.continue')}<//>
      <${Btn} kind="danger" icon="flag" onClick=${() => close('leave')}>${t('online.leaveB')}<//>
      <${Btn} kind="text" icon="block" onClick=${() => close('block')}>${t('online.blockB')}<//></div>`);
  if (r === 'block') { if (!(await confirmDialog({ title: t('online.blockT', { name: opp.name }), text: t('online.blockS'), ok: t('online.block'), cancel: t('common.cancel'), danger: true, icon: 'block' }))) return; try { await net.block(a.online.opp); } catch (e) { return fail(e); } }
  if (r === 'leave' || r === 'block') { go('#/online'); net.giveUp(); }
}

const Play = ({ stream }) => { const v = useRef(null); useEffect(() => { const el = v.current; if (!el) return; el.srcObject = stream; el.play().catch(() => {}); return () => { el.srcObject = null; }; }, [stream]); return html`<video ref=${v} muted playsinline autoplay></video>`; };

/** My camera: what the opponent sees, with a switch to turn it off. */
export async function cameraDialog() {
  if (!video.videoState().mine) await video.shareOn();
  const e = video.videoState().error; if (e) return snack(t(e));
  return openDialog((close) => {
    const Inner = () => { const v = useVideo(), [s, setS] = useState(video.mineStream()); useEffect(() => { const n = video.mineStream(); if (n?.getTracks()[0] !== s?.getTracks()[0]) setS(n); }, [v]);
      return html`<div class="headline-s">${t('online.myCam')}</div><div class="online-video own">${s && html`<${Play} stream=${s} />`}</div>
        <div class="body-m muted">${t('online.myCamS')}</div>
        <div class="actions"><${Btn} kind="text" icon="videocam_off" onClick=${() => { video.shareOff(); close(); }}>${t('online.camOff')}<//><${Btn} kind="filled" icon="check" onClick=${() => close()}>${t('common.ok')}<//></div>`; };
    return html`<${Inner} />`;
  });
}

/** Strip under the title: is the opponent there, and my camera. */
export function OnlineBar({ a }) {
  const { line } = net.useOnline(), v = useVideo(), opp = a.config.players[1 - a.online.me], away = line?.away || 0;
  useEffect(() => { net.follow(); }, []);
  useEffect(() => { if (line) video.attach(a.online.cam); }, [line]);
  const bad = line && !line.ok ? 'me' : away > 25 ? 'opp' : null, out = a.online.out.length;
  return html`<div class=${'online-bar' + (bad ? ' bad' : '')} role="status"><${Icon} n=${bad ? 'wifi_off' : out ? 'sync' : 'public'} size=${18} />
    <span class="grow ellipsis body-m">${bad === 'me' ? t('online.meOff') : bad ? t('online.oppOff', { name: opp.name, n: away < 90 ? away + ' ' + t('online.sec') : Math.round(away / 60) + ' ' + t('online.min') }) : t('online.with', { name: opp.name })}</span>
    ${bad === 'opp' && away > 120 && html`<${Btn} kind="filled" size="xs" onClick=${() => net.claim().catch(fail)}>${t('online.claim')}<//>`}
    <button class=${'btn xs ' + (v.mine ? 'filled' : 'tonal')} aria-pressed=${v.mine} onClick=${cameraDialog}><${Icon} n=${v.mine ? 'videocam' : 'videocam_off'} size=${18} fill=${v.mine} /> ${t('online.show')}</button></div>`;
}

/** The input area while the opponent throws: the board, the darts so far. */
export function OppTurn({ a, pl, done }) {
  const { line } = net.useOnline(), v = useVideo(), darts = line?.darts || [];
  return html`<div class="online-turn">
    <div class="entry botmsg" style="justify-content:center;gap:12px"><${Avatar} p=${pl} spin /><span class="title-m">${t(done ? 'online.saving' : 'game.throwing', { name: pl.name })}</span></div>
    ${!done && html`${v.stream || v.pic ? html`<div class="online-video">${v.stream ? html`<${Play} stream=${v.stream} />` : html`<img src=${v.pic} alt="" />`}<${IconBtn} icon="visibility_off" kind="tonal" title=${t('online.hide')} onClick=${() => video.setWatch(false)} /></div>`
      : v.theirs && !v.watch ? html`<${Btn} kind="tonal" size="m" icon="visibility" onClick=${() => video.setWatch(true)}>${t('online.watch', { name: pl.name })}<//>`
      : v.theirs ? html`<div class="online-video wait"><div class="cam-wait"></div></div>` : null}
    <div class="dart-slots">${[0, 1, 2].map((i) => html`<div class=${'slot' + (darts[i] ? ' filled' : i === darts.length ? ' next' : '')}>${darts[i] ? (darts[i].n ? dartLabel(darts[i]) : t('game.miss')) : html`<${Icon} n="arrow_upward" size=${18} />`}</div>`)}</div>`}
  </div>`;
}
/** Camera match: without my camera I cannot enter a score. */
export const NeedCam = () => html`<div class="online-turn"><${EmptyState} icon="videocam" title=${t('online.needCamT')} text=${t('online.needCamS')}><${Btn} kind="filled" size="m" icon="videocam" onClick=${cameraDialog}>${t('online.camOn')}<//><//></div>`;
