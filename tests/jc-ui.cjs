const assert = require('node:assert/strict');
const { chromium } = require(process.env.CHIMON_PLAYWRIGHT || 'playwright');

async function test() {
  const browser = await chromium.launch({channel:'msedge',headless:true});
  try {
    const page = await browser.newPage({viewport:{width:1220,height:860}});
    await page.addInitScript(() => {
      const calls = window.__jcCalls = [];
      let picked = null;
      const projectPath = 'D:\\QA\\Original JC';
      const archiveRoot = 'D:\\QA\\ChimonOutreachTest\\jc-local\\data\\offline';
      let project = null;
      const overview = () => ({active:'test-a',profiles:[{id:'test-a',name:'Sample folder'}],countries:[{id:'76',name:'巴西',companies:1,pending:0,reported:null}],archiveRoot,profilePath:archiveRoot+'\\profiles\\test-a\\sources',project});
      window.__pickJcFile = path => { picked = path; };
      window.__TAURI_INTERNALS__ = {async invoke(command, arg) {
        if(command==='settings')return {testVersion:true,bridgeStatus:'disconnected'};
        if(command==='jobs')return [];
        if(command==='plugin:dialog|open')return picked;
        if(command==='plugin:dialog|save') { calls.push(['saveDialog',arg.options.defaultPath]); return picked; }
        if(command!=='jc_local')throw new Error('Unexpected command: '+command);
        const request=arg.request;
        calls.push([request.kind,request]);
        if(request.kind==='overview')return overview();
        if(request.kind==='setProject') { project={path:projectPath,launchers:['menu']}; return overview(); }
        if(request.kind==='projectLauncher')return null;
        if(request.kind==='scan')return [];
        if(request.kind==='doctor')return {version:'2.1.6',python:'3.14',dataRoot:archiveRoot};
        if(request.kind==='companyList')return {country:'巴西',page:1,pages:1,total:1,rows:[{id:'biz-1',name:'Sample Freight',pending:false}]};
        if(request.kind==='previewExport')return {country:'巴西',page:1,pages:1,total:1,companyCount:1,pendingCount:0,headers:['公司名','邮箱'],rows:[['Sample Freight','rep@example.test']],revision:'preview-only'};
        if(request.kind==='export')return {path:request.path,companies:1,pending:0};
        throw new Error('Unexpected JC action: '+request.kind);
      }};
    });
    await page.goto(process.env.CHIMON_DESKTOP_URL || 'http://127.0.0.1:1421',{waitUntil:'commit'});
    await page.getByRole('button',{name:'JC客户爬取',exact:true}).click();
    const desk=page.locator('.jc-local');
    await desk.getByRole('button',{name:'预览 Excel',exact:true}).waitFor();
    assert.deepEqual(await desk.getByRole('heading',{level:2}).allTextContents(),['开始采集或继续原任务','客户资料夹','导入新客户资料','导入或更新采集断点','按国家查看与导出']);
    const projectPath='D:\\QA\\Original JC';
    await page.evaluate(path=>window.__pickJcFile(path),projectPath);
    await desk.getByRole('button',{name:'选择原版 JC 项目',exact:true}).click();
    await desk.getByText('D:\\QA\\ChimonOutreachTest\\jc-local\\data\\offline\\profiles\\test-a\\sources',{exact:true}).waitFor();
    await desk.getByRole('button',{name:'定位「开始使用.cmd」',exact:true}).click();
    await desk.getByRole('button',{name:'扫描当前采集项目',exact:true}).click();
    await desk.getByText('没有可导入或更新的断点。第一次采集可直接从上方开始；已有 CSV 也可以先导入。',{exact:true}).waitFor();
    assert.deepEqual(await page.evaluate(()=>window.__jcCalls.filter(([kind])=>['projectLauncher','scan'].includes(kind))), [
      ['projectLauncher',{kind:'projectLauncher',launcher:'menu'}],['scan',{kind:'scan',source:projectPath}]
    ]);
    await page.evaluate(()=>window.__pickJcFile(null));
    await desk.getByText('检查与存储位置',{exact:true}).click();
    await desk.getByRole('button',{name:'检查并显示保存位置'}).click();
    await desk.getByText('D:\\QA\\ChimonOutreachTest\\jc-local\\data\\offline',{exact:true}).waitFor();
    await desk.getByRole('button',{name:'查看 巴西 的公司名单'}).click();
    await desk.getByText('Sample Freight',{exact:true}).waitFor();
    assert.equal(await desk.getByRole('button',{name:'导出 Excel',exact:true}).count(),0);
    await desk.getByRole('button',{name:'预览 Excel',exact:true}).click();
    await desk.getByText('rep@example.test',{exact:true}).waitFor();
    let calls=await page.evaluate(()=>window.__jcCalls);
    assert.ok(!calls.some(([kind])=>kind==='export'||kind==='saveDialog'));
    const save=desk.getByRole('button',{name:'导出 Excel',exact:true});
    await save.click();
    await page.waitForFunction(()=>window.__jcCalls.some(([kind])=>kind==='saveDialog'));
    calls=await page.evaluate(()=>window.__jcCalls);
    assert.ok(!calls.some(([kind])=>kind==='export'));
    assert.equal(calls.find(([kind])=>kind==='saveDialog')[1],'巴西_JC_测试版.xlsx');
    await page.evaluate(()=>window.__pickJcFile('D:\\FF\\QA\\chosen.xlsx'));
    await save.click();
    await desk.getByRole('status').getByText('Excel 已导出。',{exact:true}).waitFor();
    calls=await page.evaluate(()=>window.__jcCalls);
    assert.deepEqual(calls.filter(([kind])=>kind==='export'),[['export',{kind:'export',profile:'test-a',country:'76',revision:'preview-only',path:'D:\\FF\\QA\\chosen.xlsx'}]]);
    console.log('PASS: JC task order, independent company view, preview before export, cancel without writing, chosen destination.');
  }finally{await browser.close();}
}

test().catch(error=>{console.error(error);process.exitCode=1;});
