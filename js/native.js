// v1.2.8: the Android app (android/). There the page runs inside the APK and window.NDApp does what a browser would do.
export const app = globalThis.NDApp || null;
/** Events from the app: { type: 'update' | 'voices' | 'saved' | 'saveFail', ... } */
export function onApp(fn) { const f = (e) => fn(e.detail); addEventListener('nd-native', f); return () => removeEventListener('nd-native', f); }

const API = 'https://api.github.com/repos/tunagirit/ninedarter/releases/latest';
export const APK_URL = 'https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter.apk';

/** 1.2.5 < 1.2.5a < 1.2.6 */
export function newer(a, b) {
  const p = (v) => { const m = /^v?(\d+)\.(\d+)\.(\d+)([a-z]?)$/.exec(String(v).trim()); return m && [+m[1], +m[2], +m[3], m[4] ? m[4].charCodeAt(0) : 0]; };
  const x = p(a), y = p(b); if (!x || !y) return false;
  for (let i = 0; i < 4; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
}
/** The newest release as { version, url, sha, size } when it is newer than this app, else null. Throws when offline. */
export async function findUpdate(current = app?.version(), get = fetch) {
  const r = await get(API, { headers: { Accept: 'application/vnd.github+json' }, cache: 'no-store' });
  if (!r.ok) throw new Error('http ' + r.status);
  const j = await r.json(), f = (j.assets || []).find((x) => x.name === 'ninedarter.apk'), sha = /^sha256:([0-9a-f]{64})$/.exec(f?.digest || '')?.[1];
  if (!sha || !newer(j.tag_name, current)) return null;
  return { version: j.tag_name.replace(/^v/, ''), url: f.browser_download_url, sha, size: f.size };
}
