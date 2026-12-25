// What the browser comparison looks at
import { data, running, random, configs, x01, cricket, ME, OFF, BOT, FRIEND, NOW } from './fixture.mjs';
const [ada, can, ece] = OFF;
const full = (more = {}) => (l) => data({ ...l, ...more }), empty = (l) => data({ ...l, empty: true }), acc = full({ account: true });
const click = (page, s) => page.locator(s).first().click();
const nth = (page, s, i) => page.locator(s).nth(i).click();

/** Press random buttons. Both versions get the same numbers, so they press the same ones as long as they show the same. */
function walk(seed, steps) {
  return async (p, see) => {
    const rnd = random(seed); await see('start');
    for (let i = 0; i < steps; i++) {
      const r = rnd(), what = await p.evaluate(([r, i]) => {
        window.__seed(i);
        const top = [...document.querySelectorAll('.dialog')].at(-1) || document.querySelector('#app');
        const l = [...top.querySelectorAll('button:not(:disabled), a[href^="#"], input[type=range], input.textfield')].filter((e) => e.getClientRects().length && !e.closest('[aria-hidden=true]'));
        const e = l[Math.floor(r * l.length)]; if (!e) return 'nothing';
        if (e.tagName === 'INPUT') { const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set; set.call(e, e.type === 'range' ? '120' : '61'); e.dispatchEvent(new InputEvent('input', { bubbles: true })); } else e.click();
        return (e.getAttribute('aria-label') || e.textContent || e.tagName).trim().slice(0, 24);
      }, [r, i]);
      await p.waitForTimeout(p.waits || 60); await see(`${i + 1} ${what}`);
    }
  };
}

export const CASES = [
  // ---- home ----
  { name: 'home empty', data: empty },
  { name: 'home full', data: full(), steps: async (p, see) => { await see(); await p.evaluate(() => scrollTo(0, 9999)); await see('below'); } },
  { name: 'home account', data: acc },
  { name: 'home paused', data: full({ active: running('x01', x01([ME, ada]), 7), paused: [{ ...running('cricket', cricket([ME, ada, can]), 4), id: 'q1', pausedAt: NOW - 25 * 6e4 }, { ...running('atc', { players: [ME], mode: 'any', bull: true, skip: false }, 2), id: 'q2', pausedAt: NOW - 3 * 864e5 }] }),
    steps: async (p, see) => { await see(); await nth(p, '.paused-item .btn.text', 1); await see('ask'); await click(p, '.dialog .btn.danger'); await see('deleted'); await click(p, '.paused-item .btn.text'); await click(p, '.dialog .btn.text'); await see('kept'); } },
  // ---- before a match ----
  { name: 'setup hub', data: full(), at: '#/play', steps: async (p, see) => { await see(); for (let i = 0; i < 7; i++) { await nth(p, '.game-pick-field .chip', i); await see('game ' + i); } await nth(p, '.gp-main', 1); await see('cricket'); } },
  { name: 'setup x01', data: empty, at: '#/play/x01', steps: async (p, see) => {
    await see(); const seg = (i, k) => p.locator('.card').nth(1).locator('.bgroup').nth(i).locator('.seg').nth(k).click();
    await seg(0, 4); await p.fill('.setup-grid .textfield', '777'); await see('custom'); await seg(1, 1); await seg(2, 2); await seg(3, 0); await seg(4, 1); await see('sets');
    await p.locator('.setup-grid [role=group] .btn').nth(1).click(); await p.locator('.setting .switch').click(); await see('limit');
  } },
  { name: 'setup players', data: full(), at: '#/play/x01', steps: async (p, see) => {
    await click(p, '.btn.block'); await see('dialog'); await nth(p, '.pick-row', 0); await nth(p, '.pick-row', 1); await see('picked'); await p.locator('.dialog .seg').nth(2).click(); await see('bots'); await p.locator('.dialog .btn.tonal').click(); await see('bot');
    await p.locator('.dialog .actions .filled').click(); await see('roster'); await p.locator('.roster-row .col-btns .btn').nth(1).click(); await see('moved'); await p.locator('.card .bgroup .seg').nth(1).click(); await see('teams');
    await p.locator('.team-slot .ts-btns .btn').nth(3).click(); await see('team moved'); await p.locator('.card .bgroup').nth(1).locator('.seg').nth(1).click(); await see('3 teams'); await p.locator('.team-slot .ts-btns .btn').nth(2).click(); await see('removed');
    await click(p, '.btn.block'); await p.locator('.dialog .seg').nth(1).click(); await p.locator('.pick-row.add').click(); await p.fill('.dialog .textfield', 'ada'); await see('known name'); await p.fill('.dialog .textfield', 'Yeni'); await see('new name'); await p.keyboard.press('Enter'); await see('added');
  } },
  { name: 'setup cricket', data: full(), at: '#/play/cricket', steps: async (p, see) => { await see(); const seg = (i, k) => p.locator('.card').nth(1).locator('.bgroup').nth(i).locator('.seg').nth(k).click(); await seg(0, 1); await see('tactics'); await p.locator('.setting .switch').click(); await seg(1, 2); await see('master'); await seg(0, 2); await see('fullboard'); await seg(0, 3); await see('akyaka'); } },
  { name: 'setup akyaka', data: full(), at: '#/play/akyaka' },
  { name: 'setup last', data: full({ lastSetup: { x01: x01([{ ...ME }, ada, BOT(7), { id: 'gone', name: 'Gone' }], { teams: [[0, 1], [2, 3]], sets: true, rounds: 15 }), cricket: { players: [ME, can], variant: 'cutthroat', mode: 'tactics', first: 1 } } }), at: '#/play/x01',
    steps: async (p, see) => { await see(); await p.evaluate(() => { location.hash = '#/play/cricket'; }); await see('cricket'); } },
  { name: 'start order', data: full({ lastSetup: { x01: x01([ME, ada, can]) } }), at: '#/play/x01', steps: async (p, see) => { await click(p, '.start-bar .btn'); await see('ask'); await nth(p, '.start-opt', 1); await p.waitForTimeout(200); await see('game'); } },
  { name: 'start bull', data: full({ lastSetup: { x01: x01([ME, ada, can, BOT(3)], { teams: [[0, 1], [2, 3]] }) } }), at: '#/play/x01', steps: async (p, see) => {
    await click(p, '.start-bar .btn'); await see('ask'); await nth(p, '.start-opt', 0); await see('board'); const b = await p.locator('.bull-board').boundingBox(), at = (x, y) => p.mouse.click(b.x + b.width * x, b.y + b.height * y);
    await at(0.52, 0.5); await see('one'); await at(0.6, 0.3); await see('two'); await nth(p, '.bull-chip', 0); await see('edit'); await at(0.45, 0.5); await see('moved');
    const c = await p.locator('.bull-chip').nth(0).boundingBox(); await p.mouse.move(c.x + 20, c.y + 20); await p.mouse.down(); await p.waitForTimeout(550); await p.mouse.up(); await see('pick'); await nth(p, '.bull-pick .chip', 1); await see('other'); await p.locator('.dialog .actions .filled').click(); await see('game');
  } },
  { name: 'start coin', data: full({ lastSetup: { cricket: cricket([ME, ada]) } }), at: '#/play/cricket', steps: async (p, see) => { await click(p, '.start-bar .btn'); await nth(p, '.start-opt', 1); await p.waitForTimeout(3000); await see('coin'); await p.locator('.dialog .actions .filled').click(); await see('game'); } },
  { name: 'arena', data: full(), at: '#/arena', steps: async (p, see) => { await see(); await click(p, '.arena-card'); await see('soon'); } },
  // ---- people ----
  { name: 'friend', data: acc, at: '#/friend/' + FRIEND, steps: async (p, see) => { await see(); await click(p, '.stack > div > .btn.text'); await see('remove'); } },
  { name: 'friend unknown', data: acc, at: '#/friend/x' },
  { name: 'messages', data: acc, at: '#/messages' },
  { name: 'messages none', data: full(), at: '#/messages' },
  { name: 'chat', data: acc, at: '#/messages/' + FRIEND, steps: async (p, see) => { await see(); await p.fill('textarea', 'Merhaba'); await see('typed'); } },
  { name: 'notifications', data: acc, at: '#/notifications' },
  // ---- games: the same random buttons in both versions ----
  ...configs().flatMap(([type, config], i) => (config.players.some((p) => p.bot) ? [] : [0, 5]).map((n) => ({ name: `game ${type} ${i} from ${n}`, data: full({ active: running(type, config, n) }), at: '#/game', steps: walk(100 * i + n, 22) }))),
  { name: 'game darts input', data: full({ active: running('x01', x01([ME, ada]), 4), settings: { inputMode: 'darts' } }), at: '#/game', steps: walk(7, 30) },
  { name: 'game keyboard input', data: full({ active: running('x01', x01([ME, ada]), 4), settings: { inputMode: 'keyboard' } }), at: '#/game', steps: async (p, see) => { await see(); for (const v of ['60', '181', '45', '100']) { await p.keyboard.type(v); await see(v); await p.keyboard.press('Enter'); await see(v + ' sent'); } } },
  { name: 'game bot x01', data: full({ active: running('x01', x01([BOT(9), BOT(4)], { start: 301, legsToWin: 1, legsN: 1 }), 0), settings: { botSpeed: 300 } }), at: '#/game', steps: async (p, see) => { await p.waitForFunction(() => location.hash.startsWith('#/result') || JSON.parse(localStorage.getItem('ninedarter:v1')).matches[0]?.id === 'run', null, { timeout: 60000 }); await p.waitForTimeout(1500); await p.evaluate(() => { document.body.replaceChildren(); localStorage.setItem('ninedarter:v1', '{}'); window.__calls = []; }); await see('end'); } }, // the bots throw other darts (compare.mjs looks at them), so only: they play to the end
  // ---- after a match ----
  ...configs().map(([type], i) => ({ name: `result ${type} ${i}`, data: full(), at: '#/result/m' + i })),
  { name: 'result unknown', data: full(), at: '#/result/x' },
  { name: 'result buttons', data: full(), at: '#/result/m0', steps: async (p, see) => { await nth(p, '.screen-enter .row.wrap .btn', 2); await see('ask'); await click(p, '.dialog .btn.danger'); await see('deleted'); } },
  { name: 'history', data: full(), at: '#/history', steps: async (p, see) => { await see(); for (const i of [1, 2, 3]) { await p.locator('.pl-main .bgroup.s .seg').nth(i).click(); await see('filter ' + i); } } },
  { name: 'history empty', data: empty, at: '#/history' },
  { name: 'stats', data: full(), at: '#/stats', steps: async (p, see) => { await see(); for (const i of [1, 2]) { await p.locator('.pl-main .stack .bgroup').first().locator('.seg').nth(i).click(); await see('kind ' + i); } } },
  { name: 'stats other', data: full(), at: '#/stats/p-ada' },
  { name: 'stats empty', data: empty, at: '#/stats' },
  // ---- profile and settings ----
  { name: 'profile', data: full(), at: '#/profile', steps: async (p, see) => { await see(); await click(p, '.name-btn'); await p.fill('.me-card .textfield', 'Yeni Ad'); await see('name'); await p.keyboard.press('Enter'); await see('saved'); await click(p, '.country-btn'); await see('countries'); await p.fill('.dialog .textfield', 'al'); await see('search'); await nth(p, '.country-row', 2); await see('country'); } },
  { name: 'profile account', data: acc, at: '#/profile' },
  { name: 'profile walk', data: full(), at: '#/profile', steps: walk(31, 25) },
  { name: 'profile account walk', data: acc, at: '#/profile', steps: walk(32, 25) },
  { name: 'settings', data: full(), at: '#/settings', steps: async (p, see) => { await see(); await p.evaluate(() => scrollTo(0, 700)); await see('below'); await p.evaluate(() => scrollTo(0, 9999)); await see('end'); } },
  { name: 'settings account', data: acc, at: '#/settings' },
  { name: 'settings walk', data: full(), at: '#/settings', steps: walk(41, 40) },
  { name: 'train', data: full(), at: '#/train' },
  { name: 'train account', data: acc, at: '#/train' },
  { name: 'camera', data: acc, at: '#/camera' },
  { name: 'camera signed out', data: full(), at: '#/camera' },
  { name: 'online', data: full(), at: '#/online' },
  { name: 'online account', data: acc, at: '#/online', steps: walk(51, 15) },
  // ---- anywhere ----
  ...[1, 2, 3, 4, 5, 6].map((i) => ({ name: 'walk ' + i, data: i % 2 ? full() : acc, steps: walk(900 + i, 35) })),
];
