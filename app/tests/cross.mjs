// The JavaScript version and the Rust version play each other and lend each other the camera, through the stand-in (standin.mjs).
// node tests/cross.mjs   — needs ./build.sh
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { join } from 'node:path';
const X = await import('../../js/engines/x01.js');
import { camera as eye, render } from '../../tests/board-sim.js';
import { server, serve, PEOPLE } from './standin.mjs';
globalThis.localStorage ??= { getItem: () => null, setItem() {} };
const { chromium } = createRequire(import.meta.url)('playwright');
const app = fileURLToPath(new URL('..', import.meta.url));
const site = { js: await serve(join(app, '..')), rust: await serve(process.env.DIST || join(app, 'dist')) };
const browser = await chromium.launch({ channel: process.env.CHANNEL, args: ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', '--no-proxy-server', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'] });
const state = (p) => p.evaluate(() => JSON.parse(localStorage.getItem('ninedarter:v1')));
const until = async (what, f, ms = 20000) => { const t = Date.now(); for (;;) { const v = await f().catch(() => null); if (v) return v; if (Date.now() - t > ms) throw new Error('waited for: ' + what); await new Promise((r) => setTimeout(r, 100)); } };
async function device(S, kind, person, hash) {
  const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, serviceWorkers: 'block', permissions: ['camera'], locale: 'en-GB' }), page = await ctx.newPage();
  await ctx.routeWebSocket(/.*/, () => {});
  await ctx.route(/^https?:\/\/(?!127\.0\.0\.1)/, (r) => r.abort());
  await S.add(page, PEOPLE[person].id);
  await page.addInitScript(() => { sessionStorage.setItem('nd-splash', '1'); if (!localStorage.getItem('ninedarter:v1')) localStorage.setItem('ninedarter:v1', JSON.stringify({ version: 3, settings: { lang: 'en', startAnim: false, caller: false }, players: [], matches: [], profile: { localId: 'x', name: '' } })); });
  page.errors = []; page.on('pageerror', (e) => page.errors.push(kind + ': ' + e)); page.on('console', (m) => { if (m.type() === 'error' && !/Failed to load|ERR_/.test(m.text())) page.errors.push(kind + ': ' + m.text().slice(0, 300)); });
  page.setDefaultTimeout(8000); page.kind = kind;
  await page.goto(site[kind].url + hash);
  await until(kind + ' signed in', async () => (await state(page)).account?.uid);
  return page;
}
const shown = (p) => p.locator('#app').innerText();
export { browser, device, state, until, shown, server, site };

const press = (p, s) => p.locator(s).first().click();
const active = async (p) => (await state(p)).active;
/** One plays from kind a, the other from kind b, until somebody has won. */
async function online(a, b) {
  const S = server(), A = await device(S, a, 0, '#/online'), B = await device(S, b, 1, '#/online'), log = S.T.online_log;
  await press(A, '.arena-card.c-primary'); await press(A, '.dialog .btn.filled'); // the rules of online play, once
  const m = await until('an open match', async () => S.T.online_matches[0]);
  await until('the offer in the list', async () => (await B.locator('button.list-item').count()) > 0);
  await press(B, 'button.list-item'); await press(B, '.dialog .btn.filled');
  await until('both in the game', async () => (await active(A)) && (await active(B)));
  const same = () => until('both the same', async () => { const x = await active(A), y = await active(B); return (!x && !y) || (x && y && JSON.stringify(x.actions) === JSON.stringify(y.actions) && x.online.log.length === log.length && y.online.log.length === log.length && !x.online.out.length && !y.online.out.length); });
  await same(); let turns = 0, undone = 0;
  while (await active(A)) {
    if (++turns > 40) throw new Error('too long');
    const p = await until('whose turn it is', async () => { for (const p of [A, B]) if (!(await p.locator('.online-turn').count()) && (await p.locator('.key').count())) return p; return null; });
    const act = await active(p), now = X.compute(act.config, act.actions), rem = now.remaining[now.side];
    const n = log.length, v = rem === 501 || rem === 321 ? 180 : rem === 141 ? 141 : 60;
    await p.keyboard.type(String(v)); await p.keyboard.press('Enter'); await p.waitForTimeout(150);
    for (let i = 0; i < 3 && (await p.locator('.dialog').count()); i++) { const f = p.locator('.dialog .btn.filled, .dialog button:not(.text):not(.icon-btn)').last(); await f.click(); await p.waitForTimeout(400); }
    await until(`visit ${turns} at the server (${p.kind}, ${rem} left)`, async () => log.length > n); await same();
    if ((turns === 2 || turns === 3) && (await active(A))) { const k = log.length; await p.locator('.btn:has-text("undo"):not(:disabled)').first().click(); await until('the undo at the server', async () => log.length > k); undone++; await same(); }
  }
  const x = (await state(A)).matches[0], y = (await state(B)).matches[0];
  for (const k of ['type', 'winner', 'actions', 'stats']) assert.deepEqual(x[k], y[k], k);
  await until('the end at the server', async () => m.status === 'done'); assert.deepEqual([...A.errors, ...B.errors], []);
  console.log(`online, ${a} (host) against ${b}: ${turns} visits, ${undone} taken back, the same result on both`);
  await A.context().close(); await B.context().close();
}
/** The phone (kind c) is the camera for the screen (kind s). */
async function camera(s, c) {
  const S = server(), C = await device(S, c, 0, '#/camera'), A = await device(S, s, 0, '#/play/x01');
  await press(A, '.start-bar .btn'); await until('the game', () => active(A));
  await press(A, '.btn:has-text("photo_camera")'); await A.locator('.cam-where .list-item').nth(1).click();
  await until('the link', async () => S.T.cam_links[0]?.status === 'accepted');
  await C.evaluate(() => { const v = document.createElement('canvas'); v.width = 1280; v.height = 720; const g = v.getContext('2d'); let now = null; window.__show = (b) => { const s = atob(b), d = new Uint8ClampedArray(s.length); for (let i = 0; i < s.length; i++) d[i] = s.charCodeAt(i); now = new ImageData(d, 1280, 720); }; setInterval(() => { if (now) g.putImageData(now, 0, 0); }, 40); navigator.mediaDevices.getUserMedia = async () => v.captureStream(25); });
  let seed = 1; const cam = eye({ pos: [470, -160, 760], w: 1280, h: 720, roll: 0.04 }), show = (d) => C.evaluate((b) => window.__show(b), Buffer.from(render(cam, d, { ss: 1, noise: 4, shadow: [-0.3, -0.35, 0], seed: ++seed }).data).toString('base64')); // a drawn board
  await show([]);
  await press(C, '.scrim .btn.filled, .cam-wizard .btn.filled, .dialog .btn.filled');
  await until('the board on the phone', async () => C.locator('.btn:has-text("play_arrow")').count()); await press(C, '.btn:has-text("play_arrow")');
  const status = await until('the state of the camera on the screen', async () => A.locator('.cam-status, .cam-bar, .cam-panel').first().innerText());
  await until('no dialog left', async () => !(await A.locator('.dialog').count()));
  await until('ready on the screen', async () => /sports_score/.test(await A.locator('.cam-status').innerText()));
  const D = [[-5, 103], [5, 103], [-42, -128]].map(([x, y]) => ({ x, y, tilt: [0.03, 0.13] }));
  for (let i = 1; i <= 3; i++) { await show(D.slice(0, i)); await C.waitForTimeout(1500); }
  await until('the visit on the screen', async () => (await active(A)).actions.length === 1); assert.deepEqual((await active(A)).actions[0].darts.map((d) => [d.n, d.m]), [[20, 3], [20, 3], [19, 1]]);
  await show([]); await until('ready again', async () => /sports_score/.test(await A.locator('.cam-status').innerText()));
  await press(C, '.btn.danger, .btn:has-text("videocam_off"), .btn:has-text("link_off")').catch(() => C.goto('about:blank'));
  await until('the end of the link', async () => S.T.cam_links[0].status === 'ended');
  assert.deepEqual([...A.errors, ...C.errors], []);
  console.log(`camera, screen ${s}, phone ${c}: linked, the board is found, T20 T20 S19 thrown and entered on the screen, ended ("${status.replace(/\s+/g, ' ').slice(0, 60)}")`);
  await A.context().close(); await C.context().close();
}
if (process.env.LOOK) { const S = server(), A = await device(S, process.env.LOOK, 0, process.argv[2] || '#/online'); await A.waitForTimeout(500); for (const s of process.argv.slice(3)) { await A.locator(s).first().click(); await A.waitForTimeout(500); } console.log(await A.evaluate(() => [...document.querySelectorAll('button,a,input')].map((e) => `${e.tagName} .${e.className} ${e.textContent.trim().slice(0, 40)}`).join('\n')), A.errors); await browser.close(); process.exit(0); }

let bad = 0; const PAIRS = [['js', 'rust'], ['rust', 'js'], ['rust', 'rust']];
await Promise.all([online, camera].map(async (f) => { for (const [a, b] of PAIRS) if (!process.argv[2] || process.argv[2] === f.name) await f(a, b).catch(async (e) => { bad++; console.log(`✗ ${f.name} ${a} ${b}: ${String(e.message).slice(0, 700)}`); for (const c of browser.contexts()) for (const p of c.pages()) if (process.env.SHOW) console.log('   ', p.kind, p.url(), p.errors, (await p.locator('body').innerText().catch(() => '')).replace(/\s+/g, ' ').slice(0, 400)); }); }));
await browser.close(); process.exit(bad ? 1 : 0);
