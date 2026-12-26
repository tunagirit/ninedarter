// The recorded caller: which clips there are, what is said in them, and how they are made (with ElevenLabs).
//   node app/tools/caller.mjs list                      every clip and its words
//   node app/tools/caller.mjs voices                    the voices of the account
//   node app/tools/caller.mjs make <voice id> [options] makes the clips that are missing
//     --lang tr|en   one language (default: both)
//     --only a,b,c   only these clips, e.g. 26,100,180,match
//     --out <dir>    default: app/target/caller
//     --seed <n>     another number gives another reading of the same words
//     --model <id>   default: eleven_v3
//     --again        makes clips that are already there once more
// These are raw takes, and each one is a little different: make a few, keep the best of each, then
//   python3 app/tools/caller_finish.py app/target/caller/en caller/en    cuts, sets the loudness and adds the hall
// Both were made like this with designed voices; the English 180 is a recording of our own, turned into that voice (speech-to-speech).
// After a change of the clips: a new number for CLIPS in app/web/src/voice.rs, or browsers keep the old ones.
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
const NTH = 'first second third fourth fifth sixth seventh eighth ninth tenth eleventh twelfth thirteenth fourteenth fifteenth sixteenth seventeenth eighteenth nineteenth twentieth twenty-first twenty-second twenty-third twenty-fourth'.split(' ');
const won = (what, n) => Object.fromEntries(NTH.slice(0, n).map((w, i) => [`${what}-${i + 1}`, `game shot and the ${w} ${what}!`]));
const NTH_TR = ['', 'birinci', 'ikinci', 'üçüncü', 'dördüncü', 'beşinci', 'altıncı', 'yedinci', 'sekizinci', 'dokuzuncu'];
const nthTr = (n) => (n === 1 ? 'ilk' : { 10: 'onuncu', 20: 'yirminci' }[n] || [TR10[Math.floor(n / 10)], NTH_TR[n % 10]].filter(Boolean).join(' '));
const wonTr = (what, n) => Object.fromEntries(Array.from({ length: n }, (_, i) => [`${what}-${i + 1}`, `${nthTr(i + 1)} ${what} bitti!`]));
/** What is left, when three darts can finish it: Turkish says it in one breath, English is "you require" and the score */
const left = () => Object.fromEntries(scores().filter((n) => n <= 170).map((n) => [`left-${n}`, `${words(n, 'tr')} kaldı.`]));
const SAID = {
  tr: { 'no-score': 'sayı yok.', 'game-shot': 'oyun bitti!', match: 'oyun ve maaaç!', ...wonTr('leg', 24), ...wonTr('set', 13), draw: 'berabere.', ...left(), 140: 'yüz kııırk!', 180: 'yüz sekseeeen!' },
  en: { 'no-score': 'no score.', 'game-shot': 'game shot!', match: 'game shot and the match!', ...won('leg', 24), ...won('set', 13), draw: "it's a draw.", require: 'you require', 140: 'one hundred and fooorty!' },
};
const loud = (id) => +id >= 100 || /^(game-shot|match|leg-.*|set-.*)$/.test(id); // small scores dry, from 100 on with excitement
/** [{ id, lang, text, loud }] */
export function clips(lang) {
  const all = { ...Object.fromEntries(scores().map((n) => [n, words(n, lang) + (loud(n) ? '!' : '.')])), ...SAID[lang] };
  return Object.entries(all).map(([id, text]) => ({ id, lang, text, loud: loud(id) }));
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
      const body = { text: (v3 && c.loud ? '[excited] ' : '') + c.text, model_id: o.model, voice_settings: { stability: 0.5, speed: c.loud ? 1.15 : 1.05 }, seed: o.seed };
      if (v3) body.language_code = c.lang;
      const file = join(o.out, c.lang, c.id + '.mp3'), sound = Buffer.from(await (await ask(`/v1/text-to-speech/${encodeURIComponent(voice)}?output_format=mp3_44100_128`, body)).arrayBuffer());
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
    const no = only?.filter((id) => !clips(lang || 'tr').some((c) => c.id === id)); if (no?.length) throw new Error('no such clip: ' + no);
    await make(rest[0], { lang, only, out: opt('out') || fileURLToPath(new URL('../target/caller', import.meta.url)), seed: +(opt('seed') || 1), model: opt('model') || 'eleven_v3', again: rest.includes('--again') });
  } else { console.log('list | voices | make <voice id> [--lang tr|en] [--only a,b] [--out dir] [--model id] [--seed n] [--again]'); process.exitCode = 1; }
}
