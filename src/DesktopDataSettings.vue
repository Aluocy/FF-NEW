<script setup lang="ts">
import {onMounted,ref} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {open} from '@tauri-apps/plugin-dialog';
import {useLocale} from './i18n';
const {t}=useLocale();
const props=defineProps<{storage?:boolean}>();
const emit=defineEmits<{storageChanged:[]}>();
const seconds=ref(3);
const number=ref({prefix:'CMZY',next:1});
const places=ref({home:'',jc:''});
const error=ref(''),status=ref(''),saving=ref(false);
async function perform(fn:()=>Promise<void>,success=''){if(saving.value)return;saving.value=true;error.value='';status.value='';try{await fn();status.value=success}catch(e){error.value=String(e)}finally{saving.value=false}}
async function changeLocation(reset=false){await perform(async()=>{
  const folder=reset?'':await open({directory:true,multiple:false,defaultPath:places.value.jc||undefined});if(typeof folder!=='string')return;
  places.value=await invoke<typeof places.value>('storage_locations',{jc:folder});emit('storageChanged');status.value='已切换 JC 存储位置；原位置的资料仍保留。';
})}
function saveTime(){void perform(async()=>{seconds.value=await invoke('quote_autosave_settings',{seconds:seconds.value})},'自动保存时间已更新')}
onMounted(()=>void perform(async()=>{if(props.storage)places.value=await invoke('storage_locations');else await Promise.all([invoke<number>('quote_autosave_settings').then(r=>seconds.value=r),invoke<typeof number.value>('quote_number_settings').then(r=>number.value=r)])}));
</script>
<template>
  <div v-if="error" class="inline-error" role="alert">{{t(error)}}</div><p v-if="status" class="toast" role="status">{{t(status)}}</p>
  <template v-if="storage">
    <section class="settings-card"><h2>{{t('JC 客户资料保存位置')}}</h2><p>{{t('导入 CSV 或保存断点快照时，写入此目录。切换后使用新目录的档案，已经保存的资料留在原目录。')}}</p><code class="storage-path" dir="ltr">{{places.jc||'—'}}</code><div class="actions"><div><button class="btn subdued" :disabled="saving" @click="changeLocation()">{{t('选择文件夹')}}</button><button class="btn subdued" :disabled="saving" @click="changeLocation(true)">{{t('恢复默认位置')}}</button></div></div></section>
    <section class="settings-card"><h2>{{t('本机数据目录')}}</h2><code class="storage-path" dir="ltr">{{places.home||'—'}}</code><dl class="storage-items"><div><dt>{{t('开发信')}}</dt><dd><code dir="ltr">jobs.sqlite3</code><code dir="ltr">workbooks\</code></dd></div><div><dt>{{t('询盘与报价')}}</dt><dd><code dir="ltr">inquiries.sqlite3</code><code dir="ltr">quote-recovery\</code></dd></div><div><dt>{{t('便签')}}</dt><dd><code dir="ltr">daily-notes.sqlite3</code></dd></div><div><dt>{{t('作图与视频')}}</dt><dd><code dir="ltr">creative\postgres\cluster</code><code dir="ltr">creative\files</code><code dir="ltr">creative\jobs</code></dd></div><div><dt>{{t('模型 API Key')}}</dt><dd>{{t('Windows 凭据管理器')}}</dd></div></dl></section>
  </template>
  <template v-else>
    <details class="settings-group"><summary class="settings-disclosure">{{t('询盘自动保存')}}</summary><section class="settings-card"><form @submit.prevent="saveTime"><label class="field">{{t('停止输入后自动保存（秒）')}}<input v-model.number="seconds" type="number" min="1" max="600" step="1" required></label><button class="btn subdued">{{t('保存设置')}}</button></form></section></details>
    <details class="settings-group"><summary class="settings-disclosure">{{t('询盘号')}}</summary><section class="settings-card"><form @submit.prevent="perform(async()=>{number=await invoke('quote_number_settings',{prefix:number.prefix,next:number.next})},'询盘号设置已保存')"><div class="quote-fields"><label class="field">{{t('编号前缀')}}<input v-model.trim="number.prefix" required pattern="[A-Z]{1,12}" maxlength="12" @input="number.prefix=number.prefix.toUpperCase()"></label><label class="field">{{t('下一张询盘的号码')}}<input v-model.number="number.next" type="number" min="1" max="99999999" step="1" required></label></div><p class="tip">{{number.prefix}}{{String(number.next).padStart(8,'0')}}</p><button class="btn subdued" :disabled="saving">{{t('保存设置')}}</button></form></section></details>
  </template>
</template>
<style scoped>
.settings-card { display:grid; gap:12px; padding:clamp(15px,2vw,23px); min-width:0; }
.settings-card :is(p,.field) { line-height:1.65; }
.settings-card form { display:grid; gap:12px; justify-items:start; }
.settings-card form :is(.field,.quote-fields) { width:100%; min-width:0; }
.settings-card .actions { margin:0; }
.storage-path { display:block; border:1px solid var(--ui-edge); background:var(--ui-well); padding:10px 12px; color:inherit; line-height:1.6; font-size:calc(15px * var(--ui-type-scale,1)); overflow-wrap:anywhere; user-select:all; text-align:left; }
.settings-card .storage-items { display:grid; grid-template-columns:1fr; margin:0; padding:0; gap:0; background:none; }
.settings-card .storage-items > div { display:grid; grid-template-columns:minmax(90px,26%) minmax(0,1fr); gap:8px 14px; align-items:baseline; padding:9px 2px; border:0; border-bottom:1px solid var(--ui-edge); }
.storage-items :is(dt,dd) { margin:0; line-height:1.6; }
.storage-items dd { display:flex; flex-wrap:wrap; gap:4px 16px; overflow-wrap:anywhere; }
.storage-items code { font-size:calc(13px * var(--ui-type-scale,1)); overflow-wrap:anywhere; }
</style>
