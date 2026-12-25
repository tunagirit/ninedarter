import { html, useState, useEffect, useMemo, useRef } from '../../vendor/preact-htm.js';
import { useStore, update } from '../store.js';
import { t } from '../i18n.js';
import { Icon, IconBtn, Btn, Seg, Switch, Avatar, Wavy, Shape, openDialog, snack, haptic, confetti, fmt1 } from '../ui.js';
import { pushAction, undo, go, abandonMatch, pauseActive } from '../match.js';
import * as X01 from '../engines/x01.js';
import * as CR from '../engines/cricket.js';
import { atc as ATC, bobs as BOBS, checkout as CK, c121 as C121, doubles as DBL, shanghai as SHA } from '../engines/training.js';
import { sideName, isTeamGame } from '../teams.js';
import { isValidVisitScore, minCheckoutDarts, checkoutRoute, evaluateDarts, dartLabel, isOneDartFinish } from '../darts.js';
import { callScore, callRequire, speak } from '../voice.js';
import { inApp } from '../native.js';
import { modeName } from './common.js';
import { StatsTable } from './statstable.js';
import { CamButton, leaveGame, useCamera } from './camera.js';
import { gameOpen } from '../cam/remote.js';
import { OnlineBar, OppTurn, NeedCam, leaveDialog, useVideo } from './online.js';
import { online, canUndo } from '../online/sync.js';

export function Game() {
  const st = useStore();
  const a = st.active;
  useEffect(() => { gameOpen(true); return leaveGame; }, []); // leaving the match switches the camera off (v1.2.3: another device stays paired)
  // the opponent's visits are announced like my own
  useEffect(() => {
    if (!a?.online) return;
    const on = ({ detail: e }) => { if (e.type === 'visit') afterPush(a, e.state); if (e.type === 'undo') snack(t('online.undone', { name: a.config.players[1 - a.online.me].name })); };
    addEventListener('nd-online', on); return () => removeEventListener('nd-online', on);
  }, [a?.id]);
  if (!a) return null;
  if (a.type === 'x01') return html`<${X01Game} a=${a} />`;
  if (a.type === 'cricket') return html`<${CricketGame} a=${a} />`;
  if (a.type === 'atc') return html`<${AtcGame} a=${a} />`;
  if (a.type === 'bobs27') return html`<${BobsGame} a=${a} />`;
  if (a.type === 'checkout') return html`<${CheckoutGame} a=${a} />`;
  if (a.type === 'c121') return html`<${C121Game} a=${a} />`;
  if (a.type === 'doubles') return html`<${DoublesGame} a=${a} />`;
  if (a.type === 'shanghai') return html`<${ShanghaiGame} a=${a} />`;
  return null;
}

// ---------- shared pieces ----------
/** v1.2.7 online: what this player may do now. wait: the opponent throws (or the last visit is still on its way); need: camera match without a camera */
function useOnlineTurn(a, s, darts) {
  const v = useVideo(), o = a.online, wait = !!o && (s.finished || s.current !== o.me), need = !!o && !wait && o.cam && !v.mine;
  useEffect(() => { if (o && !wait) online().line?.live(darts); }, [darts, wait]);
  return { wait, need, block: wait || need, panel: wait ? html`<${OppTurn} a=${a} pl=${a.config.players[s.finished ? o.me : s.current]} done=${s.finished} />` : need ? html`<${NeedCam} />` : null };
}
async function exitDialog() {
  const r = await openDialog((close) => html`
    <div class="icon-head"><${Icon} n="pause_circle" size=${32} /></div>
    <div class="headline-s" style="text-align:center">${t('game.pauseTitle')}</div>
    <div class="body-m muted" style="text-align:center">${t('game.pauseText')}</div>
    <div class="stack s">
      <${Btn} kind="filled" icon="play_arrow" onClick=${() => close('stay')}>${t('common.continue')}<//>
      <${Btn} kind="tonal" icon="home" onClick=${() => close('later')}>${t('game.later')}<//>
      <${Btn} kind="danger" icon="delete" onClick=${() => close('abandon')}>${t('game.abandon')}<//>
    </div>`);
  if (r === 'later') { pauseActive(); go('#/'); snack(t('game.pausedSaved')); }
  if (r === 'abandon') { abandonMatch(); go('#/'); }
}

function GameTop({ a, sub, children, menu = {} }) {
  return html`<div class="game-top">
    <${IconBtn} icon="close" title=${t('common.close')} onClick=${() => (a.online ? leaveDialog(a) : exitDialog())} />
    <div class="info"><div class="title-m">${modeName(a.type, a.config)}</div>${sub && html`<div class="body-s muted">${sub}</div>`}</div>
    <${IconBtn} icon="undo" title=${t('game.undo')} disabled=${a.online ? !canUndo(a) : !a.actions.length} onClick=${() => { haptic(15); if (undo()) snack(t('game.undone')); }} />
    ${children}
    ${a.type !== 'c121' && html`<${CamButton} />`}
    <${IconBtn} icon="tune" title=${t('game.settings')} onClick=${() => gameSettingsDialog(a, menu)} />
  </div>${a.online && html`<${OnlineBar} a=${a} />`}`;
}

/** v1.1.1 in-game quick settings: caller, vibration, input mode and the game's own options. */
function gameSettingsDialog(a, menu) {
  const hasBots = a.config.players.some((p) => p.bot);
  return openDialog((close) => {
    const Inner = () => {
      const s = useStore().settings;
      const set = (k, v) => update((x) => { x.settings[k] = v; });
      const callerLevel = s.caller === false ? 'off' : s.callerLevel || 'all';
      const row = (icon, title, sub, control) => html`<div class="gs-row"><${Icon} n=${icon} /><div class="grow"><div class="title-s">${title}</div>${sub && html`<div class="body-s muted">${sub}</div>`}</div>${control}</div>`;
      return html`<div class="row between"><div class="headline-s">${t('game.settings')}</div><${IconBtn} icon="close" title=${t('common.close')} onClick=${() => close()} /></div>
        <div class="field"><span class="label-l"><${Icon} n="record_voice_over" size=${18} /> ${t('settings.caller')}</span>
          <${Seg} value=${callerLevel} onChange=${(v) => update((x) => { x.settings.caller = v !== 'off'; if (v !== 'off') x.settings.callerLevel = v; })}
            options=${[{ value: 'all', label: t('gs.callAll') }, { value: 'big', label: t('gs.callBig') }, { value: 'off', label: t('gs.callOff') }]} />
          <span class="body-s muted">${t(callerLevel === 'big' ? 'gs.callBigSub' : callerLevel === 'off' ? 'gs.callOffSub' : 'gs.callAllSub')}</span></div>
        ${menu.kind === 'x01' && html`<div class="field"><span class="label-l"><${Icon} n="dialpad" size=${18} /> ${t('game.inputMode')}</span>
          <${Seg} value=${s.inputMode} onChange=${(v) => set('inputMode', v)} options=${[{ value: 'keypad', label: t('settings.keypad') }, { value: 'darts', label: t('settings.perDart') }, { value: 'keyboard', label: t('settings.keyboard') }]} /></div>`}
        ${menu.kind === 'cricket' && !menu.canBoard && hasBots && html`<div class="body-s muted"><${Icon} n="info" size=${16} /> ${t('gs.boardNoBots')}</div>`}
        ${menu.kind === 'cricket' && menu.canBoard && html`<div class="field"><span class="label-l"><${Icon} n="touch_app" size=${18} /> ${t('game.inputMode')}</span>
          <${Seg} value=${s.cricketInput === 'board' ? 'board' : 'darts'} onChange=${(v) => set('cricketInput', v)} options=${[{ value: 'darts', label: t('gs.inputPad') }, { value: 'board', label: t('gs.inputBoard') }]} /></div>`}
        <div class="list">
          ${row('vibration', t('settings.vibrate'), null, html`<${Switch} checked=${s.vibrate} onChange=${(v) => set('vibrate', v)} label=${t('settings.vibrate')} />`)}
          ${row('light_mode', t('gs.keepAwake'), t(inApp || 'wakeLock' in navigator ? 'gs.keepAwakeSub' : 'gs.keepAwakeNo'), html`<${Switch} checked=${s.keepAwake !== false} onChange=${(v) => set('keepAwake', v)} label=${t('gs.keepAwake')} />`)}
          ${menu.kind === 'x01' && row('lightbulb', t('settings.hints'), t('settings.hintsSub'), html`<${Switch} checked=${s.hints} onChange=${(v) => set('hints', v)} label=${t('settings.hints')} />`)}
          ${menu.kind === 'x01' && row('ads_click', t('settings.askDoubles'), t('settings.askDoublesSub'), html`<${Switch} checked=${s.askDoubles} onChange=${(v) => set('askDoubles', v)} label=${t('settings.askDoubles')} />`)}
        </div>
        ${hasBots && html`<div class="field"><span class="label-l"><${Icon} n="speed" size=${18} /> ${t('settings.botSpeed')}</span>
          <${Seg} size="s" value=${s.botSpeed} onChange=${(v) => set('botSpeed', v)} options=${[{ value: 1600, label: t('settings.slow') }, { value: 900, label: t('settings.normal') }, { value: 300, label: t('settings.fast') }]} /></div>`}`;
    };
    return html`<${Inner} />`;
  });
}

function useBot(a, s, makeAction) {
  const speed = useStore().settings.botSpeed;
  const pl = a.config.players[s.current];
  useEffect(() => {
    if (!pl?.bot || s.finished) return;
    const id = setTimeout(() => { const act = makeAction(); if (act) afterPush(a, pushAction(act)); }, speed);
    return () => clearTimeout(id);
  }, [a.actions.length, s.current, s.finished]);
}

function lastVisit(ns) {
  if (ns.event && ns.legs?.length) return ns.legs[ns.legs.length - 1].visits.at(-1);
  return ns.visits?.at(-1);
}

function afterPush(a, ns) {
  if (!ns) return;
  const pl = a.config.players;
  if (a.type === 'x01') {
    const v = lastVisit(ns);
    if (v && !ns.lastBull) callScore(v.score, { bust: v.bust, checkout: v.checkout });
    if (!ns.event && !ns.finished && !ns.bulloff) {
      const rem = ns.remaining[ns.side];
      if (rem <= 170 && checkoutRoute(rem, 3, a.config.out) && !pl[ns.current].bot) callRequire(rem);
    }
  }
  if (ns.event?.type === 'bulloff' || ns.event?.type === 'bulloffTie') { snack(t(ns.event.type === 'bulloff' ? 'game.bulloffStart' : 'game.bulloffTie')); haptic(40); return; }
  if (ns.event) {
    const name = sideName(a.config, ns.event.side ?? ns.event.p);
    if (ns.event.type === 'match') { confetti(); if (a.type !== 'x01') speak(ns.tie ? t('result.draw') : t('game.matchWon', { name })); }
    else { snack(t(ns.event.type === 'set' ? 'game.setWon' : ns.event.bulloff ? 'game.bulloffWon' : 'game.legWon', { name })); haptic(40); }
  }
}

const doubleOpts = (from, to) => Array.from({ length: to - from + 1 }, (_, i) => ({ value: from + i, label: String(from + i), icon: false }));

function checkoutDialog(minD, askDbl) {
  return openDialog((close) => {
    const Inner = () => {
      const [used, setUsed] = useState(minD === 3 ? 3 : minD);
      const [dbl, setDbl] = useState(1);
      return html`<div class="icon-head"><${Icon} n="celebration" size=${32} /></div>
        <div class="headline-s" style="text-align:center">${t('game.checkoutQ')}</div>
        <div class="field"><span class="label-l">${t('game.dartsUsed')}</span><${Seg} value=${used} onChange=${(v) => { setUsed(v); if (dbl > v) setDbl(v); }} options=${doubleOpts(minD, 3)} /></div>
        ${askDbl && html`<div class="field"><span class="label-l">${t('game.dartsAtDouble')}</span><${Seg} value=${dbl} onChange=${setDbl} options=${doubleOpts(1, used)} /></div>`}
        <div class="actions"><${Btn} kind="text" onClick=${() => close(null)}>${t('common.cancel')}<//><${Btn} kind="filled" icon="check" onClick=${() => close({ used, dbl })}>${t('common.ok')}<//></div>`;
    };
    return html`<${Inner} />`;
  });
}

function doubleDialog() {
  return openDialog((close) => html`
    <div class="headline-s">${t('game.dartsAtDoubleQ')}</div>
    <div class="grid" style="grid-template-columns:repeat(4,1fr)">
      ${[0, 1, 2, 3].map((n) => html`<button class="key" onClick=${() => close(n)}>${n}</button>`)}
    </div>
    <div class="actions"><${Btn} kind="text" onClick=${() => close(null)}>${t('common.cancel')}<//></div>`);
}

function DartSlots({ darts, labels }) {
  return html`<div class="dart-slots">${[0, 1, 2].map((i) => html`<div class=${'slot' + (darts[i] !== undefined ? ' filled' : i === darts.length ? ' next' : '')}>${darts[i] !== undefined ? labels(darts[i]) : html`<${Icon} n="arrow_upward" size=${18} />`}</div>`)}</div>`;
}

function useLock() {
  const [locked, setLocked] = useState(false);
  return [locked, (fn, ms = 380) => { setLocked(true); setTimeout(() => { setLocked(false); fn(); }, ms); }];
}

// ====================== X01 ======================
/** Header of a side card: one avatar + name, or the team's members with the current thrower highlighted. */
function SideHead({ config, side, s, activeSide }) {
  const members = s.sides[side].map((i) => ({ i, p: config.players[i] }));
  if (!isTeamGame(config)) {
    const p = members[0].p;
    return html`<${Avatar} p=${p} spin=${activeSide && p.bot} round=${!activeSide} /><span class="title-m grow ellipsis">${p.name}</span>`;
  }
  return html`<div class="grow" style="min-width:0">
    <div class="label-l">${sideName(config, side)}</div>
    <div class="team-members">${members.map(({ i, p }) => html`<span class=${'tm' + (activeSide && i === s.current ? ' on' : '')}><${Avatar} p=${p} spin=${activeSide && i === s.current && p.bot} round=${!(activeSide && i === s.current)} /><span class="ellipsis">${p.name}</span></span>`)}</div>
  </div>`;
}

function X01Game({ a }) {
  const st = useStore();
  const set = st.settings;
  const { config } = a;
  const s = useMemo(() => X01.compute(config, a.actions), [a.actions]);
  const mstats = useMemo(() => X01.stats(s, config), [s]);
  const [typed, setMode] = useState(set.inputMode);
  const [entry, setEntry] = useState('');
  const [err, setErr] = useState(false);
  const [manual, setPending] = useState([]);
  const [mult, setMult] = useState(1);
  const [locked, lock] = useLock();
  const cur = s.current;
  const side = s.side;
  const pl = config.players[cur];
  const vid = useVideo(), theirs = !!a.online && (s.finished || cur !== a.online.me);
  const isBot = !!pl.bot || theirs || (!!a.online?.cam && !vid.mine); // not my turn (bot, online opponent)
  const before = s.remaining[side];
  // v1.2.1: the camera enters darts one by one, like the dart pad
  const cam = useCamera({ a, skip: isBot || s.finished, bull: s.bulloff ? (v) => bullOff(v) : null,
    done: (ds) => { const e = evaluateDarts(before, ds, s.rules, s.opened[side]); return ds.length >= 3 || e.bust || e.checkout; }, submit: (ds) => submit({ darts: ds }) });
  const mode = cam.on ? 'camera' : typed, pending = cam.on ? cam.darts : manual, perDart = mode === 'darts' || cam.on;
  const net = useOnlineTurn(a, s, pending);

  useBot(a, s, () => X01.botAction(s, config));
  useEffect(() => { setPending([]); setEntry(''); setMult(1); }, [a.actions.length]);
  useEffect(() => { if (set.inputMode !== typed) { setMode(set.inputMode); setPending([]); setEntry(''); setMult(1); } }, [set.inputMode]);

  const fail = () => { setErr(true); haptic(60); setTimeout(() => setErr(false), 400); };
  const submit = (action) => afterPush(a, pushAction(action));
  const bullOff = (v) => { if (isBot || locked) return; haptic(12); lock(() => submit({ bull: v }), 120); };

  const ok = async (quickScore) => {
    if (isBot || s.finished || s.bulloff) return;
    const score = typeof quickScore === 'number' ? quickScore : entry === '' ? 0 : parseInt(entry, 10);
    if (!isValidVisitScore(score)) return fail();
    const after = before - score;
    haptic(12);
    if (after === 0) {
      const minD = minCheckoutDarts(before, config.out);
      if (!minD) return fail();
      const askDbl = set.askDoubles && config.out !== 'straight';
      let res = { used: 3, dbl: 1 };
      if (minD < 3 || askDbl) { res = await checkoutDialog(minD, askDbl); if (!res) return; }
      submit({ score, dartsUsed: res.used, dbl: askDbl ? res.dbl : 0 }); // not asked -> no double data (keeps checkout % honest)
    } else {
      let dbl = 0;
      // darts at a double were possible when starting on a finish, or when the visit ended on one (e.g. 81: T19 leaves 24, then D12 missed)
      const couldDouble = before <= 50 || (before <= 170 && isOneDartFinish(after, config.out));
      if (set.askDoubles && config.out !== 'straight' && couldDouble && before >= 2 && s.opened[side]) {
        const r = await doubleDialog(); if (r == null) return; dbl = r;
      }
      submit({ score, dbl });
    }
    setEntry('');
  };

  const press = (k) => {
    if (isBot || locked) return;
    haptic(6);
    if (k === 'del') return setEntry(entry.slice(0, -1));
    const next = (entry + k).replace(/^0+(?=\d)/, '');
    if (+next > 180) return fail();
    setEntry(next);
  };

  // v1.1.6 keyboard mode: type the score with the device keyboard; never more than 180
  const kbRef = useRef(null);
  const entryRef = useRef(entry); entryRef.current = entry; // last accepted value, also between quick keystrokes
  const onKbInput = (e) => {
    const v = e.target.value.replace(/\D/g, '').replace(/^0+(?=\d)/, '');
    if (+v > 180) { e.target.value = entryRef.current; return fail(); }
    if (v !== e.target.value) e.target.value = v;
    entryRef.current = v;
    setEntry(v);
  };
  useEffect(() => { if (mode === 'keyboard' && !isBot && !document.querySelector('.scrim')) kbRef.current?.focus(); }, [mode, a.actions.length, isBot]);
  // keyboard input
  const okRef = useRef(ok); okRef.current = ok;
  const pressRef = useRef(press); pressRef.current = press;
  useEffect(() => {
    const onKey = (e) => {
      if (document.querySelector('.scrim') || (mode !== 'keypad' && mode !== 'keyboard')) return;
      if (e.target?.closest?.('.kb-bar')) return; // the keyboard-mode field handles its own typing
      if (/^[0-9]$/.test(e.key)) pressRef.current(e.key);
      else if (e.key === 'Backspace') pressRef.current('del');
      else if (e.key === 'Enter') okRef.current();
    };
    addEventListener('keydown', onKey); return () => removeEventListener('keydown', onKey);
  }, [mode]);

  // dart-by-dart input
  const ev = pending.length ? evaluateDarts(before, pending, s.rules, s.opened[side]) : null;
  const liveRem = ev && !ev.bust ? before - ev.score : before;
  const addDart = (n) => {
    if (isBot || locked || pending.length >= 3) return;
    haptic(8);
    const d = { n, m: n === 0 ? 1 : n === 25 ? Math.min(mult, 2) : mult };
    const np = [...pending, d];
    setPending(np); setMult(1);
    const e2 = evaluateDarts(before, np, s.rules, s.opened[side]);
    if (e2.bust || e2.checkout || np.length === 3) lock(() => submit({ darts: np }), e2.bust || e2.checkout ? 600 : 350);
  };

  const dartsLeft = perDart ? 3 - pending.length : 3;
  const bo = s.bulloff;
  const roundTxt = config.rounds ? ` · ${t('game.round')} ${bo ? config.rounds : Math.min(X01.roundsDone(s) + 1, config.rounds)}/${config.rounds}` : '';
  const sub = (config.sets ? `${t('game.set')} ${s.set} · ${t('game.leg')} ${s.leg}` : `${t('game.leg')} ${s.leg}`) + roundTxt + (bo ? ` · ${t('game.bulloff')}` : isTeamGame(config) ? ` · ${t('game.throwing', { name: pl.name })}` : '');
  const many = s.n > 2;

  return html`<div class="game">
    <${GameTop} a=${a} sub=${sub} menu=${{ kind: 'x01' }}>
      <${IconBtn} icon="leaderboard" title=${t('game.liveStats')} onClick=${() => openDialog((close) => html`<div class="headline-s">${t('game.liveStats')}</div><${StatsTable} type="x01" players=${config.players} stats=${mstats} /><div class="actions"><${Btn} kind="filled" onClick=${() => close()}>${t('common.close')}<//></div>`)} />
    <//>
    <div class="game-body">
      <div class=${'players' + (many ? ' many' : '')}>
        ${s.sides.map((_, i) => {
          const active = i === side && !s.finished;
          const rem = active && perDart ? liveRem : s.remaining[i];
          const route = active && !bo && set.hints && rem <= 170 ? checkoutRoute(rem, dartsLeft, config.out) : null;
          const myVisits = s.visits.filter((v) => v.s === i);
          const lastV = myVisits.at(-1);
          return html`<div class=${'pcard' + (active ? ' active' : '')} key=${'side' + i}>
            <span class="turn-dot"></span>
            <div class="pname"><${SideHead} config=${config} side=${i} s=${s} activeSide=${active} />
              <div class="legs">${config.sets && html`<span class="pip" title=${t('setup.sets')}>${s.setsWon[i]}</span>`}<span class="pip" title=${t('setup.legs')}>${s.legsWon[i]}</span></div>
            </div>
            <div class="rem" key=${rem}><span class="bump" style="display:inline-block">${rem}</span></div>
            <div class="sub"><span>⌀ ${fmt1(X01.sideMatchAvg(s, i))}</span><span>${t('game.dartsN', { n: X01.sideDarts(s, i) })}</span>${lastV && html`<span>${t('game.last')}: ${lastV.bust ? t('game.bust') : lastV.score}</span>`}</div>
            ${bo && html`<div class="bo-throw"><${Icon} n="adjust" size=${18} /> ${t('game.bulloff')}: <b>${i in bo.throws ? bullValLabel(bo.throws[i]) : bo.order.includes(i) ? '…' : '–'}</b></div>`}
            ${route ? html`<div class="hint" style=${`--hn:${route.length}`}>${route.map((d) => html`<b>${dartLabel(d)}</b>`)}</div>` : !many && html`<div class="visits">${myVisits.slice(-6).map((v) => html`<span class=${v.bust ? 'bust' : v.score >= 100 ? 'hi' : ''}>${v.bust ? '✕' : v.score}</span>`)}</div>`}
          </div>`;
        })}
      </div>

      <div class=${'input-panel' + (pl.bot && !s.finished ? ' waiting' : '')}>
        ${net.block ? net.panel : null}${pl.bot && !s.finished ? html`<div class="entry botmsg" style="justify-content:center;gap:12px"><${Avatar} p=${pl} spin /><span class="title-m">${t('game.botThinking', { name: pl.name })}</span></div>` : null}
        ${net.block ? null : bo ? (!isBot && html`<div class="bulloff-head"><div class="title-l">${t('game.bulloff')} · ${pl.name}</div><div class="body-s muted">${t('game.bulloffSub')}</div></div>
          <div class="dartpad bulloff-pad">
            <button class="alt" onClick=${() => bullOff(0)}>${t('game.bullMiss')}</button>
            <button class="b" onClick=${() => bullOff(25)}>Bull</button>
            <button class="b red" onClick=${() => bullOff(50)}>${t('game.redBull')}</button>
            ${cam.panel}
          </div>`) : cam.on ? cam.panel : mode === 'keyboard' ? html`
          <div class="quick">${[26, 45, 60, 81, 100, 140, 180].map((q) => html`<button disabled=${isBot || q > before} onClick=${() => { if (!isBot && !locked) ok(q); }}>${q}</button>`)}</div>
          <form class="kb-bar" onSubmit=${(e) => { e.preventDefault(); ok(); }}>
            <input ref=${kbRef} id="kb-score" class=${'kb-input' + (err ? ' err' : '')} type="text" inputmode="numeric" pattern="[0-9]*" enterkeyhint="done" autocomplete="off" maxlength="3"
              placeholder=${t('game.typeScore')} aria-label=${t('game.typeScore')} value=${entry} disabled=${isBot} onInput=${onKbInput} />
            ${entry !== '' && before - +entry >= 0 && html`<span class="kb-rest">→ ${before - +entry}</span>`}
            <button type="submit" class="key ok kb-ok" disabled=${isBot} aria-label="OK">${entry === '' ? html`<span class="label-l">${t('game.noScore')}</span>` : html`<${Icon} n="check" size=${28} />`}</button>
          </form>` : mode === 'keypad' ? html`
          <div class="entry"><span class=${'value' + (entry === '' ? ' placeholder' : '') + (err ? ' err' : '')}>${entry === '' ? t('game.enterScore') : entry}</span>
            ${entry !== '' && before - +entry >= 0 && html`<span class="body-m muted">→ ${before - +entry}</span>`}
          </div>
          <div class="quick">${[26, 45, 60, 81, 100, 140, 180].map((q) => html`<button disabled=${isBot || q > before} onClick=${() => { if (!isBot && !locked) ok(q); }}>${q}</button>`)}</div>
          <div class="keypad">
            ${['1', '2', '3', '4', '5', '6', '7', '8', '9'].map((k) => html`<button class="key" onClick=${() => press(k)}>${k}</button>`)}
            <button class="key alt" onClick=${() => press('del')} aria-label=${t('game.delete')}><${Icon} n="backspace" /></button>
            <button class="key" onClick=${() => press('0')}>0</button>
            <button class="key ok" onClick=${() => ok()} aria-label="OK" disabled=${isBot}>${entry === '' ? html`<span class="label-l">${t('game.noScore')}</span>` : html`<${Icon} n="check" size=${32} />`}</button>
          </div>` : html`
          <${DartSlots} darts=${pending} labels=${dartLabel} />
          <${Seg} value=${mult} onChange=${setMult} options=${[{ value: 1, label: t('game.single') }, { value: 2, label: t('game.double') }, { value: 3, label: t('game.treble') }]} />
          <div class=${'dartpad m' + mult}>
            ${Array.from({ length: 20 }, (_, i) => i + 1).map((n) => html`<button class="n" onClick=${() => addDart(n)}>${n}</button>`)}
            <button class="n" onClick=${() => addDart(25)} disabled=${mult === 3}>${mult === 2 ? 'Bull' : '25'}</button>
            <button onClick=${() => addDart(0)}>${t('game.miss')}</button>
            <button class="wide alt" onClick=${() => setPending(pending.slice(0, -1))} disabled=${!pending.length}><${Icon} n="backspace" /></button>
            <button class="go" onClick=${() => pending.length && lock(() => submit({ darts: pending }), 10)} disabled=${!pending.length}><${Icon} n="check" /></button>
          </div>`}
      </div>
    </div>
  </div>`;
}

// ====================== Cricket ======================
function Mark({ n }) {
  if (!n) return null;
  return html`<svg class="mark" viewBox="0 0 28 28" aria-label=${n}>
    <path d="M7 21 L21 7" />${n >= 2 && html`<path d="M7 7 L21 21" />`}${n >= 3 && html`<circle cx="14" cy="14" r="11" />`}
  </svg>`;
}
const keyLabel = (x) => (x === 25 ? 'Bull' : x === 'H' ? 'House' : x);
const bullValLabel = (v) => (v === 50 ? t('game.redBull') : v === 25 ? 'Bull' : v === 0 ? t('game.bullMiss') : '');

/** Fullboard double/treble choice: number marks or one mark on the Double/Triple bed. */
function bedChoiceDialog(d) {
  const bedName = t(d.m === 2 ? 'game.double' : 'game.treble');
  return openDialog((close) => html`<div class="icon-head"><${Icon} n="call_split" size=${32} /></div>
    <div class="headline-s" style="text-align:center">${(d.m === 3 ? 'T' : 'D') + d.n}</div>
    <div class="body-m muted" style="text-align:center">${t('fb.choiceQ', { n: d.n, m: d.m, bed: bedName })}</div>
    <div class="bed-choice">
      <button class="key ok" onClick=${() => close('num')}><span class="big">${d.n}</span><span>${t('fb.toNumber', { m: d.m })}</span></button>
      <button class="key alt" onClick=${() => close('bed')}><span class="big">${d.m === 3 ? 'T' : 'D'}</span><span>${t('fb.toBed', { bed: bedName })}</span></button>
    </div>
    <div class="actions"><${Btn} kind="text" onClick=${() => close(null)}>${t('common.cancel')}<//></div>`);
}

function CricketGame({ a }) {
  const { config } = a;
  const s = useMemo(() => CR.compute(config, a.actions), [a.actions]);
  const [manual, setPending] = useState([]);
  const [mult, setMult] = useState(1);
  const [locked, lock] = useLock();
  const cur = s.current, side = s.side, pl = config.players[cur];
  const vid = useVideo(), isBot = !!pl.bot || (!!a.online && (s.finished || cur !== a.online.me || (a.online.cam && !vid.mine)));
  const cam = useCamera({ a, skip: isBot || s.finished, bull: s.bulloff ? (v) => bullOff(v) : null, done: (ds) => ds.length >= 3 || !!CR.preview(config, a.actions, ds).legOver, submit: (ds) => submit(ds),
    ask: s.mode !== 'fullboard' ? null : async (d) => { if (!CR.needsBedChoice(s, d)) return d; const c = await bedChoiceDialog(d); return { ...d, bed: c === 'bed' }; } });
  const pending = cam.on ? cam.darts : manual;
  const net = useOnlineTurn(a, s, pending);
  const view = useMemo(() => (pending.length ? CR.preview(config, a.actions, pending) : s), [s, pending]);
  useBot(a, s, () => CR.botAction(s, config, a.actions));
  useEffect(() => { setPending([]); setMult(1); }, [a.actions.length]);
  const submit = (darts) => afterPush(a, pushAction({ darts }));
  const bo = s.bulloff;

  const [asking, setAsking] = useState(false);
  /** fixedM: the Bull / Red Bull keys ignore the Single/Double/Triple selector. */
  const addDart = async (n, fixedM) => {
    if (isBot || locked || asking || pending.length >= 3) return;
    haptic(8);
    const d = { n, m: fixedM || (n === 0 ? 1 : n === 25 ? Math.min(mult, 2) : mult) };
    if (!fixedM) setMult(1);
    if (CR.needsBedChoice(s, d)) {
      // Fullboard: ask whether the double/treble counts as number marks or one bed mark
      setAsking(true);
      const choice = await bedChoiceDialog(d);
      setAsking(false);
      if (choice == null) return;
      if (choice === 'bed') d.bed = true;
    }
    const np = [...pending, d];
    setPending(np);
    const pv = CR.preview(config, a.actions, np);
    if (pv.legOver || np.length === 3) lock(() => submit(np), pv.legOver ? 600 : 350);
  };
  const bullOff = (v) => { if (isBot || locked) return; haptic(12); lock(() => afterPush(a, pushAction({ bull: v })), 120); };
  // v1.0.8: "board" input = tap the marks straight onto the scoreboard (numbers in the middle, players left/right)
  const set = useStore().settings;
  // v1.1.5b: tapping the board is always free (no turns), so it is offered only without bots (bots need turns)
  const hasBots = config.players.some((p) => p.bot);
  const canBoard = s.mode !== 'fullboard' && !hasBots && !a.online;
  const boardMode = canBoard && set.cricketInput === 'board' && !cam.on;
  // no bots -> free tapping without turns; with bots -> tap your marks on your turn, then Enter
  const freeTap = boardMode;
  // teams (free tapping): who gets the marks of each side, for the stats; tap a member avatar to switch
  // (v1.1.9: free tapping has no turns and no per-player choice; marks count for the team)
  const pendRef = useRef(pending); pendRef.current = pending;
  useEffect(() => { setPending([]); setMult(1); }, [set.cricketInput]);
  const toggleInput = () => { haptic(10); setPending([]); setMult(1); update((x) => { x.settings.cricketInput = boardMode ? 'darts' : 'board'; }); };
  const tapCell = (i, x) => {
    if (!boardMode || bo || s.finished) return;
    // Akyaka: only the next target in order counts; say so instead of ignoring the tap silently
    if (s.seq) { const nx = CR.nextTarget(view, i); if (nx !== undefined && x !== nx) { haptic(60); return snack(t('game.akyakaNext', { n: keyLabel(nx) })); } }
    const d = { n: x, m: x === 25 ? Math.min(mult, 2) : mult };
    if (freeTap) {
      haptic(8); setMult(1);
      return afterPush(a, pushAction({ tap: { s: i, n: x, m: d.m, p: s.sides[i][0] } }));
    }
    if (i !== side || isBot || locked || pendRef.current.length >= 9) return;
    haptic(8); setMult(1);
    const np = [...pendRef.current, d];
    pendRef.current = np;
    setPending(np);
    if (CR.preview(config, a.actions, np).legOver) lock(() => submit(np), 600);
  };
  const submitBoard = () => lock(() => submit(pending.length ? pending : [{ n: 0, m: 1 }, { n: 0, m: 1 }, { n: 0, m: 1 }]), 10);
  const label = (d) => (d.n === 0 ? '–' : d.n === 25 ? (d.m === 2 ? 'RB' : 'B') : (d.m === 3 ? 'T' : d.m === 2 ? 'D' : '') + d.n + (d.bed ? '→' + (d.m === 3 ? 'T' : 'D') : ''));
  const n = s.n;
  const targets = s.targets;
  const closedBy = (i, x) => view.marks[i][x] >= 3;
  // keys: dim what the thrower no longer needs (Akyaka: their own closed targets); rows: strike only when every side closed it
  const dead = (x) => (s.seq ? closedBy(side, x) : x in view.marks[0] ? view.marks.every((m) => m[x] >= 3) : false);
  const rowDead = (x) => (x in view.marks[0] ? view.marks.every((m) => m[x] >= 3) : false);
  const inactive = (x) => s.mode === 'fullboard' && !(x in view.marks[0]);
  // board mode with two sides: player | number | player
  const mirror = boardMode && n === 2;
  const cols = mirror ? 'minmax(0,1fr) var(--numcol) minmax(0,1fr)' : `var(--numcol) repeat(${n}, minmax(0,1fr))`;
  const compact = targets.length > 8;
  const padNums = s.mode === 'fullboard' ? Array.from({ length: 20 }, (_, i) => i + 1) : targets.filter((x) => typeof x === 'number' && x !== 25).sort((p, q) => (targets.length <= 7 ? q - p : p - q));
  const hasBull = targets.includes(25) || targets.includes('H');
  const showPts = s.seq || s.scoring !== 'none';
  const throwing = bo || freeTap ? '' : ` · ${t('game.throwing', { name: pl.name })}`;
  const round = Math.min(CR.roundsDone(s) + 1, config.rounds || Infinity);
  // keypad grid: the Enter key fills the rest of the last row
  const padCols = padNums.length > 6 ? 5 : 4;
  const before = padNums.length + (hasBull ? 2 : 0) + 1;
  let goSpan = padCols - (before % padCols);
  const altWide = goSpan === 1;
  if (altWide) goSpan = padCols - ((before + 1) % padCols);
  const legsLine = config.legsToWin > 1 ? ` · ${t('setup.firstTo')} ${config.legsToWin}` : '';
  const corner = html`<div class=${'cell corner' + (bo ? ' bo' : '')}>
    ${freeTap ? html`<${Icon} n="touch_app" /><span>${t('game.freeTap')}</span>` : bo ? html`<${Icon} n="adjust" /><span>${t('game.bulloff')}</span>`
      : html`<span>${t('game.round')}</span><b>${round}</b>${config.rounds ? html`<span>/ ${config.rounds}</span>` : null}`}
  </div>`;

  return html`<div class=${'game' + (boardMode ? ' cricket-board-mode' : '')}>
    <${GameTop} a=${a} sub=${`${t('game.leg')} ${s.leg}${legsLine}${throwing}`} menu=${{ kind: 'cricket', canBoard }}>
    <//>
    <div class="game-body">
      <div class=${'cricket' + (compact ? ' compact' : '')}>
        <div class="crow headrow" style=${`grid-template-columns:${cols}`}>
          ${!mirror && corner}
          ${s.sides.map((members, i) => html`${mirror && i === 1 && corner}<div class=${'cell head' + (i === side && !freeTap ? ' activecol' : '')}>${i === side && !freeTap && !s.finished && html`<span class="turn-dot"></span>`}
            ${isTeamGame(config) ? html`<span class="nm tm-name">${sideName(config, i)}</span><div class=${'tm-list' + (freeTap ? ' free' : '')}>${members.map((pi, k) => { const on = !freeTap && i === side && pi === cur && !s.finished; return html`<div class=${'tm-row' + (on ? ' on' : '')}><span class="tm-no">${k + 1}</span><${Avatar} p=${config.players[pi]} spin=${on && config.players[pi].bot} round=${!on} /><span class="ellipsis">${config.players[pi].name}</span></div>`; })}</div>`
              : html`<${Avatar} p=${config.players[members[0]]} spin=${i === side && config.players[members[0]].bot} round=${freeTap || i !== side} />`}
            ${!isTeamGame(config) && html`<span class="nm">${sideName(config, i)}</span>`}
            ${i === side && !freeTap && !isTeamGame(config) && !s.finished && html`<span class="thrower"><${Icon} n="sports_score" size=${14} /><span class="ellipsis">${pl.name}</span></span>`}
            ${bo ? html`<span class="pts bo">${i in bo.throws ? bullValLabel(bo.throws[i]) : bo.order.includes(i) ? '…' : '–'}</span>`
              : showPts && html`<span class="pts">${s.seq ? `${targets.filter((x) => view.marks[i][x] >= 3).length}/${targets.length}` : view.points[i]}</span>`}
            <span class="legs-won" title=${t('stats.legsWon')}>${t('game.legsWon')} <b>${s.legsWon[i]}</b></span>
          </div>`)}
        </div>
        ${targets.map((x) => {
          const num = html`<div class=${'cell num' + (typeof x === 'string' || x === 25 ? ' txt' : '') + (s.seq && x === CR.nextTarget(view, side) ? ' next' : '')}>${keyLabel(x)}</div>`;
          return html`<div class=${'crow' + (rowDead(x) ? ' dead' : '')} style=${`grid-template-columns:${cols}`}>
          ${!mirror && num}
          ${s.sides.map((_, i) => html`${mirror && i === 1 && num}<div class=${'cell' + (i === side && !freeTap ? ' activecol' : '') + (closedBy(i, x) ? ' closed' : '') + (boardMode && !bo && (freeTap || (i === side && !isBot)) ? ' tap' : '')}
            onClick=${boardMode ? () => tapCell(i, x) : null}><${Mark} n=${view.marks[i][x]} /></div>`)}
        </div>`; })}
      </div>
      <div class="input-panel">
        ${net.block ? net.panel : isBot ? html`<div class="entry" style="justify-content:center;gap:12px"><${Avatar} p=${pl} spin /><span class="title-m">${t('game.botThinking', { name: pl.name })}</span></div>`
        : bo ? html`
          <div class="bulloff-head"><div class="title-l">${t('game.bulloff')} · ${pl.name}</div><div class="body-s muted">${t('game.bulloffSub')}</div></div>
          <div class="dartpad bulloff-pad">
            <button class="alt" onClick=${() => bullOff(0)}>${t('game.bullMiss')}</button>
            <button class="b" onClick=${() => bullOff(25)}>Bull</button>
            <button class="b red" onClick=${() => bullOff(50)}>${t('game.redBull')}</button>
          </div>${cam.panel}`
        : cam.on ? cam.panel
        : boardMode ? html`
        <div class="board-stats">
          <div class="label-l">${t('game.legStats', { n: s.leg })}</div>
          ${s.sides.map((members, i) => {
            const legMarks = s.visits.filter((v) => v.s === i).reduce((a, v) => a + v.marks, 0);
            const closed = targets.filter((x) => view.marks[i][x] >= 3).length;
            return html`<div class="bs-side">
              <div class="bs-head"><span class="title-s ellipsis">${sideName(config, i)}</span><span class="bs-legs">${t('game.legsWon')} <b>${s.legsWon[i]}</b></span></div>
              <div class="bs-nums">
                ${showPts && !s.seq && html`<div><span>${t('stats.score')}</span><b>${view.points[i]}</b></div>`}
                <div><span>${t('stats.marks')}</span><b>${legMarks}</b></div>
                <div><span>${t('game.closed')}</span><b>${closed}/${targets.length}</b></div>
              </div>
            </div>`;
          })}
        </div>
        <div class="board-taps"><span class="body-s muted">${t(isTeamGame(config) ? 'game.tapHintTeams' : 'game.tapHintFree')}</span></div>
        <div class="board-free">
          <${Seg} value=${mult} onChange=${setMult} options=${[{ value: 1, label: t('game.single') }, { value: 2, label: t('game.double') }, { value: 3, label: t('game.treble') }]} />
        </div>`
        : html`
        <${DartSlots} darts=${pending} labels=${label} />
        <${Seg} value=${mult} onChange=${setMult} options=${[{ value: 1, label: t('game.single') }, { value: 2, label: t('game.double') }, { value: 3, label: t('game.treble') }]} />
        <div class=${'dartpad m' + mult + (padCols === 4 ? ' cols4' : '')}>
          ${padNums.map((x) => html`<button class=${'n' + (dead(x) ? ' closed' : '') + (inactive(x) ? ' bedonly' : '')} onClick=${() => addDart(x)}>${x}</button>`)}
          ${hasBull && html`<button class=${'b' + (dead(25) || dead('H') ? ' closed' : '')} onClick=${() => addDart(25, 1)}>Bull</button>`}
          ${hasBull && html`<button class=${'b red' + (dead(25) || dead('H') ? ' closed' : '')} onClick=${() => addDart(25, 2)}>${t('game.redBull')}</button>`}
          <button class="alt" style=${altWide ? 'grid-column:span 2' : ''} onClick=${() => setPending(pending.slice(0, -1))} disabled=${!pending.length}><${Icon} n="backspace" /></button>
          <button class=${'go' + (pending.length ? '' : ' miss')} style=${`grid-column:span ${goSpan}`} onClick=${() => lock(() => submit([...pending, ...Array(3 - pending.length).fill({ n: 0, m: 1 })]), 10)}>
            <${Icon} n=${pending.length ? 'keyboard_return' : 'block'} /> ${pending.length ? t('game.enter') : t('game.missTurn')}</button>
        </div>`}
      </div>
    </div>
  </div>`;
}

// ====================== Around the Clock ======================
function targetLabel(n, mode) {
  if (n === 25) return mode === 'double' ? 'Bull' : mode === 'treble' ? 'Bull' : '25';
  return (mode === 'double' ? 'D' : mode === 'treble' ? 'T' : '') + n;
}

function PlayersProgress({ players, cur, value, max, right }) {
  return html`<div class="stack s">${players.map((p, i) => html`<div class=${'pcard' + (i === cur ? ' active' : '')} style="padding:12px 16px" key=${p.id}>
    <div class="pname"><${Avatar} p=${p} round=${i !== cur} /><span class="title-m grow">${p.name}</span><span class="title-l num">${right(i)}</span></div>
    <${Wavy} value=${value(i)} max=${max} />
  </div>`)}</div>`;
}

function AtcGame({ a }) {
  const { config } = a;
  const s = useMemo(() => ATC.compute(config, a.actions), [a.actions]);
  const [manual, setPending] = useState([]);
  const [locked, lock] = useLock();
  useEffect(() => setPending([]), [a.actions.length]);
  const cur = s.current;
  const stepOf = (h) => (h === true ? 1 : +h || 0);
  // camera: compare each dart with the target it was thrown at
  const toHits = (ds) => { let at = s.pos[cur]; return ds.map((d) => { const g = s.targets[at]; const ok = d.n === g && (config.mode === 'any' || d.m === (config.mode === 'treble' && g !== 25 ? 3 : 2)); if (!ok) return false; const st = config.skip && config.mode === 'any' && g !== 25 ? d.m : 1; at += st; return st === 1 && !config.skip ? true : st; }); };
  const cam = useCamera({ a, skip: s.finished, done: (ds) => ds.length >= 3 || s.pos[cur] + toHits(ds).reduce((x, h) => x + stepOf(h), 0) >= s.targets.length, submit: (ds) => afterPush(a, pushAction({ hits: toHits(ds) })) });
  const pending = cam.on ? toHits(cam.darts) : manual;
  const skip = !!config.skip && config.mode === 'any'; // double = 2 targets, treble = 3
  const pos = Math.min(s.targets.length, s.pos[cur] + pending.reduce((a, h) => a + stepOf(h), 0));
  const tgt = s.targets[Math.min(pos, s.targets.length - 1)];
  const add = (hit) => {
    if (locked || pending.length >= 3) return;
    haptic(hit ? 20 : 8);
    const np = [...pending, hit];
    setPending(np);
    const done = s.pos[cur] + np.reduce((x, h) => x + stepOf(h), 0) >= s.targets.length;
    if (done || np.length === 3) lock(() => afterPush(a, pushAction({ hits: np })), 400);
  };
  return html`<div class="game">
    <${GameTop} a=${a} sub=${t('game.dartsN', { n: s.darts[cur] + pending.length })} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="sunny" cls="deco" /><div class="label-l">${config.players[cur].name} · ${t('game.target')}</div><div class="v">${targetLabel(tgt, config.mode)}</div></div>
        ${config.players.length > 1 && html`<${PlayersProgress} players=${config.players} cur=${cur} value=${(i) => s.pos[i]} max=${s.targets.length} right=${(i) => targetLabel(s.targets[Math.min(s.pos[i], s.targets.length - 1)], config.mode)} />`}
        ${config.players.length === 1 && html`<div class="card"><${Wavy} value=${pos} max=${s.targets.length} /><div class="row between body-m muted" style="margin-top:8px"><span>${pos}/${s.targets.length}</span><span>${t('stats.hitPct')}: ${s.darts[cur] ? Math.round((s.hits[cur] / s.darts[cur]) * 100) : 0}%</span></div></div>`}
      </div>
      <div class="input-panel">${cam.on ? cam.panel : html`
        <${DartSlots} darts=${pending} labels=${(h) => (skip && h ? ['', 'S', 'D', 'T'][stepOf(h)] : html`<${Icon} n=${h ? 'check' : 'close'} />`)} />
        <div class="hit-row">
          <button class="key big" onClick=${() => add(false)}><span class="row"><${Icon} n="close" /> ${t('game.miss')}</span></button>
          ${skip ? [1, 2, 3].map((k) => html`<button class=${'key ok big step' + k} disabled=${k > 1 && tgt === 25} onClick=${() => add(k)}>${[t('game.single'), t('game.double'), t('game.treble')][k - 1]}<small>+${k}</small></button>`)
            : html`<button class="key ok big" onClick=${() => add(true)}><span class="row"><${Icon} n="check" /> ${t('game.hit')}</span></button>`}
        </div>`}
      </div>
    </div>
  </div>`;
}

// ====================== Bob's 27 ======================
function BobsGame({ a }) {
  const { config } = a;
  const s = useMemo(() => BOBS.compute(config, a.actions), [a.actions]);
  const [locked, lock] = useLock();
  const cur = s.current;
  const tgt = BOBS.targets[s.round[cur]] ?? 25;
  const lab = tgt === 25 ? 'Bull' : 'D' + tgt;
  const cam = useCamera({ a, skip: s.finished, done: (ds) => ds.length >= 3, submit: (ds) => afterPush(a, pushAction({ hits: ds.filter((d) => d.n === tgt && d.m === 2).length })) });
  const go2 = (h) => { if (locked) return; haptic(h ? 20 : 8); lock(() => afterPush(a, pushAction({ hits: h })), 120); };
  return html`<div class="game">
    <${GameTop} a=${a} sub=${`${t('game.round')} ${Math.min(s.round[cur] + 1, 21)}/21`} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="flower" cls="deco" /><div class="label-l">${config.players[cur].name} · ${t('stats.score')} ${s.score[cur]}</div><div class="v">${lab}</div><div class="body-m">±${tgt === 25 ? 50 : tgt * 2}</div></div>
        <${PlayersProgress} players=${config.players} cur=${cur} value=${(i) => s.round[i]} max=${21} right=${(i) => (s.out[i] ? '✕ ' : '') + s.score[i]} />
      </div>
      <div class="input-panel">${cam.on ? cam.panel : html`
        <div class="label-l muted" style="text-align:center">${t('game.hitsQ')}</div>
        <div class="keypad row1 cols4">
          ${[0, 1, 2, 3].map((h) => html`<button class=${'key big' + (h ? ' ok' : ' alt')} onClick=${() => go2(h)}>${h}</button>`)}
        </div>`}
      </div>
    </div>
  </div>`;
}

// ====================== Checkout practice ======================
function CheckoutGame({ a }) {
  const { config } = a;
  const s = useMemo(() => CK.compute(config, a.actions), [a.actions]);
  const [locked, lock] = useLock();
  const tgt = s.seq[Math.min(s.idx, s.seq.length - 1)];
  const route = checkoutRoute(tgt, 3, 'double') || [];
  const hits = s.results.filter((r) => r.ok).length;
  const res = (ok, darts) => { if (locked) return; haptic(ok ? 25 : 8); lock(() => afterPush(a, pushAction({ ok, darts })), 120); };
  const tryOut = (ds) => evaluateDarts(tgt, ds, { in: 'straight', out: 'double' });
  const cam = useCamera({ a, skip: s.finished, done: (ds) => { const e = tryOut(ds); return ds.length >= 3 || e.bust || e.checkout; }, submit: (ds) => { const e = tryOut(ds); afterPush(a, pushAction({ ok: e.checkout, darts: e.checkout ? e.dartsUsed : 3 })); } });
  return html`<div class="game">
    <${GameTop} a=${a} sub=${`${Math.min(s.idx + 1, s.seq.length)}/${s.seq.length} · ✓ ${hits}`} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="burst" cls="deco" /><div class="label-l">${t('game.checkoutThis')}</div><div class="v">${tgt}</div>
          <div class="row" style="justify-content:center;gap:6px">${route.map((d) => html`<span class="badge" style="height:28px;font-size:14px;padding:0 12px">${dartLabel(d)}</span>`)}</div></div>
        <div class="card"><${Wavy} value=${s.idx} max=${s.seq.length} />
          <div class="row wrap" style="gap:6px;margin-top:12px">${s.results.map((r) => html`<span class=${'badge' + (r.ok ? ' win' : '')}>${r.target}</span>`)}</div></div>
      </div>
      <div class="input-panel">${cam.on ? cam.panel : html`
        <div class="label-l muted" style="text-align:center">${t('game.finishedWith')}</div>
        <div class="keypad row1">
          ${[1, 2, 3].map((d) => html`<button class="key ok" onClick=${() => res(true, d)} disabled=${route.length > d}>${d} <span class="label-l" style="margin-left:4px">${t('stats.dartsShort')}</span></button>`)}
        </div>
        <button class="key alt" onClick=${() => res(false, 3)}><span class="row"><${Icon} n="close" /> ${t('game.missed')}</span></button>`}
      </div>
    </div>
  </div>`;
}

// ====================== 121 Checkout ======================
function C121Game({ a }) {
  const { config } = a;
  const s = useMemo(() => C121.compute(config, a.actions), [a.actions]);
  const [locked, lock] = useLock();
  const route = checkoutRoute(Math.min(s.target, 170), 3, 'double') || [];
  const res = (ok, darts) => { if (locked) return; haptic(ok ? 25 : 8); lock(() => afterPush(a, pushAction({ ok, darts })), 120); };
  return html`<div class="game">
    <${GameTop} a=${a} sub=${`${Math.min(s.results.length + 1, config.rounds)}/${config.rounds} · ${t('stats.best')} ${s.best || '–'}`} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="burst" cls="deco" /><div class="label-l">${t('game.nineDarts')}</div><div class="v">${s.target}</div>
          <div class="row" style="justify-content:center;gap:6px">${s.target <= 170 && route.map((d) => html`<span class="badge" style="height:28px;font-size:14px;padding:0 12px">${dartLabel(d)}</span>`)}</div></div>
        <div class="card"><${Wavy} value=${s.results.length} max=${config.rounds} />
          <div class="row wrap" style="gap:6px;margin-top:12px">${s.results.map((r) => html`<span class=${'badge' + (r.ok ? ' win' : '')}>${r.target}</span>`)}</div></div>
      </div>
      <div class="input-panel">
        <div class="label-l muted" style="text-align:center">${t('game.finishedVisit')}</div>
        <div class="keypad row1">
          ${[1, 2, 3].map((v) => html`<button class="key ok" onClick=${() => res(true, v * 3)}>${t('game.visitN', { n: v })}</button>`)}
        </div>
        <button class="key alt" onClick=${() => res(false, 9)}><span class="row"><${Icon} n="close" /> ${t('game.missed')}</span></button>
      </div>
    </div>
  </div>`;
}

// ====================== Doubles training ======================
function DoublesGame({ a }) {
  const { config } = a;
  const s = useMemo(() => DBL.compute(config, a.actions), [a.actions]);
  const [locked, lock] = useLock();
  const cur = s.current;
  const tgt = s.targets[Math.min(s.round[cur], s.targets.length - 1)];
  const cam = useCamera({ a, skip: s.finished, done: (ds) => ds.length >= 3, submit: (ds) => afterPush(a, pushAction({ hits: ds.filter((d) => d.n === tgt && d.m === 2).length })) });
  const go2 = (h) => { if (locked) return; haptic(h ? 20 : 8); lock(() => afterPush(a, pushAction({ hits: h })), 120); };
  return html`<div class="game">
    <${GameTop} a=${a} sub=${`${Math.min(s.round[cur] + 1, 21)}/21`} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="clover" cls="deco" /><div class="label-l">${config.players[cur].name} · ${t('stats.hits')} ${s.hits[cur]}</div><div class="v">${tgt === 25 ? 'Bull' : 'D' + tgt}</div></div>
        <${PlayersProgress} players=${config.players} cur=${cur} value=${(i) => s.round[i]} max=${21} right=${(i) => s.hits[i]} />
      </div>
      <div class="input-panel">${cam.on ? cam.panel : html`
        <div class="label-l muted" style="text-align:center">${t('game.hitsQ')}</div>
        <div class="keypad row1 cols4">
          ${[0, 1, 2, 3].map((h) => html`<button class=${'key big' + (h ? ' ok' : ' alt')} onClick=${() => go2(h)}>${h}</button>`)}
        </div>`}
      </div>
    </div>
  </div>`;
}

// ====================== Shanghai ======================
function ShanghaiGame({ a }) {
  const { config } = a;
  const s = useMemo(() => SHA.compute(config, a.actions), [a.actions]);
  const [manual, setPending] = useState([]);
  const [locked, lock] = useLock();
  useEffect(() => setPending([]), [a.actions.length]);
  const cur = s.current;
  const tgt = Math.min(s.round[cur] + 1, s.rounds);
  const toM = (ds) => ds.map((d) => ({ m: d.n === tgt ? d.m : 0 }));
  const cam = useCamera({ a, skip: s.finished, done: (ds) => ds.length >= 3, submit: (ds) => afterPush(a, pushAction({ darts: toM(ds) })) });
  const pending = cam.on ? toM(cam.darts) : manual;
  const add = (m) => {
    if (locked || pending.length >= 3) return;
    haptic(m ? 15 : 8);
    const np = [...pending, { m }];
    setPending(np);
    if (np.length === 3) lock(() => afterPush(a, pushAction({ darts: np })), 400);
  };
  const lab = (d) => (d.m === 0 ? '–' : (d.m === 3 ? 'T' : d.m === 2 ? 'D' : 'S') + tgt);
  const live = pending.reduce((x, d) => x + d.m * tgt, 0);
  return html`<div class="game">
    <${GameTop} a=${a} sub=${`${t('game.round')} ${tgt}/${s.rounds}`} />
    <div class="game-body">
      <div class="stack train-side">
        <div class="big-target"><${Shape} name="sunny" cls="deco" /><div class="label-l">${config.players[cur].name} · ${t('stats.score')} ${s.score[cur] + live}</div><div class="v">${tgt}</div><div class="body-m">${t('game.shanghaiHint')}</div></div>
        <${PlayersProgress} players=${config.players} cur=${cur} value=${(i) => s.round[i]} max=${s.rounds} right=${(i) => s.score[i]} />
      </div>
      <div class="input-panel">${cam.on ? cam.panel : html`
        <${DartSlots} darts=${pending} labels=${lab} />
        <div class="keypad row1 cols4">
          <button class="key alt" onClick=${() => add(0)}>${t('game.miss')}</button>
          <button class="key" onClick=${() => add(1)}>S${tgt}</button>
          <button class="key" style="background:var(--secondary-container);color:var(--on-secondary-container)" onClick=${() => add(2)}>D${tgt}</button>
          <button class="key" style="background:var(--tertiary-container);color:var(--on-tertiary-container)" onClick=${() => add(3)}>T${tgt}</button>
        </div>
        <button class="key alt slim" onClick=${() => setPending(pending.slice(0, -1))} disabled=${!pending.length}><${Icon} n="backspace" /></button>`}
      </div>
    </div>
  </div>`;
}