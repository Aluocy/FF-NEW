<script setup lang="ts">
import { ref, shallowRef, onMounted, onUnmounted } from 'vue';
import { ClipboardList, FolderOpen, Inbox, RefreshCw } from 'lucide-vue-next';
import DailyDesk from '../daily/DailyDesk.vue';
import QuoteDesk from '../quote/QuoteDesk.vue';
import planeLogo from '../../src-tauri/icons/plane.svg';
import routeMark from '../../mobile/wechat/assets/route-mark.svg';
import { mobileInvoke, setMobileCode } from './client';
import './mobile.css';

type Job={id:number;name:string;sheet:string;total:number;done:number;missing:number;review:number;skipped:number;status:string};
type Company={id:number;name:string;status:string;subject:string;body:string;firstRow:number;note:string};
type Workbook={job:Job;companies:Company[];offset:number;matched:number;roundOverview:{currentRound:number;rounds:{number:number;title:string}[]}};
const view=ref<'daily'|'quote'|'work'>('daily');
const unlocked=ref(false), openedQuote=ref(false), openedDaily=ref(false), busy=ref(false), failure=ref('');
const typed=ref('');
const jobs=ref<Job[]>([]), detail=shallowRef<Workbook|null>(null), company=shallowRef<Company|null>(null), search=ref('');
const activeId=ref<number|null>(null), offset=ref(0), round=ref<number|null>(null);
const status:Record<string,string>={ready:'待开始',running:'处理中',paused:'已暂停',stopped:'已结束',done:'已完成',review:'待复核',pending:'待查找',missing:'未查到',searching:'搜索中',generating:'生成中'};
let workSequence=0;
let timer:number|undefined;
let companySequence=0;

async function unlock(){
  if(!typed.value.trim()||busy.value)return;
  busy.value=true;failure.value='';setMobileCode(typed.value);
  try{jobs.value=await mobileInvoke<Job[]>('jobs');unlocked.value=true;openedDaily.value=true;typed.value=''}
  catch(e){setMobileCode('');failure.value=String(e)}
  finally{busy.value=false}
}
async function navigate(next:typeof view.value){
  view.value=next;failure.value='';
  if(next==='quote')openedQuote.value=true;
  if(next==='daily')openedDaily.value=true;
  if(next==='work')await refreshWork();
}
async function refreshWork(quiet=false){
  const seq=++workSequence;
  try{
    const [list,book]=await Promise.all([mobileInvoke<Job[]>('jobs'),activeId.value===null?null:mobileInvoke<Workbook>('workbook',{id:activeId.value,offset:offset.value,search:search.value.trim(),round:round.value})]);
    if(seq===workSequence){jobs.value=list;detail.value=book;if(!quiet)failure.value=''}
  }catch(e){if(!quiet&&seq===workSequence)failure.value=String(e)}
}
function openWorkbook(id:number){activeId.value=id;companySequence++;company.value=null;detail.value=null;search.value='';round.value=null;offset.value=0;void refreshWork()}
function fromSearch({job,company:id,round:number}:{job:number;company:number;round:number}){
  view.value='work';activeId.value=job;search.value='';offset.value=0;round.value=number||null;void refreshWork();void openCompany(id);
}
async function openCompany(id:number){
  if(activeId.value===null)return;
  const seq=++companySequence;
  try {
    const current=detail.value?.companies.find(c=>c.id===id);
    if(round.value!==null) {
      const hit=current??(await mobileInvoke<Workbook>('workbook',{id:activeId.value,offset:offset.value,search:search.value,round:round.value})).companies.find(c=>c.id===id);
      if(seq!==companySequence)return;
      if(!hit){failure.value='请在这轮工作簿定位公司，再打开历史稿件。';return}
      company.value=hit;
    } else {
      const latest=await mobileInvoke<Company>('company',{id:activeId.value,company:id});
      if(seq===companySequence)company.value=latest;
    }
  }catch(e){if(seq===companySequence)failure.value=String(e)}
}
function lock(){setMobileCode('');workSequence++;companySequence++;unlocked.value=false;openedQuote.value=false;openedDaily.value=false;view.value='daily';activeId.value=null;jobs.value=[];detail.value=null;company.value=null;failure.value=''}
onMounted(()=>{
  const link=document.createElement('link');link.rel='manifest';link.href='/mobile/manifest.webmanifest';document.head.append(link);
  if('serviceWorker' in navigator&&window.isSecureContext)void navigator.serviceWorker.register('/mobile/worker.js',{scope:'/mobile'}).catch(()=>{});
  timer=window.setInterval(()=>{if(unlocked.value&&view.value==='work'&&!document.hidden)void refreshWork(true)},15_000);
});
onUnmounted(()=>{if(timer!==undefined)window.clearInterval(timer)});
</script>

<template>
  <main class="mobile-shell">
    <header class="mobile-header"><img :src="planeLogo" alt="" width="33" height="33"><div><b>CHIMON</b><small>移动工作台 · 测试</small></div><button v-if="unlocked" class="btn subdued" @click="lock">断开</button></header>
    <form v-if="!unlocked" class="mobile-card mobile-unlock" @submit.prevent="unlock"><h1>连接测试工作台</h1><p>输入电脑上移动测试服务生成的访问码。询盘仍使用原来的账号登录。</p><label class="field">访问码<input v-model="typed" type="password" autocomplete="off" required maxlength="64"></label><button class="btn primary" :disabled="busy">{{busy?'正在连接…':'连接'}}</button></form>
    <template v-else>
      <nav class="mobile-tabs" aria-label="移动工作区">
        <button :aria-current="view==='daily'?'page':undefined" @click="navigate('daily')"><ClipboardList :size="16"/>每日工作</button>
        <button :aria-current="view==='quote'?'page':undefined" @click="navigate('quote')"><Inbox :size="16"/>询盘与报价</button>
        <button :aria-current="view==='work'?'page':undefined" @click="navigate('work')"><FolderOpen :size="16"/>开发信</button>
      </nav>
      <DailyDesk v-if="openedDaily" v-show="view==='daily'" :active="view==='daily'"/>
      <QuoteDesk v-if="openedQuote" v-show="view==='quote'" @open-mail="fromSearch"/>
      <section v-if="view==='work'" class="mobile-files" aria-label="开发信">
        <header class="mobile-card"><div class="mobile-work-title"><h1>开发信工作簿</h1><img class="hero-route-mark" :src="routeMark" alt="" width="128" height="96"></div><p>查看测试版的进度和稿件。导入、运行、导出和 Chrome 扩展操作请在电脑完成。</p><button class="btn subdued" @click="refreshWork()"><RefreshCw :size="15"/>刷新工作簿</button></header>
        <div v-if="!jobs.length" class="mobile-card">测试版还没有工作簿。</div>
        <div v-else class="mobile-card"><label class="field">工作簿<select :value="activeId??''" @change="openWorkbook(Number(($event.target as HTMLSelectElement).value))"><option value="" disabled>选择工作簿</option><option v-for="job in jobs" :key="job.id" :value="job.id">{{job.name}} · {{status[job.status]||job.status}}</option></select></label>
          <template v-if="detail"><p>{{status[detail.job.status]||detail.job.status}} · {{detail.job.done}} / {{detail.job.total}} 家已生成</p>
            <label class="field">稿件轮次<select :value="round??''" @change="round=Number(($event.target as HTMLSelectElement).value)||null;offset=0;company=null;refreshWork()"><option value="">当前轮</option><option v-for="r in detail.roundOverview.rounds" :key="r.number" :value="r.number">V{{r.number}} · {{r.title}}</option></select></label>
            <form @submit.prevent="offset=0;company=null;refreshWork()"><label class="field">公司名称<input v-model="search" type="search"></label><button class="btn subdued">搜索</button></form>
            <button v-for="row in detail.companies" :key="row.id" class="mobile-record" @click="openCompany(row.id)"><strong>{{row.name}}</strong><small>{{status[row.status]||row.status}} · Excel 第 {{row.firstRow}} 行</small></button>
            <p v-if="!detail.companies.length">没有匹配的公司。</p>
            <div class="mobile-paging"><button class="btn subdued" :disabled="offset===0" @click="offset=Math.max(0,offset-25);refreshWork()">上一页</button><small>{{detail.matched}} 家</small><button class="btn subdued" :disabled="offset+25>=detail.matched" @click="offset+=25;refreshWork()">下一页</button></div>
          </template>
        </div>
        <section v-if="company" class="mobile-card mobile-draft" aria-label="开发信稿件"><div><h2>{{company.name}}</h2><button class="btn subdued" @click="companySequence++;company=null">收起</button></div><strong>{{company.subject||'暂无标题'}}</strong><p>{{company.body||'暂无稿件'}}</p></section>
      </section>
    </template>
    <p v-if="failure" class="mobile-error" role="alert">{{failure}}</p>
  </main>
</template>
