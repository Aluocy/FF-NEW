const assert=require('node:assert/strict');
const fs=require('node:fs');
const http=require('node:http');
const path=require('node:path');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');
const dist=path.resolve(__dirname,'../creative/web/dist');
const requests=[];
const asset={id:'base',kind:'studio_source',width:128,height:128,createdAt:'2026-12-23T00:00:00Z'};
const result={...asset,id:'result',parentId:'base',kind:'studio_image'};
let jobs=[],assets=[asset];
const server=http.createServer(async(req,res)=>{
 const u=new URL(req.url,'http://localhost');
 if(u.pathname.startsWith('/api/image-studio')) {
  const body=[];for await(const chunk of req)body.push(chunk);
  res.setHeader('Content-Type','application/json');
  if(req.method==='GET')return res.end(JSON.stringify({assets,jobs,configured:true,canEdit:true}));
  if(u.pathname.endsWith('/upload')){
   requests.push({kind:u.searchParams.get('kind'),bytes:Buffer.concat(body)});
   return res.end(JSON.stringify({...asset,id:'mask'}));
  }
  if(req.method==='POST'){
   requests.push(JSON.parse(Buffer.concat(body)));
   jobs=[{id:'job1',state:'succeeded',result:{assetId:'result'},createdAt:asset.createdAt,prompt:'new detail'}];
   assets=[result,asset];return res.end(JSON.stringify({id:'job1'}));
  }
 }
 if(u.pathname.startsWith('/media/')){res.setHeader('Content-Type','image/svg+xml');return res.end('<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><rect width="128" height="128" fill="#175075"/></svg>');}
 const file=path.join(dist,u.pathname==='/'?'index.html':u.pathname);
 if(!file.startsWith(dist+path.sep)||!fs.existsSync(file)){res.writeHead(404);return res.end()}
 res.setHeader('Content-Type',file.endsWith('.js')?'text/javascript':file.endsWith('.css')?'text/css':'text/html');fs.createReadStream(file).pipe(res);
});
(async()=>{
 await new Promise(ok=>server.listen(0,'127.0.0.1',ok));
 const browser=await chromium.launch({channel:'msedge',headless:true,chromiumSandbox:true});
 try{
  const page=await browser.newPage({viewport:{width:1280,height:800}});const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.goto('http://127.0.0.1:'+server.address().port+'/?studio=image');
  await page.getByRole('heading',{name:'生图工作台'}).waitFor();
  await page.getByRole('button',{name:'选用',exact:true}).click();
  await page.getByRole('button',{name:'局部重绘',exact:true}).click();
  const canvas=page.locator('canvas[aria-label="局部重绘选区"]');await canvas.waitFor();
  const box=await canvas.boundingBox();await page.mouse.move(box.x+box.width*.24,box.y+box.height*.18);await page.mouse.down();await page.mouse.move(box.x+box.width*.64,box.y+box.height*.28,{steps:7});await page.mouse.up();
  assert.ok(await canvas.evaluate(el=>el.getContext('2d').getImageData(45,27,1,1).data[3]>0));
  await page.getByRole('button',{name:'撤销',exact:true}).click();
  assert.equal(await canvas.evaluate(el=>el.getContext('2d').getImageData(45,27,1,1).data[3]),0);
  await page.mouse.click(box.x+box.width*.4,box.y+box.height*.28);
  await page.getByLabel('提示词').fill('new detail');await page.getByRole('button',{name:'提交修正'}).click();
  await page.getByText('图片已保存到本机历史。').waitFor();
  assert.equal(requests[0].kind,'mask');assert.equal(requests[0].bytes.subarray(0,8).toString('hex'),'89504e470d0a1a0a');
  assert.deepEqual(requests[1],{mode:'inpaint',prompt:'new detail',size:'auto',quality:'auto',references:['base'],maskId:'mask'});
  await page.getByRole('button',{name:'看原图'}).click();assert.equal(await page.getByAltText('选中图片').getAttribute('src'),'/media/base');
  assert.deepEqual(errors,[]);
  console.log('PASS: standalone image studio, pointer mask, undo, queue submission, original/result comparison.');
 }finally{await browser.close();server.closeAllConnections();server.close();}
})().catch(e=>{console.error(e);server.closeAllConnections();server.close();process.exitCode=1});
