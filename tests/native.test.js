import test from 'node:test';
import assert from 'node:assert/strict';
import { newer, findUpdate } from '../js/native.js';

test('sürüm karşılaştırma', () => {
  for (const [a, b] of [['1.2.9', '1.2.8'], ['v1.2.10', '1.2.9'], ['1.2.5a', '1.2.5'], ['1.2.6', '1.2.5a'], ['2.0.0', '1.9.9'], ['0.25.0', '1.3.4'], ['v0.1.0', '1.3.3a'], ['0.1.10', '0.1.9'], ['0.10.0', '0.9.9']]) { assert.ok(newer(a, b)); assert.ok(!newer(b, a)); }
  assert.ok(!newer('1.2.8', '1.2.8')); assert.ok(!newer('nightly', '1.2.8'));
});
test('güncelleme yalnız özeti bilinen yeni APK için bulunur', async () => {
  const get = (tag, assets) => async () => ({ ok: true, json: async () => ({ tag_name: tag, assets }) }), sha = 'ab'.repeat(32);
  const f = { name: 'ninedarter.apk', size: 5, digest: 'sha256:' + sha, browser_download_url: 'u' };
  assert.deepEqual(await findUpdate('1.2.8', get('v1.2.9', [f])), { version: '1.2.9', url: 'u', sha, size: 5 });
  assert.equal(await findUpdate('1.2.9', get('v1.2.9', [f])), null);
  assert.equal(await findUpdate('1.2.8', get('v1.2.9', [])), null);
  assert.equal(await findUpdate('1.2.8', get('v1.2.9', [{ ...f, digest: null }])), null);
  await assert.rejects(findUpdate('1.2.8', async () => ({ ok: false, status: 403 })));
});
