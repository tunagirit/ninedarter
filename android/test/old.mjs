// The page in an old Chromium: node old.mjs NAME CHROME PORT
import { spawn } from 'node:child_process'; import fs from 'node:fs';
const [, , name, exe, port] = process.argv, wait = (ms) => new Promise((r) => setTimeout(r, ms));
const p = spawn(exe, ['--headless', '--no-sandbox', '--disable-gpu', '--remote-debugging-port=' + port, '--user-data-dir=/tmp/' + name, '--window-size=400,800', 'about:blank'], { stdio: 'ignore' });
let t; for (let i = 0; i < 60 && !t; i++) { await wait(500); try { t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === 'page'); } catch {} }
console.log((await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()).Browser);
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((r) => (ws.onopen = r)); let id = 0; const open = {};
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id) return open[d.id]?.(d.result); if (d.method === 'Runtime.exceptionThrown') console.log('error', (d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text).slice(0, 250)); if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') console.log('console', JSON.stringify(d.params.args.map((a) => a.value ?? a.description)).slice(0, 250)); };
const cmd = (method, params = {}) => new Promise((r) => { open[++id] = r; ws.send(JSON.stringify({ id, method, params })); }), ev = async (e) => { const r = await cmd('Runtime.evaluate', { expression: `(async()=>{${e}})()`, awaitPromise: true, returnByValue: true }); return r?.exceptionDetails ? 'ERR ' + (r.exceptionDetails.exception?.description || '').slice(0, 200) : r?.result?.value; };
const shot = async (n) => fs.writeFileSync(`shots/${name}-${n}.png`, Buffer.from((await cmd('Page.captureScreenshot')).data, 'base64'));
fs.mkdirSync('shots', { recursive: true }); await cmd('Runtime.enable'); await cmd('Page.enable'); await cmd('Page.navigate', { url: 'http://localhost:8080/ninedarter/' }); await wait(9500);
console.log('colours oklch', await ev("return CSS.supports('color','oklch(0.5 0.1 50)')"), 'color-mix', await ev("return CSS.supports('color','color-mix(in srgb, red, blue)')"), ':has', await ev("return CSS.supports('selector(:has(a))')"), 'dvh', await ev("return CSS.supports('height','1dvh')"), 'container', await ev("return CSS.supports('container-type','inline-size')"));
console.log('drawn', await ev("return !!document.querySelector('#app .shell')"), 'camera maths', await ev('return window.ndCameraCheck?.()'), 'text', JSON.stringify(await ev("return document.querySelector('#app').innerText.slice(0,80)"))); await shot('home');
await ev("location.hash='#/play/x01'"); await wait(1500); await shot('setup'); await ev("document.querySelector('.start-bar .btn').click()"); await wait(1500);
await ev("for(const k of ['6','0','Enter'])dispatchEvent(new KeyboardEvent('keydown',{key:k,bubbles:true}))||0;return 1"); await wait(800); await shot('game'); console.log('match', await ev("return location.hash+' '+document.querySelector('.main').innerText.replace(/\\s+/g,' ').slice(0,90)"));
p.kill(); process.exit();
