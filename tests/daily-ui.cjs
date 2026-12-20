// Run against npm run build. Set CHIMON_PLAYWRIGHT if using the bundled Playwright.
const { chromium } = require(process.env.CHIMON_PLAYWRIGHT || 'playwright');
const fs = require('node:fs'), path = require('node:path'), http = require('node:http');
const assert = require('node:assert/strict');
const root = path.resolve(process.env.CHIMON_WEB_DIST || path.resolve(__dirname,'../dist'));
const server = http.createServer((req,res)=>{
  const {pathname}=new URL(req.url,'http://localhost');
  const file=pathname==='/'?path.join(root,'index.html'):path.join(root,pathname);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)){res.writeHead(404);return res.end();}
  res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');
  res.end(fs.readFileSync(file));
});
function mock(){
  window.__TAURI_INTERNALS__={async invoke(command,arg){
    if(command==='jobs')return [];
    if(command==='settings')return {testVersion:true,keySaved:false,baseUrl:'',model:'',reasoning:'xhigh',bridgeStatus:'disconnected',bridgeVersion:'',concurrency:1,lookupProtection:{enabled:true,threshold:3},backgroundRunEnabled:false,keepAwakeStatus:'idle'};
    let notes=JSON.parse(localStorage.getItem('test-notes')||'[]');
    if(command==='daily_board'){
      notes.sort((a,b)=>Number(a.done)-Number(b.done)||Number(b.pinned)-Number(a.pinned)||b.id-a.id);
      const recent=[...new Set(notes.map(n=>n.day))].sort().reverse().map(day=>({day,total:notes.filter(n=>n.day===day).length,pending:notes.filter(n=>n.day===day&&!n.done).length}));
      const earlier=notes.filter(n=>n.day<arg.day&&!n.done);
      return {notes:notes.filter(n=>n.day===arg.day),recent,earlier,earlierTotal:earlier.length};
    }
    if(command!=='daily_change')throw new Error('Unexpected command: '+command);
    const a=arg.action, target=notes.find(n=>n.id===a.id);
    switch(a.kind){
      case 'add': {
        const id=Number(localStorage.getItem('next-id')||1);
        notes.push({id,day:a.day,lane:a.lane,text:a.text,done:false,pinned:false});
        localStorage.setItem('next-id',String(id+1));
        break;
      }
      case 'edit': target.text=a.text;break;
      case 'setDone': target.done=a.done;break;
      case 'setPinned': target.pinned=a.pinned;break;
      case 'moveForward': target.day=a.day;break;
      case 'delete': notes=notes.filter(n=>n.id!==a.id);break;
      default: throw new Error('Unexpected note action: '+a.kind);
    }
    localStorage.setItem('test-notes',JSON.stringify(notes));
  }};
}
(async()=>{
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const browser=await chromium.launch({channel:'msedge',headless:true});
  try{
    const page=await browser.newPage({viewport:{width:1240,height:850},timezoneId:'Asia/Shanghai'});
    await page.clock.setFixedTime(new Date('2026-12-19T12:30:00+08:00'));
    const errors=[];page.on('pageerror',e=>errors.push(e.message));
    await page.addInitScript(mock);
    await page.goto(process.env.CHIMON_DESKTOP_URL || 'http://127.0.0.1:'+server.address().port);
    const logo=page.getByRole('button',{name:'打开每日工作便签'});
    const hint=page.getByText('点击左侧logo进入便签',{exact:true});
    await hint.waitFor();
    assert.equal(await page.locator('.side-work button').count(),3);
    await logo.focus();await page.keyboard.press('Enter');
    assert.equal(await page.getByRole('heading',{name:'便签',exact:true}).count(),1);
    assert.equal(await page.getByText('OUTREACH STUDIO',{exact:false}).count(),0);
    assert.equal(await logo.getAttribute('aria-current'),'page');
    const date=page.getByLabel('便签日期',{exact:true});
    const company=page.getByRole('region',{name:'公司',exact:true});
    const home=page.getByRole('region',{name:'家（晚上）',exact:true});
    const add=async(lane,text,shortcut=false)=>{
      const box=lane.getByRole('textbox');await box.fill(text);
      if(shortcut)await box.press('Control+Enter');
      else await lane.getByRole('button',{name:'添加便签'}).click();
      await lane.getByText(text,{exact:true}).waitFor();
    };
    assert.equal(await date.inputValue(),'2026-12-19');
    await page.getByRole('button',{name:'前一天',exact:true}).click();
    assert.equal(await date.inputValue(),'2026-12-18');
    await add(home,'检查明早随身文件',true);
    await page.getByRole('button',{name:'今天',exact:true}).click();
    assert.equal(await date.inputValue(),'2026-12-19');
    const backlog=page.locator('.daily-backlog');
    await backlog.locator('summary').click();
    await backlog.getByRole('button',{name:'移到今天'}).click();
    await home.getByText('检查明早随身文件',{exact:true}).waitFor();
    assert.equal(await backlog.count(),0);
    await add(company,'跟进舱位确认');
    await add(company,'回客户报价');
    await add(home,'整理周一要用的报价模板');
    const first=company.locator('.daily-card').filter({hasText:'跟进舱位确认'});
    await first.getByRole('button',{name:'置顶便签'}).click();
    await company.locator('.daily-card.is-pinned').waitFor();
    assert.match(await company.locator('.daily-card').first().innerText(),/跟进舱位确认/);
    await first.getByRole('button',{name:'编辑便签'}).click();
    const editing=company.locator('.daily-card.is-pinned');
    await editing.getByRole('textbox',{name:'编辑便签内容'}).fill('跟进舱位确认（周一）');
    await editing.getByRole('button',{name:'保存',exact:true}).click();
    await company.getByText('跟进舱位确认（周一）',{exact:true}).waitFor();
    const second=company.locator('.daily-card').filter({hasText:'回客户报价'});
    assert.equal(await second.locator('.daily-card-actions').getByRole('checkbox',{name:'标记完成'}).count(),1);
    await second.getByRole('checkbox',{name:'标记完成'}).click();
    await company.locator('.daily-done[open] .daily-card.is-done').waitFor();
    assert.equal(await second.locator('p').evaluate(el=>getComputedStyle(el).textDecorationLine),'line-through');
    await second.getByRole('checkbox',{name:'恢复为待办'}).click();
    await second.getByRole('checkbox',{name:'标记完成'}).waitFor();
    await second.getByRole('button',{name:'删除便签'}).click();
    await second.getByRole('button',{name:'确认删除'}).click();
    await second.waitFor({state:'detached'});
    await add(company,'确认周一交货时间');
    await add(company,'补全客户联系方式');
    await company.locator('.daily-card').filter({hasText:'补全客户联系方式'}).getByRole('checkbox').click();
    await company.locator('.daily-done summary').waitFor();
    await page.getByRole('button',{name:'前一天',exact:true}).click();
    await home.getByText('这天还没有待办。',{exact:true}).waitFor();
    await page.getByLabel('跳到最近记录',{exact:true}).selectOption('2026-12-19');
    await home.getByText('检查明早随身文件',{exact:true}).waitFor();
    await page.reload();
    await logo.click();
    await home.getByText('检查明早随身文件',{exact:true}).waitFor();
    assert.equal(await company.locator('.is-pinned').count(),1);
    assert.equal(await page.locator('.daily-heading').count(),0);
    assert.equal(await page.locator('.daily-date-strip').getByRole('button',{name:'今天',exact:true}).count(),1);
    assert.notEqual(await company.evaluate(el=>getComputedStyle(el).backgroundColor),await home.evaluate(el=>getComputedStyle(el).backgroundColor));
    for (const region of [company, home]) {
      const lane = await region.boundingBox(), emblem = await region.locator('.daily-lane-icon').boundingBox();
      assert.ok(Math.abs(emblem.x+emblem.width/2-lane.x-.5)<.75 && Math.abs(emblem.y+emblem.height/2-lane.y-.5)<.75,
        'the icon center coincides with the upper left border junction');
      const composer = region.locator('.daily-compose textarea');
      await composer.focus();
      assert.equal(await composer.evaluate(el=>getComputedStyle(el).outlineColor),
        await region.locator('.daily-lane-icon').evaluate(el=>getComputedStyle(el).color));
      assert.deepEqual(await composer.evaluate(el=>{const s=getComputedStyle(el);return [s.outlineWidth,s.outlineOffset];}), ['2px','2px']);
    }
    const leftLane=await company.boundingBox(), innerBadge=await home.locator('.daily-lane-icon').boundingBox();
    assert.ok(innerBadge.x-leftLane.x-leftLane.width>=9,'the home badge clears the work lane');
    const combo=()=>page.locator('.daily-lane').evaluateAll(nodes=>nodes.map(el=>el.dataset.tone).sort().join('/'));
    const currentCombo=await combo();
    await page.getByRole('button',{name:'后一天',exact:true}).click();
    await company.waitFor();
    assert.notEqual(await combo(),currentCombo);
    await page.getByRole('button',{name:'今天',exact:true}).click();
    await company.waitFor();
    assert.equal(await combo(),currentCombo);
    if(process.env.CHIMON_DAILY_SCREENSHOT)await page.screenshot({path:process.env.CHIMON_DAILY_SCREENSHOT});
    const language=page.locator('.language-switcher select');
    assert.equal(await page.locator('.top .language-switcher select').count(),1);
    assert.equal(await language.locator('option').count(),9);
    await language.focus();
    await page.keyboard.press('Space');
    assert.equal(await language.evaluate(el=>el.matches(':open')),true);
    assert.equal(await language.evaluate(el=>getComputedStyle(el,'::picker(select)').backgroundColor),'rgb(33, 28, 38)');
    if(process.env.CHIMON_PICKER_SCREENSHOT)await page.screenshot({path:process.env.CHIMON_PICKER_SCREENSHOT});
    await page.keyboard.press('Escape');
    assert.equal(await language.evaluate(el=>el.matches(':open')),false);
    for(const [code,title,note,dir] of [
      ['en','Outreach desk','Notes','ltr'],['pt','Central de prospecção','Notas','ltr'],
      ['es-ES','Área de prospección','Notas','ltr'],['es-419','Área de prospección','Notas','ltr'],
      ['ru','Рабочая область рассылок','Заметки','ltr'], ['ur-PK','تعارفی ای میل ڈیسک','نوٹس','rtl'],
      ['kk-KZ','Таныстыру хаттары','Жазбалар','ltr'],['ar-AE','مساحة رسائل التعريف','الملاحظات','rtl'],
    ]) {
      await language.selectOption(code);
      assert.equal(await page.locator('#daily-title').textContent(),note);
      assert.equal(await page.locator('html').getAttribute('lang'),code);
      assert.equal(await page.locator('html').getAttribute('dir'),dir);
      assert.ok((await page.title()).startsWith(title));
      assert.equal(await page.getByText('检查明早随身文件',{exact:true}).count(),1);
    }
    await page.reload();
    assert.equal(await language.inputValue(),'ar-AE');
    await language.selectOption('zh-CN');
    const art=page.locator('.workspace-backdrop .outreach-mark');
    assert.equal(await art.getAttribute('viewBox'),'0 0 425 225');
    const mark=await art.boundingBox();
    assert.ok(mark.width>700 && Math.abs(mark.width/mark.height-425/225)<.002);
    await page.evaluate(()=>{ document.body.style.minHeight='1800px'; window.scrollTo(0,280); });
    assert.ok(await page.evaluate(()=>scrollY)>0);
    assert.equal((await art.boundingBox()).y,mark.y,'background should stay fixed while the page scrolls');
    await page.evaluate(()=>{window.scrollTo(0,0);document.body.style.removeProperty('min-height');});
    const bilingual=await language.locator('option').evaluateAll(items=>items.slice(1).every(item=>item.textContent.includes('（')&&getComputedStyle(item).direction==='ltr'));
    assert.equal(bilingual,true);
    const light=page.getByRole('button',{name:'切换到浅色模式'});
    await light.click();
    assert.equal(await page.locator('html').getAttribute('data-theme'),'light');
    assert.equal(await page.locator('html').evaluate(el=>getComputedStyle(el).backgroundColor),'rgb(240, 233, 231)');
    await page.waitForFunction(()=>getComputedStyle(document.querySelector('.hero .primary')).backgroundColor==='rgb(138, 65, 97)');
    if(process.env.CHIMON_LIGHT_PREVIEW)await page.screenshot({path:process.env.CHIMON_LIGHT_PREVIEW});
    await page.reload();
    assert.equal(await page.locator('html').getAttribute('data-theme'),'light');
    await page.getByRole('button',{name:'切换到深色模式'}).click();
    assert.equal(await page.locator('html').getAttribute('data-theme'),'dark');
    const globe=await art.locator('.route-globe').boundingBox();
    assert.ok(Math.abs(globe.width-globe.height)<.5,'the visible globe is circular');
    if(process.env.CHIMON_HERO_PREVIEW)await page.locator('.hero').screenshot({path:process.env.CHIMON_HERO_PREVIEW});
    assert.equal(await art.locator('.route-plane').evaluate(el=>getComputedStyle(el).animationDuration),'17s');
    await page.emulateMedia({reducedMotion:'reduce'});
    assert.equal(await art.locator('.route-plane').evaluate(el=>getComputedStyle(el).animationName),'none');
    await logo.click();
    await page.setViewportSize({width:390,height:810});
    assert.equal(await hint.isVisible(),true);
    assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),'narrow viewport overflows');
    assert.deepEqual(errors,[]);
    console.log('PASS: note workflows, compact layout, nine locales, persistence, RTL, original route proportions, and reduced motion.');
  }finally{await browser.close();server.closeAllConnections();server.close();}
})().catch(e=>{console.error(e);server.close();process.exitCode=1;});
