// The move from tunagirit.github.io/ninedarter to ninedarter.renstek.com, with both real addresses answered from app/dist (nothing goes to the internet).
// node tests/move.mjs   — needs ./build.sh
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { data, running, configs } from './fixture.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const dist = process.env.DIST || fileURLToPath(new URL('../dist', import.meta.url)), KEY = 'ninedarter:v1';
const OLD = 'https://tunagirit.github.io/ninedarter/', NEW = 'https://ninedarter.renstek.com/';
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png', '.webmanifest': 'application/json' };
const browser = await chromium.launch({ channel: process.env.CHANNEL });
/** A browser with empty storage. send: the switch in the page; down: the new address does not answer */
async function visitor({ send = true, down = false, init, before, after } = {}) {
  const c = await browser.newContext({ viewport: { width: 390, height: 844 }, locale: 'tr-TR', serviceWorkers: 'block' }), urls = [];
  await c.routeWebSocket(/.*/, () => {});
  await c.route(/.*/, async (r) => {
    const u = new URL(r.request().url()), at = [OLD, NEW].find((a) => u.href.startsWith(a)); urls.push(u.href);
    if (!at || (down && at === NEW)) return r.abort();
    const f = u.href.slice(at.length).split(/[?#]/)[0] || 'index.html';
    if (f === 'blank') return r.fulfill({ contentType: 'text/html', body: '' });
    try {
      let body = await readFile(join(dist, f));
      if (f === 'index.html') { const t = body.toString(), s = t.replace(/var SEND = (true|false);/, `var SEND = ${send};`); assert(/var SEND = (true|false);/.test(t)); body = s; }
      await r.fulfill({ contentType: TYPES[extname(f)] || 'application/octet-stream', body });
    } catch { await r.fulfill({ status: 404 }); }
  });
  await c.addInitScript(() => { try { sessionStorage.setItem('nd-splash', '1'); } catch {} });
  if (init) await c.addInitScript(init);
  const p = await c.newPage(), wrong = []; p.on('pageerror', (e) => wrong.push(String(e)));
  const put = async (at, d) => { await p.goto(at + 'blank'); await p.evaluate(([k, t]) => localStorage.setItem(k, t), [KEY, typeof d === 'string' ? d : JSON.stringify(d)]); };
  if (before) await put(OLD, before); if (after) await put(NEW, after);
  return { c, p, urls, wrong, put, async open(u) { await p.goto('about:blank'); await p.goto(u).catch((e) => { if (!/interrupted|ERR_ABORTED/.test(e.message)) throw e; }); await p.waitForFunction(() => document.querySelector('#app .shell'), null, { timeout: 15000 }); return p.url(); }, saved: () => p.evaluate((k) => JSON.parse(localStorage.getItem(k)), KEY), async end() { assert.deepEqual(wrong, []); await c.close(); } };
}
const ids = (l) => l.map((x) => x.id).sort(), same = (a, b, what) => assert.deepEqual(a, b, what);
const tests = {
  async 'everything arrives, and the page asked for opens'() {
    const d = { ...data({ theme: 'dark', lang: 'en' }), active: running(...configs()[0], 3) }; d.players[0].name = 'Şükrü 🎯 "x" & <b>';
    const v = await visitor({ before: d }), u = await v.open(OLD + '#/settings'), s = await v.saved();
    same(u, NEW + '#/settings'); for (const k of ['matches', 'players', 'active', 'paused', 'lastSetup', 'settings', 'profile']) same(s[k], d[k], k);
    same(await v.p.evaluate(() => document.documentElement.dataset.theme), 'dark'); assert(!v.urls.some((x) => x.includes('nd-move'))); 
    await v.p.goto(OLD + 'blank'); same(JSON.parse(await v.p.evaluate((k) => localStorage.getItem(k), KEY)), d, 'the old address keeps its copy'); await v.end();
  },
  async 'a second visit to the old address brings nothing back'() {
    const v = await visitor({ before: data() }); await v.open(OLD);
    await v.p.evaluate((k) => { const s = JSON.parse(localStorage.getItem(k)); s.matches = s.matches.slice(0, 2); s.players = []; localStorage.setItem(k, JSON.stringify(s)); }, KEY);
    same(await v.open(OLD), NEW); const s = await v.saved(); same([s.matches.length, s.players.length], [2, 0]); await v.end();
  },
  async 'played at the new address first: both sets of games are there once'() {
    const a = data(), b = data(); a.matches = a.matches.slice(0, 6); b.matches = b.matches.slice(4, 9); b.profile.localId = 'g-new'; b.players = b.players.slice(0, 1); b.settings.theme = 'dark';
    const mine = JSON.parse(JSON.stringify(b.matches).replaceAll('"me-local"', '"g-new"')); b.matches = mine;
    const v = await visitor({ before: a, after: b }); await v.open(OLD); const s = await v.saved();
    same(ids(s.matches), ids([...a.matches, ...b.matches.slice(2)])); same(ids(s.players), ids(a.players)); same(s.settings.theme, 'dark'); same(s.profile.localId, 'g-new'); assert(!JSON.stringify(s).includes('me-local')); 
    same(s.matches.map((m) => m.date), s.matches.map((m) => m.date).sort((x, y) => y - x)); await v.end();
  },
  async 'signed in: the games come along, the sign-in does not'() {
    const d = { ...data({ account: true }), active: { ...running(...configs()[0], 3), online: { id: 'o', me: 0 } } }, v = await visitor({ before: d });
    await v.p.evaluate(() => localStorage.setItem('ninedarter-auth', '{"access_token":"SECRET"}')); const seen = []; v.p.on('framenavigated', (f) => seen.push(f.url()));
    await v.open(OLD); const s = await v.saved(); same([s.account, s.active], [null, null]); same(s.matches.length, d.matches.length); same(s.profile.localId, d.profile.localId);
    assert(!JSON.stringify([seen, s]).includes('SECRET')); same(await v.p.evaluate(() => localStorage.getItem('ninedarter-auth')), null); assert(!JSON.stringify(s).includes('deniz@example.com')); await v.end();
  },
  async 'nothing saved: plain redirect'() { const v = await visitor(); same(await v.open(OLD), NEW); same((await v.saved()).matches, []); await v.end(); },
  async 'switched off: the old address stays'() { const v = await visitor({ send: false, before: data() }); same(await v.open(OLD), OLD); await v.end(); },
  async 'the new address does not answer: the app opens at the old one'() { const v = await visitor({ down: true, before: data() }); same(await v.open(OLD), OLD); same((await v.saved()).matches.length, data().matches.length); await v.end(); },
  async 'the Android app and a page on the home screen stay'() {
    for (const init of [() => { window.NDApp = { }; }, () => { Object.defineProperty(navigator, 'standalone', { value: true }); }]) { const v = await visitor({ init, before: data() }); await v.p.goto(OLD + '#/settings'); await v.p.waitForTimeout(1500); same(v.p.url(), OLD + '#/settings'); await v.c.close(); }
  },
  async 'a link from an e-mail is finished at the old address'() { const v = await visitor({ before: data() }); await v.p.goto(OLD + '#error_description=gone'); await v.p.waitForTimeout(1500); assert(v.p.url().startsWith(OLD)); await v.c.close(); },
  async 'too much for a link: stays, nothing is lost'() {
    const d = data(); let s = ''; while (s.length < 1.6e6) s += Math.random().toString(36).slice(2); d.players[0].photo = 'data:image/jpeg;base64,' + s;
    const v = await visitor({ before: d }); same(await v.open(OLD), OLD); same((await v.saved()).players[0].photo.length, d.players[0].photo.length); await v.end();
  },
  async '2000 games, the time it takes'() {
    const d = data(), m = d.matches; d.matches = Array.from({ length: 2000 }, (_, i) => ({ ...m[i % m.length], id: 'b' + i, date: m[0].date - i * 1e6 })); const size = JSON.stringify(d).length; if (size > 4.9e6) d.matches.length = Math.floor(2000 * 4.9e6 / size);
    const v = await visitor({ before: d }), t = Date.now(); same(await v.open(OLD), NEW); const ms = Date.now() - t; same((await v.saved()).matches.length, d.matches.length); await v.end(); return `${d.matches.length} games, ${(JSON.stringify(d).length / 1e6).toFixed(1)} MB, ${ms} ms`;
  },
  async 'a link made by somebody else'() {
    const v = await visitor({ after: data() }), evil = { ...data(), players: [{ id: 'evil', name: 'evil' }], matches: [] }, link = NEW + '#nd-move=0' + Buffer.from(JSON.stringify(evil)).toString('base64url');
    let asked = 0; v.p.on('dialog', (x) => { asked++; x.dismiss(); }); await v.open(link); assert(!JSON.stringify(await v.saved()).includes('evil')); same([asked, v.p.url()], [1, NEW]);
    await v.p.goto(NEW + 'blank'); await v.p.evaluate((l) => { location.href = l; }, link.replace(NEW, NEW + '?x=1')); await v.p.waitForFunction(() => document.querySelector('#app .shell')); assert(!JSON.stringify(await v.saved()).includes('evil')); same(asked, 1, 'from another page: not even asked');
    for (const bad of ['0%%%', '1AAAA', '', '0' + Buffer.from('null').toString('base64url')]) { v.p.removeAllListeners('dialog'); v.p.on('dialog', (x) => x.accept()); await v.open(NEW + '#nd-move=' + bad); same((await v.saved()).matches.length, data().matches.length); }
    await v.end();
  },
};
let bad = 0; const run = async ([name, f]) => { try { const r = await f(); console.log('ok   ' + name + (r ? `: ${r}` : '')); } catch (e) { bad++; console.log('FAIL ' + name + '\n' + String(e.stack).slice(0, 900)); } };
const todo = Object.entries(tests); await Promise.all([0, 1, 2, 3].map(async () => { while (todo.length) await run(todo.shift()); }));
await browser.close(); process.exit(bad ? 1 : 0);
