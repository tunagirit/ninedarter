// A stand-in for the server: accounts, online matches and camera links in memory, on this computer only.
// It follows supabase/schema.sql as far as online play and the camera link need it. The page gets it in place of vendor/supabase.js.
import { randomUUID } from 'node:crypto';
import { serve } from './compare-web.mjs';

export const PEOPLE = [['11111111-2222-4333-8444-555555555555', 'Deniz'], ['99999999-2222-4333-8444-555555555555', 'Efe']].map(([id, n]) => ({ id, username: n.toLowerCase(), display_name: n, avatar_url: null, country: null, stats: {} }));
export function server() {
  const T = { profiles: PEOPLE, online_matches: [], online_log: [], online_blocks: [], cam_links: [], matches: [], messages: [], friendships: [] }, pages = [];
  const now = () => new Date().toISOString(), age = (t) => (Date.now() - Date.parse(t)) / 1000;
  const send = (to, e) => to.page.evaluate((e) => window.__event(e), e).catch(() => {});
  const changed = (table, r) => { for (const p of pages) if ([r.host, r.guest, r.target, r.screen, r.camera].includes(p.uid)) send(p, { table, new: { ...r } }); };
  const set = (table, r, o) => { Object.assign(r, o); changed(table, r); };
  const M = (id) => T.online_matches.find((m) => m.id === id);
  const len = (id) => T.online_log.filter((l) => l.match_id === id).length;
  const F = {
    online_lobby: (me) => T.online_matches.filter((m) => m.status === 'open' && m.host !== me && !m.target).map((m) => { const p = PEOPLE.find((x) => x.id === m.host); return { ...m, name: p.display_name, photo: null, country: null, stats: {} }; }),
    online_create: (me, { game, cam, who }) => { T.online_matches.filter((m) => m.host === me && m.status === 'open').forEach((m) => set('online_matches', m, { status: 'ended', ended_by: me })); const r = { id: randomUUID(), host: me, guest: null, target: who, game, cam: !!cam, status: 'open', first: 0, ended_by: null, host_seen: now(), guest_seen: null, created_at: now(), started_at: null }; T.online_matches.push(r); changed('online_matches', r); return r.id; },
    online_join: (me, { match }) => { const m = M(match); if (!m || m.status !== 'open' || m.host === me || (m.target && m.target !== me)) return false; set('online_matches', m, { guest: me, status: 'playing', guest_seen: now(), started_at: now() }); return true; },
    online_push: (me, { match, at, act }) => { const m = M(match), n = len(match); if (!m || ![m.host, m.guest].includes(me)) throw new Error('not allowed'); const old = T.online_log.find((l) => l.match_id === match && l.n === at); if (at === n - 1 && old.who === me && JSON.stringify(old.act) === JSON.stringify(act)) return n; if (m.status !== 'playing' || at !== n) return -1 - n; T.online_log.push({ match_id: match, n: at, who: me, act }); return n + 1; },
    online_ping: (me, { match }) => { const m = M(match); if (!m) return null; m[m.host === me ? 'host_seen' : 'guest_seen'] = now(); const o = m.host === me ? m.guest_seen : m.host_seen; return { status: m.status, ended_by: m.ended_by, n: len(match), away: o ? Math.round(age(o)) : null }; },
    online_leave: (me, { match }) => { const m = M(match); if (m && ['open', 'playing'].includes(m.status)) set('online_matches', m, { ended_by: me, status: m.status === 'open' && m.target === me ? 'declined' : 'ended' }); return null; },
    online_done: (me, { match }) => { const m = M(match); if (m?.status === 'playing') set('online_matches', m, { status: 'done' }); return null; },
    cam_ask: (me, { who, dev, dev_name }) => { const r = { id: randomUUID(), screen: me, camera: who, screen_dev: dev, screen_name: dev_name, cam_dev: null, cam_name: null, status: 'pending', created_at: now(), updated_at: now() }; T.cam_links.push(r); changed('cam_links', r); return r.id; },
    cam_answer: (me, { link, ok, dev, dev_name }) => { const r = T.cam_links.find((x) => x.id === link); if (!r || r.camera !== me || r.status !== 'pending' || (r.screen === r.camera && r.screen_dev === dev)) return false; set('cam_links', r, { status: ok ? 'accepted' : 'declined', cam_dev: dev, cam_name: dev_name }); return true; },
    cam_end: (me, { link }) => { const r = T.cam_links.find((x) => x.id === link); if (r && ['pending', 'accepted'].includes(r.status)) set('cam_links', r, { status: 'ended' }); return null; },
    cam_pending: (me) => T.cam_links.filter((r) => r.camera === me && r.status === 'pending'),
  };
  const query = (me, table, ops) => {
    let l = T[table] || [], one = false;
    for (const [f, ...a] of ops) {
      if (f === 'eq') l = l.filter((r) => r[a[0]] === a[1]); else if (f === 'gt') l = l.filter((r) => r[a[0]] > a[1]); else if (f === 'gte') l = l.filter((r) => r[a[0]] >= a[1]);
      else if (f === 'in') l = l.filter((r) => a[1].includes(r[a[0]])); else if (f === 'limit') l = l.slice(0, a[0]); else if (f === 'order') l = [...l].sort((x, y) => (x[a[0]] < y[a[0]] ? -1 : 1) * (a[1]?.ascending === false ? -1 : 1));
      else if (f === 'maybeSingle' || f === 'single') one = true; else if (f === 'insert' || f === 'upsert' || f === 'update' || f === 'delete') return []; // nothing else is kept
    }
    return one ? l[0] || null : l;
  };
  return {
    T, pages,
    async add(page, uid) {
      const p = { page, uid, topics: new Set() }; pages.push(p);
      await page.exposeFunction('__server', async (k, a, b) => {
        try {
          if (k === 'rpc') { const f = F[a]; if (!f) return { data: null, error: null }; return { data: f(uid, b || {}) ?? null, error: null }; }
          if (k === 'query') return { data: query(uid, a, b), error: null };
          if (k === 'join') { p.topics.add(a); return true; }
          if (k === 'leave') return p.topics.delete(a);
          if (k === 'cast') { for (const o of pages) if (o !== p && o.topics.has(a)) send(o, { topic: a, ...b }); return true; }
        } catch (e) { return { data: null, error: { message: String(e.message) } }; }
      });
      await page.route('**/vendor/supabase.js', (r) => r.fulfill({ contentType: 'text/javascript', body: `(${client})(${JSON.stringify(uid)})` }));
    },
  };
}
/** Runs in the page: just enough of the client */
const client = function (uid) {
  const chans = new Set(), session = { access_token: 'local', user: { id: uid, email: 'x@example.com', user_metadata: {} } };
  window.__event = (e) => chans.forEach((c) => c.on_.forEach(([kind, o, f]) => { if (e.table ? kind === 'postgres_changes' && o.table === e.table && e.new[o.filter.split('=eq.')[0]] === uid : kind === 'broadcast' && c.topic === e.topic && o.event === e.event) f({ payload: e.payload, new: e.new }); }));
  const query = (t) => { const ops = [], p = new Proxy({}, { get: (_, k) => (k === 'then' ? (a, b) => window.__server('query', t, ops).then(a, b) : (...a) => { ops.push([k, ...a]); return p; }) }); return p; };
  window.supabase = { createClient: () => ({
    auth: { getSession: async () => ({ data: { session } }), onAuthStateChange: (f) => { setTimeout(() => f('INITIAL_SESSION', session), 0); return { data: { subscription: {} } }; } },
    realtime: { setAuth() {} }, from: query, rpc: (f, a) => window.__server('rpc', f, a ?? null),
    storage: { from: () => ({ list: async () => ({ data: [] }), upload: async () => ({ error: null }) }) },
    channel: (topic) => { const c = { topic, on_: [], on(...a) { c.on_.push(a); return c; }, subscribe(f) { chans.add(c); window.__server('join', topic).then(() => f?.('SUBSCRIBED')); return c; }, send: async (m) => { await window.__server('cast', topic, { event: m.event, payload: m.payload }); return 'ok'; } }; return c; },
    removeChannel: async (c) => { chans.delete(c); await window.__server('leave', c.topic); },
  }) };
};
export { serve };
