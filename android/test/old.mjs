// The page in an old Chromium: node old.mjs NAME CHROME PORT
import { spawn } from 'node:child_process'; import fs from 'node:fs';
const [, , name, exe, port] = process.argv, wait = (ms) => new Promise((r) => setTimeout(r, ms));
const p = spawn(exe, ['--headless', '--no-sandbox', '--disable-gpu', '--hide-scrollbars', '--lang=en-US', '--remote-debugging-port=' + port, '--user-data-dir=/tmp/' + name, '--window-size=400,800', 'about:blank'], { stdio: 'ignore' });
let t; for (let i = 0; i < 60 && !t; i++) { await wait(500); try { t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
console.log((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).Browser);
let bad = 0; const check = (n, ok, more = '') => { console.log(ok ? 'ok  ' : 'FAIL', n, more); if (!ok) bad++; };
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r)); let id = 0; const open = {}, errors = [];
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) return open[d.id]?.(d.result); if (d.method === 'Runtime.exceptionThrown') errors.push((d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text).slice(0, 250)); };
const cmd = (method, params = {}) => new Promise((r) => { open[++id] = r; ws.send(JSON.stringify({ id, method, params })); }), ev = async (e) => { const r = await cmd('Runtime.evaluate', { expression: `(async()=>{${e}})()`, awaitPromise: true, returnByValue: true }); return r?.exceptionDetails ? 'ERR ' + (r.exceptionDetails.exception?.description || '').slice(0, 200) : r?.result?.value; };
const shot = async (n) => { fs.mkdirSync('shots', { recursive: true }); fs.writeFileSync(`shots/${name}-${n}.png`, Buffer.from((await cmd('Page.captureScreenshot')).data, 'base64')); };
const tap = async (sel) => { const r = JSON.parse(await ev(`const r=document.querySelector('${sel}').getBoundingClientRect();return JSON.stringify([r.x+r.width/2,r.y+r.height/2])`)); for (const type of ['mousePressed', 'mouseReleased']) await cmd('Input.dispatchMouseEvent', { type, x: r[0], y: r[1], button: 'left', clickCount: 1 }); };
const go = async (h, ms = 1300) => { await ev(`location.hash='${h}'`); await wait(ms); }, color = (sel, k = 'backgroundColor') => ev(`return getComputedStyle(document.querySelector('${sel}')).${k}`);
await cmd('Runtime.enable'); await cmd('Page.enable'); await cmd('Page.navigate', { url: 'http://localhost:8080/ninedarter/' }); await wait(1200); await shot('0-start'); await wait(8000);
check('app is drawn', await ev("return !!document.querySelector('#app .shell')")); check('camera maths (Rust)', (await ev('return window.ndCameraCheck?.()')) === 9);
console.log('     old style sheet:', await ev('return !!window.ndOld')); check('colours', /^rgb\(2\d\d/.test(await color('.hero') + await color('body')) || /^rgb\(2\d\d/.test(await color('body')), await color('body') + ' ' + await color('.avatar svg', 'fill')); check('avatar has its colour', !/rgb\(0, 0, 0\)/.test(await color('.avatar svg', 'fill'))); await shot('1-home');
await go('#/play/x01'); await shot('2-setup'); await tap('.start-bar .btn'); await wait(6500);
for (const k of ['6', '0', 'Enter']) await cmd('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code: k === 'Enter' ? k : 'Digit' + k });
await wait(1200); await shot('3-game'); const g = await ev("return location.hash+' '+document.querySelector('.main').innerText.replace(/\\s+/g,' ').slice(0,110)"); check('a match', /#\/game .*441/.test(g), g);
check('one card uses the whole width', await ev("const c=document.querySelector('.pcard').getBoundingClientRect(),p=document.querySelector('.players').getBoundingClientRect();return c.width>p.width*.9"));
await go('#/settings'); await shot('4-settings'); check('theme colours are shown', !/rgba\(0, 0, 0, 0\)/.test(await color('.swatch'))); const was = await color('.btn');
await ev("document.querySelectorAll('.swatches .swatch')[5].click()"); await wait(700); await shot('5-other-hue'); check('the theme colour can change', (await color('.btn')) !== was, was + ' ' + await color('.btn'));
await ev("[...document.querySelectorAll('.seg')].find(b=>/Dark/.test(b.innerText)).click()"); await wait(700); await shot('6-dark'); check('dark theme', /^rgb\([1-5]?\d,/.test(await color('body')), await color('body'));
check('no errors', !errors.length, errors.join(' | ')); p.kill(); process.exit(bad ? 1 : 0);
