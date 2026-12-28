const puppeteer = require('puppeteer-core');
const zlib = require('zlib');
// A plain grey 256px tile, standing in for tile.openstreetmap.org (unreachable here).
function png() {
  const crc = b => { let c, t = []; for (let n = 0; n < 256; n++) { c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } let r = 0xffffffff; for (const x of b) r = t[(r ^ x) & 255] ^ (r >>> 8); return (r ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([len, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(256, 0); ihdr.writeUInt32BE(256, 4); ihdr[8] = 8; ihdr[9] = 2;
  const raw = Buffer.alloc(256 * (1 + 768)); for (let y = 0; y < 256; y++) for (let x = 0; x < 256; x++) { const o = y * 769 + 1 + x * 3; const edge = x === 0 || y === 0; raw[o] = edge ? 120 : 236; raw[o + 1] = edge ? 120 : 232; raw[o + 2] = edge ? 120 : 220; }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}
const TILE = png();
const wait = ms => new Promise(r => setTimeout(r, ms));
const out = {}; const errors = [];
(async () => {
  const browser = await puppeteer.launch({ executablePath: '/usr/bin/google-chrome', args: ['--no-sandbox', '--disable-gpu'] });
  const open = async (name, w, h) => {
    const ctx = await browser.createBrowserContext();
    const page = await ctx.newPage();
    page.tiles = [];
    await page.setRequestInterception(true);
    page.on('request', r => { if (r.url().includes('tile.openstreetmap.org')) { page.tiles.push(r.url()); r.respond({ status: 200, contentType: 'image/png', body: TILE }); } else r.continue(); });
    page.on('pageerror', e => errors.push(name + ': ' + e.message));
    page.on('response', r => { if (r.status() >= 400) errors.push(name + ': ' + r.status() + ' ' + r.request().method() + ' ' + r.url()); });
    await page.setViewport({ width: w, height: h, deviceScaleFactor: 1 });
    await page.goto('http://127.0.0.1:8790/'); await wait(2500);
    return page;
  };
  const click = async (page, text) => {
    const box = await page.evaluate(t => {
      const els = [...document.querySelectorAll('#app [data-vw-click]')].filter(e => (e.textContent.trim() + ' ' + (e.getAttribute('aria-label') || '') + ' ' + (e.querySelector('img') ? [...e.querySelectorAll('img')].map(i => i.alt).join(' ') : '')).toLowerCase().includes(t));
      // The shortest that matches; of two alike (the "Sign in" tab and the
      // button under it), the one further down.
      const el = els.reverse().sort((a, b) => a.textContent.length - b.textContent.length)[0];
      if (!el) return null; el.scrollIntoView({ block: 'center' }); const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2];
    }, text);
    if (!box) { errors.push('no button: ' + text); return false; }
    await page.mouse.click(box[0], box[1]); return true;
  };
  const type = async (page, field, text) => { await page.click(`[data-field="${field}"]`, { clickCount: 3 }); await page.keyboard.press('Backspace'); await page.type(`[data-field="${field}"]`, text); };
  const has = (page, t) => page.evaluate(t => document.querySelector('#app').innerText.toLowerCase().includes(t), t);
  const shot = (page, n) => page.screenshot({ path: `/home/claude/e2e-${n}.png` });

  // --- Asha, on a laptop ---
  const a = await open('asha', 1366, 768);
  out.gate_shown = await has(a, 'create account') && !!(await a.$('[data-field="password"]'));
  out.password_is_masked = await a.evaluate(() => document.querySelector('[data-field="password"]').type === 'password');
  await shot(a, '1-gate');
  out.osm_tiles_asked = a.tiles.length; out.credit_shown = await a.evaluate(() => getComputedStyle(document.getElementById('credit')).display !== 'none');
  await type(a, 'username', 'asha'); await click(a, 'create account'); await wait(700); await type(a, 'password', 'correct horse battery'); await type(a, 'again', 'correct horse battery'); await click(a, 'create my account'); await wait(5000);
  out.asha_in = !(await has(a, 'create account'));
  await shot(a, '2-home');
  await click(a, 'plan this break'); await wait(1500);
  await shot(a, '3-plan');
  out.plan_buttons = await a.evaluate(() => [...document.querySelectorAll('#app [data-vw-click]')].map(e => e.textContent.trim() || e.getAttribute('aria-label') || (e.querySelector('img') || {}).alt).filter(Boolean).slice(0, 40));
  await click(a, 'keep it and take'); await wait(2500);
  out.trip_kept = await has(a, 'delete this trip');
  out.plan_buttons = undefined;
  out.rail_says = await a.evaluate(() => document.querySelector('#app').innerText.split('\n').filter(l => /stays|encrypted|sealed|synced/i.test(l)).slice(0, 3));
  await shot(a, '4-trip');

  // --- Ben, on a phone ---
  const b = await open('ben', 390, 844);
  await type(b, 'username', 'ben'); await click(b, 'create account'); await wait(700); await type(b, 'password', 'another long password'); await type(b, 'again', 'another long password'); await click(b, 'create my account'); await wait(5000);
  out.ben_in = !(await has(b, 'create account'));
  await shot(b, '5-ben-home');

  // --- Asha starts a group, adds Ben, puts the trip to it ---
  await click(a, 'crew'); await wait(1200);
  await type(a, 'paste', 'Goa gang'); await click(a, 'start a group with this name'); await wait(2500);
  out.group_made = await has(a, 'goa gang');
  await type(a, 'paste', 'ben'); await click(a, 'add the username typed above'); await wait(3500);
  out.ben_added = await has(a, '@ben');
  await shot(a, '6-crew');
  await click(a, 'home'); await wait(800);
  await click(a, '2 stops'); await wait(1200);
  out.share_offered = await click(a, 'goa gang'); await wait(3000);
  await shot(a, '7-shared');

  // --- Ben looks ---
  await click(b, 'crew'); await wait(800); await click(b, 'check for updates'); await wait(4000);
  out.ben_sees_group = await has(b, 'goa gang');
  out.ben_sees_trip = await has(b, 'from @asha');
  out.ben_sees_asha_days = await b.evaluate(() => (document.querySelector('#app').innerText.match(/free \d+ days in 2027[^\n]*/) || [null])[0]);
  await shot(b, '8-ben-crew');
  await click(b, 'check for updates'); await wait(3000);
  await click(a, 'crew'); await wait(600); await click(a, 'check for updates'); await wait(3500);
  out.asha_sees_ben_days = await a.evaluate(() => (document.querySelector('#app').innerText.match(/@ben\s*\n?[^\n]*/) || [null])[0]);

  // --- Asha's second device: a fresh browser, sign in, everything is there ---
  const c = await open('asha2', 1366, 768);
  await type(c, 'username', 'asha'); await type(c, 'password', 'wrong password'); await click(c, 'sign in'); await wait(4000);
  out.wrong_password_refused = await has(c, 'create account');
  out.wrong_password_says = await c.evaluate(() => document.querySelector('#app').innerText.split('\n').filter(l => /wrong|not|match|password/i.test(l) && l.length < 90)[0]);
  await type(c, 'password', 'correct horse battery'); await click(c, 'sign in'); await wait(5000);
  out.second_device_in = !(await has(c, 'create account'));
  out.second_device_has_trip = await has(c, 'kodaikanal') || await has(c, 'munnar');
  await shot(c, '9-second-device');
  await c.reload(); await wait(4000);
  out.reload_stays_signed_in = !(await has(c, 'create account'));
  await click(c, 'log out'); await wait(1500);
  out.sign_out_returns_to_gate = await has(c, 'create account');
  out.signed_out_storage = await c.evaluate(() => ({ session: localStorage.getItem('travelnn.session'), data: (localStorage.getItem('travelnn') || '').length }));
  out.tiles = [a.tiles.length, b.tiles.length, c.tiles.length];

  console.log(JSON.stringify(out, null, 1)); console.log('errors', JSON.stringify(errors));
  await browser.close();
})();
