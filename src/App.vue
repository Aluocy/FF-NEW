<script setup lang="ts">
import {computed,onMounted,onUnmounted,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {open,save} from '@tauri-apps/plugin-dialog';
import {ArrowDownToLine,ArrowLeft,ArrowRight,ArrowUpRight,BookOpen,Check,ChevronDown,ChevronLeft,ChevronRight,Chrome,CircleAlert,FileSpreadsheet,FolderOpen,Inbox,KeyRound,Layers3,Mail,Pause,Play,Plus,RotateCcw,Search,Settings2,Sparkles,Square,X} from 'lucide-vue-next';

type Job={id:number;name:string;sheet:string;status:string;total:number;rows:number;done:number;missing:number;review:number;working:number;created:number;nextRow:number;runNote:string;startRow:number;runMode:string;runTotal:number;runDone:number;runFailures:number;firstDataRow:number;lastDataRow:number;needsBrowser:boolean;regenQueued:number;searching:number;generating:number};
type Profile={source:string;url:string;name:string;country:string;description:string;services:string;notice?:string};
type Company={id:number;name:string;firstRow:number;rowCount:number;sources:string;status:string;body:string;subject:string;note:string;profile:Profile|null;queued:boolean};
type Detail={job:Job;companies:Company[];matched:number;offset:number};
type Mapping={company:number;source:number;member:number|null;website:number|null;headerRow:number|null};
type SheetPreview={columns:{number:number;label:string;title:string}[];headerRow:number;rows:{number:number;company:string;source:string;member:string;website:string}[];warning:string};
type Pref={keySaved:boolean;baseUrl:string;model:string;reasoning:string;bridgeStatus:'connected'|'reload'|'disconnected';bridgeVersion:string;concurrency:number};
const desktop='__TAURI_INTERNALS__' in window;
const page=ref<'work'|'settings'>('work'), list=ref<Job[]>([]), activeId=ref<number|null>(null), detail=ref<Detail|null>(null), pref=ref<Pref>({keySaved:false,baseUrl:'https://api.liu-dada.com/v1',model:'gpt-6.1-sol',reasoning:'xhigh',bridgeStatus:'disconnected',bridgeVersion:'',concurrency:1});
const preview=ref<Company|null>(null), manual=ref<Profile|null>(null), importOpen=ref(false), infile=ref(''), template=ref(''), routes=ref(''), sheets=ref<string[]>([]), sheet=ref('');
const error=ref(''), ok=ref(''), busy=ref(''), filter=ref(''), search=ref(''), offset=ref(0), key=ref(''), folder=ref('');
const africa=():Mapping=>({company:2,source:14,member:3,website:12,headerRow:null});
const mapping=ref<Mapping>(africa()), preset=ref<'africa'|'custom'>('africa'), sheetPreview=ref<SheetPreview|null>(null), loadingPreview=ref(false), previewError=ref('');
const pageSize=ref(25), jumpInput=ref(''), selected=ref(new Set<number>());
const startInput=ref(''), confirmAll=ref<number|null>(null), availableColumns=ref<SheetPreview['columns']>([]);
const current=computed(()=>detail.value?.job??null);
const handled=computed(()=>current.value?current.value.done+current.value.missing+current.value.review:0);
const progress=computed(()=>current.value?.total?handled.value*100/current.value.total:0);
const percent=computed(()=>progress.value===0||progress.value===100?progress.value+'%':(progress.value<1?'<1%':Math.min(99.9,Math.floor(progress.value*10)/10)+'%'));
const runPending=computed(()=>!!current.value && current.value.runDone<current.value.runTotal);
const repeatPending=computed(()=>runPending.value&&['all','single','selected'].includes(current.value?.runMode||''));
const runTitles:Record<string,string>={normal:'本轮处理',trial:'本轮试跑',all:'整表重新生成',single:'单家公司重新生成',selected:'选中公司重新生成',review_continue:'重跑待复核并继续'};
const running=computed(()=>current.value?.status==='running');
const progressRange=computed(()=>current.value?.runMode==='review_continue'?'待复核优先，随后接原范围':current.value?.runMode==='all'?'整张工作表':['single','selected'].includes(current.value?.runMode||'')?'仅选中的公司':current.value?.startRow?'从 Excel 第 '+current.value.startRow+' 行开始':'全部数据行');
const reviewPending=computed(()=>runPending.value&&current.value?.runMode==='review_continue');
const trialPending=computed(()=>runPending.value&&current.value?.runMode==='trial');
const pageCount=computed(()=>Math.max(1,Math.ceil((detail.value?.matched||0)/pageSize.value)));
const pageNumber=computed(()=>Math.floor((detail.value?.offset??offset.value)/pageSize.value)+1);
const nearbyPages=computed(()=>{
  const total=pageCount.value, page=pageNumber.value;
  const start=Math.max(1,Math.min(page-2,total-4)), end=Math.min(total,start+4);
  const pages:(number|'before'|'after')[]=[];
  if(start>1){pages.push(1);if(start>2)pages.push('before');}
  for(let p=start;p<=end;p++)pages.push(p);
  if(end<total){if(end+1<total)pages.push('after');pages.push(total);}
  return pages;
});
const pageCompanies=computed(()=>detail.value?.companies||[]);
const pagePicked=computed(()=>pageCompanies.value.filter(c=>selected.value.has(c.id)).length);
function toggleCompany(id:number,checked:boolean){if(checked)selected.value.add(id);else selected.value.delete(id);}
function togglePage(checked:boolean){for(const c of pageCompanies.value)toggleCompany(c.id,checked);}
function goPage(p:number){if(Number.isInteger(p))offset.value=(Math.min(pageCount.value,Math.max(1,p))-1)*pageSize.value;}
function jumpPage(){const input=jumpInput.value.trim();if(!/^\d+$/.test(input)||Number(input)<1||Number(input)>pageCount.value){error.value='请输入 1 至 '+pageCount.value+' 的页码。';return;}goPage(Number(input));jumpInput.value='';}
const bridgeOnline=computed(()=>pref.value.bridgeStatus==='connected');
const bridgeLabel=computed(()=>bridgeOnline.value?'已连接':pref.value.bridgeStatus==='reload'?'请重新加载扩展':'未连接');
const nameOnly=(v:string)=>v.split(/[\\/]/).pop()||v;
const jobLabels:Record<string,string>={ready:'待开始',running:'处理中',paused:'已暂停',stopped:'已结束',review:'待复核',done:'已完成'};
const stateLabels:Record<string,string>={pending:'待查找',searching:'搜索中',ready:'资料已就绪',generating:'生成中',done:'已生成',missing:'未查到',review:'待复核'};
const tabs=[['','全部公司'],['open','待处理'],['done','已生成'],['missing','未查到'],['review','待复核']];
let timer:ReturnType<typeof setInterval>|undefined, request=0;
async function refresh(){
  if(!desktop)return;
  const seq=++request, id=activeId.value, company=preview.value?.id;
  try{
    const [j,p,d,c]=await Promise.all([invoke<Job[]>('jobs'),invoke<Pref>('settings'),id===null?null:invoke<Detail>('job_detail',{id,offset:offset.value,filter:filter.value,search:search.value,pageSize:pageSize.value}),id!==null&&company!==undefined?invoke<Company>('company_detail',{id,company}):null]);
    if(seq!==request||activeId.value!==id)return;
    list.value=j;pref.value=p;detail.value=d;
    if(d&&d.offset!==offset.value)offset.value=d.offset;
    if(id===null&&j.length)activeId.value=j[0].id;
    if(c&&preview.value?.id===company)preview.value=c;
  }catch(e){if(seq===request&&!error.value)error.value=String(e);}
}
async function act(n:string,f:()=>Promise<void>){if(busy.value)return;busy.value=n;error.value='';ok.value='';try{if(!desktop)throw new Error('请在 Windows 桌面程序内操作。');await f();await refresh();}catch(e){error.value=String(e);}finally{busy.value='';}}
function switchJob(id:number){selected.value.clear();jumpInput.value='';confirmAll.value=null;preview.value=null;manual.value=null;offset.value=0;activeId.value=id;filter.value='';search.value='';page.value='work';}
watch([()=>current.value?.id,()=>current.value?.startRow],()=>{startInput.value=current.value?.startRow?String(current.value.startRow):'';});
function choosePreset(){mapping.value=preset.value==='africa'?africa():{company:0,source:0,member:null,website:null,headerRow:null};}
watch([infile,sheet,mapping,importOpen],([path,tab,cols,opened],_,onCleanup)=>{
  let cancelled=false;
  sheetPreview.value=null;previewError.value='';loadingPreview.value=!!(path&&tab&&opened);
  if(!path||!tab||!opened)return;
  const t=setTimeout(async()=>{try{
    const p=await invoke<SheetPreview>('inspect_columns',{path,sheet:tab,mapping:{...cols}});
    if(!cancelled){sheetPreview.value=p;availableColumns.value=p.columns;}
  }catch(e){if(!cancelled)previewError.value=String(e);}finally{if(!cancelled)loadingPreview.value=false;}},130);
  onCleanup(()=>{cancelled=true;clearTimeout(t);});
},{deep:true});
watch([infile,sheet],()=>{availableColumns.value=[];});
const canImport=computed(()=>!!infile.value&&!loadingPreview.value&&!!sheetPreview.value&&!sheetPreview.value.warning&&!!sheetPreview.value.rows.length);
watch([filter,search,pageSize],()=>{offset.value=0;jumpInput.value='';},{flush:'sync'});
watch([activeId,offset,filter,search,pageSize],()=>void refresh());
onMounted(()=>{void refresh();timer=setInterval(()=>void refresh(),1800);});onUnmounted(()=>clearInterval(timer));
async function pick(which:'book'|'template'|'routes') {await act('pick',async()=>{const ext=which==='book'?'xlsx':which==='template'?'docx':'txt';const p=await open({multiple:false,filters:[{name:ext.toUpperCase(),extensions:[ext]}]});if(typeof p!=='string')return;if(which==='template'){template.value=p;return;}if(which==='routes'){routes.value=p;return;}const found=await invoke<string[]>('inspect',{path:p});if(!found.length)throw new Error('工作簿没有工作表');infile.value=p;sheets.value=found;sheet.value=found[0];});}
async function create(){if(!canImport.value)return;await act('import',async()=>{const id=await invoke<number>('import_file',{path:infile.value,sheet:sheet.value,template:template.value||null,routes:routes.value||null,mapping:{...mapping.value}});switchJob(id);importOpen.value=false;infile.value='';sheet.value='';template.value='';routes.value='';ok.value='工作簿已导入';});}
function keyReady(){
  if(pref.value.keySaved)return true;
  page.value='settings';preview.value=null;error.value='请先保存你的模型 API Key。';return false;
}
function run(limit:number){
  const j=current.value;if(!j||!keyReady())return;
  if(repeatPending.value||trialPending.value||reviewPending.value){
    void act('run',async()=>{await invoke('run_job',{id:j.id,limit:0,startRow:null});});return;
  }
  const row=startInput.value.trim();
  if(row&&(!/^\d+$/.test(row)||Number(row)<j.firstDataRow||Number(row)>j.lastDataRow)){
    error.value=`请输入第 ${j.firstDataRow} 至 ${j.lastDataRow} 行之间的 Excel 行号，或留空。`;return;
  }
  const n=row?Number(row):0;
  void act(limit?'trial':'run',async()=>{await invoke('run_job',{id:j.id,limit,startRow:n===j.startRow?null:n});});
}
function regenerateAll(){
  const j=current.value;if(!j||running.value||!keyReady())return;
  confirmAll.value=null;
  void act('regenerate',async()=>{await invoke('regenerate_job',{id:j.id});});
}
function enqueueCompanies(ids:number[]){
  const j=current.value;if(!j||!ids.length||!keyReady())return;
  void act('enqueue',async()=>{
    const res=await invoke<{added:number;started:boolean}>('enqueue_regeneration',{id:j.id,companies:ids});
    if(activeId.value===j.id)for(const id of ids)selected.value.delete(id);
    ok.value=res.added?res.started?'已开始重新生成 '+count(res.added)+' 家公司。':'已加入重生成队列：'+count(res.added)+' 家。':'这些公司已在重生成队列中。';
  });
}
function runQueued(){const j=current.value;if(j&&keyReady())void act('run-queued',async()=>{await invoke('run_queued',{id:j.id});});}
function saveConcurrency(event:Event){const input=event.target as HTMLSelectElement;const value=Number(input.value);input.value=String(pref.value.concurrency);void act('concurrency',async()=>{await invoke('save_concurrency',{value});});}
function pause(){if(current.value)void act('pause',async()=>{await invoke('pause_job',{id:current.value?.id});ok.value='已暂停领取新公司，已开始的处理完成后会保存。';});}
function stop(){const j=current.value;if(j)void act('stop',async()=>{await invoke('stop_job',{id:j.id});ok.value='本轮运行已结束。已保存的结果会保留，未完成的公司可以下次继续。';});}
function retryReviewAndContinue(){
  const j=current.value;if(!j||!keyReady())return;
  void act('retry-review',async()=>{const n=await invoke<number>('retry_review_and_continue',{id:j.id});ok.value='先重跑 '+count(n)+' 家待复核公司，再自动处理原范围的剩余公司。';});
}
function retryLookups(){const j=current.value;if(!j)return;void act('retry-lookups',async()=>{const n=await invoke<number>('retry_lookups',{id:j.id});ok.value=n?`已重新排队 ${n} 家，请点击「继续处理」或「试跑 20 家」。`:'没有需要重新查询的失败记录。';});}
function download(){const j=current.value;if(!j)return;void act('export',async()=>{const path=await save({defaultPath:j.name.replace(/\.xlsx$/i,'')+'-开发信.xlsx',filters:[{name:'Excel',extensions:['xlsx']}]});if(path){await invoke('export_job',{id:j.id,path});ok.value='已导出：'+nameOnly(path);}});}
function retry(c:Company){if(current.value)void act('retry',async()=>{await invoke('retry_item',{id:current.value?.id,company:c.id});ok.value='已放回待处理队列';});}
function beginManual(c:Company){manual.value=c.profile?{...c.profile}:{source:c.sources.split(',')[0],url:'',name:c.name,country:'',description:'',services:''};}
function submitManual(c:Company){if(!manual.value||!current.value)return;void act('manual',async()=>{await invoke('save_profile',{id:current.value?.id,company:c.id,profile:manual.value});manual.value=null;ok.value='资料已保存，启动任务后生成开发信。';});}
function saveKey(clear=false){if(!clear&&!key.value.trim())return;void act('key',async()=>{await invoke('save_key',{apiKey:clear?'':key.value});key.value='';ok.value=clear?'API Key 已移除':'API Key 已保存在 Windows 凭据管理器';});}
function checkModel(){void act('model',async()=>{await invoke('test_model');ok.value='模型连接和结构化输出测试通过。';});}
function install(){void act('chrome',async()=>{folder.value=await invoke<string>('chrome_setup');await invoke('open_directory',{path:folder.value});ok.value='扩展目录已准备好。更新时在 Chrome 扩展页重新加载现有扩展。';});}
async function copy(text:string){try{await navigator.clipboard.writeText(text);ok.value='已复制';}catch{error.value='无法访问剪贴板';}}
const count=(n:number)=>new Intl.NumberFormat('zh-CN').format(n);
</script>
<template>
 <div class="shell">
  <aside class="sidebar">
   <div class="brand"><div class="brand-icon"><Mail :size="22" :stroke-width="1.9"/></div><div><strong>CHIMON<span>.</span></strong><small>OUTREACH STUDIO</small></div></div>
   <div class="nav-label">工作空间</div>
   <button class="nav" :class="{selected:page==='work'}" @click="page='work'"><Layers3 :size="18"/>开发信工作台<ChevronRight :size="14" class="nav-arrow"/></button>
   <button class="nav" :class="{selected:page==='settings'}" @click="page='settings'"><Settings2 :size="18"/>连接与设置<ChevronRight :size="14" class="nav-arrow"/></button>
   <div class="nav-label recent-label">最近任务 <button title="导入工作簿" @click="importOpen=true"><Plus :size="15"/></button></div>
   <div v-if="!list.length" class="side-empty">暂无工作簿</div>
   <button v-for="j in list.slice(0,12)" :key="j.id" class="job-nav" :class="{on:activeId===j.id&&page==='work'}" @click="switchJob(j.id)" :title="j.name"><FileSpreadsheet :size="15"/><span>{{ j.name.replace(/\.xlsx$/i,'') }}</span></button>
   <div class="side-foot"><div class="dot green"></div><div><b>本机工作空间</b><small>Windows 单机版 · v0.1.0</small></div></div>
  </aside>
  <main>
   <header class="top"><span>工作空间 <ChevronRight :size="12"/> <strong>{{page==='work'?'开发信工作台':'连接与设置'}}</strong></span><button class="connection" @click="page='settings'"><i class="dot" :class="bridgeOnline?'green':'gold'"></i><span>Chrome {{bridgeLabel}}</span></button></header>
   <div class="workspace">
    <div v-if="error||ok" class="toast" :class="{error}" role="status"><component :is="error?CircleAlert:Check" :size="17"/><span>{{error||ok}}</span><button title="关闭通知" @click="error='';ok=''"><X :size="16"/></button></div>
    <template v-if="page==='work'">
     <section class="hero">
      <div class="hero-content"><div class="eyebrow"><span></span> CHIMON OUTREACH</div><h1>开发信工作台<span>.</span></h1><p>将客户表变成一封封有针对性的邮件。按公司查找资料，<br class="wide"/>匹配自营航线，再把正文和标题写回 Excel。</p><button class="btn primary" @click="importOpen=true"><Plus :size="17"/> 导入工作簿 <ArrowUpRight :size="15"/></button></div>
      <svg class="hero-art" viewBox="0 0 425 225" fill="none" aria-hidden="true"><defs><linearGradient id="trace" x1="50" y1="190" x2="400" y2="20" gradientUnits="userSpaceOnUse"><stop stop-color="#554354"/><stop offset=".57" stop-color="#db729e"/><stop offset="1" stop-color="#d6b46b"/></linearGradient><pattern id="grid" width="28" height="28" patternUnits="userSpaceOnUse"><path d="M28 0H0V28" stroke="#b76996" stroke-opacity=".16"/></pattern></defs><path d="M0 0H425V225H0Z" fill="url(#grid)"/><g stroke="#80566e" stroke-opacity=".35"><ellipse cx="292" cy="113" rx="103" ry="77"/><ellipse cx="292" cy="113" rx="67" ry="77"/><ellipse cx="292" cy="113" rx="30" ry="77"/><path d="M190 113H394M212 72c42 24 125 24 160 0M212 154c42-24 125-24 160 0"/></g><path d="M89 190c37-3 69-26 96-51 21-18 88-90 193-86" stroke="url(#trace)" stroke-width="2" stroke-dasharray="5 6"/><path d="M186 139c37 29 97 37 166 19" stroke="#5d997f" stroke-opacity=".6" stroke-dasharray="3 6"/><circle cx="89" cy="190" r="4" fill="#e07ba8"/><circle cx="186" cy="139" r="5" fill="#ef88b5"/><circle cx="378" cy="53" r="5" fill="#d5b66c"/><circle cx="352" cy="158" r="4" fill="#7fc9a6"/><path d="m264 84 40-14-23 35-5-15-12-6Zm12 6 28-20" stroke="#f6a5c5" stroke-width="1.7" stroke-linejoin="round"/><g fill="#ad829e" font-family="monospace" font-size="9" letter-spacing="1.5"><text x="300" y="200">AIR FREIGHT</text><text x="92" y="208">CHINA</text></g></svg>
     </section>
     <template v-if="current">
      <div class="section-top"><div><p class="eyebrow muted">当前工作簿</p><h2>{{current.name.replace(/\.xlsx$/i,'')}}</h2></div><span class="pill" :class="current.status">{{jobLabels[current.status]||current.status}}</span></div>
      <div class="metrics"><div><span><Layers3 :size="15"/> 公司总数</span><b>{{count(current.total)}}</b><small>{{count(current.rows)}} 条 Excel 数据</small></div><div><span class="mint"><Check :size="15"/> 已生成</span><b>{{count(current.done)}}</b><small>正文和标题均已保存</small></div><div><span class="amber"><Search :size="15"/> 未查到</span><b>{{count(current.missing)}}</b><small>导出时两列留空</small></div><div><span class="pink"><CircleAlert :size="15"/> 待复核</span><b>{{count(current.review)}}</b><small>可重试或补充公司资料</small></div></div>
      <div class="progress-card">
       <div class="progress-top"><div><b>整表进度 · 已处理 {{count(handled)}} / {{count(current.total)}} 家</b><small>含已生成、未查到和待复核。</small></div><strong>{{percent}}</strong></div>
       <progress :value="handled" :max="current.total||1" :aria-label="'整表已处理 '+handled+' 家，共 '+current.total+' 家'"/>
       <div v-if="current.runTotal" class="run-progress">
        <div><b>{{runTitles[current.runMode]}} · {{count(current.runDone)}} / {{count(current.runTotal)}} 家</b><small>{{progressRange}}<template v-if="current.runFailures"> · {{count(current.runFailures)}} 家未出新稿</template></small></div>
        <small v-if="runPending&&current.nextRow">队列首项 · Excel 第 {{current.nextRow}} 行<template v-if="current.working"> · {{current.searching}} 家查找 / {{current.generating}} 家生成</template></small>
       </div>
       <p v-if="running&&current.needsBrowser&&!bridgeOnline&&!current.working" class="notice" role="status">{{pref.bridgeStatus==='reload'?'当前公司需要查网页。请在连接与设置中准备扩展，再到 Chrome 扩展页重新加载。':'当前公司需要查网页。连接 Chrome 扩展后会自动继续。'}}</p>
       <p v-if="current.runNote" class="notice" role="status">{{current.runNote}}</p>
       <div v-if="current.regenQueued" class="queue-note" role="status"><span><b>{{count(current.regenQueued)}} 家</b> 等待重新生成<template v-if="trialPending"> · 试跑结束后手动启动</template><template v-else-if="runPending"> · {{!running && current.runMode==='normal'?'也可先处理排队项':'当前批次处理完后继续'}}</template></span><button v-if="!running&&(!runPending||current.runMode==='normal')" class="btn gold-outline" :disabled="!!busy||!!current.working" @click="runQueued">{{runPending?'先运行排队项':'运行排队项'}}</button></div>
       <div class="actions run-actions">
        <div class="run-controls">
         <label class="toolbar-field concurrency-field" title="同时处理的公司数；网页查询每次一家"><span>并发</span><select :value="pref.concurrency" :disabled="!!busy" aria-label="同时处理的公司数" @change="saveConcurrency"><option v-for="n in 5" :key="n" :value="n">{{n}} 家</option></select></label>
         <template v-if="running"><button class="btn pink-outline" :disabled="!!busy" @click="pause"><Pause :size="15"/>暂停</button><button class="btn subdued" :disabled="!!busy" @click="stop"><Square :size="15"/>结束运行</button></template>
         <template v-else>
          <label class="toolbar-field row-field" :title="'数据行范围：'+current.firstDataRow+' 至 '+current.lastDataRow"><span>起始 Excel 行</span><input v-model="startInput" type="text" inputmode="numeric" maxlength="7" placeholder="留空为整表" :disabled="!!busy||repeatPending||trialPending||reviewPending" @keyup.enter="run(0)"></label>
          <button class="btn primary" :disabled="!!busy||(!runPending&&current.status==='done')" @click="run(0)"><Play :size="15"/>{{repeatPending?'继续重新生成':trialPending?'继续试跑':reviewPending?'继续重跑':current.status==='ready'?'开始处理':'继续处理'}}</button>
          <button class="btn subdued" :disabled="!!busy||repeatPending||trialPending||reviewPending||!!current.working||current.status==='done'" @click="run(20)"><Sparkles :size="15"/>试跑 20 家</button>
         </template>
        </div>
        <div><button class="btn gold-outline" :disabled="!!busy||running||!!current.working" @click="confirmAll=current.id"><RotateCcw :size="15"/>全部重新生成</button><button class="btn subdued" :disabled="!!busy" @click="download"><ArrowDownToLine :size="16"/>导出 Excel</button></div>
       </div>
      </div>
      <section class="table-card">
       <div class="table-top"><h3>公司队列</h3><div class="table-tools"><button v-if="current.review" class="btn gold-outline" :disabled="!!busy||running||repeatPending||trialPending||reviewPending||!!current.working" @click="retryReviewAndContinue"><RotateCcw :size="14"/>重跑待复核并继续</button><button v-if="current.missing||current.review" class="btn subdued" :disabled="!!busy||running||repeatPending||trialPending||reviewPending||!!current.working" @click="retryLookups">重新查询失败项</button><label class="search"><Search :size="15"/><input v-model="search" placeholder="搜索公司" aria-label="搜索公司"></label></div></div>
       <div class="tabs"><button v-for="[k,label] in tabs" :key="k" :class="{current:filter===k}" @click="filter=k">{{label}}</button></div>
       <div v-if="selected.size" class="selection-bar"><b>已选 {{count(selected.size)}} 家</b><button class="btn gold-outline" :disabled="!!busy" @click="enqueueCompanies([...selected])"><RotateCcw :size="14"/>重新生成选中项</button><button class="text-btn" @click="selected.clear()">清空选择</button></div>
       <div class="table-scroll"><table><thead><tr><th class="select-col"><input type="checkbox" aria-label="选择本页公司" :checked="!!pageCompanies.length&&pagePicked===pageCompanies.length" :indeterminate="pagePicked>0&&pagePicked<pageCompanies.length" :disabled="!pageCompanies.length" @change="togglePage(($event.target as HTMLInputElement).checked)"></th><th>公司名称</th><th>来源</th><th>Excel 行</th><th>状态</th><th><span class="sr-only">打开</span></th></tr></thead><tbody>
        <tr v-for="c in pageCompanies" :key="c.id" :class="{'selected-row':selected.has(c.id)}"><td class="select-col"><input type="checkbox" :checked="selected.has(c.id)" :aria-label="'选择 '+c.name" @change="toggleCompany(c.id,($event.target as HTMLInputElement).checked)"></td><td><button class="company-name" @click="preview=c;manual=null">{{c.name}}</button></td><td><span class="source" v-for="source in c.sources.split(',')" :key="source">{{source}}</span></td><td>{{c.firstRow}}<small v-if="c.rowCount>1"> · {{c.rowCount}} 条</small></td><td><span class="pill" :class="c.status">{{stateLabels[c.status]}}</span><span v-if="c.queued&&!['searching','generating'].includes(c.status)" class="pill queued">待重生成</span></td><td><button class="icon-btn" :aria-label="'查看 '+c.name" @click="preview=c;manual=null"><ChevronRight :size="16"/></button></td></tr>
       </tbody></table></div>
       <div v-if="!pageCompanies.length" class="empty-list">当前筛选下没有公司</div>
       <div class="paging company-paging"><div><span>共 {{count(detail?.matched||0)}} 家</span><label>每页 <select v-model="pageSize" aria-label="每页显示公司数"><option v-for="size in [10,25,50,100]" :key="size" :value="size">{{size}} 家</option></select></label></div><div class="page-buttons" aria-label="公司列表页码"><button class="icon-btn" aria-label="上一页" :disabled="pageNumber===1" @click="goPage(pageNumber-1)"><ChevronLeft :size="16"/></button><template v-for="p in nearbyPages" :key="p"><button v-if="typeof p==='number'" class="icon-btn page-number" :class="{current:pageNumber===p}" :aria-current="pageNumber===p?'page':undefined" :aria-label="'第 '+p+' 页'" @click="goPage(p)">{{p}}</button><span v-else class="page-gap" aria-hidden="true">…</span></template><button class="icon-btn" aria-label="下一页" :disabled="pageNumber===pageCount" @click="goPage(pageNumber+1)"><ChevronRight :size="16"/></button></div><form class="page-jump" @submit.prevent="jumpPage"><label>跳至 <input v-model="jumpInput" type="text" inputmode="numeric" maxlength="7" :placeholder="String(pageNumber)" :disabled="pageCount===1" :aria-label="'跳到页码，最多 '+pageCount+' 页'"></label><button class="btn subdued" :disabled="pageCount===1||!jumpInput.trim()">前往</button></form></div>
      </section>
     </template>
     <template v-else>
      <div class="section-top"><div><p class="eyebrow muted">WORKBOOKS</p><h2>我的工作簿</h2></div><span class="count-tag">{{list.length}} 项任务</span></div>
      <section class="empty-card"><div class="empty-icon"><Inbox :size="29" :stroke-width="1.45"/></div><h3>从一张客户表开始</h3><p>导入含有公司名称和源头文件的 .xlsx，系统会按公司归并查找。<br class="wide"/>每次进展自动保存，随时可以暂停、继续或导出。</p><button class="btn subdued" @click="importOpen=true"><FolderOpen :size="16"/> 选择 Excel</button></section>
      <div class="steps"><div><span>01</span><FileSpreadsheet :size="18"/><div><b>导入客户表</b><small>非洲客户表预设 · 可自选列</small></div></div><div><span>02</span><Search :size="18"/><div><b>查找公司资料</b><small>JCtrans / WCA 登录页面</small></div></div><div><span>03</span><Mail :size="18"/><div><b>生成并导出</b><small>按原行写回两列</small></div></div></div>
     </template>
    </template>
    <template v-else>
     <div class="settings-title"><p class="eyebrow"><span></span> CONNECTIONS</p><h1>连接与设置<span>.</span></h1><p>在这台电脑连接模型和浏览器，以后可直接打开任务继续。</p></div>
     <section class="settings-card"><div class="set-head"><div class="set-icon"><KeyRound :size="21"/></div><div><h2>模型连接</h2><p>已预填模型参数，每位同事使用自己的 API Key。</p></div><span class="pill" :class="pref.keySaved?'done':'pending'">{{pref.keySaved?'已保存 Key':'未配置'}}</span></div><dl><div><dt>网关</dt><dd>{{pref.baseUrl}}</dd></div><div><dt>模型</dt><dd>{{pref.model}}</dd></div><div><dt>推理强度</dt><dd>{{pref.reasoning}}</dd></div></dl><label class="field">API Key<input v-model="key" type="password" autocomplete="off" placeholder="粘贴你的网关 API Key" @keyup.enter="saveKey()"></label><div class="actions"><div><button class="btn primary" :disabled="!key.trim()||!!busy" @click="saveKey()"><Check :size="16"/>保存 Key</button><button class="btn subdued" :disabled="!pref.keySaved||!!busy" @click="checkModel"><Sparkles :size="16"/>{{busy==='model'?'正在测试…':'测试连接'}}</button></div><button v-if="pref.keySaved" class="text-btn" @click="saveKey(true)">移除 Key</button></div></section>
     <section class="settings-card"><div class="set-head"><div class="set-icon chrome"><Chrome :size="21"/></div><div><h2>Chrome 扩展</h2><p>使用当前 Chrome 用户里的 JCtrans 和 WCA 登录。<span v-if="pref.bridgeVersion"> 需要扩展 {{pref.bridgeVersion}}。</span></p></div><span class="pill" :class="bridgeOnline?'done':'missing'">{{bridgeLabel}}</span></div><ol class="instructions"><li>点击下方按钮准备本机扩展。</li><li>已安装：在 <code>chrome://extensions</code> 找到 CHIMON 扩展卡片，点「重新加载」。</li><li>首次安装：开启开发者模式，选择「加载已解压的扩展程序」，只选直接包含 <code>manifest.json</code> 的目录。</li><li>打开 CHIMON 扩展菜单，点「连接工作台」。</li></ol><div class="actions"><div><button class="btn primary" :disabled="!!busy" @click="install"><FolderOpen :size="16"/>准备 Chrome 扩展</button><button class="btn subdued" @click="copy('chrome://extensions')">复制扩展页地址</button></div></div><div v-if="folder"><p class="path" @click="copy(folder)">{{folder}}</p><button class="btn subdued" @click="copy(folder)">复制扩展目录</button></div></section>
    </template>
    <footer>CHIMON INTERNATIONAL LOGISTICS <span>·</span> OUTREACH STUDIO</footer>
   </div>
  </main>
  <div v-if="importOpen" class="veil" @click.self="importOpen=false">
   <section class="modal import-modal" role="dialog" aria-modal="true" aria-label="导入工作簿">
    <div class="modal-head"><div class="set-icon"><FileSpreadsheet :size="22"/></div><h2>导入工作簿</h2><button class="icon-btn" title="关闭" @click="importOpen=false"><X :size="19"/></button></div>
    <p>选定要用于查询的 Excel 列。导出时写入开发信内容和开发信标题。</p>
    <button class="file-choice main-file" @click="pick('book')"><FileSpreadsheet :size="21"/><b>{{infile?nameOnly(infile):'选择 .xlsx 工作簿'}}</b><FolderOpen :size="18"/></button>
    <div v-if="sheets.length" class="form-grid">
     <label class="field">工作表<select v-model="sheet"><option v-for="s in sheets" :key="s">{{s}}</option></select></label>
     <label class="field">列模板<select v-model="preset" @change="choosePreset"><option value="africa">非洲客户表（B 列公司，N 列来源）</option><option value="custom">自定义列</option></select></label>
    </div>
    <div v-if="sheets.length&&preset==='custom'" class="form-grid">
     <label v-for="[field,label,required] in ([['company','公司名称',true],['source','搜索来源',true],['member','会员号',false],['website','公司网站',false]] as const)" :key="field" class="field">{{label}}
      <select v-model="mapping[field]"><option :value="required?0:null">{{required?'选择列':'不使用'}}</option><option v-for="col in sheetPreview?.columns||availableColumns" :value="col.number" :key="col.number">{{col.label}}（第 {{col.number}} 列） {{col.title}}</option></select>
     </label>
     <label class="field">表头所在行（选填）<input :value="mapping.headerRow??''" type="number" min="1" max="1048576" placeholder="留空自动识别" @input="mapping.headerRow=($event.target as HTMLInputElement).valueAsNumber||null"></label>
    </div>
    <p v-if="loadingPreview" role="status">正在读取工作表预览…</p>
    <p v-else-if="previewError||sheetPreview?.warning" class="inline-error" role="status">{{previewError||sheetPreview?.warning}}</p>
    <div v-else-if="sheetPreview" class="import-preview"><b>数据预览 · 表头在第 {{sheetPreview.headerRow}} 行</b>
     <div class="table-scroll"><table><thead><tr><th>行号</th><th>公司名称</th><th>搜索来源</th><th v-if="mapping.member">会员号</th><th v-if="mapping.website">公司网站</th></tr></thead><tbody><tr v-for="row in sheetPreview.rows" :key="row.number"><td>{{row.number}}</td><td>{{row.company}}</td><td>{{row.source||'—'}}</td><td v-if="mapping.member">{{row.member||'—'}}</td><td v-if="mapping.website">{{row.website||'—'}}</td></tr></tbody></table></div>
    </div>
    <div class="reference"><button class="file-choice" @click="pick('template')"><BookOpen :size="17"/><span>{{template?nameOnly(template):'邮件模板 · 使用内置版本'}}</span><ChevronRight :size="15"/></button><button class="file-choice" @click="pick('routes')"><Layers3 :size="17"/><span>{{routes?nameOnly(routes):'自营航线 · 使用内置版本'}}</span><ChevronRight :size="15"/></button></div>
    <div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions"><button class="btn subdued" @click="importOpen=false">取消</button><button class="btn primary" :disabled="!canImport||!!busy" @click="create">{{busy==='import'?'正在读取…':'导入并查看'}} <ArrowRight :size="15"/></button></div>
   </section>
  </div>
  <div v-if="confirmAll!==null&&current?.id===confirmAll" class="veil" @click.self="confirmAll=null"><section class="modal" role="dialog" aria-modal="true" aria-label="全部重新生成">
   <div class="modal-head"><div class="set-icon"><RotateCcw :size="20"/></div><h2>全部重新生成</h2></div>
   <p>将从工作表第一条数据开始，依次处理 {{count(current.total)}} 家公司。每家生成成功后会替换该公司的旧正文和标题。</p>
   <div class="modal-actions"><button class="btn subdued" @click="confirmAll=null">取消</button><button class="btn primary" @click="regenerateAll">确认重新生成</button></div>
  </section></div>
  <div v-if="preview" class="veil drawer-veil" @click.self="preview=null;manual=null"><aside class="drawer" role="dialog" aria-modal="true" aria-label="公司与开发信详情"><div class="modal-head"><button class="icon-btn" title="返回" @click="preview=null;manual=null"><ArrowLeft :size="19"/></button><div><p class="eyebrow muted">公司资料</p><h2>{{preview.name}}</h2></div><button class="icon-btn" title="关闭" @click="preview=null;manual=null"><X :size="19"/></button></div><p class="drawer-meta"><span class="pill" :class="preview.status">{{stateLabels[preview.status]}}</span><span>第 {{preview.firstRow}} 行 · {{preview.rowCount}} 条记录</span></p><p v-if="preview.note" class="notice">{{preview.note}}</p><template v-if="manual"><div class="manual"><label class="field">来源<select v-model="manual.source"><option v-for="s in preview.sources.split(',')" :key="s">{{s}}</option></select></label><label class="field">公司详情网址<input v-model="manual.url" placeholder="https://…"></label><label class="field">所在地<input v-model="manual.country" placeholder="国家或地区"></label><label class="field">公司简介<textarea v-model="manual.description" rows="5"/></label><label class="field">服务范围<textarea v-model="manual.services" rows="3"/></label><div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions"><button class="btn subdued" @click="manual=null">取消</button><button class="btn primary" :disabled="!!busy||!manual.url" @click="submitManual(preview)">保存公司资料</button></div></div></template><template v-else><section v-if="preview.profile" class="letter"><h3>{{preview.profile.source}} · {{preview.profile.country||'公司详情'}}</h3><p v-if="preview.profile.notice" class="notice">{{preview.profile.notice}}</p><p>{{preview.profile.description}}</p><p>{{preview.profile.services}}</p><button class="text-btn" @click="copy(preview.profile!.url)">复制详情网址</button></section><section v-if="preview.body&&preview.subject" class="letter"><span class="eyebrow muted">开发信标题</span><h3>{{preview.subject}}</h3><span class="eyebrow muted">开发信正文</span><p class="letter-body">{{preview.body}}</p><div class="actions"><div><button class="btn subdued" @click="copy(preview.subject)">复制标题</button><button class="btn subdued" @click="copy(preview.body)">复制正文</button><button class="btn gold-outline" :disabled="!!busy||preview.queued" @click="enqueueCompanies([preview.id])"><RotateCcw :size="15"/>{{preview.queued?'已排队重新生成':running||runPending?'加入重生成队列':'重新生成这家公司'}}</button></div></div></section><div v-else class="actions"><div><button v-if="['review','missing'].includes(preview.status)" class="btn subdued" :disabled="!!busy||running" @click="retry(preview)">重新排队</button><button v-if="['review','missing','pending','ready'].includes(preview.status)" class="btn primary" :disabled="running" @click="beginManual(preview)">补录公司资料</button><button class="btn gold-outline" :disabled="!!busy||preview.queued" @click="enqueueCompanies([preview.id])"><RotateCcw :size="15"/>{{preview.queued?'已排队重新生成':running||runPending?'加入重生成队列':'重新生成这家公司'}}</button></div></div></template></aside></div>
 </div>
</template>
