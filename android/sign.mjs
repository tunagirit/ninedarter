// Signs an APK (APK Signature Scheme v2, RSA + SHA-256) with only Node: node android/sign.mjs in.apk out.apk key.pem cert.pem
// The key never leaves the computer where the release is made.
import fs from 'node:fs';
import { createHash, createPrivateKey, X509Certificate, sign } from 'node:crypto';

const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; }, u64 = (n) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(n)); return b; };
const lp = (...b) => { const d = Buffer.concat(b); return Buffer.concat([u32(d.length), d]); };
const sha = (...b) => { const h = createHash('sha256'); for (const x of b) h.update(x); return h.digest(); };

export function signApk(apk, keyPem, certPem) {
  let e = apk.length - 22; while (e >= 0 && apk.readUInt32LE(e) !== 0x06054b50) e--;
  if (e < 0) throw new Error('not a zip');
  const cd = apk.readUInt32LE(e + 16), size = apk.readUInt32LE(e + 12);
  if (cd + size !== e) throw new Error('unexpected zip layout');
  if (apk.subarray(cd - 16, cd).toString('latin1') === 'APK Sig Block 42') throw new Error('already signed');
  const key = createPrivateKey(keyPem), cert = new X509Certificate(certPem);
  if (!cert.checkPrivateKey(key)) throw new Error('key and certificate do not belong together');
  const parts = [apk.subarray(0, cd), apk.subarray(cd, e), apk.subarray(e)], chunks = [];
  for (const p of parts) for (let i = 0; i < p.length; i += 1048576) { const c = p.subarray(i, i + 1048576); chunks.push(sha(Buffer.from([0xa5]), u32(c.length), c)); }
  const digest = sha(Buffer.from([0x5a]), u32(chunks.length), ...chunks), ALG = u32(0x0103);
  const data = Buffer.concat([lp(lp(ALG, lp(digest))), lp(lp(cert.raw)), lp()]);
  const signer = lp(lp(data), lp(lp(ALG, lp(sign('sha256', data, key)))), lp(cert.publicKey.export({ type: 'spki', format: 'der' })));
  const block = lp(signer), pair = Buffer.concat([u64(block.length + 4), u32(0x7109871a), block]), len = u64(pair.length + 24);
  const sig = Buffer.concat([len, pair, len, Buffer.from('APK Sig Block 42', 'latin1')]), end = Buffer.from(parts[2]); end.writeUInt32LE(cd + sig.length, 16);
  return Buffer.concat([parts[0], sig, parts[1], end]);
}
if (process.argv[1]?.endsWith('sign.mjs')) {
  const [, , from, to, key, cert] = process.argv, out = signApk(fs.readFileSync(from), fs.readFileSync(key), fs.readFileSync(cert));
  fs.writeFileSync(to, out); console.log(to, out.length, 'bytes sha256', sha(out).toString('hex'));
}
