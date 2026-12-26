// Test versions only: runs in the page, checks the app and presses "Update".
window === top && addEventListener('load', async () => {
  const call = (c, a) => window.__TAURI_INTERNALS__.invoke(c, a), wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const say = (line) => call('report', { line }), check = (n, ok, more = '') => say(`${ok ? 'ok  ' : 'FAIL'} ${n} ${more}`);
  const until = async (f, s = 25) => { for (let i = 0; i < s * 4; i++) { try { const v = await f(); if (v) return v; } catch { /* again */ } await wait(250); } return null; };
  const card = () => document.querySelector('.install-card')?.innerText.replace(/\s+/g, ' ') || '';
  const settings = async () => { location.hash = '#/'; await wait(700); location.hash = '#/settings'; };
  window.addEventListener('error', (e) => say('note page error ' + e.message)); window.addEventListener('unhandledrejection', (e) => say('note rejected ' + (e.reason?.message || e.reason)));
  try {
    await until(() => document.querySelector('#app').children.length && !document.querySelector('.nd-splash')); await wait(1000);
    check('page is drawn', document.querySelector('.main')?.innerText.length > 50, navigator.userAgent);
    await document.fonts.ready; check('icons and fonts', ['Material', 'Roboto'].every((n) => [...document.fonts].some((f) => f.family.includes(n) && f.status === 'loaded')));
    if (NDDesk.version !== '0.99.0') {
      await say(`note secure ${isSecureContext} camera ${!!navigator.mediaDevices?.getUserMedia} rtc ${typeof RTCPeerConnection} speech ${'speechSynthesis' in window && speechSynthesis.getVoices().length} colours ${CSS.supports('color', 'oklch(0.5 0.1 50)')} ${CSS.supports('color', 'color-mix(in oklch, red, blue)')} origin ${location.origin}`);
      if (navigator.mediaDevices?.getUserMedia) await Promise.race([navigator.mediaDevices.getUserMedia({ video: true }).then((s) => { s.getTracks().forEach((t) => t.stop()); return say('note camera opened'); }, (e) => say('note camera ' + e.name)), wait(5000).then(() => say('note camera asks'))]);
      const c = await (await fetch('/js/config.js')).text(), of = (k) => c.match(new RegExp(k + "\\s*=\\s*['\"]([^'\"]+)"))[1]; // import() finds nothing from here in WebKit
      check('server answers', (await fetch(of('SUPABASE_URL') + '/auth/v1/health', { headers: { apikey: of('SUPABASE_ANON_KEY') } })).status === 200);
      check('camera maths (Rust)', await until(() => window.ndCameraCheck() === 9, 10));
      check('only links are opened', await call('open', { url: 'file:///etc/passwd' }).then(() => false, () => true));
      const back = new Promise((r) => addEventListener('nd-native', (e) => e.detail.type === 'signin' && r(e.detail.code))); await say(`code ${await call('google_port')}`); check('the browser hands the sign-in code over', await Promise.race([back, wait(15000)]) === 'test-code-1');
      await call('keep_awake', { on: true }).then(() => say('ok   screen can be kept on'), (e) => say('note keep awake: ' + e)); await call('keep_awake', { on: false });
      localStorage.setItem('test-keep', 'yes');
      location.hash = '#/play/x01'; await wait(1500); [...document.querySelectorAll('button')].filter((b) => /Başla|Start/.test(b.innerText)).pop()?.click();
      check('match started', await until(() => location.hash === '#/game' && document.querySelector('.main').innerText.includes('501'))); await wait(1500); await say('shot game');  await wait(3000);
      const press = () => document.querySelector('.install-card button').click();
      await settings(); check('newer version is shown', await until(() => /0\.99\.0/.test(card())), card()); await say('shot update'); await wait(2500);
      press(); check('a changed file is refused', await until(() => /yüklenemedi|did not work/.test(card()), 60), card());
      await settings(); await until(() => /0\.99\.0/.test(card())); await say('note updating'); press(); await wait(90000); await say('FAIL update: still the old version ' + card()); await say('end');
    } else {
      check('new version runs, data kept', localStorage.getItem('test-keep') === 'yes' && !!JSON.parse(localStorage['ninedarter:v1']).active);
      await settings(); check('nothing newer', await until(() => /en güncel|newest/.test(card())), card()); await say('shot updated'); await wait(3000); await say('end');
    }
  } catch (e) { await say(`FAIL test ${e} ${e?.stack || ''}`.replace(/\s+/g, ' ')); await say('end'); }
});
