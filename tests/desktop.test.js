import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { createHash, createPublicKey, generateKeyPairSync, verify } from 'node:crypto';
import { deskFile } from '../js/native.js';
import { publicKey, signature } from '../desktop/sign.mjs';

test('bilgisayara uygun dosya önerilir, telefona önerilmez', () => {
  const f = (ua, touch = 0) => deskFile(ua, touch)?.split('/').pop() ?? null;
  assert.equal(f('Mozilla/5.0 (Windows NT 10.0; Win64; x64)', 10), 'ninedarter-windows-setup.exe');
  assert.equal(f('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)'), 'ninedarter-mac.dmg');
  assert.equal(f('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', 5), null);
  assert.equal(f('Mozilla/5.0 (X11; Linux x86_64)'), 'ninedarter-linux.AppImage');
  assert.equal(f('Mozilla/5.0 (Linux; Android 15; Pixel)', 5), null);
  assert.equal(f('Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)', 5), null);
});
test('masaüstü imzası minisign biçiminde ve doğrulanıyor', () => {
  const { privateKey } = generateKeyPairSync('ed25519'), data = Buffer.from('dosya');
  const lines = (s) => Buffer.from(s, 'base64').toString().split('\n'), pub = Buffer.from(lines(publicKey(privateKey))[1], 'base64');
  const [, a, c, g] = lines(signature(data, privateKey, 'version:1.2.9')), s = Buffer.from(a, 'base64'), key = createPublicKey(privateKey);
  assert.equal(s.length, 74); assert.equal(pub.length, 42); assert.deepEqual(s.subarray(2, 10), pub.subarray(2, 10));
  assert.ok(verify(null, createHash('blake2b512').update(data).digest(), key, s.subarray(10)));
  assert.ok(verify(null, Buffer.concat([s.subarray(10), Buffer.from(c.slice('trusted comment: '.length))]), key, Buffer.from(g, 'base64')));
});
test('uygulama güncellemeyi yalnız bu projenin sürümlerinden alır', () => {
  const u = JSON.parse(fs.readFileSync(new URL('../desktop/tauri.conf.json', import.meta.url))).plugins.updater;
  assert.deepEqual(u.endpoints, ['https://github.com/tunagirit/ninedarter/releases/latest/download/latest.json']);
  assert.equal(u.requireSignedVersion, true); assert.ok(!u.dangerousInsecureTransportProtocol);
});
