// v1.2.7 online play — finding an opponent and keeping both devices on the same score.
// The server only keeps the list of visits; each device works the match out itself (rules.js). A visit is shown at once,
// is sent until the server has it, and the other device is told over the realtime channel (or notices within seconds by itself).
import { useState, useEffect } from '../../vendor/preact-htm.js';
import { getState, update, subscribe, mePlayer, friendPlayer } from '../store.js';
import { sb, cloudEnabled, safePhoto } from '../cloud.js';
import { startMatch, finishMatch, abandonMatch, go } from '../match.js';
import { cleanGame, configOf, cleanDarts, fold } from './rules.js';

const rpc = async (fn, args) => { const { data, error } = await (await sb()).rpc(fn, args); if (error) throw error; return data; };
const uid = () => getState().account?.uid || null;

// ---------- shared state ----------
/** hosting: my match waits for a player { id, game, cam, who }; invites: friends who asked me; line: the running match */
let hosting = null, invites = [], line = null;
const subs = new Set(), tell = () => subs.forEach((f) => f());
export const online = () => ({ hosting, invites, line });
export function useOnline() { const [, r] = useState(0); useEffect(() => { const f = () => r((x) => x + 1); subs.add(f); f(); return () => subs.delete(f); }, []); return online(); }
/** Events for the game screen: { type: 'visit' | 'undo' | 'dropped' | 'over', ... } */
const say = (detail) => dispatchEvent(new CustomEvent('nd-online', { detail }));

const PROF = 'id,username,display_name,avatar_url,country,stats';
export const profilePlayer = (p) => ({ ...friendPlayer({ id: p.id, name: String(p.display_name || p.username || '?').slice(0, 24), photo: safePhoto(p.avatar_url), country: p.country || null }), kind: 'online' });

// ---------- lobby ----------
export async function lobby() {
  const rows = (await rpc('online_lobby')) || [];
  return rows.map((r) => { const game = cleanGame(r.game); return game && { id: r.id, game, cam: !!r.cam, stats: r.stats || {}, player: profilePlayer({ id: r.host, display_name: r.name, avatar_url: r.photo, country: r.country }) }; }).filter(Boolean);
}
/** who: null = everybody can join, otherwise the id of a friend / the last opponent. */
export async function host(game, camera, who = null) {
  const id = await rpc('online_create', { game, cam: !!camera, who });
  hosting = { id, game, cam: !!camera, who }; tell();
}
export function cancelHost() { const h = hosting; hosting = null; tell(); if (h) rpc('online_leave', { match: h.id }).catch(() => {}); }
/** Returns false when somebody else was faster or the player is gone. */
export async function join(id) {
  if (!(await rpc('online_join', { match: id }))) return false;
  invites = invites.filter((i) => i.id !== id); hosting = null; tell();
  await open(id); return true;
}
export function refuse(id) { invites = invites.filter((i) => i.id !== id); seen.add(id); tell(); rpc('online_leave', { match: id }).catch(() => {}); }
/** A running match of mine that this device does not show (other phone, cleared app). */
export async function running() {
  const me = uid(); if (!me || getState().active?.online) return null;
  const { data } = await (await sb()).from('online_matches').select('id,host,guest,started_at').eq('status', 'playing').gt('started_at', new Date(Date.now() - 6 * 36e5).toISOString()).order('started_at', { ascending: false }).limit(1);
  return data?.[0]?.id || null;
}
const row = async (id) => { const { data, error } = await (await sb()).from('online_matches').select('*').eq('id', id).maybeSingle(); if (error) throw error; return data; };
const getLog = async (id, from = 0) => {
  const { data, error } = await (await sb()).from('online_log').select('n,who,act').eq('match_id', id).gte('n', from).order('n'); if (error) throw error; return data || [];
};

let opening = null;
/** Start the match on this device. */
export async function open(id) {
  if (opening === id || getState().active?.online?.id === id) return;
  opening = id;
  try {
    const m = await row(id), game = cleanGame(m?.game), me = uid(); if (!m || m.status !== 'playing' || !game || !me) return;
    const opp = m.host === me ? m.guest : m.host;
    const { data: p } = await (await sb()).from('profiles').select(PROF).eq('id', opp).maybeSingle(); if (!p) return;
    const mine = mePlayer(), his = profilePlayer(p), slim = (x) => ({ id: x.id, name: x.name, hue: x.hue, shape: x.shape, kind: x.kind, ...(x.country ? { country: x.country } : {}), ...(x.photo && /^https?:/.test(x.photo) ? { photo: x.photo } : {}) });
    const i = m.host === me ? 0 : 1, players = i ? [slim(his), slim(mine)] : [slim(mine), slim(his)];
    const log = toLog(await getLog(id), m.host), config = configOf(game, players, m.first);
    if (hosting?.id === id) hosting = null;
    startMatch(game.t, config, { online: { id, me: i, opp, host: m.host, game, cam: !!m.cam, log, out: [] }, actions: fold(game.t, config, log).actions, started: Date.parse(m.started_at) || Date.now() });
    follow(); tell();
  } finally { opening = null; }
}
const toLog = (rows, hostId) => rows.map((r) => ({ b: r.who === hostId ? 0 : 1, a: r.act }));

// ---------- the running match ----------
const view = (a, log, out) => fold(a.type, a.config, [...log, ...out.map((x) => ({ b: a.online.me, a: x }))]);
const patch = (o) => { const a = getState().active, online = { ...a.online, ...o }, v = view(a, online.log, online.out); update((s) => { s.active = { ...a, online, actions: v.actions }; }); return v; };

/** A visit of mine (match.js calls this instead of its own bookkeeping). Returns the new state. */
export function pushMine(action) {
  const a = getState().active, before = view(a, a.online.log, a.online.out);
  if (!action.undo && before.state.current !== a.online.me) return null;
  const v = patch({ out: [...a.online.out, action] });
  line?.flush(); line?.live([]);
  return v.state;
}
/** My last visit can be taken back until the opponent has thrown. */
export function canUndo(a) { const v = view(a, a.online.log, a.online.out); return !v.state.finished && v.by.length > 0 && v.by[v.by.length - 1] === a.online.me; }
export const undoMine = () => { const a = getState().active; if (!canUndo(a)) return false; pushMine({ undo: 1 }); return true; };

/** Give up. The other player wins. */
export async function giveUp() { const id = getState().active?.online?.id; abandonMatch(); if (!id) return; for (let i = 0; i < 4; i++) { try { await rpc('online_leave', { match: id }); break; } catch { await new Promise((r) => setTimeout(r, 1500)); } } if (line?.id === id) stop(); }
export async function block(who, on = true) { await rpc('online_block', { who, block: on }); }
export async function blocked() {
  const c = await sb(), { data } = await c.from('online_blocks').select('blocked').order('created_at', { ascending: false }).limit(100); if (!data?.length) return [];
  const { data: p } = await c.from('profiles').select(PROF).in('id', data.map((b) => b.blocked)); return (p || []).map(profilePlayer);
}
export const claim = async () => { const id = getState().active?.online?.id; if (id && (await rpc('online_claim', { match: id }))) line?.check(); };

function stop() { const l = line; line = null; l?.close(); tell(); }
/** Follow the online match in the store (after joining, and after the app was opened again). */
export function follow() {
  const a = getState().active; if (!a?.online || !uid()) return;
  if (line?.id === a.online.id) return;
  if (line) stop();
  const id = a.online.id, me = a.online.me;
  let ch = null, ready = false, dead = false, retry = 0, busy = false, again = false, lastPing = 0, sentLive = '';
  const mine = () => !dead && getState().active?.online?.id === id;
  const L = line = { id, me, away: 0, ok: true, darts: [], signal: () => {}, ready: () => ready };
  const cast = (event, payload) => { if (ready) ch.send({ type: 'broadcast', event, payload: { ...payload, b: me } }).catch(() => {}); };
  L.cast = cast;
  L.live = (darts) => { const d = darts.map(({ n, m }) => ({ n, m })), k = JSON.stringify(d); if (k === sentLive) return; sentLive = k; cast('live', { d }); };

  const over = async (win) => { // the match stopped before somebody won
    const cur = getState().active; dead = true;
    if (win && cur.actions.length) finishMatch({ ...view(cur, cur.online.log, []).state, winner: me }, { forfeit: true }); else abandonMatch();
    stop(); say({ type: 'over', win, saved: win && cur.actions.length > 0 });
    if (!(win && cur.actions.length)) go('#/online');
  };
  const pull = async () => { // new visits from the server
    const cur = getState().active, from = cur.online.log.length, rows = await getLog(id, from); if (!mine() || !rows.length) return;
    const now = getState().active; if (now.online.log.length !== from || rows[0].n !== from) return;
    const add = toLog(rows, now.online.host); let out = now.online.out;
    add.forEach((r) => { if (r.b === me) out = out.slice(1); }); // the server has it already
    const log = [...now.online.log, ...add], f = fold(now.type, now.config, log);
    // what I entered meanwhile may no longer count (the opponent took a visit back)
    const v = view(now, log, out); if (out.length && v.used.slice(log.length).includes(false)) { out = []; say({ type: 'dropped' }); }
    const his = add.filter((r) => r.b !== me); L.darts = [];
    patch({ log, out });
    if (his.length) { const undo = !!his[his.length - 1].a?.undo; say({ type: undo ? 'undo' : 'visit', state: f.state }); }
    end(f.state);
  };
  const end = (state) => {
    if (!state.finished || !mine()) return;
    dead = true; rpc('online_done', { match: id }).catch(() => {});
    finishMatch(state); setTimeout(stop, 1500); // the last visit is still told to the other side
  };
  const flush = L.flush = async () => {
    if (busy) { again = true; return; }
    busy = true;
    try {
      while (mine()) {
        const { log, out } = getState().active.online; if (!out.length) break;
        const act = out[0], n = await rpc('online_push', { match: id, at: log.length, act }); if (!mine()) break;
        if (n === log.length + 1) {
          cast('n', { n }); const cur = getState().active.online; if (cur.log.length !== log.length) continue; // read back in the meantime
          const v = patch({ log: [...cur.log, { b: me, a: act }], out: cur.out.slice(1) }); if (cur.out.length < 2) end(v.state);
        } else { const had = getState().active.online.log.length; await pull(); if (mine() && getState().active.online.log.length === had) { await check(); break; } }
      }
      if (mine() && !L.ok) { L.ok = true; tell(); }
    } catch { if (L.ok) { L.ok = false; tell(); } } finally { busy = false; if (again) { again = false; flush(); } }
  };
  const check = L.check = async () => {
    if (!mine()) return; lastPing = Date.now();
    try {
      const p = await rpc('online_ping', { match: id }); if (!mine()) return;
      const away = +p?.away || 0, ok = true;
      if (p && p.n > getState().active.online.log.length) await pull();
      if (!mine() || (p && p.n > getState().active.online.log.length)) return;
      if (!p || p.status === 'ended') return over(!!p && p.ended_by !== uid());
      if (p.status === 'done') return over(true); // the other side says it is over, but it is not
      if (L.away !== away || L.ok !== ok) { L.away = away; L.ok = ok; tell(); }
    } catch { if (L.ok) { L.ok = false; tell(); } }
  };
  const hear = (p) => p && typeof p === 'object' && p.b === 1 - me;
  const join = async () => {
    if (dead) return;
    try {
      const c = await sb(), { data } = await c.auth.getSession(); if (data?.session) c.realtime.setAuth(data.session.access_token);
      if (dead) return;
      const my = ch = c.channel('game:' + id, { config: { private: true, broadcast: { self: false } } });
      my.on('broadcast', { event: 'n' }, (p) => { if (hear(p.payload)) { L.away = 0; pull().catch(() => {}); } })
        .on('broadcast', { event: 'live' }, (p) => { if (hear(p.payload)) { L.darts = cleanDarts(p.payload.d) || []; tell(); } })
        .on('broadcast', { event: 'bye' }, (p) => { if (hear(p.payload)) check(); })
        .on('broadcast', { event: 'v' }, (p) => { if (hear(p.payload)) L.signal(p.payload); })
        .subscribe((s) => {
          if (ch !== my || dead) return;
          if (s === 'SUBSCRIBED') { ready = true; pull().catch(() => {}); L.signal({ up: true }); return; }
          ready = false; clearTimeout(retry); retry = setTimeout(() => { const old = ch; ch = null; c.removeChannel(old).catch(() => {}); join(); }, 3000);
        });
    } catch { clearTimeout(retry); retry = setTimeout(join, 4000); }
  };
  // reported every 10 s; more often while something is not in order
  const timer = setInterval(() => { if (!mine()) return dead ? undefined : stop(); if (document.hidden) return; const d = Date.now() - lastPing; if (d > (L.away > 25 || !L.ok || !ready ? 4000 : 10000)) check(); if (getState().active.online?.out.length) flush(); }, 2000);
  const wake = () => { if (!document.hidden) { check(); flush(); } };
  document.addEventListener('visibilitychange', wake); addEventListener('online', wake);
  L.close = () => { cast('bye', {}); dead = true; clearInterval(timer); clearTimeout(retry); document.removeEventListener('visibilitychange', wake); removeEventListener('online', wake); L.signal({ end: true }); const old = ch; ch = null; if (old) setTimeout(() => sb().then((c) => c.removeChannel(old)).catch(() => {}), 400); };
  tell(); join(); check(); flush();
}

// ---------- waiting for a player, invitations ----------
const seen = new Set();
async function changed(r) {
  const me = uid(); if (!r?.id || !me) return;
  if (r.host === me && hosting?.id === r.id) {
    if (r.status === 'playing') return open(r.id);
    if (r.status === 'declined' || r.status === 'ended') { hosting = null; tell(); say({ type: r.status === 'declined' ? 'declined' : 'closed' }); }
  }
  if (r.target === me && r.host !== me) {
    if (r.status !== 'open') { if (invites.some((i) => i.id === r.id)) { invites = invites.filter((i) => i.id !== r.id); tell(); } return; }
    const game = cleanGame(r.game); if (seen.has(r.id) || invites.some((i) => i.id === r.id) || !game) return;
    // both asked each other for the next match: one of the two requests is enough
    if (hosting?.who === r.host) { if (me < r.host) { seen.add(r.id); join(r.id).catch(() => {}); } return; }
    const { data: p } = await (await sb()).from('profiles').select(PROF).eq('id', r.host).maybeSingle(); if (!p || invites.some((i) => i.id === r.id)) return;
    invites = [...invites, { id: r.id, game, cam: !!r.cam, player: profilePlayer(p) }]; tell();
  }
}
async function look() { // in case the live connection is down
  const me = uid(); if (!me || document.hidden) return;
  try {
    if (hosting) { const p = await rpc('online_ping', { match: hosting.id }); if (hosting) await changed({ id: hosting.id, host: me, status: p ? p.status : 'ended' }); }
    if (!line) {
      const { data } = await (await sb()).from('online_matches').select('*').eq('target', me).eq('status', 'open').gt('host_seen', new Date(Date.now() - 60000).toISOString()).limit(5);
      const ids = new Set((data || []).map((r) => r.id)); if (invites.some((i) => !ids.has(i.id))) { invites = invites.filter((i) => ids.has(i.id)); tell(); }
      for (const r of data || []) await changed(r);
    }
  } catch {}
}
let inbox = null, inboxFor = null;
async function openInbox() {
  const me = uid(); if (me === inboxFor) return; inboxFor = me;
  if (inbox) { (await sb()).removeChannel(inbox).catch(() => {}); inbox = null; }
  if (!me) { hosting = null; invites = []; seen.clear(); if (line) stop(); return tell(); }
  const c = await sb(), { data } = await c.auth.getSession(); if (data?.session) c.realtime.setAuth(data.session.access_token);
  if (inboxFor !== me) return;
  const on = (col) => ({ event: '*', schema: 'public', table: 'online_matches', filter: `${col}=eq.${me}` });
  inbox = c.channel('online-inbox').on('postgres_changes', on('host'), (p) => changed(p.new)).on('postgres_changes', on('target'), (p) => changed(p.new)).subscribe();
  look(); follow();
}
/** Called once at start. */
export function initOnline() {
  if (!cloudEnabled()) return;
  const run = () => { openInbox().catch(() => { inboxFor = null; }); };
  subscribe(run); run();
  let n = 0; setInterval(() => { if (hosting ? ++n % 2 === 0 : ++n % 6 === 0) look(); }, 5000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) look(); });
  addEventListener('pagehide', () => { if (hosting) rpc('online_leave', { match: hosting.id }).catch(() => {}); });
}
