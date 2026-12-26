const assert=require('node:assert/strict');
const fs=require('node:fs');
const http=require('node:http');
const path=require('node:path');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');
const root=path.resolve(__dirname,'../dist');
const server=http.createServer((req,res)=>{const u=new URL(req.url,'http://localhost');const file=path.join(root,u.pathname==='/'?'index.html':u.pathname);if(!file.startsWith(root+path.sep)||!fs.existsSync(file)){res.writeHead(404);return res.end()}res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':file.endsWith('.css')?'text/css':'text/html');fs.createReadStream(file).pipe(res);});
(async()=>{
 await new Promise(ok=>server.listen(0,'127.0.0.1',ok));
 const browser=await chromium.launch({channel:'msedge',headless:true,chromiumSandbox:true});
 try{
  const page=await browser.newPage({viewport:{width:1090,height:710}});
  await page.addInitScript(()=>{
   window.isTauri=true;let n=0;window.qaCreative=[];
   const example=Object.fromEntries(['fill','scan','image','video','text','tts'].map(role=>[role,{baseUrl:'',model:'',hasKey:false,...(role==='image'?{mode:'generations'}:{})}]));
   const outreach={baseUrl:'https://gateway.example.test/v1',model:'',keySaved:false,reasoning:'xhigh',bridgeStatus:'disconnected'};
   window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
   window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback(){return ++n},unregisterCallback(){},async invoke(command,arg={}){
    if(command==='plugin:event|listen')return ++n;
    if(command==='jobs')return [];
    if(command==='settings')return {...outreach};
    if(command==='save_key'){outreach.keySaved=!!arg.apiKey;return null}
    if(command==='save_model'){outreach.model=arg.model;return null}
    if(command==='list_models'||command==='test_model'){
     if(command==='test_model'&&arg.connectionOnly!==true)throw Error('outreach must use the shared connectivity check');
     const action=command==='list_models'?'list':'test';window.qaCreative.push(['check',{kind:'outreach',action}]);return action==='list'?['fixture-outreach']:true;
    }
    if(command==='quote_model_settings'){
     if(arg.config){const {key,...rest}=arg.config;example[arg.kind]={...rest, keySaved:key===undefined?example[arg.kind].keySaved:!!key}}
     return {...example[arg.kind]};
    }
    if(command==='quote_model_connection'){
     window.qaCreative.push(['check',arg]);return arg.action==='list'?['fixture-'+arg.kind]:true;
    }
    if(command==='quote_number_settings')return {prefix:'CMZY',next:42};
    if(command==='quote_autosave_settings')return 3;
    if(command==='creative_settings')return {folder:'D:\test\creative',ffmpeg:null};
    if(command==='creative_open')window.qaCreative.push(['window',arg.image]);
    if(command==='creative_providers'){
     if(arg.check){window.qaCreative.push(['check',arg.check]);return arg.check.action==='list'?['fixture-'+arg.check.kind]:true}
     if(arg.patch){
      window.qaCreative.push(['models',structuredClone(arg.patch)]);
      for(const [role,{apiKey,...rest}] of Object.entries(arg.patch))example[role]={...rest,hasKey:apiKey===undefined?example[role].hasKey:!!apiKey};
     }
     return structuredClone(example);
    }
    return null;
   }};
  });
  await page.goto('http://127.0.0.1:'+server.address().port);
  await page.getByRole('button',{name:'生图工作台',exact:true}).click();
  await page.getByRole('button',{name:'打开生图工作台'}).click();
  await page.getByRole('button',{name:'视频工作台',exact:true}).click();
  await page.getByRole('button',{name:'打开制作画布'}).click();
  await page.getByRole('button',{name:'连接与设置',exact:true}).click();
  const group=page.getByRole('button',{name:'模型连接',exact:true});
  assert.equal(await group.getAttribute('aria-expanded'),'false');
  await group.click();
  assert.equal(await page.locator('input[type=password]').count(),0);
  const cases=[['outreach','开发信模型'],['fill','询盘 AI 填充'],['scan','图片文字扫描'],['image','生图 API'],['video','视频 API'],['text','编剧与分镜 API'],['tts','配音 API']];
  for(const [role,name] of cases){
   const panel=page.locator('.settings-model-item').filter({has:page.getByRole('button',{name,exact:true})});
   await panel.getByRole('button',{name,exact:true}).click();
   await panel.getByRole('button',{name:'测试连接'}).click();
   await panel.getByRole('alert').getByText('请先保存 API Key。').waitFor();
   assert.equal(await panel.getByLabel('服务地址').inputValue(),'https://gateway.example.test/v1');
   if(role==='outreach')assert.equal(await panel.getByLabel('服务地址').getAttribute('readonly'),'');
   await panel.getByLabel('API Key',{exact:true}).fill(role+'-test-key');
   await panel.getByRole('button',{name:'保存 Key',exact:true}).click();
   await panel.getByText('连接与 Key 已保存。').waitFor();
   assert.equal(await panel.getByLabel('API Key',{exact:true}).inputValue(),'');
   await panel.getByRole('button',{name:'刷新模型列表'}).click();
   await panel.getByLabel('选择模型').selectOption('fixture-'+role);
   await panel.getByRole('button',{name:'测试连接'}).click();
   await panel.getByRole('alert').getByText('先保存模型，再测试连接。').waitFor();
   await panel.getByRole('button',{name:'保存模型'}).click();
   await panel.getByRole('button',{name:'测试连接'}).click();
   await panel.getByText('连接成功：服务可以识别已保存的模型。').waitFor();
  }
  const calls=await page.evaluate(()=>window.qaCreative);
  assert.deepEqual(calls.slice(0,2),[['window',true],['window',false]]);
  assert.deepEqual(calls.filter(([type,value])=>type==='models'&&Object.values(value)[0].apiKey).map(([,value])=>[Object.keys(value)[0],Object.values(value)[0].apiKey]),cases.slice(3).map(([role])=>[role,role+'-test-key']));
  assert.deepEqual(calls.filter(([type])=>type==='check').map(([,value])=>[value.kind,value.action]),cases.flatMap(([role])=>[[role,'list'],[role,'test']]));
  console.log('PASS: all seven model cards share the same saved-Key and model workflow; no incomplete settings are probed.');
 }finally{await browser.close();server.closeAllConnections();server.close();}
})().catch(e=>{console.error(e);server.closeAllConnections();server.close();process.exitCode=1});
