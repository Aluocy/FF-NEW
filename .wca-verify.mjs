import {chromium} from 'file:///C:/Users/AALuc/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {listPage,profilePage,choose,fuzzyName,fuzzyTerms,searchTerms,searchUrl,relatedCandidate,submitWca} from './extension/lookup.js';
const samples=['Egyptian Global Logistics (EGL)','First Global Logistics','Al Badr Group','Cargo Networking','Trade Ocean SA'];
const fetchPage=async url=>(await promisify(execFile)('curl.exe',['-fsSL','--max-time','20',url],{maxBuffer:3000000})).stdout;
const browser=await chromium.launch({headless:true,executablePath:'C:/Program Files/Google/Chrome/Application/chrome.exe'});
try{
 const context=await browser.newContext();
 const bodies=new Map();
 await context.route('**/*',async route=>{
  const html=bodies.get(route.request().url());
  if(html===undefined)await route.abort();else await route.fulfill({contentType:'text/html; charset=utf-8',body:html});
 });
 const page=await context.newPage();
 const open=async (url,html)=>{bodies.set(url,html);await page.goto(url,{waitUntil:'domcontentloaded'});bodies.delete(url);};
 const inputs=samples.flatMap(name=>[...new Set([...searchTerms(name),...fuzzyTerms(name,searchTerms(name))])].map(term=>({name,term,url:searchUrl('WCA',term)})));
 inputs.push({name:samples[0],term:'57946',url:searchUrl('WCA','57946','memberid')});
 const downloads=await Promise.allSettled(inputs.map(x=>fetchPage(x.url)));
 const base=searchUrl('WCA'), form=await fetchPage(base);
 await page.route('**/Directory?*',r=>r.fulfill({body:'<html><body>FORM TARGET</body></html>'}));
 for(const [term,key] of [['Trade Ocean SA','compname'],['57946','memberid']]){
   await open(base,form);
   const next=page.waitForURL('**/Directory?*',{timeout:6000}).catch(()=>null);
   await page.evaluate(({fn,term,key})=>(0,eval)('('+fn+')')(term,true,key),{fn:submitWca.toString(),term,key}).catch(()=>{});
   await next; const u=new URL(page.url());
   console.log(JSON.stringify({form:term,method:u.searchParams.get('searchby'),keyword:u.searchParams.get('keyword'),networks:u.searchParams.getAll('networkIds').length}));
 }
 await page.unroute('**/Directory?*');
 const collected=new Map();
 for(const [i,x] of inputs.entries()){
   const response=downloads[i]; if(response.status!=='fulfilled'){console.log(x.term,response.reason.message);continue;}
   await open(x.url,response.value);
   const r=await page.evaluate(listPage,'WCA');
   const possible=r.result.filter(c=>relatedCandidate(x.name,c)||fuzzyName(x.name,c.name));
   const raw=await page.locator('#auto_result .directoyname > a').evaluateAll(els=>els.slice(0,6).map(e=>({name:e.innerText,site:new URL(e.href).hostname})));
   console.log(JSON.stringify({term:x.term,empty:r.empty,candidates:r.result.length,related:possible.length,raw}));
   for(const c of possible)collected.set(c.url,c);
 }
 const all=[...collected.values()];
 const details=await Promise.allSettled(all.map(c=>fetchPage(c.url)));
 for(const [i,c] of all.entries()){
   if(details[i].status!=='fulfilled'){console.log(c.url,details[i].reason.message);continue;}
   await open(c.url,details[i].value);
   const r=await page.evaluate(({fn,entry})=>(0,eval)('('+fn+')')('WCA',entry),{fn:profilePage.toString(),entry:c});
   console.log(JSON.stringify({url:c.url,name:r.actualName,description:r.profile?.description.length||0,phones:r.contacts?.phones.length,emails:r.contacts?.emails.length}));
 }
}finally{await browser.close();}
