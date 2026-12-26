// The recorded caller: which clips there are, what is said in them, and how they are made (with ElevenLabs).
//   node app/tools/caller.mjs list                      every clip and its words
//   node app/tools/caller.mjs voices                    the voices of the account
//   node app/tools/caller.mjs make <voice id> [options] makes the clips that are missing
//     --lang tr|en   one language (default: both)
//     --only a,b,c   only these clips, e.g. 26,100,180,bust
//     --out <dir>    default: caller/ at the top of the repository
//     --model <id>   default: eleven_v3
//     --again        makes clips that are already there once more
// The key is read from ELEVENLABS_API_KEY. In a Claude cloud session the network adds it, and the variable stays empty.
import { existsSync, mkdirSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const TR1 = ['', 'bir', 'iki', 'üç', 'dört', 'beş', 'altı', 'yedi', 'sekiz', 'dokuz'], TR10 = ['', 'on', 'yirmi', 'otuz', 'kırk', 'elli', 'altmış', 'yetmiş', 'seksen', 'doksan'];
const EN1 = ['', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve', 'thirteen', 'fourteen', 'fifteen', 'sixteen', 'seventeen', 'eighteen', 'nineteen'];
const EN10 = ['', '', 'twenty', 'thirty', 'forty', 'fifty', 'sixty', 'seventy', 'eighty', 'ninety'];
/** 1–199 in words: a digit alone is often read in the wrong language */
export function words(n, lang) {
  if (lang === 'tr') return [n >= 100 && 'yüz', TR10[Math.floor(n / 10) % 10], TR1[n % 10]].filter(Boolean).join(' ');
  const r = n % 100, low = r < 20 ? EN1[r] : [EN10[Math.floor(r / 10)], EN1[r % 10]].filter(Boolean).join('-');
  return n < 100 ? low : 'one hundred' + (low && ' and ' + low);
}
/** Every score three darts can make, 1–180 */
export function scores() {
  const dart = new Set([0, 25, 50]), all = new Set();
  for (let i = 1; i <= 20; i++) for (const m of [1, 2, 3]) dart.add(i * m);
  for (const a of dart) for (const b of dart) for (const c of dart) all.add(a + b + c);
  all.delete(0);
  return [...all].sort((a, b) => a - b);
}
const SAID = {
  tr: { 'no-score': 'Sayı yok.', bust: 'Bast!', 'game-shot': 'Oyun bitti!', match: 'Oyun ve maç!', draw: 'Berabere.', require: 'gerekiyor.' },
  en: { 'no-score': 'No score.', bust: 'Bust!', 'game-shot': 'Game shot!', match: 'Game shot, and the match!', draw: "It's a draw.", require: 'You require' },
};
const LOUD = new Set(['100', '140', '180', 'game-shot', 'match']);
/** [{ id, lang, text, loud }] */
export function clips(lang) {
  const big = (s) => s[0].toLocaleUpperCase(lang) + s.slice(1);
  return [...scores().map((n) => [String(n), big(words(n, lang)) + (LOUD.has(String(n)) ? '!' : '.')]), ...Object.entries(SAID[lang])].map(([id, text]) => ({ id, lang, text, loud: LOUD.has(id) }));
}

const API = process.env.ELEVENLABS_API || 'https://api.elevenlabs.io', wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function ask(path, body) {
  for (let i = 0; ; i++) {
    const r = await fetch(API + path, { method: body ? 'POST' : 'GET', headers: { 'xi-api-key': process.env.ELEVENLABS_API_KEY || 'none', ...(body && { 'content-type': 'application/json' }) }, body: body && JSON.stringify(body) });
    if (r.ok) return r;
    if ((r.status === 429 || r.status >= 500) && i < 4) { await wait(1000 * 2 ** i); continue; }
    throw new Error(`${path.split('?')[0]}: ${r.status} ${(await r.text()).slice(0, 300)}`);
  }
}
async function make(voice, o) {
  const todo = (o.lang ? [o.lang] : ['tr', 'en']).flatMap(clips).filter((c) => (!o.only || o.only.includes(c.id)) && (o.again || !existsSync(join(o.out, c.lang, c.id + '.mp3'))));
  console.log(`${todo.length} clips, ${todo.reduce((n, c) => n + c.text.length + (c.loud ? 10 : 0), 0)} characters`);
  const v3 = /^eleven_v[34]/.test(o.model); // these take a language and [tags]
  await Promise.all([0, 1, 2].map(async () => {
    for (let c; (c = todo.shift());) {
      const body = { text: (v3 && c.loud ? '[excited] ' : '') + c.text, model_id: o.model, voice_settings: { stability: c.loud ? 0 : 0.5 } };
      if (v3) body.language_code = c.lang;
      const file = join(o.out, c.lang, c.id + '.mp3'), sound = Buffer.from(await (await ask(`/v1/text-to-speech/${encodeURIComponent(voice)}?output_format=mp3_44100_64`, body)).arrayBuffer());
      if (sound.length < 1000) throw new Error(`${c.lang}/${c.id}: only ${sound.length} bytes`);
      mkdirSync(join(o.out, c.lang), { recursive: true });
      writeFileSync(file + '.part', sound); renameSync(file + '.part', file); // never half a clip
      console.log(`${c.lang}/${c.id}  ${c.text}  ${sound.length}`);
    }
  }));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [cmd, ...rest] = process.argv.slice(2), opt = (k) => { const i = rest.indexOf('--' + k); return i < 0 ? undefined : rest[i + 1]; };
  if (cmd === 'list') for (const l of ['tr', 'en']) for (const c of clips(l)) console.log(`${l}/${c.id}\t${c.text}`);
  else if (cmd === 'voices') for (const v of (await (await ask('/v1/voices')).json()).voices) console.log([v.voice_id, v.name, v.category, ...Object.values(v.labels || {})].join('  '));
  else if (cmd === 'make' && rest[0] && !rest[0].startsWith('--')) {
    const lang = opt('lang'), only = opt('only')?.split(',');
    if (lang && !SAID[lang]) throw new Error('--lang tr or en');
    const no = only?.filter((id) => !clips('tr').some((c) => c.id === id)); if (no?.length) throw new Error('no such clip: ' + no);
    await make(rest[0], { lang, only, out: opt('out') || fileURLToPath(new URL('../../caller', import.meta.url)), model: opt('model') || 'eleven_v3', again: rest.includes('--again') });
  } else { console.log('list | voices | make <voice id> [--lang tr|en] [--only a,b] [--out dir] [--model id] [--again]'); process.exitCode = 1; }
}
