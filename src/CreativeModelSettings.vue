<script setup lang="ts">
import {computed,ref} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {useLocale} from './i18n';
type Kind='outreach'|'fill'|'scan'|'text'|'image'|'video'|'tts';
type Provider={baseUrl:string;model:string;apiKey?:string;hasKey?:boolean;keySaved?:boolean;clearKey?:boolean;mode?:string;adapter?:unknown;protocol?:string;vision?:boolean;voice?:string;reasoning?:string};
const emit=defineEmits<{outreachChanged:[Provider]}>();
const props=defineProps<{testVersion?:boolean}>();
const items:{id:Kind;label:string}[]=[{id:'outreach',label:'开发信模型'},{id:'fill',label:'询盘 AI 填充'},{id:'scan',label:'图片文字扫描'},{id:'image',label:'生图 API'},{id:'video',label:'视频 API'},{id:'text',label:'编剧与分镜 API'},{id:'tts',label:'配音 API'}];
const {t}=useLocale();
const selected=ref<Kind|null>(null),form=ref<Provider|null>(null),saved=ref<Provider|null>(null),adapter=ref(''),busy=ref(''),notice=ref(''),error=ref(''),catalog=ref<string[]>([]);
const isQuote=(id:Kind)=>id==='fill'||id==='scan';
const hasKey=computed(()=>!!(saved.value?.hasKey||saved.value?.keySaved));
const origin=(s:string)=>{try{return new URL(s).origin}catch{return '';}};
const endpointDirty=computed(()=>form.value?.baseUrl!==saved.value?.baseUrl);
const providerFields=['model','mode','protocol','vision','voice'] as const;
const modelDirty=computed(()=>providerFields.some(key=>form.value?.[key]!==saved.value?.[key])||(selected.value==='video'&&adapter.value.trim()!==(saved.value?.adapter?JSON.stringify(saved.value.adapter,null,2):'')));
const connectionDirty=computed(()=>endpointDirty.value||!!form.value?.apiKey?.trim());
const listHint=computed(()=>!hasKey.value&&!form.value?.apiKey?'请先保存 API Key。':connectionDirty.value?'请先保存服务地址和 Key。':'');
const localVoice=computed(()=>selected.value==='tts'&&form.value?.mode==='system');
const testHint=computed(()=>listHint.value||(modelDirty.value?'先保存模型，再测试连接。':!saved.value?.model?'请先填写并保存模型 ID。':''));
const list=computed(()=>[...new Set([form.value?.model||'',...catalog.value])].filter(Boolean));
function verifyMessage(e:unknown){
 const m=String(e instanceof Error?e.message:e);
 const unsupported=/^command\s+['"`]?([a-z_]+)['"`]?\s+not found\.?$/i.exec(m.trim());
 if(!unsupported)return m;
 const guidance=import.meta.env.DEV
  ?'请关闭工作台并重启源码调试，等后端重新编译完成。'
  :props.testVersion?'请退出测试版，打开重新构建的测试 EXE。':'请退出工作台并安装新版，再从开始菜单打开。';
 return `${t('此桌面程序缺少模型连接功能。')}${t(guidance)}（${unsupported[1]}）`;
}
async function perform(key:string,fn:()=>Promise<void>){if(busy.value)return;busy.value=key;notice.value='';error.value='';try{await fn();}catch(e){error.value=verifyMessage(e)}finally{busy.value='';}}
function fill(data:Provider,defaultBase=''){saved.value={...data};form.value={...data,baseUrl:data.baseUrl||defaultBase,apiKey:'',clearKey:false};adapter.value=data.adapter?JSON.stringify(data.adapter,null,2):'';}
async function outreach(){const data=await invoke<Provider>('settings');emit('outreachChanged',data);return data;}
async function open(id:Kind){if(busy.value)return;if(selected.value===id){selected.value=null;return;}selected.value=id;form.value=null;saved.value=null;catalog.value=[];await perform('load',async()=>{
 const data=id==='outreach'?await outreach():isQuote(id)?await invoke<Provider>('quote_model_settings',{kind:id}):(await invoke<Record<string,Provider>>('creative_providers'))[id];
 const defaultBase=id!=='outreach'&&!data.baseUrl?(await invoke<Provider>('settings')).baseUrl:'';
 fill(data,defaultBase);
 });}
function save(part:'key'|'model'|'clear'){const id=selected.value,f=form.value,previous=saved.value;if(!id||!f||!previous)return;void perform(part,async()=>{
 const base=f.baseUrl.trim().replace(/\/+$/,''); const keyValue=part==='clear'?'':(part==='key'?f.apiKey?.trim()||undefined:undefined);
 if(part==='model'&&listHint.value&&(!localVoice.value||connectionDirty.value))throw Error(t(listHint.value));
 if(part==='model'&&!f.model&&!localVoice.value)throw Error(t('请先填写并保存模型 ID。'));
 const draftAdapter=adapter.value;
 let spec:unknown=previous.adapter; if(id==='video'&&part==='model'){try{spec=adapter.value.trim()?JSON.parse(adapter.value):null;if(spec&&(typeof spec!=='object'||Array.isArray(spec)))throw Error();}catch{throw Error(t('视频适配配置必须是 JSON 对象。'));}}
 const payload:Record<string,unknown>=part==='model'?{...f,baseUrl:previous.baseUrl,apiKey:undefined,adapter:spec}:{...previous,baseUrl:base,apiKey:keyValue,clearKey:part==='clear'};
 if(id==='outreach'){
  if(part==='model')await invoke('save_model',{model:f.model});
  else await invoke('save_key',{apiKey:keyValue});
  fill(await outreach());
 }
 else if(isQuote(id)){const config={baseUrl:payload.baseUrl,model:payload.model,...(keyValue!==undefined?{key:keyValue}:{})};fill(await invoke('quote_model_settings',{kind:id,config}));}
 else{fill((await invoke<Record<string,Provider>>('creative_providers',{patch:{[id]:payload}}))[id]);}
 if(part!=='model'&&form.value){
  Object.assign(form.value,Object.fromEntries(providerFields.filter(key=>f[key]!==previous[key]).map(key=>[key,f[key]])));
  if(draftAdapter!==(previous.adapter?JSON.stringify(previous.adapter,null,2):''))adapter.value=draftAdapter;
  if(origin(previous.baseUrl)!==origin(base)||part==='clear'||keyValue!==undefined)catalog.value=[];
 }
 notice.value=part==='clear'?'已移除 Key':part==='key'?'连接与 Key 已保存。':'模型配置已保存';
 });}
function connect(action:'list'|'test'){const id=selected.value;if(!id)return;void perform(action,async()=>{
 const hint=action==='list'?listHint.value:testHint.value;if(hint)throw Error(t(hint));
 const result=id==='outreach'?await invoke<string[]|boolean>(action==='list'?'list_models':'test_model',action==='test'?{connectionOnly:true}:undefined):await invoke<string[]|boolean>(isQuote(id)?'quote_model_connection':'creative_providers',isQuote(id)?{kind:id,action}:{check:{kind:id,action}});
 if(action==='list'){catalog.value=Array.isArray(result)?result:[];notice.value=catalog.value.length?'已刷新模型列表。':'未返回模型，可手动填写模型 ID。';}
 else notice.value='连接成功：服务可以识别已保存的模型。';
 });}
</script>
<template>
 <section v-for="item in items" :key="item.id" class="settings-model-item">
  <button class="settings-disclosure" type="button" :disabled="!!busy" :aria-expanded="selected===item.id" @click="open(item.id)"><span class="settings-caret" aria-hidden="true">›</span>{{t(item.label)}}</button>
  <div v-if="selected===item.id" class="settings-model-content">
   <p v-if="busy" role="status" class="notice">{{t(busy==='test'?'正在测试…':'正在读取…')}}</p><p v-if="error" role="alert" class="inline-error">{{error}}</p><p v-if="notice" role="status" class="notice">{{t(notice)}}</p>
   <template v-if="form">
    <p class="tip">{{t(hasKey?'已保存 Key':'未配置')}}</p>
    <div class="settings-field-row"><label class="field">{{t('服务地址')}}<input v-model.trim="form.baseUrl" type="url" :readonly="item.id==='outreach'" placeholder="https://api.example.com/v1"></label><label class="field">API Key<input v-model.trim="form.apiKey" type="password" autocomplete="new-password" :placeholder="t(hasKey?'已保存，留空保持':'尚未配置')" @keydown.enter.prevent="form.apiKey&&save('key')"></label></div>
    <p v-if="form.reasoning" class="tip">{{t('推理强度')}}：{{form.reasoning}}</p>
    <p v-if="endpointDirty&&hasKey&&origin(form.baseUrl)!==origin(saved?.baseUrl||'')" class="tip">{{t('服务域名或端口已变更；请填新服务的 Key。')}}</p>
    <div class="actions"><div><button type="button" class="btn primary" :disabled="!!busy||(!endpointDirty&&!form.apiKey)" @click="save('key')">{{t('保存 Key')}}</button><button v-if="hasKey" type="button" class="text-btn" :disabled="!!busy||endpointDirty" @click="save('clear')">{{t('移除 Key')}}</button></div></div>
    <div class="settings-field-row"><label class="field">{{t('模型 ID')}}<input v-model.trim="form.model" autocomplete="off" :list="'catalog-'+item.id"><datalist :id="'catalog-'+item.id"><option v-for="model in list" :key="model" :value="model"/></datalist></label><label v-if="catalog.length" class="field">{{t('选择模型')}}<select v-model="form.model"><option v-for="model in list" :key="model" :value="model">{{model}}</option></select></label></div>
    <label v-if="item.id==='image'" class="field">{{t('图片接口')}}<select v-model="form.mode"><option value="generations">{{t('文生图')}}</option><option value="edits">{{t('文生图和图像编辑')}}</option></select></label>
    <label v-if="item.id==='video'" class="field">{{t('异步视频适配配置')}}<textarea v-model="adapter" rows="6" spellcheck="false" placeholder="{ … }"/></label>
    <template v-if="item.id==='text'"><label class="field">{{t('文本接口')}}<select v-model="form.protocol"><option value="chat_completions">Chat Completions</option><option value="responses">Responses</option></select></label><label><input type="checkbox" v-model="form.vision"> {{t('允许向编剧模型发送参考图')}}</label></template>
    <template v-if="item.id==='tts'"><label class="field">{{t('配音方式')}}<select v-model="form.mode"><option value="system">{{t('本机语音')}}</option><option value="api">{{t('模型语音')}}</option></select></label><label v-if="form.mode==='api'" class="field">{{t('音色 ID')}}<input v-model.trim="form.voice"></label></template>
    <div class="actions"><div><button type="button" class="btn subdued" :disabled="!!busy" @click="connect('list')">{{t('刷新模型列表')}}</button><button type="button" class="btn primary" :disabled="!!busy" @click="save('model')">{{t('保存模型')}}</button><button type="button" class="btn subdued" :disabled="!!busy" :aria-describedby="'connection-'+item.id" @click="connect('test')">{{t('测试连接')}}</button></div></div>
    <p class="tip" :id="'connection-'+item.id">{{t(testHint||'连接测试只验证 Key 和模型访问，实际生成能力以提交一条测试任务为准。')}}</p>
   </template><button v-else-if="!busy" type="button" class="btn subdued" @click="selected=null;open(item.id)">{{t('重试')}}</button>
  </div>
 </section>
</template>
<style scoped>
.settings-model-content{padding:0 14px 12px;display:grid;gap:7px}.settings-field-row{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:12px}.settings-model-content textarea{width:100%;resize:vertical}.settings-model-content .field{margin-block:4px}.settings-model-content p{margin-block:0}@media(max-width:720px){.settings-field-row{grid-template-columns:1fr;gap:0}}
</style>
