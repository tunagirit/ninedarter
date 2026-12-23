// v1.2.3 another device as the camera — the reliable line between two devices. Pure logic (no network, no DOM), so it runs in the node tests.
// Realtime messages can get lost. Every message is therefore numbered and sent again until the other side confirms it:
// a dart is never lost and never counted twice, even when the connection drops for a moment or one side reloads.
import { segmentAt } from '../darts.js';
import { judge } from './vision.js';

const RESEND = 1200, BEAT = 4000, LOST = 11000, MAX = 170000; // ms, ms, ms, characters per packet

export class Pipe {
  /** role 's' (screen) | 'c' (camera); send(packet); onMessage(msg); onBeat(state); onPeer() the other side (re)started; beat() => my state */
  constructor({ role, send, onMessage, onBeat = () => {}, onPeer = () => {}, beat = () => null, now = Date.now, id = Math.random().toString(36).slice(2, 12) }) {
    Object.assign(this, { role, out: send, onMessage, onBeat, onPeer, beat, now, id });
    this.n = 0; this.q = []; this.peer = null; this.last = 0; this.seen = 0; this.sent = -1e9;
  }
  get lost() { return !this.peer || this.now() - this.seen > LOST; }
  push(msg) { this.q.push([++this.n, msg]); this.flush(); }
  flush() {
    const q = []; let size = 0;
    for (const it of this.q) { size += JSON.stringify(it[1]).length; if (q.length && size > MAX) break; q.push(it); }
    this.sent = this.now();
    this.out({ r: this.role, e: this.id, a: [this.peer, this.last], q, b: this.beat() });
  }
  receive(p) {
    if (!p || typeof p !== 'object' || p.r === this.role || typeof p.e !== 'string' || !Array.isArray(p.q) || !Array.isArray(p.a)) return;
    this.seen = this.now();
    const fresh = p.e !== this.peer;
    if (fresh) { this.peer = p.e; this.last = 0; }
    if (p.a[0] === this.id && Number.isFinite(p.a[1])) this.q = this.q.filter(([n]) => n > p.a[1]);
    if (fresh) this.onPeer();
    this.onBeat(p.b);
    for (const it of p.q) {
      if (!Array.isArray(it) || !Number.isInteger(it[0]) || it[0] <= this.last) continue;
      this.last = it[0];
      try { this.onMessage(it[1] || {}); } catch (e) { console.warn('camera link', e); }
    }
    if (p.q.length || fresh) this.flush(); // confirm
  }
  /** Call about twice a second. */
  tick() { const d = this.now() - this.sent; if (d > BEAT || (this.q.length && d > RESEND)) this.flush(); }
}

// ---------- what goes over the line ----------
const num = (v, a, b) => (typeof v === 'number' && v >= a && v <= b ? v : null);
const r2 = (v) => Math.round(v * 100) / 100;
export const packDart = (d) => ({ x: r2(d.x), y: r2(d.y), k: r2(d.k || 0), dx: r2(d.dir?.x || 0), dy: r2(d.dir?.y || 0), g: !!d.guess, s: !!d.sure, i: d.id || 0 });
/** The other device is not trusted: the bed is worked out again from the point, anything odd is dropped. */
export function unpackDart(p) {
  const x = num(p?.x, -400, 400), y = num(p?.y, -400, 400); if (x == null || y == null) return null;
  return { x, y, k: num(p.k, 0, 20) ?? 0, dir: { x: num(p.dx, -1.01, 1.01) ?? 0, y: num(p.dy, -1.01, 1.01) ?? 0 }, guess: !!p.g, sure: !!p.s, id: num(p.i, 0, 1e9) ?? 0, seg: segmentAt(x, y), alts: judge(x, y).alts };
}
const STATUS = new Set(['setup', 'init', 'throw', 'takeout', 'moved', 'error', 'away']), ERR = new Set(['cam.errDenied', 'cam.errNone', 'cam.errBusy', 'cam.errOther', 'cam.errNoApi']);
export function cleanState(b) {
  if (!b || !STATUS.has(b.st)) return null;
  return { status: b.st, error: ERR.has(b.er) ? b.er : null, moving: !!b.mv, dartsOnBoard: num(b.d, 0, 9) ?? 0 };
}
export const cleanPic = (s) => (typeof s === 'string' && s.length < MAX && /^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/.test(s) ? s : null);
