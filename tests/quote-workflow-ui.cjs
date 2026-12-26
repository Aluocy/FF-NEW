// CHIMON_PLAYWRIGHT can point to the app's bundled Playwright module.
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
  await new Promise(r=>server.listen(0,'127.0.0.1',r));
  const browser=await chromium.launch({channel:'msedge',headless:true,chromiumSandbox:true});
  try{
    const page=await browser.newPage({viewport:{width:1370,height:970}});
    const errors=[];page.on('pageerror',err=>errors.push(err.message));
    await page.addInitScript(()=>{
      const records=[],history=[],calls=[],handlers=new Map(),prefs=new Map();let seq=0;
      const user={id:1,username:'Test User',isAdmin:true,isSupervisor:false,active:true};
      window.isTauri=true;
      window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:(event)=>handlers.delete(event)};
      window.qa={records,history,calls,close:()=>handlers.get('tauri://close-requested')?.({event:'tauri://close-requested',payload:null,id:1})};
      let handler,handlerId=0;
      window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}}, transformCallback(cb){handler=cb;return ++handlerId},unregisterCallback(){},async invoke(cmd,arg={}){
        if(cmd==='plugin:event|listen'){handlers.set(arg.event,handler);return 1}
        if(cmd==='plugin:window|get_all_windows')return ['main'];
        if(cmd==='plugin:window|close'){if(handlers.has('tauri://close-requested'))throw Error('stale close listener');calls.push(cmd);return null}
        if(cmd.startsWith('plugin:'))return null;
        if(cmd==='finish_desktop_close'){calls.push(cmd);if(window.qa.legacy)throw 'Command finish_desktop_close not found';return null}
        if(cmd==='jobs')return window.qa.jobs||[];
        if(cmd==='job_detail')return {job:window.qa.jobs[0],companies:[],matched:0,offset:arg.offset,roundOverview:{rounds:[]}};
        if(cmd==='storage_locations')return {home:'C:\\QA\\Workspace',jc:'C:\\QA\\Workspace\\JC\\Long-Path-Example-For-A-Readable-Business-Archive'};
        if(cmd==='settings')return {testVersion:true,keySaved:false,baseUrl:'',model:'',reasoning:'',bridgeStatus:'disconnected',bridgeVersion:'',concurrency:1,lookupProtection:{enabled:true,threshold:3},backgroundRunEnabled:false,keepAwakeStatus:'idle'};
        if(cmd!=='quote_api')return null;
        const {action,args:a={}}=arg;calls.push(action);
        switch(action){
          case'boot':return {token:'test',user};case'me':return user;case'recovery':return null;
          case'pref':if(Object.hasOwn(a,'value'))prefs.set(a.key,JSON.parse(JSON.stringify(a.value)));return structuredClone(prefs.get(a.key)??null);
          case'reserve_number':return 'CMZY'+String(++seq).padStart(8,'0');
          case'list':return structuredClone(records);
          case'get':return structuredClone(records.find(d=>d.id===a.id));
          case'save':{
            await new Promise(r=>setTimeout(r,75));
            const d=structuredClone(a.inquiry),prior=records.find(x=>x.id===d.id);
            if(prior&&prior.editSequence!==d.editSequence)throw Error('stale draft');
            d.id||=seq;d.owner=1;d.ownerName=user.username;d.revision+=a.checkpoint?1:0;
            d.editSequence=(d.editSequence||0)+1;d.draftPending=!a.checkpoint;
            if(d.workflow?.replyTemplate){
              const now=Date.UTC(2026,11,23,0,0,d.editSequence);
              const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
              let changed=!same(d.sections.reply,prior?.sections.reply);
              d.workflow.replySavedAt=changed?now:prior?.workflow?.replySavedAt;
              for(const row of d.workflow.replies||[]){
                const old=prior?.workflow?.replies?.find(r=>r.id===row.id);
                if(same(old?.block,row.block))row.savedAt=old.savedAt;
                else{row.savedAt=now;changed=true;}
              }
              if(changed)(d.workflow.order??={}).reply=now+Date.now();
            }
            if(prior)records[records.indexOf(prior)]=d;else records.push(d);
            if(a.checkpoint)history.unshift({revision:d.revision,actor:user.username,created:Date.now()/1000});
            return structuredClone(d);
          }
          case'history':return {versions:structuredClone(history),reviews:[]};
          case'float_flush_request':if(window.qa.legacy)throw '未知询盘操作';return [];
          case'float_show':return true;
          case'ai_scan':case'ai_fill':return {needsModel:true};
          default:return null;
        }
      }};
    });
    await page.goto('http://127.0.0.1:'+server.address().port);
    await page.emulateMedia({reducedMotion:'reduce'});
    const route=page.locator('.workspace-backdrop .near-outer');
    assert.equal(await route.evaluate(el=>getComputedStyle(el).strokeDasharray.split(',').length),4,'the main route has a repeating long and short dash pattern');
    const dash=await route.evaluate(el=>getComputedStyle(el).strokeDashoffset);
    await page.waitForFunction(before=>getComputedStyle(document.querySelector('.workspace-backdrop .near-outer')).strokeDashoffset!==before,dash);
    const flight=page.locator('.workspace-backdrop .orbit-aircraft');
    const plane=await flight.getAttribute('transform');
    await page.waitForFunction(before=>document.querySelector('.workspace-backdrop .orbit-aircraft').getAttribute('transform')!==before,plane);
    const trigger=page.locator('.workspace-globe');
    const point=await trigger.evaluate(el=>{
      const b=el.getBoundingClientRect();
      for(let dy=.5;dy<.94;dy+=.037)for(let dx=.1;dx<.9;dx+=.04){
        const x=Math.round(b.x+b.width*dx),y=Math.round(b.y+b.height*dy);
        if(el.contains(document.elementFromPoint(x,y)))return {x,y};
      }
      return null;
    });
    assert.ok(point,'a visible point of the globe must accept the mouse');
    const position=await trigger.boundingBox();
    await page.mouse.move(point.x,point.y);await page.mouse.down();
    assert.deepEqual(await trigger.boundingBox(),position,'mouse down must not move the sphere');
    assert.equal(await page.locator('.globe-dialog').count(),0);
    await page.mouse.up();
    const enlarged=page.locator('.globe-dialog canvas');
    await enlarged.waitFor();
    await page.waitForFunction(()=>document.querySelector('.globe-dialog canvas').width>300);
    await page.waitForFunction(()=>performance.getEntriesByType('resource').some(e=>e.name.includes('/assets/globeCountries-')));
    const zoom=page.getByRole('group',{name:'地球仪缩放'});
    const waitForZoom=percent=>zoom.locator('output').filter({hasText:new RegExp('^'+percent+'%$')}).waitFor();
    await waitForZoom(50);
    assert.ok(await enlarged.evaluate(el=>{
      const ctx=el.getContext('2d');
      return ctx.getImageData(el.width*.5,el.height*.5,1,1).data[3]===255&&ctx.getImageData(el.width*.8,el.height*.5,1,1).data[3]===0;
    }),'the opening canvas should be drawn at 50%, with no full-size sphere');
    for(let i=0;i<3;i++)await page.keyboard.press('Control+=');
    await waitForZoom(100);
    const initial=await enlarged.boundingBox();
    assert.ok(initial.width>page.viewportSize().width*.95,'the panorama should use almost the full window width');
    const france=await enlarged.evaluate(el=>{
      const b=el.getBoundingClientRect(),r=b.width/2,p=Math.PI/180,l=2*p,g=46.5*p;
      const x=Math.cos(g)*Math.sin(l-22*p),z=Math.cos(g)*Math.cos(l-22*p);
      const y=Math.sin(g)*Math.cos(18*p)-z*Math.sin(18*p);
      return {x:b.x+r+x*r,y:b.y+r-y*r};
    });
    const marker=page.locator('.globe-country-label.is-active');
    const selectFrance=async(center,step)=>{
      for(const [x,y] of [[0,0],[1,0],[-1,0],[2,0],[-2,0],[0,1],[0,-1],[2,1],[-2,1],[2,-1],[-2,-1]]){
        const point={x:center.x+x*step,y:center.y+y*step};
        await page.mouse.move(point.x,point.y);
        await page.waitForTimeout(55);
        if(await marker.textContent({timeout:100}).catch(()=>null)==='法国')return point;
      }
      if(process.env.CHIMON_UI_EVIDENCE)await page.screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'globe-hover-debug.png')});
      await marker.getByText('法国',{exact:true}).waitFor({timeout:2000});
      return center;
    };
    const franceHit=await selectFrance(france,initial.width*.018);
    await marker.getByText('法国',{exact:true}).waitFor();
    assert.ok(await page.locator('.globe-country-label:not(.is-active)').count()>=1);
    const countryLanguage=page.getByRole('combobox',{name:'国家名称语言'});
    await countryLanguage.hover();
    await countryLanguage.selectOption('ja');
    await marker.getByText('フランス',{exact:true}).waitFor();
    assert.equal(await page.locator('html').getAttribute('lang'),'zh-CN');
    assert.equal(await page.evaluate(()=>localStorage.getItem('chimon.globe.names-language')),'ja');
    if(process.env.CHIMON_UI_EVIDENCE)await page.locator('.globe-overlay').screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'globe-country-language.png')});
    await countryLanguage.selectOption('');
    await page.mouse.move(franceHit.x,franceHit.y);
    await page.mouse.wheel(0,-100);
    await waitForZoom(125);
    const cx=initial.x+initial.width/2,cy=initial.y+initial.height/2;
    await selectFrance({x:cx+(franceHit.x-cx)*1.25,y:cy+(franceHit.y-cy)*1.25},initial.width*.018);
    await page.mouse.wheel(0,100);
    await waitForZoom(100);
    await zoom.getByRole('button',{name:'缩小',exact:true}).click();
    await waitForZoom(80);
    await page.mouse.move(initial.x+initial.width*.10,initial.y+initial.height*.53);
    await marker.waitFor({state:'detached'});
    await page.keyboard.press('Control+=');
    await waitForZoom(100);
    const frame=await enlarged.evaluate(el=>el.toDataURL());
    const bounds=await enlarged.boundingBox();
    await page.mouse.move(bounds.x+bounds.width/2,bounds.y+bounds.height/2);
    await page.mouse.down();await page.mouse.move(bounds.x+bounds.width*.65,bounds.y+bounds.height*.69,{steps:6});await page.mouse.up();
    await page.waitForFunction(before=>document.querySelector('.globe-dialog canvas').toDataURL()!==before,frame);
    const unzoomed=await enlarged.evaluate(el=>el.toDataURL());
    await page.mouse.wheel(0,-100);
    await waitForZoom(125);
    await page.waitForFunction(before=>document.querySelector('.globe-dialog canvas').toDataURL()!==before,unzoomed);
    await page.keyboard.press('Control+=');
    await waitForZoom(160);
    await zoom.getByRole('button',{name:'放大',exact:true}).click();
    await waitForZoom(200);
    if(process.env.CHIMON_UI_EVIDENCE)await page.locator('.globe-overlay').screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'globe-zoom.png')});
    await page.keyboard.press('Control+-');
    await waitForZoom(160);
    await zoom.getByRole('button',{name:'缩小',exact:true}).click();
    await waitForZoom(125);
    await page.mouse.move(bounds.x+bounds.width/2,bounds.y+bounds.height/2);
    await page.mouse.wheel(0,100);
    await waitForZoom(100);
    await page.keyboard.press('Escape');
    const compact=trigger.locator('canvas');
    for(let i=0;i<2;i++){
      const sphereFrame=await compact.evaluate(el=>el.toDataURL());
      await page.waitForFunction(before=>document.querySelector('.workspace-globe canvas').toDataURL()!==before,sphereFrame);
    }
    const panelPoint=await trigger.evaluate(el=>{
      const b=el.getBoundingClientRect();
      for(let dy=.08;dy<.93;dy+=.03)for(let dx=.12;dx<.88;dx+=.03){
        if(Math.hypot(dx-.5,dy-.5)>.46)continue;
        const x=b.x+dx*b.width,y=b.y+dy*b.height;
        if(document.elementFromPoint(x,y)?.matches('.hero,.empty-card'))return {x,y};
      }
      return null;
    });
    assert.ok(panelPoint,'the developer workspace must have a panel covering part of the visible globe');
    await page.mouse.click(panelPoint.x,panelPoint.y);
    assert.equal(await enlarged.count(),0,'a foreground card owns its padding even when the globe shows through it');
    await page.locator('.hero').getByRole('button',{name:'导入工作簿',exact:true}).click();
    const importDialog=page.getByRole('dialog',{name:'导入工作簿'});
    await importDialog.waitFor();
    assert.equal(await enlarged.count(),0);
    await importDialog.getByRole('button',{name:'关闭'}).click();
    await page.evaluate(()=>{window.qa.jobs=[{id:42,name:'QA Workbook.xlsx',status:'paused',total:1068,rows:1068,done:995,missing:0,review:0,working:0,skipped:0,runMode:'normal',runSource:'all'}]});
    await page.getByRole('button',{name:'开发信工作台',exact:true}).click();
    const workbook=page.locator('.section-top').filter({hasText:'QA Workbook'});
    await workbook.waitFor();
    for(const viewport of [{width:1370,height:720},{width:1600,height:820}]){
      await page.setViewportSize(viewport);
      await page.evaluate(()=>window.scrollTo(0,0));
      const points=await workbook.evaluate(row=>{
        const r=row.getBoundingClientRect(),g=document.querySelector('.workspace-globe').getBoundingClientRect();
        for(let x=Math.min(r.right,g.x+g.width*.74)-6;x>Math.max(r.left,g.x+g.width*.27);x-=7){
          const top=r.top-5,mid=r.y+r.height/2,bottom=r.bottom+4;
          if(document.elementFromPoint(x,mid)!==row)continue;
          if([top,mid,bottom].some(y=>Math.hypot((x-g.x)/g.width-.5,(y-g.y)/g.height-.5)>=.49))continue;
          return {titleGap:{x,y:mid},above:{x,y:top},below:{x,y:bottom},outside:{x:g.right-3,y:g.top+3}};
        }
        return null;
      });
      assert.ok(points,`the red area must hit the title row over the globe at ${viewport.width}×${viewport.height}`);
      for(const [kind,p] of Object.entries(points)){
        await page.mouse.click(p.x,p.y);
        if(kind==='outside')assert.equal(await enlarged.count(),0,'the corner outside the circular globe is not clickable');
        else{
          await enlarged.waitFor({timeout:3000}).catch(()=>assert.fail(`${kind} must open the globe at ${viewport.width}×${viewport.height}`));
          await page.keyboard.press('Escape');
        }
      }
      const {x,y}=points.titleGap;
      await page.mouse.move(x,y);await page.mouse.down();await page.mouse.move(x+24,y);await page.mouse.up();
      assert.equal(await enlarged.count(),0,'dragging across the background must not open a dialog');
    }
    await page.setViewportSize({width:1370,height:720});
    await page.getByRole('button',{name:'连接与设置',exact:true}).click();
    await page.getByRole('button',{name:'浏览器扩展',exact:true}).click();
    const settingsPadding=await page.locator('.settings-card').filter({hasText:'使用所选浏览器'}).evaluate(card=>{
      const b=card.getBoundingClientRect(),g=document.querySelector('.workspace-globe').getBoundingClientRect();
      const y=b.bottom-7;
      for(let x=b.right-8;x>Math.max(g.left,b.left);x-=6){
        if(Math.hypot((x-g.left)/g.width-.5,(y-g.top)/g.height-.5)<.5&&document.elementFromPoint(x,y)===card)return {x,y};
      }
      return null;
    });
    assert.ok(settingsPadding,'the settings card test must click its padding over the globe');
    await page.mouse.click(settingsPadding.x,settingsPadding.y);
    assert.equal(await enlarged.count(),0,'settings padding must not open the globe');
    await page.locator('.top').getByRole('button',{name:'放大地球仪'}).click();
    await enlarged.waitFor();
    await page.keyboard.press('Escape');
    assert.ok(await page.locator('.top').getByRole('button',{name:'放大地球仪'}).evaluate(el=>el===document.activeElement),'closing returns focus to the button that opened it');
    await page.setViewportSize({width:1370,height:970});
    await page.getByRole('button',{name:'开发信工作台',exact:true}).click();
    await page.getByRole('button',{name:'切换到浅色模式'}).click();
    const hasGlobeTheme=({selector,light})=>{
      const c=document.querySelector(selector);
      if(!c?.width||!c?.getContext('2d'))return false;
      const rgba=c.getContext('2d').getImageData(Math.round(c.width*.42),Math.round(c.height*.42),5,5).data;
      const luminance=rgba.filter((_,i)=>i%4!==3).reduce((sum,value)=>sum+value,0)/75;
      return light?luminance>180:luminance>0&&luminance<100;
    };
    await page.waitForFunction(hasGlobeTheme,{selector:'.workspace-globe canvas',light:true});
    if(process.env.CHIMON_UI_EVIDENCE)await page.screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'route-backdrop-light.png')});
    await trigger.press('Enter');
    await page.waitForFunction(hasGlobeTheme,{selector:'.globe-dialog canvas',light:true});
    assert.ok(await page.locator('.globe-overlay').evaluate(el=>el.classList.contains('globe-light')));
    if(process.env.CHIMON_UI_EVIDENCE)await page.locator('.globe-dialog').screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'light-globe.png')});
    await page.keyboard.press('Escape');
    await page.getByRole('button',{name:'切换到深色模式'}).click();
    await page.waitForFunction(hasGlobeTheme,{selector:'.workspace-globe canvas',light:false});
    if(process.env.CHIMON_UI_EVIDENCE)await page.screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'route-backdrop-dark.png')});
    await page.getByRole('button',{name:'询盘与报价',exact:true}).click();
    await page.getByRole('button',{name:'模板管理',exact:true}).click();
    for(let i=0;i<6;i++){
      await page.getByRole('button',{name:'添加模板',exact:true}).click();
      await page.getByLabel('模板名称').last().fill('Template '+i);
    }
    await page.getByLabel('贸易条款或关键词（逗号分隔）').first().fill('EXW');
    await page.getByRole('textbox',{name:'模板正文',exact:true}).last().evaluate(el=>{
      el.focus();const data=new DataTransfer();
      const range=document.createRange();range.selectNodeContents(el);getSelection().removeAllRanges();getSelection().addRange(range);
      data.setData('text/html','<p>Dear {name}</p><p><strong><u>Cargo details:</u></strong> {{goods}}</p>');
      el.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:data}));
    });
    await page.getByRole('button',{name:'保存设置',exact:true}).click();
    await page.getByText('模板已保存',{exact:true}).waitFor();
    await page.getByRole('button',{name:'询盘台账',exact:true}).click();
    await page.getByRole('button',{name:'新建询盘',exact:true}).click();
    await page.getByLabel('客户名称',{exact:true}).fill('Prachi');
    const original=page.getByRole('textbox',{name:'客户询盘原文',exact:true});
    await original.evaluate(async el=>{
      el.focus();const d=new DataTransfer();
      d.setData('text/html','<p>FOB Qingdao</p><p><br></p><table><tr><td>250 KG</td></tr></table><img src="file:///word/temp/image.png">');
      d.setData('text/plain','FOB Qingdao\n250 KG');
      const canvas=document.createElement('canvas');canvas.width=2;canvas.height=2;
      const context=canvas.getContext('2d');context.fillStyle='#c88baf';context.fillRect(0,0,2,2);
      const blob=await new Promise(done=>canvas.toBlob(done,'image/png'));
      d.items.add(new File([blob],'word-image.png',{type:'image/png'}));
      el.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:d}));
    });
    await original.locator('img[src^="data:image/"]').waitFor();
    assert.equal(await original.locator('table').count(),1);
    await page.getByRole('button',{name:'更多清除选项',exact:true}).click();
    await page.getByRole('button',{name:'清除空段落和空行',exact:true}).click();
    assert.equal(await original.locator('p').evaluateAll(nodes=>nodes.filter(p=>!p.textContent.trim()&&!p.querySelector('img,table,hr')).length),0);
    await page.getByRole('button',{name:'文字扫描',exact:true}).click();
    await page.getByRole('dialog',{name:'需要连接模型',exact:true}).waitFor();
    await page.getByRole('dialog').getByRole('button',{name:'关闭',exact:true}).click();
    await page.getByRole('button',{name:'返回台账',exact:true}).click();
    await page.getByRole('button',{name:/FOB Qingdao/}).waitFor();
    assert.deepEqual(await page.evaluate(()=>[window.qa.records[0].title,window.qa.records[0].revision]),['FOB Qingdao',0]);
    await page.locator('.quote-record').click();
    await page.getByRole('button',{name:'查看版本与审核记录',exact:true}).click();
    await page.getByRole('button',{name:'保存并更新',exact:true}).click();
    await page.getByRole('button',{name:/版本 1 · Test User/}).waitFor();
    const historyReads=await page.evaluate(()=>window.qa.calls.filter(action=>action==='history').length);
    await page.getByRole('button',{name:'重新载入最新内容',exact:true}).click();
    await page.waitForFunction(n=>window.qa.calls.filter(action=>action==='history').length>n,historyReads);
    await page.getByRole('button',{name:/版本 1 · Test User/}).waitFor();
    await page.locator('[data-panel="goods"] .quote-stage-toggle').click();
    await page.getByRole('textbox',{name:'货物信息',exact:true}).fill('EXW Shanghai 250 kg');
    const cargo=page.getByRole('textbox',{name:'货物信息',exact:true});
    await cargo.fill('FOB BEIJING - LHE//525KGS//2PLTS//2.9CBM');
    const density=page.locator('[data-panel="goods"]').getByRole('button',{name:'算密度',exact:true});
    await density.click();
    assert.equal(await cargo.innerText(),'FOB BEIJING - LHE//525KGS//2PLTS//2.9CBM(1:181)');
    await density.click();
    assert.equal(await cargo.innerText(),'FOB BEIJING - LHE//525KGS//2PLTS//2.9CBM(1:181)');
    await cargo.fill('EXW Shanghai 250 kg');
    assert.equal(await page.locator('[data-panel="airPreRates"], [data-panel="truckRates"], [data-panel="airRates"]').count(),0);
    const business=page.locator('[data-panel="business"]');
    await business.locator('.quote-stage-toggle').click();
    await business.getByRole('textbox',{name:'商务回复',exact:true}).fill('Commercial response');
    await business.getByRole('button',{name:'添加方案',exact:true}).click();
    await business.getByLabel('供应商 / 车队').fill('Supplier A');
    await page.locator('[data-panel="truck"] .quote-stage-toggle').click();
    await page.getByRole('textbox',{name:'卡车回复',exact:true}).fill('Truck 1');
    await page.getByRole('button',{name:'返回台账',exact:true}).click();
    await page.getByRole('button',{name:/FOB Qingdao/}).waitFor();
    assert.deepEqual(await page.evaluate(()=>{
      const {records,calls,history}=window.qa;const d=records[0];return [d.title,d.revision,d.sections.businessAsk.text,d.sections.truckAsk.text,calls.includes('float_flush_request'),history.length];
    }),['FOB Qingdao',1,'EXW Shanghai 250 kg','250 kg',true,1]);
    assert.deepEqual(await page.locator('.quote-stage-short').allTextContents(),['明细','原文','货物','问商务','商务回复','问卡车','卡车回复','客户回复']);
    assert.equal(await page.evaluate(()=>window.qa.records[0].rates[0].supplier),'Supplier A');
    const assertStageSpacing=async()=>{
      const layout=await page.locator('.quote-record').evaluate(row=>{
        const frame=row.getBoundingClientRect();
        const dots=[...row.querySelectorAll('.quote-stage-summary .quote-stage-dot')].map(el=>el.getBoundingClientRect());
        const end=row.querySelector('.quote-stage-summary > span:last-child').getBoundingClientRect().right;
        return {rows:new Set(dots.map(dot=>Math.round(dot.top))).size,gaps:dots.slice(1).map((dot,i)=>dot.left-dots[i].left),left:dots[0].left-frame.left,right:frame.right-end};
      });
      assert.equal(layout.rows,1);
      assert.ok(Math.max(...layout.gaps)-Math.min(...layout.gaps)<1,'all stage dots should have an even horizontal rhythm');
      assert.ok(layout.left>=8&&layout.right>=8,'the stage row should leave space on both sides');
    };
    await assertStageSpacing();
    assert.deepEqual(await page.locator('.quote-record-line').evaluate(el=>[...el.children].map(child=>getComputedStyle(child).whiteSpace)),['nowrap','nowrap','nowrap']);
    if(process.env.CHIMON_UI_EVIDENCE)await page.locator('.quote-ledger').screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'compact-summary.png')});
    await page.setViewportSize({width:770,height:970});
    await assertStageSpacing();
    await page.setViewportSize({width:1370,height:970});
    await page.locator('.quote-record').click();
    assert.equal(await page.locator('.quote-stage-toggle[aria-expanded=true]').count(),1);
    assert.equal(await page.locator('[data-panel="truck"] .quote-stage-toggle').getAttribute('aria-expanded'),'true');
    await page.getByRole('textbox',{name:'卡车回复',exact:true}).fill('Truck 2');
    const replyPanel=page.locator('[data-panel="reply"]');
    await replyPanel.locator('.quote-stage-toggle').click();
    assert.equal(await replyPanel.locator('.quote-reply-summary').count(),0,'opening the section does not create a reply');
    await page.getByRole('button',{name:'新增客户报价回复',exact:true}).click();
    await page.getByRole('searchbox',{name:'搜索回复模板'}).fill('Template 5');
    const templates=page.getByRole('combobox',{name:'选择回复模板',exact:true});
    assert.equal(await templates.locator('option').filter({hasText:'Template'}).count(),1);
    await templates.selectOption({label:'Template 5'});
    const replyBox=replyPanel.getByRole('textbox',{name:'客户报价回复',exact:true});
    await replyBox.getByText('Dear Prachi',{exact:true}).waitFor();
    assert.equal(await replyBox.locator('strong u').textContent(),'Cargo details:');
    const word=replyBox.locator('strong u');
    await word.scrollIntoViewIfNeeded();
    await word.click({clickCount:2});
    await page.locator('.quote-selection-tools').waitFor({timeout:3000}).catch(async error=>{
      console.error(await replyBox.evaluate(el=>({active:document.activeElement===el,text:String(getSelection()),box:getSelection()?.rangeCount?getSelection().getRangeAt(0).getBoundingClientRect().toJSON():null,tool:document.querySelector('.quote-selection-tools')?.outerHTML})));
      throw error;
    });
    await replyBox.fill('First customer response');
    await page.getByRole('button',{name:'新增客户报价回复',exact:true}).click();
    assert.match(await templates.getAttribute('title'),/Template 0/);
    const replySummaries=replyPanel.locator('.quote-reply-summary');
    assert.equal(await replySummaries.count(),2);
    await templates.selectOption('default');
    await replyBox.fill('Second customer response');
    await page.getByRole('button',{name:'保存并更新',exact:true}).click();
    await page.waitForFunction(()=>window.qa.records[0].workflow?.replies?.[0]?.savedAt);
    const stamp=await replySummaries.locator('time').evaluateAll(nodes=>nodes.map(node=>node.dateTime));
    assert.equal(stamp.length,2);
    assert.equal(await replySummaries.first().getAttribute('aria-expanded'),'true');
    assert.equal(await replySummaries.last().getAttribute('aria-expanded'),'false');
    assert.ok((await replySummaries.first().boundingBox()).width<(await replyPanel.boundingBox()).width/2);
    await replySummaries.last().click();
    assert.match(await templates.getAttribute('title'),/Template 5/);
    await replyBox.fill('Temporary edit');
    await replyBox.fill('First customer response');
    await replySummaries.first().click();
    assert.match(await templates.getAttribute('title'),/通用模板/);
    await page.getByRole('button',{name:'返回台账',exact:true}).click();
    await page.locator('.quote-record').click();
    assert.equal(await replySummaries.first().getAttribute('aria-expanded'),'true');
    assert.equal(await replySummaries.last().getAttribute('aria-expanded'),'false');
    await page.evaluate(()=>{window.qa.legacy=true;return window.qa.close()});
    await page.waitForFunction(()=>window.qa.calls.includes('finish_desktop_close'));
    await page.waitForFunction(()=>window.qa.calls.includes('plugin:window|close'));
    assert.equal(await page.evaluate(()=>window.qa.records[0].sections.truck.text),'Truck 2');
    const savedReplies=await page.evaluate(()=>window.qa.records[0]);
    assert.equal(savedReplies.sections.reply.text,'First customer response');
    assert.equal(savedReplies.workflow.replies[0].block.text,'Second customer response');
    assert.deepEqual([savedReplies.workflow.replies[0].savedAt,savedReplies.workflow.replySavedAt].map(n=>new Date(n).toISOString()),stamp);
    await page.getByLabel('界面语言').selectOption('zh-TW');
    assert.equal(await page.locator('html').getAttribute('lang'),'zh-TW');
    await trigger.press('Enter');
    const globe=page.getByRole('dialog',{name:'地球儀',exact:true});
    await globe.waitFor();
    await page.waitForFunction(()=>performance.getEntriesByType('resource').some(e=>e.name.includes('/assets/globeCountries-')));
    await page.emulateMedia({reducedMotion:'reduce'});
    const canvas=globe.locator('canvas');
    await page.waitForFunction(()=>document.querySelector('.globe-dialog canvas')?.width>300);
    const snapshot=await canvas.evaluate(el=>el.toDataURL());
    await page.keyboard.down('ArrowRight');
    await page.waitForFunction(before=>document.querySelector('.globe-dialog canvas').toDataURL()!==before,snapshot);
    await page.keyboard.up('ArrowRight');
    await page.keyboard.press('Escape');
    assert.equal(await page.getByRole('dialog',{name:'地球儀',exact:true}).count(),0);
    await page.getByRole('button',{name:'資料保存位置',exact:true}).click();
    await page.locator('.storage-path').first().filter({hasText:'Long-Path-Example'}).waitFor();
    assert.ok(await page.locator('.storage-path').first().evaluate(el=>parseFloat(getComputedStyle(el).fontSize)>=15));
    if(process.env.CHIMON_UI_EVIDENCE)await page.locator('.storage-path').first().locator('..').screenshot({path:path.join(process.env.CHIMON_UI_EVIDENCE,'storage-path.png')});
    assert.deepEqual(errors,[]);
    const float=await browser.newPage();
    await float.addInitScript(()=>{
      const calls=[],handlers=new Map();let handler;
      const inquiry={id:42,revision:8,title:'QA',number:'CMZY00000042',sections:{business:{html:'',text:''}}};
      let active=inquiry;
      window.qa={calls,inquiry,activeText:()=>active.sections.business.text,fail:false,open:(next)=>{active=next;handlers.get('quote-float-open')?.({payload:{id:next.id}})},flush:()=>handlers.get('quote-float-flush')?.({payload:{request:'test',windows:['quote-business']}})};
      window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'quote-business'},currentWebview:{label:'quote-business'}},transformCallback(cb){handler=cb;return 1},async invoke(cmd,arg={}){
        if(cmd==='plugin:event|listen'){handlers.set(arg.event,handler);return 1}
        if(cmd!=='quote_api')return null;
        calls.push(arg.action);
        if(arg.action==='float_pending')return true;
        if(arg.action==='float_ready')return true;
        if(arg.action==='float_load')return {inquiry:structuredClone(active),section:'business',zoom:1,supportsCompact:true,supportsOpacity:true};
        if(arg.action==='float_compact')return arg.args.compact;
        if(arg.action==='float_save'){
          await new Promise(resolve=>setTimeout(resolve,75));
          if(window.qa.fail)throw Error('Synthetic disk write failed');
          if(arg.args.id!==active.id||arg.args.section!=='business')throw Error('Wrong inquiry binding');
          active.sections.business=arg.args.block;
          return structuredClone(active);
        }
      }};
    });
    await float.goto('http://127.0.0.1:'+server.address().port+'/quote-float.html?quoteFloat=business&idle=1');
    await float.getByRole('button',{name:'收成标题条'}).click();
    await float.getByRole('button',{name:'展开便笺'}).waitFor();
    assert.equal(await float.getByRole('button',{name:'编辑便笺'}).count(),0);
    await float.getByRole('button',{name:'展开便笺'}).click();
    await float.getByRole('button',{name:'复制内容'}).waitFor();
    assert.deepEqual(await float.evaluate(()=>window.qa.calls.filter(action=>action==='float_save')),[]);
    await float.locator('.quote-float-body').dispatchEvent('wheel',{deltaY:120,ctrlKey:true,bubbles:true,cancelable:true});
    assert.equal(Number(await float.locator('.quote-float').evaluate(el=>getComputedStyle(el).opacity)),.92);
    assert.equal(await float.evaluate(()=>window.qa.calls.includes('float_zoom')),false);
    const clickLowerNote=async()=>{
      const body=float.locator('.quote-float-body');
      const area=await body.boundingBox();
      await float.mouse.click(area.x+area.width*.44,area.y+area.height*.8);
      const text=float.getByRole('textbox',{name:'商务回复'});
      await text.waitFor();
      assert.ok(await text.evaluate(el=>document.activeElement===el));
    };
    await clickLowerNote();
    await float.getByRole('textbox',{name:'商务回复'}).fill('Quote saved in place');
    await float.getByRole('textbox',{name:'商务回复'}).press('Control+s');
    await float.waitForFunction(()=>window.qa.inquiry.sections.business.text==='Quote saved in place');
    await float.getByRole('button',{name:'复制内容'}).waitFor();
    assert.equal(await float.evaluate(()=>window.qa.calls.includes('float_close')),false);
    await float.getByRole('textbox',{name:'商务回复'}).fill('Quote autosave in place');
    await float.waitForFunction(()=>window.qa.inquiry.sections.business.text==='Quote autosave in place');
    assert.equal(await float.evaluate(()=>window.qa.calls.includes('float_close')),false);
    for(const [index,trigger] of ['x','escape','flush'].entries()){
      const editor=float.getByRole('textbox',{name:'商务回复'});
      await editor.fill('Quote '+trigger);
      if(trigger==='x')await float.getByRole('button',{name:'关闭便笺'}).click();
      else if(trigger==='escape')await editor.press('Escape');
      else await float.evaluate(()=>window.qa.flush());
      await float.waitForFunction(n=>window.qa.calls.filter(action=>action==='float_close').length===n,index+1);
      assert.equal(await float.evaluate(()=>window.qa.inquiry.sections.business.text),'Quote '+trigger);
    }
    await float.getByRole('textbox',{name:'商务回复'}).fill('Keep on write failure');
    const closesBeforeFailure=await float.evaluate(()=>window.qa.calls.filter(action=>action==='float_close').length);
    await float.evaluate(()=>window.qa.fail=true);
    await float.getByRole('button',{name:'关闭便笺'}).click();
    await float.getByRole('alert').filter({hasText:'Synthetic disk write failed'}).waitFor();
    assert.equal(await float.getByRole('textbox',{name:'商务回复'}).textContent(),'Keep on write failure');
    // Autosave and an explicit close can overlap; a failed write must never close the note.
    assert.equal(await float.evaluate(()=>window.qa.calls.filter(action=>action==='float_close').length),closesBeforeFailure);
    const second={id:43,title:'Second reference',number:'CMZY00000043',sections:{business:{html:'<p>Second company quote</p>',text:'Second company quote'}}};
    await float.evaluate(next=>window.qa.open(next),second);
    await float.getByText('Second company quote',{exact:true}).waitFor();
    await float.locator('.quote-rich').click();
    await float.evaluate(()=>window.qa.fail=false);
    const editor2=float.getByRole('textbox',{name:'商务回复'});
    await editor2.fill('Second quote edited');
    await editor2.press('Control+s');
    await float.waitForFunction(()=>window.qa.activeText()==='Second quote edited');
    await float.evaluate(()=>window.qa.open(window.qa.inquiry));
    await float.getByText('Quote flush',{exact:true}).waitFor();
    await float.evaluate(next=>window.qa.open(next),{...second,sections:{business:{html:'<p>Second quote edited</p>',text:'Second quote edited'}}});
    await float.getByText('Second quote edited',{exact:true}).waitFor();
    console.log('PASS: globe opens from visible background gaps and buttons but not foreground panels; panorama controls and inquiry workflow also passed.');
  }finally{await browser.close();server.closeAllConnections();server.close()}
})().catch(e=>{console.error(e);server.close();process.exitCode=1});
