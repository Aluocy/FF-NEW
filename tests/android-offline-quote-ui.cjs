const assert=require('node:assert/strict');
const path=require('node:path');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');
const root=path.resolve(__dirname,'../mobile/android-offline/app/build/generated/offlineAssets/quote');
const origin='https://appassets.androidplatform.net';

(async()=>{
 const browser=await chromium.launch({channel:'msedge',headless:true});
 const external=[],errors=[];
 const context=await browser.newContext({viewport:{width:393,height:800},isMobile:true,hasTouch:true});
 try{
  // Seed each page with its disk snapshot. The bridge used by Android is synchronous.
  await context.addInitScript(()=>{
   window.ChimonQuoteFile={
    read:()=>localStorage.getItem('mockFile'),
    write:raw=>{localStorage.setItem('mockFile',raw);return true;},
    exportFile:()=>localStorage.setItem('mockBackup',localStorage.getItem('mockFile')),
    pickBackup:()=>window.dispatchEvent(new Event('chimon-quote-backup-ready')),
    takeBackup:()=>localStorage.getItem('mockBackup'),
   };
  });
  const page=await context.newPage();
  page.on('pageerror',e=>errors.push(e.message));
  await context.route('**/*',async route=>{
   const url=new URL(route.request().url()), file=path.join(root,url.pathname);
   if(url.origin!==origin){external.push(url.origin);return route.abort();}
   await route.fulfill({path:file});
  });
  await page.goto(origin+'/offline-quote.html');
  await page.getByRole('button',{name:'新建询盘'}).click();
  await page.getByLabel('询盘标题').fill('离线运输验证');
  await page.getByLabel('客户名称').fill('飞行模式客户');
  await page.locator('[data-panel=business] .quote-stage-toggle').click();
  await page.getByRole('button',{name:'添加方案'}).click();
  await page.getByLabel('供应商 / 车队').fill('离线供应商');
  await page.getByLabel('对客报价').fill('25.50');
  const save=page.getByRole('button',{name:'保存并更新'});
  await save.click();
  await page.waitForFunction(()=>Boolean(localStorage.getItem('mockFile')));
  const saved=()=>page.evaluate(()=>JSON.parse(localStorage.getItem('mockFile')));
  const first=await saved();
  assert.equal(first.entries[0].versions.length,1);
  assert.equal(first.entries[0].current.rates[0].sellPrice,'25.50');
  await page.getByLabel('内部备注').fill('最新自动保存的备注');
  await page.waitForFunction(()=>JSON.parse(localStorage.getItem('mockFile')).entries[0].current.note==='最新自动保存的备注');
  assert.equal((await saved()).entries[0].versions.length,1);
  await page.reload();
  await page.getByText('离线运输验证',{exact:true}).click();
  assert.equal(await page.getByLabel('内部备注').inputValue(),'最新自动保存的备注');
  await page.getByRole('button',{name:'查看版本与审核记录'}).click();
  await page.getByRole('button',{name:/版本\s*1/}).waitFor();
  assert.equal((await saved()).entries.length,1);
  await page.getByRole('button',{name:'备份',exact:true}).click();
  await page.getByRole('button',{name:'导出台账备份'}).click();
  await page.getByRole('button',{name:'恢复台账备份'}).click();
  await page.getByText(/只能恢复到空台账/).waitFor();
  await page.evaluate(()=>localStorage.removeItem('mockFile'));
  await page.reload();
  await page.getByRole('button',{name:'备份',exact:true}).click();
  await page.getByRole('button',{name:'恢复台账备份'}).click();
  await page.getByText('询盘备份已恢复。').waitFor();
  const restored=await saved();
  assert.equal(restored.entries[0].current.note,'最新自动保存的备注');
  assert.equal(restored.entries[0].current.rates[0].sellPrice,'25.50');
  assert.equal(restored.entries[0].versions.length,1);
  assert.deepEqual(errors,[]);
  assert.deepEqual(external,[]);
  console.log('PASS: offline inquiry and quote, restart, saved history, backup and restore, zero external requests.');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1});
