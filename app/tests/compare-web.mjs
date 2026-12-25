// Opens the JavaScript version and the Rust version side by side, does the same in both and compares what is on the screen:
// every element with its attributes and texts, the saved data, and the picture.
// node tests/compare-web.mjs [part of a case name] [--all] [--shots]   — needs ./build.sh. --all: 8 looks instead of 2
// --old: the Rust version against itself in a web engine that is made to look old (css/old.js); only the pictures count
import { fileURLToPath } from 'node:url';
import { createServer } from 'node:http';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { extname, join, posix } from 'node:path';
import { CASES } from './cases.mjs';
import { NOW } from './fixture.mjs';
const { chromium } = createRequire(import.meta.url)('playwright');

const app = fileURLToPath(new URL('..', import.meta.url)), args = process.argv.slice(2), only = args.filter((a) => !a.startsWith('--'));
const out = process.env.OUT || join(app, 'target/compare');
const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png', '.webmanifest': 'application/json' };
/** At the top of the repository are the made files; the JavaScript version has its page in page/ */
const file = (dir, f) => (dir === join(app, '..') && /^(index\.html|sw\.js)$/.test(f) ? join(app, 'page', f) : join(dir, f));
/** The files of a folder under /ninedarter/, like on GitHub Pages */
export const serve = (dir) => new Promise((ok) => {
  const s = createServer(async (q, r) => {
    const p = posix.normalize(decodeURIComponent(new URL(q.url, 'http://x').pathname));
    if (!p.startsWith('/ninedarter/')) { r.writeHead(404); return r.end(); }
    const f = file(dir, p.slice(12) || 'index.html');
    try { const b = await readFile(f); r.writeHead(200, { 'content-type': TYPES[extname(f)] || 'application/octet-stream' }); r.end(b); } catch { r.writeHead(404); r.end(); }
  }).listen(0, '127.0.0.1', () => ok({ url: `http://127.0.0.1:${s.address().port}/ninedarter/`, close: () => s.close() }));
});

/** What is on the page, in a form that does not depend on who made it */
export const snapshot = () => {
  const walk = (n) => {
    if (n.nodeType === 3) return n.data.replace(/\s+/g, ' ');
    if (n.nodeType !== 1 || ['SCRIPT', 'STYLE', 'TEMPLATE', 'NOSCRIPT'].includes(n.tagName)) return '';
    if (n.classList.contains('cam-src') || n.classList.contains('confetti') || n.classList.contains('snackbar')) return ''; // what the bar says is kept in __calls
    const a = {};
    for (const { name, value } of n.attributes) a[name] = /^(d|x|y|[xyr][12]|c[xy]|points|transform)$/.test(name) ? value.replace(/-?\d+\.\d+(e-\d+)?/g, (x) => String(+(+x).toFixed(4) || 0)) : /^(url\(#)?w\w+\)?$/.test(value) && (name === 'id' || name === 'clip-path') ? 'wave' : value;
    if ('class' in a) a.class = a.class.trim().split(/\s+/).join(' ');
    for (const k of ['disabled', 'hidden', 'multiple', 'selected', 'playsinline', 'muted', 'autoplay', 'readonly']) if (k in a) a[k] = ''; // on is on, however it is written
    delete a.draggable; // Preact turns "false" into true; the Rust version does what was meant
    if (a.role === '') delete a.role;
    if ('style' in a) a.style = n.style.cssText;
    for (const k of ['class', 'style']) if (!a[k]) delete a[k];
    if ('value' in n && n.tagName !== 'BUTTON' && n.tagName !== 'LI') a.value = String(n.value);
    if (n.tagName === 'INPUT') { delete a.checked; if (n.checked) a.checked = ''; }
    const all = [...n.childNodes]; if (n.id === 'app') all.sort((x, y) => (y.className === 'scrim' ? 0 : 1) - (x.className === 'scrim' ? 0 : 1)); // dialogs lie on top wherever Preact puts them
    const inner = all.map(walk).filter((x) => x !== '');
    const kids = []; for (const k of inner) { if (typeof k === 'string' && typeof kids.at(-1) === 'string') kids[kids.length - 1] += k; else kids.push(k); }
    return [n.tagName.toLowerCase(), Object.fromEntries(Object.entries(a).sort(([x], [y]) => (x < y ? -1 : 1))), ...kids.map((k) => (typeof k === 'string' ? k.replace(/\s+/g, ' ').trim() : k)).filter((k) => k !== '')];
  };
  const text = (n, d = 0) => { const p = ' '.repeat(d); if (typeof n === 'string') return [p + JSON.stringify(n)]; const [t, a, ...k] = n; return [`${p}<${t}${Object.entries(a).map(([x, y]) => ` ${x}=${JSON.stringify(y)}`).join('')}>`, ...k.flatMap((c) => text(c, d + 1))]; };
  const on = document.activeElement, all = document.querySelectorAll('#app *'), fresh = {};
  if (window.__fresh) { for (const e of all) if (!e.__old && e.parentElement?.__old && !e.closest('.snackbar,svg')) { const k = e.tagName + '.' + String(e.className).trim().split(/\s+/).sort().join('.'); fresh[k] = (fresh[k] || 0) + 1; } }
  return [...text(walk(document.body)), 'focus: ' + (/INPUT|TEXTAREA/.test(on?.tagName) ? on.tagName + '.' + on.className : 'none'), ...Object.entries(fresh).sort().map(([k, n]) => `made again: ${k} ${n}`)];
};
/** Runs in the page before everything else */
export const prepare = ({ saved, now }) => {
  sessionStorage.setItem('nd-splash', '1');
  if (saved && !sessionStorage.getItem('nd-test')) { localStorage.setItem('ninedarter:v1', saved); sessionStorage.setItem('nd-test', '1'); }
  let seed = 42; window.__seed = (n) => { seed = n; }; Math.random = () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const D = Date, t0 = D.now(); window.__shift = 0;
  window.Date = class extends D { constructor(...a) { if (a.length) super(...a); else super(Date.now()); } static now() { return Math.floor((now + window.__shift + (D.now() - t0) * 0) / 1); } };
  window.__calls = [];
  new MutationObserver((l) => { for (const m of l) for (const n of m.addedNodes) { const b = n.nodeType === 1 && (n.matches('.snackbar') ? n : n.querySelector('.snackbar')); if (b) window.__calls.push(['snack', b.textContent.trim()]); } }).observe(document, { childList: true, subtree: true });
  window.speechSynthesis && (window.speechSynthesis.speak = (u) => window.__calls.push(['speak', u.text, u.lang]));
  navigator.vibrate = (n) => { window.__calls.push(['vibrate', n]); return true; };
};
const block = async (ctx) => {
  await ctx.routeWebSocket(/.*/, () => {}); // answers nothing and connects to nothing
  await ctx.route(/^https?:\/\/(?!127\.0\.0\.1)/, (r) => (r.request().url().includes('flag-icons') ? r.fulfill({ contentType: 'image/svg+xml', headers: { 'access-control-allow-origin': '*' }, body: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><rect width="1" height="1" fill="#27c"/></svg>' }) : r.abort()));
};

const LOOKS = [];
for (const size of ['phone', 'desktop']) for (const theme of ['light', 'dark']) for (const lang of ['tr', 'en']) LOOKS.push({ size, theme, lang });
const looks = args.includes('--all') ? LOOKS : [LOOKS[0], LOOKS[7]];
const SIZE = { phone: { width: 390, height: 844 }, desktop: { width: 1280, height: 800 } };

async function one(browser, url, c, look, slow, old) {
  const ctx = await browser.newContext({ viewport: SIZE[look.size], hasTouch: look.size === 'phone', isMobile: look.size === 'phone', locale: look.lang === 'tr' ? 'tr-TR' : 'en-GB', timezoneId: 'Europe/Istanbul', serviceWorkers: 'block', reducedMotion: 'reduce', permissions: [] });
  await block(ctx);
  const saved = typeof c.data === 'function' ? c.data(look) : c.data;
  await ctx.addInitScript(prepare, { saved: JSON.stringify(saved), now: NOW });
  if (old) await ctx.addInitScript(() => { CSS.supports = () => false; });
  const page = await ctx.newPage(), errors = [], shots = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => { if (m.type() === 'error' && !/Failed to load resource|ERR_FAILED/.test(m.text())) errors.push(m.text()); if (/fault/.test(m.text())) errors.push(m.text()); });
  page.setDefaultTimeout(6000); page.waits = slow ? 1000 : 60;
  const see = async (name = '') => {
    await page.waitForTimeout(120);
    let dom = await page.evaluate(snapshot);
    for (let i = 0; i < 12; i++) { await page.waitForTimeout(100); const d = await page.evaluate(snapshot), same = d.join() === dom.join(); dom = d; if (same) break; } // until nothing moves
    const saved = await page.evaluate(() => { const s = JSON.parse(localStorage.getItem('ninedarter:v1')); return JSON.stringify(s, (k, v) => (v && typeof v === 'object' && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v)); });
    const calls = await page.evaluate(() => window.__calls.map((c) => JSON.stringify(c)));
    await page.addStyleTag({ content: '*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}canvas,video,.snackbar{visibility:hidden!important}' });
    await page.waitForTimeout(60);
    await page.evaluate(() => { window.__fresh = !!window.__wantFresh; for (const e of document.querySelectorAll('#app *')) e.__old = 1; });
    shots.push({ name, dom, saved: saved.replace(/-?\d+\.\d{6,}/g, (x) => String(+(+x).toFixed(6))).replace(/"[0-9a-z]{4,14}nn40"/g, '"some-id"').replace(/"(bot-\d+)-\w+nn40"/g, '"$1"').replace(/"localId":"g[0-9a-z]+"/, '"localId":"g"'), calls, png: await page.screenshot() });
  };
  page.on('dialog', (d) => d.dismiss());
  try {
    await page.goto(url + (c.at || ''));
    await page.waitForFunction(() => document.querySelector('#app')?.children.length);
    await page.evaluate(() => document.fonts.ready);
    if (process.env.FRESH) await page.evaluate(() => { window.__wantFresh = true; });
    if (c.steps) await c.steps(page, see, look); else await see();
  } catch (e) { errors.push(String(e).split('\n').slice(0, 3).join(' ')); if (!shots.length) await see('at the error').catch(() => {}); }
  await ctx.close();
  return { errors, shots };
}
/** Share of the picture that differs, worked out in a page */
const pixels = (page, a, b) => page.evaluate(async ([a, b]) => {
  const get = async (s) => { const i = await createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob()); const c = new OffscreenCanvas(i.width, i.height), g = c.getContext('2d'); g.drawImage(i, 0, 0); return g.getImageData(0, 0, i.width, i.height); };
  const [x, y] = await Promise.all([get(a), get(b)]); if (x.width !== y.width || x.height !== y.height) return 1;
  let n = 0; for (let i = 0; i < x.data.length; i += 4) if (Math.abs(x.data[i] - y.data[i]) + Math.abs(x.data[i + 1] - y.data[i + 1]) + Math.abs(x.data[i + 2] - y.data[i + 2]) > 24) n++;
  return n / (x.data.length / 4);
}, [a.toString('base64'), b.toString('base64')]);
const lines = (a, b) => { // the first places where they differ
  const r = []; let i = 0, j = 0;
  while ((i < a.length || j < b.length) && r.length < +(process.env.LINES || 14)) {
    if (a[i] === b[j]) { i++; j++; continue; }
    let k = 1; for (; k < 60; k++) { if (a[i + k] !== undefined && a[i + k] === b[j]) break; if (b[j + k] !== undefined && b[j + k] === a[i]) { k = -k; break; } if (a[i + k] !== undefined && a[i + k] === b[j + k]) { r.push('- ' + a[i], '+ ' + b[j]); k = 0; break; } }
    if (k === 0) { i++; j++; } else if (k > 0 && k < 60) r.push(...a.slice(i, i += k).map((x) => '- ' + x)); else if (k < 0) r.push(...b.slice(j, j -= k).map((x) => '+ ' + x)); else { r.push('- ' + a[i], '+ ' + b[j]); break; }
  }
  return r.map((x) => x.slice(0, 260));
};

if (import.meta.main) {
  const OLD = args.includes('--old');
  const [js, rust] = await Promise.all([serve(join(app, OLD ? 'dist' : '..')), serve(join(app, 'dist'))]);
  const browser = await chromium.launch({ channel: process.env.CHANNEL, args: ['--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1', '--no-proxy-server', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream'] });
  const judge = await browser.newPage(); await mkdir(out, { recursive: true });
  const jobs = CASES.filter((c) => !only.length || only.some((o) => c.name.includes(o))).flatMap((c) => looks.map((l) => [c, l]));
  let good = 0, bad = 0, worst = 0;
  const work = async () => {
    for (let job; (job = jobs.shift());) {
      const [c, look] = job, name = `${c.name} · ${look.size} ${look.theme} ${look.lang}`;
      let say = [];
      for (const slow of [false, true]) { // a difference counts when it is still there with time between the steps
      const [a, b] = await Promise.all([one(browser, js.url, c, look, slow), one(browser, rust.url, c, look, slow, OLD)]), found = [];
      if (a.errors.length) found.push(...a.errors.map((e) => 'JS: ' + e.slice(0, 300)));
      if (b.errors.length) found.push(...b.errors.map((e) => 'Rust: ' + e.slice(0, 300)));
      if (a.shots.length !== b.shots.length) found.push(`${a.shots.length} / ${b.shots.length} pictures`);
      for (const [i, x] of a.shots.entries()) {
        const y = b.shots[i]; if (!y || (found.length && !args.includes('--rest'))) break;
        if (x.name !== y.name) { found.push(`pressed [${x.name}] and [${y.name}]`); break; }
        const d = OLD ? [] : lines(x.dom, y.dom); if (d.length) found.push(`[${x.name}]`, ...d);
        if (x.saved !== y.saved) { let k = 0; while (x.saved[k] === y.saved[k]) k++; found.push(`[${x.name}] saved: …${x.saved.slice(Math.max(0, k - 90), k + 90)}`, `     … ${y.saved.slice(Math.max(0, k - 90), k + 90)}`); }
        if (x.calls.join() !== y.calls.join()) found.push(`[${x.name}] calls:`, ...lines(x.calls, y.calls));
        const p = await pixels(judge, x.png, y.png); worst = Math.max(worst, p);
        if (p > 0.0005) found.push(`[${x.name}] ${(p * 100).toFixed(2)}% of the picture`);
        if (args.includes('--shots') || p > 0.0005 || d.length) { const f = join(out, `${name} ${x.name}`.replace(/[^\w-]+/g, '-')); await writeFile(f + '-js.png', x.png); await writeFile(f + '-rust.png', y.png); }
      }
      say = found; if (!say.length) break;
      }
      if (say.length) { bad++; console.log(`✗ ${name}\n   ${say.join('\n   ').replace(/apikey=[^&\s'"]+/g, 'apikey=…')}`); } else good++;
    }
  };
  await Promise.all(Array.from({ length: 4 }, work));
  console.log(`${good} the same, ${bad} different; largest picture difference ${(worst * 100).toFixed(3)}%`);
  await browser.close(); js.close(); rust.close(); process.exit(bad ? 1 : 0);
}
