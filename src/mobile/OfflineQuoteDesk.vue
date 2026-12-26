<script setup lang="ts">
import {onMounted,onUnmounted,ref} from 'vue';
import QuoteDesk from '../quote/QuoteDesk.vue';
import {exportLocalQuote,importLocalQuote,pickLocalQuoteBackup} from './localQuote';
import planeLogo from '../../src-tauri/icons/plane.svg';
import lightPlaneLogo from '../plane-light.svg';
import ThemeToggle from '../ThemeToggle.vue';
import {theme} from '../theme';
const open=ref(false),message=ref(''),revision=ref(0);
function backup(){message.value='';try{exportLocalQuote();}catch(e){message.value=String(e)}}
function restore(){
  try{
    if(importLocalQuote()){revision.value++;message.value='询盘备份已恢复。';}
  }catch(e){message.value=String(e)}
}
function choose(){message.value='';try{pickLocalQuoteBackup();}catch(e){message.value=String(e)}}
onMounted(()=>window.addEventListener('chimon-quote-backup-ready',restore));
onUnmounted(()=>window.removeEventListener('chimon-quote-backup-ready',restore));
</script>
<template>
  <main class="mobile-shell"><header class="mobile-header">
    <img :src="theme==='light'?lightPlaneLogo:planeLogo" alt="" width="33" height="33"><div><b>CHIMON 询盘报价</b><small>离线版 · 数据保存在此手机</small></div>
    <ThemeToggle/>
    <button class="btn subdued" type="button" :aria-expanded="open" @click="open=!open">备份</button>
  </header>
  <section v-if="open" class="mobile-card">
    <p>导出手机中已保存的询盘、历史报价和模板。恢复只适用于没有询盘或设置的空台账。</p>
    <button type="button" class="btn subdued" @click="backup">导出台账备份</button>
    <button type="button" class="btn subdued" @click="choose">恢复台账备份</button>
    <p v-if="message" role="status">{{message}}</p>
  </section>
  <QuoteDesk :key="revision"/>
  </main>
</template>
