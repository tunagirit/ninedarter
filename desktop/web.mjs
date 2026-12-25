// Collects the page for the desktop app: node desktop/web.mjs out/
import fs from 'node:fs';
const out = process.argv[2];
fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out, { recursive: true });
for (const f of ['index.html', 'manifest.webmanifest', 'css', 'fonts', 'js', 'icons', 'vendor']) fs.cpSync(f, `${out}/${f}`, { recursive: true });
console.log('page ready');
