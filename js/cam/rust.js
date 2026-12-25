// v1.2.10 camera scoring — the heavy maths on pictures, written in Rust (folder vision/) and compiled to vision.wasm.
// Both sides share a few fixed places ("slots") in the memory of the module: pictures go in, results come out.
import { judge } from './vision.js';

/** The straightened picture is SIZE x SIZE pixels, 1 px = 1 mm. */
export const SIZE = 520;
const N = SIZE * SIZE, IMG = 0, MX = 1, MY = 2, CUR = 3, RGB = 4, LO = 5, HI = 6, OUT = 7, RAW = 8, KIND = 9, TAKEN = 10, LUT = 11, NUM = 12, LIST = 13;
let E = null, loading = null, map = null, ref = null; // map, ref: what lies in MX, MY and in RGB, LO, HI right now

/** Must be done once before a picture is looked at; opening the camera waits for it. bytes: for the tests. */
export function ready(bytes) {
  return loading ||= (async () => {
    if (!bytes) { const r = await fetch(new URL('./vision.wasm', import.meta.url)); if (!r.ok) throw new Error('vision.wasm ' + r.status); bytes = await r.arrayBuffer(); }
    E = (await WebAssembly.instantiate(bytes)).instance.exports;
  })().catch((e) => { loading = null; throw e; });
}
/** A slot as a typed array. Always asked for again: the memory moves when it grows. */
const at = (i, n, C = Uint8ClampedArray, len = 0) => { const p = E.slot(i, len); return new C(E.memory.buffer, p, n); };
const num = (n) => at(NUM, n, Float64Array);
const image = (img) => at(IMG, img.data.length, Uint8ClampedArray, img.data.length).set(img.data);
const corners = (pts) => num(8).set(pts.flatMap((p) => [p.x, p.y]));
const result = () => { const q = num(9); return { pts: [0, 1, 2, 3].map((i) => ({ x: q[i * 2], y: q[i * 2 + 1] })), score: q[8] }; };
function reference(r) { if (ref === r) return; at(RGB, N * 3).set(r.rgb); at(LO, N * 3).set(r.lo); at(HI, N * 3).set(r.hi); ref = r; }

/**
 * Find the dartboard in a frame. Returns { pts: 4 image points, score } or null.
 * The colour pattern repeats every 36°, so the 20 is taken as the bed closest to the top of the picture.
 */
export function findBoard(img) { image(img); return E.find_board(img.width, img.height) ? result() : null; }
/** Snap roughly placed corners (image pixels) onto the board. */
export function snapCorners(img, pts, steps = [1.5, 0.7, 0.3, 0.12]) { image(img); corners(pts); num(8 + steps.length).set(steps, 8); E.snap_corners(img.width, img.height, steps.length); return result(); }
export function scoreCorners(img, pts) { image(img); corners(pts); return E.score_corners(img.width, img.height); }

/** Lookup table canonical pixel -> camera pixel. bend: what four corners cannot describe (findBend). */
export function buildMap(H, bend = null) {
  const q = num(29); q.set(H); if (bend) q.set(bend, 9);
  E.build_map(bend ? 1 : 0); const [x, y, x1, y1] = num(4);
  return map = { mx: at(MX, N, Float32Array).slice(), my: at(MY, N, Float32Array).slice(), box: { x: Math.floor(x), y: Math.floor(y), x1: Math.ceil(x1) + 1, y1: Math.ceil(y1) + 1 } };
}
/** Straighten a frame (RGBA; `ox, oy` = where its top-left sits in the full frame) into an RGB canonical picture. */
export function warp(img, m, ox = 0, oy = 0) {
  image(img); if (map !== m) { at(MX, N, Float32Array).set(m.mx); at(MY, N, Float32Array).set(m.my); map = m; }
  E.warp(img.width, img.height, ox, oy); return at(CUR, N * 3).slice();
}
/** The lens bends the picture a little: the smooth correction (20 numbers), or null when it is not clearly better than none. */
export function findBend(rgb) { at(CUR, N * 3).set(rgb); return E.find_bend() ? [...num(20)] : null; }

/** A reference picture with the darkest/brightest value around each pixel, so a 1 px shake does not count as a change. */
export function makeRef(rgb) { at(CUR, N * 3).set(rgb); E.make_ref(); return ref = { rgb: at(RGB, N * 3).slice(), lo: at(LO, N * 3).slice(), hi: at(HI, N * 3).slice() }; }
/**
 * How the stored picture would look now, for each of the 256 tones of red, green and blue: phones keep changing exposure,
 * white balance and contrast. Darts and shadows are too small to matter.
 */
export function tones(r, cur) { reference(r); at(CUR, N * 3).set(cur); E.tones(); const l = at(LUT, 768, Float32Array); return [0, 1, 2].map((k) => l.slice(k * 256, k * 256 + 256)); }
/**
 * Per pixel amount of change (0..255); shadows are toned down. `.raw` = the untouched change,
 * `.kind` = what the change can be: 1 only a dart, 2 dart or shadow, 3 only a shadow.
 */
export function difference(r, cur) {
  reference(r); at(CUR, N * 3).set(cur); E.difference();
  return Object.assign(at(OUT, N).slice(), { raw: at(RAW, N).slice(), kind: at(KIND, N, Uint8Array).slice(), bed: r.rgb });
}

/**
 * Find newly arrived darts in a difference picture. pose: from cameraPose. h0: learned correction of the tip (mm).
 * state.lights remembers the direction of the shadows from dart to dart.
 */
export function findDarts(diff, { T = 26, pose = null, h0 = 0, taken = null, state = {} } = {}) {
  at(RAW, N).set(diff.raw); at(KIND, N, Uint8Array).set(diff.kind); if (taken) at(TAKEN, N, Uint8Array).set(taken);
  if (ref?.rgb !== diff.bed) { at(RGB, N * 3).set(diff.bed); ref = null; }
  const p = pose || { x: 0, y: -1, h: 4000 }, l = state.lights || [];
  num(7 + l.length * 2).set([p.x, p.y, p.h, h0, T, state.size || 1, l.length, ...l.flat()]);
  const n = E.find_darts(taken ? 1 : 0), q = num(n * 18).slice(); let from = 0;
  const pixels = (k) => { const a = at(LIST, from + k, Uint32Array).slice(from); from += k; return Array.from(a); };
  return Array.from({ length: n }, (_, i) => {
    const [x, y, k, dx, dy, len, strong, support, body, lit, lx, ly, size, sure, hid, clear, npx, ncover] = q.subarray(i * 18), hidden = !!hid, j = judge(x, y, hidden);
    return { x, y, k, dir: { x: dx, y: dy }, len, n: strong, px: pixels(npx), cover: pixels(ncover), support, body, light: lit ? [lx, ly] : null, size, p: sure, hidden, ...j, sure: j.sure && !!clear && support > 24 && (sure > 0.85 || (sure > 0.5 && j.margin > 8)) };
  });
}
