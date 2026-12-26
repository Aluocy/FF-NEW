<script setup lang="ts">
import {computed,onMounted,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {open,save} from '@tauri-apps/plugin-dialog';
import {useLocale} from './i18n';
const {t}=useLocale();
const props=defineProps<{area:'market'|'whatsapp'}>();
type Item={title?:string;paragraphs?:string[];message?:string;cn?:string;words?:string;grammar?:string};
type Preset={id:string;mode:string;label:string;count:number};
type Batch={items:Item[];count:number;country:string;audience?:string};
type Check={items:Item[];valid:boolean;errors:string[];warnings:string[];advice:string;path?:string};
const form=ref({mode:props.area==='market'?'long':'ice',country:'',audience:'standard',language:props.area==='market'?'英文为主，本地语点缀':'英文',count:props.area==='market'?10:1,topic:'',origins:'',destinations:'',carrier:'',assistance:'',overrideFacts:'',reference:'',onlyDisplay:false});
const presetId=ref(''), chosen=ref(''), presets=ref<Preset[]>([]),sources=ref<Record<string,string>>({});
const items=ref<Item[]>([]), peers=ref<{items:Item[];align:boolean}[]>([]), checked=ref<Check|null>(null), editing=ref(0), busy=ref(''),error=ref(''),notice=ref('');
const mode=computed(()=>form.value.mode), ice=computed(()=>mode.value==='ice'), paper=computed(()=>items.value[editing.value]);
const waFields=[['message','破冰文案'],['cn','中文释义'],['words','逐词释义'],['grammar','语法详解']] as const;
const send=<T>(kind:string,extra:Record<string,unknown>={})=>invoke<T>('skill_workbench',{request:{kind,...form.value,preset:presetId.value,items:items.value,peers:peers.value,...extra}});
watch(()=>JSON.stringify([{...form.value,onlyDisplay:undefined},items.value,peers.value]),()=>{if(!busy.value)checked.value=null;});
watch(mode,()=>{presetId.value='';chosen.value='';items.value=[];editing.value=0;checked.value=null;if(mode.value==='short'&&form.value.audience==='standard')form.value.audience='direct';});
async function run(key:string,action:()=>Promise<void>){if(busy.value)return;busy.value=key;error.value='';notice.value='';try{await action();}catch(e){error.value=String(e);}finally{busy.value='';}}
onMounted(()=>{void run('catalog',async()=>{const c=await send<{presets:Preset[];sources:Record<string,string>}>('contentCatalog');presets.value=c.presets;sources.value=c.sources;});});
function loadPreset(){void run('preset',async()=>{const p=await send<Batch>('loadPreset',{id:chosen.value});presetId.value=chosen.value;form.value.country=p.country;form.value.audience=p.audience??'standard';form.value.count=p.count;form.value.origins='';form.value.destinations='';form.value.carrier='';form.value.overrideFacts='';items.value=p.items;editing.value=0;checked.value=null;});}
function importBatch(peer=false){void run('import',async()=>{
 const titleFile=await open({title:t('选择旧批次的标题表'),filters:[{name:'Excel',extensions:['xlsx']}]});if(typeof titleFile!=='string')return;
 const docDir=await open({title:t('选择旧批次 Word 所在目录'),directory:true});if(typeof docDir!=='string')return;
 const p=await send<Batch>('importBatch',{titleFile,docDir});
 if(peer){peers.value.push({items:p.items,align:true});form.value.count=p.count;}else{presetId.value='';chosen.value='';items.value=p.items;form.value.count=p.count;editing.value=0;}checked.value=null;
});}
function newItems(){
 const count=Number(form.value.count);if(!Number.isInteger(count)||count<(ice.value?1:2)||count>30){error.value=t('请输入有效篇数');return;}
 if(items.value.length){editing.value=0;return;}
 items.value=Array.from({length:count},(_,i)=>ice.value?{message:'',cn:'',words:'',grammar:''}:{title:peers.value[0]?.align?peers.value[0]?.items[i]?.title??'':'',paragraphs:['Dear {{name}},','']});editing.value=0;checked.value=null;
}
function resetItems(){items.value=[];editing.value=0;checked.value=null;}
function validate(kind:'generateContent'|'checkContent'){void run(kind,async()=>{const c=await send<Check>(kind);items.value=c.items;checked.value=c;editing.value=Math.min(editing.value,Math.max(0,c.items.length-1));});}
function exportBatch(){void run('export',async()=>{
 if(form.value.onlyDisplay||!checked.value?.valid)return;
 const output=await open({directory:true,title:t('选择成品保存目录')});if(typeof output!=='string')return;
 const c=await send<Check>('exportContent',{output});checked.value=c;if(c.path)notice.value=c.path;
});}
function priceFile(){void run('price',async()=>{
 if(form.value.onlyDisplay)return;const p=await save({defaultPath:'CHM-SZX 产品价格推广表.xlsx',filters:[{name:'Excel',extensions:['xlsx']}]});if(p)notice.value=(await send<{path:string}>('exportPriceSource',{output:/\.xlsx$/i.test(p)?p:p+'.xlsx'})).path;
});}
</script>
<template>
<section class="skill-desk" :aria-label="t(ice?'WhatsApp 破冰文案':'市场批量模板')">
 <div class="skill-card">
  <h2>{{t(ice?'WhatsApp 破冰文案':'市场批量模板')}}</h2>
  <p class="muted">{{t(ice?'按市场生成可编辑短文案和中文学习释义。':'按市场批量生成 Word 与标题表，支持长款、短款以及直客／同行口吻。')}}</p>
  <fieldset class="skill-fields" :disabled="!!busy"><legend>{{t('本批要求')}}</legend>
   <label v-if="area==='market'" class="field">{{t('长度')}}<select v-model="form.mode"><option value="long">{{t('长开发信')}}</option><option value="short">{{t('短开发信')}}</option></select></label>
   <label v-if="!ice" class="field">{{t('受众')}}<select v-model="form.audience"><option v-if="mode==='long'" value="standard">{{t('标准版')}}</option><option value="direct">{{t('直客')}}</option><option value="peer">{{t('同行')}}</option></select></label>
   <label class="field">{{t('国家或市场')}}<input v-model.trim="form.country" maxlength="25"></label>
   <label class="field">{{t('数量')}}<input v-model.number="form.count" type="number" :min="ice?1:2" max="30"></label>
   <label class="field">{{t('语言要求')}}<input v-model="form.language" :placeholder="t('例如：全篇西语 / 仅开头用俄语')" maxlength="120"></label>
   <label class="field">{{t('主推航司（二字码）')}}<input v-model="form.carrier" placeholder="FS / OZ"></label>
   <label class="field">{{t('全部始发（三字码）')}}<input v-model="form.origins" placeholder="URC / YIN / CKG / XIY"></label>
   <label class="field">{{t('全部目的（三字码）')}}<input v-model="form.destinations" placeholder="ALA / NQZ / SCO"></label>
   <label class="field skill-span">{{t('主推产品或主题')}}<textarea v-model="form.topic" rows="2" maxlength="3000" /></label>
   <label v-if="!ice" class="field skill-span">{{t('另段请求对方提供的报价援助（可选）')}}<textarea v-model="form.assistance" rows="2" maxlength="1200" /></label>
   <label class="field skill-span">{{t('本次确认的航线或价格差异（可选，只对本批有效）')}}<textarea v-model="form.overrideFacts" rows="2" maxlength="3000" /></label>
   <label class="field skill-span">{{t('参考资料（可选，例如已核实的客户业务简介）')}}<textarea v-model="form.reference" rows="2" maxlength="6000" /></label>
  </fieldset>
  <details v-if="Object.keys(sources).length"><summary>{{t('查看内置产品和价格口径')}}</summary>
   <details v-for="(value,key) in sources" :key="key"><summary>{{t(key==='routes'?'自营产品名录':key==='prices'?'价格快照解读':'短信预设确认口径')}}</summary><pre class="skill-source">{{value}}</pre></details>
   <button v-if="!form.onlyDisplay" class="btn subdued" :disabled="!!busy" @click="priceFile">{{t('保存价格表原件')}}</button>
  </details>
  <div v-if="!ice" class="skill-actions">
   <label class="field">{{t('市场预设')}}<select v-model="chosen" :disabled="!!busy"><option value="">{{t('选择预设')}}</option><option v-for="p in presets.filter(p=>p.mode===mode)" :key="p.id" :value="p.id">{{p.label}} ({{p.count}})</option></select></label>
   <button class="btn subdued" :disabled="!!busy||!chosen" @click="loadPreset">{{t('载入预设')}}</button>
   <button class="btn subdued" :disabled="!!busy" @click="importBatch()">{{t('导入以前的 Word 批次')}}</button>
   <button class="btn subdued" :disabled="!!busy||peers.length>=3" @click="importBatch(true)">{{t('添加标题与正文对照批次')}}</button>
  </div>
  <div v-if="peers.length&&!ice" class="skill-actions"><template v-for="(p,i) in peers" :key="i">
    <label class="skill-check"><input v-model="p.align" type="checkbox" :disabled="!!busy">{{t('与批次')}} {{i+1}} {{t('同序号标题对齐')}}</label><button class="text-btn" :disabled="!!busy" @click="peers.splice(i,1)">{{t('移除')}}</button>
  </template></div>
  <div class="skill-actions">
   <button class="btn primary" :disabled="!!busy||!form.country||!form.topic" @click="validate('generateContent')">{{t('生成草稿')}}</button>
   <button class="btn subdued" :disabled="!!busy||!!items.length" @click="newItems">{{t('手动录入')}}</button>
   <button v-if="items.length" class="btn subdued" :disabled="!!busy||!form.country" @click="validate('checkContent')">{{t('校验本批')}}</button>
   <label class="skill-check"><input v-model="form.onlyDisplay" type="checkbox" :disabled="!!busy">{{t('仅展示结果，不导出文件')}}</label>
  </div>
 </div>
 <p v-if="busy" class="notice" role="status">{{t('正在处理…')}}</p>
 <p v-if="error" class="inline-error skill-message" role="alert">{{error}}</p>
 <p v-if="notice" class="notice skill-message" role="status">{{t('已保存')}}：{{notice}}</p>
 <div v-if="items.length&&paper" class="skill-card">
  <div class="skill-actions"><label class="field">{{t('当前草稿')}}<select v-model.number="editing"><option v-for="(x,i) in items" :key="i" :value="i">{{i+1}} · {{(x.title||x.message||'').slice(0,70)}}</option></select></label>
   <button class="text-btn" :disabled="!!busy" @click="resetItems">{{t('清空草稿')}}</button>
   <button v-if="peers[0]?.align&&!ice" class="text-btn" :disabled="!!busy" @click="items.forEach((x,i)=>x.title=peers[0]?.items[i]?.title??x.title)">{{t('采用对照批次标题')}}</button>
  </div>
  <template v-if="ice"><label v-for="[key,name] in waFields" :key="key" class="field">{{t(name)}}<textarea v-model="paper[key]" rows="4" :disabled="!!busy" /></label></template>
  <template v-else><label class="field">{{t('开发信标题')}}<input v-model="paper.title" :disabled="!!busy"></label>
   <label class="field">{{t('开发信正文（空行分段）')}}<textarea :value="paper.paragraphs?.filter(x=>x.trim()).join('\n\n')" rows="12" :disabled="!!busy" @change="paper.paragraphs=($event.target as HTMLTextAreaElement).value.split(/\n\s*\n/).map(x=>x.trim())" /></label></template>
 </div>
 <div v-if="checked" class="skill-card" aria-live="polite">
  <p v-if="checked.valid" class="notice">{{t('本批校验通过')}} · {{checked.items.length}}</p>
  <ul v-if="checked.errors.length" class="skill-errors"><li v-for="e in checked.errors" :key="e">{{e}}</li></ul>
  <details v-if="checked.warnings.length"><summary>{{t('校验提示')}} · {{checked.warnings.length}}</summary><ul><li v-for="(w,i) in checked.warnings" :key="i">{{w}}</li></ul></details>
  <p v-if="checked.advice" class="muted">{{checked.advice}}</p>
  <button v-if="!form.onlyDisplay" class="btn primary" :disabled="!!busy||!checked.valid" @click="exportBatch">{{t(ice?'导出 Excel':'导出 Word 与标题表')}}</button>
 </div>
</section>
</template>
