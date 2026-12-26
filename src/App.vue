<script setup lang="ts">
import { useLocale } from './i18n';
const { t, locale } = useLocale();
import {computed,nextTick,onMounted,onUnmounted,ref,watch} from 'vue';
import {desktopCloseError,desktopClosing} from './desktopClose';
import {invoke} from '@tauri-apps/api/core';
import {getVersion} from '@tauri-apps/api/app';
import WritingRulesEditor from './WritingRules.vue';
import WorkspaceTypography from './WorkspaceTypography.vue';
import planeLogo from '../src-tauri/icons/plane.svg';
import lightPlaneLogo from './plane-light.svg';
import OutreachMark from './OutreachMark.vue';
import BackdropGlobe from './BackdropGlobe.vue';
import LanguageSwitcher from './i18n/LanguageSwitcher.vue';
import ThemeToggle from './ThemeToggle.vue';
import DesktopDataSettings from './DesktopDataSettings.vue';
import HtmlMailDesk from './HtmlMailDesk.vue';
import QuoteDesk from './quote/QuoteDesk.vue';
import DailyDesk from './daily/DailyDesk.vue';
import JcLocalDesk from './JcLocalDesk.vue';
import SkillTables from './SkillTables.vue';
import SkillContent from './SkillContent.vue';
import MailCleanupDesk from './MailCleanupDesk.vue';
import CreativeDesk from './CreativeDesk.vue';
import CreativeModelSettings from './CreativeModelSettings.vue';
import { Film, ImagePlus } from 'lucide-vue-next';
import './skills.css';
import {roundLabel,type DraftVersion,type RoundOverview,type WritingRules,type MailTemplate,type WritingSetup} from './writing';
import {open,save} from '@tauri-apps/plugin-dialog';
import {Archive,ArrowDownToLine,ArrowLeft,ArrowRight,ArrowUpRight,BookOpen,Check,ChevronDown,ChevronLeft,ChevronRight,Chrome,CircleAlert,FileSpreadsheet,FolderOpen,Globe,Inbox,Layers3,LocateFixed,Mail,MonitorOff,Pause,Play,Plus,RotateCcw,Search,Settings2,Sparkles,Square,Type,X} from 'lucide-vue-next';

type Job={id:number;name:string;sheet:string;status:string;total:number;rows:number;done:number;missing:number;review:number;working:number;created:number;nextRow:number;runNote:string;startRow:number;runMode:string;runSource:RunSource;runRegenerate:boolean;runDeferred:number;runTotal:number;runDone:number;runFailures:number;firstDataRow:number;lastDataRow:number;needsBrowser:boolean;regenQueued:number;searching:number;generating:number;searchingRow:number|null;generatingRows:string|null;skipped:number};
type Profile={source:string;url:string;name:string;country:string;description:string;services:string;notice?:string};
type Company={id:number;name:string;firstRow:number;rowCount:number;sources:string;status:string;body:string;subject:string;note:string;profile:Profile|null;queued:boolean;roundFailed:boolean;priorRound:number|null;skipped:boolean};
type Detail={job:Job;companies:Company[];matched:number;offset:number;roundOverview:RoundOverview};
type Mapping={company:number;source:number;member:number|null;website:number|null;headerRow:number|null};
type SheetPreview={draftRows:number;unversionedDraftRows:number;draftRounds:number[];filenameRound:number|null;columns:{number:number;label:string;title:string}[];headerRow:number;rows:{number:number;company:string;source:string;member:string;website:string}[];warning:string};
type LookupProtection={enabled:boolean;threshold:number};
type Pref={testVersion:boolean;keySaved:boolean;baseUrl:string;model:string;reasoning:string;bridgeStatus:'connected'|'reload'|'disconnected';bridgeVersion:string;concurrency:number;lookupProtection:LookupProtection;backgroundRunEnabled:boolean;keepAwakeStatus:'idle'|'requested'|'failed'};
const desktop='__TAURI_INTERNALS__' in window;
const appVersion=ref('');
const globe=ref<InstanceType<typeof BackdropGlobe>|null>(null);
const quoteOpened=ref(false),dailyOpened=ref(false);
const page=ref<'work'|'market'|'contacts'|'whatsapp'|'settings'|'quote'|'daily'|'typography'|'jc'|'storage'|'mailCleanup'|'creative'|'imageStudio'>('work'), list=ref<Job[]>([]), activeId=ref<number|null>(null), detail=ref<Detail|null>(null), pref=ref<Pref>({testVersion:false,keySaved:false,baseUrl:'https://api.liu-dada.com/v1',model:'',reasoning:'xhigh',bridgeStatus:'disconnected',bridgeVersion:'',concurrency:1,lookupProtection:{enabled:true,threshold:3},backgroundRunEnabled:false,keepAwakeStatus:'idle'});
const jcOpened=ref(false),mailCleanupOpened=ref(false);
const storageRevision=ref(0);
const openSettingsGroup=ref('');
function goCreativeSettings(){ page.value='settings';openSettingsGroup.value='models'; void nextTick(()=>document.getElementById('creative-model-heading')?.scrollIntoView({block:'center'})); }
watch(page,(next,previous)=>{if(next!=='settings'&&previous==='settings'){openSettingsGroup.value='';}});
function toggleSettings(group:string){openSettingsGroup.value=openSettingsGroup.value===group?'':group;}
const pageLabels={work:'开发信工作台',market:'市场批量模板',contacts:'客户资料',whatsapp:'WhatsApp 工具',settings:'连接与设置',quote:'询盘与报价',daily:'便签',typography:'字体与样式',jc:'JC客户爬取',storage:'数据保存位置',mailCleanup:'清理邮箱',creative:'视频工作台',imageStudio:'生图工作台'};
const skillsOpened=ref({market:false,contacts:false,whatsapp:false});
const whatsappTab=ref<'number'|'ice'>('number'), iceOpened=ref(false);
watch(page,p=>{if(p==='market'||p==='contacts'||p==='whatsapp')skillsOpened.value[p]=true;});
watch(whatsappTab,p=>{if(p==='ice')iceOpened.value=true;});
watch(page,p=>{if(p==='quote')quoteOpened.value=true;if(p==='daily')dailyOpened.value=true;if(p==='jc')jcOpened.value=true;if(p==='mailCleanup')mailCleanupOpened.value=true;});
const lookupProtectionOpen=ref(false), lookupProtectionEnabled=ref(true), lookupProtectionThreshold=ref<number|string>(3);
const lookupProtectionDialog=ref<HTMLFormElement|null>(null), lookupProtectionButton=ref<HTMLButtonElement|null>(null);
let lookupBackdropPointer:number|null=null, lookupBackdropClick=false;
const preview=ref<Company|null>(null), manual=ref<Profile|null>(null), importOpen=ref(false), infile=ref(''), template=ref(''), routes=ref(''), sheets=ref<string[]>([]), sheet=ref('');
const error=ref(''), ok=ref(''), busy=ref(''), filter=ref(''), search=ref(''), offset=ref(0), folder=ref('');
const africa=():Mapping=>({company:2,source:14,member:3,website:12,headerRow:null});
const mapping=ref<Mapping>(africa()), preset=ref<'africa'|'custom'>('africa'), sheetPreview=ref<SheetPreview|null>(null), loadingPreview=ref(false), previewError=ref('');
const pageSize=ref(25), jumpInput=ref(''), selected=ref(new Set<number>());
const locatedCompany = ref<number | null>(null);
const locatingProcessing = ref(false);
let revealLocatedCompany = false;
type BatchMode='all'|'failed'|'next';
const viewing=ref<number|null>(null), confirmBatch=ref<BatchMode|null>(null), batchTitle=ref(''), requirement=ref('');
const roundOverview=computed(()=>detail.value?.roundOverview), currentRound=computed(()=>roundOverview.value?.rounds.find(r=>r.number===roundOverview.value?.currentRound));
const historical=computed(()=>viewing.value!==null&&viewing.value!==currentRound.value?.number);
const shownRound=computed(()=>historical.value?roundOverview.value?.rounds.find(r=>r.number===viewing.value):currentRound.value);
const roundPickerLabel=computed(()=>{
  const round=shownRound.value??currentRound.value;
  return round?roundLabel(round)+(round.number===currentRound.value?.number?t('（当前）'):''):'';
});
const setupModal=ref<'template'|'rules'|'snapshot'|null>(null), setup=ref<WritingSetup|null>(null), ruleEdit=ref<WritingRules|null>(null), chosenTemplate=ref<{path:string|null;data:MailTemplate}|null>(null);
const htmlMail=ref<{initial?:{subject:string;body:string}}|null>(null);
type ExportMode = 'all' | 'success' | 'failure';
const management=ref(false), exportModal=ref(false), exportSelection=ref<number|null>(null);
const exportMode=ref<ExportMode>('all');
const versions=ref<DraftVersion[]>([]), companyRound=ref<number|null>(null);
const deleteTarget=ref<{round:number|null;company:number|null;text:string}|null>(null);
const pickedVersion=computed(()=>versions.value.find(v=>v.number===companyRound.value));
const olderDraft=computed(()=>companyRound.value!==null&&companyRound.value!==currentRound.value?.number);
const displayedMail=computed(()=>historical.value||olderDraft.value?pickedVersion.value:preview.value);
function openHtmlMail(useDraft=false){
  const mail=displayedMail.value;
  htmlMail.value=useDraft&&mail?{initial:{subject:mail.subject,body:mail.body}}:{};
}
type StartPosition = 'resume' | 'remaining' | 'row' | 'all';
type RunSource = 'all' | 'JC' | 'WCA';
type ScopeRequest = { id: number; limit: number; startRow: number; regenerateExisting: boolean; source: RunSource };
const sourceLabels: Record<RunSource, string> = { all: '全部来源', JC: '包含 JC', WCA: '包含 WCA' };
const startPosition = ref<StartPosition>('all');
const startInput = ref('');
const regenerateExisting = ref(false);
const runSource = ref<RunSource>('all');
const confirmScope = ref<ScopeRequest | null>(null);
const availableColumns = ref<SheetPreview['columns']>([]);
const current=computed(()=>detail.value?.job.id===activeId.value?detail.value.job:null);
const handled=computed(()=>current.value?current.value.done+current.value.missing+current.value.review+current.value.skipped:0);
const progress=computed(()=>current.value?.total?handled.value*100/current.value.total:0);
const percent=computed(()=>progress.value===0||progress.value===100?progress.value+'%':(progress.value<1?'<1%':Math.min(99.9,Math.floor(progress.value*10)/10)+'%'));
const runPending=computed(()=>!!current.value && current.value.runDone<current.value.runTotal);
const hasRemainingQueue = computed(() => runPending.value || !!current.value?.runDeferred);
const repeatPending=computed(()=>runPending.value&&['all','failed','single','selected'].includes(current.value?.runMode||''));
const runTitles:Record<string,string>={normal:'本轮处理',scoped_regen:'重生成指定范围',trial:'本轮试跑',all:'整表重新生成',failed:'仅重跑本轮失败',single:'单家公司重新生成',selected:'选中公司重新生成',review_continue:'重跑待复核并继续'};
const running=computed(()=>current.value?.status==='running');
const progressRange=computed(()=>current.value?.runMode==='review_continue'?'待复核优先，随后接原范围':current.value?.runMode==='all'?'整张工作表':current.value?.runMode==='failed'?'仅本轮失败公司':['single','selected'].includes(current.value?.runMode||'')?'仅选中的公司':current.value?.startRow?'处理范围 · Excel 第 '+current.value.startRow+' 行起':'处理范围 · 整表');
const reviewPending=computed(()=>runPending.value&&current.value?.runMode==='review_continue');
const trialPending=computed(()=>runPending.value&&current.value?.runMode==='trial');
const remainingCompanies = computed(() => current.value ? current.value.runTotal - current.value.runDone : 0);
const filteringRemaining = computed(() => startPosition.value === 'remaining');
const rebuildingScope = computed(() => startPosition.value === 'all' || startPosition.value === 'row');
const runButtonLabel = computed(() => {
  if (startPosition.value === 'resume') return '继续上次运行';
  if (filteringRemaining.value) return '按筛选继续';
  if (startPosition.value === 'all') return regenerateExisting.value ? '重生成整表' : '从整表开始';
  const row = startInput.value.trim();
  const fromRow = /^\d+$/.test(row) ? `从第 ${Number(row)} 行` : '从指定行';
  return fromRow + (regenerateExisting.value ? '重新生成' : '开始');
});
watch([() => current.value?.id, running, runPending, hasRemainingQueue], () => {
  const job = current.value;
  if (!job || job.id !== activeId.value) return;
  startPosition.value = runPending.value ? 'resume' : job.runDeferred ? 'remaining' : job.startRow > 0 ? 'row' : 'all';
  startInput.value = job.startRow > 0 ? String(job.startRow) : '';
  runSource.value = job.runSource;
  regenerateExisting.value = filteringRemaining.value && job.runRegenerate;
});
watch(startPosition, (position, previous) => {
  const job = current.value;
  if (!job) return;
  if (position === 'remaining') regenerateExisting.value = job.runRegenerate;
  if (previous === 'remaining' && rebuildingScope.value) regenerateExisting.value = false;
});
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
async function markSelectedCompanies(skipped: boolean) {
  const id = activeId.value;
  const companies = [...selected.value];
  if (id === null || !companies.length) return;
  await act('mark-skipped', async () => {
    const changed = await invoke<number>('set_companies_skipped', {id, companies, skipped});
    if (activeId.value === id) selected.value.clear();
    ok.value = skipped ? '已将 ' + changed + ' 家公司标为跳过。' : '已取消 ' + changed + ' 家公司的跳过标记。';
  });
}
function toggleCompany(id:number,checked:boolean){if(checked)selected.value.add(id);else selected.value.delete(id);}
function togglePage(checked:boolean){for(const c of pageCompanies.value)toggleCompany(c.id,checked);}
function goPage(p: number) {
  if (!Number.isInteger(p)) return;
  locatedCompany.value = null;
  offset.value = (Math.min(pageCount.value, Math.max(1, p)) - 1) * pageSize.value;
}
async function locateProcessing() {
  const jobId = activeId.value;
  const size = pageSize.value;
  if (jobId === null || locatingProcessing.value) return;
  locatingProcessing.value = true;
  locatedCompany.value = null;
  error.value = '';
  ok.value = '';
  try {
    const target = await invoke<{companyId: number; offset: number} | null>('processing_location', {id: jobId, pageSize: size});
    if (jobId !== activeId.value || size !== pageSize.value) return;
    if (!target) {
      ok.value = '当前没有正在搜索或生成的公司，请稍后再试。';
      return;
    }
    viewing.value = null;
    filter.value = '';
    search.value = '';
    offset.value = target.offset;
    revealLocatedCompany = true;
    locatedCompany.value = target.companyId;
  } catch (e) {
    error.value = String(e);
  } finally {
    locatingProcessing.value = false;
  }
}
function jumpPage(){const input=jumpInput.value.trim();if(!/^\d+$/.test(input)||Number(input)<1||Number(input)>pageCount.value){error.value='请输入 1 至 '+pageCount.value+' 的页码。';return;}goPage(Number(input));jumpInput.value='';}
const bridgeOnline=computed(()=>pref.value.bridgeStatus==='connected');
const bridgeLabel=computed(()=>bridgeOnline.value?'已连接':pref.value.bridgeStatus==='reload'?'请重新加载扩展':'未连接');
const nameOnly=(v:string)=>v.split(/[\\/]/).pop()||v;
const jobLabels:Record<string,string>={ready:'待开始',running:'处理中',paused:'已暂停',stopped:'已结束',review:'待复核',done:'已完成'};
const stateLabels:Record<string,string>={pending:'待查找',searching:'搜索中',ready:'待生成',generating:'生成中',done:'已生成',missing:'未查到',review:'待复核'};
const tabs=[['','全部公司'],['open','待处理'],['done','已生成'],['missing','未查到'],['review','待复核'],['skipped','已跳过']];
const jobsLoaded=ref(!desktop), jobsError=ref('');
let timer: ReturnType<typeof setInterval> | undefined, request = 0, jobsRequest = 0;
let refreshesInFlight = 0, jobReads = 0, settingsRead = false;
function openWork(){page.value='work';if(!jobReads)void refreshJobs();}
async function refreshJobs(){
  if(!desktop)return;
  const seq=++jobsRequest;
  jobReads++;
  let timeout:ReturnType<typeof setTimeout>|undefined;
  try{
    const jobs=await Promise.race([invoke<Job[]>('jobs'),new Promise<never>((_,reject)=>{timeout=setTimeout(()=>reject(Error(t('最近任务读取超时'))),8000)})]);
    if(seq!==jobsRequest)return;
    if(!Array.isArray(jobs))throw Error(t('最近任务读取失败'));
    list.value=jobs;
    jobsLoaded.value=true;
    jobsError.value='';
    if(activeId.value===null&&jobs.length)activeId.value=jobs[0].id;
  }catch(e){if(seq===jobsRequest)jobsError.value=String(e);}
  finally{clearTimeout(timeout);jobReads--;}
}
async function refreshSettings(){
  if(!desktop||settingsRead)return;
  settingsRead=true;
  try{pref.value=await invoke<Pref>('settings');}
  catch(e){if(page.value==='settings'&&!error.value)error.value=String(e);}
  finally{settingsRead=false;}
}
async function refreshDetail(){
  if(!desktop)return;
  const seq=++request, id=activeId.value, company=preview.value?.id;
  refreshesInFlight++;
  try{
    const d=id===null?null:await invoke<Detail>('job_detail',{id,offset:offset.value,filter:filter.value,search:search.value,pageSize:pageSize.value,round:viewing.value});
    if(seq!==request||activeId.value!==id)return;
    detail.value=d;
    if(d&&d.offset!==offset.value)offset.value=d.offset;
    if(id!==null&&company!==undefined){
      const c=await invoke<Company>('company_detail',{id,company});
      if(seq!==request||activeId.value!==id||preview.value?.id!==company)return;
      if(c&&!historical.value)preview.value=c;
      void loadVersions(id,company);
    }
  }catch(e){if(seq===request&&!error.value)error.value=String(e);}
  finally { refreshesInFlight--; }
}
async function act(n:string,f:()=>Promise<void>){if(busy.value)return;busy.value=n;error.value='';ok.value='';try{if(!desktop)throw new Error('请在 Windows 桌面程序内操作。');await f();void refreshSettings();await Promise.all([refreshJobs(),refreshDetail()]);}catch(e){error.value=String(e);}finally{busy.value='';}}
function switchJob(id:number){selected.value.clear();jumpInput.value='';confirmBatch.value=null;confirmScope.value=null;viewing.value=null;management.value=false;setupModal.value=null;exportModal.value=false;deleteTarget.value=null;preview.value=null;manual.value=null;offset.value=0;activeId.value=id;filter.value='';search.value='';page.value='work';}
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
const importRound = ref('');
watch([infile, sheet], () => { importRound.value = ''; });
const defaultImportRound = computed(() => sheetPreview.value?.filenameRound ?? 1);
const validImportRound = computed(() => {
  const value = importRound.value.trim();
  return !sheetPreview.value?.unversionedDraftRows || value === '' || (/^\d{1,6}$/.test(value) && Number(value) > 0);
});
const canImport=computed(()=>!!infile.value&&!loadingPreview.value&&!!sheetPreview.value&&!sheetPreview.value.warning&&!!sheetPreview.value.rows.length&&validImportRound.value);
watch([filter,search,pageSize],()=>{offset.value=0;jumpInput.value='';},{flush:'sync'});
watch([activeId, filter, search, pageSize, viewing], () => {
  locatedCompany.value = null;
  revealLocatedCompany = false;
}, {flush: 'sync'});
watch([pageCompanies, locatedCompany], ([companies, id]) => {
  if (!revealLocatedCompany || id === null || !companies.some(company => company.id === id)) return;
  document.getElementById('company-row-' + id)?.scrollIntoView({block: 'center'});
  revealLocatedCompany = false;
}, {flush: 'post'});
watch([activeId,offset,filter,search,pageSize,viewing],()=>void refreshDetail());
watch(page,value=>{if(value==='settings')void refreshSettings();});
onMounted(() => {
  if(desktop)void getVersion().then(version=>{appVersion.value=version;}).catch(()=>{});
  void refreshJobs();
  void refreshSettings();
  timer = setInterval(() => {
    if (!jobReads) void refreshJobs();
    void refreshSettings();
    if (activeId.value!==null&&!refreshesInFlight) void refreshDetail();
  }, 1800);
});
onUnmounted(() => clearInterval(timer));
async function pick(which:'book'|'template'|'routes') {await act('pick',async()=>{const ext=which==='book'?'xlsx':which==='template'?'docx':'txt';const p=await open({multiple:false,filters:[{name:ext.toUpperCase(),extensions:[ext]}]});if(typeof p!=='string')return;if(which==='template'){template.value=p;return;}if(which==='routes'){routes.value=p;return;}const found=await invoke<string[]>('inspect',{path:p});if(!found.length)throw new Error('工作簿没有工作表');infile.value=p;sheets.value=found;sheet.value=found[0];});}
async function create(){if(!canImport.value)return;await act('import',async()=>{const id=await invoke<number>('import_file',{path:infile.value,sheet:sheet.value,template:template.value||null,routes:routes.value||null,mapping:{...mapping.value},unversionedRound:sheetPreview.value?.unversionedDraftRows&&importRound.value.trim()?Number(importRound.value):null});switchJob(id);importOpen.value=false;infile.value='';sheet.value='';template.value='';routes.value='';ok.value='工作簿已导入';});}
function keyReady(){
  if(pref.value.keySaved)return true;
  page.value='settings';preview.value=null;error.value='请先保存你的模型 API Key。';return false;
}
function run(limit: number) {
  const job = current.value;
  if (!job || job.id !== activeId.value || running.value || busy.value || !keyReady()) return;
  if (startPosition.value === 'resume' && limit === 0) {
    void act('resume', () => invoke('resume_job', { id: job.id }));
    return;
  }
  if (job.working) return;
  if (filteringRemaining.value) {
    if (limit || !hasRemainingQueue.value) return;
    void act('filter-remaining', () => invoke('filter_remaining_job', {
      id: job.id, source: runSource.value, regenerateExisting: regenerateExisting.value,
    }));
    return;
  }

  let startRow = 0;
  if (startPosition.value === 'row') {
    const row = startInput.value.trim();
    startRow = Number(row);
    if (!/^\d+$/.test(row) || startRow < job.firstDataRow || startRow > job.lastDataRow) {
      error.value = `请输入 Excel 第 ${job.firstDataRow} 至 ${job.lastDataRow} 行之间的行号。`;
      return;
    }
  } else if (startPosition.value === 'resume') {
    // A separate trial uses the saved range when the resume option is selected.
    startRow = job.startRow;
  }

  const request: ScopeRequest = {
    id: job.id, limit, startRow, regenerateExisting: limit === 0 && regenerateExisting.value,
    source: startPosition.value === 'resume' ? job.runSource : runSource.value,
  };
  if (hasRemainingQueue.value) {
    error.value = '';
    confirmScope.value = request;
  } else {
    startScope(request, false);
  }
}
function startScope(request: ScopeRequest, replacePending: boolean) {
  if (request.id !== activeId.value) return;
  void act(request.limit ? 'trial' : 'run', async () => {
    await invoke('run_job', { ...request, replacePending });
    confirmScope.value = null;
  });
}
function openBatch(mode:BatchMode){batchTitle.value='';requirement.value='';confirmBatch.value=mode;}
function regenerateBatch(){
  const j=current.value,mode=confirmBatch.value;if(!j||!mode||running.value)return;
  if(!keyReady()){confirmBatch.value=null;return;}
  void act('regenerate',async()=>{
    const n=await invoke<number>('regenerate_job',{id:j.id,mode,next:mode==='next'?{title:batchTitle.value,requirement:requirement.value}:null});
    viewRound(null);confirmBatch.value=null;ok.value='已为 '+count(n)+' 家公司排队。';
  });
}
function viewRound(number:number|null){viewing.value=number;offset.value=0;filter.value='';selected.value.clear();preview.value=null;manual.value=null;}
function openSetup(kind:'template'|'rules'|'snapshot',number:number|null=null){
  const j=current.value;if(!j)return;
  void act('writing-setup',async()=>{
    const data=await invoke<WritingSetup>('writing_setup',{id:j.id,round:number});
    setup.value=data;ruleEdit.value=data.rules;chosenTemplate.value=null;setupModal.value=kind;
  });
}
function pickTemplate(useDefault=false){
  void act('template-pick',async()=>{
    const path=useDefault?null:await open({multiple:false,filters:[{name:'Word',extensions:['docx']}]});
    if(!useDefault&&typeof path!=='string')return;
    const value=typeof path==='string'?path:null;
    chosenTemplate.value={path:value,data:await invoke<MailTemplate>('inspect_template',{path:value})};
  });
}
function storeTemplate(){const j=current.value,p=chosenTemplate.value;if(!j||!p)return;void act('template-save',async()=>{await invoke('save_template',{id:j.id,path:p.path});setupModal.value=null;ok.value='模板已保存。';});}
function storeRules(){const j=current.value,r=ruleEdit.value;if(!j||!r)return;void act('rules-save',async()=>{await invoke('save_writing_rules',{id:j.id,rules:r});setupModal.value=null;ok.value='写信规则已保存。';});}
function resetRules(){void act('rules-defaults',async()=>{ruleEdit.value=await invoke<WritingRules>('default_writing_rules');});}
function openCompany(c:Company){
  const j=current.value;if(!j)return;
  preview.value=c;manual.value=null;companyRound.value=shownRound.value?.number??null;versions.value=[];
  void loadVersions(j.id,c.id);
}
async function loadVersions(id:number,company:number){
  try {const data=await invoke<DraftVersion[]>('company_versions',{id,company});if(activeId.value===id&&preview.value?.id===company)versions.value=data;}
  catch(e){if(activeId.value===id&&preview.value?.id===company)error.value=String(e);}
}
function removeHistory(){
  const j=current.value,t=deleteTarget.value;if(!j||!t)return;
  void act('history-delete',async()=>{
    await invoke('delete_draft_history',{id:j.id,round:t.round,company:t.company});
    deleteTarget.value=null;
    if(t.company!==null&&preview.value?.id===t.company){companyRound.value=currentRound.value?.number??null;await loadVersions(j.id,t.company);}
    else if(t.company===null&&(t.round===null||viewing.value===t.round))viewRound(null);
    ok.value='历史已删除。';
  });
}
const versionName=(n:number)=>{const r=roundOverview.value?.rounds.find(x=>x.number===n);return r?roundLabel(r):'V'+n;};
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
function saveBackgroundRun(event:Event){
  const input=event.target as HTMLInputElement;
  const enabled=input.checked;
  input.checked=pref.value.backgroundRunEnabled;
  void act('background-run',async()=>{await invoke('save_background_run',{enabled});});
}
function openLookupProtection(){
  const protection=pref.value.lookupProtection;
  lookupProtectionEnabled.value=protection.enabled;
  lookupProtectionThreshold.value=protection.threshold;
  lookupBackdropPointer=null;
  lookupBackdropClick=false;
  lookupProtectionOpen.value=true;
  void nextTick(()=>lookupProtectionDialog.value?.focus());
}
function closeLookupProtection(){
  lookupBackdropPointer=null;
  lookupBackdropClick=false;
  lookupProtectionOpen.value=false;
  void nextTick(()=>lookupProtectionButton.value?.focus());
}
function lookupBackdropDown(e:PointerEvent){
  lookupBackdropClick=false;
  if(e.isPrimary&&e.button===0)lookupBackdropPointer=e.target===e.currentTarget?e.pointerId:null;
}
function lookupBackdropUp(e:PointerEvent){
  if(lookupBackdropPointer!==e.pointerId||e.button!==0)return;
  lookupBackdropPointer=null;
  // A touch may retain pointer capture on the backdrop even if it ends over the form.
  lookupBackdropClick=document.elementFromPoint(e.clientX,e.clientY)===e.currentTarget;
}
function clickLookupBackdrop(){
  if(lookupBackdropClick)closeLookupProtection();
}
function lookupBackdropCancel(e:PointerEvent){
  if(lookupBackdropPointer===e.pointerId)lookupBackdropPointer=null;
}
async function saveLookupProtection(){
  const enabled=lookupProtectionEnabled.value;
  const threshold=enabled?Number(lookupProtectionThreshold.value):pref.value.lookupProtection.threshold;
  let saved=false;
  await act('lookup-protection',async()=>{
    await invoke('save_lookup_protection',{enabled,threshold});
    saved=true;
    ok.value='网页查询暂停保护设置已保存。';
  });
  if(saved&&lookupProtectionOpen.value)closeLookupProtection();
}
function pause(){if(current.value)void act('pause',async()=>{await invoke('pause_job',{id:current.value?.id});ok.value='已暂停。未完成的查找和生成会在继续运行后恢复。';});}
function stop(){const j=current.value;if(j)void act('stop',async()=>{await invoke('stop_job',{id:j.id});ok.value='本轮运行已结束。已保存的结果会保留，未完成的公司可以下次继续。';});}
function retryReviewAndContinue(){
  const j=current.value;if(!j||!keyReady())return;
  void act('retry-review',async()=>{const n=await invoke<number>('retry_review_and_continue',{id:j.id});ok.value='先重跑 '+count(n)+' 家待复核公司，再自动处理原范围的剩余公司。';});
}
function retryLookups(){const j=current.value;if(!j)return;void act('retry-lookups',async()=>{const n=await invoke<number>('retry_lookups',{id:j.id});ok.value=n?`已重新排队 ${n} 家，请选择开始位置，或点击「试跑 20 家」。`:'没有需要重新查询的失败记录。';});}
function openExport(){
  exportSelection.value=historical.value?viewing.value:currentRound.value?.number??null;
  exportMode.value='all';
  error.value='';
  exportModal.value=true;
}
function download(){const j=current.value;if(!j)return;const round=exportSelection.value, mode=exportMode.value;void act('export',async()=>{
  const tag=round===null?'最新稿':versionName(round).replace(' · ','-').replace(/[<>:"/\\|?*]/g,'-');
  const suffix=mode==='success'?'-成功项':mode==='failure'?'-失败项':'';
  const path=await save({defaultPath:j.name.replace(/\.xlsx$/i,'')+'-开发信-'+tag+suffix+'.xlsx',filters:[{name:'Excel',extensions:['xlsx']}]});
  if(path){await invoke('export_job',{id:j.id,path,round,mode});exportModal.value=false;ok.value='已导出：'+nameOnly(path);}
});}
function retry(c:Company){if(current.value)void act('retry',async()=>{await invoke('retry_item',{id:current.value?.id,company:c.id});ok.value='已放回待处理队列';});}
function beginManual(c:Company){manual.value=c.profile?{...c.profile}:{source:c.sources.split(',')[0],url:'',name:c.name,country:'',description:'',services:''};}
function submitManual(c:Company){if(!manual.value||!current.value)return;void act('manual',async()=>{await invoke('save_profile',{id:current.value?.id,company:c.id,profile:manual.value});manual.value=null;ok.value='资料已保存，启动任务后生成开发信。';});}
const browsers={chrome:{name:'Chrome',url:'chrome://extensions'},edge:{name:'Edge',url:'edge://extensions'},firefox:{name:'Firefox',url:'about:debugging#/runtime/this-firefox'},brave:{name:'Brave',url:'brave://extensions'},vivaldi:{name:'Vivaldi',url:'vivaldi://extensions'}};
const browserChoice=ref<keyof typeof browsers>('chrome');
function install() {
  void act('chrome', async () => {
    folder.value = await invoke<string>('chrome_setup',{browser:browserChoice.value});
    ok.value = '扩展已准备好。请在所选浏览器中加载。';
  });
}
async function copy(text:string){try{await navigator.clipboard.writeText(text);ok.value='已复制';}catch{error.value='无法访问剪贴板';}}
async function openQuoteMail(hit:{job:number;company:number;round:number}){switchJob(hit.job);if(hit.round>0)viewing.value=hit.round;await refreshDetail();preview.value=await invoke<Company>('company_detail',{id:hit.job,company:hit.company});if(hit.round>0){companyRound.value=hit.round;await loadVersions(hit.job,hit.company);}}
const numberFormat=computed(()=>new Intl.NumberFormat(locale.value));
const count=(n:number)=>numberFormat.value.format(n);
</script>
<template>
 <div class="shell">
  <aside class="sidebar" :class="{'sidebar--outreach':page==='work'||page==='market'}">
   <div class="brand"><button class="brand-icon brand-notes" type="button" :aria-label="t('打开每日工作便签')" :aria-current="page==='daily'?'page':undefined" :title="t('打开每日工作便签')" @click="page='daily'"><img class="brand-logo-dark" :src="planeLogo" alt="" width="38" height="38"><img class="brand-logo-light" :src="lightPlaneLogo" alt="" width="38" height="38"></button><div><strong>CHIMON<span>.</span></strong><small class="brand-hint">{{ t('点击左侧logo进入便签') }}</small></div></div>
   <nav class="side-work" aria-labelledby="side-work-label">
    <div id="side-work-label" class="nav-label">{{ t('工作空间') }}</div>
    <button class="nav" :class="{selected:page==='quote'}" :aria-current="page==='quote'?'page':undefined" @click="page='quote'"><Inbox :size="18"/>{{ t('询盘与报价') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button class="nav" :class="{selected:page==='work'||page==='market'}" :aria-current="page==='work'||page==='market'?'page':undefined" @click="openWork"><Layers3 :size="18"/>{{ t('开发信工作台') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='contacts'}" :aria-current="page==='contacts'?'page':undefined" @click="page='contacts'"><FileSpreadsheet :size="18"/>{{t('客户资料')}}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='whatsapp'}" :aria-current="page==='whatsapp'?'page':undefined" @click="page='whatsapp'"><Mail :size="18"/>{{t('WhatsApp 工具')}}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='jc'}" :aria-current="page==='jc'?'page':undefined" @click="page='jc'"><Archive :size="18"/>{{ t('JC客户爬取') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='mailCleanup'}" :aria-current="page==='mailCleanup'?'page':undefined" @click="page='mailCleanup'"><Mail :size="18"/>{{ t('清理邮箱') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='creative'}" :aria-current="page==='creative'?'page':undefined" @click="page='creative'"><Film :size="18"/>{{t('视频工作台')}}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='imageStudio'}" :aria-current="page==='imageStudio'?'page':undefined" @click="page='imageStudio'"><ImagePlus :size="18"/>{{t('生图工作台')}}<ChevronRight :size="14" class="nav-arrow"/></button>
   </nav>
   <section class="side-recent" aria-labelledby="side-recent-label">
    <div class="nav-label recent-label"><span id="side-recent-label">{{ t('最近任务') }}<small v-if="list.length" class="recent-count" aria-hidden="true"> · {{count(list.length)}}</small></span><button v-if="desktop" :title="t('导入工作簿')" :aria-label="t('导入工作簿')" @click="importOpen=true"><Plus :size="15"/></button></div>
    <div v-if="!desktop" class="side-empty">{{ t('请在桌面工作台查看本机任务。') }}</div>
    <div v-else-if="jobsError" class="side-empty" role="status" :title="jobsError">{{ t('最近任务读取失败') }} <button class="text-btn" @click="refreshJobs">{{ t('重试') }}</button></div>
    <div v-else-if="!jobsLoaded" class="side-empty" role="status">{{ t('正在读取最近任务…') }}</div>
    <div v-else-if="!list.length" class="side-empty">{{ t('暂无工作簿') }}</div>
    <div v-if="list.length" class="side-jobs">
     <button v-for="j in list.slice(0,12)" :key="j.id" class="job-nav" :aria-current="activeId===j.id&&page==='work'?'true':undefined" @click="switchJob(j.id)" :title="j.name"><FileSpreadsheet :size="15"/><span>{{ j.name.replace(/\.xlsx$/i,'') }}</span></button>
    </div>
   </section>
   <nav class="side-system" aria-labelledby="side-system-label">
    <div id="side-system-label" class="nav-label">{{ t('系统管理') }}</div>
    <button class="nav" :class="{selected:page==='settings'}" :aria-current="page==='settings'?'page':undefined" @click="page='settings'"><Settings2 :size="18"/>{{ t('连接与设置') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button class="nav" :class="{selected:page==='typography'}" :aria-current="page==='typography'?'page':undefined" @click="page='typography'"><Type :size="18"/>{{ t('字体与样式') }}<ChevronRight :size="14" class="nav-arrow"/></button>
    <button v-if="desktop" class="nav" :class="{selected:page==='storage'}" :aria-current="page==='storage'?'page':undefined" @click="page='storage'"><FolderOpen :size="18"/>{{t('数据保存位置')}}<ChevronRight :size="14" class="nav-arrow"/></button>
   </nav>
   <div class="side-foot"><div class="dot green"></div><div><b>{{ t('本机工作空间') }}</b><small>{{ t('Windows 单机版') }}<template v-if="appVersion"> · v{{appVersion}}</template></small></div></div>
  </aside>
  <main>
   <header class="top"><span>{{page==='settings'||page==='typography'||page==='storage'?t('系统管理'):t('工作空间')}} <ChevronRight :size="12"/> <strong>{{t(pageLabels[page])}}<template v-if="pref.testVersion">{{ t('（测试版）') }}</template></strong></span><div class="top-tools"><button type="button" class="connection" :title="t('放大地球仪')" :aria-label="t('放大地球仪')" @click="globe?.show($event)"><Globe :size="16"/></button><LanguageSwitcher/><ThemeToggle/><button class="connection" @click="page='settings'"><i class="dot" :class="bridgeOnline?'green':'gold'"></i><span>{{t('浏览器')}} {{t(bridgeLabel)}}</span></button></div></header>
   <div class="workspace" :class="{'workspace-notes':page==='daily','workspace-outreach':page==='work'}">
    <div class="workspace-backdrop"><BackdropGlobe ref="globe"/><OutreachMark/></div>
    <div v-if="desktopClosing&&!desktopCloseError" class="toast" role="status">{{t('正在保存资料，完成后将关闭工作台…')}}</div>
    <div v-if="desktopCloseError||error||ok" class="toast" :class="{error:desktopCloseError||error}" role="status"><component :is="desktopCloseError||error?CircleAlert:Check" :size="17"/><span>{{t(desktopCloseError||error||ok)}}</span><button :title="t('关闭通知')" @click="desktopCloseError='';error='';ok=''"><X :size="16"/></button></div>
    <nav v-if="desktop&&(page==='work'||page==='market')" class="outreach-switch" :aria-label="t('生成方式')">
      <button type="button" :aria-current="page==='work'?'page':undefined" @click="page='work'">{{t('按公司生成')}}</button>
      <button type="button" :aria-current="page==='market'?'page':undefined" @click="page='market'">{{t('市场批量生成')}}</button>
    </nav>
    <SkillContent v-if="skillsOpened.market" v-show="page==='market'" area="market"/>
    <section v-if="skillsOpened.contacts" v-show="page==='contacts'"><header class="settings-title"><h1>{{t('客户资料')}}</h1></header><SkillTables area="contacts"/></section>
    <section v-if="skillsOpened.whatsapp" v-show="page==='whatsapp'">
      <header class="settings-title"><h1>{{t('WhatsApp 工具')}}</h1></header>
      <div class="skill-actions"><button class="btn subdued" :class="{'skill-active':whatsappTab==='number'}" :aria-pressed="whatsappTab==='number'" @click="whatsappTab='number'">{{t('号码表')}}</button><button class="btn subdued" :class="{'skill-active':whatsappTab==='ice'}" :aria-pressed="whatsappTab==='ice'" @click="whatsappTab='ice'">{{t('破冰文案')}}</button></div>
      <SkillTables v-show="whatsappTab==='number'" area="whatsapp"/>
      <SkillContent v-if="iceOpened" v-show="whatsappTab==='ice'" area="whatsapp"/>
    </section>
    <template v-if="page==='work'">
     <section class="hero" aria-labelledby="outreach-title">
      <div class="hero-content">
       <p class="eyebrow"><span></span> CHIMON <b aria-hidden="true">/</b> OUTREACH</p>
       <h1 id="outreach-title">{{ t('开发信工作台') }}</h1>
       <p class="hero-summary">{{ t('导入客户表，查找公司资料并匹配航线。生成的标题和正文可写回 Excel。') }}</p>
      </div>
      <button class="btn primary" @click="importOpen=true"><Plus :size="16"/>{{ t('导入工作簿') }}<ArrowUpRight :size="14"/></button>
     </section>
     <template v-if="current">
      <div class="section-top"><div><p class="eyebrow muted">{{ t('当前工作簿') }}</p><h2 dir="auto">{{current.name.replace(/\.xlsx$/i,'')}}</h2></div><span class="pill" :class="current.status">{{t(jobLabels[current.status]||current.status)}}</span></div>
      <div v-show="!historical" class="progress-card">
       <div class="progress-top"><div><b>{{ t('整表进度 · 已处理') }} {{count(handled)}} / {{count(current.total)}} {{ t('家') }}</b><small>{{ t('含已生成、未查到和待复核。') }}</small></div><strong>{{percent}}</strong></div>
       <progress :value="handled" :max="current.total||1" :aria-label="t('整表已处理 ')+handled+t(' 家，共 ')+current.total+t(' 家')"/>
       <div v-if="current.runTotal" class="run-progress">
        <div><b>{{t(runTitles[current.runMode])}} · {{count(current.runDone)}} / {{count(current.runTotal)}} {{ t('家') }}</b><small>{{t(progressRange)}} · {{t(sourceLabels[current.runSource])}}<template v-if="current.runDeferred"> · {{count(current.runDeferred)}} {{ t('家暂未纳入') }}</template><template v-if="current.runFailures"> · {{count(current.runFailures)}} {{ t('家未出新稿') }}</template></small></div>
        <div v-if="runPending&&current.nextRow">
         <small>{{ t('队列首项 · Excel 第') }} {{current.nextRow}} {{ t('行') }}</small>
         <small v-if="current.searchingRow">{{ t('正在查找 · Excel 第') }} {{current.searchingRow}} {{ t('行') }}</small>
         <small v-if="current.generatingRows">{{ t('正在生成 · Excel 第') }} {{current.generatingRows}} {{ t('行') }}</small>
        </div>
       </div>
       <p v-if="running&&current.needsBrowser&&!bridgeOnline&&!current.working" class="notice" role="status">{{pref.bridgeStatus==='reload'?t('当前公司需要查网页。请在连接与设置中准备扩展，再到 Chrome 扩展页重新加载。'):t('当前公司需要查网页。连接 Chrome 扩展后会自动继续。')}}</p>
       <p v-if="current.runNote" class="notice" role="status">{{current.runNote}}</p>
       <div v-if="current.regenQueued" class="queue-note" role="status"><span><b>{{count(current.regenQueued)}} {{ t('家') }}</b> {{ t('等待重新生成') }}<template v-if="trialPending"> {{ t('· 试跑结束后手动启动') }}</template><template v-else-if="runPending"> · {{!running && current.runMode==='normal'?t('也可先处理排队项'):t('当前批次处理完后继续')}}</template></span><button v-if="!running&&(!runPending||current.runMode==='normal')" class="btn gold-outline" :disabled="!!busy||!!current.working" @click="runQueued">{{runPending?t('先运行排队项'):t('运行排队项')}}</button></div>
       <fieldset v-if="!running" class="start-position" :disabled="!!busy">
        <legend>{{ t('开始位置') }}</legend>
        <div class="start-options">
         <label v-if="runPending" class="start-option">
          <input v-model="startPosition" type="radio" name="start-position" value="resume">
          <span>{{ t('从上次运行停止位置开始') }}</span>
         </label>
         <label v-if="hasRemainingQueue" class="start-option">
          <input v-model="startPosition" type="radio" name="start-position" value="remaining">
          <span>{{ t('筛选上次剩余队列') }}</span>
         </label>
         <label class="start-option">
          <input v-model="startPosition" type="radio" name="start-position" value="row">
          <span>{{ t('重新从指定 Excel 行开始') }}</span>
         </label>
         <label class="start-option">
          <input v-model="startPosition" type="radio" name="start-position" value="all">
          <span>{{ t('从整表开始') }}</span>
         </label>
        </div>
        <p v-if="startPosition==='resume'" class="start-hint">
         {{t(sourceLabels[current.runSource])}} · {{current.runRegenerate?t('重新生成已有稿件'):t('跳过已有稿件')}} · <template v-if="current.nextRow">{{ t('下一家在 Excel 第') }} {{current.nextRow}} {{ t('行 ·') }} </template>{{ t('剩余') }} {{count(remainingCompanies)}} {{ t('家') }} </p>
        <div v-else class="start-settings">
         <label v-if="startPosition==='row'" class="toolbar-field row-field">
          <span>{{ t('起始 Excel 行') }}</span>
          <input v-model="startInput" type="text" inputmode="numeric" maxlength="7" :placeholder="String(current.firstDataRow)" aria-describedby="start-row-range" @keyup.enter="run(0)">
         </label>
         <label class="toolbar-field run-source-field">{{ t('公司来源') }} <select v-model="runSource">
           <option v-for="(label, source) in sourceLabels" :key="source" :value="source">{{t(label)}}</option>
          </select>
         </label>
         <label class="toolbar-field existing-drafts-field">{{ t('已有稿件') }} <select v-model="regenerateExisting">
           <option :value="false">{{ t('跳过') }}</option><option :value="true">{{ t('重新生成') }}</option>
          </select>
         </label>
         <span v-if="startPosition==='row'" id="start-row-range" class="start-hint">{{ t('数据行范围') }} {{current.firstDataRow}}–{{current.lastDataRow}}</span>
         <span v-if="runSource!=='all'" class="start-hint">{{ t('双来源公司也会纳入，需要网页查询时只查') }} {{runSource}}。</span>
         <span v-if="filteringRemaining" class="start-hint">{{ t('在上次未完成的') }} {{count(remainingCompanies+current.runDeferred)}} {{ t('家中筛选，其余公司保留在剩余队列。') }}</span>
         <span v-else-if="!regenerateExisting" class="start-hint">{{ t('正式运行时，之前未查到或待复核的公司也会按行重试。') }}</span>
         <span v-if="current.working" class="start-hint">{{ t('当前公司处理完后可切换范围。') }}</span>
        </div>
       </fieldset>
       <div class="actions run-actions">
        <div class="run-controls">
         <label class="toolbar-picker concurrency-field" :title="t('同时处理的公司数；网页查询每次一家')">
          <span class="toolbar-picker-name">{{ t('并发') }}</span>
          <span class="toolbar-picker-value" aria-hidden="true"><bdi>{{ count(pref.concurrency) }} {{ t('家') }}</bdi><ChevronDown :size="14"/></span>
          <select :value="pref.concurrency" :disabled="!!busy" :aria-label="t('同时处理的公司数')" @change="saveConcurrency">
           <option v-for="n in 5" :key="n" :value="n">{{ count(n) }} {{ t('家') }}</option>
          </select>
         </label>
         <button ref="lookupProtectionButton" class="btn subdued" :disabled="!!busy" @click="openLookupProtection"><CircleAlert :size="15"/>{{ t('异常暂停 ·') }} {{pref.lookupProtection.enabled?pref.lookupProtection.threshold+t(' 家'):t('已关闭')}}</button>
         <template v-if="running"><button class="btn pink-outline" :disabled="!!busy" @click="pause"><Pause :size="15"/>{{ t('暂停') }}</button><button class="btn subdued" :disabled="!!busy" @click="stop"><Square :size="15"/>{{ t('结束运行') }}</button></template>
         <template v-else>
          <button class="btn primary" :disabled="!!busy||(startPosition!=='resume'&&!!current.working)||(rebuildingScope&&!regenerateExisting&&current.status==='done'&&!current.missing)" @click="run(0)"><Play :size="15"/>{{t(runButtonLabel)}}</button>
          <button v-if="!filteringRemaining" class="btn subdued" :disabled="!!busy||(rebuildingScope?regenerateExisting:current.runMode==='scoped_regen')||repeatPending||trialPending||reviewPending||!!current.working||current.status==='done'" @click="run(20)"><Sparkles :size="15"/>{{ t('试跑 20 家') }}</button>
         </template>
        </div>
        <div><button class="btn subdued" :disabled="!!busy" @click="openExport"><ArrowDownToLine :size="16"/>{{ t('导出 Excel') }}</button></div>
       </div>
      </div>
      <div v-show="!historical" class="metrics"><div><span><Layers3 :size="15"/> {{ t('公司总数') }}</span><b>{{count(current.total)}}</b><small>{{count(current.rows)}} {{ t('条 Excel 数据') }}</small></div><div><span class="mint"><Check :size="15"/> {{ t('已生成') }}</span><b>{{count(current.done)}}</b><small>{{ t('正文和标题均已保存') }}</small></div><div><span class="amber"><Search :size="15"/> {{ t('未查到') }}</span><b>{{count(current.missing)}}</b><small>{{ t('导出时两列留空') }}</small></div><div><span class="pink"><CircleAlert :size="15"/> {{ t('待复核') }}</span><b>{{count(current.review)}}</b><small>{{ t('可重试或补充公司资料') }}</small></div></div>
      <section v-if="currentRound" class="round-panel" :aria-label="t('开发信轮次')">
       <div class="round-line"><div class="round-heading"><p class="eyebrow muted">{{ t('当前生成轮') }}</p><h3>{{roundLabel(currentRound)}}</h3><p class="round-summary">{{count(currentRound.generated)}} {{ t('家有稿 ·') }} {{count(currentRound.failed)}} {{ t('家上次失败 ·') }} {{count(current.total-currentRound.attempted)}} {{ t('家未出结果') }}</p></div>
        <div class="round-buttons round-controls">
         <label class="toolbar-picker round-picker">
          <span class="toolbar-picker-name">{{ t('查看轮次') }}</span>
          <span class="toolbar-picker-value" aria-hidden="true"><bdi>{{ roundPickerLabel }}</bdi><ChevronDown :size="14"/></span>
          <select :value="viewing??''" @change="viewRound(($event.target as HTMLSelectElement).value?Number(($event.target as HTMLSelectElement).value):null)">
           <option value="">{{roundLabel(currentRound)}}{{ t('（当前）') }}</option>
           <option v-for="r in roundOverview?.rounds.filter(r=>r.number!==currentRound?.number)" :key="r.number" :value="r.number">{{roundLabel(r)}}</option>
          </select>
         </label>
         <button class="btn subdued" @click="management=true">{{ t('历史管理') }}</button>
        </div>
       </div>
       <div class="round-line round-settings"><div><small>{{currentRound.locked?t('下一轮的模板与规则'):t('本轮的模板与规则')}}</small><span :title="roundOverview?.templateName">{{roundOverview?.templateName}}</span></div><div class="round-buttons"><button class="btn subdued" :disabled="!!busy" @click="openSetup('template')"><BookOpen :size="15"/>{{ t('预览 / 更换模板') }}</button><button class="btn subdued" :disabled="!!busy" @click="openSetup('rules')"><Settings2 :size="15"/>{{ t('写信规则') }}</button></div></div>
       <div class="round-buttons batch-buttons"><button class="btn subdued" :disabled="!!busy||running||!!current.working" @click="openBatch('all')">{{ t('全部重新生成本轮') }}</button><button class="btn gold-outline" :disabled="!!busy||running||!!current.working||!currentRound.failed" @click="openBatch('failed')">{{ t('全部重新生成本轮失败的（') }}{{count(currentRound.failed)}}）</button><button class="btn primary" :disabled="!!busy||running||!!current.working" @click="openBatch('next')">{{ t('全部重新生成下一轮') }} <ArrowRight :size="14"/></button></div>
       <p v-if="historical&&shownRound" class="notice">{{ t('正在查看') }} {{roundLabel(shownRound)}}{{ t('。生成操作仍作用于当前轮。') }} <button class="text-btn" @click="openSetup('snapshot',shownRound.number)">{{ t('查看这一轮的模板与规则') }}</button></p>
      </section>
      <section class="table-card">
       <div class="table-top"><h3>{{historical&&shownRound?roundLabel(shownRound)+t(' · 公司稿件'):t('公司队列')}}</h3><div class="table-tools"><button v-if="historical" class="btn subdued" :disabled="!!busy" @click="openExport"><ArrowDownToLine :size="15"/>{{ t('导出 Excel') }}</button><button v-if="!historical&&current.review" class="btn gold-outline" :disabled="!!busy||running||repeatPending||trialPending||reviewPending||!!current.working" @click="retryReviewAndContinue"><RotateCcw :size="14"/>{{ t('重跑待复核并继续') }}</button><button v-if="!historical&&(current.missing||current.review)" class="btn subdued" :disabled="!!busy||running||repeatPending||trialPending||reviewPending||!!current.working" @click="retryLookups">{{ t('重新查询失败项') }}</button><label class="search"><Search :size="15"/><input v-model="search" :placeholder="t('搜索公司')" :aria-label="t('搜索公司')"></label></div></div>
       <div class="tabs" role="group" :aria-label="t('按生成状态筛选')"><button v-for="[k,label] in tabs" :key="k" :aria-pressed="filter===k" @click="filter=k">{{historical&&k==='open'?t('未生成'):historical&&k==='review'?t('失败'):label}}</button></div>
       <div v-if="!historical&&selected.size" class="selection-bar"><b>{{ t('已选') }} {{count(selected.size)}} {{ t('家') }}</b><button class="btn gold-outline" :disabled="!!busy" @click="enqueueCompanies([...selected])"><RotateCcw :size="14"/>{{ t('重新生成选中项') }}</button><button class="btn subdued" :disabled="!!busy" @click="markSelectedCompanies(true)">{{ t('跳过选中公司') }}</button><button class="btn subdued" :disabled="!!busy" @click="markSelectedCompanies(false)">{{ t('取消跳过') }}</button><button class="text-btn" @click="selected.clear()">{{ t('清空选择') }}</button></div>
       <div class="table-scroll"><table><thead><tr><th v-if="!historical" class="select-col"><input type="checkbox" :aria-label="t('选择本页公司')" :checked="!!pageCompanies.length&&pagePicked===pageCompanies.length" :indeterminate="pagePicked>0&&pagePicked<pageCompanies.length" :disabled="!pageCompanies.length" @change="togglePage(($event.target as HTMLInputElement).checked)"></th><th>{{ t('公司名称') }}</th><th>{{ t('来源') }}</th><th>{{ t('Excel 行') }}</th><th>{{ t('状态') }}</th><th><span class="sr-only">{{ t('打开') }}</span></th></tr></thead><tbody>
        <tr v-for="c in pageCompanies" :key="c.id" :id="'company-row-' + c.id" :class="{'selected-row':selected.has(c.id),'located-row':locatedCompany===c.id}"><td v-if="!historical" class="select-col"><input type="checkbox" :checked="selected.has(c.id)" :aria-label="t('选择 ')+c.name" @change="toggleCompany(c.id,($event.target as HTMLInputElement).checked)"></td><td><button class="company-name" @click="openCompany(c)">{{c.name}}</button></td><td><span class="source" v-for="source in c.sources.split(',')" :key="source">{{source}}</span></td><td>{{c.firstRow}}<small v-if="c.rowCount>1"> · {{c.rowCount}} {{ t('条') }}</small></td><td><span class="pill" :class="c.skipped?'skipped':c.status">{{c.skipped?t('已跳过'):historical?(c.status==='done'?t('已生成'):c.status==='review'?t('失败'):t('未生成')):t(stateLabels[c.status])}}</span><span v-if="shownRound" class="pill round-pill">V{{shownRound.number}}</span><span v-if="!historical&&!c.skipped&&c.roundFailed&&c.status==='done'" class="pill review round-pill">{{ t('重做失败 · 保留本轮稿') }}</span><button v-if="!historical&&!c.skipped&&!c.body&&c.priorRound" class="text-btn round-pill" @click="openCompany(c);companyRound=c.priorRound">{{ t('查看 V') }}{{c.priorRound}} {{ t('旧稿') }}</button><span v-if="!historical&&c.queued&&!['searching','generating'].includes(c.status)" class="pill queued">{{ t('待重生成') }}</span></td><td><button class="icon-btn" :aria-label="t('查看 ')+c.name" @click="openCompany(c)"><ChevronRight :size="16"/></button></td></tr>
       </tbody></table></div>
       <div v-if="!pageCompanies.length" class="empty-list">{{ t('当前筛选下没有公司') }}</div>
       <div class="paging company-paging"><div><span>{{ t('共') }} {{count(detail?.matched||0)}} {{ t('家') }}</span><label>{{ t('每页') }} <select v-model="pageSize" :aria-label="t('每页显示公司数')"><option v-for="size in [10,25,50,100]" :key="size" :value="size">{{size}} {{ t('家') }}</option></select></label></div><div class="page-buttons" :aria-label="t('公司列表页码')"><button class="icon-btn" :aria-label="t('上一页')" :disabled="pageNumber===1" @click="goPage(pageNumber-1)"><ChevronLeft :size="16"/></button><template v-for="p in nearbyPages" :key="p"><button v-if="typeof p==='number'" class="icon-btn page-number" :class="{current:pageNumber===p}" :aria-current="pageNumber===p?'page':undefined" :aria-label="t('第 ')+p+t(' 页')" @click="goPage(p)">{{p}}</button><span v-else class="page-gap" aria-hidden="true">…</span></template><button class="icon-btn" :aria-label="t('下一页')" :disabled="pageNumber===pageCount" @click="goPage(pageNumber+1)"><ChevronRight :size="16"/></button></div><form class="page-jump" @submit.prevent="jumpPage"><label>{{ t('跳至') }} <input v-model="jumpInput" type="text" inputmode="numeric" maxlength="7" :placeholder="String(pageNumber)" :disabled="pageCount===1" :aria-label="t('跳到页码，最多 ')+pageCount+t(' 页')"></label><button class="btn subdued" :disabled="pageCount===1||!jumpInput.trim()">{{ t('前往') }}</button></form>
        <button class="btn subdued locate-processing" :disabled="locatingProcessing||!current.working"
          :title="current.working?t('跳到最近开始搜索或生成的公司'):t('当前没有正在搜索或生成的公司')" @click="locateProcessing">
          <LocateFixed :size="14"/>{{ t('定位处理进度') }} </button>
       </div>
      </section>
     </template>
     <section v-else-if="!desktop||!jobsLoaded||jobsError||activeId!==null" class="empty-card" aria-live="polite">
      <h3>{{ t('开发信工作台') }}</h3>
      <p>{{ !desktop?t('请在桌面工作台查看本机任务。'):jobsError?t('最近任务读取失败'):error||t(activeId===null?'正在读取最近任务…':'正在读取任务详情…') }}</p>
      <button v-if="jobsError||error" class="btn subdued" @click="error='';refreshJobs();refreshDetail()">{{t('重试')}}</button>
     </section>
     <template v-else>
      <div class="section-top"><div><p class="eyebrow muted">WORKBOOKS</p><h2>{{ t('我的工作簿') }}</h2></div><span class="count-tag">{{list.length}} {{ t('项任务') }}</span></div>
      <section class="empty-card"><div class="empty-icon"><Inbox :size="29" :stroke-width="1.45"/></div><h3>{{ t('从一张客户表开始') }}</h3><p>{{ t('导入含有公司名称和源头文件的 .xlsx，系统会按公司归并查找。') }}<br class="wide"/>{{ t('每次进展自动保存，随时可以暂停、继续或导出。') }}</p><button class="btn subdued" @click="importOpen=true"><FolderOpen :size="16"/> {{ t('选择 Excel') }}</button></section>
      <div class="steps"><div><span>01</span><FileSpreadsheet :size="18"/><div><b>{{ t('导入客户表') }}</b><small>{{ t('非洲客户表预设 · 可自选列') }}</small></div></div><div><span>02</span><Search :size="18"/><div><b>{{ t('查找公司资料') }}</b><small>{{ t('JCtrans / WCA 登录页面') }}</small></div></div><div><span>03</span><Mail :size="18"/><div><b>{{ t('生成并导出') }}</b><small>{{ t('按原行写回两列') }}</small></div></div></div>
     </template>
    </template>
    <section v-if="page==='typography'" aria-labelledby="workspace-typography-title">
     <header class="settings-title"><p class="eyebrow"><span></span> {{ t('系统管理') }}</p><h1 id="workspace-typography-title">{{ t('字体与样式') }}</h1><p>{{ t('显示文字按各自的原字号缩放。输入框和编辑器使用指定字号。') }}</p></header>
     <WorkspaceTypography/>
    </section>
    <QuoteDesk v-if="quoteOpened" v-show="page==='quote'" :active="page==='quote'" @open-mail="openQuoteMail" @open-settings="page='settings'"/>
    <DailyDesk v-if="dailyOpened" v-show="page==='daily'" :active="page==='daily'"/>
    <JcLocalDesk v-if="jcOpened" v-show="page==='jc'" :key="storageRevision" :test-version="pref.testVersion"/>
    <MailCleanupDesk v-if="mailCleanupOpened" v-show="page==='mailCleanup'"/>
    <CreativeDesk v-if="desktop&&(page==='creative'||page==='imageStudio')" :key="page" :image="page==='imageStudio'" @settings="goCreativeSettings"/>
    <template v-if="desktop&&page==='storage'"><header class="settings-title"><h1>{{t('数据保存位置')}}</h1></header><DesktopDataSettings storage @storage-changed="storageRevision++"/></template>
    <template v-if="page==='settings'">
     <header class="settings-title"><p class="eyebrow"><span></span> {{ t('系统管理') }}</p><h1>{{ t('连接与设置') }}</h1><p>{{ t('管理本机的模型、浏览器连接与运行设置。') }}</p></header>
     <section class="settings-group" id="creative-model-heading"><button type="button" class="settings-disclosure" @click="toggleSettings('models')" :aria-expanded="openSettingsGroup==='models'"><span class="settings-caret" aria-hidden="true">›</span>{{t('模型连接')}}</button><div v-if="openSettingsGroup==='models'" class="settings-sublist"><CreativeModelSettings v-if="desktop" :test-version="pref.testVersion" @outreach-changed="Object.assign(pref,$event)"/></div></section>
     <DesktopDataSettings v-if="desktop"/>
     <section class="settings-group"><button type="button" class="settings-disclosure" @click="toggleSettings('browser')" :aria-expanded="openSettingsGroup==='browser'"><span class="settings-caret" aria-hidden="true">›</span>{{t('浏览器扩展')}}</button><section v-if="openSettingsGroup==='browser'" class="settings-card"><div class="set-head"><div class="set-icon chrome"><Chrome :size="21"/></div><div><h2>{{t('浏览器扩展')}}</h2><p>{{t('使用所选浏览器里的 JCtrans 和 WCA 登录。')}}</p></div><span class="pill" :class="bridgeOnline?'done':'missing'">{{t(bridgeLabel)}}</span></div>
       <label class="field">{{t('浏览器')}}<select v-model="browserChoice" @change="folder=''" ><option v-for="(browser,k) in browsers" :key="k" :value="k">{{browser.name}}</option></select></label>
       <ol class="instructions"><li>{{t('点击下方按钮准备本机扩展。')}}</li><li v-if="browserChoice==='firefox'">{{t('在 about:debugging 的「此 Firefox」中临时加载扩展，选中 manifest.json。重启 Firefox 后需重新加载。')}}</li><li v-else>{{t('打开扩展页、开启开发者模式，加载包含 manifest.json 的目录。已经安装时点重新加载。')}}</li><li>{{t('打开 CHIMON 扩展菜单，点「连接工作台」。')}}</li></ol>
       <div class="actions"><div><button class="btn primary" :disabled="!!busy" @click="install"><FolderOpen :size="16"/>{{t('准备浏览器扩展')}}</button><button class="btn subdued" @click="copy(browsers[browserChoice].url)">{{t('复制扩展页地址')}}</button></div></div>
       <div v-if="folder"><p class="path">{{folder}}</p><button class="btn subdued" @click="copy(folder)">{{t('复制扩展目录')}}</button></div>
     </section></section>
     <section class="settings-group"><button type="button" class="settings-disclosure" @click="toggleSettings('runtime')" :aria-expanded="openSettingsGroup==='runtime'"><span class="settings-caret" aria-hidden="true">›</span>{{t('熄屏后继续运行')}}</button><section v-if="openSettingsGroup==='runtime'" class="settings-card">
      <div class="set-head">
       <div class="set-icon"><MonitorOff :size="21"/></div>
       <div><h2>{{ t('熄屏后继续运行') }}</h2><p>{{ t('保持工作台打开。需要网页查询时，同时保持 Chrome 和扩展连接。') }}</p></div>
      </div>
      <label class="lookup-protection-toggle background-run-toggle">
       <input type="checkbox" role="switch" :checked="pref.backgroundRunEnabled" :disabled="!!busy||!desktop" @change="saveBackgroundRun"/> {{ t('有任务运行时防止电脑自动睡眠') }} </label>
      <p v-if="pref.backgroundRunEnabled" class="background-run-status" role="status">
       {{pref.keepAwakeStatus==='requested'?t('已向 Windows 请求保持唤醒。'):pref.keepAwakeStatus==='failed'?t('Windows 未接受防睡眠请求，工作台会自动重试。'):t('有队列运行时自动生效。')}}
      </p>
      <p class="background-run-status">{{ t('屏幕仍可按 Windows 设置熄灭。手动睡眠、休眠或关机会中断运行。') }}</p>
     </section></section>
    </template>
    <footer v-if="page==='work'">CHIMON INTERNATIONAL LOGISTICS <span>·</span> OUTREACH STUDIO</footer>
   </div>
  </main>
  <div v-if="lookupProtectionOpen" class="veil" @pointerdown="lookupBackdropDown" @pointerup="lookupBackdropUp" @pointercancel="lookupBackdropCancel" @click.self="clickLookupBackdrop">
   <form ref="lookupProtectionDialog" class="modal" role="dialog" aria-modal="true" aria-labelledby="lookup-protection-title" tabindex="-1" @submit.prevent="saveLookupProtection" @keydown.esc.stop="closeLookupProtection">
    <div class="modal-head"><div class="set-icon"><CircleAlert :size="22"/></div><h2 id="lookup-protection-title">{{ t('网页查询暂停保护') }}</h2><button type="button" class="icon-btn" :aria-label="t('关闭')" @click="closeLookupProtection"><X :size="19"/></button></div>
    <p>{{ t('同一站连续多家公司遇到网页查询错误时，可以自动暂停任务。JCtrans 和 WCA 分别计数。') }}</p>
    <label class="lookup-protection-toggle"><input v-model="lookupProtectionEnabled" type="checkbox" role="switch" :disabled="!!busy"/>{{ t('开启异常暂停') }}</label>
    <label v-if="lookupProtectionEnabled" class="field">{{ t('连续异常多少家后暂停') }}<input v-model.number="lookupProtectionThreshold" type="number" min="1" max="999" step="1" required :disabled="!!busy"/></label>
    <p>{{lookupProtectionEnabled?t('更改后从下一条查询结果重新计数。'):t('遇到这类错误时，有备用来源就再查一次；仍无法确认的公司标为待复核，队列继续处理。')}} {{ t('遇到登录、验证码或站点限制仍会暂停。') }}</p>
    <div v-if="error" class="inline-error" role="alert">{{error}}</div>
    <div class="modal-actions"><button type="button" class="btn subdued" @click="closeLookupProtection">{{ t('取消') }}</button><button type="submit" class="btn primary" :disabled="!!busy">{{ t('保存设置') }}</button></div>
   </form>
  </div>
  <div v-if="importOpen" class="veil" @click.self="importOpen=false">
   <section class="modal import-modal" role="dialog" aria-modal="true" :aria-label="t('导入工作簿')">
    <div class="modal-head"><div class="set-icon"><FileSpreadsheet :size="22"/></div><h2>{{ t('导入工作簿') }}</h2><button class="icon-btn" :title="t('关闭')" @click="importOpen=false"><X :size="19"/></button></div>
    <p>{{ t('选定要用于查询的 Excel 列。导出时写入开发信正文、标题和版本。') }}</p>
    <button class="file-choice main-file" @click="pick('book')"><FileSpreadsheet :size="21"/><b>{{infile?nameOnly(infile):t('选择 .xlsx 工作簿')}}</b><FolderOpen :size="18"/></button>
    <div v-if="sheets.length" class="form-grid">
     <label class="field">{{ t('工作表') }}<select v-model="sheet"><option v-for="s in sheets" :key="s">{{s}}</option></select></label>
     <label class="field">{{ t('列模板') }}<select v-model="preset" @change="choosePreset"><option value="africa">{{ t('非洲客户表（B 列公司，N 列来源）') }}</option><option value="custom">{{ t('自定义列') }}</option></select></label>
    </div>
    <div v-if="sheets.length&&preset==='custom'" class="form-grid">
     <label v-for="[field,label,required] in ([['company','公司名称',true],['source','搜索来源',true],['member','会员号',false],['website','公司网站',false]] as const)" :key="field" class="field">{{t(label)}}
      <select v-model="mapping[field]"><option :value="required?0:null">{{required?t('选择列'):t('不使用')}}</option><option v-for="col in sheetPreview?.columns||availableColumns" :value="col.number" :key="col.number">{{col.label}}{{ t('（第') }} {{col.number}} {{ t('列）') }} {{col.title}}</option></select>
     </label>
     <label class="field">{{ t('表头所在行（选填）') }}<input :value="mapping.headerRow??''" type="number" min="1" max="1048576" :placeholder="t('留空自动识别')" @input="mapping.headerRow=($event.target as HTMLInputElement).valueAsNumber||null"></label>
    </div>
    <p v-if="loadingPreview" role="status">{{ t('正在读取工作表预览…') }}</p>
    <p v-else-if="previewError||sheetPreview?.warning" class="inline-error" role="status">{{previewError||sheetPreview?.warning}}</p>
    <div v-else-if="sheetPreview" class="import-preview"><b>{{ t('数据预览 · 表头在第') }} {{sheetPreview.headerRow}} {{ t('行') }}</b>
     <p v-if="sheetPreview.draftRows">{{ t('检测到') }} {{count(sheetPreview.draftRows)}} {{ t('行已有完整稿件') }}<template v-if="sheetPreview.draftRounds.length">{{ t('，已标注') }} {{sheetPreview.draftRounds.map(n => 'V'+n).join('、')}}</template>。</p>
     <label v-if="sheetPreview.unversionedDraftRows" class="field">{{ t('未标注版本的稿件归入哪一轮') }} <input v-model="importRound" inputmode="numeric" maxlength="6" :placeholder="t('留空使用 V')+defaultImportRound">
     </label>
     <div class="table-scroll"><table><thead><tr><th>{{ t('行号') }}</th><th>{{ t('公司名称') }}</th><th>{{ t('搜索来源') }}</th><th v-if="mapping.member">{{ t('会员号') }}</th><th v-if="mapping.website">{{ t('公司网站') }}</th></tr></thead><tbody><tr v-for="row in sheetPreview.rows" :key="row.number"><td>{{row.number}}</td><td>{{row.company}}</td><td>{{row.source||'—'}}</td><td v-if="mapping.member">{{row.member||'—'}}</td><td v-if="mapping.website">{{row.website||'—'}}</td></tr></tbody></table></div>
    </div>
    <div class="reference"><button class="file-choice" @click="pick('template')"><BookOpen :size="17"/><span>{{template?nameOnly(template):t('邮件模板 · 使用内置版本')}}</span><ChevronRight :size="15"/></button><button class="file-choice" @click="pick('routes')"><Layers3 :size="17"/><span>{{routes?nameOnly(routes):t('自营航线 · 使用内置版本')}}</span><ChevronRight :size="15"/></button></div>
    <div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions"><button class="btn subdued" @click="importOpen=false">{{ t('取消') }}</button><button class="btn primary" :disabled="!canImport||!!busy" @click="create">{{busy==='import'?t('正在读取…'):t('导入并查看')}} <ArrowRight :size="15"/></button></div>
   </section>
  </div>
  <div v-if="confirmScope&&current?.id===confirmScope.id" class="veil" @click.self="!busy&&(confirmScope=null)" @keydown.esc="!busy&&(confirmScope=null)">
   <section class="modal" role="dialog" aria-modal="true" aria-labelledby="confirm-scope-title">
    <div class="modal-head"><div class="set-icon"><RotateCcw :size="20"/></div><h2 id="confirm-scope-title">{{ t('切换处理范围') }}</h2></div>
    <p>{{ t('当前批次还有') }} {{count(remainingCompanies + current.runDeferred)}} {{ t('家待处理。本次启动将替换剩余队列，已保存的稿件和历史轮次会保留。') }}</p>
    <p>{{confirmScope.startRow ? `从 Excel 第 ${confirmScope.startRow} 行开始` : t('从整表开始')}} · {{sourceLabels[confirmScope.source]}} · {{confirmScope.limit ? `试跑 ${confirmScope.limit} 家` : confirmScope.regenerateExisting ? t('重新生成已有稿件') : t('跳过已有稿件')}}</p>
    <div v-if="error" class="inline-error" role="alert">{{error}}</div>
    <div class="modal-actions"><button class="btn subdued" :disabled="!!busy" @click="confirmScope=null">{{ t('取消') }}</button><button class="btn primary" :disabled="!!busy||!!current.working" @click="startScope(confirmScope,true)">{{ t('确认切换并开始') }}</button></div>
   </section>
  </div>
  <div v-if="confirmBatch&&current&&currentRound" class="veil" @click.self="confirmBatch=null"><section class="modal" role="dialog" aria-modal="true" :aria-label="t('确认生成范围')">
   <div class="modal-head"><div class="set-icon"><RotateCcw :size="20"/></div><h2>{{confirmBatch==='next'?t('开始下一轮 · V')+(currentRound.number+1):confirmBatch==='failed'?t('重跑本轮失败 · V')+currentRound.number:t('重做整轮 · V')+currentRound.number}}</h2></div>
   <p v-if="confirmBatch==='next'">{{ t('为全部') }} {{count(current.total)}} {{ t('家公司生成新一轮。较早轮次的稿件会保留。') }}</p><p v-else-if="confirmBatch==='failed'">{{ t('只重跑本轮') }} {{count(currentRound.failed)}} {{ t('家失败公司。已成功及尚未处理的公司不会加入这次队列。') }}</p><p v-else>{{ t('重做本轮全部') }} {{count(current.total)}} {{ t('家公司。新稿通过后才替换该公司的本轮稿。') }}</p>
   <p v-if="hasRemainingQueue" class="notice">{{ t('还有未完成的队列。确认后将开启所选范围，可以先取消并处理上次剩余队列。') }}</p>
   <template v-if="confirmBatch==='next'"><p>{{ t('采用') }} {{roundOverview?.templateName}} {{ t('和已保存的写信规则。') }}</p><div class="round-buttons"><button class="btn subdued" :disabled="!!busy" @click="openSetup('template')">{{ t('查看或更换模板') }}</button><button class="btn subdued" :disabled="!!busy" @click="openSetup('rules')">{{ t('查看或编辑规则') }}</button></div><label class="field">{{ t('轮次名称（选填）') }}<input v-model="batchTitle" maxlength="60" :placeholder="t('例如：圣诞跟进')"></label><label class="field">{{ t('本轮补充要求（选填）') }}<textarea v-model="requirement" maxlength="2000" rows="3" :placeholder="t('例如：简短送上节日问候，重点介绍节后空运询价')"/></label></template>
   <p v-else>{{ t('沿用本轮原有模板、写信规则和补充要求。') }}</p><div v-if="error" class="inline-error">{{error}}</div>
   <div class="modal-actions"><button class="btn subdued" @click="confirmBatch=null">{{ t('取消') }}</button><button class="btn primary" :disabled="!!busy" @click="regenerateBatch">{{ t('确认开始') }}</button></div>
  </section></div>
  <div v-if="setupModal&&setup" class="veil" @click.self="setupModal=null"><section class="modal writing-modal" role="dialog" aria-modal="true" :aria-label="t('模板与写信规则')">
    <div class="modal-head"><h2>{{setupModal==='template'?t('基础模板'):setupModal==='rules'?t('自定义写信规则'):t('本轮使用的模板与规则')}}</h2><button class="icon-btn" :aria-label="t('关闭')" @click="setupModal=null"><X :size="18"/></button></div>
    <p v-if="setupModal!=='snapshot'">{{currentRound?.locked?t('保存后用于下一轮；当前轮沿用开跑时的设置。'):t('保存后用于本轮。')}}</p>
    <template v-if="setupModal!=='rules'"><p><b>{{chosenTemplate?.data.name??setup.template.name}}</b></p><pre class="template-text">{{chosenTemplate?.data.text??setup.template.text}}</pre></template>
    <template v-if="setupModal==='snapshot'"><p v-if="setup.requirement">{{ t('本轮补充要求：') }}{{setup.requirement}}</p></template>
    <WritingRulesEditor v-if="setupModal!=='template'&&ruleEdit" v-model="ruleEdit" :disabled="setupModal==='snapshot'||!!busy"/>
    <div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions" v-if="setupModal==='template'"><button class="btn subdued" :disabled="!!busy" @click="pickTemplate(true)">{{ t('使用内置模板') }}</button><button type="button" class="btn subdued" :disabled="!!busy" @click="openHtmlMail()">{{ t('HTML 邮件模板') }}</button><button class="btn subdued" :disabled="!!busy" @click="pickTemplate()">{{ t('选择 Word 模板') }}</button><button class="btn primary" :disabled="!!busy||!chosenTemplate" @click="storeTemplate">{{ t('保存模板') }}</button></div>
    <div class="modal-actions" v-else-if="setupModal==='rules'"><button class="btn subdued" :disabled="!!busy" @click="resetRules">{{ t('恢复默认规则') }}</button><button class="btn primary" :disabled="!!busy" @click="storeRules">{{ t('保存规则') }}</button></div>
  </section></div>
  <HtmlMailDesk v-if="htmlMail" :initial="htmlMail.initial" @close="htmlMail=null"/>
  <div v-if="management" class="veil" @click.self="management=false"><section class="modal writing-modal" role="dialog" aria-modal="true" :aria-label="t('历史管理')">
    <div class="modal-head"><h2>{{ t('轮次历史') }}</h2><button class="icon-btn" :aria-label="t('关闭')" @click="management=false"><X :size="18"/></button></div><p>{{ t('查看、导出或删除本任务的历史。当前生成轮保留。') }}</p>
    <div v-for="r in roundOverview?.rounds" :key="r.number" class="history-row"><div><b>{{roundLabel(r)}}</b><small>{{count(r.generated)}} {{ t('家有稿 ·') }} {{count(r.failed)}} {{ t('家失败') }}{{r.number===currentRound?.number?t(' · 当前轮'):''}}</small></div><div class="round-buttons"><button class="btn subdued" @click="viewRound(r.number===currentRound?.number?null:r.number);management=false">{{ t('查看稿件') }}</button><button class="btn subdued" :disabled="!!busy" @click="management=false;openSetup('snapshot',r.number)">{{ t('查看设置') }}</button><button v-if="r.number!==currentRound?.number" class="btn pink-outline" :disabled="!!busy" @click="deleteTarget={round:r.number,company:null,text:'删除 '+roundLabel(r)+'（'+count(r.generated)+' 家有稿，'+count(r.attempted)+' 条公司记录）？'}">{{ t('删除整轮') }}</button></div></div>
    <div class="modal-actions"><button class="btn pink-outline" :disabled="!!busy||(roundOverview?.rounds.length??0)<2" @click="deleteTarget={round:null,company:null,text:'清空本任务全部历史轮（'+count((roundOverview?.rounds.length??1)-1)+' 轮）？'}">{{ t('清空本任务历史') }}</button></div>
  </section></div>
  <div v-if="exportModal" class="veil" @click.self="!busy&&(exportModal=false)">
    <section class="modal" role="dialog" aria-modal="true" aria-labelledby="outreach-export-title">
      <div class="modal-head"><h2 id="outreach-export-title">{{ t('导出 Excel') }}</h2></div>
      <label class="field">{{ t('导出轮次') }}
        <select v-model="exportSelection" :disabled="!!busy">
          <option :value="null">{{ t('每家公司的最新可用稿（可能来自不同轮）') }}</option>
          <option v-for="r in roundOverview?.rounds" :key="r.number" :value="r.number">{{roundLabel(r)}}</option>
        </select>
      </label>
      <label class="field">{{ t('导出范围') }}
        <select v-model="exportMode" :disabled="!!busy">
          <option value="all">{{ t('导出全部项') }}</option>
          <option value="success">{{ t('导出成功项') }}</option>
          <option value="failure">{{ t('导出失败项（所有未生成项）') }}</option>
        </select>
      </label>
      <p v-if="exportMode==='success'">{{ t('只保留正文和标题均已生成的客户行。') }}</p>
      <p v-else-if="exportMode==='failure'">{{ t('只保留所选范围内没有可用稿件的客户原始资料，包括生成失败、尚未处理或已跳过的客户。') }}</p>
      <p v-else-if="exportSelection!==null">{{ t('只写入 V') }}{{exportSelection}} {{ t('的稿件。本轮没稿的公司留空。') }}</p>
      <div v-if="error" class="inline-error">{{t(error)}}</div>
      <div class="modal-actions"><button class="btn subdued" :disabled="!!busy" @click="exportModal=false">{{ t('取消') }}</button><button class="btn primary" :disabled="!!busy" @click="download">{{ t('选择保存位置') }}</button></div>
    </section>
  </div>
  <div v-if="preview" class="veil drawer-veil" @click.self="preview=null;manual=null"><aside class="drawer" role="dialog" aria-modal="true" :aria-label="t('公司与开发信详情')"><div class="modal-head"><button class="icon-btn" :title="t('返回')" @click="preview=null;manual=null"><ArrowLeft :size="19"/></button><div><p class="eyebrow muted">{{ t('公司资料') }}</p><h2>{{preview.name}}</h2></div><button class="icon-btn" :title="t('关闭')" @click="preview=null;manual=null"><X :size="19"/></button></div><p class="drawer-meta"><span class="pill" :class="preview.skipped?'skipped':preview.status">{{preview.skipped?t('已跳过'):t(stateLabels[preview.status])}}</span><span>{{ t('第') }} {{preview.firstRow}} {{ t('行 ·') }} {{preview.rowCount}} {{ t('条记录') }}</span></p><div class="company-history"><label class="field">{{ t('查看这家公司的稿件') }}<select v-model="companyRound"><option v-for="r in roundOverview?.rounds" :key="r.number" :value="r.number">{{roundLabel(r)}}</option></select></label><p v-if="olderDraft&&pickedVersion?.status==='failed'" class="notice">{{ t('这一轮上次失败。') }}{{pickedVersion.note}}</p><p v-if="olderDraft&&!pickedVersion" class="notice">{{ t('这一轮没有保存这家公司的稿件。') }}</p><div v-if="olderDraft&&pickedVersion" class="round-buttons"><button class="text-btn" :disabled="!!busy" @click="deleteTarget={round:companyRound,company:preview.id,text:'删除 '+preview.name+' 在 '+versionName(companyRound!)+' 的稿件？'}">{{ t('删除这一版') }}</button><button class="text-btn" :disabled="!!busy" @click="deleteTarget={round:null,company:preview.id,text:'清空 '+preview.name+' 的全部历史稿（'+versions.filter(v=>v.number!==currentRound?.number).length+' 版）？'}">{{ t('清空这家公司的历史稿') }}</button></div></div><p v-if="!historical&&!olderDraft&&preview.note" class="notice">{{preview.note}}</p><template v-if="manual"><div class="manual"><label class="field">{{ t('来源') }}<select v-model="manual.source"><option v-for="s in preview.sources.split(',')" :key="s">{{s}}</option></select></label><label class="field">{{ t('公司详情网址') }}<input v-model="manual.url" placeholder="https://…"></label><label class="field">{{ t('所在地') }}<input v-model="manual.country" :placeholder="t('国家或地区')"></label><label class="field">{{ t('公司简介') }}<textarea v-model="manual.description" rows="5"/></label><label class="field">{{ t('服务范围') }}<textarea v-model="manual.services" rows="3"/></label><div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions"><button class="btn subdued" @click="manual=null">{{ t('取消') }}</button><button class="btn primary" :disabled="!!busy||!manual.url" @click="submitManual(preview)">{{ t('保存公司资料') }}</button></div></div></template><template v-else><section v-if="preview.profile" class="letter"><h3>{{preview.profile.source}} · {{preview.profile.country||t('公司详情')}}</h3><p v-if="preview.profile.notice" class="notice">{{preview.profile.notice}}</p><p>{{preview.profile.description}}</p><p>{{preview.profile.services}}</p><button class="text-btn" @click="copy(preview.profile!.url)">{{ t('复制详情网址') }}</button></section><section v-if="displayedMail?.body&&displayedMail?.subject" class="letter"><span class="eyebrow muted">{{ t('开发信标题') }}</span><h3>{{displayedMail.subject}}</h3><span class="eyebrow muted">{{ t('开发信正文') }}</span><p class="letter-body">{{displayedMail.body}}</p><div class="actions"><div><button class="btn subdued" @click="copy(displayedMail.subject)">{{ t('复制标题') }}</button><button class="btn subdued" @click="copy(displayedMail.body)">{{ t('复制正文') }}</button><button type="button" class="btn subdued" @click="openHtmlMail(true)">{{ t('HTML 邮件模板') }}</button><button v-if="!historical&&!olderDraft&&!preview.skipped" class="btn gold-outline" :disabled="!!busy||preview.queued" @click="enqueueCompanies([preview.id])"><RotateCcw :size="15"/>{{preview.queued?t('已排队重新生成'):running||hasRemainingQueue?t('加入重生成队列'):t('重新生成这家公司')}}</button></div></div></section><div v-else-if="!historical&&!olderDraft&&!preview.skipped" class="actions"><div><button v-if="['review','missing'].includes(preview.status)" class="btn subdued" :disabled="!!busy||running" @click="retry(preview)">{{ t('重新排队') }}</button><button v-if="['review','missing','pending','ready'].includes(preview.status)" class="btn primary" :disabled="running" @click="beginManual(preview)">{{ t('补录公司资料') }}</button><button class="btn gold-outline" :disabled="!!busy||preview.queued" @click="enqueueCompanies([preview.id])"><RotateCcw :size="15"/>{{preview.queued?t('已排队重新生成'):running||hasRemainingQueue?t('加入重生成队列'):t('重新生成这家公司')}}</button></div></div></template></aside></div>
  <div v-if="deleteTarget" class="veil delete-veil"><section class="modal" role="alertdialog" aria-modal="true" :aria-label="t('确认删除历史')"><div class="modal-head"><h2>{{ t('删除历史') }}</h2></div><p>{{t(deleteTarget.text)}}</p><p>{{ t('删除后无法恢复；当前轮、原始 Excel、公司资料和写信设置保留。') }}</p><div v-if="error" class="inline-error">{{error}}</div><div class="modal-actions"><button class="btn subdued" @click="deleteTarget=null">{{ t('取消') }}</button><button class="btn pink-outline" :disabled="!!busy" @click="removeHistory">{{ t('确认删除') }}</button></div></section></div>
 </div>
</template>
