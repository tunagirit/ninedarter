// ninedarter service worker — network-first app shell (always revalidated), offline fallback, runtime cache for flags.
const VERSION = 'nd-v0.26.0';
const FLAGS = 'nd-flags';
const CALLER = 'nd-caller'; // the recorded caller: kept over versions, a new recording has a new ?v=
const SHELL = [
  './', './index.html', './manifest.webmanifest', './css/app.css', './css/old.js', './fonts/fonts.css', './fonts/icons.woff2', './fonts/roboto-flex-latin.woff2', './fonts/roboto-flex-latin-ext.woff2', './icons/icon.svg', './icons/renstek-mark.svg',
  './vendor/preact-htm.js', './js/main.js', './js/store.js', './js/i18n.js', './js/ui.js', './js/voice.js', './js/native.js', './js/darts.js', './js/bot.js', './js/match.js',
  './js/engines/x01.js', './js/engines/cricket.js', './js/engines/training.js',
  './js/screens/home.js', './js/screens/setup.js', './js/screens/game.js', './js/screens/results.js', './js/screens/stats.js', './js/screens/players.js', './js/screens/settings.js', './js/screens/common.js', './js/screens/statstable.js', './js/screens/profile.js', './js/cloud.js', './js/config.js', './js/teams.js', './js/screens/social.js', './js/screens/starter.js', './js/screens/arena.js', './js/screens/online.js', './js/online/rules.js', './js/online/sync.js', './js/online/video.js', './js/flags.js', './js/screens/camera.js', './js/screens/train.js', './js/cam/vision.js', './js/cam/rust.js', './js/cam/vision.wasm', './js/cam/engine.js', './js/cam/samples.js', './js/cam/link.js', './js/cam/remote.js', './js/screens/camlink.js', './vendor/supabase.js', './icons/icon-v3-192.png',
];

self.addEventListener('install', (e) => {
  // cache: 'reload' bypasses the browser's HTTP cache so a new version never stores stale files
  e.waitUntil(caches.open(VERSION).then((c) => c.addAll(SHELL.map((u) => new Request(u, { cache: 'reload' })))).then(() => self.skipWaiting()));
});

self.addEventListener('activate', (e) => {
  e.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((k) => k !== VERSION && k !== FLAGS && k !== CALLER).map((k) => caches.delete(k)))).then(() => self.clients.claim()));
});

self.addEventListener('fetch', (e) => {
  const req = e.request;
  if (req.method !== 'GET') return;
  const url = new URL(req.url);
  // flags: stale-while-revalidate
  if (url.hostname === 'cdn.jsdelivr.net' && url.pathname.includes('/flag-icons')) {
    e.respondWith(caches.open(FLAGS).then(async (c) => {
      const hit = await c.match(req);
      const net = fetch(req).then((r) => { if (r.ok && r.type !== 'opaque') c.put(req, r.clone()); return r; }).catch(() => hit);
      return hit || net;
    }));
    return;
  }
  if (url.origin !== location.origin) return;
  if (url.pathname.includes('/caller/')) {
    e.respondWith(caches.open(CALLER).then(async (c) => (await c.match(req)) || fetch(req).then(async (r) => {
      if (r.status === 200) { const copy = r.clone(); await c.delete(req, { ignoreSearch: true }); await c.put(req, copy); }
      return r;
    })));
    return;
  }
  // v1.2.11 fonts: from the cache of this version first, so text and icons never wait for the network
  if (url.pathname.endsWith('.woff2')) {
    e.respondWith(caches.open(VERSION).then(async (c) => (await c.match(req)) || fetch(req).then((r) => { if (r.ok) c.put(req, r.clone()); return r; })));
    return;
  }
  // App shell: network first and always revalidated with the server (cache: 'no-cache'),
  // so a new deploy shows up on the next load; the cached copy is only used offline.
  // A transient server error (e.g. 503 from the CDN) is retried once, then the cached copy is used.
  e.respondWith((async () => {
    try {
      let r = await fetch(req, { cache: 'no-cache' });
      if (r.status >= 500) r = await fetch(req, { cache: 'no-cache' }).catch(() => r);
      if (r.ok) { const copy = r.clone(); caches.open(VERSION).then((c) => c.put(req, copy)); return r; }
      return (await caches.match(req)) || r;
    } catch {
      return (await caches.match(req)) || (await caches.match('./index.html')) || Response.error();
    }
  })());
});
