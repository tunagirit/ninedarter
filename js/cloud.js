// Account system on Supabase: auth (email + username + password), password reset,
// avatar upload, match sync and friends. Everything degrades gracefully when not configured/offline.
import { SUPABASE_URL, SUPABASE_ANON_KEY } from './config.js';
import { getState, update } from './store.js';
import { desk } from './native.js';

export const cloudEnabled = () => !!(SUPABASE_URL && SUPABASE_ANON_KEY);
export const isUuid = (s) => typeof s === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(s);
export const USERNAME_RE = /^[A-Za-z0-9_.]{3,20}$/;
const SITE = () => (desk ? 'https://tunagirit.github.io/ninedarter/' : location.origin + location.pathname);

let client = null, loading = null;
function loadScript(src) {
  return new Promise((res, rej) => { const s = document.createElement('script'); s.src = src; s.onload = res; s.onerror = rej; document.head.appendChild(s); });
}
export async function sb() {
  if (!cloudEnabled()) throw new Error('not-configured');
  if (client) return client;
  if (!loading) loading = (async () => {
    if (!window.supabase) await loadScript(new URL('../vendor/supabase.js', import.meta.url).href);
    client = window.supabase.createClient(SUPABASE_URL, SUPABASE_ANON_KEY, { auth: { persistSession: true, autoRefreshToken: true, detectSessionInUrl: true, flowType: 'implicit', storageKey: 'ninedarter-auth' } });
    return client;
  })();
  return loading;
}

const PROFILE_COLS = 'id,username,display_name,avatar_url,country,stats';
const setCloud = (patch) => update((s) => { s.cloud = { ...s.cloud, ...patch }; });

// ---------- lifecycle ----------
export async function initCloud() {
  if (!cloudEnabled()) return;
  const hadAuthHash = /access_token=|error_description=|type=recovery/.test(location.hash);
  try {
    const c = await sb();
    c.auth.onAuthStateChange((event, session) => {
      if (event === 'PASSWORD_RECOVERY') setCloud({ recovery: true });
      if (event === 'SIGNED_OUT') {
        // Back to a clean guest: no account identity, no saved players on this device
        update((s) => {
          const uid = s.account?.uid;
          s.account = null; s.friends = []; s.friendReqs = []; s.players = []; s.lastSetup = {}; s.inbox = { convs: [], unread: 0 };
          // v1.2.0: the next person on this device must not see this account's games (they stay in the cloud)
          if (uid) { s.matches = s.matches.filter((m) => !m.remote && !m.players.some((p) => p.id === uid)); s.paused = []; s.active = null; }
          s.profile = { localId: 'g' + Math.random().toString(36).slice(2, 12), name: '', photo: null, hue: 50, shape: 'cookie', linked: false };
        });
      }
      if ((event === 'SIGNED_IN' || event === 'INITIAL_SESSION') && session) setTimeout(() => loadAccount(session.user), 0);
    });
    if (hadAuthHash) {
      const err = new URLSearchParams(location.hash.slice(1)).get('error_description');
      if (err) setCloud({ lastError: err });
      setTimeout(() => { history.replaceState(null, '', SITE() + '#/profile'); dispatchEvent(new HashChangeEvent('hashchange')); }, 50);
    }
  } catch (e) { setCloud({ lastError: String(e.message || e) }); }
}

async function loadAccount(user) {
  const c = await sb();
  const { data: prof } = await c.from('profiles').select(PROFILE_COLS).eq('id', user.id).maybeSingle();
  const acc = { uid: user.id, email: user.email, username: prof?.username || user.user_metadata?.username || 'player', displayName: prof?.display_name || '', avatar: safePhoto(prof?.avatar_url), country: prof?.country || null };
  const localPhoto = getState().profile.photo;
  // a nationality picked before signing in is uploaded once (needs the v1.1.2 "country" column)
  const localCountry = getState().profile.country;
  if (!acc.country && localCountry) { const { error } = await c.from('profiles').update({ country: localCountry }).eq('id', user.id); if (!error) acc.country = localCountry; }
  update((s) => {
    s.account = acc;
    // Link the local "me" identity to this account (first time only) and migrate local history.
    const p = s.profile;
    if (!p.linked && p.localId !== acc.uid) {
      const old = p.localId;
      const swap = (pl) => (pl.id === old ? { ...pl, id: acc.uid, name: acc.username, kind: 'me' } : pl);
      s.matches = s.matches.map((m) => (m.players.some((x) => x.id === old) ? { ...m, players: m.players.map(swap), winner: m.winner === old ? acc.uid : m.winner, synced: false } : m));
      if (s.active) s.active = { ...s.active, config: { ...s.active.config, players: s.active.config.players.map(swap) } };
      for (const k of Object.keys(s.lastSetup)) s.lastSetup[k] = { ...s.lastSetup[k], players: (s.lastSetup[k].players || []).map(swap) };
    }
    s.profile = { ...p, localId: acc.uid, linked: true, name: acc.displayName || acc.username, photo: acc.avatar || p.photo, country: acc.country || p.country || null };
  });
  // A photo picked before signing in only lived on this device: upload it so friends can see it.
  if (!acc.avatar && localPhoto && localPhoto.startsWith('data:')) {
    fetch(localPhoto).then((r) => r.blob()).then((b) => uploadAvatar(b)).catch(() => {});
  }
  purgeBadRemote();
  syncAll().catch(() => {});
  startPolling();
}

// ---------- background refresh (friends, photos, messages) ----------
let pollId = 0;
function startPolling() {
  if (pollId) return;
  const tick = () => { if (getState().account && document.visibilityState === 'visible') { loadInbox().catch(() => {}); loadFriends().catch(() => {}); } };
  pollId = setInterval(tick, 30000);
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') tick(); });
}

export async function syncAll() {
  if (!getState().account) return;
  setCloud({ syncing: true });
  try { await Promise.all([syncMatches(), loadFriends(), loadInbox()]); setCloud({ syncing: false, lastSync: Date.now(), lastError: null }); }
  catch (e) { setCloud({ syncing: false, lastError: String(e.message || e) }); }
}

// ---------- auth ----------
export async function signUp({ email, username, password, displayName }) {
  const c = await sb();
  if (!USERNAME_RE.test(username)) throw new Error('username-format');
  const { data: ok, error: e1 } = await c.rpc('username_available', { u: username });
  if (e1) throw e1;
  if (!ok) throw new Error('username-taken');
  const { data, error } = await c.auth.signUp({ email, password, options: { data: { username, display_name: (displayName || '').trim() }, emailRedirectTo: SITE() } });
  if (error) throw error;
  return { needsConfirm: !data.session };
}
export async function signIn({ email, password }) {
  const c = await sb();
  const { error } = await c.auth.signInWithPassword({ email, password });
  if (error) throw error;
}
export async function signOut() {
  const c = await sb();
  await syncMatches().catch(() => {}); // upload what is left before the device forgets this account's games
  await c.auth.signOut();
}
export async function sendReset(email) {
  const c = await sb();
  const { error } = await c.auth.resetPasswordForEmail(email, { redirectTo: SITE() });
  if (error) throw error;
}
/** Re-check the current password before a sensitive change (password, account deletion). */
export async function verifyPassword(current) {
  const c = await sb();
  const email = getState().account?.email;
  if (!email) throw new Error('not-signed-in');
  const { error } = await c.auth.signInWithPassword({ email, password: current });
  if (error) throw new Error('wrong-password');
}
/** In the e-mail reset flow no current password is needed; otherwise it is checked first. */
export async function setNewPassword(password, current) {
  const c = await sb();
  if (!getState().cloud?.recovery) await verifyPassword(current || '');
  const { error } = await c.auth.updateUser({ password });
  if (error) throw error;
  setCloud({ recovery: false });
}
export async function changeUsername(username) {
  if (!USERNAME_RE.test(username)) throw new Error('username-format');
  const c = await sb();
  const acc = getState().account;
  const { data: ok } = await c.rpc('username_available', { u: username });
  if (!ok && username.toLowerCase() !== acc.username.toLowerCase()) throw new Error('username-taken');
  const { error } = await c.from('profiles').update({ username, updated_at: new Date().toISOString() }).eq('id', acc.uid);
  if (error) throw error;
  update((s) => { s.account = { ...s.account, username }; s.profile = { ...s.profile, name: s.account.displayName || username }; });
}
/** Display name shown to others; empty = fall back to the username. */
export async function setDisplayName(name) {
  const v = (name || '').trim().slice(0, 24);
  const c = await sb();
  const acc = getState().account;
  const { error } = await c.from('profiles').update({ display_name: v || null, updated_at: new Date().toISOString() }).eq('id', acc.uid);
  if (error) throw error;
  update((s) => { s.account = { ...s.account, displayName: v }; s.profile = { ...s.profile, name: v || s.account.username }; });
}

// ---------- avatar ----------
/** Center-crop + downscale an image file to a square JPEG blob. */
export async function squareImage(file, size = 256) {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = rej; i.src = url; });
    const s = Math.min(img.naturalWidth, img.naturalHeight);
    const cv = document.createElement('canvas'); cv.width = cv.height = size;
    cv.getContext('2d').drawImage(img, (img.naturalWidth - s) / 2, (img.naturalHeight - s) / 2, s, s, 0, 0, size, size);
    const blob = await new Promise((res) => cv.toBlob(res, 'image/jpeg', 0.85));
    return { blob, dataUrl: cv.toDataURL('image/jpeg', 0.8) };
  } finally { URL.revokeObjectURL(url); }
}
export async function uploadAvatar(blob) {
  const c = await sb();
  const uid = getState().account.uid;
  const path = `${uid}/avatar-${Date.now()}.jpg`;
  const { error } = await c.storage.from('avatars').upload(path, blob, { contentType: 'image/jpeg', upsert: false });
  if (error) throw error;
  const { data } = c.storage.from('avatars').getPublicUrl(path);
  const { error: e2 } = await c.from('profiles').update({ avatar_url: data.publicUrl, updated_at: new Date().toISOString() }).eq('id', uid);
  if (e2) throw e2;
  removeAvatarFiles(c, uid, path).catch(() => {});
  update((s) => { s.account = { ...s.account, avatar: data.publicUrl }; s.profile = { ...s.profile, photo: data.publicUrl }; });
  return data.publicUrl;
}
export async function removeAvatar() {
  const c = await sb();
  const uid = getState().account.uid;
  await c.from('profiles').update({ avatar_url: null }).eq('id', uid);
  update((s) => { s.account = { ...s.account, avatar: null }; });
  await removeAvatarFiles(c, uid).catch(() => {});
}
/** Delete every photo file in my folder except `keep`. */
async function removeAvatarFiles(c, uid, keep = null) {
  const { data } = await c.storage.from('avatars').list(uid, { limit: 100 });
  const paths = (data || []).map((o) => uid + '/' + o.name).filter((p) => p !== keep);
  if (paths.length) await c.storage.from('avatars').remove(paths);
}
/** v1.2.0: delete the account and everything on the server (photos, friends, messages, matches). */
export async function deleteAccount(current) {
  await verifyPassword(current || '');
  const c = await sb();
  const uid = getState().account.uid;
  await removeAvatarFiles(c, uid).catch(() => {});
  await (await import('./cam/samples.js')).deleteSamples().catch(() => {}); // v1.2.1: camera pictures I shared
  const { error } = await c.rpc('delete_my_account');
  if (error) throw error;
  await c.auth.signOut().catch(() => {});
}

// ---------- matches ----------
// v1.2.0: only me and my current friends are listed as participants (the server enforces the same rule)
const toRow = (m, uid, friendIds) => ({ id: m.id, owner: uid, participants: [...new Set(m.players.map((p) => p.id).filter((id) => isUuid(id) && (id === uid || (!m.online && friendIds.has(id)))))] /* online: both players save their own copy */, type: m.type, data: { ...m, synced: undefined }, played_at: new Date(m.date).toISOString() });

const MATCH_TYPES = new Set(['x01', 'cricket', 'atc', 'bobs27', 'checkout', 'c121', 'doubles', 'shanghai']);
const hueOf = (h) => { const n = Number(h); return Number.isFinite(n) ? ((Math.round(n) % 360) + 360) % 360 : 50; };
/** v1.2.0: a match row from the server is untrusted data — keep it only when it has the shape the app needs. */
export function cleanRemoteMatch(d, rowId) {
  if (!d || typeof d !== 'object' || Array.isArray(d)) return null;
  if (!MATCH_TYPES.has(d.type) || !Array.isArray(d.players) || d.players.length < 1 || d.players.length > 16) return null;
  if (!d.players.every((p) => p && typeof p === 'object' && typeof p.id === 'string' && typeof p.name === 'string')) return null;
  if (!Array.isArray(d.stats) || d.stats.length !== d.players.length || !d.stats.every((x) => x && typeof x === 'object')) return null;
  if (!Number.isFinite(d.date)) return null;
  const players = d.players.map((p) => ({ ...p, name: p.name.slice(0, 40), hue: hueOf(p.hue), photo: safePhoto(p.photo) }));
  return { ...d, id: rowId, players, config: d.config && typeof d.config === 'object' ? { ...d.config, players } : { players } };
}
/** Photos may only be inline images or files in this project's avatar bucket (no third-party URLs that could track viewers). */
export function safePhoto(u) {
  if (typeof u !== 'string' || !u) return null;
  if (/^data:image\/(jpeg|png|webp);base64,/.test(u)) return u;
  if (u.startsWith(SUPABASE_URL + '/storage/v1/object/public/avatars/')) return u;
  return null;
}

export async function syncMatches() {
  const c = await sb();
  const uid = getState().account?.uid;
  if (!uid) return;
  // upload: my unsynced matches — one row at a time, so one rejected match never blocks the rest
  const mine = getState().matches.filter((m) => !m.synced && !m.remote && m.players.some((p) => p.id === uid));
  if (mine.length) {
    const friendIds = new Set(getState().friends.map((f) => f.id));
    const done = new Set(); let netErr = null;
    const { error } = await c.from('matches').upsert(mine.map((m) => toRow(m, uid, friendIds)), { onConflict: 'id' });
    if (!error) mine.forEach((m) => done.add(m.id));
    else for (const m of mine) {
      const { error: e1 } = await c.from('matches').upsert(toRow(m, uid, friendIds), { onConflict: 'id' });
      if (!e1) done.add(m.id);
      else if (/fetch|network/i.test(e1.message || '')) { netErr = e1; break; }
      else done.add(m.id); // rejected for good (e.g. too large): keep it on this device only, stop retrying
    }
    if (done.size) update((s) => { s.matches = s.matches.map((m) => (done.has(m.id) ? { ...m, synced: true } : m)); });
    if (netErr) throw netErr;
  }
  // download: matches I took part in on other devices / recorded by friends
  const { data, error } = await c.from('matches').select('id,owner,data').contains('participants', [uid]).order('played_at', { ascending: false }).limit(1000);
  if (error) throw error;
  const have = new Set(getState().matches.map((m) => m.id));
  const fresh = data.filter((r) => !have.has(r.id)).map((r) => { const m = cleanRemoteMatch(r.data, r.id); return m && { ...m, synced: true, remote: r.owner !== uid }; }).filter(Boolean);
  if (fresh.length) update((s) => { s.matches = [...s.matches, ...fresh].sort((a, b) => b.date - a.date); });
  await pushStats();
}
/** Drop broken remote matches already saved on this device (from before v1.2.0). */
export function purgeBadRemote() {
  const bad = getState().matches.filter((m) => m.remote && !cleanRemoteMatch(m, m.id));
  if (bad.length) { const ids = new Set(bad.map((m) => m.id)); update((s) => { s.matches = s.matches.filter((m) => !ids.has(m.id)); }); }
}

/** Publish a small stats summary on my profile so friends can see it. */
async function pushStats() {
  const { aggregateX01 } = await import('./screens/stats.js');
  const st = getState(); const uid = st.account.uid;
  const a = aggregateX01(st.matches, uid);
  // cricket summary (all cricket modes)
  let marks = 0, rounds = 0, cm = 0;
  for (const m of st.matches) { if (m.type !== 'cricket') continue; const i = m.players.findIndex((p) => p.id === uid); if (i < 0) continue; cm++; marks += m.stats?.[i]?.marks || 0; rounds += m.stats?.[i]?.rounds || 0; }
  const stats = { avg: +a.avg.toFixed(2), f9: +a.f9.toFixed(2), coPct: +a.coPct.toFixed(1), matches: a.n, wins: a.wins, multi: a.multi, t180: a.t180, t140: a.t140, t100: a.t100, hiCo: a.hiCo, best: a.best, high: a.high, cricket: cm, mpr: rounds ? +(marks / rounds).toFixed(2) : 0, total: st.matches.filter((m) => m.players.some((p) => p.id === uid)).length };
  const c = await sb();
  await c.from('profiles').update({ stats }).eq('id', uid);
}

export async function deleteRemoteMatch(id) {
  if (!getState().account) return;
  const c = await sb();
  await c.from('matches').delete().eq('id', id);
}

// ---------- friends ----------
export async function loadFriends() {
  const c = await sb();
  const uid = getState().account?.uid;
  if (!uid) return;
  const { data: rows, error } = await c.from('friendships').select('*');
  if (error) throw error;
  const otherIds = [...new Set(rows.map((r) => (r.requester === uid ? r.addressee : r.requester)))];
  let profs = [];
  if (otherIds.length) {
    const { data, error: e2 } = await c.from('profiles').select(PROFILE_COLS).in('id', otherIds);
    if (e2) throw e2;
    profs = data;
  }
  const P = Object.fromEntries(profs.map((p) => [p.id, { id: p.id, name: p.display_name || p.username, username: p.username, photo: safePhoto(p.avatar_url), country: p.country || null, stats: p.stats || {} }]));
  const other = (r) => (r.requester === uid ? r.addressee : r.requester);
  update((s) => {
    s.friends = rows.filter((r) => r.status === 'accepted' && P[other(r)]).map((r) => ({ ...P[other(r)], fid: r.id, since: r.accepted_at || r.created_at }));
    s.friendReqs = rows.filter((r) => r.status === 'pending' && P[other(r)]).map((r) => ({ ...P[other(r)], fid: r.id, incoming: r.addressee === uid, at: r.created_at }));
  });
}
export async function findUser(username) {
  if (!USERNAME_RE.test(username)) return null;
  const c = await sb();
  const { data, error } = await c.from('profiles').select(PROFILE_COLS).ilike('username', username.replace(/_/g, '\\_')).limit(1);
  if (error) throw error;
  return data[0] || null;
}
export async function sendFriendRequest(id) {
  const c = await sb();
  const { error } = await c.from('friendships').insert({ requester: getState().account.uid, addressee: id });
  if (error) throw error;
  await loadFriends();
}
export async function acceptFriend(fid) {
  const c = await sb();
  const { error } = await c.from('friendships').update({ status: 'accepted' }).eq('id', fid);
  if (error) throw error;
  await loadFriends();
}
export async function removeFriend(fid) {
  const c = await sb();
  const { error } = await c.from('friendships').delete().eq('id', fid);
  if (error) throw error;
  await loadFriends();
}

// ---------- messages ----------
/** Conversation list + unread count (friends only). */
export async function loadInbox() {
  const uid = getState().account?.uid;
  if (!uid) return;
  const c = await sb();
  const { data, error } = await c.from('messages').select('id,sender,recipient,body,created_at,read_at').order('created_at', { ascending: false }).limit(500);
  if (error) throw error;
  const convs = new Map();
  let unread = 0;
  for (const m of data) {
    const other = m.sender === uid ? m.recipient : m.sender;
    const isUnread = m.recipient === uid && !m.read_at;
    if (isUnread) unread++;
    if (!convs.has(other)) convs.set(other, { id: other, last: m, unread: 0 });
    if (isUnread) convs.get(other).unread++;
  }
  update((s) => { s.inbox = { convs: [...convs.values()], unread, at: Date.now() }; });
}
export async function loadThread(fid) {
  const uid = getState().account.uid;
  if (!isUuid(uid) || !isUuid(fid)) return [];
  const c = await sb();
  // newest 300, shown oldest-first
  const { data, error } = await c.from('messages').select('id,sender,recipient,body,created_at,read_at')
    .or(`and(sender.eq.${uid},recipient.eq.${fid}),and(sender.eq.${fid},recipient.eq.${uid})`).order('created_at', { ascending: false }).limit(300);
  if (error) throw error;
  return data.reverse();
}
export async function sendMessage(fid, body) {
  const text = (body || '').trim().slice(0, 1000);
  if (!text) return null;
  const c = await sb();
  const { data, error } = await c.from('messages').insert({ sender: getState().account.uid, recipient: fid, body: text }).select().single();
  if (error) throw error;
  loadInbox().catch(() => {});
  return data;
}
export async function markRead(fid) {
  const uid = getState().account?.uid;
  if (!uid) return;
  const c = await sb();
  await c.from('messages').update({ read_at: new Date().toISOString() }).eq('sender', fid).eq('recipient', uid).is('read_at', null);
  loadInbox().catch(() => {});
}

/** Map Supabase / internal errors to i18n keys. */
export function errKey(e) {
  const m = String(e?.message || e || '').toLowerCase();
  if (m.includes('username-format')) return 'auth.err.usernameFormat';
  if (m.includes('username-taken')) return 'auth.err.usernameTaken';
  if (m.includes('wrong-password')) return 'auth.err.wrongPassword';
  if (m.includes('invalid login')) return 'auth.err.invalidLogin';
  if (m.includes('email not confirmed')) return 'auth.err.notConfirmed';
  if (m.includes('already registered') || m.includes('already been registered')) return 'auth.err.emailTaken';
  if (m.includes('password') && (m.includes('at least') || m.includes('characters') || m.includes('weak'))) return 'auth.err.weakPassword';
  if (m.includes('rate limit') || m.includes('security purposes')) return 'auth.err.rateLimit';
  if (m.includes('valid email') || m.includes('invalid email')) return 'auth.err.email';
  if (m.includes('failed to fetch') || m.includes('network')) return 'auth.err.network';
  if (m.includes('duplicate key') && m.includes('friend')) return 'friends.err.exists';
  return 'auth.err.generic';
}

// ---------- nationality (v1.1.2) ----------
/** Save the nationality (ISO code, or null to clear) locally and, when signed in, on the profile others see. */
export async function setCountry(code) {
  update((s) => { s.profile = { ...s.profile, country: code || null }; if (s.account) s.account = { ...s.account, country: code || null }; });
  const acc = getState().account;
  if (!acc) return;
  const c = await sb();
  const { error } = await c.from('profiles').update({ country: code || null, updated_at: new Date().toISOString() }).eq('id', acc.uid);
  if (error) throw error;
}
