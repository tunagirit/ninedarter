// v1.2.1 camera scoring — learning. Every confirmed or corrected dart teaches this device how far the tip really was from
// the detected one. With permission (settings.camShare, off by default) the straightened board pictures of the darts are
// also sent to the server, so that everybody's detection improves; no picture is kept or sent without it.
import { getState, update } from '../store.js';
import { sb } from '../cloud.js';

const clamp = (v, a) => Math.max(-a, Math.min(a, v));
const PRIOR_N = 12, KEEP = 60, APP = '1.2.4';

/** Length (mm) of the metal point the camera does not see: shared starting value + what was learned on this device. */
export function learnedH0(s = getState().settings) {
  const base = clamp(+s.camPrior?.h0 || 0, 10), own = Array.isArray(s.camLearn2) ? s.camLearn2 : [];
  return clamp((base * PRIOR_N + own.reduce((a, b) => a + b, 0)) / (PRIOR_N + own.length), 12);
}
/** What h0 would have made this dart exact; null when the dart cannot tell (straight-on view, wild correction). */
export function residual(dart, h0, tip) {
  if (!dart || dart.guess || !(dart.k > 0.25)) return null;
  const dx = dart.x - tip.x, dy = dart.y - tip.y, along = dx * dart.dir.x + dy * dart.dir.y, side = Math.abs(dx * dart.dir.y - dy * dart.dir.x);
  const h = h0 + along / dart.k;
  return side < 9 && Math.abs(h) < 35 ? h : null;
}

/**
 * A finished visit. darts: [{ n, m, det (what the camera saw or null), tip (exact point tapped by the player or null), fixed, h0, picture }]
 */
export async function learn(darts, pose, toJpeg, may = true) {
  const share = may && getState().settings.camShare === true, rows = [];
  for (const d of darts) {
    if (!d.det && !d.tip) continue;
    const h = d.det?.moved ? null : d.fixed ? (d.tip ? residual(d.det, d.h0, d.tip) : null) : residual(d.det, d.h0, d.det);
    if (h != null) update((s) => { s.settings.camLearn2 = [...(s.settings.camLearn2 || []), Math.round(clamp(h, 20) * 10) / 10].slice(-KEEP); });
    if (!share) continue;
    const r1 = (v) => Math.round(v * 10) / 10;
    const row = { id: crypto.randomUUID(), corrected: !!d.fixed, n: d.n, m: d.m, h: h == null ? null : r1(h), app: APP,
      tip_x: d.tip ? r1(d.tip.x) : null, tip_y: d.tip ? r1(d.tip.y) : null,
      guess: d.det ? { x: r1(d.det.x), y: r1(d.det.y), n: d.det.seg.n, m: d.det.seg.m, k: r1(d.det.k * 10) / 10, dx: r1(d.det.dir.x * 100) / 100, dy: r1(d.det.dir.y * 100) / 100, h0: r1(d.h0), guess: !!d.det.guess } : null,
      pose: pose ? { x: Math.round(pose.x), y: Math.round(pose.y), h: Math.round(pose.h) } : null };
    // pictures: every corrected dart, and one in six of the correct ones
    const blob = d.picture && (d.fixed || Math.random() < 1 / 6) ? await toJpeg(d.picture) : null;
    rows.push({ id: row.id, row, blob });
  }
  if (rows.length) { await queue(rows); flush(); }
}

// ---------- upload queue (IndexedDB: survives a closed app and works offline) ----------
let dbp = null;
const db = () => dbp || (dbp = new Promise((res, rej) => { const r = indexedDB.open('ninedarter-cam', 1); r.onupgradeneeded = () => r.result.createObjectStore('q', { keyPath: 'id' }); r.onsuccess = () => res(r.result); r.onerror = () => { dbp = null; rej(r.error); }; }));
const run = async (mode, fn) => { const d = await db(); return new Promise((res, rej) => { const t = d.transaction('q', mode), r = fn(t.objectStore('q')); t.oncomplete = () => res(r?.result); t.onerror = t.onabort = () => rej(t.error); }); };
async function queue(rows) {
  try {
    if ((await run('readonly', (o) => o.count())) > 150) return; // offline for long: keep what we have
    await run('readwrite', (o) => { rows.forEach((r) => o.put(r)); });
  } catch {}
}
export const clearQueue = () => run('readwrite', (o) => o.clear()).catch(() => {});

let busy = false;
export async function flush() {
  const st = getState();
  if (busy || st.settings.camShare !== true || !st.account || !navigator.onLine) return;
  busy = true;
  try {
    const c = await sb(), uid = st.account.uid, items = (await run('readonly', (o) => o.getAll())) || [];
    for (const it of items.slice(0, 40)) {
      if (getState().settings.camShare !== true || getState().account?.uid !== uid) break;
      const row = { ...it.row, owner: uid, image: null };
      if (it.blob) {
        const path = `${uid}/${it.id}.jpg`;
        const { error } = await c.storage.from('cam-samples').upload(path, it.blob, { contentType: 'image/jpeg', upsert: false });
        if (!error || /exist/i.test(error.message || '')) row.image = path;
        else if (/fetch|network/i.test(error.message || '')) break;
      }
      const { error } = await c.from('cam_samples').insert(row);
      // 23505 = already stored, 42501 / 23514 = refused for good (quota, bad value); anything else (offline, server not ready): later
      if (error && !['23505', '42501', '23514'].includes(error.code)) break;
      if (error && error.code !== '23505' && row.image) c.storage.from('cam-samples').remove([row.image]).catch(() => {});
      await run('readwrite', (o) => o.delete(it.id));
    }
  } catch {} finally { busy = false; }
}

/** The starting value learned from everybody's corrections (the server only gives it out once enough players took part). */
export async function loadPrior() {
  const p = getState().settings.camPrior;
  if (p && Date.now() - p.at < 864e5) return;
  try {
    const { data, error } = await (await sb()).rpc('cam_tuning');
    if (error) return;
    update((s) => { s.settings.camPrior = { h0: clamp(+data?.h0 || 0, 10), darts: +data?.darts || 0, at: Date.now() }; });
  } catch {}
}

/** Remove everything I sent (called from the settings and before the account is deleted). */
export async function deleteSamples() {
  await clearQueue();
  const { account } = getState(); if (!account) return;
  const c = await sb(), box = c.storage.from('cam-samples');
  for (let i = 0; i < 20; i++) {
    const { data, error } = await box.list(account.uid, { limit: 100 });
    if (error) throw error;
    if (!data?.length) break;
    const { error: e } = await box.remove(data.map((o) => `${account.uid}/${o.name}`)); if (e) throw e;
  }
  const { error } = await c.from('cam_samples').delete().eq('owner', account.uid);
  if (error) throw error;
}
