<script setup lang="ts">
import { useLocale } from '../i18n';
const { t } = useLocale();
import {computed,onMounted,onUnmounted,ref} from 'vue';
import {listen,type UnlistenFn} from '@tauri-apps/api/event';
import {Minus,Plus,X,Pin,Copy,Check,Pencil,RotateCcw} from 'lucide-vue-next';
import QuoteEditor from './QuoteEditor.vue';
import {call,clone,sections,type Inquiry,type Section,type Block} from './model';
import {typography,treatmentStyle,treatmentWeight} from './typography';
import {applyWorkspaceFace} from '../workspaceTypography';
import './quote.css';
const d=ref<Inquiry|null>(null),part=ref<Section>('goods'),zoom=ref(1),error=ref(''),editing=ref(false),saving=ref(false),changed=ref(false),copied=ref(false),edit=ref<Block>({html:'',text:''});let dragId:number|null=null, dragReady:Promise<void>|null=null, layoutTimer:ReturnType<typeof setTimeout>|undefined;let unlisten:UnlistenFn|undefined;let timer:ReturnType<typeof setInterval>|undefined;
const title=computed(()=>t(sections.find(([k])=>k===part.value)?.[1]||'询盘便笺'));
const folio=computed(()=>part.value==='goods'?'01':part.value==='business'?'02':'03');
const fonts=ref(typography(null));
const face=computed(()=>{const mode=editing.value?'input':'display';return applyWorkspaceFace(fonts.value[mode],mode);});
let unlistenFonts:UnlistenFn|undefined;
async function load(){try{const r=await call<{inquiry:Inquiry;section:Section;zoom:number;typography?:unknown;legacyStyle?:unknown}>('float_load');fonts.value=typography(r.typography,r.legacyStyle);if(editing.value){if(d.value?.id!==r.inquiry.id||d.value?.revision!==r.inquiry.revision)changed.value=true;return}d.value=r.inquiry;part.value=r.section;zoom.value=r.zoom;error.value=''}catch(e){error.value=String(e);d.value=null;editing.value=false}}
async function action(type:string,args:Record<string,unknown>={}){try{await call(type,args)}catch(e){error.value=String(e)}}
function dragStart(e:PointerEvent){if(e.button!==0||(e.target as Element).closest('button'))return;e.preventDefault();(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);dragId=e.pointerId;dragReady=action('float_drag_begin',{clientX:e.clientX,clientY:e.clientY})}
let moving=false;
async function dragMove(e:PointerEvent){if(e.pointerId!==dragId||moving)return;moving=true;try{await dragReady;if(e.pointerId===dragId)await action('float_drag_move')}finally{moving=false}}
async function dragEnd(e:PointerEvent){if(e.pointerId!==dragId)return;dragId=null;await dragReady;await action('float_drag_end');queueLayout()}
function queueLayout(){if(layoutTimer)clearTimeout(layoutTimer);layoutTimer=setTimeout(()=>void action('float_layout'),300)}
async function scale(delta:number){zoom.value=Math.max(.6,Math.min(2,zoom.value+delta));await action('float_zoom',{zoom:zoom.value});queueLayout()}
async function copy(){try{await navigator.clipboard.writeText(d.value?.sections[part.value]?.text||'');copied.value=true;setTimeout(()=>copied.value=false,1200)}catch(e){error.value=String(e)}}
function begin(){edit.value=clone(d.value?.sections[part.value]||{html:'',text:''});editing.value=true;changed.value=false}
async function save(){if(!d.value||saving.value||changed.value)return;saving.value=true;try{const saved=await call<Inquiry>('float_save',{id:d.value.id,revision:d.value.revision,block:edit.value});editing.value=false;d.value=saved;await load()}catch(e){error.value=String(e)}finally{saving.value=false}}
async function cancel(){editing.value=false;changed.value=false;await load()}
onMounted(async()=>{await load();unlisten=await listen('quote-changed',()=>void load());unlistenFonts=await listen('quote-typography-changed',()=>void load());window.addEventListener('resize',queueLayout);timer=setInterval(()=>void load(),15000)});onUnmounted(()=>{unlisten?.();unlistenFonts?.();if(timer)clearInterval(timer);if(layoutTimer)clearTimeout(layoutTimer);window.removeEventListener('resize',queueLayout)});
</script>
<template>
  <div class="quote-float" :class="part">
    <header class="quote-float-handle" @pointerdown="dragStart" @pointermove="dragMove" @pointerup="dragEnd" @pointercancel="dragEnd" @lostpointercapture="dragEnd" @wheel.prevent="scale($event.deltaY<0?.08:-.08)">
      <span class="quote-float-folio" aria-hidden="true">{{folio}}</span><strong>{{title}}</strong><span class="quote-float-pin" :title="t('始终置顶')"><Pin :size="12" :aria-label="t('始终置顶')" role="img"/></span>
      <div class="quote-float-controls"><button :aria-label="t('缩小')" :title="t('缩小')" @click="scale(-.1)"><Minus :size="15"/></button><button :aria-label="t('放大')" :title="t('放大')" @click="scale(.1)"><Plus :size="15"/></button><button :aria-label="t('关闭便笺')" :title="t('关闭便笺')" @click="action('float_close')"><X :size="16"/></button></div>
    </header>
    <template v-if="d">
      <div class="quote-float-meta">
        <div class="quote-float-record"><span>#{{d.id}}</span><strong>{{d.title}}</strong></div>
        <button :aria-label="copied?t('已复制'):t('复制内容')" :title="copied?t('已复制'):t('复制内容')" @click="copy"><component :is="copied?Check:Copy" :size="14"/></button>
        <button :aria-label="editing?t('取消编辑'):t('编辑便笺')" :title="editing?t('取消编辑'):t('编辑便笺')" @click="editing?cancel():begin()"><component :is="editing?RotateCcw:Pencil" :size="14"/></button>
      </div>
      <div class="quote-float-body">
        <QuoteEditor v-if="editing" v-model="edit" :font="face.font" :size="face.size*zoom" :spacing="face.spacing" :weight="treatmentWeight(face.treatment)" :slant="treatmentStyle(face.treatment)" :label="title"/>
        <QuoteEditor v-else :model-value="d.sections[part]||{html:'',text:''}" readonly :font="face.font" :size="face.size*zoom" :spacing="face.spacing" :weight="treatmentWeight(face.treatment)" :slant="treatmentStyle(face.treatment)" :label="title"/>
        <p v-if="!editing&&!d.sections[part]?.text" class="quote-muted">{{ t('暂未填写。点编辑即可补充。') }}</p>
      </div>
      <div v-if="editing" class="quote-float-save"><span v-if="changed">{{ t('询盘已更新，请先取消编辑并载入最新内容。') }}</span><button :disabled="saving||changed" @click="save">{{saving?t('保存中…'):t('保存便笺')}}</button></div>
    </template>
    <p v-if="error" role="alert" class="quote-error">{{error}}</p>
  </div>
</template>
