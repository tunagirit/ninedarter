import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Pipe, packDart, unpackDart, cleanState, cleanPic } from '../js/cam/link.js';

// v1.2.3: iki cihaz arasındaki hat — kaybolan, tekrarlanan ve sırası bozulan paketler
function rand(seed) { return () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 2 ** 32; }; }
function world(seed, loss) {
  const rnd = rand(seed), w = { t: 0, air: [], loss, got: { s: [], c: [] }, ends: {} };
  w.make = (role) => { const to = role === 's' ? 'c' : 's';
    return (w.ends[role] = new Pipe({ role, now: () => w.t, id: role + rnd(), onMessage: (m) => w.got[role].push(m.i),
      send: (p) => { const s = JSON.stringify(p); for (let k = rnd() < 0.1 ? 2 : 1; k--;) if (rnd() >= w.loss) w.air.push({ at: w.t + rnd() * 900, to, s }); } })); };
  w.run = (ms, each = () => {}) => { for (const end = w.t + ms; w.t < end; w.t += 50) { each(w.t);
    const due = w.air.filter((a) => a.at <= w.t); w.air = w.air.filter((a) => a.at > w.t); due.forEach((a) => w.ends[a.to].receive(JSON.parse(a.s)));
    if (w.t % 500 === 0) Object.values(w.ends).forEach((e) => e.tick()); } };
  return w;
}
const upto = (n) => Array.from({ length: n }, (_, i) => i);

test('Hat: paketlerin %40\'ı kaybolsa da her ok bir kez ve sırayla gelir', () => {
  for (let seed = 1; seed <= 25; seed++) {
    const w = world(seed, 0.4), s = w.make('s'), c = w.make('c'); let i = 0, j = 0;
    w.run(20000, (t) => { if (t % 700 === 0) c.push({ i: i++ }); if (t % 1900 === 0) s.push({ i: j++ }); });
    w.loss = 0; w.run(6000);
    assert.deepEqual(w.got.s, upto(i)); assert.deepEqual(w.got.c, upto(j)); assert.equal(c.q.length, 0);
  }
});
test('Hat: bağlantı kesilince bekler, dönünce kaldığı yerden sürer', () => {
  const w = world(3, 0), s = w.make('s'), c = w.make('c'); c.push({ i: 0 }); w.run(3000); assert.equal(s.lost, false);
  w.loss = 1; c.push({ i: 1 }); w.run(15000); assert.equal(s.lost, true); assert.deepEqual(w.got.s, [0]);
  w.loss = 0; w.run(5000); assert.equal(s.lost, false); assert.deepEqual(w.got.s, [0, 1]);
});
test('Hat: ekran yeniden açılınca eski oklar tekrar sayılmaz', () => {
  const w = world(5, 0); w.make('s'); const c = w.make('c'); c.push({ i: 0 }); c.push({ i: 1 }); w.run(3000);
  let peers = 0; c.onPeer = () => peers++;
  w.make('s'); w.run(6000); c.push({ i: 2 }); w.run(3000);
  assert.deepEqual(w.got.s, [0, 1, 2]); assert.equal(peers, 1);
});
test('Hat: karşı cihazdan gelen bozuk veri kabul edilmez', () => {
  const p = new Pipe({ role: 's', send() {}, onMessage() { throw new Error('no'); } });
  for (const x of [null, 5, {}, { r: 'c', e: 1, q: [], a: [] }, { r: 's', e: 'x', q: [[1, {}]], a: [] }, { r: 'c', e: 'x', q: [null, 3, ['1', {}], [0.5, {}]], a: [null, 0] }]) p.receive(x);
  assert.equal(unpackDart({ x: 'a', y: 1 }), null); assert.equal(unpackDart({ x: 1e9, y: 1 }), null); assert.equal(unpackDart(null), null);
  const d = unpackDart(packDart({ x: 0, y: 103, k: 0.5, dir: { x: 0, y: 1 }, sure: true, id: 4, seg: { n: 1, m: 1 } }));
  assert.equal(d.id, 4, 'düşen ok bu numarayla bulunur');
  assert.deepEqual([d.seg.n, d.seg.m, d.sure], [20, 3, true]);
  assert.equal(cleanState({ st: '<b>' }), null); assert.equal(cleanState({ st: 'error', er: 'x' }).error, null);
  assert.equal(cleanPic('https://evil.example/a.jpg'), null); assert.equal(cleanPic('data:image/svg+xml;base64,AAAA'), null); assert.ok(cleanPic('data:image/jpeg;base64,AAAA'));
});
