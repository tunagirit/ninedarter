// Collects the page for the desktop and Android apps: node desktop/web.mjs out/   (js/config.js is for the tests of the apps)
import fs from 'node:fs';
const out = process.argv[2];
fs.rmSync(out, { recursive: true, force: true }); fs.mkdirSync(out, { recursive: true });
for (const f of ['index.html', 'ninedarter.js', 'ninedarter_bg.wasm', 'manifest.webmanifest', 'css', 'fonts', 'icons', 'caller', 'vendor/supabase.js', 'js/config.js']) fs.cpSync(f, `${out}/${f}`, { recursive: true });
console.log('page ready');
