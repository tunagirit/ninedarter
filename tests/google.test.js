import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
const read = (f) => fs.readFileSync(new URL('../' + f, import.meta.url), 'utf8');

test('tarayıcıdan dönüş adresi her yerde aynı', () => {
  const scheme = 'com.renstek.ninedarter';
  assert.ok(read('app/web/src/native.rs').includes('"https://tunagirit.github.io/ninedarter/back.html"'));
  assert.ok(read('back.html').includes(`'${scheme}://signin'`));
  assert.ok(read('android/AndroidManifest.xml').includes(`android:scheme="${scheme}" android:host="signin"`));
  assert.ok(read('android/src/com/renstek/ninedarter/MainActivity.java').includes(`"${scheme}".equals(u.getScheme())`));
});
