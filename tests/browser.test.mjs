import test from 'node:test';
import assert from 'node:assert/strict';
import {WCA_SITES,choose,searchUrl,searchTerms,listPage,fuzzyName,fuzzyTerms,matchingContact,submitWca,profilePage,pageGate,verifyContactProfile,verifyProfile} from '../extension/lookup.js';
test('WCA corroborates similarly named listings with a detail member ID or official site', () => {
  const task = {source: 'WCA', name: 'Aero Africa', memberIds: ['40762'], websites: ['https://aero.example']};
  const listing = candidate('https://www.wcaworld.com/directory/members/40762', 'Aero Africa West');
  const profile = {actualName: 'Aero Africa West', memberId: '40762', websites: []};
  assert.equal(verifyContactProfile(task, listing, profile), '会员号');
  assert.equal(verifyContactProfile(task, listing, {...profile, memberId: '', websites: ['https://www.aero.example']}), '官网');
  assert.equal(verifyContactProfile(task, listing, {...profile, actualName: 'Different Freight'}), '');
  assert.equal(verifyContactProfile(task, listing, {...profile, memberId: '40763', websites: ['https://www.aero.example']}, '40762', true), '');
});
const candidate=(url,name,memberId='',website='')=>({url,name,memberId,website});
test('does not guess between duplicate names without an identifier',()=>{
  const a=candidate('A','Aero Africa','31'), b=candidate('B','Aero Africa','44');
  assert.deepEqual(choose({name:'Aero Africa'},[a,b]),{review:true});
  assert.equal(choose({name:'Aero Africa',memberIds:['44 | 91210']},[a,b]).match,b);
});
test('handles case, punctuation and legal suffixes without guessing a different company',()=>{
  const a=candidate('A','AERO AFRICA (PTY) LTD.');
  assert.equal(choose({name:'Aero Africa (Pty) Ltd'},[a,a]).match,a);
  assert.equal(choose({name:'Aero Africa'},[a]).match,a);
  assert.deepEqual(choose({name:'Aero Africa'},[candidate('B','Aero Africa Kenyana')]),{review:true});
  assert.deepEqual(choose({name:'Aero Africa'},[candidate('B','Ocean International')]),{});
});
test('keeps the full company name on JC, with one bounded fallback term',()=>{
  const name='Adams & Sons + Africa';
  const j=new URL(searchUrl('JC',name));
  assert.equal(j.hostname,'www.jctrans.com'); assert.equal(j.searchParams.get('compname'),name);
  assert.deepEqual(searchTerms('Arab Italian Co. For Cargo And Transport'),['Arab Italian Co. For Cargo And Transport','Arab Italian Co']);
  assert.deepEqual(searchTerms('SAFE TRANS'),['SAFE TRANS']);
  const aliases='Temoore Freight Agents CC | DN Freight';
  assert.ok(searchTerms(aliases).includes('DN Freight'));
  assert.equal(choose({name:aliases},[candidate('A','DN Freight')]).match.url,'A');
});
const visible={getClientRects:()=>[{}]};
function withPage(document,location,action){
  const d=globalThis.document,l=globalThis.location,f=globalThis.FormData;
  try{
    globalThis.document=document;globalThis.location=location;
    if(document.formData)globalThis.FormData=class{constructor(){return document.formData();}};
    return action();
  }finally{globalThis.document=d;globalThis.location=l;globalThis.FormData=f;}
}
test('reads the JC company name from its card when the detail link contains only a logo',()=>{
  const card={innerText:'SAFE TRANS',querySelector:s=>s.includes('.mem-card__name')?{innerText:'SAFE TRANS'}:null,querySelectorAll:()=>[]};
  const link={...visible,href:'https://www.jctrans.com/cn/company/079lrjp/',closest:()=>card,querySelector:()=>null};
  const root={...visible,querySelectorAll:()=>[link],querySelector:()=>null};
  const doc={body:{},title:'JC Freight Forwarder Directory',querySelector:s=>s==='.membership-list-content-center-data'?root:null,querySelectorAll:()=>[]};
  const page=withPage(doc,{pathname:'/cn/company/'},()=>listPage('JC'));
  assert.equal(choose({name:'SAFE TRANS'},page.result).match.url,link.href);
  assert.equal(page.empty,false);
  root.querySelectorAll=()=>[];
  root.querySelector=s=>s.includes('skeleton')?visible:s.includes('no_data')?visible:null;
  const loading=withPage(doc,{pathname:'/cn/company/'},()=>listPage('JC'));
  assert.equal(loading.loading,true);
  assert.equal(loading.empty,false);
});
test('enters the WCA keyword after switching the search type and submits the live form',()=>{
  const input={...visible,value:'',dispatchEvent:()=>{}};
  const by={...visible,value:'CountryCode',dispatchEvent:()=>{input.value='';}};
  const order={value:'CountryCity'};
  const options=[{value:'701',selected:true},{value:'802',selected:false}];
  let submitted;
  const button={...visible,getAttribute:()=>null,click:()=>{submitted=[by.value,input.value,order.value];}};
  const fields={'#searchby':by,'#keyword':input,'#btn_search':button,'#orderby':order};
  const directory=searchUrl('WCA');
  const doc={readyState:'complete',querySelector:s=>s==='#directory-search'?{action:directory,method:'get',querySelector:k=>fields[k]}:null,
    querySelectorAll:()=>options,
    formData:()=>[['searchby',by.value],['keyword',input.value],['orderby',order.value],...options.filter(o=>o.selected).map(o=>['networkIds',o.value])]};
  assert.equal(new URL(directory).search,'');
  const result=withPage(doc,new URL(directory),()=>submitWca('Dispatch Global Logistics',true));
  assert.equal(result.submitted,true);
  const replay=new URL(result.formUrl);
  assert.equal(replay.searchParams.get('keyword'),'Dispatch Global Logistics');
  assert.deepEqual(replay.searchParams.getAll('networkIds'),['701']);
  assert.equal(options[1].selected,false);
  assert.deepEqual(submitted,['CompanyName','Dispatch Global Logistics','CountryCity']);
  options[0].selected=false;
  const id=withPage(doc,new URL(directory),()=>submitWca('57946',true,'memberid'));
  assert.equal(new URL(id.formUrl).searchParams.get('searchby'),'ID');
  assert.equal(new URL(id.formUrl).searchParams.has('networkIds'),false);
  assert.deepEqual(submitted,['ID','57946','CountryCity']);
});

test('WCA reads the full limit notice even when it appears below the directory header',()=>{
  const url=new URL(searchUrl('WCA'));
  const doc={title:'WCA Directory',body:{innerText:`${'Directory header '.repeat(30)}\nYour access has been restricted due to exceeding\n the limit. Please try again next time.`},querySelectorAll:()=>[]};
  const result=withPage(doc,url,()=>pageGate('WCA'));
  assert.equal(result.status,'pause');
  assert.match(result.note,/访问次数已达上限/);
});

// Exercise the real worker, with Chrome's transport replaced by a test connection.
test('reports the loaded Chrome manifest version and waits for the desktop acknowledgment', async()=>{
  const {readFileSync}=await import('node:fs');
  const version=JSON.parse(readFileSync(new URL('../extension/manifest.json',import.meta.url),'utf8')).version;
  const outgoing=[],badges=[];
  let receive,request;
  const prev=globalThis.chrome;
  const port={postMessage:msg=>outgoing.push(msg),onMessage:{addListener:cb=>{receive=cb;}},onDisconnect:{addListener:()=>{}},disconnect:()=>{}};
  globalThis.chrome={runtime:{getManifest:()=>({version}),connectNative:()=>port,onMessage:{addListener:cb=>{request=cb;}}},storage:{local:{get:async()=>({}),set:async()=>{}}},action:{setBadgeText:arg=>badges.push(arg.text),setBadgeBackgroundColor:()=>{}}};
  try{
    await import('../extension/worker.js');
    await new Promise(resolve=>request({action:'connect'},null,resolve));
    assert.deepEqual(outgoing[0],{kind:'pulse',extensionVersion:version});
    receive({ok:true});
    assert.equal(badges.at(-1),'!');
    receive({ok:true,extensionVersion:version});
    assert.equal(badges.at(-1),'ON');
    receive({desktopClosed:true,extensionVersion:version});
    assert.equal(badges.at(-1),'!');
  }finally{
    if(request)await new Promise(resolve=>request({action:'disconnect'},null,resolve));
    globalThis.chrome=prev;
  }
});

function fixtureDirectory(source, candidates,{loading=false,empty=false}={}){
  const jc=source==='JC';
  const root={...visible,innerText:empty?(jc?'No results found':'Members not found'):'',querySelector:s=>loading&&s.includes('skeleton')?visible:null,
    querySelectorAll:s=>s==='a[href]'?candidates.map(c=>{
      const entry={innerText:c.memberId?`${c.name}\nMember ID ${c.memberId}`:c.name,querySelector:()=>({innerText:c.name}),querySelectorAll:()=>[]};
      return {...visible,href:c.url,closest:()=>entry,querySelector:()=>null};
    }):[]};
  return {title:'Member Directory',body:{},querySelector:s=>jc&&s==='.membership-list-content-center-data'?root:!jc&&loading&&s==='#spinner'?visible:null,
    querySelectorAll:s=>!jc&&s==='#auto_result, #autoresult'?[root]:[]};
}
function fixtureProfile(source,name,memberId='',email=''){
  const main={innerText:name+(memberId?`\nMember ID\n${memberId}`:'')+(email?`\nE-mail: ${email}`:''),
    querySelector:s=>s.includes('h1')||s.includes('h2')||s==='.company_name .company'?{innerText:name}:s==='#company-description'&&source==='JC'?{innerText:'Air and ocean forwarding'}:null,
    querySelectorAll:s=>s==='.profile_headline'&&source==='WCA'?[{innerText:'Profile',nextElementSibling:{innerText:'Customs brokerage and air freight'}}]:[]};
  return {title:name,body:main,querySelector:s=>s.startsWith('.shopLayout')||s.startsWith('#profilepage')?main:null,querySelectorAll:()=>[]};
}

test('reads the JC profile member ID; a qualifier or stale ID alone cannot identify a company',async()=>{
  const {verifyProfile,profilePage,jcMemberIds}=await import('../extension/lookup.js');
  const task={source:'JC',name:'MYCS International Transport & Logistics',memberIds:['156543.0','unknown','156543']};
  const hit=candidate('https://www.jctrans.com/en/company/07ak2yh/','MYCS International Transport & Logistics (Egypt)');
  const profile=(name,id)=>withPage(fixtureProfile('JC',name,id),new URL(hit.url),()=>profilePage('JC',hit));
  assert.deepEqual(jcMemberIds(task),['156543']);
  assert.equal(new URL(searchUrl('JC','156543','memberid')).searchParams.get('memberid'),'156543');
  assert.equal(profile(hit.name,'156543').memberId,'156543');
  assert.equal(verifyProfile(task,hit,profile(hit.name,'156543'),'156543'),true);
  assert.equal(verifyProfile(task,hit,profile(hit.name,'155000'),'156543'),false);
  assert.equal(verifyProfile(task,hit,profile('Another International Logistics','156543'),'156543'),false);
  assert.equal(verifyProfile(task,{...hit,name:'Unrelated Shipping'},profile('Unrelated Shipping','156543'),'156543'),false);
  assert.equal(verifyProfile(task,hit,profile(hit.name,'')),false);
  const safe={source:'JC',name:'SAFE TRANS',memberIds:['155161']};
  assert.equal(verifyProfile(safe,{...hit,name:'SAFE TRANS'},profile('SAFE TRANS','')),true);
  assert.equal(verifyProfile(safe,{...hit,name:'SAFE TRANS'},profile('SAFE TRANS','155999')),false);
});

test('cleans query tabs, continues across sites after a company risk flag, and pauses on login',async t=>{
  t.mock.timers.enable({apis:['setTimeout','setInterval','Date'],now:0});
  const version=JSON.parse((await import('node:fs')).readFileSync(new URL('../extension/manifest.json',import.meta.url),'utf8')).version, previous=globalThis.chrome;
  let runtimeMessage, nativeMessage, seq=0, listingReads=0, failClose=false, brokenWcaForm=false, inertWcaForm=false, duplicateContact=false, limitDetail=false;
  let wcaClicks=0, nationalByIdOnly=false;
  const nationalName='National Freight Service, S.R.L.';
  const nationalMemberIds=['103758 | 91210', '91210'];
  const national=candidate('https://www.jctrans.com/en/company/kmp1d91/','NATIONAL FREIGHT SERVICE','103758');
  const blueName='Blue Line Egypt For Logistics Services & Trading';
  const blue=candidate('https://www.globalaffinityalliance.com/directory/members/98369',`Alexandria - ${blueName} (Head Office)`);
  const mesco=candidate('https://www.wcaworld.com/directory/members/84567','Marine & Engineering Services (Mesco)');
  const air=candidate('https://www.wcaworld.com/directory/members/456','Alexandria - Air Ocean Line (Alexandria, Head Office)');
  const other=candidate('https://www.wcaworld.com/directory/members/457','Mumbai - Infinity Ocean Line L.L.P. (Mumbai, Head Office)');
  const limitPage={title:'WCA Directory',body:{innerText:`${'Directory header '.repeat(30)}\nYour access has been restricted due to exceeding the limit. Please try again next time.`},querySelectorAll:()=>[]};
  const offices=[candidate('https://www.wcaworld.com/directory/members/61','Dup Freight (East)'),candidate('https://www.wcaworld.com/directory/members/62','Dup Freight (West)')];
  const messages=[], tabs=new Map([[90,{id:90,url:"https://example.com/"}],[91,{id:91,url:"https://www.jctrans.com/en/company/"}]]), navigations=[], jcSubmissions=[];
  const session={outreachOwnedTabs:[91]};
  const jcModes=new Map();
  const wca=candidate('https://www.wcaworld.com/Directory/Members/56','Navix Logistics Services','56');
  const jc=candidate('https://www.jctrans.com/en/company/07ak2yh/','MYCS International Transport & Logistics (Egypt)');
  const port={postMessage:m=>messages.push(m),onMessage:{addListener:cb=>{nativeMessage=cb;}},onDisconnect:{addListener:()=>{}},disconnect:()=>{}};
  const tabUpdate=(tabId,href)=>{
    navigations.push([tabId,new URL(href)]);
    const old=tabs.get(tabId);
    tabs.set(tabId,{id:tabId,url:old?.url||'about:blank',pendingUrl:href,next:href,status:'loading'});
  };
  let missingWcaForm=false, stalledScript;
  const wcaForm=tabId=>{
    const input={...visible,value:'',dispatchEvent:()=>{}};
    const by={...visible,value:'CountryCode',dispatchEvent:()=>{}};
    const formData=()=>[['searchby',by.value],['keyword',input.value],['networkIds','701']];
    const base=searchUrl('WCA');
    const fields={'#searchby':by,'#keyword':input,'#btn_search':{...visible,getAttribute:()=>null,click:()=>{
      wcaClicks++;
      if(brokenWcaForm)throw Error('click failed');
      if(!inertWcaForm)tabUpdate(tabId,base+'?'+new URLSearchParams(formData()));
    }}};
    return {title:'WCA Directory',readyState:'interactive',body:{},formData,querySelector:s=>s==='#directory-search'?{action:base,method:'get',querySelector:k=>fields[k]}:null,querySelectorAll:()=>[]};
  };
  function jcForm(tabId){
    const mode=jcModes.get(tabId)||{key:'',expanded:false,value:''};
    jcModes.set(tabId,mode);
    const placeholder=mode.key==='memberid'?'Please enter Member ID':'Please enter Company Name';
    const input={...visible,placeholder,value:mode.value,dispatchEvent(){mode.value=this.value;}};
    const combo={...visible,getAttribute:k=>k==='aria-controls'?'popup':String(mode.expanded),closest:()=>null,click:()=>{mode.expanded=true;}};
    const option=(key,innerText)=>({...visible,innerText,getAttribute:()=>null,click:()=>{mode.key=key;mode.expanded=false;mode.value='';}});
    const options=[option('compname','Company Name'),option('memberid','Member ID')];
    const submit={...visible,click:()=>{
      jcSubmissions.push([mode.key,mode.value]);
      tabUpdate(tabId,searchUrl('JC',mode.value,mode.key));
    }};
    const box={querySelector:s=>s.includes('right-search')?submit:s.includes('combobox')?combo:{},querySelectorAll:()=>mode.key?[input]:[]};
    return {title:'JC Freight Forwarder Directory',body:{},querySelector:()=>null,querySelectorAll:s=>s==='.company-search'?[box]:[],getElementById:()=>mode.expanded?{querySelectorAll:()=>options}:null};
  }
  function fixture(tabId,fn){
    const url=new URL(tabs.get(tabId).url);
    if(url.href===wca.url)return fixtureProfile('WCA',wca.name);
    if(url.href===mesco.url)return fixtureProfile('WCA',mesco.name);
    if(url.href===blue.url)return fixtureProfile('WCA',blueName);
    if(url.pathname===new URL(air.url).pathname)return limitDetail?limitPage:fixtureProfile('WCA','Air Ocean Line');
    if(url.href===offices[0].url)return fixtureProfile('WCA',offices[0].name,'',duplicateContact?'west@example.com':'east@example.com');
    if(url.href===offices[1].url)return fixtureProfile('WCA',offices[1].name,'','west@example.com');
    if(url.href===jc.url)return fixtureProfile('JC',jc.name,'156543');
    if(url.href===national.url)return fixtureProfile('JC',national.name,national.memberId);
    if(url.pathname==='/Directory'){
      const term=url.searchParams.get('keyword');
      if(term==='Limit Test')return limitPage;
      if(term===mesco.name)return fixtureDirectory('WCA',[mesco]);
      if(term===blueName)return fixtureDirectory('WCA',[blue]);
      if(term==='Nothing Found')return fixtureDirectory('WCA',[],{empty:true});
      if(term==='Air Ocean Line')return fixtureDirectory('WCA',[air,{...air,url:air.url+'/?networkId=32'},other]);
      if(term)return fixtureDirectory('WCA',term==='Dup Freight'?offices:[wca]);
      return missingWcaForm?{title:'Member Directory',body:{},querySelector:()=>null,querySelectorAll:()=>[]}:wcaForm(tabId);
    }
    if(['/en/risk/','/en/login/'].includes(url.pathname))return {title:'Site notice',body:{},querySelectorAll:()=>[]};
    if(url.searchParams.get('memberid')==='156543')return fixtureDirectory('JC',[jc]);
    if(url.searchParams.get('memberid')===national.memberId)return fixtureDirectory('JC',[national]);
    if(url.searchParams.get('memberid')==='91210')return fixtureDirectory('JC',[],{empty:true});
    const companyTerm=url.searchParams.get('compname');
    if(companyTerm?.startsWith('National Freight')){
      const matches=companyTerm==='National Freight Service'&&!nationalByIdOnly;
      return fixtureDirectory('JC',matches?[national]:[],{empty:!matches});
    }
    if(url.searchParams.has('compname'))return fixtureDirectory('JC',[jc],{loading:fn.name==='listPage'&&listingReads++===0});
    if(url.pathname==='/en/company/')return jcForm(tabId);
    throw Error(`Unexpected page ${url}`);
  }
  globalThis.chrome={runtime:{getManifest:()=>({version}),connectNative:()=>port,onMessage:{addListener:cb=>{runtimeMessage=cb;}}},
    storage:{local:{get:async()=>({}),set:async()=>{}},session:{get:async()=>session,set:async v=>Object.assign(session,v)}},action:{setBadgeText:()=>{},setBadgeBackgroundColor:()=>{}},
    tabs:{
      create:async({url})=>{const id=++seq;tabUpdate(id,url);return {id};},
      update:async(id,{url})=>{if(url)tabUpdate(id,url);},
      get:async id=>{
        const tab=tabs.get(id);
        if(tab.pendingUrl){const {next,...loading}=tab;
          const url=new URL(next);
          const term=url.searchParams.get('compname');
          const href=term==='Gate Test'?'https://www.jctrans.com/en/risk/':term==='Login Test'?'https://www.jctrans.com/en/login/':next;
          tabs.set(id,{id,url:href,status:'loading'});
          return loading;
        }
        // Chrome may still be loading images when the correct directory is usable.
        return tab;
      },
      remove:async id=>{if(failClose&&id===1){failClose=false;throw Error("Temporary close failure");}tabs.delete(id);}
    },
    scripting:{executeScript:async({target:{tabId},func,args})=>{
      if(stalledScript&&func.name==='listPage')await stalledScript;
      return [{result:withPage(fixture(tabId,func),new URL(tabs.get(tabId).url),()=>func(...args))}];
    }}
  };
  const flush=()=>new Promise(resolve=>setImmediate(resolve));
  async function run(task){
    nativeMessage({extensionVersion:version,task:{id:task.id,revision:1,...task}});
    for(let i=0;i<115;i++){
      await flush();
      const result=messages.find(m=>m.kind==='done'&&m.id===task.id);
      if(result)return result;
      t.mock.timers.tick(350);
    }
    assert.fail(`No result for ${task.name}; navigations: ${navigations.map(([,u])=>u.href).join(', ')}`);
  }
  try{
    await import('../extension/worker.js?multi-company');
    await new Promise(resolve=>runtimeMessage({action:'connect'},null,resolve));
    assert.deepEqual([...tabs.keys()],[90]);
    failClose=true;
    const one=await run({id:1,source:'WCA',name:wca.name});
    assert.equal(one.status,'found');
    assert.match(one.profile.description,/Customs brokerage/);
    const detailTab=navigations.find(([,url])=>url.href===wca.url)[0];
    const directoryTab=navigations[0][0];
    assert.notEqual(directoryTab,detailTab);
    assert.deepEqual([...tabs.keys()],[90,directoryTab]);
    assert.deepEqual(session.outreachOwnedTabs,[directoryTab]);
    t.mock.timers.tick(1250);await flush();
    assert.deepEqual([...tabs.keys()],[90]);
    assert.deepEqual(session.outreachOwnedTabs,[]);
    const two=await run({id:2,source:'JC',name:'MYCS International Transport & Logistics',memberIds:['156543']});
    assert.equal(two.status,'found');
    assert.equal(two.profile.url,jc.url);
    const jcDirectory=navigations.find(([_,u])=>u.searchParams.has('compname'))[0];
    const jcDetail=navigations.find(([_,u])=>u.href===jc.url)[0];
    assert.notEqual(jcDirectory,jcDetail);
    assert.notEqual(jcDirectory,directoryTab);
    assert.deepEqual([...tabs.keys()],[90]);
    assert.deepEqual(navigations.filter(([,u])=>u.hostname==='www.jctrans.com'&&(u.search||u.pathname!=='/en/company/')).map(([id,u])=>[id,u.searchParams.get('memberid')||u.searchParams.get('compname')||u.pathname]),[
      [jcDirectory,'MYCS International Transport & Logistics'],[jcDirectory,'MYCS International Transport'],[jcDirectory,'156543'],[jcDetail,'/en/company/07ak2yh/']
    ]);
    assert.deepEqual(jcSubmissions,[['compname','MYCS International Transport & Logistics'],['compname','MYCS International Transport'],['memberid','156543']]);
    const gate=await run({id:3,source:'JC',name:'Gate Test',memberIds:['156543']});
    assert.equal(gate.status,'restricted',gate.note);
    assert.match(gate.note,/风险/);
    assert.deepEqual([...tabs.keys()],[90]);
    assert.equal(navigations.at(-1)[1].searchParams.get('compname'),'Gate Test');
    brokenWcaForm=true;
    const beforeBroken=wcaClicks;
    const next=await run({id:4,source:'WCA',name:wca.name});
    assert.equal(next.status,'found');
    assert.equal(wcaClicks-beforeBroken,1);
    assert.deepEqual(navigations.at(-2)[1].searchParams.getAll('networkIds'),['701']);
    const login=await run({id:5,source:'JC',name:'Login Test'});
    assert.equal(login.status,'pause');
    assert.match(login.note,/登录/);
    assert.deepEqual([...tabs.keys()],[90]);
    assert.deepEqual(session.outreachOwnedTabs,[]);
    brokenWcaForm=false;inertWcaForm=true;
    const beforeStall=navigations.length, clicksBeforeStall=wcaClicks;
    const stalled=await run({id:6,source:'WCA',name:wca.name,memberIds:['12345']});
    assert.equal(stalled.status,'technical');
    assert.match(stalled.note,/已提交 WCA 搜索/);
    assert.equal(wcaClicks-clicksBeforeStall,1);
    assert.deepEqual(navigations.slice(beforeStall).map(([,url])=>url.href),[searchUrl('WCA')]);
    inertWcaForm=false;
    const beforeOffices=navigations.length;
    const match=await run({id:7,source:'WCA',name:'Dup Freight',contacts:{emails:['WEST@EXAMPLE.COM']}});
    assert.equal(match.status,'found');
    assert.equal(match.profile.url,offices[1].url);
    const visited=navigations.slice(beforeOffices).filter(([,u])=>u.pathname.startsWith('/directory/members/'));
    assert.deepEqual(visited.map(([,u])=>u.href),offices.map(o=>o.url));
    assert.equal(new Set(visited.map(([id])=>id)).size,1);
    duplicateContact=true;
    const ambiguous=await run({id:8,source:'WCA',name:'Dup Freight',contacts:{emails:['WEST@EXAMPLE.COM']}});
    assert.equal(ambiguous.status,'review');
    assert.match(ambiguous.note,/多个详情均匹配已有身份信息/);
    const empty=await run({id:9,source:'WCA',name:'Nothing Found'});
    assert.equal(empty.status,'missing');
    const start=navigations.length;
    missingWcaForm=true;
    const absent=await run({id:10,source:'WCA',name:'Missing Form'});
    assert.equal(absent.status,'technical');
    assert.match(absent.note,/未找到 WCA 搜索表单/);
    assert.ok(navigations.slice(start).every(([,url])=>!url.search));
    assert.deepEqual([...tabs.keys()],[90]);
    missingWcaForm=false;
    const nationalTask={source:'JC',name:nationalName,memberIds:nationalMemberIds};
    const beforeNational=jcSubmissions.length;
    const nationalResult=await run({id:17,...nationalTask});
    assert.equal(nationalResult.status,'found',nationalResult.note);
    assert.equal(nationalResult.profile.url,national.url);
    const nationalQueries=[['compname',nationalName],['compname','National Freight Service']];
    assert.deepEqual(jcSubmissions.slice(beforeNational),nationalQueries);

    nationalByIdOnly=true;
    const beforeById=jcSubmissions.length;
    const byIdResult=await run({id:18,...nationalTask});
    assert.equal(byIdResult.status,'found',byIdResult.note);
    assert.equal(byIdResult.profile.url,national.url);
    assert.deepEqual(jcSubmissions.slice(beforeById),[...nationalQueries,['memberid','103758']]);
    const beforeBlue=navigations.length;
    const blueResult=await run({id:16,source:'WCA',name:blueName+' ,'});
    assert.equal(blueResult.status,'found',blueResult.note);
    assert.equal(blueResult.profile.name,blueName);
    assert.deepEqual(navigations.slice(beforeBlue).map(([,url])=>url.searchParams.get('keyword')||url.href),[searchUrl('WCA'),blueName,blue.url]);
    const beforeMesco=navigations.length, beforeMescoClick=wcaClicks;
    const mescoResult=await run({id:15,source:'WCA',name:mesco.name,websites:['http://www.mesco-eg.com/']});
    assert.equal(mescoResult.status,'found',mescoResult.note);
    assert.equal(mescoResult.profile.url,mesco.url);
    assert.equal(wcaClicks-beforeMescoClick,1);
    assert.deepEqual(navigations.slice(beforeMesco).map(([,url])=>url.searchParams.get('keyword')||url.href),[searchUrl('WCA'),mesco.name,mesco.url]);
    const beforeAir=navigations.length;
    const airResult=await run({id:12,source:'WCA',name:'Air Ocean Line',websites:['http://www.airoceanline.com/']});
    assert.equal(airResult.status,'found',airResult.note);
    assert.equal(airResult.profile.name,'Air Ocean Line');
    assert.equal(airResult.profile.url,air.url);
    assert.deepEqual(navigations.slice(beforeAir).map(([,url])=>url.searchParams.get('keyword')||url.href),[searchUrl('WCA'),'Air Ocean Line',air.url]);
    const beforeLimit=navigations.length;
    const limited=await run({id:13,source:'WCA',name:'Limit Test',memberIds:['12345']});
    assert.equal(limited.status,'pause');
    assert.match(limited.note,/访问次数已达上限/);
    assert.deepEqual(navigations.slice(beforeLimit).map(([,url])=>url.searchParams.get('keyword')||url.href),[searchUrl('WCA'),'Limit Test']);
    limitDetail=true;
    const detailLimited=await run({id:14,source:'WCA',name:'Air Ocean Line ,'});
    assert.equal(detailLimited.status,'pause');
    assert.equal(navigations.at(-1)[1].href,air.url);
    limitDetail=false;
    let releaseScript;
    stalledScript=new Promise(resolve=>{releaseScript=resolve;});
    const beforeHung=navigations.length;
    nativeMessage({extensionVersion:version,task:{id:19,revision:1,source:'WCA',name:wca.name}});
    for(let i=0;i<8;i++){await flush();t.mock.timers.tick(350);}
    assert.equal(tabs.size,2);
    assert.equal(navigations.at(-1)[1].searchParams.get('keyword'),wca.name);
    assert.ok(!messages.some(m=>m.kind==='done'&&m.id===19));
    t.mock.timers.tick(120000);
    await flush();
    const timeout=messages.find(m=>m.kind==='done'&&m.id===19);
    assert.equal(timeout?.status,'technical');
    assert.match(timeout.note,/WCA.+超过 120 秒/);
    assert.deepEqual([...tabs.keys()],[90]);
    stalledScript=undefined;
    releaseScript();
    await flush();
    assert.equal(messages.filter(m=>m.kind==='done'&&m.id===19).length,1);
    assert.equal(navigations.length,beforeHung+2);
    assert.equal((await run({id:20,source:'WCA',name:wca.name})).status,'found');
    nativeMessage({extensionVersion:version,task:{id:11,revision:3,source:'WCA',name:wca.name}});
    await flush();
    assert.equal(tabs.size,2);
    nativeMessage({extensionVersion:version,desktopClosed:true,cancel:{id:11,revision:3}});
    t.mock.timers.tick(350);
    await flush();
    assert.deepEqual([...tabs.keys()],[90]);
    assert.ok(!messages.some(m=>m.kind==='done'&&m.id===11));
  }finally{
    if(runtimeMessage)await new Promise(resolve=>runtimeMessage({action:'disconnect'},null,resolve));
    globalThis.chrome=previous;
  }
  assert.deepEqual([...tabs.keys()],[90]);
});


test('uses JC profile data only when the embedded company UID matches the detail URL',()=>{
  const candidate={name:'Example Forwarding',uid:'example1'};
  const loc=new URL('https://www.jctrans.com/en/company/example1/');
  // Reduced copy of the structure used by JCtrans: pinia.shop.shopInfo.
  const form=['', {pinia:2}, ['Reactive',3], {shop:4}, {shopInfo:5},
    {compUid:6,nameEn:7,memberCode:8,profile:9,countryNameEn:10,violationStatus:11},
    'example1','Example Forwarding','153887','Air and ocean forwarding','Egypt','0'];
  const root={querySelector:()=>null,querySelectorAll:()=>[]};
  const doc={body:root,querySelector:s=>s.includes('__NUXT_DATA__')?{textContent:JSON.stringify(form)}:null};
  const read=()=>withPage(doc,loc,()=>profilePage('JC',candidate));
  const found=read();
  assert.equal(found.memberId,'153887');
  assert.equal(found.profile.description,'Air and ocean forwarding');
  assert.equal(found.profile.country,'Egypt');
  form[11]='2';
  assert.match(read().profile.notice,/风险/);
  assert.equal(read().profile.description,'Air and ocean forwarding');
  assert.equal(verifyProfile({source:'JC',name:candidate.name},candidate,read()),true);
  form[9]='Company risk warning. Transactions at your own risk.';
  assert.equal(read().profile,undefined);
  assert.equal(read().risk,true);
  form[6]='different1';
  assert.equal(read().profile,undefined);
});


test('uses identified JC non-member details with public profile text, never just the banner',()=>{
  const candidate={name:'Example Forwarding',uid:'example1'}, task={source:'JC',name:candidate.name,memberIds:['123456']};
  const url=new URL('https://www.jctrans.com/en/company/example1/');
  const header={innerText:candidate.name};
  let body='It is NOT a JCtrans member\nAir freight and customs brokerage from Cairo.';
  const root={innerText:'It is NOT a JCtrans member',querySelector:s=>s.includes('#company-description')?{innerText:body}:s.includes('h1')?header:null,querySelectorAll:()=>[]};
  const doc={body:root,querySelector:()=>null};
  const get=()=>withPage(doc,url,()=>profilePage('JC',candidate));
  const p=get();
  assert.equal(p.nonMember,true);
  assert.equal(p.profile.description,'Air freight and customs brokerage from Cairo.');
  assert.equal(verifyProfile(task,candidate,p,'123456'),true);
  assert.equal(verifyProfile(task,candidate,{...p,actualName:'A different company'},'123456'),false);
  assert.equal(verifyProfile(task,candidate,{...p,actualName:''},'123456'),false);
  body='It is NOT a JCtrans member';
  assert.equal(get().profile,undefined);
});


test('contact evidence matches an entire email or phone, never a domain or a short tail',()=>{
  assert.equal(matchingContact({emails:['A.person@example.com; Sales@example.net']},{emails:['sales@example.net']}),'邮箱');
  assert.equal(matchingContact({emails:['a@example.com']},{emails:['b@example.com']}),'');
  assert.equal(matchingContact({phones:['0020 101-234-5678']},{phones:['01012345678']}),'电话');
  assert.equal(matchingContact({phones:['+20 101-234-5678']},{phones:['+44 101-234-5678']}),'');
  assert.equal(matchingContact({phones:['+20 101-234-5678']},{phones:['12345678']}),'');
});


test('WCA checks the cleaned listing against the detail and preserves office ambiguity',()=>{
  const task={name:'Air Ocean Line',source:'WCA'};
  const east=candidate('east','Alexandria - Air Ocean Line (Alexandria, Head Office)');
  const west=candidate('west','Cairo - Air Ocean Line (Cairo, Branch Office)');
  assert.equal(choose(task,[east]).match,east);
  assert.deepEqual(choose(task,[east,west]),{review:true});
  assert.equal(verifyProfile(task,east,{actualName:east.name,profile:{}}),true);
  assert.equal(verifyProfile(task,east,{actualName:'Air Ocean Line Holdings',profile:{}}),false);
  assert.deepEqual(choose(task,[candidate('other','Red - Air Ocean Line (Cairo, Head Office)')]),{});
  const shortEast={...east,name:'Alexandria - Air Ocean Line (Head Office)'};
  const shortWest={...west,name:'Cairo - Air Ocean Line (Branch Office)'};
  assert.equal(choose(task,[shortEast]).match,shortEast);
  assert.deepEqual(choose(task,[shortEast,shortWest]),{review:true});
  assert.equal(verifyProfile(task,shortEast,{actualName:'Red - Air Ocean Line',profile:{}}),false);
});

test('WCA ignores unrelated detail hosts and Chrome grants access to the supported networks', async()=>{
  const {readFileSync}=await import('node:fs');
  const manifest=JSON.parse(readFileSync(new URL('../extension/manifest.json',import.meta.url),'utf8'));
  assert.deepEqual(manifest.host_permissions.sort(),['jctrans.com',...WCA_SITES].map(site=>`https://*.${site}/*`).sort());
  const url=new URL(searchUrl('WCA'));
  const lookalike=candidate('https://www.globalaffinityalliance.com.example.org/directory/members/98369','Blue Line Egypt');
  const result=withPage(fixtureDirectory('WCA',[lookalike]),url,()=>listPage('WCA',WCA_SITES));
  assert.equal(result.external,1);
  assert.deepEqual(result.result,[]);
});

test('fuzzy candidates require exact evidence from the detail page',()=>{
  const name='Meredian Freight Logistics';
  const entry={name:'Meridian Freight Logistics',url:'https://www.elitegln.com/directory/members/12345'};
  const page={actualName:entry.name,memberId:'12345',websites:['https://www.meridian.example']};
  const task={source:'WCA',name,websites:['meridian.example']};
  assert.deepEqual(fuzzyTerms(name,[name]),['Meredian Freight','Meredian']);
  assert.equal(fuzzyName(name,entry.name),true);
  assert.equal(fuzzyName(name,'Some Other Freight Logistics'),false);
  assert.equal(verifyContactProfile(task,entry,page,'',true),'官网');
  assert.equal(verifyContactProfile({...task,websites:[],memberIds:['12345']},entry,page,'12345',true),'会员号');
  assert.equal(verifyContactProfile({...task,websites:['different.example']},entry,page,'',true),'');
  assert.equal(verifyContactProfile(task,entry,page),'');
});
