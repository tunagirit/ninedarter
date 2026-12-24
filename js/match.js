// Match lifecycle: start, push actions, undo, finish & archive.
import { getState, update } from './store.js';
import * as x01 from './engines/x01.js';
import * as cricket from './engines/cricket.js';
import { atc, bobs, checkout, c121, doubles, shanghai } from './engines/training.js';
import { uid } from './darts.js';
import { snack } from './ui.js';
import { t } from './i18n.js';
import { pushMine, undoMine } from './online/sync.js';

export const ENGINES = {
  x01: { compute: x01.compute, stats: x01.stats, bot: x01.botAction },
  cricket: { compute: cricket.compute, stats: cricket.stats, bot: cricket.botAction },
  atc: { compute: atc.compute, stats: atc.stats },
  bobs27: { compute: bobs.compute, stats: bobs.stats },
  checkout: { compute: checkout.compute, stats: checkout.stats },
  c121: { compute: c121.compute, stats: c121.stats },
  doubles: { compute: doubles.compute, stats: doubles.stats },
  shanghai: { compute: shanghai.compute, stats: shanghai.stats },
};

export const go = (hash) => { location.hash = hash; };

/** An online match cannot wait: another match starts after it. */
function onlineRuns() { if (!getState().active?.online) return false; snack(t('online.first')); go('#/game'); return true; }

export function startMatch(type, config, extra = null) {
  if (onlineRuns()) return;
  update((s) => {
    // v1.1.4: a match that is still running is kept in the paused list instead of being lost
    if (s.active?.actions?.length) s.paused = keepPaused([{ ...s.active, pausedAt: Date.now() }, ...(s.paused || []).filter((p) => p.id !== s.active.id)]);
    s.active = { id: uid(), type, config, actions: [], started: Date.now(), ...extra };
    if (!extra) s.lastSetup[type] = config;
  });
  // v1.1.8: the dart animation plays first, the match opens underneath just before it fades
  if (typeof window !== 'undefined' && window.ndIntro && getState().settings.startAnim !== false) window.ndIntro({ beforeOut: () => go('#/game') });
  else go('#/game');
}

export function computeActive(active = getState().active) {
  if (!active) return null;
  return ENGINES[active.type].compute(active.config, active.actions);
}

/** Append an action; returns the new state. Archives the match when finished. */
export function pushAction(action) {
  const a = getState().active;
  if (!a) return null;
  if (a.online) return pushMine(action); // the match ends when the server has the last visit
  const actions = [...a.actions, action];
  const st = ENGINES[a.type].compute(a.config, actions);
  update((s) => { s.active = { ...a, actions }; });
  if (st.finished) finishMatch(st);
  return st;
}

export function undo() {
  const a = getState().active;
  if (!a || !a.actions.length) return false;
  if (a.online) return undoMine();
  const actions = [...a.actions];
  const eng = ENGINES[a.type];
  actions.pop();
  // also roll back bot visits so the human gets their turn back
  while (actions.length) {
    const s = eng.compute(a.config, actions);
    if (a.config.players[s.current]?.bot) actions.pop(); else break;
  }
  update((s) => { s.active = { ...a, actions }; });
  return true;
}

/** forfeit: the online opponent left before the end */
export function finishMatch(st, { forfeit = false } = {}) {
  const a = getState().active;
  const stats = ENGINES[a.type].stats(st, a.config);
  const rec = {
    id: a.id, ...(a.online ? { online: a.online.opp, game: a.online.game, ...(a.online.cam ? { cam: true } : {}) } : {}), ...(forfeit ? { forfeit: true } : {}), type: a.type, date: a.started, ended: Date.now(), config: a.config, actions: a.actions,
    players: a.config.players, stats, ...(st.tie ? { tie: true } : {}),
    ...(a.config.teams ? { winner: null, winners: (a.config.teams[st.winner] || []).map((i) => a.config.players[i].id) } : { winner: a.config.players[st.winner]?.id ?? null }),
  };
  update((s) => { s.matches = [rec, ...s.matches.filter((m) => m.id !== rec.id)]; s.active = null; });
  setTimeout(() => go('#/result/' + rec.id), 650);
  if (getState().account) import('./cloud.js').then((c) => c.syncMatches()).catch(() => {});
}

export function abandonMatch() {
  update((s) => { s.active = null; });
}

export function rematch(rec) {
  const cfg = structuredClone(rec.config);
  // the other side starts the rematch
  if (rec.type === 'x01' || rec.type === 'cricket') { const n = cfg.teams ? cfg.teams.length : cfg.players.length; cfg.first = ((cfg.first || 0) + 1) % n; }
  else if (cfg.teams) cfg.teams.push(cfg.teams.shift());
  else if (cfg.players.length > 1) cfg.players.push(cfg.players.shift());
  if (rec.type === 'checkout') cfg.seed = Math.floor(Math.random() * 1e9);
  startMatch(rec.type, cfg);
}

export function deleteMatch(id) {
  import('./cloud.js').then((c) => c.deleteRemoteMatch(id)).catch(() => {});
  update((s) => { s.matches = s.matches.filter((m) => m.id !== id); });
}

export function playerFromBot(level) {
  return { id: 'bot-' + level + '-' + uid(), name: 'Bot ' + level, bot: level, hue: 200 + level * 8, shape: 'gem' };
}

// ---------- paused matches (v1.1.4) ----------
export const MAX_PAUSED = 10;
const keepPaused = (list) => list.slice(0, MAX_PAUSED);

/** "Continue later": park the running match so another one can be played meanwhile. */
export function pauseActive() {
  update((s) => {
    if (!s.active) return;
    const a = { ...s.active, pausedAt: Date.now() };
    s.paused = keepPaused([a, ...(s.paused || []).filter((p) => p.id !== a.id)]);
    s.active = null;
  });
}

/** Bring a paused match back; whatever was running goes to the paused list. */
export function resumeMatch(id) {
  if (onlineRuns()) return;
  update((s) => {
    const list = s.paused || [];
    const m = list.find((p) => p.id === id);
    if (!m) return;
    const rest = list.filter((p) => p.id !== id);
    s.paused = keepPaused(s.active?.actions?.length ? [{ ...s.active, pausedAt: Date.now() }, ...rest] : rest);
    s.active = m;
  });
  go('#/game');
}

export function discardPaused(id) {
  update((s) => { s.paused = (s.paused || []).filter((p) => p.id !== id); });
}
