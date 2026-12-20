const assert=require('node:assert/strict');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');

async function test(){
  const browser=await chromium.launch({channel:'msedge',headless:true});
  try{
    const page=await browser.newPage({viewport:{width:1280,height:900}});
    await page.addInitScript(()=>{
      const job={id:1,name:'Sample.xlsx',sheet:'Sheet1',status:'ready',total:1,rows:1,done:1,missing:0,review:0,skipped:0,working:0,firstDataRow:2,lastDataRow:2,runTotal:0,regenQueued:0};
      const company={id:2,name:'Example Freight',firstRow:2,rowCount:1,sources:'JC',status:'done',body:'Example body',subject:'Example subject',note:'',profile:null,queued:false,roundFailed:false,priorRound:null,skipped:false};
      window.__htmlSaves=[];
      window.__TAURI_INTERNALS__={async invoke(command,arg){
        if(command==='jobs')return [job];
        if(command==='settings')return {testVersion:true,bridgeStatus:'disconnected',lookupProtection:{enabled:true,threshold:3},concurrency:1};
        if(command==='job_detail')return {job,companies:[company],matched:1,offset:0,roundOverview:{currentRound:1,templateName:'Built-in',rounds:[{number:1,title:'Example round',generated:1,failed:0,attempted:1}]}};
        if(command==='writing_setup')return {template:{name:'Built-in',text:'Placeholder'},rules:{},requirement:''};
        if(command==='company_detail')return company;
        if(command==='company_versions')return [];
        if(command==='plugin:dialog|save')return 'D:\\FF\\QA\\example.html';
        if(command==='save_outreach_html'){window.__htmlSaves.push(arg);return;}
        throw new Error('Unexpected command: '+command);
      }};
    });
    await page.goto(process.env.CHIMON_DESKTOP_URL||'http://127.0.0.1:1421');
    await page.getByRole('button',{name:'Sample',exact:true}).click();
    if(process.env.CHIMON_OUTREACH_PREVIEW)await page.screenshot({path:process.env.CHIMON_OUTREACH_PREVIEW});
    const card=page.locator('.metrics'), round=page.locator('.round-panel');
    assert.ok((await card.boundingBox()).y < (await round.boundingBox()).y);
    await page.getByRole('button',{name:'预览 / 更换模板'}).click();
    const builtIn=page.getByRole('button',{name:'使用内置模板',exact:true});
    const htmlEntry=page.getByRole('button',{name:'HTML 邮件模板',exact:true});
    assert.equal(await builtIn.evaluate(el=>el.nextElementSibling.textContent.trim()),await htmlEntry.textContent());
    await htmlEntry.click();
    const modal=page.getByRole('dialog',{name:'HTML 邮件模板',exact:true});
    assert.ok(await modal.getByRole('button',{name:'另存 HTML'}).isDisabled());
    await modal.getByLabel('开发信标题',{exact:true}).fill('Sample <title>');
    await modal.getByLabel('开发信正文',{exact:true}).fill('Paragraph one\n\n<script>sample</script>');
    await modal.getByRole('button',{name:'添加内容卡片'}).click();
    await modal.getByLabel('卡片标题').fill('Transit');
    await modal.getByLabel('卡片内容').fill('Example: 2 days');
    await modal.getByLabel('按钮文字',{exact:true}).fill('View route');
    await modal.getByLabel('按钮链接',{exact:true}).fill('javascript:sample()');
    assert.ok(await modal.getByRole('button',{name:'另存 HTML'}).isDisabled());
    await modal.getByLabel('按钮链接',{exact:true}).fill('https://example.test/route');
    const frame=modal.frameLocator('iframe');
    await frame.getByText('Example: 2 days').waitFor();
    assert.equal(await frame.getByRole('link',{name:'View route'}).getAttribute('href'),'https://example.test/route');
    assert.equal(await frame.locator('script').count(),0);
    await modal.getByRole('button',{name:'另存 HTML'}).click();
    await modal.getByText('HTML 已保存。').waitFor();
    const [saved]=await page.evaluate(()=>window.__htmlSaves);
    assert.equal(saved.path,'D:\\FF\\QA\\example.html');
    assert.ok(saved.html.includes('&lt;script&gt;sample&lt;/script&gt;')&&saved.html.includes('Example: 2 days'));
    await modal.getByRole('button',{name:'保存为常用模板'}).click();
    await modal.getByText('HTML 模板已保存到本机。').waitFor();
    await modal.getByRole('button',{name:'关闭',exact:true}).click();
    await page.getByRole('dialog',{name:'模板与写信规则'}).getByRole('button',{name:'关闭',exact:true}).click();
    await page.getByRole('button',{name:'Example Freight',exact:true}).click();
    await page.getByRole('dialog',{name:'公司与开发信详情'}).getByRole('button',{name:'HTML 邮件模板',exact:true}).click();
    assert.equal(await modal.getByLabel('开发信正文',{exact:true}).inputValue(),'Example body');
    assert.equal(await modal.getByLabel('卡片标题').inputValue(),'Transit');
    console.log('PASS: round order, HTML template entry, editable cards, compatible links, escaped content, save location, saved draft reuse.');
  }finally{await browser.close();}
}
test().catch(e=>{console.error(e);process.exitCode=1;});
