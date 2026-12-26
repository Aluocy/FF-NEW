const assert=require('node:assert/strict');
const {chromium}=require(process.env.CHIMON_PLAYWRIGHT||'playwright');
const fs=require('node:fs'),path=require('node:path'),http=require('node:http');
const root=path.resolve(__dirname,'../dist');
const server=http.createServer((req,res)=>{
  const file=path.join(root,new URL(req.url,'http://localhost').pathname);
  if(!file.startsWith(root+path.sep)||!fs.existsSync(file)){res.writeHead(404);res.end();return}
  res.setHeader('Content-Type',file.endsWith('.js')?'application/javascript':file.endsWith('.css')?'text/css':'text/html');
  res.end(fs.readFileSync(file));
});

(async()=>{
  await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
  const browser=await chromium.launch({channel:'msedge',headless:true,chromiumSandbox:true});
  try{
    for(const section of ['goods','business','truck']){
      const page=await browser.newPage();
      await page.addInitScript(section=>{
        const handlers=new Map(),calls=[],records=new Map();let callback,id=1,allowed=true,opening=true;
        const block=text=>({html:`<p>${text}</p>`,text});
        for(const [id,text] of [[1,'First inquiry, Guangzhou'],[2,'Second inquiry, Mumbai']])records.set(id,{id,title:text,number:'Q00'+id,sections:{[section]:block(text)}});
        window.qa={calls,read:n=>records.get(n).sections[section].text,open(n){id=n;allowed=true;opening=true;handlers.get('quote-float-open')?.({payload:{id:n}})},flush(){handlers.get('quote-float-flush')?.({payload:{request:'switch-'+id,windows:['quote-'+section]}})}};
        window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'quote-'+section}},transformCallback(fn){callback=fn;return 1},
          async invoke(cmd,arg){
            if(cmd==='plugin:event|listen'){handlers.set(arg.event,callback);return 1;}
            if(cmd!=='quote_api')return null;
            const a=arg.args;
            switch(arg.action){
              case 'float_pending':return true;
              case 'float_load':return {inquiry:structuredClone(records.get(id)),section,opening,zoom:1};
              case 'float_ready':opening=false;return true;
              case 'float_save':{
                calls.push(['begin',a.id,a.section]);
                await new Promise(resolve=>setTimeout(resolve,75));
                if(!allowed||a.id!==id||a.section!==section)throw Error('write used the wrong binding');
                if(records.get(id).sections[section].text!==a.previous.text)throw Error('stale text');
                records.get(id).sections[section]=a.block;
                calls.push(['save',id,section]);return structuredClone(records.get(id));
              }
              case 'float_close':if(a.id!==id)throw Error('wrong window closed');allowed=false;calls.push(['close',id]);break;
            }
          }};
      },section);
      await page.goto(`http://127.0.0.1:${server.address().port}/quote-float.html?quoteFloat=${section}`);
      const rich=page.locator('.quote-rich'),text=()=>rich.innerText();
      await page.getByText('Q001',{exact:true}).waitFor();
      assert.equal(await text(),'First inquiry, Guangzhou');
      const switchTo=async(from,to)=>{
        await page.evaluate(()=>window.qa.flush());
        await page.waitForFunction(from=>window.qa.calls.some(([op,id])=>op==='close'&&id===from),from);
        await page.evaluate(to=>window.qa.open(to),to);
        await page.getByText('Q00'+to,{exact:true}).waitFor();
      };
      await switchTo(1,2);
      assert.equal(await text(),'Second inquiry, Mumbai');
      await rich.click();
      await rich.fill('Unsaved second inquiry cargo for Prachi');
      await switchTo(2,1);
      assert.equal(await text(),'First inquiry, Guangzhou');
      assert.deepEqual(await page.evaluate(()=>window.qa.calls),[['close',1],['begin',2,section],['save',2,section],['close',2]]);
      await page.evaluate(()=>window.qa.open(2));
      await page.getByText('Unsaved second inquiry cargo for Prachi',{exact:true}).waitFor();
      assert.equal(await page.evaluate(()=>window.qa.read(1)),'First inquiry, Guangzhou');
      await page.close();
    }
    console.log('PASS: goods, business, and truck notes preserve distinct content through A → B (unsaved edit) → A → B.');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;}).finally(()=>{server.closeAllConnections();server.close()});
