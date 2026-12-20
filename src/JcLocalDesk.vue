<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { Archive, ArrowDownToLine, ExternalLink, FileSpreadsheet, FolderOpen, List, Plus, ScanLine, Settings2 } from 'lucide-vue-next';
import { useLocale } from './i18n';

type Profile={id:string;name:string};
type Country={id:string;name:string;companies:number;pending:number;reported:number|null};
type Launcher='menu'|'test'|'all';
type Overview={active:string|null;profiles:Profile[];countries:Country[];archiveRoot:string;profilePath:string|null;project:{path:string;launchers:Launcher[]}|null};
type Checkpoint={id:string;country:string;generation:string;account:string;update:boolean;companies:number;pending:number};
type CompanyPage={country:string;page:number;pages:number;total:number;rows:{id:string;name:string;pending:boolean}[]};
type ExportPreview={country:string;page:number;pages:number;total:number;companyCount:number;pendingCount:number;headers:string[];rows:string[][];revision:string};
type Exported={path:string;companies:number;pending:number};
type Doctor={version:string;python:string;dataRoot:string};

const {t}=useLocale();
const props=defineProps<{testVersion:boolean}>();
const overview=ref<Overview>({active:null,profiles:[],countries:[],archiveRoot:'',profilePath:null,project:null});
const name=ref(''),country=ref(''),importPath=ref(''),source=ref(''),candidateIds=ref<string[]>([]),confirmed=ref(false);
const checkpoints=ref<Checkpoint[]|null>(null),exported=ref<Exported|null>(null),environment=ref<Doctor|null>(null);
const companyPage=ref<CompanyPage|null>(null),detailCountry=ref(''),pendingOnly=ref(false);
const exportPreview=ref<ExportPreview|null>(null);
const error=ref(''),notice=ref(''),busy=ref(false);
const active=computed(()=>overview.value.profiles.find(p=>p.id===overview.value.active));
const project=computed(()=>overview.value.project);
const send=<T>(kind:string,args:Record<string,unknown>={})=>invoke<T>('jc_local',{request:{kind,...args}});

async function run(action:()=>Promise<void>){
  if(busy.value)return;
  busy.value=true;error.value='';notice.value='';
  try{await action();}catch(e){error.value=String(e);}finally{busy.value=false;}
}
const refresh=()=>run(async()=>{overview.value=await send<Overview>('overview');});
function switchTo(id:string){void run(async()=>{overview.value=await send<Overview>('select',{profile:id});resetSelection();});}
function create(){void run(async()=>{overview.value=await send<Overview>('create',{name:name.value.trim()});name.value='';resetSelection();});}
function clearCompanies(){companyPage.value=null;exportPreview.value=null;detailCountry.value='';pendingOnly.value=false;}
function resetSelection(){checkpoints.value=null;candidateIds.value=[];confirmed.value=false;country.value='';importPath.value='';exported.value=null;clearCompanies();}
function chooseProject(){void run(async()=>{
  const picked=await open({title:t('选择原版 JC 项目'),directory:true,defaultPath:project.value?.path});
  if(typeof picked==='string')overview.value=await send<Overview>('setProject',{source:picked});
});}
function revealLauncher(launcher:Launcher){void run(async()=>{await send('projectLauncher',{launcher});});}
async function scanSource(path:string){
  source.value=path;candidateIds.value=[];confirmed.value=false;checkpoints.value=null;
  checkpoints.value=await send<Checkpoint[]>('scan',{source:path});
}
function chooseSource(){void run(async()=>{
  const picked=await open({title:t('选择断点来源目录'),directory:true,defaultPath:source.value||project.value?.path});
  if(typeof picked==='string')await scanSource(picked);
});}
function useProjectSource(){void run(async()=>{if(project.value)await scanSource(project.value.path);});}
function rescan(){void run(()=>scanSource(source.value));}
function claim(){void run(async()=>{
  if(!overview.value.active||!confirmed.value||!candidateIds.value.length)return;
  overview.value=await send<Overview>('claim',{profile:overview.value.active,source:source.value,ids:candidateIds.value,sameAccount:confirmed.value});
  const claimed=new Set(candidateIds.value);checkpoints.value=checkpoints.value?.filter(c=>!claimed.has(c.id))??null;
  candidateIds.value=[];confirmed.value=false;notice.value='已保存所选断点的资料。';
  await refreshCompanies();
});}
function chooseCsv(){void run(async()=>{const picked=await open({title:t('选择授权 CSV'),filters:[{name:'CSV',extensions:['csv']}]});if(typeof picked==='string')importPath.value=picked;});}
function importCsv(){void run(async()=>{
  if(!overview.value.active||!importPath.value||!country.value.trim())return;
  const result=await send<{overview:Overview;companies:number;known:number}>('importCsv',{profile:overview.value.active,path:importPath.value,country:country.value.trim()});
  overview.value=result.overview;importPath.value='';notice.value=t('已导入 {known} 家公司，其中 {valid} 家通过本地校验。',{known:result.known,valid:result.companies});
  await refreshCompanies();
});}
async function getCompanies(id:string,onlyPending:boolean,page:number){
  const profile=overview.value.active;
  if(!profile||!id)return;
  const result=await send<CompanyPage>('companyList',{profile,country:id,pendingOnly:onlyPending,page});
  companyPage.value=result;exportPreview.value=null;detailCountry.value=id;pendingOnly.value=onlyPending;
}
async function getPreview(id:string,page=1){
  const profile=overview.value.active;
  if(!profile||!id)return;
  const result=await send<ExportPreview>('previewExport',{profile,country:id,page});
  exportPreview.value=result;companyPage.value=null;detailCountry.value=id;
}
async function refreshCompanies(){
  if(!detailCountry.value)return;
  try{
    if(exportPreview.value)await getPreview(detailCountry.value,exportPreview.value.page);
    else await getCompanies(detailCountry.value,pendingOnly.value,companyPage.value?.page??1);
  }
  catch(e){clearCompanies();throw e;}
}
function showCompanies(id:string,onlyPending=false,page=1){void run(()=>getCompanies(id,onlyPending,page));}
function showPreview(id:string,page=1){void run(()=>getPreview(id,page));}
function openDirectory(){void run(async()=>{await send('openDirectory');});}
function saveWorkbook(){void run(async()=>{
  const profile=overview.value.active, preview=exportPreview.value, id=detailCountry.value;
  if(!profile||!preview||!id)return;
  const preferred=preview.country.replace(/[^\p{L}\p{N}_-]+/gu,'_').slice(0,60)||'JCtrans';
  const defaultPath=preferred+(props.testVersion?'_JC_测试版.xlsx':'_JC.xlsx');
  const path=await save({title:t('选择保存位置'),defaultPath,filters:[{name:'Excel',extensions:['xlsx']}]});
  if(typeof path!=='string')return;
  exported.value=await send<Exported>('export',{profile,country:id,revision:preview.revision,path:/\.xlsx$/i.test(path)?path:path+'.xlsx'});
  notice.value='Excel 已导出。';
});}
function reveal(){void run(async()=>{if(exported.value)await send('reveal',{path:exported.value.path});});}
function doctor(){void run(async()=>{environment.value=await send<Doctor>('doctor');});}
onMounted(refresh);
</script>

<template>
  <section class="jc-local" aria-labelledby="jc-local-title" :aria-busy="busy">
    <header class="settings-title">
      <p class="eyebrow"><span></span> CHIMON / JCTRANS</p>
      <h1 id="jc-local-title">{{ t('JC客户爬取') }}</h1>
      <p>{{ t('用原版 JC 脚本开始或续跑采集；在工作台整理已保存的客户资料，并按国家导出 Excel。') }}</p>
    </header>
    <div v-if="error" class="quote-error" role="alert">{{ t(error) }}</div>
    <div v-if="notice" class="quote-toast" role="status">{{ t(notice) }}</div>
    <section class="quote-panel" aria-labelledby="jc-collect-title">
      <h2 id="jc-collect-title"><ExternalLink :size="17"/>{{ t('开始采集或继续原任务') }}</h2>
      <p class="quote-muted">{{ t('没有旧断点也可以开始。选择原版 JC 项目，再打开启动文件所在位置。') }}</p>
      <div class="jc-actions">
        <button type="button" class="btn subdued" :disabled="busy" @click="chooseProject"><FolderOpen :size="15"/>{{ t(project?'更换原版 JC 项目':'选择原版 JC 项目') }}</button>
        <button v-if="project?.launchers.includes('menu')" type="button" class="btn primary" :disabled="busy" @click="revealLauncher('menu')">{{ t('定位「开始使用.cmd」') }}</button>
        <template v-else>
          <button v-if="project?.launchers.includes('test')" type="button" class="btn primary" :disabled="busy" @click="revealLauncher('test')">{{ t('定位「测试两家公司.cmd」') }}</button>
          <button v-if="project?.launchers.includes('all')" type="button" class="btn subdued" :disabled="busy" @click="revealLauncher('all')">{{ t('定位「采集全部公司.cmd」') }}</button>
        </template>
        <button type="button" class="btn subdued" :disabled="busy" @click="openDirectory"><ExternalLink :size="15"/>{{ t('在浏览器打开 JC 名录') }}</button>
      </div>
      <template v-if="project">
        <div class="jc-location"><strong>{{ t('原版采集项目') }}</strong><code dir="ltr">{{ project.path }}</code></div>
        <p v-if="!project.launchers.length" class="quote-muted">{{ t('找不到原版采集启动文件，请重新选择原版 JC 项目。') }}</p>
        <template v-else-if="project.launchers.includes('menu')">
          <p class="quote-muted">{{ t('双击「开始使用.cmd」。首次用菜单 1 测试，有旧断点可继续；全新账号取名，若原菜单列出其他账号的旧断点，选 0 创建空进度。') }}</p>
          <p class="quote-muted">{{ t('续跑选原账号名和原国家。采集断点留在原项目，原脚本生成的 Excel 在该项目的 outputs。') }}</p>
        </template>
        <p v-else class="quote-muted">{{ t('这个项目使用独立启动文件。双击测试文件开始；正式采集时双击“采集全部公司.cmd”。断点留在原项目，Excel 在该项目的 outputs。') }}</p>
      </template>
    </section>
    <section class="quote-panel" aria-labelledby="jc-profile-title">
      <h2 id="jc-profile-title"><Archive :size="17"/>{{ t('客户资料夹') }}</h2>
      <div class="jc-grid jc-profile-controls">
        <label class="field">{{ t('选择客户资料夹') }}<select :aria-label="t('选择客户资料夹')" :value="overview.active??''" :disabled="busy||!overview.profiles.length" @change="switchTo(($event.target as HTMLSelectElement).value)"><option value="" disabled>{{ t('请选择资料夹') }}</option><option v-for="p in overview.profiles" :key="p.id" :value="p.id">{{ p.name }}</option></select></label>
        <form class="jc-form" @submit.prevent="create"><label class="field">{{ t('资料夹名称') }}<input v-model="name" maxlength="48" aria-describedby="jc-profile-hint" :placeholder="t('例如：海外代理跟进')"></label><button class="btn primary" :disabled="busy||!name.trim()"><Plus :size="15"/>{{ t('新建资料夹') }}</button></form>
      </div>
      <p id="jc-profile-hint" class="quote-muted">{{ t('每个资料夹各自保存导入的客户和认领的旧断点。切换资料夹只切换当前版本里查看和导出的数据，不会切换 JC 账号。') }}</p>
      <div v-if="overview.archiveRoot" class="jc-location"><strong>{{ t('当前版本的客户资料保存位置') }}</strong><code dir="ltr">{{ overview.profilePath??overview.archiveRoot }}</code></div>
      <p class="quote-muted">{{ t('导入 CSV 或保存断点时，资料写入上方地址。断点来源目录只读取；工作台导出的 Excel 保存到你选的位置。') }}</p>
    </section>
    <template v-if="active">
      <div class="jc-grid">
        <section class="quote-panel" aria-labelledby="jc-import-title">
          <h2 id="jc-import-title"><FileSpreadsheet :size="17"/>{{ t('导入新客户资料') }}</h2>
          <form @submit.prevent="importCsv">
            <label class="field">{{ t('所属国家') }}<input v-model="country" maxlength="120" list="jc-country-names" :placeholder="t('例如：马来西亚')"><datalist id="jc-country-names"><option v-for="item in overview.countries" :key="item.id" :value="item.name"/></datalist></label>
            <div class="jc-actions"><button type="button" class="btn subdued" :disabled="busy" @click="chooseCsv"><FolderOpen :size="15"/>{{ t('选择授权 CSV') }}</button><button class="btn primary" :disabled="busy||!country.trim()||!importPath">{{ t('导入到当前资料夹') }}</button></div>
            <p v-if="importPath" class="path" dir="ltr">{{ importPath }}</p>
          </form>
          <details class="jc-format"><summary>{{ t('查看 CSV 表头') }}</summary><code dir="ltr">compUid,公司名,member ID,姓名,职位,邮箱,电话,wechat,whatsapp</code></details>
        </section>
        <section class="quote-panel" aria-labelledby="jc-claim-title">
          <h2 id="jc-claim-title"><ScanLine :size="17"/>{{ t('导入或更新采集断点') }}</h2>
          <p class="quote-muted">{{ t('保存已有结果到当前资料夹。原脚本续跑后，可重新扫描并更新已导入的断点。') }}</p>
          <div class="jc-actions"><button v-if="project" class="btn subdued" :disabled="busy" @click="useProjectSource"><ScanLine :size="15"/>{{ t('扫描当前采集项目') }}</button><button class="btn subdued" :disabled="busy" @click="chooseSource"><FolderOpen :size="15"/>{{ t('选择断点来源目录') }}</button><button v-if="source" class="text-btn" :disabled="busy" @click="rescan">{{ t('重新扫描') }}</button></div>
          <div v-if="source" class="jc-location"><strong>{{ t('本次断点来源') }}</strong><code dir="ltr">{{ source }}</code></div>
          <p v-if="checkpoints?.length===0" class="quote-muted">{{ t('没有可导入或更新的断点。第一次采集可直接从上方开始；已有 CSV 也可以先导入。') }}</p>
          <template v-if="checkpoints?.length">
            <ul class="jc-checkpoints"><li v-for="item in checkpoints" :key="item.id"><label><input v-model="candidateIds" type="checkbox" :value="item.id" :disabled="busy"><span>{{ item.country }} · {{ t(item.generation) }}<template v-if="item.account"> · <bdi>{{ item.account }}</bdi></template><template v-if="item.update"> · {{ t('可更新') }}</template></span><small>{{ t('可复用 {count} 家',{count:item.companies}) }} · {{ t('待补 {count} 家',{count:item.pending}) }}</small></label></li></ul>
            <label class="quote-check"><input v-model="confirmed" type="checkbox" :disabled="busy">{{ t('确认把所选断点的已有结果保存到当前资料夹') }}</label>
            <button class="btn primary" :disabled="busy||!confirmed||!candidateIds.length" @click="claim">{{ t('保存选中断点') }}</button>
          </template>
        </section>
      </div>
      <section class="quote-panel" aria-labelledby="jc-progress-title">
        <h2 id="jc-progress-title">{{ t('按国家查看与导出') }}</h2>
        <p v-if="!overview.countries.length" class="quote-muted">{{ t('当前资料夹暂无资料。') }}</p>
        <div v-else class="table-scroll">
          <table>
            <thead><tr><th>{{ t('国家或地区') }}</th><th>{{ t('可复用公司') }}</th><th>{{ t('已知待补') }}</th><th>{{ t('旧名单总数') }}</th><th>{{ t('操作') }}</th></tr></thead>
            <tbody><tr v-for="item in overview.countries" :key="item.id">
              <td>{{ item.name }}</td><td>{{ item.companies }}</td><td>{{ item.pending }}</td><td>{{ item.reported??'—' }}</td>
              <td><div class="jc-actions">
                <button type="button" class="jc-list-btn btn subdued" :aria-pressed="detailCountry===item.id&&!!companyPage" :aria-label="t('查看 {country} 的公司名单',{country:item.name})" :disabled="busy" @click="showCompanies(item.id)"><List :size="14"/>{{ t('查看名单') }}</button>
                <button type="button" class="jc-list-btn btn subdued" :aria-pressed="detailCountry===item.id&&!!exportPreview" :disabled="busy" @click="showPreview(item.id)"><FileSpreadsheet :size="14"/>{{ t('预览 Excel') }}</button>
              </div></td>
            </tr></tbody>
          </table>
        </div>
        <section v-if="companyPage" class="jc-detail" aria-labelledby="jc-detail-title">
          <div class="jc-detail-head">
            <h3 id="jc-detail-title">{{ t('{country} · 本地公司名单',{country:companyPage.country}) }}</h3>
            <button type="button" class="btn subdued jc-list-btn" :aria-pressed="pendingOnly" :disabled="busy" @click="showCompanies(detailCountry,!pendingOnly)">{{ t('只看待补') }}</button>
          </div>
          <p class="quote-muted">{{ t('这里显示当前资料夹已知的公司，不代表网站的全部结果。') }}</p>
          <div v-if="companyPage.rows.length" class="table-scroll">
            <table>
              <thead><tr><th>{{ t('公司名') }}</th><th>{{ t('公司编号') }}</th><th>{{ t('状态') }}</th></tr></thead>
              <tbody><tr v-for="row in companyPage.rows" :key="row.id">
                <td class="jc-company-name"><bdi>{{ row.name||'—' }}</bdi></td><td><code dir="ltr">{{ row.id }}</code></td>
                <td><span class="pill" :class="row.pending?'missing':'ready'">{{ t(row.pending?'待补':'可复用') }}</span></td>
              </tr></tbody>
            </table>
          </div>
          <p v-else class="quote-muted">{{ t('没有符合当前筛选的公司。') }}</p>
          <div v-if="companyPage.pages>1" class="jc-actions jc-paging">
            <button class="btn subdued" type="button" :disabled="busy||companyPage.page<=1" @click="showCompanies(detailCountry,pendingOnly,companyPage.page-1)">{{ t('上一页') }}</button>
            <span role="status">{{ companyPage.page }} / {{ companyPage.pages }}</span>
            <button class="btn subdued" type="button" :disabled="busy||companyPage.page>=companyPage.pages" @click="showCompanies(detailCountry,pendingOnly,companyPage.page+1)">{{ t('下一页') }}</button>
          </div>
        </section>
        <section v-if="exportPreview" class="jc-detail" aria-labelledby="jc-export-title">
          <div class="jc-detail-head">
            <h3 id="jc-export-title">{{ exportPreview.country }} · {{ t('预览 Excel') }}</h3>
            <button type="button" class="btn primary" :disabled="busy" @click="saveWorkbook"><ArrowDownToLine :size="14"/>{{ t('导出 Excel') }}</button>
          </div>
          <p class="quote-muted"><bdi>{{ active.name }}</bdi> · {{ t('可复用公司') }} {{ exportPreview.companyCount }} · {{ t('联系人行数') }} {{ exportPreview.total }} · {{ t('已知待补') }} {{ exportPreview.pendingCount }}</p>
          <p class="quote-muted">{{ t('预览不会生成文件。点击导出后，自选 Excel 名称和保存位置。') }}</p>
          <div v-if="exportPreview.rows.length" class="table-scroll">
            <table><thead><tr><th v-for="header in exportPreview.headers" :key="header">{{ header }}</th></tr></thead>
              <tbody><tr v-for="(row,i) in exportPreview.rows" :key="i"><td v-for="(cell,j) in row" :key="j"><bdi>{{ cell }}</bdi></td></tr></tbody>
            </table>
          </div>
          <p v-else class="quote-muted">{{ t('当前没有可导出的联系人。') }}</p>
          <div v-if="exportPreview.pages>1" class="jc-actions jc-paging">
            <button class="btn subdued" type="button" :disabled="busy||exportPreview.page<=1" @click="showPreview(detailCountry,exportPreview.page-1)">{{ t('上一页') }}</button>
            <span role="status">{{ exportPreview.page }} / {{ exportPreview.pages }}</span>
            <button class="btn subdued" type="button" :disabled="busy||exportPreview.page>=exportPreview.pages" @click="showPreview(detailCountry,exportPreview.page+1)">{{ t('下一页') }}</button>
          </div>
        </section>
        <div v-if="exported" class="jc-export"><p class="path" dir="ltr">{{ exported.path }}</p><button class="btn subdued" :disabled="busy" @click="reveal"><FolderOpen :size="15"/>{{ t('在文件夹中显示') }}</button></div>
      </section>
    </template>
    <p v-else class="quote-muted">{{ t('先选择或新建资料夹，再导入资料或认领断点。') }}</p>
    <details class="quote-panel jc-maintenance">
      <summary><Settings2 :size="16"/>{{ t('检查与存储位置') }}</summary>
      <p class="quote-muted">{{ t('检查本机的 Python，并查看当前版本保存客户资料的目录。此检查不连接 JC 网站。') }}</p>
      <button type="button" class="btn subdued" :disabled="busy" @click="doctor">{{ t('检查并显示保存位置') }}</button>
      <p v-if="environment" class="jc-env"><b>JC {{ environment.version }} · Python {{ environment.python }}</b><code dir="ltr">{{ environment.dataRoot }}</code></p>
    </details>
  </section>
</template>

<style scoped>
.jc-local { container-type:inline-size; }
.jc-grid { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:12px; }
.jc-local :is(h2,.jc-actions,.jc-export,.jc-form) { display:flex; align-items:center; flex-wrap:wrap; gap:7px; }
.jc-local h2 svg { color:var(--pink); }
.jc-local p.quote-muted { margin:7px 0 10px; }
.jc-local .jc-form { align-items:end; }
.jc-form .field { flex:1 1 145px; margin:0; }
.jc-profile-controls { align-items:end; }
.jc-profile-controls > .field { margin:0; }
.jc-env { display:grid; gap:4px; margin-top:8px; color:var(--muted); }
.jc-env code,.jc-format code { overflow-wrap:anywhere; }
.jc-location { display:grid; gap:3px; margin:8px 0; color:var(--muted); }
.jc-location code { overflow-wrap:anywhere; }
.jc-format { margin-top:9px; color:var(--muted); font-size:calc(11px * var(--ui-type-scale,1)); }
.jc-format summary { cursor:pointer; }
.jc-checkpoints { padding:3px 0; list-style:none; max-height:225px; overflow:auto; }
.jc-checkpoints label { display:flex; align-items:center; gap:7px; padding:5px 2px; }
.jc-checkpoints small { margin-inline-start:auto; color:var(--muted); }
.jc-local .quote-check { display:flex; gap:5px; margin-bottom:7px; }
.jc-export { justify-content:space-between; margin-top:8px; }
.jc-list-btn[aria-pressed='true'] { background:var(--ui-selected); border-color:var(--ui-lip); color:var(--ui-highlight); }
.jc-detail { margin-top:12px; padding:10px; border:1px solid var(--ui-edge); background:var(--ui-well); box-shadow:var(--ui-recess); }
.jc-detail-head { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; }
.jc-company-name { white-space:normal; overflow-wrap:anywhere; }
.jc-paging { justify-content:end; margin-top:7px; color:var(--muted); font-size:calc(12px * var(--ui-type-scale,1)); }
.jc-maintenance { margin-bottom:0; }
.jc-maintenance summary { display:flex; align-items:center; gap:7px; color:var(--muted); cursor:pointer; }
.jc-maintenance summary::-webkit-details-marker { display:none; }
.jc-maintenance summary::after { content:'+'; margin-inline-start:auto; }
.jc-maintenance[open] summary::after { content:'−'; }
@container (max-width:650px) { .jc-grid { grid-template-columns:minmax(0,1fr); gap:0; } .jc-profile-controls { gap:9px; } }
</style>
