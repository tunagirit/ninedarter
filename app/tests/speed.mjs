// How long one match takes to work out, as after every visit: JavaScript and Rust (wasm), both in node.
// First: cargo build --release --target wasm32-unknown-unknown -p nd-core --example speed
import fs from 'node:fs';
const X = await import('../../js/engines/x01.js'), C = await import('../../js/engines/cricket.js');
const m = await WebAssembly.compile(fs.readFileSync(new URL('../target/wasm32-unknown-unknown/release/examples/speed.wasm', import.meta.url)));
const { exports: w } = await WebAssembly.instantiate(m, Object.fromEntries(WebAssembly.Module.imports(m).map((i) => [i.module, {}])));
const players = [{ id: 'a', name: 'A' }, { id: 'b', name: 'B' }];
const T = [{ n: 20, m: 1 }, { n: 5, m: 1 }, { n: 1, m: 1 }];
const games = {
  'x01, 60 visits': [X, { type: 'x01', config: { players, start: 501, in: 'straight', out: 'double', legsToWin: 9, first: 0 }, actions: Array.from({ length: 60 }, () => ({ darts: T })) }],
  'cricket, 60 visits': [C, { type: 'cricket', config: { players, mode: 'cricket', scoring: 'none', legsToWin: 1, first: 0 }, actions: Array.from({ length: 60 }, () => ({ darts: T })) }],
};
const N = 4000, median = (f) => Array.from({ length: 9 }, () => { const t = performance.now(); f(); return ((performance.now() - t) / N) * 1000; }).sort((a, b) => a - b)[4];
for (const [name, [E, g]] of Object.entries(games)) {
  const b = new TextEncoder().encode(JSON.stringify(g)), p = w.space(b.length); new Uint8Array(w.memory.buffer, p, b.length).set(b);
  if (w.run(p, b.length, 1) !== 1) throw new Error('no answer');
  const js = median(() => { for (let i = 0; i < N; i++) E.compute(g.config, g.actions); }), rust = median(() => w.run(p, b.length, N));
  console.log(`${name}: JavaScript ${js.toFixed(1)} µs, Rust ${rust.toFixed(1)} µs`);
}
