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
const people = (n) => ["Ada", "Deniz", "Kerem", "Zeynep", "Mustafa", "Ece", "Burak", "Selin"].slice(0, n).map((name, i) => ({ id: "t" + i, name, hue: i * 40, shape: "cookie", kind: "offline" }));
const X01 = (o = {}) => ({ players: people(1), start: 501, in: "straight", out: "double", sets: false, fmt: "first", legsN: 3, setsN: 1, legsToWin: 1, setsToWin: 1, rounds: 0, ...o });
/** All of them, and every fault that shows up */
const each = async (l) => { const e = (await Promise.allSettled(l)).filter((r) => r.reason).map((r) => String(r.reason.message).replace(/\s+/g, " ").slice(0, 260)); if (e.length) { const x = new Error(e.join("\n   ")); x.stack = x.message; throw x; } };
/** Change the saved data and open the page again */
const store = async (p, f, arg) => { await p.evaluate(([f, arg]) => { const k = "ninedarter:v1", s = JSON.parse(localStorage.getItem(k)); (0, eval)("(" + f + ")")(s, arg); localStorage.setItem(k, JSON.stringify(s)); }, [String(f), arg]); await p.reload(); await p.waitForSelector("#app .shell"); };
/** A running match */
const seed = async (p, type, config, actions, settings = {}) => { await store(p, (s, [type, config, actions, settings]) => { Object.assign(s.settings, settings); s.active = { id: "seed", type, config, actions, started: Date.now() }; }, [type, config, actions, settings]); await p.goto(url + "#/game"); await p.waitForSelector(".game-top"); };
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
  /** Fullboard: Bull has its own row, three darts in one number can be a house */
  async fullboard() {
    const p = await phone(); await store(p, (s) => { s.lastSetup.cricket = { players: [], mode: 'fullboard', scoring: 'penalty', legsToWin: 1 }; }); await p.goto(url + '#/play/cricket'); await p.waitForTimeout(300); await tap(p, '.start-bar .btn'); await until('Fullboard', async () => (await saved(p)).active);
    const cfg = (await saved(p)).active.config; assert.deepEqual([cfg.mode, cfg.houses], ['fullboard', true]); await seed(p, 'cricket', { ...cfg, players: people(2) }, []);
    const rows = await p.locator('.cricket .cell.num').allInnerTexts(); assert.deepEqual(rows, ['20', '19', '18', '17', '16', '15', '14', '13', '12', '11', '10', 'Bull', 'D', 'T', 'House']); await shot(p, 'fullboard');
    const key = (n) => p.evaluate((n) => [...document.querySelectorAll('.dartpad button')].find((b) => b.textContent.trim() === n).click(), n), last = async (k) => { await until('visit ' + k, async () => (await saved(p)).active.actions.length === k); return (await saved(p)).active.actions[k - 1].darts; };
    const mult = (n) => p.locator('.input-panel .seg').nth(n).tap(), marks = (name) => p.evaluate((name) => { const row = [...document.querySelectorAll('.cricket .crow')].find((r) => r.querySelector('.num')?.textContent === name); return [...row.querySelectorAll('.cell:not(.num)')].map((c) => +(c.querySelector('.mark')?.getAttribute('aria-label') || 0)); }, name);
    const two20d = async () => { await key('20'); await p.waitForTimeout(60); await key('20'); await p.waitForTimeout(60); await mult(1); await key('20'); await p.locator('.bed-choice.list .key').first().waitFor(); };
    await two20d(); await shot(p, 'fullboard-house'); assert.equal(await p.locator('.bed-choice .key').count(), 3); await p.locator('.bed-choice .key').nth(0).tap(); assert.equal((await last(1))[2].house, true); assert.deepEqual([await marks('House'), await marks('20')], [[1, 0], [0, 0]]);
    await two20d(); await p.locator('.bed-choice .key').nth(1).tap(); await last(2); assert.deepEqual([await marks('20'), await marks('D')], [[0, 3], [0, 0]]);
    await two20d(); await p.locator('.bed-choice .key').nth(2).tap(); await last(3); assert.deepEqual([await marks('20'), await marks('D')], [[2, 3], [1, 0]]);
    for (let i = 0; i < 3; i++) { await key('5'); await p.waitForTimeout(60); } await last(4); assert.deepEqual(await marks('House'), [1, 1]); // 5 is no target: a house without asking
    await key('Bull'); await p.waitForTimeout(60); await key('Red Bull'); await p.locator('.bed-choice .key').first().waitFor(); await shot(p, 'fullboard-red'); await p.locator('.bed-choice .key').nth(0).tap(); await p.waitForTimeout(400); await key('19'); await last(5); assert.deepEqual([await marks('Bull'), await marks('House')], [[3, 0], [1, 1]]);
    await key('Red Bull'); await p.locator('.bed-choice .key').nth(1).tap(); await p.waitForTimeout(400); await key('19'); await p.waitForTimeout(60); await key('18'); await last(6); assert.deepEqual([await marks('Bull'), await marks('D')], [[3, 0], [1, 1]]); // the red bull as a double
    assert.deepEqual(p.errors, []); await p.context().close(); say('fullboard: Bull, Double, Triple, House');
  },
  /** Undo first takes back what is not entered yet: the last dart or digit, also while the full visit is still shown */
  async undo() {
    const Q = { darts: [['20', '20', '1'], ['5']], cricket: [['20', '19', '18'], ['20']] };
    const back = (p) => p.locator('.btn:has-text("undo")').first();
    const hit = (p, l, undo) => p.evaluate(async ([l, undo]) => { for (const n of l) { [...document.querySelectorAll('.game .input-panel button')].find((b) => b.textContent.trim() === n || b.textContent.trim().endsWith(n)).click(); await new Promise((r) => setTimeout(r, 25)); } if (undo) [...document.querySelectorAll('.game-top .btn')].find((b) => /undo/.test(b.textContent)).click(); }, [l, undo]); // undo at once: the full visit is shown for 0.35 s only
    const now = (p) => p.evaluate(() => { const b = [...document.querySelectorAll('.game-top .btn')].find((b) => /undo/.test(b.textContent)); b.click(); });
    const run = async (name, type, config, actions, full, one, settings = {}, slots = '.slot.filled') => {
      const p = await phone(); await seed(p, type, config, actions, settings); const k = actions.length, l = async () => (await saved(p)).active.actions;
      await hit(p, full, true); await p.waitForTimeout(900); assert.deepEqual(await l(), actions, `${name}: undo right after the last dart`); assert.equal(await p.locator(slots).count(), full.length - 1, name);
      for (let i = 1; i < full.length; i++) await now(p).then(() => p.waitForTimeout(40)); assert.equal(await p.locator(slots).count(), 0, name); assert.equal((await l()).length, k, name);
      await hit(p, one); await p.waitForTimeout(60); await back(p).tap(); await p.waitForTimeout(200); assert.deepEqual(await l(), actions, `${name}: undo with one dart thrown`); assert.equal(await p.locator(slots).count(), 0, name);
      await back(p).tap(); await until(`${name}: the entered visit`, async () => (await l()).length === k - 1); assert.deepEqual(p.errors, []); await p.context().close(); say('undo:', name);
    };
    const two = { players: people(2) }, d = (n) => ({ darts: [{ n, m: 1 }, { n, m: 1 }, { n, m: 1 }] });
    await each([
      run('x01, dart by dart', 'x01', X01({ players: people(2) }), [{ score: 100, dbl: 0 }], ...Q.darts, { inputMode: 'darts' }),
      run('cricket', 'cricket', { ...two, mode: 'cricket', scoring: 'penalty', rounds: 0, legsToWin: 1 }, [d(20)], ...Q.cricket),
      run('shanghai', 'shanghai', { ...two, rounds: 7 }, [{ darts: [{ m: 1 }, { m: 0 }, { m: 0 }] }], ['S1', 'S1', 'T1'], ['S1']),
      run('around the clock', 'atc', { ...two, mode: 'any', bull: true, skip: false }, [{ hits: [true, false, false] }], ['İsabet', 'İsabet', 'Iska'], ['İsabet']),
      (async () => { // one tap ends the visit: 0.12 s to take it back
        const p = await phone(); await seed(p, 'bobs27', { ...two, outAtZero: true }, [{ hits: 1 }]); await hit(p, ['2'], true); await p.waitForTimeout(400); assert.deepEqual((await saved(p)).active.actions, [{ hits: 1 }]); await p.context().close(); say('undo: one tap');
      })(),
      (async () => { // the keypad: the typed digits
        const p = await phone(); await seed(p, 'x01', X01({ players: people(2) }), [{ score: 100, dbl: 0 }]); await p.locator('.keypad .key', { hasText: /^5$/ }).tap(); await back(p).tap(); await p.waitForTimeout(150); assert.equal((await saved(p)).active.actions.length, 1); assert.equal(await p.locator('.entry .value.placeholder').count(), 1);
        await back(p).tap(); await until('the visit', async () => (await saved(p)).active.actions.length === 0); await p.context().close(); say('undo: keypad');
      })(),
      (async () => { // around the clock has a key for the last dart too
        const p = await phone(); await seed(p, 'atc', { ...two, mode: 'any', bull: true, skip: false }, [{ hits: [true, false, false] }]); await hit(p, ['İsabet']); await p.locator('.input-panel .key:has-text("backspace")').tap(); assert.equal(await p.locator('.slot.filled').count(), 0); await p.context().close(); say('undo: around the clock, delete key');
      })(),
    ]);
  },
  /** Small faults of the rules on the screen */
  async rules() {
    await each([
      (async () => {
        const p = await phone(); await seed(p, 'x01', X01({ out: 'straight', start: 61 }), [{ score: 60, dbl: 0 }]); await type(p, 1); await p.waitForTimeout(400); for (let j = 0; j < 3 && (await p.locator('.dialog').count()); j++) { await p.locator('.dialog .btn.filled').last().tap(); await p.waitForTimeout(300); }
        await until('1 left, straight out: finished', async () => !(await saved(p)).active, 4000); await p.context().close(); say('rules: 1 left can be finished');
      })(),
      (async () => {
        const p = await phone(); await seed(p, 'x01', X01({ in: 'double' }), []); await type(p, 180); await p.waitForTimeout(500); assert.equal((await saved(p)).active.actions.length, 0, 'double in: 180'); for (let i = 0; i < 3; i++) await p.locator('.keypad .key').nth(9).tap(); await type(p, 170); await until('170 is possible', async () => (await saved(p)).active.actions.length === 1, 4000); await p.context().close(); say('rules: double in');
      })(),
      (async () => { // the own start score
        const p = await phone(); await p.goto(url + '#/play/x01'); const box = p.locator('input.textfield[type=number]'); await p.locator('.seg').filter({ hasText: 'Özel' }).first().tap(); await box.fill(''); await box.pressSequentially('170', { delay: 40 }); assert.equal(await box.inputValue(), '170');
        await box.fill(''); await p.waitForTimeout(100); assert.equal(await box.inputValue(), ''); await box.pressSequentially('1', { delay: 40 }); await box.blur(); await p.waitForTimeout(100); assert.equal(await box.inputValue(), '2'); await box.fill(''); await box.pressSequentially('170', { delay: 40 }); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active); assert.equal((await saved(p)).active.config.start, 170); await p.context().close(); say('rules: own start score');
      })(),
      (async () => { // "best of" is an odd number of legs
        const p = await phone(); await p.goto(url + '#/play/x01'); await p.locator('.seg').filter({ hasText: 'En iyi' }).first().tap(); const n = async () => +(await p.locator('[role=group] .headline-m').first().innerText()), seen = [await n()]; for (let i = 0; i < 3; i++) { await p.locator('[role=group]').first().locator('.btn').last().tap(); await p.waitForTimeout(60); seen.push(await n()); } assert(seen.every((x) => x % 2), seen.join(' '));
        await p.locator('.seg').filter({ hasText: 'İlk' }).first().tap(); await p.locator('[role=group]').first().locator('.btn').last().tap(); await p.waitForTimeout(60); assert.equal((await n()) % 2, 0); await p.locator('.seg').filter({ hasText: 'En iyi' }).first().tap(); await p.waitForTimeout(60); assert((await n()) % 2); await p.context().close(); say('rules: best of', seen.join(' '));
      })(),
      (async () => { // Akyaka keeps its own setup
        const p = await phone(), last = { players: [], mode: 'tactics', scoring: 'master', legsToWin: 1 }; await store(p, (s) => { s.lastSetup.cricket = { players: s.lastSetup.cricket?.players || [], mode: 'tactics', scoring: 'master', legsToWin: 1 }; }); await p.goto(url + '#/play/akyaka'); await p.waitForTimeout(300); await tap(p, '.start-bar .btn'); await until('Akyaka', async () => (await saved(p)).active);
        const s = await saved(p); assert.equal(s.active.config.mode, 'akyaka'); assert.deepEqual([s.lastSetup.cricket.mode, s.lastSetup.cricket.scoring], [last.mode, last.scoring]); await p.context().close(); say('rules: Akyaka leaves the Cricket setup alone');
      })(),
      (async () => { // no paused match is thrown away
        const p = await phone(); await store(p, (s) => { s.paused = Array.from({ length: 10 }, (_, i) => ({ id: 'old' + i, type: 'bobs27', config: { players: [{ id: 'a', name: 'Ada', hue: 20, shape: 'cookie' }] }, actions: [{ hits: 1 }], started: i, pausedAt: i })); }); await seed(p, 'bobs27', { players: people(1) }, [{ hits: 1 }]);
        await tap(p, '.game-top .btn'); await p.locator('.dialog .btn').nth(1).tap(); await until('paused', async () => !(await saved(p)).active); assert.equal((await saved(p)).paused.length, 11); await p.context().close(); say('rules: 11 paused matches');
      })(),
    ]);
  },
  /** Everything of the match is visible on small screens */
  async layout() {
    const big = { uiScale: 'large' }, look = async (name, size, type, config, actions, settings = {}) => {
      const p = await phone({ viewport: { width: size[0], height: size[1] } }); await seed(p, type, config, actions, settings); await p.waitForTimeout(500); await shot(p, `layout-${name}`);
      const bad = await p.evaluate(() => {
        const l = [], r = (e) => e.getBoundingClientRect(), out = (a, b) => a.left < b.left - 1 || a.right > b.right + 1 || a.top < b.top - 1 || a.bottom > b.bottom + 1, over = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
        const ink = (e) => { const g = document.createRange(); g.selectNodeContents(e); const b = g.getBoundingClientRect(), f = parseFloat(getComputedStyle(e).fontSize), m = (b.top + b.bottom) / 2; return { left: b.left, right: b.right, top: m - f * 0.37, bottom: m + f * 0.37 }; }; // digits are about 0.74 of the font size high
        for (const c of document.querySelectorAll('.pcard')) { const n = ink(c.querySelector('.rem .bump')), t = c.innerText.replace(/\s+/g, ' ').slice(0, 40); if (out(n, r(c))) l.push('cut: ' + t); for (const e of c.querySelectorAll('.pname .avatar, .pname .title-m, .tm, .legs .pip, .hint b')) if (over(n, r(e))) l.push(`${e.className} on the score: ${t}`); if (n.bottom - n.top < 15) l.push('tiny: ' + t); }
        const k = document.querySelector('.cricket'); if (k) { const b = r(k), rows = [...k.querySelectorAll('.crow')].map(r); const seen = rows.filter((x) => x.bottom <= b.bottom + 1 && x.top >= b.top - 1).length; if (seen < rows.length) l.push(`rows: ${seen} of ${rows.length}`); if (rows.at(-1).bottom > innerHeight) l.push('under the edge'); }
        const i = r(document.querySelector('.input-panel')); if (i.bottom > innerHeight + 1) l.push('the keys leave the screen'); for (const b of document.querySelectorAll('.input-panel button')) if (r(b).height < 27) l.push('small key ' + b.textContent + ' ' + r(b).height);
        return l;
      });
      assert.deepEqual(p.errors, []); await p.context().close(); return bad.length ? `${name}: ${[...new Set(bad)].join(' | ')}` : null;
    };
    const sizes = [[360, 640], [390, 664], [360, 740], [412, 915]], bad = [], all = (l) => l.map((f) => f());
    const teams = X01({ players: people(4), teams: [[0, 2], [1, 3]] }), cr = (mode, n) => ({ players: people(n), mode, scoring: 'penalty', rounds: 0, legsToWin: 3 }), v = [{ score: 100, dbl: 0 }, { score: 60, dbl: 0 }];
    for (const s of sizes) bad.push(...(await Promise.all(all([
      ...[2, 4, 6, 8].map((n) => () => look(`x01-${n}-${s[0]}x${s[1]}`, s, 'x01', X01({ players: people(n) }), v)), () => look(`x01-8-darts-${s[0]}x${s[1]}`, s, 'x01', X01({ players: people(8), start: 170 }), v, { inputMode: 'darts' }),
      () => look(`teams-large-${s[0]}x${s[1]}`, s, 'x01', teams, v, big), () => look(`teams-${s[0]}x${s[1]}`, s, 'x01', teams, v), () => look(`teams-2x4-${s[0]}x${s[1]}`, s, 'x01', X01({ players: people(8), teams: [[0, 2, 4, 6], [1, 3, 5, 7]] }), v), () => look(`teams-4x2-${s[0]}x${s[1]}`, s, 'x01', X01({ players: people(8), teams: [[0, 4], [1, 5], [2, 6], [3, 7]], start: 170 }), v), () => look(`cricket-teams-${s[0]}x${s[1]}`, s, 'cricket', { ...cr('cricket', 4), teams: [[0, 2], [1, 3]] }, []), () => look(`x01-8-large-${s[0]}x${s[1]}`, s, 'x01', X01({ players: people(8) }), v, big),
      ...['cricket', 'tactics', 'fullboard'].flatMap((m) => [2, 4].map((n) => () => look(`${m}-${n}-${s[0]}x${s[1]}`, s, 'cricket', { ...cr(m, n), houses: true }, []))),
    ]))).filter(Boolean));
    for (const s of [[1699, 918], [1280, 720], [1024, 640]]) bad.push(...(await Promise.all([2, 4].map((n) => look(`fullboard-${n}-${s[0]}x${s[1]}`, s, 'cricket', { ...cr('fullboard', n), houses: true }, [])))).filter(Boolean)); // computers
    if (bad.length) { const e = new Error(); e.stack = '\n   ' + bad.map((x) => x.slice(0, 200)).join('\n   '); throw e; } say('layout: 2 to 8 players, teams, cricket and tactics on', sizes.map((s) => s.join('x')).join(', '));
  },
  /** The camera refuses, forgets or is slow; the light and the zoom go together */
  async refuse() {
    const open = async (how) => {
      const p = await phone(); await p.addInitScript((how) => {
        window.__sent = []; window.__asked = []; const md = navigator.mediaDevices, gum = md.getUserMedia; md.getSupportedConstraints = () => ({ zoom: true });
        md.getUserMedia = async (o) => { window.__asked.push(JSON.parse(JSON.stringify(o.video))); if (how === 'asks' && o.video.zoom) throw new DOMException('no', 'NotAllowedError'); const m = await gum(o), t = window.__track = m.getVideoTracks()[0], caps = t.getCapabilities.bind(t); t.getCapabilities = () => ({ ...caps(), zoom: { min: 1, max: 8, step: 0.1 }, torch: true }); t.applyConstraints = async (c) => { window.__sent.push(c.advanced[0]); if (how === 'refuses' && c.advanced[0].zoom > 1) throw new DOMException('no', 'OverconstrainedError'); }; return m; };
      }, how);
      await p.goto(url + '#/play/x01'); await p.reload(); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active);
      const cam = camera({ pos: [470, -160, 760], w: 1280, h: 720, roll: 0.04 }); await p.evaluate((b) => window.__show(b), Buffer.from(render(cam, [], { ss: 1, noise: 4, seed: 2, shadow: [-0.3, -0.35, 0] }).data).toString('base64'));
      await tap(p, '.btn:has-text("photo_camera")'); await p.waitForTimeout(300); if (await p.locator('.cam-where .list-item').count()) await tap(p, '.cam-where .list-item'); await tap(p, '.dialog .btn.filled, .scrim .btn.filled'); await p.locator('.cam-zoom input').waitFor(); return p;
    };
    const bar = (p) => p.locator('.cam-zoom input'), slide = (p, l) => bar(p).evaluate(async (e, l) => { for (const v of l) { e.value = v; e.dispatchEvent(new InputEvent('input', { bubbles: true })); await new Promise((r) => setTimeout(r, 8)); } }, l), sent = (p) => p.evaluate(() => window.__sent);
    await each([
      (async () => { const p = await open('refuses'); await slide(p, [3]); await until('the app enlarges itself', async () => (await bar(p).getAttribute('max')) === '4', 4000); assert.equal(await bar(p).inputValue(), '3'); assert.deepEqual(p.errors, []); await p.context().close(); say('refuse: the app enlarges when the camera refuses'); })(),
      (async () => {
        const p = await open('takes'); assert.equal((await p.evaluate(() => window.__asked))[0].zoom, true, 'the right to zoom'); await slide(p, Array.from({ length: 40 }, (_, i) => 1 + (i + 1) / 20)); await p.waitForTimeout(400); let l = await sent(p); assert(l.length < 12, `${l.length} calls for 40 moves`); assert.equal(l.at(-1).zoom, 3);
        await p.locator('.cam-top .btn:has-text("flashlight")').tap(); await p.waitForTimeout(300); assert.deepEqual((await sent(p)).at(-1), { zoom: 3, torch: true }); await slide(p, [2]); await p.waitForTimeout(300); assert.deepEqual((await sent(p)).at(-1), { zoom: 2, torch: true });
        await p.locator('.btn:has-text("touch_app")').tap(); await bar(p).waitFor(); await slide(p, [2.5]); await p.waitForTimeout(300); assert.equal((await sent(p)).at(-1).zoom, 2.5); await p.locator('.cam-top .btn').first().tap(); await slide(p, [2]); await p.waitForTimeout(300);
        await until('the board', async () => /play_arrow/.test(await text(p)), 25000); await p.locator('.btn:has-text("play_arrow")').first().tap().catch(() => {}); await until('it counts', async () => (await p.locator('.cam-status').count()), 8000);
        const k = (await sent(p)).length; await p.evaluate(() => { const t = window.__track; t.stop(); t.dispatchEvent(new Event('ended')); }); await until('the zoom is back', async () => { const l = await sent(p); return l.length > k && l.at(-1).zoom === 2 && l.at(-1).torch; }, 8000); assert.deepEqual(p.errors, []); await p.context().close(); say(`refuse: ${l.length} calls for 40 moves, light and zoom together, also after the camera was lost`);
      })(),
      (async () => { const p = await open('asks'); const l = await p.evaluate(() => window.__asked); assert.equal(l.length, 2); assert(!l[1].zoom); await p.context().close(); say('refuse: without the right to zoom the camera still opens'); })(),
    ]);
  },
  /** Standing straight in front of the board, far away; and a camera that gives no picture */
  async far() {
    const board = (pos, darts = []) => Buffer.from(render(camera({ pos, w: 1280, h: 720 }), darts, { ss: 1, noise: 4, seed: 2 + darts.length, shadow: [-0.3, -0.35, 0] }).data).toString('base64');
    const open = async (pic, script) => {
      const p = await phone(); if (script) await p.addInitScript(script); await p.goto(url + '#/play/x01'); await p.reload(); await tap(p, '.start-bar .btn'); await until('the game', async () => (await saved(p)).active); if (pic) await p.evaluate((b) => window.__show(b), pic);
      await tap(p, '.btn:has-text("photo_camera")'); await p.waitForTimeout(300); if (await p.locator('.cam-where .list-item').count()) await tap(p, '.cam-where .list-item'); await tap(p, '.dialog .btn.filled, .scrim .btn.filled'); return p;
    };
    const counts = (p, what) => until(what, async () => (await p.locator('.cam-status').count()), 15000), done = async (p) => { assert.deepEqual(p.errors, []); await p.context().close(); };
    const at = (n, r) => { const B = [20, 1, 18, 4, 13, 6, 10, 15, 2, 17, 3, 19, 7, 16, 8, 11, 14, 9, 12, 5], a = (B.indexOf(n) * 18 * Math.PI) / 180; return { x: Math.sin(a) * r, y: Math.cos(a) * r, tilt: [0.03, 0.13] }; };
    await each([
      (async () => { // 2 m away, straight from the front
        const p = await open(board([0, 0, 2000])); await until('says that it looks from the front', async () => /Tam karşıdan/.test(await text(p)), 8000); await shot(p, 'far-front-tip'); await counts(p, 'from the front it starts by itself'); await until('ready', async () => !/hourglass/.test(await p.locator('.cam-status').innerText()), 20000);
        const l = [at(20, 135), at(19, 135), at(17, 103)]; for (let i = 1; i <= 3; i++) { await p.evaluate((b) => window.__show(b), board([0, 0, 2000], l.slice(0, i))); await p.waitForTimeout(1800); }
        await shot(p, 'far-front'); await until('the visit', async () => (await saved(p)).active.actions.length === 1, 12000); const v = (await saved(p)).active.actions[0]; await done(p); say('far: 2 m from the front, S20 S19 T17 ->', JSON.stringify(v)); assert.deepEqual(v.darts.map((d) => d.n), [20, 19, 17]); // the rings are only 4 pixels wide here: that is what the warning says
      })(),
      (async () => { // by hand: the points follow the finger down to a small board, and it can be started
        const p = await open(board([900, 0, 2300])); await until('says that the board looks small', async () => /küçük görünüyor/.test(await text(p)), 8000); await shot(p, 'far-small'); await p.locator('.btn:has-text("touch_app")').tap(); await p.locator('.btn:has-text("center_focus_strong")').tap(); await p.waitForTimeout(400); await tap(p, '.actions .btn:has-text("play_arrow")'); await counts(p, 'by hand it can be started'); await done(p); say('far: by hand');
      })(),
      (async () => { // enlarged by the app: the first guess of the points must be usable
        const p = await open(board([0, 0, 9000])); await p.locator('.cam-zoom input').evaluate((e) => { e.value = 4; e.dispatchEvent(new InputEvent('input', { bubbles: true })); }); await p.locator('.btn:has-text("touch_app")').tap(); await p.waitForTimeout(200); await tap(p, '.actions .btn:has-text("play_arrow")'); await counts(p, 'enlarged: it can be started'); await done(p); say('far: enlarged four times, by hand');
      })(),
      (async () => { // a picture that stays black
        const p = await open(Buffer.alloc(1280 * 720 * 4).map((_, i) => (i % 4 === 3 ? 255 : 2)).toString('base64')); await until('says that the picture is black', async () => /görüntü gelmiyor/i.test(await text(p)), 8000); await shot(p, 'cam-black'); await p.evaluate((b) => window.__show(b), board([470, -160, 760])); await counts(p, 'goes on when the picture is there'); await done(p); say('far: a black picture is named');
      })(),
      (async () => { // no picture at all, then a camera that works
        const p = await open(null, () => { const md = navigator.mediaDevices, gum = md.getUserMedia; window.__dead = true; md.getUserMedia = async (o) => (window.__dead ? (window.__pc = new RTCPeerConnection(), new MediaStream([window.__pc.addTransceiver('video').receiver.track])) : gum(o)); });
        await until('says that there is no picture', async () => /görüntü gelmiyor/i.test(await text(p)), 12000); await shot(p, 'cam-dead'); await p.evaluate((b) => { window.__dead = false; window.__show(b); }, board([470, -160, 760])); await tap(p, '.cam-wiz .btn.filled'); await counts(p, 'the second try works'); await done(p); say('far: a camera without a picture, then again');
      })(),
      (async () => { // the camera goes away during the setup
        const p = await open(board([0, 0, 9000]), () => { const md = navigator.mediaDevices, gum = md.getUserMedia; md.getUserMedia = async (o) => { const m = await gum(o); window.__track = m.getVideoTracks()[0]; return m; }; }); await p.locator('.btn:has-text("touch_app")').tap();
        await p.evaluate(() => { window.__track.stop(); window.__track.dispatchEvent(new Event('ended')); }); await until('says that the camera is gone', async () => /görüntü gelmiyor/i.test(await text(p)), 8000); await done(p); say('far: the camera goes away during the setup');
      })(),
    ]);
  },
  /** Two tabs, and a backup of somebody else */
  async tabs() {
    const a = await phone(); await store(a, (s) => { s.matches = [1, 2, 3].map((i) => ({ id: 'm' + i, type: 'bobs27', date: i, ended: i, config: { players: [] }, actions: [], players: [{ id: 'a', name: 'Ada', hue: 1, shape: 'cookie' }], stats: [{ score: 1 }], winner: 'a' })); });
    const b = await a.context().newPage(); await b.goto(url + '#/settings'); await b.waitForSelector('#app .shell'); await a.goto(url + '#/result/m2'); await a.waitForTimeout(300);
    await a.evaluate(() => { const k = 'ninedarter:v1', s = JSON.parse(localStorage.getItem(k)); s.matches = s.matches.filter((m) => m.id !== 'm2'); localStorage.setItem(k, JSON.stringify(s)); }); await b.waitForTimeout(400); await b.locator('.seg:has-text("Koyu")').first().tap(); await b.waitForTimeout(200);
    const s = await saved(b); assert.equal(s.settings.theme, 'dark'); assert.deepEqual(s.matches.map((m) => m.id), ['m1', 'm3']); await a.context().close(); say('tabs: what one tab deleted stays deleted');
    const p = await phone(); await store(p, (s) => { s.players = [{ id: 'own', name: 'Benim', hue: 1, shape: 'cookie' }]; }); await p.goto(url + '#/settings'); await p.waitForTimeout(300);
    const load = async (o, ok) => { const [c] = await Promise.all([p.waitForEvent('filechooser'), p.getByRole('button', { name: 'Yükle', exact: true }).last().tap()]); await c.setFiles({ name: 'b.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify(o)) }); await p.waitForTimeout(500); if (ok !== undefined) await p.locator('.dialog .actions .btn').nth(ok ? 1 : 0).tap(); await p.waitForTimeout(300); };
    await load({ players: [null], matches: [null, 5] }); assert.equal(await p.locator('.dialog').count(), 0); assert.equal((await saved(p)).players[0].name, 'Benim');
    const file = { players: [{ id: 'x', name: 'Ece', hue: 1, shape: 'cookie' }], matches: [], account: { uid: 'other', username: 'other' }, friends: [{ id: 'f', name: 'F' }] }; await load(file, false); assert.equal((await saved(p)).players[0].name, 'Benim'); await load(file, true); const n = await saved(p); assert.equal(n.players[0].name, 'Ece'); assert.equal(n.account, null); assert.deepEqual(n.friends, []); assert.deepEqual(p.errors, []); await p.context().close(); say('tabs: a backup asks first and brings no account');
  },
  /** Signing out with a stand-in for the server: nothing that was not uploaded disappears silently */
  async account() {
    const U = '11111111-2222-3333-4444-555555555555', open = async (code) => {
      const p = await phone(); await store(p, (s) => {
        const U = '11111111-2222-3333-4444-555555555555', me = { id: U, name: 'Ada', hue: 1, shape: 'cookie', kind: 'me' };
        s.account = { uid: U, username: 'ada', displayName: 'Ada' }; s.profile.localId = U; s.profile.linked = true; s.players = [{ id: 'k', name: 'Kaya', hue: 1, shape: 'cookie' }]; s.paused = [{ id: 'pp', type: 'bobs27', config: { players: [me] }, actions: [{ hits: 1 }], started: 1, pausedAt: 1 }];
        s.matches = [{ id: 'm1', type: 'cricket', date: 5, ended: 6, config: { players: [me], mode: 'cricket', scoring: 'none' }, actions: [], players: [me], stats: [{ marks: 10, turnMarks: 1, rounds: 1, darts: 3 }], winner: U }];
      });
      await p.addInitScript(([U, code]) => {
        window.__up = []; window.__stats = null; let on = () => {}; const user = { id: U, email: 'a@example.test', user_metadata: { username: 'ada' } }, session = { user, access_token: 'x' };
        const chain = (table) => { let op = 'select', v; const q = new Proxy({}, { get: (_, k) => { if (k === 'then') { const bad = table === 'matches' && op === 'upsert' && window.__code; if (table === 'matches' && op === 'upsert') window.__up.push(v); if (table === 'profiles' && op === 'update' && v.stats) window.__stats = v.stats; const r = bad ? { data: null, error: { message: 'refused', code: bad } } : { data: op === 'select' && table !== 'profiles' ? [] : table === 'profiles' ? { id: U, username: 'ada', display_name: 'Ada' } : null, error: null }; return (ok) => ok(r); } return (...a) => { if (['upsert', 'update', 'delete', 'insert'].includes(k)) { op = k; v = a[0]; } return q; }; } }); return q; };
        window.__code = code; window.__end = () => on('SIGNED_OUT', null);
        window.supabase = { createClient: () => ({ from: chain, rpc: async () => ({ data: [], error: null }), removeChannel: async () => {}, channel: () => { const c = { on: () => c, subscribe: () => c, unsubscribe: () => {}, send: () => {}, track: () => {} }; return c; }, realtime: { setAuth() {} }, storage: { from: () => ({}) }, auth: { onAuthStateChange: (f) => { on = f; setTimeout(() => f('INITIAL_SESSION', session), 20); return { data: { subscription: {} } }; }, getSession: async () => ({ data: { session }, error: null }), signOut: async () => { if (window.__stuck) return { error: { message: 'Failed to fetch' } }; on('SIGNED_OUT', null); return { error: null }; } } }) };
      }, [U, code]);
      await p.reload(); await p.waitForSelector('#app .shell'); await p.goto(url + '#/profile/account'); await until('signed in', async () => (await p.evaluate(() => window.__up.length))); await p.waitForTimeout(500); return p;
    };
    const out = async (p) => { await p.locator('.seg:has-text("Arkadaşlar")').first().tap(); await p.waitForTimeout(200); await p.locator('.btn.danger', { hasText: 'Çıkış' }).first().tap(); }, answer = (p, i) => p.locator('.dialog .actions .btn').nth(i).tap();
    await each([
      (async () => {
        const p = await open('PGRST301'); assert(!(await saved(p)).matches[0].synced, 'refused for now: not "uploaded"');
        await out(p); await until('the question', () => p.locator('.dialog').count()); assert.match(await p.locator('.dialog').innerText(), /duraklat/i, 'says what is deleted'); await answer(p, 1); await until('the warning', async () => /yüklenemedi/i.test(await p.locator('.dialog').innerText()), 5000); await shot(p, 'signout-warning'); await answer(p, 0); await p.waitForTimeout(400);
        let s = await saved(p); assert.equal(s.matches.length, 1); assert(s.account); await p.evaluate(() => window.__end()); await p.waitForTimeout(300); s = await saved(p); assert.equal(s.account, null); assert.deepEqual([s.matches.length, s.paused.length, s.players.length], [1, 1, 1], 'a session that ran out takes nothing with it'); assert.deepEqual(p.errors, []); await p.context().close(); say('account: warns before a match is lost');
      })(),
      (async () => { // signing out did not work: still signed in, and a session that runs out later deletes nothing
        const p = await open('PGRST301'); await p.evaluate(() => { window.__stuck = true; }); await out(p); await until('the question', () => p.locator('.dialog').count()); await answer(p, 1); await until('the warning', async () => /yüklenemedi/i.test(await p.locator('.dialog').innerText()), 5000); await answer(p, 1); await p.waitForTimeout(500);
        assert(!/Çıkış yapıldı/i.test(await text(p)), 'does not claim to be signed out'); assert((await saved(p)).account); await p.evaluate(() => window.__end()); await p.waitForTimeout(300); const s = await saved(p); assert.deepEqual([s.matches.length, s.paused.length, s.players.length], [1, 1, 1], 'after a failed sign-out'); await p.context().close(); say('account: a sign-out that failed deletes nothing');
      })(),
      (async () => { const p = await open('23514'); let s = await saved(p); assert(s.matches[0].synced); await out(p); await until('the question', () => p.locator('.dialog').count()); await answer(p, 1); await until('the warning', async () => /yüklenemedi/i.test(await p.locator('.dialog').innerText()), 5000); await answer(p, 1); await until('signed out', async () => !(await saved(p)).account); s = await saved(p); assert.deepEqual([s.matches.length, s.paused.length, s.players.length], [0, 0, 0]); await p.context().close(); say('account: a match refused for good is named too'); })(),
      (async () => { const p = await open(''); await until('uploaded', async () => (await saved(p)).matches[0].synced); assert.equal((await until('the summary', () => p.evaluate(() => window.__stats))).mpr, 1); await out(p); await until('the question', () => p.locator('.dialog').count()); await answer(p, 1); await until('signed out', async () => !(await saved(p)).account, 5000); assert.equal((await saved(p)).matches.length, 0); await p.context().close(); say('account: uploaded matches need no warning; marks per round without the tapped ones'); })(),
    ]);
  },
  /** Signing in with Google, with a stand-in for the server and for the Android and desktop apps */
  async google() {
    const U = 'abcdef12-2222-3333-4444-555555555555';
    const open = async ({ on = true, kind = '', name = 'player_abcdef12', providers = ['google'], inn = false } = {}) => {
      const p = await phone(); await p.context().route(/\/auth\/v1\/settings/, (r) => r.fulfill({ json: { external: { google: on } }, headers: { 'access-control-allow-origin': '*' } }));
      await p.addInitScript(([U, kind, name, providers, inn]) => {
        const W = window; W.__calls = []; W.__name = name; let tell = () => {}, session = inn ? { user: { id: U, email: 'a@example.test', app_metadata: { providers }, user_metadata: {} }, access_token: 'x' } : null;
        const say = (...a) => W.__calls.push(JSON.parse(JSON.stringify(a)));
        W.__in = () => { session = { user: { id: U, email: 'a@example.test', app_metadata: { providers }, user_metadata: {} }, access_token: 'x' }; tell('SIGNED_IN', session); };
        if (kind === 'android') { W.NDApp = { version: () => '0.25.0', bars() {}, keepAwake() {}, voices: () => '[]', speak() {}, signIn: () => { const c = W.__code ?? null; W.__code = null; return c; } }; W.__code = sessionStorage.getItem('start') || null; sessionStorage.removeItem('start'); }
        if (kind === 'desktop') W.NDDesk = { version: '0.25.0', os: 'windows', call: async (c, a) => { say('desk', c, a); return c === 'google_port' ? 51234 : null; } };
        const chain = (table) => { let op = 'select', v; const q = new Proxy({}, { get: (_, k) => { if (k === 'then') { if (table === 'profiles' && op === 'update') { say('profile', v); if (v.username) W.__name = v.username; } return (ok) => ok({ data: table === 'profiles' ? { id: U, username: W.__name, display_name: null } : [], error: null }); } return (...a) => { if (['upsert', 'update', 'delete', 'insert'].includes(k)) { op = k; v = a[0]; } return q; }; } }); return q; };
        W.supabase = { createClient: (_u, _k, o) => ({ from: chain, rpc: async (n) => { say('rpc', n); return { data: n === 'username_available' ? true : [], error: null }; }, removeChannel: async () => {}, channel: () => { const c = { on: () => c, subscribe: () => c, unsubscribe() {}, send() {}, track() {} }; return c; }, realtime: { setAuth() {} }, storage: { from: () => new Proxy({}, { get: () => async () => ({ data: [], error: null }) }) }, auth: {
          onAuthStateChange: (f) => { tell = f; setTimeout(() => f('INITIAL_SESSION', session), 20); return { data: { subscription: {} } }; }, getSession: async () => ({ data: { session }, error: null }),
          signInWithOAuth: async (a) => { say('oauth', o.auth.flowType, a); if (o.auth.flowType === 'pkce') localStorage.setItem(o.auth.storageKey + '-code-verifier', 's'); return { data: { url: 'https://server.test/authorize' }, error: null }; },
          exchangeCodeForSession: async (c) => { say('exchange', o.auth.flowType, c); return c === 'good-code-1' ? { data: { session: { access_token: 'A', refresh_token: 'R' } }, error: null } : { data: { session: null }, error: { message: 'invalid flow state' } }; },
          setSession: async (s) => { say('session', o.auth.storageKey, s); W.__in(); return { data: {}, error: null }; }, signInWithPassword: async () => { say('password'); return { data: null, error: { message: 'Invalid login credentials' } }; }, signOut: async () => { tell('SIGNED_OUT', null); return { error: null }; } } }) };
      }, [U, kind, name, providers, inn]);
      await p.goto(url + '#/profile/account'); await p.reload(); await p.waitForSelector('#app .shell'); return p;
    };
    const calls = async (p, n) => (await p.evaluate(() => window.__calls)).filter((c) => c[0] === n), button = (p) => p.locator('.btn', { hasText: 'Google ile devam et' });
    const bring = (p, code, kind) => p.evaluate(([code, kind]) => { if (kind === 'android') window.__code = code; dispatchEvent(new CustomEvent('nd-native', { detail: kind === 'android' ? { type: 'signin' } : { type: 'signin', code } })); }, [code, kind]);
    const app = async (kind, back) => {
      const p = await open({ kind }); let went = ''; await p.context().route(/server\.test/, (r) => { went = r.request().url(); return r.fulfill({ status: 204 }); });
      await until('the button', () => button(p).count()); if (kind === 'android') await p.waitForTimeout(900), await shot(p, 'google-signin'); await button(p).tap(); const [, flow, a] = await until('the start', async () => (await calls(p, 'oauth'))[0]);
      assert.equal(flow, 'pkce'); assert.equal(a.options.redirectTo, back); assert.equal(a.options.skipBrowserRedirect, true);
      if (kind === 'android') await until('the browser', async () => went); else assert.equal((await until('the browser', async () => (await calls(p, 'desk')).find((c) => c[1] === 'open')))[2].url, 'https://server.test/authorize');
      await bring(p, '-', kind); await until('it says so', async () => /tamamlanmadı/.test(await text(p))); assert.equal((await calls(p, 'exchange')).length, 0); assert.equal((await saved(p)).account, null);
      await bring(p, 'wrong-code', kind); await until('refused', async () => (await calls(p, 'exchange')).length === 1); await p.waitForTimeout(300); assert.equal((await calls(p, 'session')).length, 0); assert.equal((await saved(p)).account, null, 'a wrong code signs nobody in');
      await bring(p, 'good-code-1', kind); await until('signed in', async () => (await saved(p)).account); assert.deepEqual((await calls(p, 'session'))[0].slice(1), ['ninedarter-auth', { access_token: 'A', refresh_token: 'R' }]);
      assert.equal(await p.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('ninedarter-google')).length), 0, 'the secret is gone');
      await until('the question for a username', async () => /Kullanıcı adını seç/.test(await p.locator('.dialog').innerText())); if (kind === 'android') await p.waitForTimeout(900), await shot(p, 'google-name');
      await p.fill('.dialog input', 'ada_9'); await p.locator('.dialog .actions .filled').tap(); await until('the username', async () => (await saved(p)).account.username === 'ada_9'); assert.equal((await calls(p, 'profile')).at(-1)[1].username, 'ada_9');
      assert.deepEqual(p.errors, []); await p.context().close(); say(`google: ${kind}: through the browser and back, username chosen`);
    };
    const BACK = 'https://tunagirit.github.io/ninedarter/back.html';
    await each([
      app('android', BACK), app('desktop', BACK + '?port=51234'),
      (async () => { const p = await open({ on: false }); await p.waitForTimeout(700); assert.equal(await button(p).count(), 0); assert.equal(await p.locator('input[type=email]').count(), 1); await p.context().close(); say('google: no button while the server has it off'); })(),
      (async () => { // the site itself
        const p = await open(); await until('the button', () => button(p).count()); await button(p).tap(); const [, flow, a] = await until('the start', async () => (await calls(p, 'oauth'))[0]);
        assert.equal(flow, 'implicit'); assert.equal(a.provider, 'google'); assert.equal(a.options.redirectTo, url); assert(!a.options.skipBrowserRedirect);
        await p.evaluate(() => { window.__name = 'ada'; window.__in(); }); await until('signed in', async () => (await saved(p)).account); await p.waitForTimeout(400); assert.equal(await p.locator('.dialog').count(), 0, 'somebody with a username is not asked'); await p.context().close(); say('google: the site, returning player');
      })(),
      (async () => { // Android closed the app while the browser was open: the code waits for the page
        const p = await open({ kind: 'android' }); await p.evaluate(() => { sessionStorage.setItem('start', 'good-code-1'); localStorage.setItem('ninedarter-google-code-verifier', 's'); }); await p.reload(); await until('signed in', async () => (await saved(p)).account); assert.equal((await calls(p, 'exchange')).length, 1); await p.context().close(); say('google: a restarted app still signs in');
      })(),
      (async () => { // no password: nothing to change, and deleting asks for the username
        const p = await open({ inn: true, name: 'ada' }); await until('signed in', async () => (await saved(p)).account); await p.waitForTimeout(400); assert.equal(await p.locator('.dialog').count(), 0); assert(!/Şifre/.test(await text(p)));
        await p.locator('.btn.danger', { hasText: 'Sil' }).first().tap(); await until('the question', () => p.locator('.dialog input').count()); await p.waitForTimeout(900), await shot(p, 'google-delete'); const press = () => p.locator('.dialog .actions .danger').tap();
        await p.fill('.dialog input', 'eve'); await press(); await until('refused', async () => /Kullanıcı adın bu değil/.test(await p.locator('.dialog').innerText())); assert(!(await calls(p, 'rpc')).some((c) => c[1] === 'delete_my_account'));
        await p.fill('.dialog input', '@Ada'); await press(); await until('deleted', async () => (await calls(p, 'rpc')).some((c) => c[1] === 'delete_my_account')); assert.equal((await calls(p, 'password')).length, 0); await until('signed out', async () => !(await saved(p)).account); await p.context().close(); say('google: an account without a password');
      })(),
      (async () => { // with a password as well: the password is still asked for
        const p = await open({ inn: true, name: 'ada', providers: ['email', 'google'] }); await until('signed in', async () => (await saved(p)).account); await until('the password row', async () => /Şifre/.test(await text(p))); await p.locator('.btn.danger', { hasText: 'Sil' }).first().tap(); await until('the question', () => p.locator('.dialog input[type=password]').count());
        await p.fill('.dialog input', 'ada'); await p.locator('.dialog .actions .danger').tap(); await until('checked', async () => (await calls(p, 'password')).length); await p.waitForTimeout(300); assert(!(await calls(p, 'rpc')).some((c) => c[1] === 'delete_my_account')); await p.context().close(); say('google: a password that exists is still needed');
      })(),
      (async () => { // back.html: only to the app or to this computer, only with something that looks like a code
        const c = await browser.newContext({ ...devices['Pixel 7'], locale: 'tr-TR' }), page = await readFile(fileURLToPath(new URL('../../back.html', import.meta.url)), 'utf8'); await c.route(/site\.test/, (r) => r.fulfill({ contentType: 'text/html', body: page.replace('location.replace(to)', "to.startsWith('http') ? location.replace(to) : (window.__to = to)") })); /* Chrome without a window crashes on links to apps, even mailto: */ assert(page.includes('location.replace(to)')); const hits = [], own = createServer((q, r) => { hits.push(q.url); r.end('ok'); }); await new Promise((ok) => own.listen(0, '127.0.0.1', ok)); const port = own.address().port;
        const to = async (q) => { const p = await c.newPage(); await p.goto('https://site.test/back.html' + q).catch(() => {}); await p.waitForTimeout(300); const h = await p.locator('#go').getAttribute('href').catch(() => null); if (q === '?code=good-code-1') await p.waitForTimeout(900), await shot(p, 'google-back'); const u = p.url(); await p.close(); return [h, u]; };
        assert.deepEqual(await to('?code=good-code-1'), ['com.renstek.ninedarter://signin?code=good-code-1', 'https://site.test/back.html']); assert.equal((await to('?error=access_denied'))[0], 'com.renstek.ninedarter://signin?error=1'); assert.equal((await to('?code=a%26b%22%3Cx%3E1234'))[0], 'com.renstek.ninedarter://signin?error=1');
        for (const bad of ['80', '1@evil.test', '99999', '']) assert.equal((await to(`?code=good-code-1&port=${encodeURIComponent(bad)}`))[0], './', bad); const [, end] = await to(`?port=${port}&code=good-code-1`); assert.equal(end, `http://127.0.0.1:${port}/?code=good-code-1`); assert.deepEqual(hits.filter((h) => !h.includes('favicon')), ['/?code=good-code-1']); await c.close(); own.close(); say('google: the page between browser and app');
      })(),
    ]);
  },
};
let bad = 0;
await Promise.all(Object.entries(PARTS).map(async ([k, f]) => { if (only && only !== k) return; await f().catch(async (e) => { bad++; console.log(`✗ ${k}: ${String(e.stack).slice(0, 6000)}`); for (const c of browser.contexts()) for (const p of c.pages()) console.log('   ', p.url(), p.errors, (await text(p).catch(() => '')).slice(0, 400)); }); }));
await browser.close(); srv.close(); process.exit(bad ? 1 : 0);
