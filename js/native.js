// v1.2.9: the desktop app (desktop/, Rust). window.NDDesk = { version, os, launcher, call(command, args) }.
export const desk = globalThis.NDDesk || null;
// v1.2.8: the Android app (android/). There the page runs inside the APK and window.NDApp does what a browser would do.
export const app = globalThis.NDApp || null;
/** Running inside one of the apps, not in a browser */
export const inApp = !!(app || desk);
export const appVersion = () => (app ? app.version() : desk?.version);
/** Renstek Launcher is on this computer: it does the updates */
export const byLauncher = !!desk?.launcher;
const tell = (detail) => dispatchEvent(new CustomEvent('nd-native', { detail }));
/** Events from the app: { type: 'update' | 'voices' | 'saved' | 'saveFail', ... } */
export function onApp(fn) { const f = (e) => fn(e.detail); addEventListener('nd-native', f); return () => removeEventListener('nd-native', f); }

const API = 'https://api.github.com/repos/tunagirit/ninedarter/releases/latest';
const FILES = 'https://github.com/tunagirit/ninedarter/releases/latest/download/';
export const APK_URL = FILES + 'ninedarter.apk';
/** The desktop app's file for this computer, or null (phones, tablets). */
export function deskFile(ua = navigator.userAgent, touch = navigator.maxTouchPoints || 0) {
  if (/android|iphone|ipad|ipod|cros/i.test(ua)) return null;
  if (/windows/i.test(ua)) return FILES + 'ninedarter-windows-setup.exe';
  if (/macintosh/i.test(ua)) return touch > 1 ? null : FILES + 'ninedarter-mac.dmg'; // an iPad says Macintosh
  return /linux/i.test(ua) ? FILES + 'ninedarter-linux.AppImage' : null;
}

/** 1.2.5 < 1.2.5a < 1.2.6 < 0.1.0 < 0.1.1: the numbers started again at 0.1.0 after 1.3.4 */
export function newer(a, b) {
  const p = (v) => { const m = /^v?(\d+)\.(\d+)\.(\d+)([a-z]?)$/.exec(String(v).trim()); return m && [+(+m[1] === 0 && +m[2] > 0), +m[1], +m[2], +m[3], m[4] ? m[4].charCodeAt(0) : 0]; };
  const x = p(a), y = p(b); if (!x || !y) return false;
  for (let i = 0; i < 5; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
}
/** The newest release as { version, url, sha, size } when it is newer than this app, else null. Throws when offline. */
export async function findUpdate(current = app?.version(), get = fetch) {
  if (desk) { const version = await desk.call('update_check'); return version ? { version } : null; } // looked up and checked in Rust
  const r = await get(API, { headers: { Accept: 'application/vnd.github+json' }, cache: 'no-store' });
  if (!r.ok) throw new Error('http ' + r.status);
  const j = await r.json(), f = (j.assets || []).find((x) => x.name === 'ninedarter.apk'), sha = /^sha256:([0-9a-f]{64})$/.exec(f?.digest || '')?.[1];
  if (!sha || !newer(j.tag_name, current)) return null;
  return { version: j.tag_name.replace(/^v/, ''), url: f.browser_download_url, sha, size: f.size };
}
/** Loads and installs what findUpdate found; progress comes through onApp. */
export function startUpdate(u) {
  if (app) return app.update(u.url, u.sha);
  desk.call('update_install').catch((e) => { console.warn('update', e); tell({ type: 'update', state: 'fail', pct: 0 }); });
}
/** Saves a text file where the player wants it. */
export function saveFile(name, content) {
  if (app) return app.save(name, content);
  desk.call('save', { name, content }).then((ok) => ok && tell({ type: 'saved' }), () => tell({ type: 'saveFail' }));
}
// links to other sites open in the browser
if (desk) document.addEventListener('click', (e) => {
  const a = e.target.closest?.('a[href]'); if (!a || !/^(https:|mailto:)/.test(a.getAttribute('href'))) return;
  e.preventDefault(); desk.call('open', { url: a.href }).catch(() => {});
});
