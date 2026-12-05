import {choose,fuzzyCandidate,fuzzyTerms,hasContacts,lookupIds,normalize,WCA_SITES,pageGate,profilePage,relatedCandidate,searchUrl,searchTerms,submitJc,submitWca,listPage,verifyContactProfile,verifyProfile,wcaCompanyName} from './lookup.js';
import {nativeHost} from './native-host.js';
let port=null,timer=null,active=false,work=null,cleaning=false,status='未连接';
const tabKey='outreachOwnedTabs';
const tabs={directory:null,profile:null};
const tabStorage=chrome.storage.session||{get:async()=>({}),set:async()=>{}};
const owned=new Set();
let tabWrites=Promise.resolve();
function saveTabs(){
  const ids=[...owned];
  tabWrites=tabWrites.catch(()=>{}).then(()=>tabStorage.set({[tabKey]:ids}));
  return tabWrites;
}
async function removeTab(id){
  try{await chrome.tabs.remove(id);}
  catch{try{if(await chrome.tabs.get(id))return;}catch{}}
  owned.delete(id);
}
async function cleanOwned(){
  await Promise.all([...owned].map(removeTab));
  await saveTabs().catch(()=>{});
}
const cleanupOnStart=tabStorage.get(tabKey).then(async settings=>{
  // Tab IDs are unique for the browser session. Do not touch tabs we did not create.
  for(const id of Array.isArray(settings[tabKey])?settings[tabKey]:[])if(Number.isInteger(id))owned.add(id);
  await cleanOwned();
}).catch(()=>{});
const version=chrome.runtime.getManifest().version;
const pause=t=>new Promise(r=>setTimeout(r,t));
const currentWork = w => active && !w.cancelled && work === w;
const alive = w => currentWork(w) && !w.lookupEnded;
const LOOKUP_TIMEOUT_MS = 120_000;
const CLEANUP_TIMEOUT_MS = 5_000;
function withTimeout(operation, milliseconds, fallback) {
  let timer;
  const timeout = new Promise(resolve => { timer = setTimeout(() => resolve(fallback), milliseconds); });
  return Promise.race([operation, timeout]).finally(() => clearTimeout(timer));
}
function icon(value,message){status=message;void chrome.action.setBadgeText({text:value});void chrome.action.setBadgeBackgroundColor({color:value==='ON'?'#217b53':'#b44974'});}
function send(data){try{port?.postMessage({...data,extensionVersion:version});}catch{}}
async function closeTabs(){
  tabs.directory=tabs.profile=null;
  await cleanOwned();
}
function cancel(w){
  if (w) {
    w.cancelled = true;
    w.finishCancellation?.();
  } else {
    void closeTabs();
  }
}
async function runLookup(w) {
  const cancelled = new Promise(resolve => { w.finishCancellation = resolve; });
  const result = await withTimeout(Promise.race([process(w), cancelled]), LOOKUP_TIMEOUT_MS, null);
  const timedOut = result === null;
  w.lookupEnded = true;
  const cleaned = await withTimeout(closeTabs().then(() => true), CLEANUP_TIMEOUT_MS, false);
  if (!currentWork(w)) return;

  const source = w.task.source;
  const outcome = !cleaned && result?.status !== 'pause'
    ? {status: 'pause', note: 'Chrome 查询标签页未能及时关闭，请检查 Chrome 后继续。'}
    : timedOut
      ? {status: 'technical', note: `${source} 单家公司网页查询超过 120 秒${w.step ? `（${w.step}）` : ''}，已结束本次查询。`}
      : result;
  if (outcome) send({kind: 'done', id: w.task.id, revision: w.task.revision, ...outcome});
}
async function disconnect(){
  active=false;cancel(work);
  if(timer)clearInterval(timer);timer=null;
  send({kind:'off',id:work?.task.id,revision:work?.task.revision});const old=port;port=null;old?.disconnect();
  await chrome.storage.local.set({outreachActive:false});icon('','未连接');
}
function connect(){
  if(port)return;
  try{
    const connection=chrome.runtime.connectNative(nativeHost);port=connection;
    connection.onMessage.addListener(msg=>{
      if(port!==connection)return;
      if(msg.error){if(work)cancel(work);icon('!',msg.error);return;}
      if(msg.extensionVersion!==version){if(work)cancel(work);icon('!','工作台未确认扩展版本。请在当前开发版中准备扩展，再重新连接。');return;}
      if(msg.desktopClosed){
        cancel(work);
        icon('!','工作台未打开；重新打开后可继续处理');
        return;
      }
      if(msg.cancel&&work?.task.id===msg.cancel.id&&work.task.revision===msg.cancel.revision)cancel(work);
      icon('ON',work&&!work.cancelled?'正在查找公司':`已连接工作台 · 扩展 ${version}`);
      if(msg.task&&!work){
        const w={task:msg.task,cancelled:false};work=w;
        void runLookup(w).finally(()=>{if(work===w)work=null;});
      }
    });
    connection.onDisconnect.addListener(()=>{
      const problem=chrome.runtime.lastError?.message;
      if(port!==connection)return;
      port=null;cancel(work);if(active)icon('!','未连接：'+(problem||'请重新连接'));
    });
    send({kind:'pulse'});
  }catch{icon('!','请先在桌面端准备 Chrome 扩展');}
}
async function restart(){
  await cleanupOnStart;
  if(!work&&owned.size)await cleanOwned();
  active=true;await chrome.storage.local.set({outreachActive:true});connect();
  if(!timer)timer=setInterval(()=>{
    if(!active)return;
    if(!port){connect();return;}
    if(work){const {id,revision}=work.task;send({kind:'pulse',id,revision});}
    else if(owned.size){if(!cleaning){cleaning=true;void cleanOwned().finally(()=>{cleaning=false;});}}
    else send({kind:'poll'});
  },1250);
}
chrome.runtime.onMessage.addListener((req,_sender,respond)=>{
  if(req?.action==='state'){respond({message:status});return;}
  if(req?.action==='connect'){void restart().then(()=>respond({message:'正在连接桌面工作台…'}));return true;}
  if(req?.action==='disconnect'){void disconnect().then(()=>respond({message:status}));return true;}
});
void chrome.storage.local.get('outreachActive').then(v=>{if(v.outreachActive)void restart();});
async function navigate(w,role,url){
  if(!alive(w))return null;
  const previous=tabs[role];
  if(previous!==null){
    try{await chrome.tabs.update(previous,{url});return alive(w)?previous:null;}
    catch{
      if(alive(w)&&tabs[role]===previous){
        await removeTab(previous);await saveTabs().catch(()=>{});
        if(!alive(w))return null;
        if(owned.has(previous))throw Error('Unable to replace the previous search tab');
        tabs[role]=null;
      }
    }
  }
  if(!alive(w))return null;
  const t=await chrome.tabs.create({url,active:false});
  if(Number.isInteger(t.id))owned.add(t.id);
  if (!alive(w)) {
    if (Number.isInteger(t.id)) {
      await removeTab(t.id);
      await saveTabs().catch(()=>{});
    }
    return null;
  }
  tabs[role]=t.id??null;await saveTabs().catch(()=>{});return alive(w)?tabs[role]:null;
}
async function execute(id,fn,args){try{const [r]=await chrome.scripting.executeScript({target:{tabId:id},func:fn,args});return r?.result;}catch{return undefined;}}
const parsed=url=>{try{return new URL(url);}catch{return null;}};
const path=url=>url.pathname.replace(/\/+$/,'').toLowerCase();
const onSite=(source,url)=>url?.protocol==='https:' && (source==='JC'?['jctrans.com']:WCA_SITES).some(site=>url.hostname===site||url.hostname.endsWith('.'+site));
const isDirectory=(source,url)=>source==='JC'?/^\/(?:[a-z-]+\/)?company$/.test(path(url)):/^\/directory(?:\/index)?$/.test(path(url));
const queryIs=(url,key,value)=>normalize([...url.searchParams.entries()].find(([k])=>k.toLowerCase()===key)?.[1])===normalize(value);
const riskRoute=url=>/\/(?:risk(?:protection|[-_]protection)?|risks?|freight-?risk|blacklist|company-?risk|membership-?tools(?:-?list)?)(?:\/|$)/i.test(url.pathname);
const gateRoute=url=>/\/(?:login|sign[-_]?in)(?:\/|$)/i.test(url.pathname)||riskRoute(url);
// Never read the previous document while Chrome is resolving a new navigation. For a
// quick switch between pages, the injected result also carries its own URL.
async function until(w,id,fn,args,accept,max,allowed,readRisk=false){
  const stop=Date.now()+max;
  let data,diagnostic='尚未进入目标页面';
  while(alive(w)&&Date.now()<stop){
    let t;try{t=await chrome.tabs.get(id);}catch{return {data,diagnostic:'查询标签页已关闭'};}
    if (!alive(w)) break;
    const url=parsed(t.url);
    if(!t.pendingUrl&&url&&(url.protocol==='chrome-error:'||url.protocol==='chrome:'&&url.hostname==='network-error'))return {data,diagnostic:'Chrome 无法加载站点页面'};
    if(t.pendingUrl||!url||!onSite(w.task.source,url)){
      await pause(350);continue;
    }
    const isTarget=allowed(url);
    if(isTarget||t.status==='complete'||gateRoute(url)){
      const gate=await execute(id,pageGate,[w.task.source,readRisk]);
      if (!alive(w)) break;
      if(gate)return {blocked:gate};
      if(isTarget&&alive(w)){
        const value=await execute(id,fn,args);
        if (!alive(w)) break;
        const actual=parsed(value?.url);
        if(value!==undefined&&(!actual||(onSite(w.task.source,actual)&&allowed(actual)))){
          data=value;
          if(accept(value))return {data,accepted:true};
          diagnostic='页面已打开，未读到所需内容';
        }else diagnostic='页面尚未允许读取或正在导航';
      }
    }
    await pause(350);
  }
  return {data,diagnostic};
}
async function directory(w,term,key){
  const source=w.task.source,wca=source==='WCA';
  w.step = `搜索 ${key === 'memberid' ? '会员号 ' : ''}${term}`;
  let tabId=await navigate(w,'directory',searchUrl(source));if(tabId==null)return {};
  const submitted=await until(w,tabId,wca?submitWca:submitJc,wca?[term,true,key]:[term,key],wca?v=>!!(v?.submitted||v?.formUrl):Boolean,10000,u=>isDirectory(source,u)&&!(u.searchParams.get('keyword')||u.searchParams.get('compname')||u.searchParams.get('memberid')));
  if(submitted.blocked||!alive(w))return {...submitted,tabId};
  const method=key==='memberid'?'ID':'CompanyName';
  const target=u=>isDirectory(source,u)&&queryIs(u,wca?'keyword':key,term)&&(!wca||queryIs(u,'searchby',method));
  const formIssue=wca&&!submitted.data?.submitted?'无法提交 WCA 搜索：'+(submitted.data?.diagnostic||submitted.diagnostic):'';
  if(wca?!submitted.data?.submitted:!submitted.accepted){
    // Use the original GET form only if clicking failed. A submitted search may
    // have reached WCA even when its results have not appeared yet.
    const formUrl=parsed(submitted.data?.formUrl);
    if(wca&&!(onSite(source,formUrl)&&target(formUrl)))return {diagnostic:formIssue};
    tabId=await navigate(w,'directory',wca?formUrl.href:searchUrl(source,term,key));if(tabId==null)return {};
  }
  async function waitResults(max){
    let signature,stableSince;
    return until(w,tabId,listPage,[source,WCA_SITES],v=>{
      if(v.blocked)return true;
      const snapshot=v.loading?'':v.result.length?JSON.stringify([v.result.map(x=>[x.url,x.name,x.memberId]),v.more]):v.empty?'empty':v.external?'external:'+v.external:'';
      if(!snapshot){signature=undefined;return false;}
      if(snapshot!==signature){signature=snapshot;stableSince=Date.now();}
      return Date.now()-stableSince>=(v.empty?1400:650);
    },max,target);
  }
  const r=await waitResults(14500);
  if(r.blocked)return {...r,tabId};
  if(r.data?.blocked)return {blocked:{status:'pause',note:r.data.blocked}};
  if(r.accepted)return r;
  if(r.data)r.diagnostic=r.data.loading?'公司列表仍在加载':!r.data.hasList?'没有识别到公司列表区域':r.data.result.length?'候选列表仍在变化':'未识别到候选或明确的无结果提示';
  if(wca)r.diagnostic=(formIssue?formIssue+'；直接打开结果页：':'已提交 WCA 搜索：')+r.diagnostic;
  return r;
}
function profileRoute(url,detail){
  const p=u=>path(u).replace(/^\/[a-z-]+(?=\/company\/)/,'');
  return p(url)===p(detail);
}
async function details(w,candidate,expectedId='',evidence=''){
  const task=w.task, target=parsed(candidate.url);
  w.step = `读取 ${candidate.name} 的详情`;
  const tabId=await navigate(w,'profile',candidate.url);if(tabId==null)return {};
  const allowRisk=task.source==='JC';
  const corroborate=v=>verifyContactProfile(task,candidate,v,expectedId,evidence==='fuzzy');
  const r=await until(w,tabId,profilePage,[task.source,candidate],v=>evidence
    ?v.profile&&corroborate(v)
    :verifyProfile(task,candidate,v,expectedId),evidence?6200:10000,u=>profileRoute(u,target)||(allowRisk&&riskRoute(u)),allowRisk);
  if(r.blocked)return r;
  if(r.accepted){
    const profile=r.data.profile;
    return {profile:task.source==='WCA'?{...profile,name:wcaCompanyName(profile.name)}:profile,evidenceMatch:!!evidence};
  }
  if(evidence&&corroborate(r.data))return {evidenceMatch:true,diagnostic:`${candidate.name} 核对到身份，但未读到可用公司资料`};
  if(r.data?.risk)return {restricted:true,diagnostic:`${candidate.name} 出现 JC 风险提示，未读到可核对的公司资料`};
  if(evidence&&r.data?.profile)return {diagnostic:`${candidate.name} 未核对到相同的${evidence==='fuzzy'||task.source==='WCA'?'联系方式、会员号或官网':'邮箱或电话'}`};
  if(r.data?.nonMember&&!r.data.profile)return {diagnostic:`${candidate.name} 的非会员详情未找到可用简介或服务信息`};
  if(r.data?.profile)return {diagnostic:`${candidate.name} 的详情页名称或会员号未能确认`};
  return {diagnostic:`${candidate.name} 的详情：${r.data?'未读到简介、服务范围或所在地':r.diagnostic}`};
}
async function readRiskResult(w,tabId){
  if(tabId==null||w.task.source!=='JC')return null;
  const candidate={name:w.task.name};
  const r=await until(w,tabId,profilePage,['JC',candidate],v=>v.risk&&verifyProfile(w.task,candidate,v),3800,riskRoute,true);
  return r.blocked||(r.accepted?{status:'found',profile:r.data.profile}:null);
}
const CANDIDATE_LIMIT=12;
async function process(w){
  const {task}=w;
  try{
    const notes=[];
    let review=false, restricted=false, retriedLookup=false, technical=false;
    const checked=new Map();
    const query=task.source==='WCA'?task.name.replace(/\s*[,;，；]+(?=\s*(?:[|｜]|$))/g,''):task.name;
    const terms=searchTerms(query);
    const plans=terms.map(term=>({term,key:'compname'}));
    const ids=lookupIds(task);
    for(const id of ids)plans.push({term:id,key:'memberid'});
    if(hasContacts(task.contacts)||ids.length||task.websites?.length){
      for(const term of fuzzyTerms(query,terms))plans.push({term,key:'compname',fuzzy:true});
    }
    let responsive=false;
    for(const {term,key,fuzzy} of plans){
      const label=key==='memberid'?`会员号 ${term}`:term;
      let r=await directory(w,term,key);
      if(task.source!=='WCA'&&alive(w)&&!r.accepted&&!r.blocked&&!retriedLookup){
        retriedLookup=true;
        await pause(850);
        if(!alive(w))return;
        r=await directory(w,term,key);
      }
      if(!alive(w))return;
      if(r.blocked){
        if(r.blocked.status!=='restricted')return r.blocked;
        const risk=await readRiskResult(w,r.tabId);
        return risk||r.blocked;
      }
      if(!r.accepted){
        technical=true;notes.push(`${label}：${r.diagnostic}`);
        if(task.source==='WCA')break;
        continue;
      }
      responsive=true;
      if(r.data.empty){notes.push(`${label}：名录无结果`);continue;}
      const hit=choose(task,r.data.result);
      const possible=r.data.result.filter(c=>relatedCandidate(task.name,c,task.source));
      const fuzzyMatches=r.data.result.filter(c=>fuzzyCandidate(task.name,c,task.source));
      const byId=key==='memberid';
      const idsMatch=byId?r.data.result.filter(c=>normalize(c.memberId)===term):[];
      const evidence=fuzzy||byId&&task.source==='WCA'?'fuzzy':!byId&&hit.review?'contacts':'';
      let candidates=byId?(task.source==='JC'?possible.filter(c=>!c.memberId||normalize(c.memberId)===term):(idsMatch.length?idsMatch:fuzzyMatches))
        :fuzzy?fuzzyMatches:hit.match?[hit.match]:possible;
      candidates=[...new Map(candidates.map(c=>[c.url,c])).values()];
      const canVerify = hasContacts(task.contacts) || (task.source === 'WCA' && (ids.length || task.websites?.length));
      if (evidence === 'contacts' && !canVerify) {
        const fields = task.source === 'WCA' ? '邮箱、电话、会员号或官网' : '邮箱或电话';
        review = true;
        notes.push(`${label}：有候选，工作簿未读到可核对的${fields}`);
        continue;
      }
      if(candidates.length===0){
        const ambiguous=hit.review||r.data.more||r.data.external||(byId&&r.data.result.length>0);
        review||=ambiguous;
        notes.push(`${label}：${r.data.external&&!r.data.result.length?'结果指向暂未支持的 WCA 联盟名录':ambiguous?'有候选，但无法确认是同一家公司':'返回了其他公司'}`);
        continue;
      }
      if(candidates.length>CANDIDATE_LIMIT){review=true;notes.push(`${label}：同名候选超过 ${CANDIDATE_LIMIT} 家，需缩小搜索范围后核对`);continue;}
      const verified=[],issues=[];
      let contactHits=0;
      const expectedId=key==='memberid'?term:'';
      for(const candidate of candidates){
        const cacheKey=JSON.stringify([candidate.url,expectedId,evidence]);
        let p=checked.get(cacheKey);
        if(!p){p=await details(w,candidate,expectedId,evidence);checked.set(cacheKey,p);}
        if(!alive(w))return;
        if(p.blocked)return p.blocked;
        restricted||=!!p.restricted;
        if(p.evidenceMatch)contactHits++;
        if(p.profile)verified.push(p.profile);else if(p.diagnostic)issues.push(p.diagnostic);
      }
      if(verified.length===1&&(!evidence||contactHits===1))return {status:'found',profile:verified[0]};
      review=true;
      notes.push(`${label}：${contactHits>1?'多个详情均匹配已有身份信息':verified.length>1?'多个详情都符合条件':issues.slice(0,3).join('、')}`);
    }
    return {status:restricted?'restricted':review?'review':technical&&(!responsive||task.source==='WCA')?'technical':technical?'review':'missing',note:`${task.source} ${notes.join('；')}`.slice(0,445)};
  }catch{return {status:'technical',note:`${task.source} 查询未完成，请重试或补录公司资料。`};}
}
