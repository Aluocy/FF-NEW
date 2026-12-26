const assert = require('node:assert/strict');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http');
const root=path.resolve(__dirname,'../dist');
const server=http.createServer((req,res)=>{
  const asset=new URL(req.url,'http://localhost').pathname;
  const file=path.join(root,asset==='/'?'index.html':asset);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)){res.writeHead(404);return res.end()}
  res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');
  res.end(fs.readFileSync(file));
});

(async()=>{
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  let browser;
  try{
    browser=await chromium.launch({channel:'msedge',headless:true,chromiumSandbox:true});
    const page=await browser.newPage({viewport:{width:1024,height:760}});
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(()=>{
      window.isTauri=true;
      const calls=[];window.mailQa=calls;
      const databaseReady=new Promise(resolve=>{window.finishDatabaseBoot=resolve});
      const jobsReady=new Promise(resolve=>{window.finishJobsRead=resolve});
      const settingsReady=new Promise(resolve=>{window.finishSettingsRead=resolve});
      const record={id:'1',subject:'新邮件',sender:'sender@example.org',date_text:'21 Dec 2026',body:'<img data-mail-test src=x>',attachments:'quote.pdf'};
      const state={mode:'managed'};
      let haveMail=false,id=0;
      window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
      window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback(){return ++id},unregisterCallback(){},async invoke(command,arg={}){
        if(command==='plugin:event|listen')return ++id;
        if(command==='plugin:dialog|open')return arg.options.directory?'C:\\test-mail':'C:\\test-mail\\legacy.backup';
        if(command==='jobs'){
          await jobsReady;
          if(window.failJobsRead)throw Error('Synthetic jobs read failure');
          return [{id:15,name:'历史测试任务.xlsx',status:'paused'}];
        }
        if(command==='settings'){await settingsReady;throw Error('Synthetic settings read failure');}
        if(command==='job_detail')throw Error('Synthetic job detail read failure');
        if(command!=='mail_archive')return null;
        const req=arg.request;calls.push(req.action);
        const info={database:'email_db',version:'18.3',writable:true,legacy:state.mode==='existing'};
        switch(req.action){
          case'settings':return structuredClone(state);
          case'open':await databaseReady;return info;
          case'useExisting':Object.assign(state,{mode:'existing',profile:req.profile});return {...info,legacy:true};
          case'probe':if(req.password!=='test-only')throw Error('authentication failed');return info;
          case'import':case'restore':haveMail=true;return {total:2,processed:2,added:1,duplicate:1,failed:0,issues:[]};
          case'list':return haveMail?{total:1,rows:[record]}:{total:0,rows:[]};
          case'detail':return record;
          default:return null;
        }
      }};
    });
    await page.goto('http://127.0.0.1:'+server.address().port);
    const recent=page.getByRole('region',{name:'最近任务'});
    await recent.getByText('正在读取最近任务…').waitFor();
    assert.equal(await recent.getByText('暂无工作簿').count(),0);
    await page.evaluate(()=>window.finishJobsRead());
    // First navigation should not depend on fetching another JS/CSS chunk.
    const lazyAssets=[];
    await page.route(url=>url.pathname.startsWith('/assets/')&&['.js','.css'].some(ext=>url.pathname.endsWith(ext)),route=>{lazyAssets.push(route.request().url());return route.abort()});
    await page.getByRole('button',{name:'清理邮箱',exact:true}).click();
    await page.getByRole('heading',{name:'清理邮箱',exact:true}).waitFor({timeout:3000});
    await page.getByText('正在准备数据库…').waitFor({timeout:3000});
    assert.equal(await page.getByRole('button',{name:'导入 EML 文件'}).isVisible(),true);
    assert.equal(await page.getByRole('button',{name:'导入 EML 文件'}).isDisabled(),true);
    await page.evaluate(()=>window.finishDatabaseBoot());
    await page.getByText('平台内置 PostgreSQL · email_db').waitFor();
    await page.getByRole('button',{name:'导入文件夹'}).click();
    await page.getByText('新增 1 · 重复 1',{exact:false}).waitFor();
    await page.getByRole('button',{name:'新邮件'}).click();
    await page.getByText('<img data-mail-test src=x>',{exact:true}).waitFor();
    assert.equal(await page.locator('img[data-mail-test]').count(),0);

    await page.getByRole('button',{name:'数据库设置'}).click();
    await page.getByRole('radio',{name:'连接已有 PostgreSQL'}).check();
    await page.getByLabel('数据库账号').fill('archive_user');
    await page.getByRole('button',{name:'测试连接'}).click();
    await page.getByRole('alert').getByText('authentication failed',{exact:false}).waitFor();
    await page.getByLabel('数据库密码').fill('test-only');
    await page.getByRole('button',{name:'连接并保存'}).click();
    await page.getByText('127.0.0.1:5432 · email_db').waitFor();
    await page.getByText('备份与迁移',{exact:true}).click();
    await page.getByRole('button',{name:'导入当前数据库的旧邮件表'}).waitFor();
    await page.getByRole('button',{name:'从 PostgreSQL 备份导入'}).click();
    assert.equal((await page.evaluate(()=>window.mailQa)).includes('restore'),false);
    await page.getByRole('button',{name:'确认导入备份'}).click();
    await page.getByText('新增 1 · 重复 1',{exact:false}).waitFor();
    assert.ok((await page.evaluate(()=>window.mailQa)).includes('restore'));
    const historyJob=recent.getByRole('button',{name:'历史测试任务'});
    await historyJob.waitFor();
    await page.evaluate(()=>{window.finishSettingsRead();window.failJobsRead=true;});
    await recent.getByText('最近任务读取失败').waitFor({timeout:6000});
    assert.equal(await historyJob.isVisible(),true);
    await page.evaluate(()=>{window.failJobsRead=false});
    await recent.getByRole('button',{name:'重试'}).click();
    await recent.getByText('最近任务读取失败').waitFor({state:'hidden'});
    assert.equal(await historyJob.isVisible(),true);
    for(const viewport of [{width:760,height:600},{width:640,height:600}]){
      await page.setViewportSize(viewport);
      await page.getByRole('button',{name:'开发信工作台',exact:true}).click();
      await historyJob.scrollIntoViewIfNeeded();
      assert.ok(await historyJob.evaluate(el=>{
        const box=el.getBoundingClientRect(),list=el.closest('.side-jobs').getBoundingClientRect();
        return box.height>0&&box.top>=-1&&box.bottom<=innerHeight+1&&box.top>=list.top-1&&box.bottom<=list.bottom+1;
      }),'recent job should be reachable in a narrow or short window');
    }
    assert.deepEqual(lazyAssets,[]);
    assert.deepEqual(errors,[]);
    console.log('PASS: first visit renders while mail database is pending; recent jobs remain visible during settings, details, and later list failures.');
  }finally{await browser?.close();server.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
