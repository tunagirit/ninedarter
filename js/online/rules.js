// v1.2.7 online play — both devices work out the match from the same list of visits. Pure logic, runs in the node tests.
// Everything that comes from the other player is untrusted: odd games and visits are ignored, on both sides in the same way.
import * as x01 from '../engines/x01.js';
import * as cricket from '../engines/cricket.js';
import { isValidVisitScore, minCheckoutDarts } from '../darts.js';

const ENG = { x01, cricket };
const pick = (v, list, def) => (list.includes(v) ? v : def);
export const STARTS = [301, 501, 701], OUTS = ['double', 'straight', 'master'], CMODES = ['cricket', 'tactics'], MAX_LEGS = 7;

/** The short form that is stored on the server: { t, s, o, l } or { t, m, l }. Returns null when it is not a game. */
export function cleanGame(g) {
  if (!g || typeof g !== 'object') return null;
  const l = Number.isInteger(g.l) && g.l >= 1 && g.l <= MAX_LEGS ? g.l : 1;
  if (g.t === 'x01') return { t: 'x01', s: pick(g.s, STARTS, 501), o: pick(g.o, OUTS, 'double'), l };
  if (g.t === 'cricket') return { t: 'cricket', m: pick(g.m, CMODES, 'cricket'), l };
  return null;
}
/** The match configuration both sides use. players: [host, guest] */
export function configOf(g, players, first) {
  const base = { players, first: first === 1 ? 1 : 0 };
  if (g.t === 'x01') return { ...base, start: g.s, in: 'straight', out: g.o, sets: false, fmt: 'first', legsN: g.l, setsN: 1, legsToWin: g.l, setsToWin: 1, rounds: 0 };
  return { ...base, mode: g.m, scoring: 'penalty', no1011: false, rounds: 0, legsToWin: g.l, selfScore: true };
}

const dart = (d) => {
  const n = d?.n, m = d?.m;
  if (n === 0) return { n: 0, m: 1 };
  if (!Number.isInteger(n) || !((n >= 1 && n <= 20) || n === 25) || !Number.isInteger(m) || m < 1 || m > (n === 25 ? 2 : 3)) return null;
  return { n, m };
};
export function cleanDarts(l) { if (!Array.isArray(l) || !l.length || l.length > 3) return null; const o = l.map(dart); return o.every(Boolean) ? o : null; }
/** A visit as the engines expect it, or null. s: the state it is played in. */
export function cleanAct(type, a, s) {
  if (!a || typeof a !== 'object') return null;
  if (a.darts) { const darts = cleanDarts(a.darts); return darts && { darts }; }
  if (type !== 'x01' || !isValidVisitScore(a.score)) return null;
  const before = s.remaining[s.side], out = { score: a.score, dbl: Number.isInteger(a.dbl) && a.dbl >= 0 && a.dbl <= 3 ? a.dbl : 0 };
  if (a.score === before) { const min = minCheckoutDarts(before, s.rules.out); if (!min) return null; out.dartsUsed = Number.isInteger(a.dartsUsed) ? Math.min(3, Math.max(min, a.dartsUsed)) : 3; }
  return out;
}

/** log: [{ b: 0 | 1 (who sent it), a: action }]. Returns { actions, by, state, used } — used[i]: did entry i count? */
export function fold(type, config, log) {
  const e = ENG[type]; let actions = [], by = [], state = e.compute(config, actions); const used = [];
  for (const { b, a } of log) {
    let ok = false;
    if (state.finished) ok = false;
    else if (a?.undo) { if (by.length && by[by.length - 1] === b) { actions = actions.slice(0, -1); by = by.slice(0, -1); state = e.compute(config, actions); ok = true; } }
    else if (state.current === b) { const c = cleanAct(type, a, state); if (c) { actions = [...actions, c]; by = [...by, b]; state = e.compute(config, actions); ok = true; } }
    used.push(ok);
  }
  return { actions, by, state, used };
}
