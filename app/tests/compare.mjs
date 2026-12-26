// Asks the JavaScript version (../js) and the Rust version (nd-compare) the same questions and compares every answer.
// node tests/compare.mjs [number of random games]   — needs: cargo build --release -p nd-core --features compare
import { fileURLToPath } from 'node:url';
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import fs from 'node:fs';
const store = new Map(); globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) };
const D = await import('../../js/darts.js'), X = await import('../../js/engines/x01.js'), C = await import('../../js/engines/cricket.js'), T = await import('../../js/engines/training.js');
const R = await import('../../js/online/rules.js'), N = await import('../../js/native.js'), TM = await import('../../js/teams.js');
const GAMES = +process.argv[2] || 3000;
let seed = +process.argv[3] || 12345; const rnd = () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const int = (a, b) => a + Math.floor(rnd() * (b - a + 1)), one = (l) => l[int(0, l.length - 1)], coin = (p = 0.5) => rnd() < p;

const E = { x01: X, cricket: C, atc: T.atc, bobs27: T.bobs, checkout: T.checkout, c121: T.c121, doubles: T.doubles, shanghai: T.shanghai };
// JS state -> what the Rust side prints
const DROP = new Set(['rules', 'numbers', 'seq_', 'throws']);
const clean = (v, k) => {
  if (Array.isArray(v)) return v.map((x) => clean(x));
  if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).filter(([a, b]) => !DROP.has(a) && b !== undefined).map(([a, b]) => [a, clean(b, a)]));
  return v;
};
const state = (type, s) => {
  const o = clean(JSON.parse(JSON.stringify(s)));
  if (type === 'cricket') delete o.seq;
  if (type === 'x01' || type === 'cricket') if (o.event) { delete o.event.bulloff; }
  if (o.event === undefined) o.event = null;
  return o;
};
const player = (i) => ({ id: 'p' + i, name: 'P' + i, hue: 10 * i, shape: 'cookie' });
function teams(n) { if (n < 2 || coin(0.7)) return {}; const k = int(2, Math.min(4, n)), t = Array.from({ length: k }, () => []); for (let i = 0; i < n; i++) t[i < k ? i : int(0, k - 1)].push(i); return { teams: t }; }
const dart = () => { const r = rnd(); if (r < 0.08) return { n: 0, m: 1 }; if (r < 0.16) return { n: 25, m: int(1, 2) }; return { n: coin(0.6) ? int(15, 20) : int(1, 20), m: one([1, 1, 1, 2, 3, 3]) }; };
function randomGame(type) {
  const n = type === 'checkout' || type === 'c121' ? 1 : int(1, type === 'cricket' ? 4 : 5), players = Array.from({ length: n }, (_, i) => player(i)); let config, act;
  if (type === 'x01') {
    config = { players, start: one([101, 170, 301, 501, 64]), in: one(['straight', 'straight', 'double', 'master']), out: one(['double', 'double', 'straight', 'master']), sets: coin(0.3), legsToWin: int(1, 3), setsToWin: int(1, 2), rounds: one([0, 0, 0, 3, 8]), first: int(0, 3), ...teams(n) };
    act = (s) => {
      if (s.bulloff && coin(0.95)) return { bull: one([0, 25, 50]) };
      const rem = s.remaining[s.side], route = D.checkoutRoute(rem, 3, config.out);
      if (coin(0.4)) { if (route && coin(0.5)) return { score: rem, dartsUsed: int(1, 3), dbl: int(0, 3) }; return { score: coin(0.9) ? int(0, 140) : 180, ...(coin(0.3) ? { dbl: int(0, 3) } : {}) }; }
      if (route && coin(0.6)) return { darts: route };
      return coin(0.02) ? {} : { darts: Array.from({ length: int(1, 3) }, dart) };
    };
  } else if (type === 'cricket') {
    config = { players, mode: one(['cricket', 'tactics', 'fullboard', 'akyaka', undefined]), scoring: one(['none', 'penalty', 'master', 'double', 'points', undefined]), no1011: coin(0.3), selfScore: coin(), houses: coin(0.7), legsToWin: int(1, 2), rounds: one([0, 0, 0, 6, 12]), first: int(0, 3), ...(coin(0.1) ? { cutthroat: true } : {}), ...(coin(0.1) ? { variant: 'cutthroat' } : {}), ...teams(n) };
    act = (s) => {
      if (s.bulloff && coin(0.95)) return { bull: one([0, 25, 50]) };
      if (coin(0.05)) return { tap: { s: int(0, s.n), n: one([20, 19, 15, 25, 3]), ...(coin() ? { m: int(1, 2) } : {}), ...(coin() ? { p: int(0, 3) } : {}) } };
      if (coin(0.25)) { const n = one([20, 19, 5, 25]); return { darts: Array.from({ length: 3 }, (_, i) => ({ n, m: int(1, n === 25 ? 2 : 3), ...(i === 2 && coin(0.7) ? { house: true } : {}) })) }; }
      return { darts: Array.from({ length: int(1, 3) }, () => { const d = dart(); return d.m > 1 && d.n !== 25 && coin(0.4) ? { ...d, bed: coin() } : d; }) };
    };
  } else if (type === 'atc') { config = { players, mode: 'any', bull: coin(), skip: coin() }; act = () => ({ hits: Array.from({ length: 3 }, () => (config.skip ? int(0, 3) : coin(0.6))) }); }
  else if (type === 'bobs27') { config = { players, outAtZero: coin() }; act = () => ({ hits: one([0, 0, 1, 1, 2, 3]) }); }
  else if (type === 'doubles') { config = { players }; act = () => ({ hits: int(0, 3) }); }
  else if (type === 'c121') { config = { players, start: 121, rounds: one([10, 20]), failReset: one(['down', 'start']) }; act = () => (coin() ? { ok: true, darts: int(1, 9) } : { ok: false }); }
  else if (type === 'shanghai') { config = { players, rounds: one([7, 20]) }; act = () => ({ darts: Array.from({ length: 3 }, () => ({ m: coin(0.3) ? 0 : int(1, 3) })) }); }
  else { const [min, max] = one([[2, 40], [41, 100], [101, 130], [131, 170], [2, 170]]); config = { players, min, max, rounds: 10, seed: int(0, 1e9) }; act = () => (coin() ? { ok: true, darts: int(1, 3) } : { ok: false }); }
  config = JSON.parse(JSON.stringify(config));
  const actions = []; let s = E[type].compute(config, actions);
  for (let i = 0; i < 160 && !s.finished; i++) { actions.push(act(s)); s = E[type].compute(config, actions); }
  if (coin(0.1)) actions.push(act(s)); // after the end
  return { type, config, actions };
}

const asked = []; const ask = (q, want, opts = {}) => asked.push([JSON.stringify(q), want, opts]);
const types = Object.keys(E), matches = [];
for (let g = 0; g < GAMES; g++) {
  const type = g < types.length * 20 ? types[g % types.length] : one(['x01', 'cricket', 'x01', 'cricket', ...types]), m = randomGame(type), steps = g % 4 === 0, last = E[type].compute(m.config, m.actions);
  const states = (steps ? m.actions.map((_, i) => E[type].compute(m.config, m.actions.slice(0, i))) : []).concat(last), stats = E[type].stats(last, m.config);
  ask({ f: 'game', ...m, steps }, { states: states.map((s) => state(type, s)), stats: clean(JSON.parse(JSON.stringify(stats))) }, { rust: (r) => { for (const s of r.states) if ((s.tie === false) && type !== 'doubles' && type !== 'shanghai') delete s.tie; return r; } });
  if (type === 'x01') ask({ f: 'side', ...m }, Array.from({ length: last.n }, (_, i) => [X.sideAvg(last, i), X.sideDarts(last, i), X.sideMatchAvg(last, i), X.roundsDone(last)]));
  if (type === 'x01' && last.finished) matches.push({ id: 'm' + g, type, config: m.config, players: m.config.players, stats, ...(m.config.teams ? { winner: null, winners: m.config.teams[last.winner].map((i) => 'p' + i) } : { winner: 'p' + last.winner }) });
  if (type === 'cricket') for (let k = 0; k < 3; k++) { const actions = m.actions.slice(0, int(0, m.actions.length - 1)), partial = Array.from({ length: int(0, 2) }, dart), p = C.preview(m.config, actions, partial); const o = state(type, p); if (!C.compute(m.config, actions).finished) ask({ f: 'aim', type, config: m.config, actions, partial }, o, { rust: (r) => r.preview }); }
}
// ---- bots: whole matches with the same chance on both sides ----
for (let g = 0; g < 120; g++) {
  const type = g % 2 ? 'cricket' : 'x01', n = int(2, 3), players = Array.from({ length: n }, (_, i) => ({ ...player(i), bot: int(1, 11) })), s = int(1, 1e9), max = 150;
  const config = type === 'x01' ? { players, start: one([301, 501]), in: one(['straight', 'double', 'master']), out: one(['double', 'straight', 'master']), legsToWin: 2, rounds: one([0, 12]) } : { players, mode: one(['cricket', 'tactics', 'fullboard', 'akyaka']), scoring: one(['none', 'penalty', 'master', 'double', 'points']), selfScore: coin(), houses: coin(0.7), legsToWin: 1, rounds: one([0, 15]) };
  const real = Math.random; Math.random = D.rng(s); const actions = [];
  for (let i = 0; i < max; i++) { const a = E[type].botAction(E[type].compute(config, actions), config, actions); if (!a) break; actions.push(a); }
  Math.random = real; ask({ f: 'bots', type, config, seed: s, max }, actions);
}
// ---- online ----
for (let g = 0; g < 400; g++) {
  const raw = one([{ t: 'x01', s: one([301, 501, 3, 'x']), o: one(['double', 'straight', 'master', 5]), l: one([1, 2, 9, 1.5]) }, { t: 'cricket', m: one(['cricket', 'tactics', 'q']), l: int(0, 8) }]), game = R.cleanGame(raw), P = [player(0), player(1)], first = int(0, 1), c = R.configOf(game, P, first);
  ask({ f: 'config', g: game, players: P, first }, c);
  const log = Array.from({ length: 80 }, () => ({ b: int(0, 1), a: one([{ undo: 1 }, { score: int(0, 190) }, { score: 60 }, { score: 100, dbl: int(-1, 5), dartsUsed: int(0, 5) }, { darts: [dart(), dart(), dart()] }, { darts: [dart()] }, { darts: [] }, null, 5, { score: '60' }, { darts: [{ n: 21, m: 1 }] }, { darts: 'x' }, { bull: 50 }]) }));
  const r = R.fold(game.t, c, log); ask({ f: 'fold', type: game.t, config: c, log }, { actions: r.actions, by: r.by, state: state(game.t, r.state), used: r.used });
}
for (const v of [null, 5, 'x', {}, [], { t: 'atc' }, { t: 'x01', s: 1e9, o: '<b>', l: 99, players: 1 }, [{ n: 5, m: 9 }], [{ n: 25, m: 3 }], [{ n: 0 }], [{ n: 20, m: 3, x: 1 }], [{ n: 1.5, m: 1 }], [1], [{ n: 1, m: 1 }, { n: 1, m: 1 }, { n: 1, m: 1 }, { n: 1, m: 1 }]]) ask({ f: 'clean', v }, { game: R.cleanGame(v), darts: R.cleanDarts(v) });
// ---- matches and photos from the server (untrusted) ----
{
  const { cleanRemoteMatch, safePhoto } = await import('../../js/cloud.js'), { SUPABASE_URL: server } = await import('../../js/config.js');
  const photos = [null, undefined, 5, '', 'data:image/png;base64,AA', 'data:image/svg+xml;base64,AA', 'data:image/jpeg;base64,', 'data:image/webp,AA', 'DATA:image/png;base64,A', 'https://a.example/x.png', 'javascript:alert(1)', `${server}/storage/v1/object/public/avatars/u/1.jpg`, `${server}/storage/v1/object/public/other/1.jpg`, `${server}.evil.example/storage/v1/object/public/avatars/1.jpg`, ` ${server}/storage/v1/object/public/avatars/1.jpg`];
  for (const u of photos) ask({ f: 'photo', u, server }, safePhoto(u));
  const odd = () => one([null, 0, 5, -1.5, '', 'x', '12', ' 7 ', true, false, {}, { a: 1 }, 'ğ'.repeat(60), '😀'.repeat(30), 1e9, -725.5, ...photos.slice(4, 12)]);
  for (let i = 0; i < 3000; i++) {
    const n = int(0, 5) ? int(1, 4) : int(0, 17), d = { type: one([...types, ...types, 'x02', 5, null]), date: coin(0.9) ? int(0, 2e12) : odd(), players: Array.from({ length: n }, (_, k) => ({ id: 'p' + k, name: 'N' + k, hue: odd(), photo: one(photos), extra: odd() })), stats: Array.from({ length: n }, () => ({ avg: rnd() * 100 })), config: coin(0.8) ? { start: 501, players: [] } : one([null, 5, 'x', {}]), more: odd() };
    if (coin(0.4) && n) { const p = one(d.players); p[one(['name', 'id', 'hue', 'photo'])] = odd(); }
    if (coin(0.1)) d[one(['players', 'stats', 'date', 'type', 'id'])] = odd();
    if (coin(0.05) && n && Array.isArray(d.stats)) d.stats[0] = odd();
    if (coin(0.05) && n && Array.isArray(d.players)) d.players[0] = odd();
    const sent = JSON.parse(JSON.stringify(d)); ask({ f: 'remote', d: sent, id: 'row' + i, server }, cleanRemoteMatch(sent, 'row' + i));
  }
  for (const d of [null, 5, 'x', [], {}, true]) ask({ f: 'remote', d, id: 'r', server }, cleanRemoteMatch(d, 'r'));
}
// ---- darts ----
for (const out of ['double', 'straight', 'master']) for (let rem = -3; rem <= 185; rem++) for (const left of [1, 2, 3]) ask({ f: 'route', rem, left, out }, { route: D.checkoutRoute(rem, left, out), min: D.minCheckoutDarts(rem, out), one: D.isOneDartFinish(rem, out) });
for (let i = 0; i < 3000; i++) { const x = rnd() * 360 - 180, y = rnd() * 360 - 180; ask({ f: 'segment', x, y }, D.segmentAt(x, y)); }
for (const s of [0, 1, 7, 123456789, 999999999]) { const r = D.rng(s); ask({ f: 'rng', seed: s }, Array.from({ length: 20 }, r)); }
// ---- saved data ----
for (let i = 0; i < 200; i++) {
  const v = one([1, 2, 3, undefined]), raw = JSON.stringify({ ...(v ? { version: v } : {}), future: { keep: [1.5, 'ş', { a: null }] }, ...(coin(0.9) ? { settings: { hue: one([285, 50, 120]), lang: one(['tr', 'en']), other: 'x' } } : {}), profile: { localId: 'abc', name: one(['', 'Ayşe "A" \\ 😀\n']), ...(coin(0.8) ? { hue: one([285, 77]) } : {}), ...(coin() ? { country: 'TR' } : {}) }, players: [{ id: 'x', name: 'Ali', hue: 3, shape: 'gem' }], account: coin() ? null : { uid: 'u1', username: 'me', ...(coin() ? { displayName: 'Me!' } : {}), ...(coin() ? { avatar: 'https://a/b.jpg', country: 'DE' } : {}) }, friends: [{ id: one(['3f2', 'zz1', '00a', '7z', 'şa']), name: 'F' }], cloud: { a: 1 } });
  store.set('ninedarter:v1', raw); const S = await import('../../js/store.js?' + i), s = S.getState();
  ask({ f: 'load', raw }, { me: S.mePlayer(s), friends: s.friends.map(S.friendPlayer), state: JSON.parse(JSON.stringify(s)) }, { rust: (r) => { assert.deepEqual(JSON.parse(r.text), r.state); assert.ok(r.text.includes('"future":{"keep":[1.5,"ş",{"a":null}]}')); delete r.text; return r; } });
}
const nav = globalThis.navigator.language;
const { aggregateX01 } = await import('../../js/screens/stats.js');
for (let i = 0; i < 40; i++) { const l = matches.slice(i * 5, i * 5 + 60), pid = 'p' + int(0, 4), a = aggregateX01(l, pid); delete a.f9p; delete a.f9d; ask({ f: 'sum', matches: l, pid }, { ...a, won: l.map((m) => TM.isWinner(m, pid)), names: l.map(TM.winnerNames) }); }
const { t } = await import('../../js/i18n.js'), { getState, update } = await import('../../js/store.js'), { fmt1, fmtPct } = await import('../../js/ui.js');
const keys = [...new Set([...fs.readFileSync(new URL('../../js/i18n.js', import.meta.url), 'utf8').matchAll(/^\s*.*?'([a-zA-Z0-9_.]+)':/gm)].map((m) => m[1])), 'no.such.key'];
for (const lang of ['tr', 'en']) { update((s) => { s.settings.lang = lang; }); ask({ f: 'text', lang, keys }, keys.map((k) => t(k))); }
for (const x of [0, 0.5, 1.5, 2.5, 0.125, 0.005, 1.005, 1.15, 0.25, 33.335, 66.666, 100, 1e20, 1e-7, 123456789.125, -0.5, -0.05, ...Array.from({ length: 500 }, () => rnd() * 200), ...Array.from({ length: 300 }, () => int(0, 1600) / 8)]) ask({ f: 'num', x }, [fmt1(x), fmtPct(x), x.toFixed(1), x.toFixed(0), String(x)]);
for (const [a, b] of [['1.2.9', '1.2.8'], ['v1.2.10', '1.2.9'], ['1.2.5a', '1.2.5'], ['1.2.6', '1.2.5a'], ['2.0.0', '1.9.9'], ['0.25.0', '1.3.4'], ['1.3.4', '0.25.0'], ['0.0.9', '1.0.0'], ['0.1.10', '0.1.9'], ['nightly', '1.2.8'], ['1.2', '1.1.1'], ['1.2.3.4', '1.0.0'], ['1.2.3A', '1.0.0'], [' 1.3.0 ', '1.2.9']]) { ask({ f: 'newer', a, b }, N.newer(a, b)); ask({ f: 'newer', a: b, b: a }, N.newer(b, a)); }

const p = spawn(fileURLToPath(new URL('../target/release/nd-compare', import.meta.url)), { stdio: ['pipe', 'pipe', 'inherit'] }); let out = ''; p.stdout.setEncoding('utf8').on('data', (d) => (out += d));
const done = new Promise((r) => p.on('close', r)); p.stdin.write(asked.map((a) => a[0]).join('\n') + '\n'); p.stdin.end(); assert.equal(await done, 0);
const lines = out.trimEnd().split('\n'); assert.equal(lines.length, asked.length);
let bad = 0; const count = {};
lines.forEach((l, i) => {
  const [q, want, o] = asked[i], f = JSON.parse(q).f; count[f] = (count[f] || 0) + 1; let got = JSON.parse(l);
  try { if (o.rust) got = o.rust(got); assert.deepEqual(got, JSON.parse(JSON.stringify(want))); } catch (e) { if (bad++ < 5) console.log(q.slice(0, 600), '\n', String(e.message).slice(0, 1500)); }
});
console.log(JSON.stringify(count), bad ? `${bad} DIFFERENT` : 'all the same'); process.exit(bad ? 1 : 0);
