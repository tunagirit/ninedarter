// The recorded referees in a real browser: right clip, order, fallbacks and use without a network.
// node tests/caller.mjs [part of a name]   — needs ./build.sh
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
const { chromium } = createRequire(import.meta.url)('playwright');
const dist = process.env.DIST || fileURLToPath(new URL('../dist', import.meta.url)), BASE = '/ninedarter/';
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.webmanifest': 'application/json', '.mp3': 'audio/mpeg' };
let missing = new Set(), slow = 0, slowWorker = 0;
const srv = createServer(async (q, r) => { const p = new URL(q.url, 'http://x').pathname, f = p.slice(BASE.length); if (missing.has(f)) { r.writeHead(404); return r.end(); } if (slowWorker && f === 'sw.js') await new Promise((ok) => setTimeout(ok, slowWorker)); if (slow && f.startsWith('caller/')) await new Promise((ok) => setTimeout(ok, slow)); try { const b = await readFile(join(dist, f || 'index.html')); r.writeHead(200, { 'content-type': TYPES[extname(f || 'index.html')] || 'application/octet-stream' }); r.end(b); } catch { r.writeHead(404); r.end(); } });
await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
const url = `http://127.0.0.1:${srv.address().port}${BASE}`, browser = await chromium.launch({ channel: process.env.CHANNEL, args: ['--no-proxy-server'] }), say = (t) => console.log('✓', t);
const player = (i) => ({ id: 't' + i, name: ['Ada', 'Deniz'][i], hue: i * 40, shape: 'cookie', kind: 'offline' });
async function open(settings = {}, o = {}, start = 501, rules = {}) {
  const c = await browser.newContext({ locale: 'en-GB', serviceWorkers: 'block', viewport: { width: 420, height: 900 }, ...o });
  await c.route(/^https?:\/\/(?!127\.0\.0\.1)/, (r) => r.abort());
  await c.addInitScript(() => {
    window.__said = []; window.__clips = []; const names = new WeakMap(), bufs = new Map();
    if (window.speechSynthesis) speechSynthesis.speak = (u) => __said.push(u.text);
    const f = window.fetch; window.fetch = async (...a) => { const r = await f(...a), m = String(a[0]).match(/caller\/(\w+)\/([\w-]+)\.mp3/); if (m) { const g = r.arrayBuffer.bind(r); r.arrayBuffer = async () => { const b = await g(); names.set(b, (m[1] === 'tr' ? 'tr/' : '') + m[2]); return b; }; } return r; };
    const d = AudioContext.prototype.decodeAudioData; AudioContext.prototype.decodeAudioData = function (b, ok, no) { const n = names.get(b); return d.call(this, b, (x) => { bufs.set(x, n); ok?.(x); }, no); };
    const s = AudioBufferSourceNode.prototype.start; AudioBufferSourceNode.prototype.start = function (t) { __clips.push({ id: bufs.get(this.buffer), at: t, len: this.buffer.duration, now: this.context.currentTime }); return s.call(this, t); };
    const e = AudioBufferSourceNode.prototype.stop; AudioBufferSourceNode.prototype.stop = function (...a) { const x = __clips.find((y) => y.id === bufs.get(this.buffer)); if (x) x.cut = true; return e.apply(this, a); };
  });
  const p = await c.newPage(); p.errors = []; p.on('pageerror', (e) => p.errors.push(String(e))); p.setDefaultTimeout(8000);
  await p.goto(url); await p.waitForSelector('#app .shell');
  await p.evaluate(([settings, players, start, rules]) => {
    const k = 'ninedarter:v1', s = JSON.parse(localStorage.getItem(k) || '{}'); s.settings = { ...s.settings, lang: 'en', inputMode: 'keypad', askDoubles: false, ...settings };
    s.active = { id: 'seed', type: 'x01', actions: [], started: Date.now(), config: { players, start, in: 'straight', out: 'double', sets: false, fmt: 'first', legsN: 1, setsN: 1, legsToWin: 1, setsToWin: 1, rounds: 0, ...rules } }; localStorage.setItem(k, JSON.stringify(s));
  }, [settings, [player(0), player(1)], start, rules]);
  await p.goto(url + '#/game'); await p.reload(); await p.waitForSelector('.keypad'); return p;
}
const type = async (p, v) => { for (const d of String(v)) await p.locator('.keypad .key', { hasText: new RegExp(`^${d}$`) }).first().click(); await p.locator('.keypad .key.ok').first().click(); };
const until = async (what, f, ms = 6000) => { const t = Date.now(); for (;;) { const v = await f(); if (v) return v; if (Date.now() - t > ms) throw new Error('waited for: ' + what); await new Promise((r) => setTimeout(r, 50)); } };
const clips = (p) => p.evaluate(() => __clips), said = (p) => p.evaluate(() => __said), heard = (p, n) => until(n + ' clips', async () => { const c = await clips(p); return c.length >= n && c; });
const TESTS = {
  async 'scores are clips, and a new score cuts off the old one'() {
    const p = await open(); await type(p, 26); await heard(p, 1); await type(p, 180); const c = await heard(p, 2);
    assert.deepEqual(c.map((x) => x.id), ['26', '180']); assert.ok(c[1].at - c[1].now < .05 || c[1].at <= c[1].now); assert.deepEqual(await said(p), []); assert.deepEqual(p.errors, []);
  },
  async 'you require: two clips without a gap, after the score is over'() {
    const p = await open({}, {}, 301); await type(p, 180); await heard(p, 1); await type(p, 180); const c = await heard(p, 4);
    assert.deepEqual(c.map((x) => x.id), ['180', '180', 'require', '121']);
    assert.ok(c[2].at >= c[1].now + c[1].len - .05, 'waits for 180'); assert.ok(Math.abs(c[2].at + c[2].len - c[3].at) < .01, 'no gap'); assert.ok(!c[1].cut || c[0].id === c[1].id);
  },
  async 'bust is called no score, and the end of the match'() {
    const q = await open(); await type(q, 0); assert.equal((await heard(q, 1))[0].id, 'no-score');
    const p = await open({ callerLevel: 'big' }, {}, 40); await type(p, 60); await heard(p, 1); await type(p, 40);
    const c = await until('the match', async () => { const c = await clips(p); if (c.length > 1) return c; const b = p.locator('.dialog .actions .filled').first(); if (await b.count()) await b.click().catch(() => {}); return null; });
    assert.deepEqual(c.map((x) => x.id), ['no-score', 'match']);
  },
  async 'every leg and set by its number, then the match'() {
    const p = await open({ callerLevel: 'big' }, {}, 40, { sets: true, legsToWin: 2, setsToWin: 2, legsN: 2, setsN: 2 }), want = ['leg-1', 'leg-2', 'set-1', 'leg-1', 'set-2', 'leg-1', 'match'], ids = async () => (await clips(p)).map((x) => x.id);
    // who starts changes with every leg: a miss first when it is the other one's turn
    for (const [i, miss] of [0, 0, 0, 0, 1, 0, 1].entries()) {
      if (miss) await type(p, 0); await type(p, 40); const ok = p.locator('.dialog .actions .filled').first(); await ok.waitFor(); await ok.click();
      await until('call ' + i, async () => (await ids()).length > i); await p.waitForTimeout(250);
    }
    const got = await ids(); console.log('  ', got.join(' ')); assert.deepEqual(got, want);
  },
  async 'a clip that is not there or comes too late: the device speaks, once'() {
    const p = await open(); missing = new Set(['caller/en/41.mp3']); await type(p, 41); await until('the voice', async () => (await said(p)).length); assert.deepEqual(await said(p), ['41']);
    slow = 4000; await type(p, 45); await until('the voice', async () => (await said(p)).length > 1); await p.waitForTimeout(2500); assert.deepEqual(await said(p), ['41', '45']); assert.deepEqual(await clips(p), []); slow = 0; missing = new Set();
  },
  async 'the language of the referee is a setting of its own, and nothing is said when it is off'() {
    for (const [set, id] of [[{ lang: 'tr' }, 'tr/26'], [{ lang: 'tr', callerLang: 'en' }, '26'], [{ lang: 'en', callerLang: 'tr' }, 'tr/26'], [{ callerVoice: 'device' }, '26']]) { const p = await open(set); await type(p, 26); assert.equal((await heard(p, 1))[0].id, id); assert.deepEqual(await said(p), []); }
    const p = await open({ caller: false }); await type(p, 26); await p.waitForTimeout(500); assert.deepEqual(await clips(p), []); assert.deepEqual(await said(p), []);
  },
  async 'Turkish: what is left in one clip, no score for a bust, the leg, and the voice of the device as fallback'() {
    const p = await open({ callerLang: 'tr' }, {}, 301, { legsToWin: 2, legsN: 2 }); await type(p, 180); await heard(p, 1); await type(p, 180); const c = await heard(p, 3);
    assert.deepEqual(c.map((x) => x.id), ['tr/180', 'tr/180', 'tr/left-121']); assert.ok(c[2].at >= c[1].now + c[1].len - .05);
    const q = await open({ callerLang: 'tr', callerLevel: 'big' }, {}, 40, { legsToWin: 2, legsN: 2 }); await type(q, 60); await heard(q, 1); await type(q, 40); const ok = q.locator('.dialog .actions .filled').first(); await ok.waitFor(); await ok.click();
    assert.deepEqual((await heard(q, 2)).map((x) => x.id), ['tr/no-score', 'tr/leg-1']);
    const r = await open({ callerLang: 'tr' }); missing = new Set(['caller/tr/0.mp3', 'caller/tr/no-score.mp3']); await type(r, 0); await until('the voice', async () => (await said(r)).length); assert.deepEqual(await said(r), ['Sayı yok']);
  },
  async 'settings: Turkish or English, heard at once, the page keeps its language'() {
    const p = await open(); await p.goto(url + '#/settings'); const row = p.locator('.setting', { hasText: 'Referee' }), pick = (t) => row.locator('.seg', { hasText: t }).click(); await row.waitFor(); if (process.env.SHOTS) { await row.scrollIntoViewIfNeeded(); await p.screenshot({ path: join(process.env.SHOTS, 'caller.png') }); }
    assert.deepEqual((await row.locator('.seg').allInnerTexts()).map((x) => x.replace(/check|\s/g, '')), ['Turkish', 'English']); await pick('Turkish'); assert.equal((await heard(p, 1))[0].id, 'tr/180'); await pick('English'); assert.equal((await heard(p, 2))[1].id, '180'); assert.ok(await p.locator('text=Score caller').count());
  },
  async 'without a network after the first game'() {
    slowWorker = 6000; /* later than the first game */ const p = await open({ callerLang: 'tr' }, { serviceWorkers: 'allow' }); await until('all clips kept', () => p.evaluate(async () => (await caches.keys()).includes('nd-caller') && (await (await caches.open('nd-caller')).keys()).length === 379), 50000);
    await p.context().setOffline(true); await p.reload(); await p.waitForSelector('.keypad'); await type(p, 137); assert.equal((await heard(p, 1))[0].id, 'tr/137'); assert.deepEqual(await said(p), []);
  },
};
let bad = 0; for (const [name, f] of Object.entries(TESTS).filter(([k]) => !process.argv[2] || k.includes(process.argv[2]))) { missing = new Set(); slow = slowWorker = 0; try { await f(); say(name); } catch (e) { bad++; console.log('✗', name, '\n  ', String(e.message).slice(0, 700)); } }
await browser.close(); srv.close(); process.exitCode = bad ? 1 : 0;
