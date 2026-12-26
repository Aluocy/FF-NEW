<script setup lang="ts">
import {computed,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {open,save} from '@tauri-apps/plugin-dialog';
import {useLocale} from './i18n';
const {t}=useLocale(), props=defineProps<{area:'contacts'|'whatsapp'}>();
const modes=[['wide','17 列客户总表'],['fafaSingle','发发 · 单表整理'],['fafaAudit','发发 · 合并核对版'],['fafaRandom','发发 · 三列乱序版'],['fafaFill','发发 · 补空白称呼'],['clean','客户资源清理']];
type Tab={name:string;columns:string[];total:number;rows:string[][]};
type Preview={tabs:Tab[];page:number;limit:number;name?:string;stats:Record<string,number>;countries?:Record<string,number>;warnings?:string[];fingerprint?:string};
type Mapping={include:boolean;country:string;header:number;skip:number;status:boolean;columns:Record<string,number>};
type Sheet={key:string;file:string;sheet:string;header:number;columns:Record<string,number>;count:number};
type Jc={active:string|null;countries:{id:string;name:string;companies:number}[]};
const fields=['国家','公司名称','member ID','姓名','职位','邮箱','电话','Whatsapp','WeChat','传真','紧急电话','网站','Skype'];
const mode=ref(props.area==='whatsapp'?'number':'wide'), clean=computed(()=>mode.value==='clean');
const fillMode=computed(()=>mode.value==='fafaFill');
const referenceFile=ref('');
const paths=ref<string[]>([]), sheets=ref<Sheet[]>([]), mapping=ref<Record<string,Mapping>>({}), country=ref(''), countryOrder=ref('');
const switches=ref({onlyDisplay:false,skipUnmapped:false,emergency:false,keepNumbers:false,excludeInquiries:false});
const rules=ref({baseline:'',history:'',baselineType:'auto',deleteMode:'cell',addMode:'append',relation:'new',scope:'normal',writeMode:'copies'});
const cleanupFields=[['baselineType','基准类型',[['auto','自动判断'],['mail','邮件库导出'],['reference','联系方式对照表']]],['deleteMode','删除粒度',[['cell','只剔除命中的邮箱'],['clear','清空邮箱单元格'],['row','删除整行']]],['addMode','新增落点',[['append','对应表新增行'],['merge','补到同公司现有行'],['log','只登记']]],['relation','历史关系',[['new','独立处理本批'],['merge','合并去重，旧表优先'],['delta','只处理新增']]],['scope','处理范围',[['normal','跳过备份和临时表'],['finished','只处理成品表'],['all','包括备份和派生表']]]] as const;
const busy=ref(''),error=ref(''),notice=ref(''),preview=ref<Preview|null>(null), tab=ref(0), writeConfirmed=ref(false);
const jc=ref<Jc|null>(null),jcIds=ref<string[]>([]), current=computed(()=>preview.value?.tabs[tab.value]);
const pages=computed(()=>Math.max(1,Math.ceil((current.value?.total??0)/(preview.value?.limit??40))));
const canRun=computed(()=>fillMode.value?paths.value.length===1:clean.value ? !!(paths.value.length&&rules.value.baseline&&(rules.value.relation==='new'||rules.value.history)) : !!(paths.value.length||jcIds.value.length));
let seed=Math.floor(Math.random()*0x7fffffff);
const basename=(p:string)=>p.split(/[\\/]/).pop()||p;
const send=<T>(kind:string, extra:Record<string,unknown>={})=>invoke<T>('skill_workbench',{request:{kind,mode:mode.value,paths:paths.value,sheets:mapping.value,country:country.value,countryOrder:countryOrder.value.split(/[,，、\n]+/).map(x=>x.trim()).filter(Boolean),seed,referenceFile:referenceFile.value,...switches.value,...rules.value,jc:clean.value||fillMode.value?[]:jcIds.value.map(id=>({country:id,profile:jc.value?.active})),...extra}});
watch([mode,paths,jcIds],()=>{sheets.value=[];mapping.value={};preview.value=null;});
watch(()=>JSON.stringify([mapping.value,country.value,countryOrder.value,referenceFile.value,switches.value.skipUnmapped,switches.value.emergency,switches.value.keepNumbers,switches.value.excludeInquiries,{...rules.value,writeMode:undefined}]),()=>{preview.value=null;writeConfirmed.value=false;});
watch(()=>rules.value.writeMode,()=>{writeConfirmed.value=false;});
async function run(key:string,action:()=>Promise<void>){if(busy.value)return;busy.value=key;error.value='';notice.value='';try{await action();}catch(e){error.value=String(e);}finally{busy.value='';}}
function pick(target:'paths'|'dir'|'baseline'|'history'){void run('pick',async()=>{
  const isPath=target==='paths'||target==='dir';const p=await open(target==='dir'?{directory:true}:{multiple:target==='paths',filters:[{name:'表格',extensions:clean.value&&isPath?['xlsx','xlsm']:['xlsx','xlsm','xls','csv','tsv']}]});
  if(!p)return;if(isPath)paths.value=[...new Set([...paths.value,...(Array.isArray(p)?p:[p])])];else if(typeof p==='string')rules.value[target]=p;
});}
function loadJc(){void run('jc',async()=>{jc.value=await invoke<Jc>('jc_local',{request:{kind:'overview'}});jcIds.value=[];});}
function chooseReference(){void run('reference',async()=>{const p=await open({filters:[{name:'Excel',extensions:['xlsx']}]});if(typeof p==='string')referenceFile.value=p;});}
function inspect(){void run('inspect',async()=>{const data=await send<{sheets:Sheet[]}>('inspect');sheets.value=data.sheets;mapping.value=Object.fromEntries(data.sheets.map(s=>[s.key,{include:true,header:s.header,columns:{...s.columns},skip:0,country:'',status:false}]));});}
function result(page=1,index=tab.value){void run('preview',async()=>{const data=await send<Preview>(clean.value?'cleanup':'table',{page});preview.value=data;tab.value=index<data.tabs.length?index:0;writeConfirmed.value=false;});}
function newOrder(){seed=Math.floor(Math.random()*0x7fffffff);preview.value=null;}
function exportResult(){void run('export',async()=>{
  if(!preview.value||switches.value.onlyDisplay)return;
  if(clean.value){const out=await open({directory:true,title:t('选择报告与备份保存位置')});if(typeof out!=='string')return;
    notice.value=(await send<{path:string}>('applyCleanup',{output:out,fingerprint:preview.value.fingerprint})).path;if(rules.value.writeMode==='replace')preview.value=null;
  }else{const p=await save({defaultPath:preview.value.name,filters:[{name:'Excel',extensions:['xlsx']}]});if(p)notice.value=(await send<{path:string}>('exportTable',{output:/\.xlsx$/i.test(p)?p:p+'.xlsx',fingerprint:preview.value.fingerprint})).path;}
});}
</script>
<template>
<section class="skill-desk" :aria-label="t(area==='contacts'?'客户资料':'WhatsApp 号码表')">
 <div class="skill-card">
  <h2>{{ t(clean?'邮件证据清理':area==='contacts'?'整理联系人表':'制作号码表') }}</h2>
  <div v-if="area==='contacts'" class="skill-actions"><button v-for="[key,label] in modes" :key="key" class="btn subdued" :class="{'skill-active':mode===key}" :aria-pressed="mode===key" :disabled="!!busy" @click="mode=key">{{t(label)}}</button></div>
  <p class="muted">{{t(mode==='wide'?'按邮箱去重，保留空邮箱和状态记录，按国家分组。':fillMode?'仅在既有发发表中把空白称呼补为 Partner，保留其他内容。':mode.startsWith('fafa')?'无表头；过滤空邮箱，空姓名填 Partner。':mode==='number'?'重复号码清空号码但保留行，并标注与哪一行重复。':'从退信、签名、回信和自动回复中提取证据，先预览再应用。')}}</p>
  <div class="skill-actions">
   <button class="btn subdued" :disabled="!!busy" @click="pick('paths')">{{t('添加表格')}}</button>
   <button v-if="!fillMode" class="btn subdued" :disabled="!!busy" @click="pick('dir')">{{t('添加文件夹')}}</button>
   <button v-if="!clean&&!fillMode" class="btn subdued" :disabled="!!busy" @click="loadJc">{{t('从当前 JC 资料夹选择')}}</button>
   <button v-if="mode.startsWith('fafa')&&!fillMode" class="btn subdued" :disabled="!!busy" @click="chooseReference">{{t('选择样式参考表')}}</button>
   <button v-if="mode.startsWith('fafa')&&!fillMode&&referenceFile" class="text-btn" :disabled="!!busy" @click="referenceFile=''">{{t('取消样式参考')}} · {{basename(referenceFile)}}</button>
   <button v-if="paths.length" class="text-btn" :disabled="!!busy" @click="paths=[]">{{t('清空文件')}}</button>
  </div>
  <ul v-if="paths.length" class="skill-files"><li v-for="p in paths" :key="p"><span :title="p">{{basename(p)}}</span> <button class="text-btn" :disabled="!!busy" @click="paths=paths.filter(x=>x!==p)">{{t('移除')}}</button></li></ul>
  <fieldset v-if="jc&&!clean&&!fillMode" class="skill-fields" :disabled="!!busy"><legend>{{t('当前 JC 资料夹')}}</legend>
   <span v-if="!jc.countries.length" class="muted">{{t('当前没有可选国家。')}}</span>
   <label v-for="c in jc.countries" :key="c.id" class="skill-check"><input v-model="jcIds" type="checkbox" :value="c.id">{{c.name}} · {{c.companies}}</label>
  </fieldset>
  <fieldset v-if="clean" class="skill-fields" :disabled="!!busy"><legend>{{t('基准与清理规则')}}</legend>
   <div class="skill-actions"><button class="btn subdued" @click="pick('baseline')">{{t('选择邮件导出或对照表')}}</button><span>{{basename(rules.baseline)}}</span></div>
   <label v-for="[key,label,choices] in cleanupFields" :key="key" class="field">{{t(label)}}<select v-model="rules[key]"><option v-for="[value,name] in choices" :key="value" :value="value">{{t(name)}}</option></select></label>
   <div v-if="rules.relation!=='new'" class="skill-actions"><button class="btn subdued" @click="pick('history')">{{t('选择旧整理表')}}</button><span>{{basename(rules.history)}}</span></div>
   <label class="skill-check"><input v-model="switches.excludeInquiries" type="checkbox">{{t('从新开发名单排除明确询价邮箱')}}</label>
  </fieldset>
  <fieldset v-else-if="!fillMode" class="skill-fields" :disabled="!!busy"><legend>{{t('表格选项')}}</legend>
   <label class="field">{{t('默认国家（可选）')}}<input v-model="country"></label>
   <label v-if="mode==='wide'" class="field">{{t('国家顺序（逗号分开）')}}<input v-model="countryOrder"></label>
   <label v-if="mode==='number'" class="skill-check"><input v-model="switches.emergency" type="checkbox">{{t('计入紧急电话')}}</label>
   <label v-if="mode==='number'" class="skill-check"><input v-model="switches.keepNumbers" type="checkbox">{{t('保留重复号码')}}</label>
   <label class="skill-check"><input v-model="switches.skipUnmapped" type="checkbox">{{t('允许跳过无法映射的工作表')}}</label>
  </fieldset>
  <div class="skill-actions">
   <button v-if="!clean&&!fillMode" class="btn subdued" :disabled="!!busy||!canRun" @click="inspect">{{t('检查工作表和列映射')}}</button>
   <button class="btn primary" :disabled="!!busy||!canRun" @click="result(1,0)">{{t(clean?'预览拟改动':'预览结果')}}</button>
   <label class="skill-check"><input v-model="switches.onlyDisplay" type="checkbox" :disabled="!!busy">{{t('仅展示结果，不导出文件')}}</label>
   <button v-if="mode==='fafaRandom'" class="text-btn" :disabled="!!busy" @click="newOrder">{{t('重排乱序')}}</button>
  </div>
  <div v-if="sheets.length&&!clean" class="skill-sheet-map">
   <details v-for="s in sheets" :key="s.key"><summary>{{s.file}} · {{s.sheet}} ({{s.count}})</summary>
    <fieldset v-if="mapping[s.key]" :disabled="!!busy" class="skill-fields">
     <label class="skill-check"><input v-model="mapping[s.key].include" type="checkbox">{{t('纳入')}}</label>
     <label class="skill-check"><input v-model="mapping[s.key].status" type="checkbox">{{t('仅状态表')}}</label>
     <label class="field">{{t('所属国家')}}<input v-model="mapping[s.key].country"></label>
     <label class="field">{{t('表头行（0 为无表头）')}}<input v-model.number="mapping[s.key].header" type="number" min="0"></label>
     <label class="field">{{t('表头后跳过行数')}}<input v-model.number="mapping[s.key].skip" type="number" min="0"></label>
     <label v-for="f in fields" :key="f" class="field">{{t(f)}}<input v-model.number="mapping[s.key].columns[f]" type="number" min="0" :placeholder="t('列号')"></label>
    </fieldset>
   </details>
  </div>
 </div>
 <p v-if="busy" class="notice" role="status">{{t('正在处理…')}}</p>
 <p v-if="error" class="inline-error skill-message" role="alert">{{error}}</p>
 <p v-if="notice" class="notice skill-message" role="status">{{t('已保存')}}：{{notice}}</p>
 <div v-if="preview" class="skill-card" aria-live="polite">
  <div class="skill-metrics"><span v-for="(v,k) in preview.stats" :key="k">{{t(k)}} <b>{{v}}</b></span></div>
  <p v-if="preview.countries" class="muted">{{Object.entries(preview.countries).map(([k,v])=>k+' '+v).join(' · ')}}</p>
  <p v-if="preview.warnings?.length" class="notice skill-message">{{preview.warnings.join('\n')}}</p>
  <div class="skill-actions"><button v-for="(s,i) in preview.tabs" :key="s.name" class="btn subdued" :class="{'skill-active':i===tab}" :disabled="!!busy" :aria-pressed="i===tab" @click="preview.page===1?tab=i:result(1,i)">{{t(s.name)}} · {{s.total}}</button></div>
  <template v-if="current"><div class="skill-grid" tabindex="0" :aria-label="current.name">
   <table><thead v-if="current.columns.length"><tr><th v-for="(c,i) in current.columns" :key="i" scope="col">{{t(c)}}</th></tr></thead>
    <tbody><tr v-for="(row,i) in current.rows" :key="i"><td v-for="(v,j) in row" :key="j">{{v}}</td></tr></tbody></table>
   <p v-if="!current.rows.length" class="muted">{{t('没有记录')}}</p></div>
   <div class="skill-actions"><button class="btn subdued" :disabled="!!busy||preview.page<=1" @click="result(preview.page-1)">{{t('上一页')}}</button><span>{{preview.page}} / {{pages}}</span><button class="btn subdued" :disabled="!!busy||preview.page>=pages" @click="result(preview.page+1)">{{t('下一页')}}</button></div>
  </template>
  <div v-if="!switches.onlyDisplay" class="skill-actions">
   <template v-if="clean"><label class="field">{{t('应用方式')}}<select v-model="rules.writeMode" :disabled="!!busy"><option value="copies">{{t('另存清理副本和备份')}}</option><option value="report">{{t('只保存清理报告')}}</option><option value="replace">{{t('备份后更新原件')}}</option></select></label>
    <label v-if="rules.writeMode==='replace'" class="skill-check"><input v-model="writeConfirmed" type="checkbox" :disabled="!!busy">{{t('我已核对改动，同意备份后更新原件')}}</label></template>
   <button class="btn primary" :disabled="!!busy||(clean&&rules.writeMode==='replace'&&!writeConfirmed)" @click="exportResult">{{t(clean?'应用所选方式':'导出 Excel')}}</button>
  </div>
 </div>
</section>
</template>
