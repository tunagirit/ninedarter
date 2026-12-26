// Canlı site app/ içindeki Rust kodundan derlenir; derlenmiş dosyalar kaynakla aynı mı — çalıştır: npm test
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
const at = (f) => new URL('../' + f, import.meta.url), read = (f) => fs.readFileSync(at(f), 'utf8').replace(/\r/g, '');
const version = read('app/web/Cargo.toml').match(/^version = "([^"]+)"/m)[1].replace('-', '');

test('site bu kaynaktan derlendi (değilse: bash app/build.sh)', () => {
  assert.equal(execFileSync(process.execPath, [fileURLToPath(at('app/tools/sources.mjs'))], { encoding: 'utf8' }).trim(), read('app/built.txt').trim());
});
test('sürüm numarası her yerde aynı', () => {
  assert.ok(read('sw.js').includes(`'nd-rust-v${version}-`)); assert.ok(read('js/main.js').includes(`VERSION = '${version}'`)); assert.ok(read('app/page/sw.js').includes(`'nd-v${version}'`));
  assert.ok(fs.readFileSync(at('ninedarter_bg.wasm')).includes(version));
});
test('sürüm numarasının her parçası tek haneli (1.2.9 sonrası 1.3.0)', () => { assert.match(version, /^\d\.\d\.\d[a-z]?$/); });
test('internetsiz kullanım listesindeki her dosya var, sayfa ve liste aynı dosyaları ister', () => {
  const sw = read('sw.js'), page = read('index.html'), list = [...sw.match(/const SHELL = \[([^\]]*)\]/)[1].matchAll(/'([^']+)'/g)].map((m) => m[1]);
  for (const f of list) assert.ok(fs.existsSync(at(f === './' ? 'index.html' : f.split('?')[0])), f);
  for (const [, f] of page.matchAll(/((?:ninedarter|ninedarter_bg)\.(?:js|wasm)\?v=\w+)/g)) assert.ok(list.includes('./' + f), f);
  assert.ok(!page.includes('js/main.js'));
});
test('eski sürümün internetsiz kopyası silinir', () => { assert.ok(read('sw.js').includes('keys.filter((k) => k !== VERSION && k !== FLAGS)')); });
