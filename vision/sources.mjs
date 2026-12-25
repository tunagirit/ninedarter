// One checksum over everything that vision.wasm is made of.
import { createHash } from 'node:crypto'; import fs from 'node:fs';
const at = (f) => new URL(f, import.meta.url), h = createHash('sha256');
for (const f of ['Cargo.toml', ...fs.readdirSync(at('src')).sort().map((n) => 'src/' + n)]) h.update(f).update(f.endsWith('.bin') ? fs.readFileSync(at(f)) : fs.readFileSync(at(f), 'utf8').replace(/\r/g, ''));
h.update(fs.readFileSync(at('../js/cam/vision.wasm')));
console.log(h.digest('hex'));
