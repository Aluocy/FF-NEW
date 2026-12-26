<script setup lang="ts">
import {ref,watch} from 'vue';
import {Languages} from 'lucide-vue-next';
import {useLocale} from '../i18n';
import type {ReplySide} from './model';

const props=defineProps<{text:string;side:ReplySide;translate:(text:string,language:string)=>Promise<string>}>();
const {t}=useLocale();
const defaultLanguage=()=>props.side==='mine'?'英文':'中文';
const language=ref(defaultLanguage()),shown=ref(false),output=ref(''),pending=ref(false),error=ref('');
const languages=['中文','英文','日语','法语','德语','葡萄牙语','印地语','阿拉伯语'];
let run=0;
watch(()=>props.side,()=>{language.value=defaultLanguage()});
watch([()=>props.text,()=>props.side,language],()=>{run++;output.value='';error.value='';pending.value=false});
async function request(){
  const seq=++run;shown.value=true;pending.value=true;error.value='';
  try{const result=await props.translate(props.text,language.value.trim());if(run===seq)output.value=result;}
  catch(e){if(run===seq)error.value=String(e);}
  finally{if(run===seq)pending.value=false;}
}
</script>
<template>
  <div v-if="text.trim()" class="quote-translation">
    <div class="quote-translation-actions">
      <button type="button" class="text-btn" :aria-expanded="shown" @click="shown?shown=false:request()"><Languages :size="14"/>{{t(shown?'收起翻译':'翻译')}}</button>
      <template v-if="shown">
        <label class="quote-translation-language"><span>{{t('目标语言')}}</span><input v-model="language" :list="'quote-languages-'+side" :aria-label="t('目标语言')" maxlength="60" @keydown.enter.prevent="language.trim()&&!pending&&request()"></label>
        <datalist :id="'quote-languages-'+side"><option v-if="side==='mine'" value="拉美西班牙语"/><option v-for="item in languages" :key="item" :value="item"/><option v-if="side==='customer'" value="拉美西班牙语"/></datalist>
        <button type="button" class="text-btn" :disabled="!language.trim()||pending" @click="request">{{t('翻译为所选语言')}}</button>
      </template>
    </div>
    <div v-if="shown&&(output||pending||error)" class="quote-translation-result" aria-live="polite"><small>{{t('译文')}} · {{language}}</small><p v-if="output">{{output}}</p><p v-else>{{pending?t('正在翻译…'):t(error)}}</p></div>
  </div>
</template>
