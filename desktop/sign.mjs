// Signs the desktop files for the app's own updater (minisign format), with only Node. The key never leaves the computer where the release is made.
//   node desktop/sign.mjs key KEYFILE                     makes a key, prints the public key for tauri.conf.json
//   node desktop/sign.mjs manifest KEYFILE VERSION URL DIR  writes DIR/latest.json with the signature of every file in DIR
import fs from 'node:fs';
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign } from 'node:crypto';
const FILES = { 'windows-x86_64': 'ninedarter-windows-setup.exe', 'darwin-x86_64': 'ninedarter-mac.app.tar.gz', 'darwin-aarch64': 'ninedarter-mac.app.tar.gz', 'linux-x86_64-appimage': 'ninedarter-linux.AppImage', 'linux-x86_64-deb': 'ninedarter-linux.deb' };
const raw = (key) => createPublicKey(key).export({ type: 'spki', format: 'der' }).subarray(-32), id = (key) => createHash('sha256').update(raw(key)).digest().subarray(0, 8);
const b64 = (...b) => Buffer.concat(b.map((x) => Buffer.from(x))).toString('base64');
export const publicKey = (key) => b64(`untrusted comment: minisign public key\n${b64('Ed', id(key), raw(key))}\n`);
export function signature(data, key, comment) {
  const s = sign(null, createHash('blake2b512').update(data).digest(), key);
  return b64(`untrusted comment: signature of ninedarter\n${b64('ED', id(key), s)}\ntrusted comment: ${comment}\n${b64(sign(null, Buffer.concat([s, Buffer.from(comment)]), key))}\n`);
}
const [, , what, file, shown, url, dir] = process.argv;
const version = shown?.replace(/[a-z]$/, (c) => '+' + (c.charCodeAt(0) - 96)); // 1.3.3a is 1.3.3+1 for the updater, see build.sh
if (what === 'key') {
  const { privateKey } = generateKeyPairSync('ed25519'); fs.writeFileSync(file, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx', mode: 0o600 });
  console.log(publicKey(privateKey));
} else if (what === 'manifest') {
  const key = createPrivateKey(fs.readFileSync(file)), platforms = {}, now = Math.floor(Date.now() / 1000);
  for (const [p, f] of Object.entries(FILES)) if (fs.existsSync(`${dir}/${f}`)) platforms[p] = { url: url + f, signature: signature(fs.readFileSync(`${dir}/${f}`), key, `timestamp:${now}\tfile:${f}\tversion:${version}`) };
  fs.writeFileSync(`${dir}/latest.json`, JSON.stringify({ version, pub_date: new Date(now * 1000).toISOString(), platforms }, null, 1)); console.log(Object.keys(platforms).join(' '));
}
