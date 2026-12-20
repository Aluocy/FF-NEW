<script setup lang="ts">
import { useLocale } from '../i18n';
const { t } = useLocale();
import {computed,nextTick,onMounted,onUnmounted,ref,watch} from 'vue';
import {listen,type UnlistenFn} from '@tauri-apps/api/event';
import {getCurrentWindow} from '@tauri-apps/api/window';
import {Plus,Search,PanelsTopLeft,ChevronLeft,ChevronRight,Check,Copy,LogOut,Users,Network,Inbox,Settings2,RotateCcw,Clock3,Save,X,ShieldCheck,Download,Eye,Pencil} from 'lucide-vue-next';
import QuoteEditor from './QuoteEditor.vue';
import { typography, typographyKey, treatmentStyle, treatmentWeight, type TypographyMap } from './typography';
import { applyWorkspaceFace } from '../workspaceTypography';
import {mobile} from '../mobile/client';
import {blank,call,candidates,cleanHTML,clone,defaultStyles,emptyRate,fillTemplate,fromText,native,sections,type Inquiry,type Section,type Styles,type User} from './model';
import './quote.css';
const emit=defineEmits<{openMail:[value:{job:number;company:number;round:number}]}>();
type MailHit={job:number;company:number;workbook:string;name:string;subject:string;body:string;note:string;round:number};
const mailHits=ref<MailHit[]>([]),mailPreview=ref<MailHit|null>(null);
type View='list'|'detail'|'directory'|'accounts'|'styles';
type History={versions:{revision:number;actor:string;created:number}[];reviews:{revision:number;decision:string;note:string;actor:string;created:number}[]};
const user=ref<User|null>(null),token=ref(''),needsSetup=ref(false),booting=ref(true),busy=ref(false),error=ref(''),notice=ref('');
const login=ref({username:'',password:'',remember:false,auto:false});
const view=ref<View>('list'),rows=ref<Inquiry[]>([]),term=ref(''),status=ref(''),group=ref<'day'|'month'>('day'),record=ref<Inquiry|null>(null),tab=ref<Section>('goods');
const baseline=ref(''),saving=ref(false),conflict=ref(false),savedAt=ref(''),reviewNote=ref(''),history=ref<History|null>(null),historic=ref<Inquiry|null>(null),historyOpen=ref(false);
const styles=ref<Record<string,Styles>>({}),styleTab=ref<Section>('original');
const desktopFonts=ref<TypographyMap>({}),reading=ref(false);
const accounts=ref<User[]>([]),newUser=ref({username:'',password:''}),passwords=ref({id:0,username:'',password:'',oldPassword:''});
const currentSupervisor=computed(()=>accounts.value.find(u=>u.active&&u.isSupervisor)?.username||'');
const supervisorChoice=ref('');
function accessLabel(u:User){return [u.isAdmin?t('管理员'):'',u.isSupervisor?t('主管'):''].filter(Boolean).join(' · ')||t('业务员')}
const directory=ref({dest:'',supplier:'',airline:'',kind:'',origin:'',band:''}),customerFilter=ref(''),sourceFilter=ref(''),collapse=ref(new Set<string>());
let debounce:ReturnType<typeof setTimeout>|undefined,searchDebounce:ReturnType<typeof setTimeout>|undefined,poll:ReturnType<typeof setInterval>|undefined,toast:ReturnType<typeof setTimeout>|undefined;
let unlisten:UnlistenFn|undefined,unclose:UnlistenFn|undefined,request=0;
const fingerprint=(d:Inquiry|null)=>d?JSON.stringify({title:d.title,customer:d.customer,source:d.source,contact:d.contact,received:d.received,route:d.route,cargo:d.cargo,stage:d.stage,note:d.note,sections:d.sections,rates:d.rates}):'';
const dirty=computed(()=>!!record.value&&fingerprint(record.value)!==baseline.value);
const filteredRows=computed(()=>rows.value.filter(d=>(!sourceFilter.value||d.source===sourceFilter.value)&&(!customerFilter.value||d.customer===customerFilter.value)));
const customerChoices=computed(()=>[...new Set(rows.value.map(d=>d.customer).filter(Boolean))].sort((a,b)=>a.localeCompare(b,'zh-CN')));
const sourceChoices=computed(()=>[...new Set(rows.value.map(d=>d.source).filter(Boolean))].sort((a,b)=>a.localeCompare(b,'zh-CN')));
const duplicate=computed(()=>record.value&&rows.value.find(d=>d.id!==record.value!.id&&d.customer.trim()&&d.customer.trim().toLowerCase()===record.value!.customer.trim().toLowerCase()&&d.route.trim()&&d.route.trim().toLowerCase()===record.value!.route.trim().toLowerCase()&&d.received.slice(0,10)===record.value!.received.slice(0,10)));
const pending=computed(()=>filteredRows.value.filter(d=>!d.approved).length);
const groups=computed(()=>{const m=new Map<string,Inquiry[]>();for(const d of filteredRows.value){const key=d.received.slice(0,group.value==='day'?10:7);if(!m.has(key))m.set(key,[]);m.get(key)!.push(d)}return [...m.entries()]});
const activeStyle=computed(()=>{
  const legacy=styles.value[tab.value]||defaultStyles;
  if(mobile)return {...legacy,weight:undefined,slant:undefined};
  const faces=typography(desktopFonts.value[tab.value],legacy);
  const mode=(historic.value||reading.value)?'display':'input';
  const face=applyWorkspaceFace(faces[mode],mode);
  return {...face,weight:treatmentWeight(face.treatment),slant:treatmentStyle(face.treatment)};
});
const styleValue=computed(()=>styles.value[styleTab.value]||defaultStyles);
const displayed=computed(()=>historic.value||record.value);
const allRates=computed(()=>rows.value.flatMap(d=>d.rates.filter(r=>r.confirmed).map(r=>({...r,inquiry:d.id,title:d.title,received:d.received}))));
const filteredRates=computed(()=>allRates.value.filter(r=>(!directory.value.dest||r.destination.toUpperCase()===directory.value.dest)&&(!directory.value.supplier||r.supplier===directory.value.supplier)&&(!directory.value.airline||r.airline.split('/').includes(directory.value.airline))&&(!directory.value.kind||r.kind===directory.value.kind)&&(!directory.value.origin||r.origin===directory.value.origin)&&(!directory.value.band||r.band===directory.value.band)));
const choices=computed(()=>({origin:[...new Set(allRates.value.map(r=>r.origin).filter(Boolean))].sort(),band:[...new Set(allRates.value.map(r=>r.band).filter(Boolean))].sort(),dest:[...new Set(allRates.value.map(r=>r.destination.toUpperCase()).filter(Boolean))].sort(),supplier:[...new Set(allRates.value.map(r=>r.supplier).filter(Boolean))].sort(),airline:[...new Set(allRates.value.flatMap(r=>r.airline.split('/')).filter(Boolean))].sort()}));
const canReview=computed(()=>user.value?.isSupervisor&&!!record.value?.id&&!historic.value);
const auth=(action:string,args:Record<string,unknown>={})=>call<any>(action,args,token.value);
function toastMessage(s:string){notice.value=s;if(toast)clearTimeout(toast);toast=setTimeout(()=>notice.value='',3000)}
async function run(fn:()=>Promise<void>){if(busy.value)return;busy.value=true;error.value='';try{await fn()}catch(e){error.value=String(e)}finally{busy.value=false}}
function signedOut(){styles.value={};desktopFonts.value={};reading.value=false;if(debounce)clearTimeout(debounce);user.value=null;token.value='';record.value=null;baseline.value='';rows.value=[];accounts.value=[];supervisorChoice.value='';newUser.value={username:'',password:''};passwords.value={id:0,username:'',password:'',oldPassword:''};sourceFilter.value='';customerFilter.value='';mailHits.value=[];mailPreview.value=null;history.value=null;historic.value=null;historyOpen.value=false;view.value='list';login.value.password=''}
async function boot(){booting.value=true;try{const b=await call<any>('boot');needsSetup.value=b.needsSetup;if(b.saved){login.value.username=b.saved.username||'';login.value.password=b.saved.password||'';login.value.remember=true}if(b.user&&b.token){token.value=b.token;user.value=b.user;await loadPreferences();await refresh()}}catch(e){error.value=String(e)}finally{booting.value=false}}
async function signIn(){await run(async()=>{const r=await call<{user:User;token:string}>(needsSetup.value?'setup':'login',login.value);user.value=r.user;token.value=r.token;login.value.password='';needsSetup.value=false;await loadPreferences();await refresh()})}
async function refresh(){if(!user.value)return;const seq=++request;const [list,mails]=await Promise.all([auth('list',{term:term.value.trim(),status:status.value}),term.value.trim()?auth('search_mail',{term:term.value.trim()}):Promise.resolve([])]);if(seq===request){rows.value=list;mailHits.value=mails}}
async function loadPreferences(){
  const entry=token.value;
  const [legacy,fonts]=await Promise.all([auth('pref',{key:'styles'}),mobile?null:auth('pref',{key:typographyKey})]);
  if(token.value===entry){styles.value=legacy||{};desktopFonts.value=fonts||{};}
}
function setDoc(d:Inquiry){if(record.value?.id!==d.id)reading.value=false;baseline.value=fingerprint(d);record.value=d;conflict.value=false;historic.value=null}
async function persist():Promise<boolean>{if(!record.value||!dirty.value)return true;if(saving.value||conflict.value)return false;if(!record.value.title.trim())return false;saving.value=true;error.value='';if(debounce)clearTimeout(debounce);const snapshot=clone(record.value),mark=fingerprint(snapshot);try{const saved=await auth('save',{inquiry:snapshot}) as Inquiry;if(record.value===null||record.value.id!==snapshot.id)return true;if(fingerprint(record.value)===mark)setDoc(saved);else{record.value.id=saved.id;record.value.owner=saved.owner;record.value.revision=saved.revision;record.value.approved=false;baseline.value=mark}savedAt.value=new Date().toLocaleTimeString('zh-CN',{hour12:false});await refresh();return true}catch(e){error.value=String(e);conflict.value=/已在其他|版本|更新/.test(error.value);return false}finally{saving.value=false}}
watch(()=>fingerprint(record.value),()=>{if(debounce)clearTimeout(debounce);if(dirty.value&&!historic.value&&!conflict.value&&record.value?.title.trim())debounce=setTimeout(()=>void persist(),1200)});
watch([term,status],()=>{if(searchDebounce)clearTimeout(searchDebounce);searchDebounce=setTimeout(()=>void refresh().catch(e=>error.value=String(e)),180)});
async function navigate(target:View){if(dirty.value&&!(await persist())){error.value=error.value||'请先填写标题并保存当前草稿';return}historic.value=null;historyOpen.value=false;view.value=target;if(['directory','accounts'].includes(target)){term.value='';status.value='';await refresh()}if(target==='accounts'&&user.value?.isAdmin)await run(loadAccounts)}
async function open(id:number,pin=true,hit?:Section){if(dirty.value&&!(await persist()))return;await run(async()=>{setDoc(await auth('get',{id}));tab.value=hit||'goods';view.value='detail';history.value=null;historyOpen.value=false;if(pin&&native)await auth('float_show',{id})})}
async function create(){if(dirty.value&&!(await persist()))return;setDoc(blank());view.value='detail';tab.value='original';historyOpen.value=false;history.value=null;await nextTick();document.querySelector<HTMLInputElement>('.quote-title-input')?.focus()}
async function floatShow(){if(!(await persist())||!record.value?.id){error.value=error.value||'请先填写标题并保存';return}await run(async()=>{await auth('float_show',{id:record.value!.id});toastMessage('已打开三张桌面置顶便笺，可跨应用拖放')})}
async function loadCurrent(){if(!record.value?.id)return;await run(async()=>{setDoc(await auth('get',{id:record.value!.id}));history.value=null;toastMessage('已载入最新记录')})}
async function review(decision:string){if(!(await persist())||!record.value?.id)return;await run(async()=>{setDoc(await auth('review',{id:record.value!.id,revision:record.value!.revision,decision,note:reviewNote.value}));reviewNote.value='';await refresh();if(historyOpen.value)await loadHistory();toastMessage(decision==='approved'?'审核通过，已记录当前版本':'已记录审核意见')})}
async function loadHistory(){if(!record.value?.id)return;history.value=await auth('history',{id:record.value.id});historyOpen.value=true}
async function showVersion(revision:number){if(!(await persist())||!record.value)return;await run(async()=>{historic.value=await auth('version',{id:record.value!.id,revision})})}
async function restoreVersion(){if(!historic.value||!record.value)return;const old=clone(historic.value);old.id=record.value.id;old.revision=record.value.revision;historic.value=null;record.value=old;if(await persist())toastMessage('已将历史内容保存为新版本，等待重新审核')}
function parseReplies(kind:string){if(!record.value)return;const found=candidates(record.value.sections[kind==='truck'?'truck':'business'].text,kind);const unique=found.filter(r=>!record.value!.rates.some(e=>e.note===r.note&&e.kind===r.kind));record.value.rates.push(...unique);toastMessage(`提取 ${unique.length} 条候选，请核对后勾选「确认」`)}
function addRate(kind='air'){record.value?.rates.push(emptyRate(kind))}
function generateAsk(kind:'businessAsk'|'truckAsk'){if(!record.value)return;const goods=record.value.sections.goods.text||[record.value.route,record.value.cargo].filter(Boolean).join('\n');record.value.sections[kind]=fromText((kind==='businessAsk'?'请报以下货物的运价、航线、时效和有效期：':'请报以下货物的提货/送机场费用、时效及附加费：')+'\n\n'+goods);tab.value=kind}
function generateReply(){if(!record.value)return;record.value.sections.reply=fromText(fillTemplate((styles.value.reply||defaultStyles).template,record.value));tab.value='reply';toastMessage('报价草稿已填充，请核对价格、币种和单位')}
async function copyText(text:string,rich?:string){try{if(rich&&navigator.clipboard.write&&typeof ClipboardItem!=='undefined')await navigator.clipboard.write([new ClipboardItem({'text/plain':new Blob([text],{type:'text/plain'}),'text/html':new Blob([cleanHTML(rich)],{type:'text/html'})})]);else await navigator.clipboard.writeText(text);toastMessage('已复制')}catch(e){error.value='无法复制：'+String(e)}}
function textParts(value:string){const t=term.value.trim();if(!t)return[{text:value,hit:false}];const lower=value.toLocaleLowerCase(),needle=t.toLocaleLowerCase(),result:{text:string;hit:boolean}[]=[];let p=0,i=0;while((i=lower.indexOf(needle,p))>=0){if(i>p)result.push({text:value.slice(p,i),hit:false});result.push({text:value.slice(i,i+t.length),hit:true});p=i+t.length}if(p<value.length)result.push({text:value.slice(p),hit:false});return result}
function hit(d:Inquiry){const t=term.value.trim().toLowerCase();if(!t)return undefined;return sections.find(([k])=>d.sections[k]?.text.toLowerCase().includes(t))?.[0]}
function snippet(d:Inquiry){const k=hit(d);if(!k)return d.note;const v=d.sections[k].text;const i=v.toLowerCase().indexOf(term.value.toLowerCase());return `${sections.find(([s])=>s===k)?.[1]}：${i>14?'…':''}${v.slice(Math.max(0,i-14),i+term.value.length+65)}`}
async function signOut(){if(dirty.value&&!(await persist()))return;await run(async()=>{await auth('logout');signedOut()})}
async function loadAccounts(){accounts.value=await auth('users');supervisorChoice.value=currentSupervisor.value}
async function addUser(){await run(async()=>{await auth('user_create',newUser.value);newUser.value={username:'',password:''};await loadAccounts();toastMessage('业务员账号已创建')})}
async function toggleUser(u:User){await run(async()=>{await auth('user_change',{id:u.id,active:!u.active});await loadAccounts()})}
async function toggleAdmin(u:User){await run(async()=>{await auth('user_set_admin',{username:u.username,grant:!u.isAdmin});await loadAccounts();toastMessage(u.isAdmin?'已撤销管理员权限':'已授予管理员权限')})}
async function assignSupervisor(){await run(async()=>{await auth('user_set_supervisor',{username:supervisorChoice.value||null});user.value=await auth('me');await loadAccounts();await refresh();toastMessage(currentSupervisor.value?'主管已设为 '+currentSupervisor.value:'已取消主管指定')})}
function selectPasswordUser(u:User){passwords.value={id:u.id,username:u.username,password:'',oldPassword:''}}
async function changePassword(){await run(async()=>{const own=passwords.value.id===user.value?.id;await auth('user_change',passwords.value);passwords.value={id:0,username:'',password:'',oldPassword:''};if(own){await auth('logout').catch(()=>{});signedOut();toastMessage('密码已修改，请重新登录')}else toastMessage('密码已重置，此账号的旧会话已失效')})}
async function checkSession(){if(!user.value)return;const previous=user.value,oldToken=token.value;try{const latest:User=await auth('me');if(token.value!==oldToken)return;user.value=latest;if(previous.isSupervisor!==latest.isSupervisor||previous.isAdmin!==latest.isAdmin){if(view.value==='accounts'&&latest.isAdmin)await loadAccounts();if(record.value&&previous.isSupervisor&&!latest.isSupervisor&&record.value.owner!==latest.id){record.value=null;baseline.value='';historic.value=null;history.value=null;view.value='list';if(native)await auth('float_hide_all');}await refresh()}}catch{if(token.value!==oldToken)return;await auth('logout').catch(()=>{});signedOut();error.value='登录已过期或账号已停用，请重新登录'}}
function editStyle(key:string,value:string|number){styles.value[styleTab.value]={...styleValue.value,[key]:value}}
async function saveStyles(){await run(async()=>{await auth('pref',{key:'styles',value:styles.value});toastMessage('模块字体和报价模板已保存')})}
async function exportRecord(){if(!(await persist())||!record.value)return;const d=record.value;const text=[d.title,`${d.received} · ${d.customer} · ${d.route}`,`版本 ${d.revision} · ${d.approved?'已审核':'未审核'}`,...sections.flatMap(([k,label])=>['\n'+label,d.sections[k]?.text||'']), '\n内部备注',d.note].join('\n');const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([text],{type:'text/plain;charset=utf-8'}));a.download=`询盘-${d.id}.txt`;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)}
function keydown(e:KeyboardEvent){if(!(e.ctrlKey||e.metaKey)||!document.querySelector('.quote-desk')?.getClientRects().length)return;if(e.key.toLowerCase()==='s'&&view.value==='detail'){e.preventDefault();void persist()}if(e.key.toLowerCase()==='f'){e.preventDefault();void navigate('list').then(()=>nextTick(()=>document.querySelector<HTMLInputElement>('.quote-search input')?.focus()))}}
async function syncMobileChanges(){if(!user.value||busy.value||saving.value||!document.querySelector('.quote-desk')?.getClientRects().length)return;try{await refresh();const doc=record.value;if(view.value==='detail'&&doc?.id&&!dirty.value&&!historic.value){const latest=await auth('get',{id:doc.id});if(record.value===doc&&!dirty.value&&!historic.value&&(latest.revision!==doc.revision||latest.approved!==doc.approved))setDoc(latest)}}catch{/* Foreground operations report connection errors. */}}
onMounted(async()=>{await boot();window.addEventListener('keydown',keydown);if(native){unlisten=await listen<number>('quote-changed',async e=>{if(!user.value)return;try{await refresh();if(record.value?.id===e.payload&&!saving.value){if(dirty.value){conflict.value=true;error.value='此询盘已从便笺更新。当前编辑仍保留，请先核对并载入最新记录。'}else setDoc(await auth('get',{id:e.payload}))}}catch(e){error.value=String(e)}});unclose=await getCurrentWindow().onCloseRequested(async e=>{if(dirty.value){e.preventDefault();if(await persist())await getCurrentWindow().close()}});}poll=setInterval(()=>{void checkSession();void syncMobileChanges()},15000)});
onUnmounted(()=>{unlisten?.();unclose?.();window.removeEventListener('keydown',keydown);if(poll)clearInterval(poll);if(debounce)clearTimeout(debounce);if(searchDebounce)clearTimeout(searchDebounce);if(toast)clearTimeout(toast)});
</script>
<template>
<div class="quote-desk">
<div v-if="error" class="quote-error" role="alert"><span>{{t(error)}}</span><button :aria-label="t('关闭错误提示')" @click="error=''">×</button></div><div v-if="notice" class="quote-toast" role="status">{{t(notice)}}</div>
<p v-if="booting" class="quote-muted">{{ t('正在打开询盘工作台…') }}</p>
<section v-else-if="!user" class="quote-auth">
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
<template v-else>
<div class="quote-topnav">
  <nav class="quote-tabs" :aria-label="t('询盘模块')">
    <button :aria-current="view==='list'||view==='detail'?'page':undefined" @click="navigate('list')"><Inbox :size="15"/>{{ t('询盘台账') }}</button>
    <button :aria-current="view==='directory'?'page':undefined" @click="navigate('directory')"><Network :size="15"/>{{ t('供应商与航线') }}</button>
    <button :aria-current="view==='styles'?'page':undefined" @click="navigate('styles')"><Settings2 :size="15"/>{{ t(mobile?'字体与模板':'报价回复模板') }}</button>
    <button v-if="native" :aria-current="view==='accounts'?'page':undefined" @click="navigate('accounts')"><Users :size="15"/>{{user.isAdmin?t('账号管理'):t('我的账号')}}</button>
  </nav>
  <div class="quote-user"><div class="quote-user-id"><strong>{{user.username}}</strong><small>{{accessLabel(user)}}</small></div><button class="icon-btn" :aria-label="t('退出询盘账号')" :title="t('退出询盘账号')" @click="signOut"><LogOut :size="16"/></button></div>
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
    <div class="quote-ledger-columns" aria-hidden="true"><span>{{ t('收件') }}</span><span>{{ t('询盘摘要') }}</span><span>{{ t('审核') }}</span><span class="quote-record-stage">{{ t('进度') }}</span><span></span></div>
    <section v-for="[date,items] in groups" :key="date" class="quote-day">
      <button class="quote-day-header" :aria-expanded="!collapse.has(date)" @click="collapse.has(date)?collapse.delete(date):collapse.add(date)"><ChevronRight aria-hidden="true" :size="14"/><time :datetime="date">{{date}}</time><small>{{items.length}} {{ t('票') }}</small></button>
      <div v-if="!collapse.has(date)">
        <button v-for="d in items" :key="d.id" class="quote-record" @click="open(d.id,true,hit(d))">
          <time class="quote-record-time" :datetime="d.received"><span v-if="group==='month'">{{d.received.slice(5,10)}}</span>{{d.received.slice(11,16)}}</time>
          <span class="quote-record-text">
            <strong><template v-for="(part,i) in textParts(d.title)" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></strong>
            <small><b class="quote-source">{{t(d.source)}}</b><template v-for="(part,i) in textParts([d.customer,d.route,d.cargo,d.contact,d.ownerName].filter(Boolean).join(' · '))" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></small>
            <small v-if="term&&snippet(d)" class="quote-record-snippet"><template v-for="(part,i) in textParts(snippet(d))" :key="i"><mark v-if="part.hit">{{part.text}}</mark><template v-else>{{part.text}}</template></template></small>
          </span>
          <span class="pill" :class="d.approved?'done':'review'">{{d.approved?t('已审核'):t('未审核')}}</span><span class="quote-record-stage">{{t(d.stage)}}</span><ChevronRight class="quote-record-arrow" aria-hidden="true" :size="14"/>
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
  <div class="quote-file-meta"><span>{{record.id?t('询盘 #')+record.id:t('新询盘')}}</span><span v-if="displayed.revision">{{ t('版本') }} {{displayed.revision}}</span><span>{{saving?t('保存中…'):dirty?t('待保存'):savedAt?t('已保存 ')+savedAt:record.id?t('已保存'):t('草稿')}}</span></div>
  <div class="quote-detail-actions"><button class="btn subdued" :disabled="saving||!!historic||!dirty" @click="persist"><Save :size="14"/>{{ t('保存') }}</button><button v-if="native" class="btn pink-outline" :disabled="busy||!!historic" @click="floatShow"><PanelsTopLeft :size="15"/>{{ t('打开三张桌面置顶便笺') }}</button><button v-if="native" class="icon-btn" :aria-label="t('收起所有便笺')" :title="t('收起所有便笺')" @click="run(async()=>{await auth('float_hide_all')})"><X :size="16"/></button></div>
</header>
<div v-if="historic" class="quote-history-banner">{{ t('正在查看历史版本') }} {{historic.revision}}<button class="btn subdued" @click="historic=null">{{ t('回到当前版本') }}</button><button class="btn pink-outline" @click="restoreVersion">{{ t('以此内容建立新版') }}</button></div>
<p v-if="duplicate&&!historic" class="quote-duplicate" role="status">{{ t('可能与 #') }}{{duplicate.id}} {{ t('同一客户、路线和日期。请核对是否已登记。') }}</p>
<div class="quote-detail-grid"><div class="quote-detail-content"><section class="quote-file-cover" aria-labelledby="quote-file-title"><h2 id="quote-file-title" class="quote-kicker">{{ t('询盘资料') }}</h2><div class="quote-fields"><label class="field quote-span-2">{{ t('询盘标题') }}<input v-model="displayed.title" class="quote-title-input" :readonly="!!historic" maxlength="200" :placeholder="t('例如 青岛 → 新德里 · 轮胎模具')"></label><label class="field">{{ t('客户名称') }}<input v-model="displayed.customer" :readonly="!!historic"></label><label class="field">{{ t('客户来源') }}<select v-model="displayed.source" :disabled="!!historic"><option value="邮件">{{ t('邮件') }}</option><option>WhatsApp</option><option value="其他社媒">{{ t('其他社媒') }}</option><option value="其他">{{ t('其他') }}</option></select></label><label class="field">{{ t('收到时间') }}<input v-model="displayed.received" type="datetime-local" :readonly="!!historic"></label><label class="field">{{ t('联系人 / 邮箱 / WA') }}<input v-model="displayed.contact" :readonly="!!historic"></label><label class="field">{{ t('路线') }}<input v-model="displayed.route" :readonly="!!historic" placeholder="FOB QINGDAO → DEL"></label><label class="field">{{ t('件重体摘要') }}<input v-model="displayed.cargo" :readonly="!!historic" placeholder="135 KG · 1 CASE · 0.86 CBM"></label></div></section>
<div class="quote-document-tabs" role="tablist" :aria-label="t('询盘内容区块')"><button v-for="([key,label],i) in sections" :id="'quote-tab-'+key" :key="key" role="tab" :aria-selected="tab===key" aria-controls="quote-document" @click="tab=key"><span aria-hidden="true">0{{i+1}}</span>{{t(label)}}</button></div>
<div id="quote-document" role="tabpanel" :aria-labelledby="'quote-tab-'+tab" class="quote-document"><div class="quote-document-actions"><button v-if="!mobile&&!historic" class="text-btn quote-reading-toggle" type="button" :aria-pressed="reading" @click="reading=!reading"><component :is="reading?Pencil:Eye" :size="14"/>{{ t(reading?'返回编辑':'阅读预览') }}</button><button class="text-btn" @click="copyText(displayed.sections[tab].text,displayed.sections[tab].html)"><Copy :size="13"/>{{ t('复制本区块') }}</button><template v-if="!historic"><button v-if="tab==='businessAsk'||tab==='truckAsk'" class="text-btn" @click="generateAsk(tab)">{{ t('从货物摘要填充') }}</button><button v-if="tab==='reply'" class="text-btn" @click="generateReply">{{ t('填入报价模板') }}</button><button v-if="tab==='business'||tab==='truck'" class="text-btn" @click="parseReplies(tab==='truck'?'truck':'air')">{{ t('提取供应商 / 报价候选') }}</button></template></div><QuoteEditor :key="displayed.id+'-'+tab+'-'+!!historic" v-model="displayed.sections[tab]" :readonly="!!historic||(!mobile&&reading)" :font="activeStyle.font" :size="activeStyle.size" :spacing="activeStyle.spacing" :weight="activeStyle.weight" :slant="activeStyle.slant" :label="sections.find(([s])=>s===tab)?.[1]"/><p class="quote-document-help">{{ t('粘贴时统一模块字体；原文带表格则保留表格结构。内部成本和备注不会自动加入客户回复。') }}</p></div>
<section class="quote-rate-editor"><div class="quote-section-heading"><h2>{{ t('供应商与报价明细') }}</h2><button v-if="!historic" class="btn subdued" @click="addRate()"><Plus :size="14"/>{{ t('添加方案') }}</button></div><p class="quote-muted">{{ t('提取候选后核对币种、单位与航线。勾选确认后才进入分类统计。') }}</p><div v-for="(r,i) in displayed.rates" :key="i" class="quote-rate-edit"><div class="quote-rate-line"><label>{{ t('类型') }}<select v-model="r.kind" :disabled="!!historic"><option value="air">{{ t('空运') }}</option><option value="truck">{{ t('卡车') }}</option></select></label><label>{{ t('供应商 / 车队') }}<input v-model="r.supplier" :readonly="!!historic"></label><label>{{ t('起运 / 提货') }}<input v-model="r.origin" :readonly="!!historic"></label><label>{{ t('航司') }}<input v-model="r.airline" :readonly="!!historic" placeholder="MU/AI"></label><label>{{ t('目的 / 交货') }}<input v-model="r.destination" :readonly="!!historic"></label></div><div class="quote-rate-line"><label>{{ t('重量档') }}<input v-model="r.band" :readonly="!!historic" placeholder="+100 / AS45"></label><label>{{ t('内部成本') }}<input v-model="r.price" :readonly="!!historic" placeholder="19.5"></label><label>{{ t('对客报价') }}<input v-model="r.sellPrice" :readonly="!!historic" :placeholder="t('单独填写，不沿用成本')"></label><label>{{ t('币种') }}<select v-model="r.currency" :disabled="!!historic"><option value="">{{ t('待确认') }}</option><option>CNY</option><option>USD</option><option>EUR</option><option>HKD</option></select></label><label>{{ t('单位') }}<select v-model="r.unit" :disabled="!!historic"><option value="">{{ t('待确认') }}</option><option>KG</option><option value="票">{{ t('票') }}</option><option value="车">{{ t('车') }}</option><option>ALL IN</option></select></label><label>{{ t('有效期') }}<input v-model="r.validUntil" :readonly="!!historic" type="date"></label></div><label class="field">{{ t('原句 / 附加条件') }}<textarea v-model="r.note" :readonly="!!historic" rows="2"></textarea></label><div class="quote-rate-bottom"><label class="quote-check"><input v-model="r.confirmed" type="checkbox" :disabled="!!historic">{{ t('已核对供应商和报价信息') }}</label><button v-if="!historic" class="text-btn" @click="displayed.rates.splice(i,1)">{{ t('移除此明细') }}</button></div></div><p v-if="!displayed.rates.length" class="quote-muted">{{ t('还没有报价明细，可从商务或卡车回复中提取。') }}</p></section>
</div><aside class="quote-detail-side"><section><h2>{{ t('跟进与审核') }}</h2><span class="pill" :class="displayed.approved?'done':'review'">{{displayed.approved?t('已审核'):t('未审核')}}</span><p class="quote-muted">{{ t('负责人：') }}{{record.ownerName||user.username}}</p><label class="field">{{ t('业务进度') }}<select v-model="displayed.stage" :disabled="!!historic"><option v-for="s in ['待整理','待商务回复','待卡车回复','待报价','已报价','已成交','未成交','已归档']" :key="s" :value="s">{{t(s)}}</option></select></label><template v-if="canReview"><label class="field">{{ t('主管意见') }}<textarea v-model="reviewNote" rows="2" :placeholder="t('核对说明或退回原因')"></textarea></label><button class="btn primary" :disabled="busy||saving" @click="review(record.approved?'revoked':'approved')"><Check :size="14"/>{{record.approved?t('撤销审核'):t('标记已审核')}}</button><button class="text-btn" :disabled="busy||saving" @click="review('returned')">{{ t('退回并记录意见') }}</button></template><p v-else class="quote-muted">{{ t('由主管审核；内容修改后需重新审核。') }}</p></section><section><h3>{{ t('内部备注') }}</h3><label class="field"><textarea v-model="displayed.note" :readonly="!!historic" rows="5" :placeholder="t('特殊要求、尺寸冲突、跟进提醒…')" :aria-label="t('内部备注')"></textarea></label></section><section><button class="text-btn" :disabled="!record.id" @click="run(loadHistory)"><Clock3 :size="14"/>{{ t('查看版本与审核记录') }}</button><button class="text-btn" :disabled="!record.id" @click="loadCurrent"><RotateCcw :size="14"/>{{ t('重新载入最新内容') }}</button><button class="text-btn" @click="exportRecord"><Download :size="14"/>{{ t('导出本票记录') }}</button></section><section v-if="historyOpen&&history"><h3>{{ t('版本记录') }}</h3><button v-for="v in history.versions" :key="v.revision" class="quote-history-entry" @click="showVersion(v.revision)">{{ t('版本') }} {{v.revision}} · {{v.actor}}<small>{{new Date(v.created*1000).toLocaleString()}}</small></button><h3>{{ t('审核记录') }}</h3><p v-if="!history.reviews.length" class="quote-muted">{{ t('暂无审核') }}</p><div v-for="(r,i) in history.reviews" :key="i" class="quote-review-entry"><strong>V{{r.revision}} · {{({approved:t('通过'),returned:t('退回'),revoked:t('撤销')} as Record<string,string>)[r.decision]}} · {{r.actor}}</strong><small>{{new Date(r.created*1000).toLocaleString()}}</small><p>{{r.note}}</p></div></section></aside></div>
</template>
<template v-if="view==='directory'"><header class="quote-heading"><div><p class="quote-kicker">{{ t('历史报价') }}</p><h1>{{ t('供应商与航线') }}</h1><p class="quote-muted">{{ t('按航线查找报过价的供应商，可回到原询盘核对。') }}</p></div></header><div class="quote-directory-filters"><label class="field">{{ t('供应商') }}<select v-model="directory.supplier"><option value="">{{ t('全部供应商') }}</option><option v-for="v in choices.supplier" :key="v">{{v}}</option></select></label><label class="field">{{ t('目的地') }}<select v-model="directory.dest"><option value="">{{ t('全部目的地') }}</option><option v-for="v in choices.dest" :key="v">{{v}}</option></select></label><label class="field">{{ t('航司') }}<select v-model="directory.airline"><option value="">{{ t('全部航司') }}</option><option v-for="v in choices.airline" :key="v">{{v}}</option></select></label><label class="field">{{ t('类型') }}<select v-model="directory.kind"><option value="">{{ t('全部') }}</option><option value="air">{{ t('空运') }}</option><option value="truck">{{ t('卡车') }}</option></select></label><label class="field">{{ t('起运地') }}<select v-model="directory.origin"><option value="">{{ t('全部起运地') }}</option><option v-for="v in choices.origin" :key="v">{{v}}</option></select></label><label class="field">{{ t('重量档') }}<select v-model="directory.band"><option value="">{{ t('全部重量档') }}</option><option v-for="v in choices.band" :key="v">{{v}}</option></select></label></div><div class="quote-relation"><span>{{directory.supplier||t('供应商')}}</span><ChevronRight :size="12" aria-hidden="true"/><span>{{directory.airline||t('航司 / 车队')}}</span><ChevronRight :size="12" aria-hidden="true"/><span>{{directory.dest||t('目的地')}}</span><small role="status">{{filteredRates.length}} {{ t('条报价 ·') }} {{new Set(filteredRates.map(r=>r.inquiry)).size}} {{ t('票询盘') }}</small></div><div class="quote-directory-table"><table><thead><tr><th>{{ t('供应商') }}</th><th>{{ t('航线') }}</th><th>{{ t('重量档') }}</th><th>{{ t('历史报价') }}</th><th>{{ t('日期 / 有效期') }}</th><th>{{ t('原询盘') }}</th></tr></thead><tbody><tr v-for="(r,i) in filteredRates" :key="i"><td>{{r.supplier}}</td><td class="quote-route">{{[r.origin,r.airline,r.destination].filter(Boolean).join(' / ')||'—'}}</td><td class="quote-mono">{{r.band||'—'}}</td><td><strong class="quote-mono">{{r.price||'—'}}</strong><small>{{r.currency||t('币种待确认')}} / {{r.unit||t('单位待确认')}}</small></td><td><time class="quote-mono" :datetime="r.received.slice(0,10)">{{r.received.slice(0,10)}}</time><small>{{r.validUntil?t('至 ')+r.validUntil:t('未注明有效期')}}</small></td><td><button class="text-btn" @click="open(r.inquiry,false,r.kind==='truck'?'truck':'business')">#{{r.inquiry}} {{r.title}}</button></td></tr></tbody></table><p v-if="!filteredRates.length" class="quote-empty">{{ t('暂无已确认报价。在询盘详情核对候选并勾选确认，即可在此查询。') }}</p></div></template>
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
<template v-if="view==='styles'&&mobile"><div class="quote-heading"><div><p class="quote-kicker">{{ t('系统设置') }}</p><h1>{{ t('字体与模板') }}</h1><p class="quote-muted">{{ t('七个区块分别设定统一样式，保存为当前账号的偏好。') }}</p></div><button class="btn primary" :disabled="busy" @click="saveStyles"><Save :size="14"/>{{ t('保存设置') }}</button></div><section class="quote-panel"><label class="field">{{ t('选择模块') }}<select v-model="styleTab"><option v-for="[key,label] in sections" :key="key" :value="key">{{t(label)}}</option></select></label><div class="quote-fields"><label class="field">{{ t('字体') }}<select :value="styleValue.font" @change="editStyle('font',($event.target as HTMLSelectElement).value)"><option :value="defaultStyles.font">{{ t('Segoe UI / 微软雅黑') }}</option><option value="Arial, 'Microsoft YaHei', sans-serif">{{ t('Arial / 微软雅黑') }}</option><option value="Consolas, 'Microsoft YaHei', monospace">{{ t('Consolas / 微软雅黑') }}</option></select></label><label class="field">{{ t('字号') }}<input type="number" :value="styleValue.size" min="11" max="28" @change="editStyle('size',Math.max(11,Math.min(28,Number(($event.target as HTMLInputElement).value)||14)))"></label><label class="field">{{ t('行距') }}<select :value="styleValue.spacing" @change="editStyle('spacing',Number(($event.target as HTMLSelectElement).value))"><option :value="1.4">1.4</option><option :value="1.7">1.7</option><option :value="2">2.0</option></select></label></div><p :style="{fontFamily:styleValue.font,fontSize:styleValue.size+'px',lineHeight:styleValue.spacing}">{{ t('朗越 北京SQ DEL +100 19.5') }}<br>Cargo details: 135 KG · 1 CASE · 0.86 CBM</p><template v-if="styleTab==='reply'"><label class="field">{{ t('报价回复模板') }}<textarea :value="styleValue.template" rows="10" @input="editStyle('template',($event.target as HTMLTextAreaElement).value)"></textarea></label><small class="quote-muted">{{ t('可用字段：') }}<code v-pre>{{customer}} {{goods}} {{options}} {{route}}</code></small></template></section></template>
<template v-if="view==='styles'&&!mobile">
  <header class="quote-heading"><div><p class="quote-kicker">CHIMON / QUOTE DESK</p><h1>{{ t('报价回复模板') }}</h1></div><button class="btn primary" :disabled="busy" @click="saveStyles"><Save :size="14"/>{{ t('保存设置') }}</button></header>
  <section class="quote-panel"><label class="field">{{ t('报价回复模板') }}<textarea :value="(styles.reply||defaultStyles).template" rows="10" @input="styles.reply={...(styles.reply||defaultStyles),template:($event.target as HTMLTextAreaElement).value}"></textarea></label><small class="quote-muted">{{ t('可用字段：') }}<code v-pre>{{customer}} {{goods}} {{options}} {{route}}</code></small></section>
</template>
</template>
</div>
</template>
