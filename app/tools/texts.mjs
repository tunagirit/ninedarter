// js/i18n.js -> core/src/texts.rs, so both versions say the same. Run after changing the texts: node tools/texts.mjs
import fs from 'node:fs';
const src = fs.readFileSync(new URL('../../js/i18n.js', import.meta.url), 'utf8');
const { tr, en } = new Function(src.replace(/^import .*$/m, '').replace(/const DICTS[\s\S]*$/, 'return { tr, en };'))();
const q = (s) => (s === undefined ? 'None' : `Some(${JSON.stringify(s).replace(/\\u([0-9a-f]{4})/g, '\\u{$1}').replace(/\\([bf])/g, (_, c) => (c === 'b' ? '\\x08' : '\\x0c'))})`);
const cmp = (a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b));
const keys = [...new Set([...Object.keys(tr), ...Object.keys(en)])].sort(cmp);
fs.writeFileSync(new URL('../core/src/texts.rs', import.meta.url), `//! Made by tools/texts.mjs from js/i18n.js: do not edit. (key, Turkish, English), sorted by key\npub static TEXTS: &[(&str, Option<&str>, Option<&str>)] = &[\n${keys.map((k) => `    (${JSON.stringify(k)}, ${q(tr[k])}, ${q(en[k])}),`).join('\n')}\n];\n`);
console.log(keys.length, 'texts');
