// Signs an APK (JAR signature for Android 5 and 6, APK Signature Scheme v2 for the others; RSA + SHA-256) with only Node: node android/sign.mjs in.apk out.apk key.pem cert.pem
// The key never leaves the computer where the release is made.
import fs from 'node:fs';
import { crc32, inflateRawSync } from 'node:zlib';
import { createHash, createPrivateKey, X509Certificate, sign } from 'node:crypto';

const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32LE(n); return b; }, u64 = (n) => { const b = Buffer.alloc(8); b.writeBigUInt64LE(BigInt(n)); return b; };
const lp = (...b) => { const d = Buffer.concat(b); return Buffer.concat([u32(d.length), d]); };
const sha = (...b) => { const h = createHash('sha256'); for (const x of b) h.update(x); return h.digest(); };

// ---------- JAR signature: META-INF/MANIFEST.MF (hash of every file), CERT.SF (hash of the manifest), CERT.RSA (PKCS #7 over CERT.SF) ----------
const der = (tag, ...b) => { const d = Buffer.concat(b), n = d.length, l = n < 128 ? [n] : n < 256 ? [0x81, n] : [0x82, n >> 8, n & 255]; if (n > 65535) throw new Error('too long'); return Buffer.concat([Buffer.from([tag, ...l]), d]); };
const oid = (h) => der(6, Buffer.from(h, 'hex')), NULL = Buffer.from([5, 0]), SHA256 = der(0x30, oid('608648016503040201'), NULL), RSA = der(0x30, oid('2a864886f70d010101'), NULL);
const tlv = (b, at) => { let n = b[at + 1], h = 2; if (n & 0x80) { h += n & 127; n = b.subarray(at + 2, at + h).reduce((a, x) => a * 256 + x, 0); } return { from: at, in: at + h, to: at + h + n, tag: b[at] }; };
function pkcs7(data, key, raw) {
  const all = []; let at = tlv(raw, tlv(raw, 0).in).in; // serial number and issuer from the certificate
  for (let i = 0; i < 5; i++) { const t = tlv(raw, at); all.push(t); at = t.to; }
  if (all[0].tag === 0xa0) all.shift();
  const part = (t) => raw.subarray(t.from, t.to), one = der(2, Buffer.from([1]));
  const signer = der(0x30, one, der(0x30, part(all[2]), part(all[0])), SHA256, RSA, der(4, sign('sha256', data, key)));
  return der(0x30, oid('2a864886f70d010702'), der(0xa0, der(0x30, one, der(0x31, SHA256), der(0x30, oid('2a864886f70d010701')), der(0xa0, raw), der(0x31, signer))));
}
const line = (k, v) => { let t = Buffer.from(`${k}: ${v}`), out = []; while (t.length > 70) { out.push(t.subarray(0, 70)); t = Buffer.concat([Buffer.from(' '), t.subarray(70)]); } return Buffer.concat([...out.flatMap((x) => [x, Buffer.from('\r\n')]), t, Buffer.from('\r\n')]); };
function jarSign(apk, key, raw) {
  let e = apk.length - 22; while (e >= 0 && apk.readUInt32LE(e) !== 0x06054b50) e--;
  if (e < 0) throw new Error('not a zip');
  const cd = apk.readUInt32LE(e + 16), count = apk.readUInt16LE(e + 10), end = Buffer.from('\r\n'), files = [];
  for (let i = 0, p = cd; i < count; i++) {
    if (apk.readUInt32LE(p) !== 0x02014b50) throw new Error('unexpected zip directory');
    const how = apk.readUInt16LE(p + 10), size = apk.readUInt32LE(p + 20), n = apk.readUInt16LE(p + 28), name = apk.toString('utf8', p + 46, p + 46 + n), at = apk.readUInt32LE(p + 42);
    if (/^META-INF\/([^/]+\.(SF|RSA|DSA|EC)|MANIFEST\.MF)$/i.test(name)) throw new Error('already signed');
    const from = at + 30 + apk.readUInt16LE(at + 26) + apk.readUInt16LE(at + 28), data = apk.subarray(from, from + size);
    if (how !== 0 && how !== 8) throw new Error('unknown compression');
    if (!name.endsWith('/')) files.push(Buffer.concat([line('Name', name), line('SHA-256-Digest', sha(how ? inflateRawSync(data) : data).toString('base64')), end]));
    p += 46 + n + apk.readUInt16LE(p + 30) + apk.readUInt16LE(p + 32);
  }
  const head = Buffer.concat([line('Manifest-Version', '1.0'), end]), manifest = Buffer.concat([head, ...files]);
  // X-Android-APK-Signed: newer Androids refuse the file when somebody took the v2 signature out
  const sf = Buffer.concat([line('Signature-Version', '1.0'), line('X-Android-APK-Signed', '2'), line('SHA-256-Digest-Manifest', sha(manifest).toString('base64')), end,
    ...files.map((x) => { const t = x.toString('utf8').replace(/\r\n /g, ''); return Buffer.concat([line('Name', /^Name: (.*)\r\n/.exec(t)[1]), line('SHA-256-Digest', sha(x).toString('base64')), end]); })]);
  const local = [], dir = []; let at = cd;
  for (const [name, data] of [['META-INF/MANIFEST.MF', manifest], ['META-INF/CERT.SF', sf], ['META-INF/CERT.RSA', pkcs7(sf, key, raw)]]) {
    const h = Buffer.alloc(26); h.writeUInt16LE(20, 0); h.writeUInt16LE(0x21, 8); h.writeUInt32LE(crc32(data), 10); h.writeUInt32LE(data.length, 14); h.writeUInt32LE(data.length, 18); h.writeUInt16LE(name.length, 22);
    local.push(u32(0x04034b50), h, Buffer.from(name), data);
    dir.push(u32(0x02014b50), Buffer.from([20, 0]), h, Buffer.alloc(10), u32(at), Buffer.from(name)); at += 30 + name.length + data.length;
  }
  const dirs = Buffer.concat([apk.subarray(cd, e), ...dir]), tail = Buffer.from(apk.subarray(e));
  tail.writeUInt16LE(count + 3, 8); tail.writeUInt16LE(count + 3, 10); tail.writeUInt32LE(dirs.length, 12); tail.writeUInt32LE(at, 16);
  return Buffer.concat([apk.subarray(0, cd), ...local, dirs, tail]);
}

export function signApk(apk, keyPem, certPem) {
  const key = createPrivateKey(keyPem), cert = new X509Certificate(certPem);
  if (!cert.checkPrivateKey(key)) throw new Error('key and certificate do not belong together');
  if (apk.includes('APK Sig Block 42')) throw new Error('already signed');
  apk = jarSign(apk, key, cert.raw);
  let e = apk.length - 22; while (e >= 0 && apk.readUInt32LE(e) !== 0x06054b50) e--;
  const cd = apk.readUInt32LE(e + 16), size = apk.readUInt32LE(e + 12);
  if (cd + size !== e) throw new Error('unexpected zip layout');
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
