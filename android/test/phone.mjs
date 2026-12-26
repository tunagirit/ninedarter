// Drives the test version on the emulated phone through adb and the web view's debugging port.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createHash } from 'node:crypto';
const PKG = 'com.renstek.ninedarter', wait = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (...a) => execFileSync('adb', a, { encoding: 'utf8', maxBuffer: 1e8 }), sh = (c) => adb('shell', c);
const shot = (n) => fs.writeFileSync(`shots/${n}.png`, execFileSync('adb', ['exec-out', 'screencap', '-p'], { maxBuffer: 1e8 }));
let bad = 0; const check = (n, ok, more = '') => { console.log(ok ? 'ok  ' : 'FAIL', n, more); if (!ok) bad++; };
const version = () => /versionName=(\S+)/.exec(sh(`dumpsys package ${PKG}`))?.[1];
const start = () => sh(`am start -W -n ${PKG}/.MainActivity`);
const front = () => (/mCurrentFocus=.*?([\w.]+)\/([\w.$]+)/.exec(sh('dumpsys window'))?.slice(1).join('/')) || '';
async function until(f, s = 20) { for (let i = 0; i < s * 2; i++) { try { const v = await f(); if (v) return v; } catch { /* again */ } await wait(500); } return null; }

async function page() { // evaluate in the page
  const pid = await until(() => sh(`pidof ${PKG}`).trim()); adb('forward', 'tcp:9222', `localabstract:webview_devtools_remote_${pid}`);
  const l = await until(async () => (await (await fetch('http://localhost:9222/json')).json()).filter((x) => x.type === 'page')[0], 30);
  const ws = new WebSocket(l.webSocketDebuggerUrl); await new Promise((r, x) => { ws.onopen = r; ws.onerror = x; }); let id = 0; const open = {};
  ws.onmessage = (m) => { const d = JSON.parse(m.data); open[d.id]?.(d); };
  const ev = (expression) => new Promise((r, x) => { const n = ++id; open[n] = (d) => (d.result?.exceptionDetails ? x(new Error(JSON.stringify(d.result.exceptionDetails).slice(0, 400))) : r(d.result?.result?.value)); ws.send(JSON.stringify({ id: n, method: 'Runtime.evaluate', params: { expression: `(async()=>{${expression}})()`, awaitPromise: true, returnByValue: true, userGesture: true } })); });
  ev.close = async () => { ws.close(); await wait(2000); }; // the web view keeps the screen on while a debugger is connected
  return ev;
}
function tapText(re) { // presses a button of another app
  sh('uiautomator dump /sdcard/u.xml'); const x = sh('cat /sdcard/u.xml');
  for (const m of x.matchAll(/<node[^>]*text="([^"]*)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/g)) if (re.test(m[1])) { sh(`input tap ${(+m[2] + +m[4]) >> 1} ${(+m[3] + +m[5]) >> 1}`); return m[1]; }
  return null;
}
const press = (t) => `const b=[...document.querySelectorAll('button')].find(b=>b.innerText.includes(${JSON.stringify(t)}));b?.click();return !!b`;
const card = `return document.querySelector('.install-card')?.innerText.replace(/\\s+/g,' ')`;

const flags = () => sh('dumpsys window windows').split(/Window #\d+ /).find((x) => x.includes(`${PKG}/${PKG}.MainActivity}`))?.match(/^\s+fl=.*$/m)?.[0].trim() || 'no window';
start(); await wait(12000); shot('1-home');
check('screen is not kept on in the menu', /^fl=/.test(flags()) && !/KEEP_SCREEN_ON/.test(flags()), flags());
let ev = await page();
check('app is drawn', await ev(`return document.querySelector('#app').children.length>0`), await ev(`return navigator.userAgent`));
check('version', (await ev('return NDApp.version()')) === process.env.WANT);
check('icon font', await ev(`await document.fonts.ready;return document.fonts.check('24px "Material Symbols Rounded"')&&[...document.fonts].some(f=>f.family.includes('Material')&&f.status==='loaded')`));
// the emulated phone can need a moment until it is online
check('server answers', await until(async () => (await ev(`const c=await import('/ninedarter/js/config.js');return (await fetch(c.SUPABASE_URL+'/auth/v1/health',{headers:{apikey:c.SUPABASE_ANON_KEY}})).status`)) === 200, 30));
check('camera maths (Rust)', (await ev('return window.ndCameraCheck()')) === 9);
check('voices', (await until(() => ev('return JSON.parse(NDApp.voices()).length'), 30)) > 0, await ev(`return [...new Set(JSON.parse(NDApp.voices()).map(v=>v.lang))].filter(l=>/^(tr|en)/.test(l)).join()`));
await ev(`NDApp.speak('180','tr-TR','');return 1`);

// camera: the phone asks, the player allows
ev(`try{const s=await navigator.mediaDevices.getUserMedia({video:{facingMode:'environment'}});window.CAM=s.getVideoTracks()[0].readyState}catch(e){window.CAM=e.name}`);
await until(() => tapText(/while using the app/i), 15); await until(() => ev('return window.CAM'), 30); // a slow machine opens the camera late
check('camera', (await ev('return window.CAM')) === 'live', String(await ev('return window.CAM')));

// a match keeps the screen on; the back key goes back
await ev(`localStorage.setItem('test-keep','yes');location.hash='#/play/x01';return 1`); await wait(4000); shot('2-setup'); check('setup page', await ev(`return document.querySelector('.main').innerText.length>100&&!document.querySelector('.nd-splash')`), await ev(`return document.querySelector('.main').innerText.slice(0,80).replace(/\\s+/g,' ')`));
await ev(`[...document.querySelectorAll('button')].filter(b=>/Başla|Start/.test(b.innerText)).pop()?.click();return 1`); await wait(6000); shot('3-game');
check('match started', (await ev('return location.hash')) === '#/game', await ev('return location.hash'));
await ev.close(); check('screen stays on in a match', /KEEP_SCREEN_ON/.test(flags()), flags()); ev = await page();
sh('settings put system accelerometer_rotation 0'); sh('settings put system user_rotation 1'); await wait(2500); shot('4-landscape'); sh('settings put system user_rotation 0'); await wait(1500);
check('turning keeps the match', (await ev('return location.hash')) === '#/game');

// signing in with Google: other sites open in the browser, which brings a code back
await ev(`localStorage.setItem('ninedarter-google-code-verifier','"test"');window.BACK=0;addEventListener('nd-native',e=>{if(e.detail.type==='signin')window.BACK++});setTimeout(()=>location.assign('https://example.com/'),300);return 1`);
check('another site opens in the browser', await until(() => front() && !front().startsWith(PKG + '/'), 15), front());
sh(`am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d "com.renstek.ninedarter://signin?code=test-code-1"`);
check('the browser hands the sign-in code over', await until(() => ev('return window.BACK===1'), 10) && front().startsWith(PKG + '/'), `${await ev('return window.BACK')} ${front()}`);
check('the page asks the server with it', await until(() => ev(`return performance.getEntriesByType('resource').some(e=>e.name.includes('/auth/v1/token?grant_type=pkce'))`), 20));
const rest = await ev(`return [NDApp.signIn()??'none',!!JSON.parse(localStorage['ninedarter:v1']).account,Object.keys(localStorage).filter(k=>k.startsWith('ninedarter-google')).length].join()`); check('once, and a wrong code signs nobody in', rest === 'none,false,0', rest);

// update: settings page -> download -> allow -> install
const apk = fs.readFileSync('srv/ninedarter.apk'), sha = createHash('sha256').update(apk).digest('hex');
const rel = (v, s) => `window.fetch0||=window.fetch;window.fetch=(u,o)=>String(u).includes('releases/latest')?Promise.resolve(new Response(JSON.stringify({tag_name:'v${v}',assets:[{name:'ninedarter.apk',size:${apk.length},digest:'sha256:${s}',browser_download_url:'http://10.0.2.2:8000/ninedarter.apk'}]}))):fetch0(u,o);location.hash='#/';await new Promise(r=>setTimeout(r,600));location.hash='#/settings';await new Promise(r=>setTimeout(r,1500));${card}`;
let c = await ev(rel(process.env.WANT, sha)); c = await until(async () => { const x = await ev(card); return /en güncel|newest/.test(x) && x; }) || await ev(card); check('nothing newer', /en güncel|newest/.test(c), c); shot('5-latest');
c = await ev(rel('0.99.0', 'a'.repeat(64))); c = await until(async () => { const x = await ev(card); return /0\.99\.0/.test(x) && x; }) || await ev(card); check('newer version is shown', /0\.99\.0/.test(c), c); shot('6-new');
await ev(press(/Güncelle/.test(c) ? 'Güncelle' : 'Update')); c = await until(async () => { const x = await ev(card); return !/Downloading|İndiriliyor|New version|Yeni sürüm/.test(x) && x; }, 30) || await ev(card); check('a changed file is refused', /yüklenemedi|did not work/.test(c), c);
await ev(rel('0.99.0', sha)); await until(async () => /0\.99\.0/.test(await ev(card))); const go = () => ev(`const b=document.querySelector('.install-card button');b.click();return 1`);
await go(); check('asks to allow installing', await until(() => /settings/i.test(front()), 15), front()); await wait(1500); shot('7-allow'); sh('input keyevent 4');
await wait(2500); c = await ev(card); check('not allowed: nothing happens', /kurulmadı|not installed/.test(c), c);
sh(`appops set ${PKG} REQUEST_INSTALL_PACKAGES allow`); await wait(1000); start(); await wait(1500);
await until(async () => { try { return await ev('return 1'); } catch { return 0; } }, 3).then(async (v) => { if (!v) { ev = await page(); await wait(6000); } });
await ev(rel('0.99.0', sha)); await until(async () => /0\.99\.0/.test(await ev(card))); await go(); await until(() => /install/i.test(front()), 20); await wait(1500); shot('8-install');
check('Android asks to update', await until(() => tapText(/^(update|güncelle|install)$/i), 15));
check('updated itself', await until(() => version() === '0.99.0', 60), version());
await wait(2000); start(); ev = await page(); await wait(8000); shot('9-updated');
check('new version runs, data kept', (await ev(`return NDApp.version()+localStorage.getItem('test-keep')+!!JSON.parse(localStorage['ninedarter:v1']).active`)) === '0.99.0yestrue');

// without internet
sh('svc wifi disable'); sh('svc data disable'); sh(`am force-stop ${PKG}`); await wait(2000); start(); ev = await page(); await wait(9000); shot('10-offline');
check('works without internet', await ev(`return document.querySelector('#app').children.length>0&&[...document.fonts].some(f=>f.family.includes('Material')&&f.status==='loaded')`));
check('no crash', !/FATAL EXCEPTION[\s\S]{0,300}ninedarter/.test(adb('logcat', '-d')));
console.log(bad ? `${bad} FAILED` : 'ALL OK'); process.exit(bad ? 1 : 0);
