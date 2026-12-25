// Saved data for the browser comparison: made-up players and finished games of every kind, played by random numbers.
const store = new Map(); globalThis.localStorage ??= { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) };
const X = await import('../../js/engines/x01.js'), C = await import('../../js/engines/cricket.js'), T = await import('../../js/engines/training.js'), D = await import('../../js/darts.js');
export const E = { x01: X, cricket: C, atc: T.atc, bobs27: T.bobs, checkout: T.checkout, c121: T.c121, doubles: T.doubles, shanghai: T.shanghai };
export const NOW = Date.UTC(2026, 5, 15, 17, 30);
export function random(seed) { return () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }

const ME = { id: 'me-local', name: 'Deniz', hue: 50, shape: 'cookie', kind: 'me', country: 'TR' };
export const UID = '11111111-2222-4333-8444-555555555555', FRIEND = '99999999-2222-4333-8444-555555555555', FRIEND2 = '2a999999-2222-4333-8444-555555555555';
const OFF = [{ id: 'p-ada', name: 'Ada', hue: 262, shape: 'cookie', kind: 'offline' }, { id: 'p-can', name: 'Can', hue: 20, shape: 'flower', kind: 'offline' }, { id: 'p-ece', name: 'Ece', hue: 150, shape: 'clover', kind: 'offline' }];
const BOT = (n) => ({ id: 'bot-' + n + '-x', name: 'Bot ' + n, bot: n, hue: 200 + n * 8, shape: 'gem' });

const x01 = (players, o = {}) => ({ players, start: 501, in: 'straight', out: 'double', sets: false, fmt: 'first', legsN: 2, setsN: 1, legsToWin: 2, setsToWin: 1, rounds: 0, first: 0, ...o });
const cricket = (players, o = {}) => ({ players, mode: 'cricket', scoring: 'penalty', no1011: false, rounds: 0, legsToWin: 1, selfScore: true, first: 0, ...o });
export function play(type, config, rnd, max = 400) {
  const int = (a, b) => a + Math.floor(rnd() * (b - a + 1)), coin = (p) => rnd() < p;
  const dart = () => { const r = rnd(); return r < 0.1 ? { n: 0, m: 1 } : r < 0.2 ? { n: 25, m: int(1, 2) } : { n: int(15, 20), m: [1, 1, 1, 2, 3, 3][int(0, 5)] }; };
  const act = {
    x01: (s) => { const rem = s.remaining[s.side], route = D.checkoutRoute(rem, 3, config.out); if (s.bulloff) return { bull: [0, 25, 50][int(0, 2)] }; if (route && coin(0.4)) return { darts: route }; if (rem > 170 && coin(0.5)) return { score: int(20, 140), dbl: 0 }; return { darts: [dart(), dart(), dart()] }; },
    cricket: (s) => (s.bulloff ? { bull: [0, 25, 50][int(0, 2)] } : { darts: [dart(), dart(), dart()] }),
    atc: () => ({ hits: [coin(0.5), coin(0.5), coin(0.5)] }), bobs27: () => ({ hits: int(0, 2) }), doubles: () => ({ hits: int(0, 2) }),
    c121: () => (coin(0.5) ? { ok: true, darts: int(1, 3) * 3 } : { ok: false, darts: 9 }), checkout: () => (coin(0.5) ? { ok: true, darts: int(1, 3) } : { ok: false, darts: 3 }),
    shanghai: () => ({ darts: [int(0, 3), int(0, 1), int(0, 2)].map((m) => ({ m })) }),
  }[type];
  const actions = []; let s = E[type].compute(config, actions);
  while (!s.finished && actions.length < max) { actions.push(act(s)); s = E[type].compute(config, actions); }
  return { actions, s };
}
function record(i, type, config, rnd) {
  const { actions, s } = play(type, config, rnd), date = NOW - (i + 1) * 20.3 * 36e5, w = s.winner;
  const m = { id: 'm' + i, type, date, ended: date + 11 * 60000, config, actions, players: config.players, stats: E[type].stats(s, config) };
  if (s.tie) m.tie = true;
  if (config.teams) { m.winner = null; m.winners = w == null ? [] : config.teams[w].map((k) => config.players[k].id); } else m.winner = w == null ? null : config.players[w].id;
  return m;
}
export function configs() {
  const [ada, can, ece] = OFF;
  return [
    ['x01', x01([ME, ada])], ['x01', x01([ME, BOT(5)], { fmt: 'best', legsN: 3 })], ['x01', x01([ME, ada, can], { start: 301, legsToWin: 1, legsN: 1, out: 'master' })], ['x01', x01([ME, ada, can, ece], { teams: [[0, 2], [1, 3]], start: 301 })],
    ['x01', x01([ME, can], { sets: true, setsN: 2, setsToWin: 2, start: 170 })], ['x01', x01([ada, ME], { start: 701, legsToWin: 1, legsN: 1, rounds: 10 })], ['x01', x01([ME])], ['x01', x01([ece, ME], { in: 'double', out: 'straight' })],
    ['cricket', cricket([ME, ada])], ['cricket', cricket([ME, ada, can], { mode: 'tactics', scoring: 'master', no1011: true })], ['cricket', cricket([ME, ada], { mode: 'fullboard', scoring: 'none' })], ['cricket', cricket([ME, can], { mode: 'akyaka', scoring: 'none', legsToWin: 2 })],
    ['cricket', cricket([ME, ada, can, ece], { teams: [[0, 1], [2, 3]] })],
    ['atc', { players: [ME, ada], mode: 'any', bull: true, skip: false }], ['atc', { players: [ME], mode: 'double', bull: false, skip: false }], ['bobs27', { players: [ME], outAtZero: false }], ['bobs27', { players: [ME, ada], outAtZero: false }],
    ['checkout', { players: [ME], min: 41, max: 100, rounds: 10, seed: 5 }], ['c121', { players: [ME], start: 121, rounds: 10, failReset: 'down' }], ['doubles', { players: [ME, can] }], ['shanghai', { players: [ME, ada], rounds: 7 }], ['shanghai', { players: [ME], rounds: 20 }],
  ];
}
/** A running match with `n` visits */
export function running(type, config, n, seed = 3) {
  return { id: 'run', type, config, actions: play(type, config, random(seed), n).actions, started: NOW - 6e5 };
}
export function data({ lang = 'tr', theme = 'light', empty = false, account = false, settings = {}, ...more } = {}) {
  const rnd = random(77);
  const base = {
    version: 3, settings: { theme, hue: 50, lang, caller: true, callerVoice: '', vibrate: true, askDoubles: true, hints: true, inputMode: 'keypad', botSpeed: 900, uiScale: 'medium', startAnim: false, ...settings },
    profile: { localId: ME.id, name: empty ? '' : 'Deniz', photo: null, hue: 50, shape: 'cookie', linked: false, country: empty ? null : 'TR' },
    players: empty ? [] : OFF.map(({ kind, ...p }) => ({ ...p, created: NOW })), matches: empty ? [] : configs().map(([t, c], i) => record(i, t, c, rnd)),
    active: null, paused: [], lastSetup: {}, account: null, friends: [], friendReqs: [], inbox: { convs: [], unread: 0 }, cloud: {},
  };
  if (account) {
    base.account = { uid: UID, email: 'deniz@example.com', username: 'deniz_d', displayName: 'Deniz', avatar: null, country: 'TR' };
    Object.assign(base.profile, { localId: UID, linked: true });
    base.matches = JSON.parse(JSON.stringify(base.matches).replaceAll('"me-local"', `"${UID}"`));
    base.matches.forEach((m) => { m.synced = true; });
    const stats = { avg: 48.27, f9: 55.1, coPct: 21.4, matches: 31, wins: 12, multi: 25, t180: 2, t140: 9, t100: 40, hiCo: 104, best: 21, high: 180, cricket: 4, mpr: 1.87, total: 40 };
    base.friends = [{ id: FRIEND, name: 'Efe', username: 'efe_k', photo: null, country: 'GB-SCT', stats, fid: 'f1', since: new Date(NOW - 40 * 864e5).toISOString() }, { id: FRIEND2, name: 'Mina', username: 'mina', photo: null, country: null, stats: {}, fid: 'f2', since: null }];
    base.friendReqs = [{ id: '3b999999-2222-4333-8444-555555555555', name: 'Aras', username: 'aras9', photo: null, country: 'DE', stats: {}, fid: 'f3', incoming: true, at: new Date(NOW - 36e5).toISOString() }, { id: '4c999999-2222-4333-8444-555555555555', name: 'Su', username: 'su', photo: null, country: null, stats: {}, fid: 'f4', incoming: false, at: new Date(NOW - 36e5).toISOString() }];
    base.inbox = { convs: [{ id: FRIEND, last: { id: 'x1', sender: FRIEND, recipient: UID, body: 'Akşam oynayalım mı?', created_at: new Date(NOW - 6e5).toISOString(), read_at: null }, unread: 2 }], unread: 2, at: NOW };
    base.matches[0] = JSON.parse(JSON.stringify(base.matches[0]).replaceAll('"p-ada"', `"${FRIEND}"`).replaceAll('"Ada"', '"Efe"'));
  }
  return { ...base, ...more };
}
export { ME, OFF, BOT, x01, cricket };
