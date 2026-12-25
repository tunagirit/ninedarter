// The site itself: opens offline after the first visit, both versions keep each other's saved data, and how long the start takes.
// node tests/site.mjs   — needs ./build.sh
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { gzipSync } from 'node:zlib';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { data } from './fixture.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');
const app = fileURLToPath(new URL('..', import.meta.url)), DIR = { js: join(app, '..'), rust: process.env.DIST || join(app, 'dist') };
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png', '.webmanifest': 'application/json' };
let which = 'js'; const packed = new Map();
const srv = createServer(async (q, r) => { // one address for both versions, so they share the saved data; gzip like GitHub Pages
  const n = new URL(q.url, 'http://x').pathname.replace(/^\/ninedarter\//, '') || 'index.html', f = which === 'js' && /^(index\.html|sw\.js)$/.test(n) ? join(app, 'page', n) : join(DIR[which], n);
  try { if (!packed.has(f)) { const b = await readFile(f); packed.set(f, /woff2|png/.test(f) ? [b] : [gzipSync(b), 'gzip']); } const [b, enc] = packed.get(f); r.writeHead(200, { 'content-type': TYPES[extname(f)] || 'application/octet-stream', ...(enc ? { 'content-encoding': enc } : {}) }); r.end(b); } catch { r.writeHead(404); r.end(); }
});
await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
const url = `http://127.0.0.1:${srv.address().port}/ninedarter/`;
const browser = await chromium.launch({ channel: process.env.CHANNEL, args: ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', '--no-proxy-server'] });
const context = async (o = {}) => { const c = await browser.newContext({ viewport: { width: 390, height: 844 }, locale: 'tr-TR', ...o }); await c.routeWebSocket(/.*/, () => {}); await c.route(/^https?:\/\/(?!127\.0\.0\.1)/, (r) => r.abort()); await c.addInitScript(() => sessionStorage.setItem('nd-splash', '1')); return c; };
const saved = (p) => p.evaluate(() => JSON.parse(localStorage.getItem('ninedarter:v1')));
const drawn = (p) => p.waitForFunction(() => document.querySelector('#app .shell'));

// ---- saved data, there and back ----
{
  const c = await context({ serviceWorkers: 'block' }), p = await c.newPage(), first = { ...data({ theme: 'dark' }), somethingNew: { keep: [1, 'ş'] } };
  await p.goto(url); await p.evaluate((d) => localStorage.setItem('ninedarter:v1', JSON.stringify(d)), first);
  let before = null;
  for (const k of ['js', 'rust', 'js', 'rust']) {
    which = k; await p.goto('about:blank'); await p.goto(url + '#/settings'); await drawn(p);
    if (before) assert.deepEqual(await saved(p), before, 'opened in ' + k);
    await p.locator('.switch input').first().evaluate((e) => e.click()); await p.waitForTimeout(200); // makes it save
    const now = await saved(p); assert.deepEqual(now.somethingNew, first.somethingNew); assert.deepEqual(now.matches, first.matches); assert.deepEqual(now.players, first.players); before = now;
  }
  console.log(`saved data: ${first.matches.length} matches went JavaScript, Rust, JavaScript, Rust without a change`); await c.close();
}
// ---- offline ----
for (const k of ['js', 'rust']) {
  which = k; const c = await context(), p = await c.newPage(); await p.goto(url); await drawn(p);
  await p.evaluate(() => navigator.serviceWorker.ready); await p.waitForFunction(() => !!navigator.serviceWorker.controller); await p.waitForTimeout(800);
  await c.setOffline(true); srv.closeAllConnections(); which = 'nothing'; DIR.nothing = '/nonexistent';
  const q = await c.newPage(), wrong = []; q.on('pageerror', (e) => wrong.push(String(e))); await q.goto(url + '#/play/x01'); await drawn(q); await q.locator('.start-bar .btn').click(); await q.waitForFunction(() => location.hash === '#/game');
  assert.deepEqual(wrong, []); console.log(`offline, ${k}: opens and starts a match`); await c.close();
}
// ---- start ----
for (const [name, net, cpu] of [['fast computer', null, 1], ['phone: 4 times slower, 10 Mbit/s, 40 ms', { offline: false, latency: 40, downloadThroughput: 1.25e6, uploadThroughput: 1e6 }, 4]]) {
  for (const again of [false, true]) {
    const res = {};
    for (const k of ['js', 'rust']) {
      which = k; const l = []; let bytes = 0;
      for (let i = 0; i < 7; i++) {
        const c = await context(again ? {} : { serviceWorkers: 'block' }), p = await c.newPage();
        if (again) { await p.goto(url); await drawn(p); await p.evaluate(() => navigator.serviceWorker.ready); await p.waitForTimeout(500); }
        const s = await c.newCDPSession(p); await s.send('Network.enable'); if (net) await s.send('Network.emulateNetworkConditions', net); await s.send('Emulation.setCPUThrottlingRate', { rate: cpu });
        bytes = 0; s.on('Network.loadingFinished', (e) => { bytes += e.encodedDataLength; });
        await p.addInitScript(() => { const o = new MutationObserver(() => { if (document.querySelector('#app .shell')) { o.disconnect(); requestAnimationFrame(() => { window.__at = performance.now(); }); } }); o.observe(document, { childList: true, subtree: true }); });
        await p.goto('about:blank'); await p.goto(url); await p.waitForFunction(() => window.__at); l.push(await p.evaluate(() => window.__at)); await c.close();
      }
      l.sort((a, b) => a - b); res[k] = `${Math.round(l[3])} ms (${Math.round(l[0])}-${Math.round(l[6])})${again ? '' : `, ${Math.round(bytes / 1024)} KB`}`;
    }
    console.log(`start, ${name}, ${again ? 'second' : 'first'} visit: JavaScript ${res.js}; Rust ${res.rust}`);
  }
}
await browser.close(); srv.close();
