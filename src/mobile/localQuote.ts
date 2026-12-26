import type {Draft, User} from '../quote/model';

type Review={revision:number;decision:string;note:string;actor:string;created:number};
type Entry={ current:Draft; versions:{record:Draft;actor:string;created:number}[]; reviews:Review[] };
type Ledger={schema:1;nextId:number;entries:Entry[];prefs:Record<string,unknown>};
type FileBridge={read:()=>string|null;write:(raw:string)=>boolean;exportFile:()=>void;exportText:(title:string,text:string)=>void;pickBackup:()=>void;takeBackup:()=>string|null};
const localUser:User={id:1,username:'此手机',isAdmin:false,isSupervisor:true,active:true};
const file=()=> {
  const bridge=(window as Window&{ChimonQuoteFile?:FileBridge}).ChimonQuoteFile;
  if(!bridge)throw Error('请在安卓询盘报价 App 中打开。');
  return bridge;
};
const empty=():Ledger=>({schema:1,nextId:1,entries:[],prefs:{}});
const copy=<T>(value:T):T=>JSON.parse(JSON.stringify(value));
const now=()=>Math.floor(Date.now()/1000);
const object=(value:unknown):value is Record<string,unknown>=>!!value&&typeof value==='object'&&!Array.isArray(value);
const fields=['title','customer','source','contact','received','route','cargo','stage','note','ownerName'];
const sectionNames=['original','goods','businessAsk','truckAsk','business','truck','reply'];
const validBlock=(b:unknown)=>object(b)&&typeof b.text==='string'&&typeof b.html==='string';
const validRate=(rate:unknown)=>object(rate)&&['supplier','origin','airline','destination','band','price','sellPrice','currency','unit','validUntil','note','kind'].every(key=>typeof rate[key]==='string')&&typeof rate.confirmed==='boolean';
const validDraft=(d:unknown):d is Draft=>{
  if(!object(d)||!Number.isSafeInteger(d.id)||Number(d.id)<1||!Number.isSafeInteger(d.revision)||Number(d.revision)<0||
    !fields.every(key=>typeof d[key]==='string')||typeof d.approved!=='boolean'||!Number.isSafeInteger(d.updated)||
    !Array.isArray(d.rates)||!d.rates.every(validRate))return false;
  const blocks=d.sections, flow=d.workflow;
  return object(blocks)&&sectionNames.every(key=>validBlock(blocks[key]))&&(flow===undefined||(object(flow)&&
    (flow.rounds===undefined||(object(flow.rounds)&&Object.values(flow.rounds).every(rows=>Array.isArray(rows)&&rows.every(validBlock))))&&
    (flow.preRates===undefined||(Array.isArray(flow.preRates)&&flow.preRates.every(validRate)))&&
    (flow.replies===undefined||(Array.isArray(flow.replies)&&flow.replies.every(row=>object(row)&&typeof row.id==='string'&&typeof row.template==='string'&&validBlock(row.block))))));
};
function decode(raw:string):Ledger {
  let ledger:Ledger;
  try{ledger=JSON.parse(raw) as Ledger;}catch{throw Error('无法打开询盘台账：文件不完整或不可读取。请保留现有文件。');}
  if(ledger?.schema!==1||!Array.isArray(ledger.entries)||!object(ledger.prefs)||!Number.isSafeInteger(ledger.nextId)||ledger.nextId<1||
    !ledger.entries.every(e=>validDraft(e?.current)&&e.current.id<ledger.nextId&&
      Array.isArray(e.versions)&&e.versions.every(v=>validDraft(v?.record)&&v.record.id===e.current.id&&typeof v.actor==='string'&&Number.isSafeInteger(v.created))&&
      Array.isArray(e.reviews)&&e.reviews.every(r=>object(r)&&typeof r.note==='string'&&typeof r.actor==='string'&&typeof r.decision==='string'&&Number.isSafeInteger(r.revision)&&Number.isSafeInteger(r.created)))||
    new Set(ledger.entries.map(e=>e.current.id)).size!==ledger.entries.length)
    throw Error('此询盘备份格式无效，或来自暂不支持的版本。原台账没有改动。');
  return ledger;
}
let state:Ledger|undefined;
function load(){
  if(state)return state;
  const raw=file().read();
  return state=raw===null?empty():decode(raw);
}
function commit(next:Ledger){
  const raw=JSON.stringify(next);
  if(new Blob([raw]).size>32*1024*1024)throw Error('台账超过本版 32 MB 上限。可减少本次添加的图片后重试，已保存的数据仍保留。');
  if(!file().write(raw))throw Error('无法写入手机存储。请检查可用空间后重试，已保存的数据仍保留。');
  state=next;
}
export function exportLocalQuote(){load();file().exportFile();}
export function exportLocalQuoteText(title:string,text:string){file().exportText(title,text);}
function requireEmptyLedger(){
  const old=load();
  if(old.entries.length||Object.keys(old.prefs).length)throw Error('只能恢复到空台账。此手机已有询盘或设置，请先保留现有数据。');
}
export function pickLocalQuoteBackup(){requireEmptyLedger();file().pickBackup();}
export function importLocalQuote(){
  const raw=file().takeBackup();
  if(raw===null)return false;
  requireEmptyLedger();
  commit(decode(raw));
  return true;
}

export function localQuote(action:string,args:Record<string,unknown>){
  const ledger=load();
  const entry=(id:unknown)=>{const e=ledger.entries.find(e=>e.current.id===id);if(!e)throw Error('找不到这条询盘。');return e;};
  switch(action){
    case 'boot': return {needsSetup:false,token:'local',user:localUser};
    case 'me': return localUser;
    case 'search_mail': return [];
    case 'list': {
      const term=String(args.term??'').toLowerCase();
      return ledger.entries.map(e=>e.current).filter(d=>(!args.status||(args.status==='pending'?!d.approved:args.status==='approved'?d.approved:d.stage===args.status))&&
        (!term||[d.title,d.number,d.customer,d.contact,d.route,d.cargo,d.note,...Object.values(d.sections).map(b=>b.text),...d.rates.flatMap(r=>Object.values(r))].join(' ').toLowerCase().includes(term)))
        .sort((a,b)=>b.received.localeCompare(a.received)||b.id-a.id).map(copy);
    }
    case 'get': return copy(entry(args.id).current);
    case 'history': {
      const {versions,reviews}=entry(args.id);
      return {versions:versions.map(v=>({revision:v.record.revision,actor:v.actor,created:v.created})).reverse(),reviews:copy(reviews).reverse()};
    }
    case 'version': {
      const found=entry(args.id).versions.find(v=>v.record.revision===args.revision);
      if(!found)throw Error('找不到这个询盘版本。');
      return copy(found.record);
    }
    case 'pref': {
      const key=args.key;
      if(key!=='styles'&&key!=='reply-templates')throw Error('此设置只在电脑端可用。');
      if('value' in args)commit({...ledger,prefs:{...ledger.prefs,[key]:copy(args.value)}});
      return copy(load().prefs[key]??null);
    }
    case 'save':
    case 'review': {
      const draft=copy((action==='save'?args.inquiry:entry(args.id).current) as Draft);
      const existing=draft.id?entry(draft.id):undefined;
      if((existing&&draft.editSequence!==existing.current.editSequence)||(action==='review'&&args.revision!==draft.revision))throw Error('询盘已有新修改，请重新打开后重试。');
      const checkpoint=action==='save'&&args.checkpoint===true;
      const id=draft.id||ledger.nextId;
      let number=draft.number?.trim()||'';
      if(!number){number='M'+String(id).padStart(8,'0');while(ledger.entries.some(e=>e.current.number===number))number+='-M';}
      if(ledger.entries.some(e=>e.current.id!==id&&e.current.number?.toLowerCase()===number.toLowerCase()))throw Error('该询盘号已被使用，请修改后重试。');
      if(action==='review'&&(draft.draftPending||!['approved','returned','revoked'].includes(String(args.decision))))throw Error('请先保存并更新版本，再审核。');
      const updated=now(),approved=action==='review'&&args.decision==='approved';
      const saved={...draft,id,number,owner:localUser.id,ownerName:localUser.username,updated,approved,
        revision:(existing?.current.revision??0)+Number(checkpoint),editSequence:(existing?.current.editSequence??0)+1,
        draftPending:action==='save'&&!checkpoint};
      const versions=existing?.versions??[],reviews=existing?.reviews??[];
      const row:Entry={current:saved,versions:checkpoint?[...versions,{record:saved,actor:localUser.username,created:updated}]:versions,
        reviews:action==='review'?[...reviews,{revision:saved.revision,decision:String(args.decision),note:String(args.note??''),actor:localUser.username,created:updated}]:reviews};
      commit({...ledger,nextId:existing?ledger.nextId:id+1,entries:existing?ledger.entries.map(e=>e===existing?row:e):[...ledger.entries,row]});
      return copy(saved);
    }
    default: throw Error('此操作只在电脑端可用。');
  }
}
