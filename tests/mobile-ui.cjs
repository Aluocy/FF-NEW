// Run after npm run build and with dev:test serving on 1421.
// The temporary gateway uses the debug application's isolated smoke database.
const { chromium } = require(process.env.CHIMON_PLAYWRIGHT || 'playwright');
const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { readFileSync } = require('node:fs');
const { resolve } = require('node:path');
const port = 1433, root = resolve(__dirname, '..');
const origin = 'http://127.0.0.1:' + port;
const gateway = spawn(process.execPath, ['mobile/server.mjs'], {
  cwd: root, windowsHide: true, stdio: ['ignore', 'pipe', 'inherit'],
  env: {...process.env, CHIMON_MOBILE_HOST: '127.0.0.1', CHIMON_MOBILE_PORT: String(port),
    CHIMON_MOBILE_CERT: '', CHIMON_MOBILE_KEY: '', CHIMON_QUOTE_SMOKE: '1'},
});
const ready = new Promise((ok, fail) => {
  gateway.once('error', fail);
  gateway.once('exit', code => fail(Error('Mobile gateway exited: ' + code)));
  gateway.stdout.on('data', data => { if (String(data).includes(origin)) ok(); });
});
ready.catch(() => {});
async function checkMark(page, selector, title, ratio = 128 / 96) {
  const image = page.locator(selector);
  await image.evaluate(el => el instanceof HTMLImageElement ? el.decode() : undefined);
  const mark = await image.boundingBox(), heading = await title.boundingBox();
  assert.ok(Math.abs(mark.width / mark.height - ratio) < .002, 'The route image preserves its aspect ratio');
  assert.ok(Math.abs(mark.y + mark.height / 2 - heading.y - heading.height / 2) <= 1,
    'The route image and page title share a vertical center');
}
(async () => {
  let browser;
  try {
    await ready;
    const code = readFileSync(resolve(root, '.secrets/mobile-test-access.txt'), 'utf8').trim();
    const request = (command, args, access = code) => fetch(origin + '/mobile-api', {
      method:'POST', headers:{'Content-Type':'application/json', Authorization:'Bearer ' + access},
      body:JSON.stringify({command, args}), signal:AbortSignal.timeout(15_000),
    });
    const api = async (command, args) => {
      const res = await request(command, args);
      const reply = await res.json();
      assert.equal(res.status, 200, command + ' failed: ' + (reply.error || 'unexpected response'));
      return reply.value;
    };
    assert.equal((await request('jobs', {}, 'invalid')).status, 401);
    assert.deepEqual(await api('jobs', {}), []);
    assert.equal((await api('quote_api', {action:'boot'})).needsSetup, true);

    browser = await chromium.launch({channel:'msedge', headless:true});
    const desktop = await browser.newPage({viewport:{width:1260,height:840}});
    await desktop.addInitScript(() => {
      window.__TAURI_INTERNALS__ = {async invoke(command) {
        if (command === 'jobs') return [];
        if (command === 'settings') return {testVersion:true, bridgeStatus:'disconnected'};
      }};
    });
    await desktop.goto('http://127.0.0.1:1421');
    for (const width of [1260, 880, 760, 390]) {
      await desktop.setViewportSize({width, height:840});
      await checkMark(desktop, '.desktop-route-mark', desktop.getByRole('heading',{name:'开发信工作台'}), 425 / 225);
      if (width === 1260 && process.env.CHIMON_HERO_PREVIEW) {
        await desktop.locator('.hero').screenshot({path:process.env.CHIMON_HERO_PREVIEW});
      }
    }

    const phone = await browser.newPage({viewport:{width:390,height:844}, isMobile:true, hasTouch:true});
    await phone.goto(origin + '/mobile');
    const access = phone.getByLabel('访问码');
    await access.evaluate((input, value) => {
      input.value = value;
      input.dispatchEvent(new Event('input', {bubbles:true}));
    }, code);
    await phone.getByRole('button',{name:'连接',exact:true}).click();
    const day = await phone.getByLabel('便签日期',{exact:true}).inputValue();
    assert.equal((await api('daily_board',{day})).notes.length,0);
    const company = phone.getByRole('region',{name:'公司',exact:true});
    const fixture = '移动端联通测试便签';
    await company.getByRole('textbox').fill(fixture);
    await company.getByRole('button',{name:'添加便签'}).click();
    await company.getByText(fixture,{exact:true}).waitFor();
    const [created] = (await api('daily_board',{day})).notes;
    assert.equal(created.text, fixture);
    const edited = '其他客户端更改后的测试便签';
    await api('daily_change',{action:{kind:'edit',id:created.id,text:edited}});
    await company.getByText(edited,{exact:true}).waitFor({timeout:12_000});
    await phone.getByRole('button',{name:'开发信',exact:true}).click();
    await checkMark(phone, '.mobile-work-title .hero-route-mark', phone.getByRole('heading',{name:'开发信工作簿'}));
    assert.equal(await phone.evaluate(() => document.documentElement.scrollWidth),390);
    console.log('Passed: desktop and mobile route alignment, gateway access control, shared test note write and refresh.');
  } finally {
    await browser?.close();
    gateway.kill();
  }
})().catch(e=>{ console.error(e); process.exitCode = 1; });
