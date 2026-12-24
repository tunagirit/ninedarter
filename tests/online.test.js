import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cleanGame, configOf, cleanDarts, fold } from '../js/online/rules.js';

// v1.2.7: online maç — iki cihaz aynı listeden aynı sonucu çıkarmalı, bozuk veri maçı bozmamalı
const P = [{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }];
const x01 = configOf(cleanGame({ t: 'x01', s: 501, o: 'double', l: 1 }), P, 0), run = (log, c = x01, t = 'x01') => fold(t, c, log);
const T20 = { n: 20, m: 3 };

test('Online: sıra kimdeyse onun turu sayılır', () => {
  const r = run([{ b: 1, a: { score: 60 } }, { b: 0, a: { score: 60 } }, { b: 0, a: { score: 100 } }, { b: 1, a: { darts: [T20, T20, T20] } }]);
  assert.deepEqual(r.used, [false, true, false, true]); assert.deepEqual(r.state.remaining, [441, 321]);
});
test('Online: yalnızca kendi son turu geri alınır', () => {
  const r = run([{ b: 0, a: { score: 60 } }, { b: 1, a: { undo: 1 } }, { b: 1, a: { score: 45 } }, { b: 0, a: { undo: 1 } }, { b: 1, a: { undo: 1 } }, { b: 1, a: { score: 41 } }]);
  assert.deepEqual(r.used, [true, false, true, false, true, true]); assert.deepEqual(r.state.remaining, [441, 460]);
});
test('Online: rakipten gelen bozuk veri yok sayılır', () => {
  const bad = [null, 5, {}, { score: 179 }, { score: 181 }, { score: '60' }, { score: -3 }, { darts: [] }, { darts: [T20, T20, T20, T20] }, { darts: [{ n: 21, m: 1 }] }, { darts: [{ n: 25, m: 3 }] }, { darts: 'x' }, { tap: { s: 0, n: 20, m: 3 } }, { bull: 50 }];
  const r = run(bad.map((a) => ({ b: 0, a }))); assert.ok(r.used.every((u) => !u)); assert.equal(r.actions.length, 0);
  assert.equal(cleanGame({ t: 'atc' }), null); assert.equal(cleanGame('x'), null);
  assert.deepEqual(cleanGame({ t: 'x01', s: 1e9, o: '<b>', l: 99, players: 1 }), { t: 'x01', s: 501, o: 'double', l: 1 });
  assert.equal(cleanDarts([{ n: 5, m: 9 }]), null);
});
test('Online: bitiş, imkânsız bitiş ve maç sonrası', () => {
  const pre = [{ b: 0, a: { score: 180 } }, { b: 1, a: { score: 0 } }, { b: 0, a: { score: 180 } }, { b: 1, a: { score: 0 } }];
  let r = run([...pre, { b: 0, a: { score: 141, dartsUsed: 1 } }, { b: 1, a: { undo: 1 } }, { b: 0, a: { undo: 1 } }]);
  assert.equal(r.state.finished, true); assert.equal(r.state.winner, 0); assert.deepEqual(r.used.slice(-3), [true, false, false]); assert.equal(r.actions.at(-1).dartsUsed, 3, '141 üç oktan azla bitmez');
  r = run([{ b: 0, a: { score: 342 } }, { b: 0, a: { score: 180 } }, { b: 1, a: { score: 0 } }, { b: 0, a: { score: 162 } }, { b: 1, a: { score: 0 } }, { b: 0, a: { score: 159 } }]);
  assert.equal(r.state.finished, false, '159 bitirilemez');
});
test('Online: rastgele araya giren mesajlarda iki taraf hep aynı', () => {
  let seed = 7; const rnd = () => (seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32;
  for (let k = 0; k < 40; k++) {
    const t = k % 2 ? 'cricket' : 'x01', c = configOf(cleanGame(k % 2 ? { t, m: 'cricket', l: 1 } : { t, s: 301, o: 'straight', l: 2 }), P, k % 3 === 0 ? 1 : 0), log = [];
    for (let i = 0; i < 60; i++) log.push({ b: rnd() < 0.5 ? 0 : 1, a: rnd() < 0.15 ? { undo: 1 } : t === 'x01' && rnd() < 0.5 ? { score: (rnd() * 100) | 0 } : { darts: Array.from({ length: 3 }, () => ({ n: 15 + ((rnd() * 6) | 0), m: 1 + ((rnd() * 3) | 0) })) } });
    const all = run(log, c, t), kept = run(log.filter((_, i) => all.used[i]), c, t);
    assert.deepEqual(all.actions, kept.actions); assert.deepEqual(all.state, run(JSON.parse(JSON.stringify(log)), c, t).state);
  }
});
