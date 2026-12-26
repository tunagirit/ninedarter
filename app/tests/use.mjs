// Uses the built site like a player on a phone, from the first visit to the backup. The camera looks at a drawn board (../tests/board-sim.js).
// node tests/use.mjs [camera|play|games|keep]   — needs ./build.sh; DIST= another copy of the site, BASE= its path, SHOTS= a folder for pictures
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { extname, join } from 'node:path';
import { camera, render } from '../../tests/board-sim.js';
globalThis.localStorage ??= { getItem: () => null, setItem() {} };
const X = await import('../../js/engines/x01.js');
const { chromium, devices } = createRequire(import.meta.url)('playwright');
const dist = process.env.DIST || fileURLToPath(new URL('../dist', import.meta.url)), BASE = process.env.BASE || '/ninedarter-rust/', only = process.argv[2];
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png', '.webmanifest': 'application/json' };
const srv = createServer(async (q, r) => { const p = new URL(q.url, 'http://x').pathname; try { assert(p.startsWith(BASE)); const f = join(dist, p.slice(BASE.length) || 'index.html'), b = await readFile(f); r.writeHead(200, { 'content-type': TYPES[extname(f)] || 'application/octet-stream' }); r.end(b); } catch { r.writeHead(404); r.end(); } });
await new Promise((ok) => srv.listen(0, '127.0.0.1', ok));
const url = `http://127.0.0.1:${srv.address().port}${BASE}`;
const browser = await chromium.launch({ channel: process.env.CHANNEL, args: ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', '--no-proxy-server'] });
async function phone(o = {}) {
  const c = await browser.newContext({ ...devices['Pixel 7'], locale: 'tr-TR', serviceWorkers: 'block', acceptDownloads: true, ...o });
  await c.routeWebSocket(/.*/, () => {}); await c.route(/^https?:\/\/(?!127\.0\.0\.1)/, (r) => r.abort());
  await c.addInitScript(() => { // a camera whose picture the test decides
    window.__said = []; navigator.vibrate = () => true; if (window.speechSynthesis) speechSynthesis.speak = (u) => { window.__said.push(u.text); setTimeout(() => u.onend?.(), 5); };
    const v = document.createElement('canvas'); v.width = 1280; v.height = 720; const g = v.getContext('2d'); let now = null; window.__show = async (b) => { const s = atob(b), d = new Uint8ClampedArray(s.length); for (let i = 0; i < s.length; i++) d[i] = s.charCodeAt(i); now = new ImageData(d, 1280, 720); };
    setInterval(() => { if (now) g.putImageData(now, 0, 0); }, 40);
    if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = async () => v.captureStream(25);
  });
  const p = await c.newPage(); p.errors = []; p.on('pageerror', (e) => p.errors.push(String(e))); p.on('console', (m) => { if (m.type() === 'error' && !/Failed to load|ERR_/.test(m.text())) p.errors.push(m.text().slice(0, 300)); });
  p.setDefaultTimeout(8000); p.on('dialog', (d) => d.accept()); await p.goto(url); await p.waitForSelector('#app .shell'); return p;
}
const saved = (p) => p.evaluate(() => JSON.parse(localStorage.getItem('ninedarter:v1')));
const text = async (p) => (await p.locator('#app').innerText()).replace(/\s+/g, ' ');
const until = async (what, f, ms = 15000) => { const t = Date.now(); for (;;) { const v = await f().catch(() => null); if (v) return v; if (Date.now() - t > ms) throw new Error('waited for: ' + what); await new Promise((r) => setTimeout(r, 80)); } };
const tap = (p, s) => p.locator(s).first().tap();
const type = async (p, v) => { for (const d of String(v)) await p.locator('.keypad .key', { hasText: new RegExp(`^${d}$`) }).first().tap(); await tap(p, '.keypad .key.ok'); };
const say = (...a) => console.log('✓', ...a);
let n = 0; const shot = async (p, name) => process.env.SHOTS && p.screenshot({ path: join(process.env.SHOTS, `${name}.png`) });
const PARTS = {
  /** X01 with the keypad, from an empty device: players, bust, undo, checkout, result, history, statistics, rematch */
  async play() {
    const p = await phone(); n = 0; assert.match(await text(p), /Oyna|Hızlı|Maç/); await shot(p, 'home');
    await p.goto(url + '#/play/x01'); await tap(p, '.btn.block'); await tap(p, '.pick-row.add'); await p.fill('.dialog .textfield', 'Ayşe'); await p.keyboard.press('Enter'); await p.waitForTimeout(200); await tap(p, '.dialog .actions .filled');
    await p.locator('.card').nth(1).locator('.bgroup').nth(0).locator('.seg').filter({ hasText: '301' }).tap(); await shot(p, 'setup');
    await tap(p, '.start-bar .btn'); await until('the game or who starts', async () => (await saved(p)).active || (await p.locator('.dialog').count()));
    if (!(await saved(p)).active) { await shot(p, 'starter'); await tap(p, '.start-opt.quiet'); }
    await until('the game', async () => (await saved(p)).active); const cfg = (await saved(p)).active.config; assert.equal(cfg.start, 301); assert.equal(cfg.players.length, 2);
    const left = async () => p.locator('.pcard').allInnerTexts();
    const has = async (v) => until(`${v} left`, async () => (await left()).some((t) => new RegExp(`(^|\\s)${v}(\\s|$)`).test(t)));
    await type(p, 180); await has(121); await type(p, 60); await has(241); await shot(p, 'game');
    await type(p, 140); await p.waitForTimeout(400); while (await p.locator('.dialog').count()) { await p.locator('.dialog .key, .dialog .btn').first().tap(); await p.waitForTimeout(300); } await has(121); // more than what is left
    const before = (await saved(p)).active.actions.length; await p.locator('.btn:has-text("undo")').first().tap(); await until('one step back', async () => (await saved(p)).active.actions.length === before - 1);
    // the same player again: 121 is a finish; the match is best of some legs, so go on until it ends
    for (let i = 0; i < 40 && (await saved(p)).active; i++) {
      const a = (await saved(p)).active, now = X.compute(a.config, a.actions), rem = now.remaining[now.side], v = rem === 301 ? 180 : rem === 121 ? 121 : 45;
      const k = (await saved(p)).active.actions.length; await type(p, v);
      await p.waitForTimeout(250); for (let j = 0; j < 4 && (await p.locator('.dialog').count()); j++) { await p.locator('.dialog .btn.filled, .dialog .key, .dialog button:not(.text):not(.icon-btn)').last().tap(); await p.waitForTimeout(300); }
      await until('the visit is in', async () => { const s = await saved(p); return !s.active || s.active.actions.length > k; });
    }
    await until('the result', async () => p.url().includes('#/result')); await p.waitForTimeout(400); await shot(p, 'result');
    const m = (await saved(p)).matches[0]; assert(m && m.winner !== null); say('play: 301 from an empty device, bust, undo, finish; said:', (await p.evaluate(() => window.__said)).slice(0, 6).join(' / ') || 'nothing');
    for (const at of ['#/history', '#/stats', '#/profile', '#/settings', '#/arena', '#/online', '#/train', '#/messages', '#/']) { await p.goto(url + at); await p.waitForTimeout(250); assert((await text(p)).length > 40, at); }
    await p.goto(url + '#/history'); await until('the match in the history', async () => /Ayşe/.test(await text(p))); assert.deepEqual(p.errors, []); say('play: every page opens, the match is in the history');
    await p.context().close();
  },
  /** A 301 leg scored by the camera alone */
  async camera() {
    const cam = camera({ pos: [470, -160, 760], w: 1280, h: 720, roll: 0.04 }), O = { ss: 1, noise: 4, shadow: [-0.3, -0.35, 0] }; let seed = 1;
    const show = async (p, darts, o = {}) => p.evaluate((b) => window.__show(b), Buffer.from(render(cam, darts, { ...O, seed: ++seed, ...o }).data).toString('base64'));
    const at = (n, ring, off = 0) => { const B = [20, 1, 18, 4, 13, 6, 10, 15, 2, 17, 3, 19, 7, 16, 8, 11, 14, 9, 12, 5], a = ((B.indexOf(n) * 18 + off) * Math.PI) / 180, r = { T: 103, D: 166, S: 135 }[ring]; return { x: Math.sin(a) * r, y: Math.cos(a) * r, tilt: [0.03, 0.13], n: `${ring}${n}` }; };
    const p = await phone(); await p.goto(url + '#/play/x01'); await p.locator('.card').nth(1).locator('.bgroup').nth(0).locator('.seg').filter({ hasText: '301' }).tap(); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active);
    await show(p, []); await tap(p, '.btn:has-text("photo_camera")'); await p.waitForTimeout(300); if (await p.locator('.cam-where .list-item').count()) await tap(p, '.cam-where .list-item'); await tap(p, '.dialog .btn.filled, .scrim .btn.filled');
    const t = Date.now(); await until('the board is found', async () => /play_arrow/.test(await text(p)), 25000); await shot(p, 'cam-found'); const found = Date.now() - t; await p.locator('.btn:has-text("play_arrow")').first().tap();
    const status = () => p.locator('.cam-status').innerText(); await until('ready', async () => !/hourglass/.test(await status()), 20000); say(`camera: the board is found by itself after ${(found / 1000).toFixed(1)} s, then: ${(await status()).replace(/\s+/g, ' ')}`);
    const visit = async (darts, o = {}) => {
      const k = (await saved(p)).active.actions.length, seen = [];
      for (let i = 0; i < darts.length; i++) { await show(p, darts.slice(0, i + 1)); const s = await until(`dart ${i + 1} (${darts[i].n})`, async () => { const l = (await p.locator('.cam-slots > *').allInnerTexts()).map((x) => x.replace(/\s+/g, ' ').trim()).filter((x) => /\d|MISS|Iska/.test(x)); return l.length > i ? l : null; }, 8000); seen.push(s[i]); if (o.hand && i === 0) { await show(p, darts.slice(0, 1), { hand: { x: 60, y: 40, r: 110 } }); await p.waitForTimeout(900); await show(p, darts.slice(0, 1)); await p.waitForTimeout(600); } if (o.light && i === 1) { await show(p, darts.slice(0, 2), { light: 0.8 }); await p.waitForTimeout(900); await show(p, darts.slice(0, 2)); await p.waitForTimeout(500); } }
      if (o.shot) await shot(p, o.shot);
      await until('the visit is entered by itself', async () => { const s = await saved(p); return !s.active || s.active.actions.length > k; }, 15000);
      await show(p, []); await p.waitForTimeout(1500); const s = await saved(p), l = (s.active || s.matches[0]).actions; console.log('   threw', darts.map((d) => d.n).join(' '), '| shown', seen.join(', '), '| saved', JSON.stringify(l.at(-1)).slice(0, 150)); return l.at(-1);
    };
    await visit([at(20, 'T', -3), at(20, 'T', 3), at(19, 'S')], { shot: 'cam-darts' }); // 301 - 139 = 162
    await visit([at(20, 'S', 4), at(5, 'S'), at(1, 'S')], { hand: true }); // 136
    await visit([at(20, 'T'), at(20, 'T', 5), at(20, 'S')], { light: true }); // more than 136: bust
    const s = await saved(p), sum = async () => (await p.locator('.pcard').first().innerText()).replace(/\s+/g, ' '); console.log('   card:', await sum()); assert.match(await sum(), /(^| )136( |$)/);
    await visit([at(20, 'T'), at(20, 'S'), at(16, 'S')]); await visit([at(20, 'D')]); // 40, double 20
    await p.waitForTimeout(500); for (let j = 0; j < 4 && (await p.locator('.dialog').count()); j++) { console.log('   asks:', (await p.locator('.dialog').innerText()).replace(/\s+/g, ' ').slice(0, 90)); await p.locator('.dialog .btn.filled, .dialog .key').last().tap(); await p.waitForTimeout(400); }
    await shot(p, 'cam-end'); console.log('   after the finish:', p.url().split('#')[1], (await text(p)).slice(0, 160)); assert.deepEqual(p.errors, []); say('camera: 301 played by the camera: hand, light, bust and finish');
    await p.context().close();
  },
  /** The zoom slider: a camera that cannot zoom, one of a phone, one of a computer, and an engine whose range is an object that JSON writes as {} */
  async zoom() {
    const KINDS = { none: [null, '1 4 1'], phone: [{ min: 1, max: 8, step: 0.1 }, '1 5 1'], computer: [{ min: 100, max: 400, step: 1 }, '100 400 100'], object: [{ min: 1, max: 8, step: 0.1, hidden: true }, '1 5 1'] };
    await Promise.all(Object.entries(KINDS).map(async ([kind, [range, want]]) => {
      const p = await phone(); await p.addInitScript((range) => {
        window.__zoom = []; const gum = navigator.mediaDevices.getUserMedia; class Range { get min() { return range.min; } get max() { return range.max; } get step() { return range.step; } }
        navigator.mediaDevices.getUserMedia = async (o) => { const m = await gum(o), t = window.__track = m.getVideoTracks()[0], caps = t.getCapabilities.bind(t); t.getCapabilities = () => ({ ...caps(), ...(range ? { zoom: range.hidden ? new Range() : range } : {}) }); t.applyConstraints = async (c) => { window.__zoom.push(c.advanced[0].zoom); }; return m; };
      }, range);
      await p.goto(url + '#/play/x01'); await p.reload(); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active);
      // a board far away, a bit beside the middle
      const cam = camera({ pos: [500, -170, 1500], at: [40, -30, 0], w: 1280, h: 720 }), show = (darts) => p.evaluate((b) => window.__show(b), Buffer.from(render(cam, darts, { ss: 1, noise: 4, seed: 3 + darts.length, shadow: [-0.3, -0.35, 0] }).data).toString('base64'));
      if (kind !== 'none') await p.evaluate(() => window.__show(btoa('\0'.repeat(1280 * 720 * 4)))); else await show([]);
      await tap(p, '.btn:has-text("photo_camera")'); await p.waitForTimeout(300); if (await p.locator('.cam-where .list-item').count()) await tap(p, '.cam-where .list-item'); await tap(p, '.dialog .btn.filled, .scrim .btn.filled');
      const bar = p.locator('.cam-zoom input'); await bar.waitFor(); assert(await bar.isVisible()); assert.equal(await bar.evaluate((e) => [e.min, e.max, e.value].join(' ')), want, kind);
      const slide = (v) => bar.evaluate((e, v) => { e.value = v; e.dispatchEvent(new InputEvent('input', { bubbles: true })); }, v);
      const to = kind === 'computer' ? 250 : 2; await slide(to); await p.waitForTimeout(400); assert.equal(+(await bar.inputValue()), to); assert.deepEqual(await p.evaluate(() => window.__zoom), range ? [to] : []);
      if (kind === 'none') { // the app enlarges: the board is found in the enlarged part, the darts are counted in the complete picture
        await until('the board is found', async () => /play_arrow/.test(await text(p)), 25000); await shot(p, 'zoom-soft'); await p.locator('.btn:has-text("play_arrow")').first().tap();
        await until('ready', async () => !/hourglass/.test(await p.locator('.cam-status').innerText()), 20000); await p.waitForTimeout(800);
        const at = (a, r) => ({ x: Math.sin(a) * r, y: Math.cos(a) * r, tilt: [0.03, 0.13] }), darts = [at(0.05, 135), at(1.57, 135), at(3.14, 135)]; // 20, 6, 3
        for (let i = 1; i <= 3; i++) { await show(darts.slice(0, i)); await p.waitForTimeout(2200); }
        await until('the visit is entered', async () => (await saved(p)).active.actions.length, 15000); assert.deepEqual((await saved(p)).active.actions[0].darts?.map((d) => d.n), [20, 6, 3]);
      }
      // closing it really turns the camera off, not only a copy of it
      assert.equal(await p.evaluate(() => window.__track.readyState), 'live'); if (kind === 'none') await p.evaluate(() => { location.hash = '#/'; }); else await tap(p, '.cam-top button');
      await until('the camera is off', () => p.evaluate(() => window.__track.readyState === 'ended'), 6000);
      assert.deepEqual(p.errors, []); await p.context().close(); say('zoom:', kind, want, '→', to);
    }));
  },
  /** Every other game to its end or for a while, against the texts on the page */
  async games() {
    await Promise.all(['cricket', 'atc', 'bobs27', 'checkout', 'c121', 'doubles', 'shanghai'].map(async (g) => {
      const p = await phone(); await p.goto(url + '#/play/' + g); await p.waitForTimeout(200); await tap(p, '.start-bar .btn'); await until(g + ' starts', async () => (await saved(p)).active);
      let k = 0; for (; k < 250 && (await saved(p)).active; k++) { const d = p.locator('.dialog'); if (await d.count()) { await d.locator('.btn.filled, .key, button').last().tap(); await p.waitForTimeout(60); continue; } const b = p.locator('.game button:not(:disabled):not(.icon-btn):not(.b)'); const c = await b.count(); if (!c) { await p.waitForTimeout(100); continue; } await b.nth((k * 7 + 3) % c).tap({ timeout: 1500 }).catch(() => {}); if (!p.url().includes('#/game') && (await saved(p)).active) await p.goto(url + '#/game'); }
      const s = await saved(p); assert.deepEqual(p.errors, [], g); const m = s.active || s.matches[0]; assert(m.actions.length > 3, `${g}: ${m.actions.length} steps`); await shot(p, 'game-' + g); say(`games: ${g}, ${m.actions.length} steps, ${s.active ? 'still running' : 'finished'}`); await p.context().close();
    }));
  },
  /** What stays: going on after closing, language, theme, backup, reset, restore */
  async keep() {
    const p = await phone(); await p.goto(url + '#/play/x01'); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active); await type(p, 100); await p.waitForTimeout(200);
    await p.goto('about:blank'); await p.goto(url); await p.waitForSelector('#app .shell'); assert.match(await text(p), /Devam/); assert.equal((await saved(p)).active.actions.length, 1); say('keep: a closed match can be continued');
    await p.goto(url + '#/settings'); await p.waitForTimeout(300); await p.locator('.seg:has-text("English")').tap(); await until('English', async () => /Settings/.test(await text(p))); await p.locator('.seg:has-text("Dark")').first().tap(); await p.reload(); await p.waitForSelector('#app .shell'); assert.match(await text(p), /Settings/); assert.equal((await saved(p)).settings.theme, 'dark'); await shot(p, 'settings'); say('keep: language and theme stay');
    const [d] = await Promise.all([p.waitForEvent('download'), p.getByRole('button', { name: 'Download', exact: true }).tap()]), f = await d.path(), b = JSON.parse(await readFile(f, 'utf8')); assert(JSON.stringify(b).includes('"actions"')); say('keep: the backup is written:', d.suggestedFilename());
    const q = await phone(); await q.goto(url + '#/settings'); await q.waitForTimeout(300); const [c] = await Promise.all([q.waitForEvent('filechooser'), q.getByRole('button', { name: 'Yükle', exact: true }).last().tap()]); await c.setFiles(f); await q.waitForTimeout(600); if (await q.locator('.dialog').count()) await q.locator('.dialog .actions .btn').last().tap();
    await until('the backup on another device', async () => (await saved(q)).settings.theme === 'dark'); assert.deepEqual([...p.errors, ...q.errors], []); say('keep: the backup opens on another device'); await p.context().close(); await q.context().close();
  },
};
let bad = 0;
await Promise.all(Object.entries(PARTS).map(async ([k, f]) => { if (only && only !== k) return; await f().catch(async (e) => { bad++; console.log(`✗ ${k}: ${String(e.stack).slice(0, 700)}`); for (const c of browser.contexts()) for (const p of c.pages()) console.log('   ', p.url(), p.errors, (await text(p).catch(() => '')).slice(0, 400)); }); }));
await browser.close(); srv.close(); process.exit(bad ? 1 : 0);
