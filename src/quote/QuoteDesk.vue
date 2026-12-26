<script setup lang="ts">
import { useLocale } from '../i18n';
const { t, locale } = useLocale();
import {computed,nextTick,onMounted,onUnmounted,ref,watch} from 'vue';
import {listen,type UnlistenFn} from '@tauri-apps/api/event';
import {invoke} from '@tauri-apps/api/core';
import {getAllWindows} from '@tauri-apps/api/window';
import {desktopClosing,registerDesktopCloseWork} from '../desktopClose';
import {Plus,Search,PanelsTopLeft,ChevronLeft,ChevronRight,Check,Copy,LogOut,Users,Network,Inbox,Settings2,RotateCcw,Clock3,Save,X,ShieldCheck,Download,Eye,Pencil} from 'lucide-vue-next';
import QuoteEditor from './QuoteEditor.vue';
import QuoteTranslation from './QuoteTranslation.vue';
import {askText,shortTitle} from './textTools';
import {finishPastes} from './editorWork';
import {collectFloatWrites,createWriteQueue,singleFlight,type DraftWrite} from './writeQueue';
import { replyCopyStyle, typography, typographyKey, treatmentStyle, treatmentWeight, type TypographyMap } from './typography';
import { applyWorkspaceFace } from '../workspaceTypography';
import {mobile,offlineQuote} from '../mobile/client';
import {exportLocalQuoteText} from '../mobile/localQuote';
import {blank,call,cleanHTML,clone,defaultStyles,emptyRate,fillRichTemplate,firstReply,fromText,mailHTML,native,replyRows,sections,hasBlock,panelHasContent,panelUpdated,progress,inferredStage,workflowPanels,summaryPanelNames,type Draft as Inquiry,type Ask,type Block,type Panel,type Reply,type ReplySide,type Section,type Styles,type User} from './model';
import './quote.css';
const props=withDefaults(defineProps<{active?:boolean}>(),{active:true});
const emit=defineEmits<{openMail:[value:{job:number;company:number;round:number}];openSettings:[]}>();
type MailHit={job:number;company:number;workbook:string;name:string;subject:string;body:string;note:string;round:number};
const mailHits=ref<MailHit[]>([]),mailPreview=ref<MailHit|null>(null);
type View='list'|'detail'|'directory'|'accounts'|'styles';
type History={versions:{revision:number;actor:string;created:number}[];reviews:{revision:number;decision:string;note:string;actor:string;created:number}[]};
const user=ref<User|null>(null),token=ref(''),needsSetup=ref(false),booting=ref(true),busy=ref(false),error=ref(''),notice=ref('');
const login=ref({username:'',password:'',remember:false,auto:false});
const view=ref<View>('list'),rows=ref<Inquiry[]>([]),term=ref(''),status=ref(''),group=ref<'day'|'month'>('day'),record=ref<Inquiry|null>(null),tab=ref<Section>('goods');
const baseline=ref(''),saving=ref(false),conflict=ref(false),savedAt=ref(''),reviewNote=ref(''),history=ref<History|null>(null),historic=ref<Inquiry|null>(null),historyOpen=ref(false);
const styles=ref<Record<string,Styles>>({}),styleTab=ref<Section>('original');
const mobileTemplates=ref(false);
const desktopFonts=ref<TypographyMap>({}),reading=ref(false);
const accounts=ref<User[]>([]),newUser=ref({username:'',password:''}),passwords=ref({id:0,username:'',password:'',oldPassword:''});
const currentSupervisor=computed(()=>accounts.value.find(u=>u.active&&u.isSupervisor)?.username||'');
const supervisorChoice=ref('');
function accessLabel(u:User){return [u.isAdmin?t('管理员'):'',u.isSupervisor?t('主管'):''].filter(Boolean).join(' · ')||t('业务员')}
const directory=ref({dest:'',supplier:'',airline:'',kind:'',origin:'',band:''}),customerFilter=ref(''),sourceFilter=ref(''),collapse=ref(new Set<string>());
let debounce:ReturnType<typeof setTimeout>|undefined,searchDebounce:ReturnType<typeof setTimeout>|undefined,poll:ReturnType<typeof setInterval>|undefined,toast:ReturnType<typeof setTimeout>|undefined;
let unlisten:UnlistenFn|undefined,request=0,historyRequest=0;
const fingerprint=(d:Inquiry|null)=>d?JSON.stringify([d.title,!!d.autoTitle,d.number||'',d.customer,d.source,d.contact,d.received,d.route,d.cargo,d.stage,!!d.stageManual,d.note,d.sections,d.rates,d.workflow||{}]):'';
const dirty=computed(()=>!!record.value&&fingerprint(record.value)!==baseline.value);
const filteredRows=computed(()=>rows.value.filter(d=>(!sourceFilter.value||d.source===sourceFilter.value)&&(!customerFilter.value||d.customer===customerFilter.value)));
const customerChoices=computed(()=>[...new Set(rows.value.map(d=>d.customer).filter(Boolean))].sort((a,b)=>a.localeCompare(b,'zh-CN')));
const sourceChoices=computed(()=>[...new Set(rows.value.map(d=>d.source).filter(Boolean))].sort((a,b)=>a.localeCompare(b,'zh-CN')));
const duplicate=computed(()=>record.value&&rows.value.find(d=>d.id!==record.value!.id&&d.customer.trim()&&d.customer.trim().toLowerCase()===record.value!.customer.trim().toLowerCase()&&d.route.trim()&&d.route.trim().toLowerCase()===record.value!.route.trim().toLowerCase()&&d.received.slice(0,10)===record.value!.received.slice(0,10)));
const pending=computed(()=>filteredRows.value.filter(d=>!d.approved).length);
const groups=computed(()=>{const m=new Map<string,Inquiry[]>();for(const d of filteredRows.value){const key=d.received.slice(0,group.value==='day'?10:7);if(!m.has(key))m.set(key,[]);m.get(key)!.push(d)}return [...m.entries()]});
function sectionStyle(part:Section){
  const legacy=styles.value[part]||defaultStyles;
  if(mobile)return {...legacy,weight:undefined,slant:undefined};
  const faces=typography(desktopFonts.value[part],legacy);
  const mode=(historic.value||reading.value)?'display':'input';
  const face=applyWorkspaceFace(faces[mode],mode);
  return {...face,weight:treatmentWeight(face.treatment),slant:treatmentStyle(face.treatment)};
}
const styleValue=computed(()=>styles.value[styleTab.value]||defaultStyles);
const displayed=computed(()=>historic.value||record.value);
const allRates=computed(()=>rows.value.flatMap(d=>d.rates.filter(r=>r.confirmed).map(r=>({...r,inquiry:d.id,title:d.title,received:d.received}))));
const filteredRates=computed(()=>allRates.value.filter(r=>(!directory.value.dest||r.destination.toUpperCase()===directory.value.dest)&&(!directory.value.supplier||r.supplier===directory.value.supplier)&&(!directory.value.airline||r.airline.split('/').includes(directory.value.airline))&&(!directory.value.kind||r.kind===directory.value.kind)&&(!directory.value.origin||r.origin===directory.value.origin)&&(!directory.value.band||r.band===directory.value.band)));
const choices=computed(()=>({origin:[...new Set(allRates.value.map(r=>r.origin).filter(Boolean))].sort(),band:[...new Set(allRates.value.map(r=>r.band).filter(Boolean))].sort(),dest:[...new Set(allRates.value.map(r=>r.destination.toUpperCase()).filter(Boolean))].sort(),supplier:[...new Set(allRates.value.map(r=>r.supplier).filter(Boolean))].sort(),airline:[...new Set(allRates.value.flatMap(r=>r.airline.split('/')).filter(Boolean))].sort()}));
const canReview=computed(()=>user.value?.isSupervisor&&!!record.value?.id&&!historic.value);
const auth=(action:string,args:Record<string,unknown>={})=>call<any>(action,args,token.value);
watch(user,(current,previous)=>{if(native&&current&&current.id!==previous?.id)void auth('float_prewarm').catch(()=>{});});
function toastMessage(s:string){notice.value=s;if(toast)clearTimeout(toast);toast=setTimeout(()=>notice.value='',3000)}
async function run(fn:()=>Promise<void>){if(busy.value)return;busy.value=true;error.value='';try{await fn()}catch(e){error.value=String(e)}finally{busy.value=false}}
function signedOut(){styles.value={};desktopFonts.value={};reading.value=false;if(debounce)clearTimeout(debounce);user.value=null;token.value='';record.value=null;baseline.value='';rows.value=[];accounts.value=[];supervisorChoice.value='';newUser.value={username:'',password:''};passwords.value={id:0,username:'',password:'',oldPassword:''};sourceFilter.value='';customerFilter.value='';mailHits.value=[];mailPreview.value=null;history.value=null;historic.value=null;historyOpen.value=false;view.value='list';login.value.password=''}
async function boot(){booting.value=true;try{const b=await call<any>('boot');needsSetup.value=b.needsSetup;if(b.saved){login.value.username=b.saved.username||'';login.value.password=b.saved.password||'';login.value.remember=true}if(b.user&&b.token){token.value=b.token;user.value=b.user;await loadPreferences();await refresh()}}catch(e){error.value=String(e)}finally{booting.value=false}}
async function signIn(){await run(async()=>{const r=await call<{user:User;token:string}>(needsSetup.value?'setup':'login',login.value);user.value=r.user;token.value=r.token;login.value.password='';needsSetup.value=false;await loadPreferences();await refresh()})}
async function refresh(){if(!user.value)return;const seq=++request;const [list,mails]=await Promise.all([auth('list',{term:term.value.trim(),status:status.value}),term.value.trim()?auth('search_mail',{term:term.value.trim()}):Promise.resolve([])]);if(seq===request){rows.value=list;mailHits.value=mails}}
async function loadPreferences(){
  const entry=token.value;
  const [legacy,fonts,rules,company]=await Promise.all([auth('pref',{key:'styles'}),mobile?null:auth('pref',{key:typographyKey}),auth('pref',{key:'reply-templates'}),native?auth('company_template'):null]);
  if(token.value===entry){styles.value=legacy||{};desktopFonts.value=fonts||{};templates.value=Array.isArray(rules)?rules:[];companyDefault.value=company?.text||company?.html?company:null;}
}
const floating=ref(false);
const togglingFloats=ref(false);
const autoSeconds=ref(3);
let savedBase:Inquiry|null=null;
const queueWrite=createWriteQueue<boolean>(),queueFloats=createWriteQueue<boolean>();
const leaving=ref(false);
let leaveTask:Promise<boolean>|null=null;
type UnsavedInquiry={inquiry:Inquiry;base:Inquiry|null};
const unwritten=new Map<number,UnsavedInquiry>();
let detailRequest=0,editorSession=0;
function setDoc(d:Inquiry){if(record.value?.id!==d.id){reading.value=false;savedAt.value=''}savedBase=clone(d);baseline.value=fingerprint(d);record.value=d;conflict.value=false;historic.value=null}
function combine(base:Inquiry,local:Inquiry,remote:Inquiry){
  const out=clone(local),equal=(a:unknown,b:unknown)=>JSON.stringify(a)===JSON.stringify(b);
  function merge<T>(before:T,l:T,r:T):T{if(equal(l,before)||equal(l,r))return r;if(equal(r,before))return l;throw Error('同一区块也在其他窗口修改。')}
  for(const key of ['title','number','customer','source','contact','received','route','cargo','note'] as const){if(key==='title'&&local.autoTitle&&remote.autoTitle)continue;out[key]=merge(base[key],local[key],remote[key])||''}
  for(const [key] of sections){
    const propagated=(key==='businessAsk'||key==='truckAsk')&&equal(remote.sections[key],remote.sections.goods);
    out.sections[key]=propagated&&!equal(local.sections[key],base.sections[key])?local.sections[key]:merge(base.sections[key],local.sections[key],remote.sections[key]);
  }
  out.rates=merge(base.rates,local.rates,remote.rates);out.autoTitle=merge(!!base.autoTitle,!!local.autoTitle,!!remote.autoTitle);
  out.workflow={...remote.workflow,order:{...remote.workflow?.order},rounds:{...remote.workflow?.rounds}};
  for(const [key] of workflowPanels){const dates=out.workflow.order!;const when=Math.max(panelUpdated(local,key),panelUpdated(remote,key));if(when)dates[key]=when;}
  for(const key of ['businessAsk','truckAsk'] as const){const rounds=merge(base.workflow?.rounds?.[key],local.workflow?.rounds?.[key],remote.workflow?.rounds?.[key]);if(rounds)out.workflow.rounds![key]=rounds;}
  out.workflow.replyTemplate=merge(base.workflow?.replyTemplate,local.workflow?.replyTemplate,remote.workflow?.replyTemplate);
  out.workflow.replySide=merge(base.workflow?.replySide,local.workflow?.replySide,remote.workflow?.replySide);
  if(base.workflow?.replies||local.workflow?.replies||remote.workflow?.replies){
    const index=(d:Inquiry)=>new Map(d.workflow?.replies?.map(row=>[row.id,row]));
    const [before,left,right]=[base,local,remote].map(index);
    const changes=(row?:Reply)=>row&&{id:row.id,block:row.block,template:row.template,side:row.side};
    out.workflow.replies=[...new Set([...right.keys(),...left.keys()])].flatMap(id=>{
      const row=merge(changes(before.get(id)),changes(left.get(id)),changes(right.get(id)));
      return row?[{...row,savedAt:right.get(id)?.savedAt}]:[];
    });
  }
  out.workflow.preRates=merge(base.workflow?.preRates,local.workflow?.preRates,remote.workflow?.preRates);
  out.stageManual=merge(!!base.stageManual,!!local.stageManual,!!remote.stageManual);
  if(out.stageManual)out.stage=merge(base.stage,local.stage,remote.stage);
  out.revision=remote.revision;out.editSequence=remote.editSequence;return out;
}
async function persistNow(checkpoint=false):Promise<boolean>{
  await finishPastes();
  const doc=record.value;
  if(!doc||historic.value||(!dirty.value&&!checkpoint)||(!doc.id&&!dirty.value))return true;
  if(debounce)clearTimeout(debounce);
  saving.value=true;error.value='';const before=clone(doc),snapshot=clone(before),mark=fingerprint(doc),original=savedBase&&clone(savedBase);
  try{
    async function write(attempt:number):Promise<Inquiry>{
      let input=clone(snapshot);
      if(native&&snapshot.id&&original){const latest:Inquiry=await auth('get',{id:snapshot.id});if(latest.editSequence!==snapshot.editSequence||latest.revision!==snapshot.revision)input=combine(original,snapshot,latest)}
      input.received ||= blank().received;
      if(!input.stageManual)input.stage=inferredStage(input);
      if(!input.title.trim()||input.autoTitle){input.autoTitle=true;input.title=[input.sections.original.text,input.sections.goods.text,input.customer,input.route,input.cargo,input.note].map(shortTitle).find(Boolean)||'未命名询盘'}
      try{return await auth('save',{inquiry:input,checkpoint:(!native&&!offlineQuote)||checkpoint})}
      catch(e){if(native&&snapshot.id&&attempt<3&&String(e).startsWith('记录已在其他窗口'))return write(attempt+1);throw e}
    }
    const saved=await write(0);
    unwritten.delete(snapshot.id);
    if(record.value!==doc)return true;
    if(fingerprint(doc)===mark)setDoc(saved);
    else {
      // A user can keep typing while a save completes. Carry over server updates only where this editor has not changed since the save started.
      const same=(a:unknown,b:unknown)=>JSON.stringify(a)===JSON.stringify(b);
      savedBase=clone(saved);baseline.value=fingerprint(saved);
      for(const k of ['id','revision','editSequence','draftPending','owner','ownerName','approved','updated'] as const)Object.assign(doc,{[k]:saved[k]});
      for(const k of ['title','autoTitle','number','customer','source','contact','received','route','cargo','stage','stageManual','note','rates'] as const){if(same(doc[k],before[k]))Object.assign(doc,{[k]:saved[k]});}
      for(const [key] of sections)if(same(doc.sections[key],before.sections[key]))doc.sections[key]=saved.sections[key];
      if(same(doc.workflow,before.workflow))doc.workflow=saved.workflow;
      else if(saved.workflow){
        const flow=workflow(doc),order=flow.order??={};
        for(const [key] of workflowPanels){const at=panelUpdated(saved,key);if(at&&at>(order[key]??0))order[key]=at;}
        if(saved.workflow.replySavedAt!==undefined)flow.replySavedAt=saved.workflow.replySavedAt;
        if(same(flow.replyTemplate,before.workflow?.replyTemplate))flow.replyTemplate=saved.workflow.replyTemplate;
        if(same(flow.replySide,before.workflow?.replySide))flow.replySide=saved.workflow.replySide;
        if(saved.workflow.replies){
          const current=new Map(flow.replies?.map(row=>[row.id,row])), started=new Map(before.workflow?.replies?.map(row=>[row.id,row]));
          for(const row of saved.workflow.replies){
            const live=current.get(row.id);
            if(same(live,started.get(row.id)))current.set(row.id,row);
            else if(live)live.savedAt=row.savedAt;
          }
          flow.replies=[...current.values()];
        }
      }
    }
    savedAt.value=new Date().toLocaleTimeString(undefined,{hour12:false});
    if(native)await auth('recovery',{id:snapshot.id,value:null}).catch(()=>{});
    void refresh().catch(()=>{});if(checkpoint&&historyOpen.value)await loadHistory().catch(e=>{error.value=String(e)});
    return true;
  }catch(e){
    error.value=String(e);
    if(native){
      const value={inquiry:clone(doc),base:original};
      try{await auth('recovery',{id:doc.id,value});unwritten.delete(doc.id);error.value+=' · '+t('已保存恢复草稿，重新打开可继续编辑。')}
      catch(backup){unwritten.set(doc.id,value);error.value+=' · '+t('未能写入磁盘，可重新打开这条询盘重试。')+' · '+String(backup)}
    }
    return false;
  }finally{saving.value=false}
}
function queuePersist(checkpoint=false){
  const session=editorSession;
  return queueWrite(()=>editorSession===session?persistNow(checkpoint):Promise.resolve(true));
}
const checkpoint=singleFlight(()=>queuePersist(true));
function persist(updateVersion=false){return updateVersion?checkpoint():queuePersist()}
watch(()=>fingerprint(record.value),()=>{if(debounce)clearTimeout(debounce);if(!leaving.value&&view.value==='detail'&&dirty.value&&!historic.value)debounce=setTimeout(()=>void persist(),native?autoSeconds.value*1000:1200)});
watch([term,status],()=>{if(searchDebounce)clearTimeout(searchDebounce);searchDebounce=setTimeout(()=>void refresh().catch(e=>error.value=String(e)),180)});
async function getRecovery(id:number):Promise<UnsavedInquiry|null>{
  if(!native)return null;
  return unwritten.get(id)||await auth('recovery',{id}).catch(()=>null);
}
function applyRecovery(d:Inquiry,r:UnsavedInquiry|null){
  if(r?.inquiry){record.value=r.inquiry;savedBase=r.base||clone(d);baseline.value=fingerprint(savedBase);error.value='已恢复上次未能写入台账的草稿。'}
}
async function hideFloats():Promise<boolean>{
  if(!native||!token.value)return true;
  const marker=crypto.randomUUID(),results=collectFloatWrites();
  let stop:UnlistenFn|undefined,stopClosed:UnlistenFn|undefined;
  try{
    stop=await listen<{request:string;label:string;result:DraftWrite}>('quote-float-flushed',e=>{if(e.payload.request===marker)results.receive(e.payload.label,e.payload.result)});
    stopClosed=await listen<string>('quote-float-closed',e=>results.receive(e.payload,'saved'));
    const windows:string[]=await auth('float_flush_request',{request:marker});
    const writes=await results.wait(windows,9000);
    if(writes.every(w=>w==='saved')){floating.value=false;return true}
    error.value='有悬浮窗尚未保存，已保留原窗口。请检查提示后重试。';
    return false;
  }catch(e){
    if(String(e)==='未知询盘操作'){
      // The old host cannot confirm flushes. Proceed only when none of its notes are visible.
      try{
        const notes=(await getAllWindows()).filter(w=>['quote-goods','quote-business','quote-truck'].includes(w.label));
        if(!(await Promise.all(notes.map(w=>w.isVisible()))).some(Boolean)){floating.value=false;return true}
        error.value=t('请先保存并收回旧开发版的悬浮便笺，再关闭工作台。');return false;
      }catch{/* Keep the window open if the old host cannot confirm its state. */}
    }
    error.value=String(e);return false;
  }finally{stop?.();stopClosed?.()}
}
function leaveDetails(){
  if(leaveTask)return leaveTask;
  if(view.value!=='detail')return Promise.resolve(true);
  leaving.value=true;
  if(debounce)clearTimeout(debounce);
  leaveTask=(async()=>{
    await nextTick();
    error.value='';
    const closedFloats=await queueFloats(hideFloats);
    if(!closedFloats)return false;
    const floatNotice=error.value;
    do {if(!await persist())break;} while(dirty.value&&!historic.value);
    if(floatNotice&&!error.value.includes(floatNotice))error.value=[error.value,floatNotice].filter(Boolean).join(' · ');
    record.value=null;savedBase=null;baseline.value='';historic.value=null;historyOpen.value=false;++historyRequest;++editorSession;
    view.value='list';
    return closedFloats&&unwritten.size===0;
  })().finally(()=>{leaving.value=false;leaveTask=null});
  return leaveTask;
}
async function prepareClose(){
  ++detailRequest;
  if(leaveTask||view.value==='detail')return leaveDetails();
  return await queueFloats(hideFloats)&&unwritten.size===0;
}
const unregisterClose=native?registerDesktopCloseWork(prepareClose):undefined;
watch(()=>props.active,active=>{if(!active){if(view.value==='detail')void navigate('list');else ++detailRequest}});
async function navigate(target:View){const seq=++detailRequest;if(!await leaveDetails()||seq!==detailRequest)return;historic.value=null;historyOpen.value=false;view.value=target;if(['directory','accounts'].includes(target)){term.value='';status.value='';await refresh()}if(target==='accounts'&&user.value?.isAdmin)await run(loadAccounts)}
async function open(id:number,pin=true,hit?:Section){
  const seq=++detailRequest;
  if(!await leaveDetails())return;
  if(seq!==detailRequest||desktopClosing.value)return;
  try{
    error.value='';
    const [d,r]=await Promise.all([auth('get',{id}) as Promise<Inquiry>,getRecovery(id)]);
    if(seq!==detailRequest||!props.active)return;
    ++editorSession;setDoc(d);applyRecovery(d,r);seedPanels(record.value!,false,hit);tab.value=hit||'goods';view.value='detail';history.value=null;historyOpen.value=false;
    if(pin&&native)await queueFloats(async()=>{
      if(seq===detailRequest&&!leaving.value&&record.value?.id===id){await auth('float_show',{id});floating.value=true}
      return true;
    });
  }catch(e){if(seq===detailRequest)error.value=String(e)}
}
async function create(){
  const seq=++detailRequest;
  if(!await leaveDetails())return;
  const d:Inquiry=blank(),r=await getRecovery(0);
  if(native&&!r)try{d.number=await auth('reserve_number')}catch(e){error.value=String(e)}
  if(seq!==detailRequest||!props.active||desktopClosing.value)return;
  ++editorSession;setDoc(d);applyRecovery(d,r);seedPanels(record.value!,true);view.value='detail';tab.value='original';historyOpen.value=false;history.value=null;
  await nextTick();document.querySelector<HTMLInputElement>('.quote-title-input')?.focus();
}
async function floatShow(){
  if(togglingFloats.value)return;
  togglingFloats.value=true;
  try{await queueFloats(async()=>{if(leaving.value||!record.value)return true;try{if(floating.value)return hideFloats();if((!record.value.id||dirty.value)&&!(await persist())||!record.value?.id){error.value=error.value||'请先输入任意询盘内容';return false}if(!leaving.value){await auth('float_show',{id:record.value.id});floating.value=true}return true}catch(e){error.value=String(e);return false}})}
  finally{togglingFloats.value=false}
}
async function loadCurrent(){
  const id=record.value?.id,seq=detailRequest;if(!id)return;
  const stillCurrent=()=>seq===detailRequest&&record.value?.id===id&&!leaving.value;
  await run(async()=>{
    if(!await persist()||!stillCurrent())return;
    const latest=await auth('get',{id});
    if(!stillCurrent()||dirty.value)return;
    setDoc(latest);historic.value=null;
    if(historyOpen.value)await loadHistory();
    if(stillCurrent())toastMessage('已载入最新记录');
  });
}
async function review(decision:string){
  const id=record.value?.id,seq=detailRequest;
  if(!id||!await persist()||record.value?.id!==id||seq!==detailRequest||leaving.value)return;
  const revision=record.value.revision,note=reviewNote.value;
  await run(async()=>{
    const saved=await auth('review',{id,revision,decision,note});
    if(seq!==detailRequest||record.value?.id!==id||leaving.value)return;
    if(!dirty.value)setDoc(saved);
    if(reviewNote.value===note)reviewNote.value='';
    await refresh();if(historyOpen.value)await loadHistory();toastMessage(decision==='approved'?'审核通过，已记录当前版本':'已记录审核意见');
  });
}
async function loadHistory(){const id=record.value?.id;if(!id)return;const seq=++historyRequest;const result:History=await auth('history',{id});if(seq===historyRequest&&record.value?.id===id&&!leaving.value){history.value=result;historyOpen.value=true}}
async function showVersion(revision:number){
  const id=record.value?.id,seq=detailRequest;
  if(!id||!await persist()||record.value?.id!==id||seq!==detailRequest)return;
  await run(async()=>{const saved=await auth('version',{id,revision});if(record.value?.id===id&&seq===detailRequest&&!dirty.value&&!leaving.value){historic.value=saved;latestReply(saved)}});
}
async function restoreVersion(){
  const current=record.value,version=historic.value;if(!current||!version||leaving.value)return;
  const draft={...clone(version),id:current.id,owner:current.owner,ownerName:current.ownerName,number:current.number,revision:current.revision,editSequence:current.editSequence,approved:current.approved,draftPending:current.draftPending};
  historic.value=null;record.value=draft;latestReply(draft);
  if(await persist())toastMessage('已载入历史内容。点击保存并更新可创建新版本。');
}
function addRate(){if(record.value){record.value.rates.push(emptyRate());touch('business')}}
const formalRates=(d:Inquiry)=>d.rates.map((r,i)=>({r,i})).filter(({r})=>r.kind!=='truck');
function removeRate(index:number){
  const d=record.value;if(!d||historic.value)return;
  d.rates.splice(index,1);
  touch('business');
}
const openPanels=ref(new Set<Panel>()),panelOrder=ref<Panel[]>([]),askIndex=ref<Partial<Record<Ask,number>>>({});
const modelDialog=ref(''),aiBusy=ref(false);
type ReplyTemplate={id:string;name:string;match:string;text:string;html?:string;fallback:boolean;sourceId?:string};
const templates=ref<ReplyTemplate[]>([]);
const companyDefault=ref<ReplyTemplate|null>(null);
const genericTemplate=computed(()=>({text:styles.value.reply?.template??defaultStyles.template,html:styles.value.reply?.templateHtml||''}));
function editGeneric(block:Block){styles.value.reply={...(styles.value.reply||defaultStyles),template:block.text,templateHtml:block.html}}
const openReply=ref<string|null>(null);
const replies=computed(()=>displayed.value?replyRows(displayed.value).reverse():[]);
const replySearch=ref('');
function selectReply(id:string|null){openReply.value=id;replySearch.value='';}
function latestReply(d:Inquiry){selectReply(replyRows(d).at(-1)?.id??null)}
async function toggleReply(id:string){await finishPastes();selectReply(openReply.value===id?null:id)}
const replyClock=computed(()=>new Intl.DateTimeFormat(locale.value,{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23'}));
const replyTime=(at:number)=>replyClock.value.format(at);
const matchingTemplates=computed(()=>{
  const search=replySearch.value.trim().toLocaleLowerCase();
  return search?templates.value.filter(r=>[r.name,r.match].join(' ').toLocaleLowerCase().includes(search)):templates.value;
});
async function setCompanyDefault(rule:ReplyTemplate|null){await run(async()=>{const value=rule?{...rule,id:'company',sourceId:rule.id}:null;await auth('company_template',{value});companyDefault.value=value;toastMessage('公司默认模板已更新')})}
const panelLabel=(p:Panel)=>workflowPanels.find(([k])=>k===p)?.[1]||p;
const recordLabel=(d:Inquiry)=>d.number||(d.id?'CMZY'+String(d.id).padStart(8,'0'):'');
const unitLabel=(v:string)=>t(({KG:'每千克（KG）',票:'每票货（每票货运单）',车:'每车（整车）','ALL IN':'总价（ALL IN）'} as Record<string,string>)[v]||v);
function workflow(d:Inquiry){return d.workflow??={}}
function touch(p:Panel){if(record.value){const order=workflow(record.value).order??={};if(p==='details'||panelHasContent(record.value,p))order[p]=Date.now();else delete order[p];}}
function seedPanels(d:Inquiry,created=false,hit?:Section){
  const rest=workflowPanels.map(([k])=>k).filter(k=>k!=='details');
  if(!created)rest.sort((a,b)=>Number(panelHasContent(d,b))-Number(panelHasContent(d,a))||panelUpdated(d,b)-panelUpdated(d,a));
  panelOrder.value=['details',...rest];askIndex.value={};latestReply(d);
  openPanels.value=new Set<Panel>(created?['details','original']:[hit||rest[0]]);
}
async function togglePanel(p:Panel){
  if(openPanels.value.has(p)){if(p==='reply')await finishPastes();openPanels.value.delete(p);}
  else {openPanels.value.add(p);if(p==='reply'&&displayed.value)latestReply(displayed.value);}
}
function updateBlock(key:Section,value:Block){
  const d=record.value;if(!d||historic.value)return;
  if(!hasBlock(value))value={html:'',text:''};
  const previous=d.sections[key];if(previous.html===value.html&&previous.text===value.text)return;d.sections[key]=value;touch(key);
  if(key==='goods')for(const name of ['businessAsk','truckAsk'] as const){const old=d.sections[name];if(!hasBlock(old)||old.text===askText(previous.text,name)){const text=askText(value.text,name);d.sections[name]=text===value.text?clone(value):fromText(text)}}
}
function askPreviews(key:Ask){return displayed.value?[displayed.value.sections[key],...(displayed.value.workflow?.rounds?.[key]??[])]:[]}
function addAsk(key:Ask){if(!record.value)return;const rounds=workflow(record.value).rounds??={};if(!hasBlock(record.value.sections[key])&&!rounds[key]?.length){askIndex.value[key]=0;return}(rounds[key]??=[]).push(fromText(askText(record.value.sections.goods.text,key)));askIndex.value[key]=rounds[key]!.length;touch(key)}
function setAsk(key:Ask,i:number,value:Block){if(!record.value||historic.value)return;if(i===0)updateBlock(key,value);else{const rounds=record.value.workflow?.rounds?.[key];if(rounds)rounds[i-1]=value;touch(key)}}
function selectStage(e:Event){if(record.value){const v=(e.target as HTMLSelectElement).value;record.value.stageManual=!!v;record.value.stage=v||inferredStage(record.value)}}
async function scan(images:string[]){const out=await auth('ai_scan',{images});if(out.needsModel){modelDialog.value='文字扫描';return}return out.text as string|undefined}
async function translate(text:string,language:string){
  if(offlineQuote)throw Error('离线版无法连接翻译模型。');
  const out=await auth('ai_translate',{text,language});if(out.needsModel)throw Error('请先在连接与设置中配置询盘 AI 模型。');return out.text as string;
}
async function aiFill(target:string){
  if(aiBusy.value)return;
  aiBusy.value=true;error.value='';
  const session=editorSession,startedView=view.value,startedToken=token.value;
  const text=record.value?.sections.original.text||'';
  const current=()=>editorSession===session&&view.value===startedView&&token.value===startedToken&&!leaving.value&&!historic.value&&props.active;
  try{const out=await auth('ai_fill',{target,text});
    if(!current())return;
    if(out.needsModel){modelDialog.value='询盘 AI 填充';return}
    if(out.pendingRules){toastMessage('此区块的填充规则尚未配置。');return}
    const d=record.value;
    if(d&&target==='details'){
      if(d.sections.original.text!==text){toastMessage('原文已修改，请重新生成。');return;}
      for(const key of ['title','customer','contact','route','cargo'] as const){const val=out.fields?.[key];if(typeof val==='string'&&val.trim()&&(!d[key]||key==='title'&&d.autoTitle)){d[key]=[...val.trim()].slice(0,key==='title'?200:3000).join('');if(key==='title')d.autoTitle=false}}
      toastMessage('已根据原文填入空白字段，请核对内容。');
    }
  }catch(e){if(current())error.value=String(e)}finally{aiBusy.value=false}
}
function newTemplate(){templates.value.push({id:crypto.randomUUID(),name:'',match:'',text:defaultStyles.template,fallback:false})}
function replyFromTemplate(d:Inquiry,id?:string){
  const goods=d.sections.goods.text.trimStart().toUpperCase(),term=goods.slice(0,3),full=goods.match(/^[A-Z]+/)?.[0];
  const keys=(x:ReplyTemplate)=>x.match.split(/[,，;；\n]+/).map(k=>k.trim().toUpperCase()).filter(Boolean);
  const rule=id?(id==='company'?companyDefault.value:templates.value.find(x=>x.id===id)):templates.value.find(x=>keys(x).some(k=>k===term||k===full))||templates.value.find(x=>keys(x).some(k=>goods.includes(k)))||templates.value.find(x=>x.fallback)||companyDefault.value;
  return {template:rule?.id||'default',block:fillRichTemplate(rule?{html:rule.html||'',text:rule.text}:genericTemplate.value,d)};
}
function setReplySide(id:string,side:ReplySide){const d=record.value;if(!d||historic.value)return;if(id===firstReply)workflow(d).replySide=side;else {const row=d.workflow?.replies?.find(r=>r.id===id);if(row)row.side=side;}}
function setReplyBlock(id:string,block:Block){
  const d=record.value;if(!d||historic.value)return;
  const old=replyRows(d).find(row=>row.id===id)?.block;
  const plain=(b:Block)=>!/<(?!\/?(?:p|div|br)\b)|<(?:p|div|br)\s+[^>]/i.test(b.html);
  const same=(a:Block,b:Block)=>a.text.trim()===b.text.trim()&&(a.html===b.html||plain(a)&&plain(b));
  if(old&&same(old,block))return;
  const prior=savedBase&&replyRows(savedBase).find(row=>row.id===id)?.block;
  if(prior&&same(prior,block))block=clone(prior);
  if(id===firstReply)d.sections.reply=block;
  else {const row=d.workflow?.replies?.find(row=>row.id===id);if(row)row.block=block;}
}
async function chooseReplyTemplate(reply:string,id:string){
  const d=record.value,session=editorSession;if(!d||historic.value||reading.value||!id)return;
  await finishPastes();
  if(editorSession!==session||d!==record.value||historic.value||leaving.value)return;
  const {template,block}=replyFromTemplate(d,id);
  if(reply===firstReply)workflow(d).replyTemplate=template;
  else {const row=d.workflow?.replies?.find(row=>row.id===reply);if(row)row.template=template;}
  setReplyBlock(reply,block);
}
async function addReply(side:ReplySide='mine'){
  const session=editorSession;if(!record.value||historic.value)return;
  await finishPastes();
  const d=record.value;if(!d||editorSession!==session||leaving.value||historic.value)return;
  const rows=replyRows(d),flow=workflow(d);
  if(rows.length>=100){error.value='每条询盘最多保存 100 条客户报价回复。';return;}
  const entry={...(side==='mine'?replyFromTemplate(d):{template:'',block:{html:'',text:''}}),side};
  let id=firstReply;
  if(rows.length){id=crypto.randomUUID();(flow.replies??=[]).push({id,...entry});}
  else {flow.replyTemplate=entry.template;flow.replySide=entry.side;d.sections.reply=entry.block;}
  reading.value=false;openPanels.value.add('reply');selectReply(id);
}
async function saveTemplates(){await finishPastes();await run(async()=>{await auth('pref',{key:'reply-templates',value:templates.value});await auth('pref',{key:'styles',value:styles.value});const source=templates.value.find(r=>r.id===companyDefault.value?.sourceId);if(native&&user.value?.isAdmin&&source){const value={...source,id:'company',sourceId:source.id};await auth('company_template',{value});companyDefault.value=value;}toastMessage('模板已保存')})}
async function copyText(text:string,rich?:string,section?:Section){try{if(section==='businessAsk'||section==='truckAsk'){const cut=askText(text,section);if(cut!==text){text=cut;rich=undefined}}
  if(section==='reply'){const {font,size}=replyCopyStyle();rich=mailHTML(rich||fromText(text).html,font,size);}
  if(rich&&navigator.clipboard.write&&typeof ClipboardItem!=='undefined')try{await navigator.clipboard.write([new ClipboardItem({'text/plain':new Blob([text],{type:'text/plain'}),'text/html':new Blob([section==='reply'?rich:cleanHTML(rich)],{type:'text/html'})})]);}catch{await navigator.clipboard.writeText(text)}else await navigator.clipboard.writeText(text);toastMessage('已复制')}catch(e){error.value='无法复制：'+String(e)}}
function textParts(value:string){const t=term.value.trim();if(!t)return[{text:value,hit:false}];const lower=value.toLocaleLowerCase(),needle=t.toLocaleLowerCase(),result:{text:string;hit:boolean}[]=[];let p=0,i=0;while((i=lower.indexOf(needle,p))>=0){if(i>p)result.push({text:value.slice(p,i),hit:false});result.push({text:value.slice(i,i+t.length),hit:true});p=i+t.length}if(p<value.length)result.push({text:value.slice(p),hit:false});return result}
function hit(d:Inquiry){const t=term.value.trim().toLowerCase();if(!t)return undefined;return sections.find(([k])=>k==='reply'?replyRows(d).some(row=>row.block.text.toLowerCase().includes(t)):d.sections[k]?.text.toLowerCase().includes(t))?.[0]}
function snippet(d:Inquiry){const k=hit(d);if(!k)return d.note;const v=k==='reply'?replyRows(d).find(row=>row.block.text.toLowerCase().includes(term.value.trim().toLowerCase()))?.block.text||'':d.sections[k].text;const i=v.toLowerCase().indexOf(term.value.toLowerCase());return `${sections.find(([s])=>s===k)?.[1]}：${i>14?'…':''}${v.slice(Math.max(0,i-14),i+term.value.length+65)}`}
async function signOut(){if(!await prepareClose())return;await run(async()=>{await auth('logout');signedOut()})}
async function loadAccounts(){accounts.value=await auth('users');supervisorChoice.value=currentSupervisor.value}
async function addUser(){await run(async()=>{await auth('user_create',newUser.value);newUser.value={username:'',password:''};await loadAccounts();toastMessage('业务员账号已创建')})}
async function toggleUser(u:User){await run(async()=>{await auth('user_change',{id:u.id,active:!u.active});await loadAccounts()})}
async function toggleAdmin(u:User){await run(async()=>{await auth('user_set_admin',{username:u.username,grant:!u.isAdmin});await loadAccounts();toastMessage(u.isAdmin?'已撤销管理员权限':'已授予管理员权限')})}
async function assignSupervisor(){await run(async()=>{await auth('user_set_supervisor',{username:supervisorChoice.value||null});user.value=await auth('me');await loadAccounts();await refresh();toastMessage(currentSupervisor.value?'主管已设为 '+currentSupervisor.value:'已取消主管指定')})}
function selectPasswordUser(u:User){passwords.value={id:u.id,username:u.username,password:'',oldPassword:''}}
async function changePassword(){await run(async()=>{const own=passwords.value.id===user.value?.id;await auth('user_change',passwords.value);passwords.value={id:0,username:'',password:'',oldPassword:''};if(own){await auth('logout').catch(()=>{});signedOut();toastMessage('密码已修改，请重新登录')}else toastMessage('密码已重置，此账号的旧会话已失效')})}
async function checkSession(){
  if(!user.value)return;
  const previous=user.value,oldToken=token.value;
  let latest:User;
  try{latest=await auth('me')}catch(e){
    if(token.value!==oldToken||!String(e).includes('登录已过期'))return;
    if(native)await auth('float_hide_all').catch(()=>{});
    if(token.value!==oldToken)return;
    ++detailRequest;++editorSession;unwritten.clear();signedOut();error.value='登录已过期或账号已停用，请重新登录';return;
  }
  if(token.value!==oldToken)return;
  user.value=latest;
  if(previous.isSupervisor===latest.isSupervisor&&previous.isAdmin===latest.isAdmin)return;
  if(previous.isSupervisor&&!latest.isSupervisor){
    if(record.value&&record.value.owner!==latest.id){++detailRequest;++editorSession;record.value=null;baseline.value='';historic.value=null;history.value=null;view.value='list'}
    for(const [id,d] of unwritten)if(d.inquiry.id&&d.inquiry.owner!==latest.id)unwritten.delete(id);
    if(native)await auth('float_hide_all').catch(e=>{error.value=String(e)});
  }
  try{if(view.value==='accounts'&&latest.isAdmin)await loadAccounts();await refresh()}catch(e){error.value=String(e)}
}
function editStyle(key:string,value:string|number){styles.value[styleTab.value]={...styleValue.value,[key]:value}}
async function saveStyles(){await run(async()=>{await auth('pref',{key:'styles',value:styles.value});toastMessage('模块字体和报价模板已保存')})}
async function exportRecord(){if(!(await persist())||!record.value)return;const d=record.value;const text=[d.title,`${d.received} · ${d.customer} · ${d.route}`,`版本 ${d.revision} · ${d.approved?'已审核':'未审核'}`,...sections.flatMap(([k,label])=>['\n'+label,d.sections[k]?.text||'']), '\n内部备注',d.note].join('\n');if(offlineQuote){exportLocalQuoteText(`询盘-${d.id}.txt`,text);return}const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([text],{type:'text/plain;charset=utf-8'}));a.download=`询盘-${d.id}.txt`;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)}
function keydown(e:KeyboardEvent){if(leaving.value||!(e.ctrlKey||e.metaKey)||!document.querySelector('.quote-desk')?.getClientRects().length)return;if(e.key.toLowerCase()==='s'&&view.value==='detail'){e.preventDefault();void persist(true)}if(e.key.toLowerCase()==='f'){e.preventDefault();void navigate('list').then(()=>nextTick(()=>document.querySelector<HTMLInputElement>('.quote-search input')?.focus()))}}
async function syncMobileChanges(){if(!user.value||busy.value||saving.value||!document.querySelector('.quote-desk')?.getClientRects().length)return;try{await refresh();const doc=record.value;if(view.value==='detail'&&doc?.id&&!dirty.value&&!historic.value){const latest=await auth('get',{id:doc.id});if(record.value===doc&&!dirty.value&&!historic.value&&(latest.revision!==doc.revision||latest.approved!==doc.approved))setDoc(latest)}}catch{/* Foreground operations report connection errors. */}}
let unfloat:UnlistenFn|undefined,unauto:UnlistenFn|undefined;
function flushWhenHidden(){if(document.hidden&&dirty.value&&!historic.value)void persist();}
onMounted(async()=>{
  window.addEventListener('keydown',keydown);
  if(offlineQuote)document.addEventListener('visibilitychange',flushWhenHidden);
  if(native){
    unlisten=await listen<number>('quote-changed',async e=>{
      if(!user.value)return;
      void refresh().catch(()=>{});
      if(record.value?.id!==e.payload||leaving.value)return;
      try{
        if(!saving.value&&!dirty.value&&!historic.value){
          const latest:Inquiry=await auth('get',{id:e.payload}),current=record.value;
          if(current?.id===e.payload&&!leaving.value&&!dirty.value&&!saving.value&&!historic.value&&
            (latest.editSequence??0)>=(current.editSequence??0)&&latest.revision>=current.revision)setDoc(latest);
        }
        if(record.value?.id===e.payload&&historyOpen.value&&!leaving.value)await loadHistory();
      }catch(e){error.value=String(e)}
    });
    unfloat=await listen<boolean>('quote-floats-visible',e=>{floating.value=e.payload});
    unauto=await listen<number>('quote-autosave-seconds',e=>{autoSeconds.value=e.payload});
    void invoke<number>('quote_autosave_settings').then(value=>{if(value>0)autoSeconds.value=value}).catch(()=>{});
  }
  await boot();
  if(!offlineQuote)poll=setInterval(()=>{void checkSession();if(!native)void syncMobileChanges()},15000);
});
onUnmounted(()=>{unauto?.();unfloat?.();unlisten?.();unregisterClose?.();window.removeEventListener('keydown',keydown);document.removeEventListener('visibilitychange',flushWhenHidden);if(poll)clearInterval(poll);if(debounce)clearTimeout(debounce);if(searchDebounce)clearTimeout(searchDebounce);if(toast)clearTimeout(toast)});
</script>
<template>
<div class="quote-desk" :inert="leaving||desktopClosing">
<div v-if="modelDialog" class="veil" @click.self="modelDialog=''"><section class="modal" role="dialog" aria-modal="true" :aria-label="t('需要连接模型')"><div class="modal-head"><h2>{{t('需要连接模型')}}</h2><button class="icon-btn" @click="modelDialog=''" :aria-label="t('关闭')"><X :size="17"/></button></div><p>{{t('请在连接与设置中配置对应的 API Key 和模型。')}} {{t(modelDialog)}}</p><button class="btn primary" @click="modelDialog='';emit('openSettings')">{{t('前往连接与设置')}}</button></section></div>
<div v-if="error" class="quote-error" role="alert"><span>{{t(error)}}</span><button :aria-label="t('关闭错误提示')" @click="error=''">×</button></div><div v-if="notice" class="quote-toast" role="status">{{t(notice)}}</div>
<header v-if="booting" class="quote-heading quote-ledger-heading" aria-busy="true">
  <div><p class="eyebrow"><span></span> CHIMON <b aria-hidden="true">/</b> QUOTE DESK</p><h1>{{ t('询盘与报价') }}</h1><p class="quote-muted" role="status">{{ t('正在打开询盘工作台…') }}</p></div>
</header>
<section v-else-if="!user&&!offlineQuote" class="quote-auth">
  <div class="quote-auth-body">
    <p class="eyebrow"><span></span> CHIMON <b aria-hidden="true">/</b> QUOTE DESK</p>
    <h1>{{needsSetup?t('建立询盘管理员账号'):t('登录询盘工作台')}}</h1>
    <p class="quote-muted">{{needsSetup?t('首次使用时请创建管理员账号，之后可添加同事并指定主管。'):t('使用个人工作账号登录。')}}</p>
    <form @submit.prevent="signIn">
      <label class="field">{{ t('用户名') }}<input v-model="login.username" autocomplete="username" maxlength="80" required></label>
      <label class="field">{{ t('密码') }}<input v-model="login.password" type="password" :autocomplete="needsSetup?'new-password':'current-password'" required></label>
      <label class="quote-check"><input v-model="login.remember" type="checkbox">{{ t('在此设备上记住密码') }}</label>
      <label class="quote-check"><input v-model="login.auto" type="checkbox">{{ t('30 天内免登录') }}</label>
      <button class="btn primary" :disabled="busy||!(native||mobile)||(mobile&&needsSetup)"><ShieldCheck :size="16"/>{{busy?t('正在登录…'):needsSetup?t('创建管理员账号'):t('登录')}}</button>
    </form>
    <small v-if="mobile">{{needsSetup?t('请先在电脑测试版创建询盘管理员账号'):t('使用电脑测试版的询盘账号')}}</small><small v-else>{{ t('本机账号 · 询盘保存在此设备') }}</small>
  </div>
</section>
<template v-else-if="user">
<div class="quote-topnav">
  <nav class="quote-tabs" :aria-label="t('询盘模块')">
    <button :aria-current="view==='list'||view==='detail'?'page':undefined" @click="navigate('list')"><Inbox :size="15"/>{{ t('询盘台账') }}</button>
    <button :aria-current="view==='directory'?'page':undefined" @click="navigate('directory')"><Network :size="15"/>{{ t('供应商与航线') }}</button>
    <button :aria-current="view==='styles'?'page':undefined" @click="navigate('styles')"><Settings2 :size="15"/>{{ t(mobile?'字体与模板':'模板管理') }}</button>
    <button v-if="native" :aria-current="view==='accounts'?'page':undefined" @click="navigate('accounts')"><Users :size="15"/>{{user.isAdmin?t('账号管理'):t('我的账号')}}</button>
  </nav>
  <div v-if="!offlineQuote" class="quote-user"><div class="quote-user-id"><strong>{{user.username}}</strong><small>{{accessLabel(user)}}</small></div><button class="icon-btn" :aria-label="t('退出询盘账号')" :title="t('退出询盘账号')" @click="signOut"><LogOut :size="16"/></button></div>
</div>
<template v-if="view==='list'">
<header class="quote-heading quote-ledger-heading">
  <div><p class="eyebrow"><span></span> CHIMON <b aria-hidden="true">/</b> QUOTE DESK</p><h1>{{ t('询盘台账') }}</h1><p class="quote-muted">{{ t('按收件时间查找询盘、报价和审核记录。') }}</p></div>
  <button class="btn primary" @click="create"><Plus :size="16"/>{{ t('新建询盘') }}</button>
</header>
<div class="quote-ledger">
  <div class="quote-toolbar">
    <label class="quote-search"><Search :size="16"/><input v-model="term" type="search" :placeholder="t('搜索询盘、开发信、客户、备注…')" :aria-label="t('搜索全部可见业务内容')"><kbd>Ctrl + F</kbd></label>
    <div class="quote-segments" role="group" :aria-label="t('按收件时间分组')"><button :aria-pressed="group==='day'" @click="group='day'">{{ t('按日') }}</button><button :aria-pressed="group==='month'" @click="group='month'">{{ t('按月') }}</button></div>
  </div>
  <div class="quote-list-tools">
    <div class="quote-filters" role="group" :aria-label="t('审核状态')"><button :aria-pressed="status===''" @click="status=''">{{ t('全部') }}</button><button :aria-pressed="status==='pending'" @click="status='pending'">{{ t('未审核') }}</button><button :aria-pressed="status==='approved'" @click="status='approved'">{{ t('已审核') }}</button></div>
    <div v-if="rows.length||sourceFilter||customerFilter" class="quote-ledger-filters">
      <label>{{ t('来源') }} <select v-model="sourceFilter"><option value="">{{ t('全部来源') }}</option><option v-for="v in sourceChoices" :key="v" :value="v">{{v}}（{{rows.filter(d=>d.source===v).length}}）</option></select></label>
      <label>{{ t('客户') }} <select v-model="customerFilter"><option value="">{{ t('全部客户') }}</option><option v-for="v in customerChoices" :key="v" :value="v">{{v}}（{{rows.filter(d=>d.customer===v).length}}）</option></select></label>
    </div>
  </div>
  <div v-if="!filteredRows.length" class="quote-empty"><Inbox :size="26" :stroke-width="1.25"/><h2>{{term||status||sourceFilter||customerFilter?t('没有匹配的询盘'):t('还没有询盘')}}</h2><p>{{term||status||sourceFilter||customerFilter?t('试试其他关键词，或清除筛选。'):t('新建询盘后，可以粘贴邮件或 WhatsApp 的客户原文。')}}</p></div>
  <template v-else>
    <div class="quote-ledger-columns" aria-hidden="true"><span>{{ t('收件') }}</span><span>{{ t('询盘摘要') }}</span><span>{{ t('审核') }}</span><span></span></div>
    <section v-for="[date,items] in groups" :key="date" class="quote-day">
      <button class="quote-day-header" :aria-expanded="!collapse.has(date)" @click="collapse.has(date)?collapse.delete(date):collapse.add(date)"><ChevronRight aria-hidden="true" :size="14"/><time :datetime="date">{{date}}</time><small>{{items.length}} {{ t('票') }}</small></button>
      <div v-if="!collapse.has(date)">
        <button v-for="d in items" :key="d.id" class="quote-record" :style="{'--quote-progress':progress(d)+'%'}" @click="open(d.id,true)">
          <time class="quote-record-time" :datetime="d.received"><span v-if="group==='month'">{{d.received.slice(5,10)}}</span>{{d.received.slice(11,16)}}</time>
          <span class="quote-record-text">
            <span class="quote-record-line">
              <strong :title="d.title"><template v-for="(part,i) in textParts(d.title)" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></strong>
              <b class="quote-source">{{recordLabel(d)}}</b>
              <small :title="[t(d.source),d.customer,d.route,d.cargo,d.contact,d.ownerName].filter(Boolean).join(' · ')"><template v-for="(part,i) in textParts([t(d.source),d.customer,d.route,d.cargo,d.contact,d.ownerName].filter(Boolean).join(' · '))" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></small>
            </span>
            <small v-if="term&&snippet(d)" class="quote-record-snippet"><template v-for="(part,i) in textParts(snippet(d))" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></small>
          </span>
          <span class="pill" :class="d.approved?'done':'review'">{{d.approved?t('已审核'):t('未审核')}}</span><ChevronRight class="quote-record-arrow" aria-hidden="true" :size="14"/>
          <span class="quote-record-stage quote-stage-summary" :aria-label="t('询盘进度')"><span v-for="[panel,label] in workflowPanels" :key="panel" :title="t(label)+' · '+t(panelHasContent(d,panel)?'已填写':'待填写')"><span class="quote-stage-dot" :class="{filled:panelHasContent(d,panel)}"></span><span class="quote-stage-short">{{t(summaryPanelNames[panel])}}</span><span class="sr-only">{{t(panelHasContent(d,panel)?'已填写':'待填写')}}</span></span></span>
        </button>
      </div>
    </section>
  </template>
  <p class="quote-ledger-totals" role="status"><span>{{ t('共') }} <b>{{filteredRows.length}}</b> {{ t('票') }}</span><span>{{ t('未审核') }} <b>{{pending}}</b> {{ t('票') }}</span></p>
</div>
<div v-if="term&&mailHits.length" class="quote-mail-results"><h2>{{ t('开发信记录 ·') }} {{mailHits.length}} {{ t('处匹配') }}</h2><button v-for="(m,i) in mailHits" :key="i" class="quote-mail-hit" @click="mailPreview=m"><strong>{{m.name}} · {{m.round?t('历史轮次 ')+m.round:t('当前稿')}}</strong><small>{{m.workbook}} · {{m.subject}}</small></button></div>
<div v-if="mailPreview" class="quote-panel"><div class="quote-section-heading"><h2>{{mailPreview.name}} · {{mailPreview.subject}}</h2><button class="icon-btn" :aria-label="t('关闭开发信预览')" @click="mailPreview=null"><X :size="16"/></button></div><p class="quote-mail-body"><template v-for="(part,i) in textParts(mailPreview.body+'\n'+mailPreview.note)" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></p><button class="text-btn" @click="emit('openMail',mailPreview)">{{ t('打开原开发信工作簿') }}</button></div>
</template>
<template v-if="view==='detail'&&record&&displayed">
<header class="quote-detail-top">
  <button class="text-btn" @click="navigate('list')"><ChevronLeft :size="14"/>{{ t('返回台账') }}</button>
  <div class="quote-file-meta"><span>{{record.id?recordLabel(record):t('新询盘')}}</span><span v-if="displayed.revision">{{ t('版本') }} {{displayed.revision}}</span><span>{{saving?t('保存中…'):dirty?t('待保存'):savedAt?t('已保存 ')+savedAt:record.id?t(record.draftPending?'草稿已保存':'已保存'):t('草稿')}}</span><span v-if="record.draftPending&&record.revision&& !historic">{{t('有未更新版本的草稿')}}</span></div>
  <div class="quote-detail-actions"><button class="btn subdued" :disabled="saving||!!historic||(!dirty&&!record.id)" @click="persist(true)"><Save :size="14"/>{{t('保存并更新')}}</button><button v-if="native" class="btn pink-outline" :disabled="busy||togglingFloats||!!historic" @click="floatShow"><PanelsTopLeft :size="15"/>{{t(togglingFloats?(floating?'正在保存…':'正在打开悬浮窗…'):floating?'收回悬浮窗':'悬浮在屏幕上')}}</button></div>
</header>
<div v-if="historic" class="quote-history-banner">{{ t('正在查看历史版本') }} {{historic.revision}}<button class="btn subdued" @click="historic=null;if(record)latestReply(record)">{{ t('回到当前版本') }}</button><button class="btn pink-outline" @click="restoreVersion">{{ t('用历史内容继续编辑') }}</button></div>
<p v-if="duplicate&&!historic" class="quote-duplicate" role="status">{{ t('可能与') }} {{recordLabel(duplicate)}} {{ t('同一客户、路线和日期。请核对是否已登记。') }}</p>
<div class="quote-detail-grid"><div class="quote-detail-content">
  <section v-for="panel in panelOrder" :key="panel" class="quote-stage-panel" :data-panel="panel">
    <header class="quote-stage-header">
      <button type="button" class="quote-stage-toggle" :aria-expanded="openPanels.has(panel)" @click="togglePanel(panel)"><ChevronRight :size="16"/><span class="quote-stage-dot" :class="{filled:panelHasContent(displayed,panel)}"></span>{{t(panelLabel(panel))}}</button>
      <button v-if="!historic&&panel==='reply'" class="icon-btn" type="button" :title="t('新增客户报价回复')" :aria-label="t('新增客户报价回复')" @click="addReply('mine')"><Plus :size="17"/></button>
      <button v-if="!historic&&panel==='reply'" class="text-btn" type="button" @click="addReply('customer')"><Plus :size="13"/>{{t('添加客户回复')}}</button>
    </header>
    <template v-if="openPanels.has(panel)">
      <template v-if="panel==='details'"><section class="quote-file-cover"><div class="quote-section-heading"><span class="quote-kicker">{{t('询盘资料')}}</span><button v-if="native&&!historic" class="btn subdued" :disabled="aiBusy" @click="aiFill('details')">{{t('AI 一键生成')}}</button></div><div class="quote-fields"><label class="field">{{t('询盘号')}}<input v-model.trim="displayed.number" :readonly="!!historic" maxlength="40"></label><label class="field quote-span-2">{{ t('询盘标题') }}<input v-model="displayed.title" @input="displayed.autoTitle=false" class="quote-title-input" :readonly="!!historic" maxlength="200" :placeholder="t('例如 青岛 → 新德里 · 轮胎模具')"></label><label class="field">{{ t('客户名称') }}<input v-model="displayed.customer" :readonly="!!historic"></label><label class="field">{{ t('客户来源') }}<select v-model="displayed.source" :disabled="!!historic"><option value="邮件">{{ t('邮件（默认）') }}</option><option>WhatsApp</option><option value="其他社媒">{{ t('其他社媒') }}</option><option value="其他">{{ t('其他') }}</option></select></label><label class="field">{{ t('收到时间') }}<input v-model="displayed.received" type="datetime-local" :readonly="!!historic"></label><label class="field">{{ t('联系人 / 邮箱 / WA') }}<input v-model="displayed.contact" :readonly="!!historic"></label><label class="field">{{ t('路线') }}<input v-model="displayed.route" :readonly="!!historic" placeholder="FOB QINGDAO → DEL"></label><label class="field">{{ t('件重体摘要') }}<input v-model="displayed.cargo" :readonly="!!historic" placeholder="135 KG · 1 CASE · 0.86 CBM"></label></div></section></template>
      <section v-else-if="panel==='reply'" class="quote-document quote-replies">
        <p v-if="!replies.length" class="quote-muted">{{t('暂无客户报价回复，点击 + 添加。')}}</p>
        <article v-for="row in replies" :key="row.id" class="quote-reply-row">
          <button class="quote-reply-summary" type="button" :aria-expanded="openReply===row.id" @click="toggleReply(row.id)">
            <ChevronRight :size="13" aria-hidden="true"/>
            <span>{{t(row.side==='customer'?'客户回复':'我的回复')}}</span>
            <time v-if="row.savedAt" :datetime="new Date(row.savedAt).toISOString()">{{replyTime(row.savedAt)}}</time>
            <span v-else>{{t(row.id===firstReply&&savedBase&&replyRows(savedBase).some(r=>r.id===firstReply)?'无历史保存时间':'尚未保存')}}</span>
          </button>
          <div v-if="openReply===row.id" class="quote-reply-editor">
            <div class="quote-document-actions">
              <button v-if="!mobile&&!historic" class="text-btn quote-reading-toggle" type="button" :aria-pressed="reading" @click="reading=!reading"><component :is="reading?Pencil:Eye" :size="14"/>{{t(reading?'返回编辑':'阅读预览')}}</button>
              <button class="text-btn" @click="copyText(row.block.text,row.block.html,'reply')"><Copy :size="13"/>{{t('复制本区块')}}</button>
              <label class="field quote-reply-side">{{t('回复方')}}<select :value="row.side||'mine'" :disabled="!!historic||reading" @change="setReplySide(row.id,($event.target as HTMLSelectElement).value as ReplySide)"><option value="mine">{{t('我的回复')}}</option><option value="customer">{{t('客户回复')}}</option></select></label>
              <button v-if="!historic&&!reading&&native" class="btn subdued" :disabled="aiBusy" @click="aiFill('reply')">{{t('AI 一键填充')}}</button>
            </div>
            <div v-if="!historic&&!reading&&row.side!=='customer'" class="quote-reply-templates">
              <label v-if="templates.length>=6" class="field">{{t('搜索回复模板')}}<input v-model="replySearch" type="search" :placeholder="t('模板名称或关键词')"/></label>
              <label class="field">{{t('选择回复模板')}}<select value="" :title="row.template?t('上次使用')+' · '+(row.template==='default'?t('通用模板'):row.template==='company'?companyDefault?.name:templates.find(r=>r.id===row.template)?.name):undefined" @change="chooseReplyTemplate(row.id,($event.target as HTMLSelectElement).value);($event.target as HTMLSelectElement).value=''"><option value="" disabled>{{t('选择回复模板')}}</option><option v-if="companyDefault" value="company">{{t('公司默认模板')}} · {{companyDefault.name}}</option><option value="default">{{t('通用模板')}}</option><option v-for="rule in matchingTemplates" :key="rule.id" :value="rule.id">{{rule.name||rule.match||t('未命名模板')}}</option></select></label>
              <small v-if="replySearch&&!matchingTemplates.length" class="quote-muted">{{t('没有匹配的回复模板')}}</small>
              <small v-else-if="!templates.length" class="quote-muted">{{t('在模板管理添加并保存后，自建模板会出现在这里。')}}</small>
            </div>
            <QuoteEditor :key="displayed.id+'-'+row.id+'-'+!!historic" :model-value="row.block" @update:model-value="setReplyBlock(row.id,$event)" v-bind="sectionStyle('reply')" :readonly="!!historic||reading" :scan="native?scan:undefined" label="客户报价回复"/>
            <QuoteTranslation v-if="!offlineQuote" :key="'translation-'+displayed.id+'-'+row.id+'-'+!!historic" :text="row.block.text" :side="row.side||'mine'" :translate="translate"/>
          </div>
        </article>
      </section>
      <section v-else class="quote-document">
        <div class="quote-document-actions">
          <button v-if="!mobile&&!historic" class="text-btn quote-reading-toggle" type="button" :aria-pressed="reading" @click="reading=!reading"><component :is="reading?Pencil:Eye" :size="14"/>{{ t(reading?'返回编辑':'阅读预览') }}</button>
          <button class="text-btn" @click="copyText(displayed.sections[panel].text,displayed.sections[panel].html,panel)"><Copy :size="13"/>{{ t('复制本区块') }}</button>
        </div>
        <template v-if="panel==='businessAsk'||panel==='truckAsk'">
          <div class="quote-ask-rounds">
            <template v-for="(block,i) in askPreviews(panel)" :key="i">
              <button class="quote-ask-summary" type="button" @click="askIndex[panel]=askIndex[panel]===i?-1:i"><span>{{t('第 {count} 次询问',{count:i+1})}}</span><small>{{block.text||t(hasBlock(block)?'图片':'空白文案')}}</small><ChevronRight :size="14"/></button>
              <QuoteEditor v-if="askIndex[panel]===i||!hasBlock(block)&&!i&&askIndex[panel]===undefined" :model-value="block" @update:model-value="setAsk(panel,i,$event)" v-bind="sectionStyle(panel)" :readonly="!!historic||reading" :scan="native?scan:undefined" :label="panelLabel(panel)"/>
            </template>
            <button v-if="!historic" type="button" class="btn subdued" @click="addAsk(panel)"><Plus :size="15"/>{{t('新增询问文案')}}</button>
          </div>
        </template>
        <QuoteEditor v-else :key="displayed.id+'-'+panel+'-'+!!historic" :model-value="displayed.sections[panel]" @update:model-value="updateBlock(panel,$event)" v-bind="sectionStyle(panel)" :readonly="!!historic||reading" :scan="native?scan:undefined" :label="panelLabel(panel)" :cargo-tools="panel==='goods'"/>
        <QuoteTranslation v-if="panel==='original'&&!offlineQuote" :key="'original-translation-'+displayed.id+'-'+!!historic" :text="displayed.sections.original.text" side="customer" :translate="translate"/>
      <section v-if="panel==='business'" class="quote-rate-editor" @input="touch('business')"><div class="quote-section-heading"><h3>{{t('供应商与报价明细')}}</h3><button v-if="native&&!historic&&!reading" class="btn subdued" :disabled="aiBusy" @click="aiFill('airRates')">{{t('AI 一键填充')}}</button><button v-if="!historic&&!reading" class="btn subdued" @click="addRate()"><Plus :size="14"/>{{ t('添加方案') }}</button></div>
        <p class="quote-muted">{{ t('计价单位表示这个金额按每千克、每票货、每车或总价收取。勾选确认后才进入供应商与航线。') }}</p>
        <div v-for="{r,i} in formalRates(displayed)" :key="i" class="quote-rate-edit">
        <div class="quote-rate-line"><label>{{ t('供应商 / 车队') }}<input v-model="r.supplier" :readonly="!!historic||reading"></label><label>{{ t('起运 / 提货') }}<input v-model="r.origin" :readonly="!!historic||reading"></label><label>{{ t('航司') }}<input v-model="r.airline" :readonly="!!historic||reading" placeholder="MU/AI"></label><label>{{ t('目的 / 交货') }}<input v-model="r.destination" :readonly="!!historic||reading"></label></div>
        <div class="quote-rate-line"><label>{{ t('重量档') }}<input v-model="r.band" :readonly="!!historic||reading" placeholder="+100 / AS45"></label><label>{{ t('内部成本') }}<input v-model="r.price" :readonly="!!historic||reading" placeholder="19.5"></label><label>{{ t('对客报价') }}<input v-model="r.sellPrice" :readonly="!!historic||reading" :placeholder="t('单独填写，不沿用成本')"></label><label>{{ t('币种') }}<select v-model="r.currency" :disabled="!!historic||reading"><option value="">{{ t('待确认') }}</option><option>CNY</option><option>USD</option><option>EUR</option><option>HKD</option></select></label><label>{{ t('计价单位') }}<select v-model="r.unit" :disabled="!!historic||reading"><option value="">{{ t('待确认') }}</option><option v-for="unit in ['KG','票','车','ALL IN']" :key="unit" :value="unit">{{unitLabel(unit)}}</option></select></label><label>{{ t('有效期') }}<input v-model="r.validUntil" :readonly="!!historic||reading" type="date"></label></div><label class="field">{{ t('原句 / 附加条件') }}<textarea v-model="r.note" :readonly="!!historic||reading" rows="2"></textarea></label><div class="quote-rate-bottom"><label class="quote-check"><input v-model="r.confirmed" type="checkbox" :disabled="!!historic||reading">{{ t('已核对供应商和报价信息') }}</label><button v-if="!historic&&!reading" class="text-btn" @click="removeRate(i)">{{ t('移除此明细') }}</button></div></div>
      </section>
      </section>
    </template>
  </section>
</div><aside class="quote-detail-side"><section><h2>{{ t('跟进与审核') }}</h2><span class="pill" :class="displayed.approved?'done':'review'">{{displayed.approved?t('已审核'):t('未审核')}}</span><p class="quote-muted">{{ t('负责人：') }}{{record.ownerName||user.username}}</p><label class="field">{{ t('业务进度') }}<select  :value="displayed.stageManual?displayed.stage:''" :disabled="!!historic" @change="selectStage"><option value="">{{t('自动')}} · {{t(inferredStage(displayed))}}</option><option v-for="s in ['待报价','待回复','已报价','已成交','未成交','已归档']" :key="s" :value="s">{{t(s)}}</option></select></label><template v-if="canReview"><p v-if="dirty||record.draftPending" class="quote-muted">{{t('请先保存并更新版本，再审核。')}}</p><label class="field">{{ t('主管意见') }}<textarea v-model="reviewNote" rows="2" :placeholder="t('核对说明或退回原因')"></textarea></label><button class="btn primary" :disabled="busy||saving||dirty||record.draftPending" @click="review(record.approved?'revoked':'approved')"><Check :size="14"/>{{record.approved?t('撤销审核'):t('标记已审核')}}</button><button class="text-btn" :disabled="busy||saving||dirty||record.draftPending" @click="review('returned')">{{ t('退回并记录意见') }}</button></template><p v-else class="quote-muted">{{ t('由主管审核；内容修改后需重新审核。') }}</p></section><section><h3>{{ t('内部备注') }}</h3><label class="field"><textarea v-model="displayed.note" :readonly="!!historic" rows="5" :placeholder="t('特殊要求、尺寸冲突、跟进提醒…')" :aria-label="t('内部备注')"></textarea></label></section><section><button class="text-btn" :disabled="!record.id" @click="run(loadHistory)"><Clock3 :size="14"/>{{ t('查看版本与审核记录') }}</button><button class="text-btn" :disabled="!record.id" @click="loadCurrent"><RotateCcw :size="14"/>{{ t('重新载入最新内容') }}</button><button class="text-btn" @click="exportRecord"><Download :size="14"/>{{ t('导出本票记录') }}</button></section><section v-if="historyOpen&&history"><h3>{{ t('版本记录') }}</h3><button v-for="v in history.versions" :key="v.revision" class="quote-history-entry" @click="showVersion(v.revision)">{{ t('版本') }} {{v.revision}} · {{v.actor}}<small>{{new Date(v.created*1000).toLocaleString()}}</small></button><h3>{{ t('审核记录') }}</h3><p v-if="!history.reviews.length" class="quote-muted">{{ t('暂无审核') }}</p><div v-for="(r,i) in history.reviews" :key="i" class="quote-review-entry"><strong>V{{r.revision}} · {{({approved:t('通过'),returned:t('退回'),revoked:t('撤销')} as Record<string,string>)[r.decision]}} · {{r.actor}}</strong><small>{{new Date(r.created*1000).toLocaleString()}}</small><p>{{r.note}}</p></div></section></aside></div>
</template>
<template v-if="view==='directory'"><header class="quote-heading"><div><p class="quote-kicker">{{ t('历史报价') }}</p><h1>{{ t('供应商与航线') }}</h1><p class="quote-muted">{{ t('按航线查找报过价的供应商，可回到原询盘核对。') }}</p></div><button v-if="native" class="btn subdued" :disabled="aiBusy" @click="aiFill('directory')">{{t('AI 一键填充')}}</button></header><div class="quote-directory-filters"><label class="field">{{ t('供应商') }}<select v-model="directory.supplier"><option value="">{{ t('全部供应商') }}</option><option v-for="v in choices.supplier" :key="v">{{v}}</option></select></label><label class="field">{{ t('目的地') }}<select v-model="directory.dest"><option value="">{{ t('全部目的地') }}</option><option v-for="v in choices.dest" :key="v">{{v}}</option></select></label><label class="field">{{ t('航司') }}<select v-model="directory.airline"><option value="">{{ t('全部航司') }}</option><option v-for="v in choices.airline" :key="v">{{v}}</option></select></label><label class="field">{{ t('类型') }}<select v-model="directory.kind"><option value="">{{ t('全部') }}</option><option value="air">{{ t('空运') }}</option><option value="truck">{{ t('卡车') }}</option></select></label><label class="field">{{ t('起运地') }}<select v-model="directory.origin"><option value="">{{ t('全部起运地') }}</option><option v-for="v in choices.origin" :key="v">{{v}}</option></select></label><label class="field">{{ t('重量档') }}<select v-model="directory.band"><option value="">{{ t('全部重量档') }}</option><option v-for="v in choices.band" :key="v">{{v}}</option></select></label></div><div class="quote-relation"><span>{{directory.supplier||t('供应商')}}</span><ChevronRight :size="12" aria-hidden="true"/><span>{{directory.airline||t('航司 / 车队')}}</span><ChevronRight :size="12" aria-hidden="true"/><span>{{directory.dest||t('目的地')}}</span><small role="status">{{filteredRates.length}} {{ t('条报价 ·') }} {{new Set(filteredRates.map(r=>r.inquiry)).size}} {{ t('票询盘') }}</small></div><div class="quote-directory-table"><table><thead><tr><th>{{ t('供应商') }}</th><th>{{ t('航线') }}</th><th>{{ t('重量档') }}</th><th>{{ t('历史报价') }}</th><th>{{ t('日期 / 有效期') }}</th><th>{{ t('原询盘') }}</th></tr></thead><tbody><tr v-for="(r,i) in filteredRates" :key="i"><td>{{r.supplier}}</td><td class="quote-route">{{[r.origin,r.airline,r.destination].filter(Boolean).join(' / ')||'—'}}</td><td class="quote-mono">{{r.band||'—'}}</td><td><strong class="quote-mono">{{r.price||'—'}}</strong><small>{{r.currency||t('币种待确认')}} / {{r.unit||t('单位待确认')}}</small></td><td><time class="quote-mono" :datetime="r.received.slice(0,10)">{{r.received.slice(0,10)}}</time><small>{{r.validUntil?t('至 ')+r.validUntil:t('未注明有效期')}}</small></td><td><button class="text-btn" @click="open(r.inquiry,false,r.kind==='truck'?'truck':'business')">{{recordLabel(rows.find(d=>d.id===r.inquiry)!)}} {{r.title}}</button></td></tr></tbody></table><p v-if="!filteredRates.length" class="quote-empty">{{ t('暂无已确认报价。在询盘详情核对候选并勾选确认，即可在此查询。') }}</p></div></template>
<template v-if="view==='accounts'">
 <header class="quote-heading"><div><p class="quote-kicker">{{ t('系统设置') }}</p><h1>{{user.isAdmin?t('账号管理'):t('我的账号')}}</h1><p class="quote-muted">{{ t('指定的主管可查看全部询盘并审核。') }}</p></div></header>
 <template v-if="user.isAdmin">
  <section class="quote-panel"><h2>{{ t('指定主管') }}</h2><p class="quote-muted">{{ t('当前主管：') }}{{currentSupervisor||t('未指定')}}{{ t('。更换主管后，原主管的审核权限会收回，审核记录仍保留。') }}</p>
   <form class="quote-account-form" @submit.prevent="assignSupervisor">
    <label class="field">{{ t('主管用户名') }}<select v-model="supervisorChoice"><option value="">{{ t('不指定') }}</option><option v-for="u in accounts.filter(a=>a.active)" :key="u.id" :value="u.username">{{u.username}}</option></select></label>
    <button class="btn primary" :disabled="busy||supervisorChoice===currentSupervisor"><Check :size="14"/>{{ t('保存主管') }}</button>
   </form>
  </section>
  <section class="quote-panel"><h2>{{ t('添加与管理账号') }}</h2>
   <form class="quote-account-form" @submit.prevent="addUser">
    <label class="field">{{ t('用户名') }}<input v-model="newUser.username" required maxlength="80" autocomplete="off"></label>
    <label class="field">{{ t('初始密码') }}<input v-model="newUser.password" required type="password" autocomplete="new-password"></label>
    <button class="btn primary" :disabled="busy"><Plus :size="14"/>{{ t('创建账号') }}</button>
   </form>
   <div v-for="u in accounts" :key="u.id" class="quote-account-row">
    <span><b>{{u.username}}</b> · {{accessLabel(u)}}<template v-if="!u.active"> {{ t('· 已停用') }}</template></span>
    <div><button v-if="u.id!==user.id&&u.active" class="text-btn" :disabled="busy" @click="toggleAdmin(u)">{{u.isAdmin?t('撤销管理员'):t('设为管理员')}}</button><button class="text-btn" @click="selectPasswordUser(u)">{{ t('修改密码') }}</button><button v-if="u.id!==user.id" class="text-btn" :disabled="busy" @click="toggleUser(u)">{{u.active?t('停用账号'):t('启用账号')}}</button></div>
   </div>
  </section>
 </template>
 <section class="quote-panel"><h2>{{ t('修改密码') }}</h2><button v-if="!passwords.id" class="text-btn" @click="selectPasswordUser(user)">{{ t('修改我的密码') }}</button>
  <form v-else @submit.prevent="changePassword"><p>{{ t('用户名：') }}{{passwords.username}}</p><label v-if="passwords.id===user.id" class="field">{{ t('当前密码') }}<input v-model="passwords.oldPassword" type="password" required autocomplete="current-password"></label><label class="field">{{ t('新密码') }}<input v-model="passwords.password" type="password" required autocomplete="new-password"></label><button class="btn primary" :disabled="busy">{{ t('保存新密码') }}</button></form>
 </section>
</template>
<template v-if="view==='styles'&&mobile&&!mobileTemplates"><div class="quote-heading"><div><p class="quote-kicker">{{ t('系统设置') }}</p><h1>{{ t('字体与模板') }}</h1><p class="quote-muted">{{ t('七个区块分别设定统一样式，保存为当前账号的偏好。') }}</p></div><button class="btn primary" :disabled="busy" @click="saveStyles"><Save :size="14"/>{{ t('保存设置') }}</button></div><section class="quote-panel"><label class="field">{{ t('选择模块') }}<select v-model="styleTab"><option v-for="[key,label] in sections" :key="key" :value="key">{{t(label)}}</option></select></label><div class="quote-fields"><label class="field">{{ t('字体') }}<select :value="styleValue.font" @change="editStyle('font',($event.target as HTMLSelectElement).value)"><option :value="defaultStyles.font">{{ t('Segoe UI / 微软雅黑') }}</option><option value="Arial, 'Microsoft YaHei', sans-serif">{{ t('Arial / 微软雅黑') }}</option><option value="Consolas, 'Microsoft YaHei', monospace">{{ t('Consolas / 微软雅黑') }}</option></select></label><label class="field">{{ t('字号') }}<input type="number" :value="styleValue.size" min="11" max="28" @change="editStyle('size',Math.max(11,Math.min(28,Number(($event.target as HTMLInputElement).value)||14)))"></label><label class="field">{{ t('行距') }}<select :value="styleValue.spacing" @change="editStyle('spacing',Number(($event.target as HTMLSelectElement).value))"><option :value="1.4">1.4</option><option :value="1.7">1.7</option><option :value="2">2.0</option></select></label></div><p :style="{fontFamily:styleValue.font,fontSize:styleValue.size+'px',lineHeight:styleValue.spacing}">{{ t('朗越 北京SQ DEL +100 19.5') }}<br>Cargo details: 135 KG · 1 CASE · 0.86 CBM</p><button type="button" class="text-btn" @click="mobileTemplates=true">{{t('模板管理')}}</button></section></template>
<template v-if="view==='styles'&&(!mobile||mobileTemplates)">
  <header class="quote-heading"><div><p class="quote-kicker">CHIMON / QUOTE DESK</p><h1>{{ t('模板管理') }}</h1></div><button class="btn primary" :disabled="busy" @click="saveTemplates"><Save :size="14"/>{{ t('保存设置') }}</button></header>
  <section class="quote-panel quote-template-panel"><h2>{{t('通用回复模板')}}</h2><QuoteEditor :model-value="genericTemplate" label="通用回复模板" :compact-paste="false" @update:model-value="editGeneric"/><p class="quote-muted">{{t('这里保存的是「通用模板」。在回复内容选择它时，正文即刻替换。已有回复保持原样，可重新选择模板更新。')}}</p><p class="quote-template-fields"><span v-pre><code>{{customer}} / {name}</code> 客户名称 · <code>{{goods}}</code> 货物信息 · <code>{{options}}</code> 已确认的报价方案 · <code>{{route}}</code> 询盘路线</span></p><small class="quote-muted">例如：<code v-pre>Dear {name}</code> → <code>Dear Prachi</code></small></section>
  <section class="quote-panel"><div class="quote-section-heading"><h2>{{t('按贸易条款或关键词选择模板')}}</h2><button class="btn subdued" @click="newTemplate"><Plus :size="14"/>{{t('添加模板')}}</button></div><p v-if="companyDefault" class="quote-muted">{{t('公司默认模板')}} · {{companyDefault.name}} <button v-if="native&&user.isAdmin" class="text-btn" @click="setCompanyDefault(null)">{{t('取消公司默认')}}</button></p><div v-for="(rule,i) in templates" :key="rule.id" class="quote-rate-edit"><div class="quote-fields"><label class="field">{{t('模板名称')}}<input v-model="rule.name"></label><label class="field">{{t('贸易条款或关键词（逗号分隔）')}}<input v-model="rule.match" placeholder="FOB, EXW"></label></div><label class="field">{{t('模板正文')}}</label><QuoteEditor :model-value="{text:rule.text,html:rule.html||''}" label="模板正文" :compact-paste="false" @update:model-value="rule.text=$event.text;rule.html=$event.html"/><div class="quote-rate-bottom"><label class="quote-check"><input type="checkbox" :checked="rule.fallback" @change="templates.forEach(r=>r.fallback=r.id===rule.id&&($event.target as HTMLInputElement).checked)">{{t('我的默认模板')}}</label><button v-if="native&&user.isAdmin" class="text-btn" :disabled="busy||!rule.text.trim()" @click="setCompanyDefault(rule)">{{t('设为公司默认模板')}}</button><button class="text-btn" @click="templates.splice(i,1)">{{t('移除模板')}}</button></div></div></section>
</template>
</template>
</div>
</template>
