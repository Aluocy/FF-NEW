<script setup lang="ts">
import { useLocale } from '../i18n';
import {getCurrentWindow} from '@tauri-apps/api/window';
const { t } = useLocale();
import {computed,nextTick,onMounted,onUnmounted,ref,watch} from 'vue';
import {listen,type UnlistenFn} from '@tauri-apps/api/event';
import {X,Copy,Check,ChevronDown,ChevronUp} from 'lucide-vue-next';
import QuoteEditor from './QuoteEditor.vue';
import {finishPastes} from './editorWork';
import {singleFlight,type DraftWrite} from './writeQueue';
import {call,cleanHTML,clone,sections,hasBlock,type Draft as Inquiry,type Section,type Block} from './model';
import {typography,treatmentStyle,treatmentWeight} from './typography';
import {applyWorkspaceFace} from '../workspaceTypography';
import {shortTitle} from './textTools';
import './quote.css';
type NoteData=Pick<Inquiry,'id'|'number'|'title'|'sections'>;
const d=ref<NoteData|null>(null),part=ref<Section>('goods'),zoom=ref(1),error=ref(''),editing=ref(false),saving=ref(false),changed=ref(false),copied=ref(false),edit=ref<Block>({html:'',text:''});let dragId:number|null=null, dragReady:Promise<void>|null=null, layoutTimer:ReturnType<typeof setTimeout>|undefined;let unlisten:UnlistenFn|undefined;let timer:ReturnType<typeof setInterval>|undefined;
const title=computed(()=>t(sections.find(([k])=>k===part.value)?.[1]||'询盘便笺'));
const resizeEdges=['North','NorthEast','East','SouthEast','South','SouthWest','West','NorthWest'] as const;
const nativeWindow=getCurrentWindow();const needsModel=ref(false);
let original:Block={html:'',text:''};
const finishing=ref(false);
const compact=ref(false),changingSize=ref(false),supportsCompact=ref(false),supportsOpacity=ref(false),opacity=ref(1);
const editor=ref<InstanceType<typeof QuoteEditor>|null>(null);
const autoSeconds=5;
const body=ref<HTMLElement|null>(null);
let autosave:ReturnType<typeof setTimeout>|undefined;
let finalWrite:Promise<DraftWrite>|null=null,unflush:UnlistenFn|undefined,zoomTimer:ReturnType<typeof setTimeout>|undefined,loadSeq=0;
let pendingZoom:number|undefined,zoomWrite:Promise<void>|null=null,compactTask:Promise<void>|null=null;
const folio=computed(()=>part.value==='goods'?'01':part.value==='business'?'02':'03');
const fonts=ref(typography(null));
const face=computed(()=>{const mode=editing.value?'input':'display';return applyWorkspaceFace(fonts.value[mode],mode);});
let unlistenFonts:UnlistenFn|undefined,unclose:UnlistenFn|undefined;
const sameBlock=(a:Block|undefined,b:Block)=>a?.html===b.html&&a?.text===b.text;
let opening=false;
let listenersReady:Promise<unknown>|null=null;
async function load(show=false){
  if(show)opening=true;
  if(saving.value||finishing.value)return;
  const seq=++loadSeq;
  try{
    const r=await call<{inquiry:NoteData;section:Section;opening?:boolean;zoom:number;typography?:unknown;legacyStyle?:unknown;supportsCompact?:boolean;supportsOpacity?:boolean;autosaveSeconds?:number}>('float_load');
    if(seq!==loadSeq||saving.value)return;
    fonts.value=typography(r.typography,r.legacyStyle);
    supportsCompact.value=!!r.supportsCompact;
    supportsOpacity.value=!!r.supportsOpacity;
    if(editing.value&&d.value?.id===r.inquiry.id&&part.value===r.section){changed.value=!sameBlock(r.inquiry.sections[r.section],original);return}
    if(d.value?.id!==r.inquiry.id||d.value?.title!==r.inquiry.title||d.value?.number!==r.inquiry.number||!sameBlock(d.value?.sections[r.section],r.inquiry.sections[r.section]||{html:'',text:''}))d.value=r.inquiry;
    part.value=r.section;
    if(pendingZoom===undefined&&!zoomWrite)zoom.value=r.zoom;
    editing.value=false;changed.value=false;error.value='';
    if(opening||r.opening){
      await listenersReady;
      await nextTick();
      if(seq!==loadSeq)return;
      const accepted=await call<boolean>('float_ready',{id:r.inquiry.id});
      if(seq===loadSeq)opening=accepted===false;
    }
  }catch(e){if(seq===loadSeq&&!saving.value)error.value=String(e)}
}
async function action(type:string,args:Record<string,unknown>={}){try{await call(type,args)}catch(e){error.value=String(e)}}
let press:ReturnType<typeof setTimeout>|undefined,startPoint:{x:number;y:number}|null=null,blockClick=false;
function cancelPress(){if(press!==undefined)clearTimeout(press);press=undefined;startPoint=null}
function dragStart(e:PointerEvent){
  if(e.button!==0||(e.target as Element).closest('button,select,input,a,.quote-resizer,.quote-clear, [role="toolbar"]'))return;
  const target=e.currentTarget as HTMLElement,handle=(e.target as Element).closest('.quote-float-handle');
  cancelPress();startPoint={x:e.clientX,y:e.clientY};blockClick=false;
  const begin=()=>{press=undefined;startPoint=null;try{target.setPointerCapture(e.pointerId)}catch{return}dragId=e.pointerId;blockClick=true;dragReady=action('float_drag_begin',{clientX:e.clientX,clientY:e.clientY})};
  if(handle){e.preventDefault();begin()}else press=setTimeout(begin,260);
}
let moving=false;
async function dragMove(e:PointerEvent){if(startPoint&&Math.hypot(e.clientX-startPoint.x,e.clientY-startPoint.y)>5)cancelPress();if(e.pointerId!==dragId||moving)return;moving=true;try{await dragReady;if(e.pointerId===dragId)await action('float_drag_move')}finally{moving=false}}
async function dragEnd(e:PointerEvent){cancelPress();if(e.pointerId!==dragId)return;dragId=null;await dragReady;await action('float_drag_end');queueLayout()}
function stopDragClick(e:MouseEvent){if(blockClick&&!(e.target as Element).closest('button')){e.stopPropagation();blockClick=false}}
function queueLayout(){if(layoutTimer)clearTimeout(layoutTimer);layoutTimer=setTimeout(()=>void action('float_layout'),300)}
function flushZoom(){
  if(zoomTimer!==undefined){clearTimeout(zoomTimer);zoomTimer=undefined}
  if(!zoomWrite&&pendingZoom!==undefined)zoomWrite=(async()=>{
    while(pendingZoom!==undefined){
      const value=pendingZoom;pendingZoom=undefined;
      await action('float_zoom',{zoom:value});
    }
  })().finally(()=>{zoomWrite=null});
  return zoomWrite;
}
function scale(e:WheelEvent){
  if(!d.value||finishing.value||!e.deltaY)return;
  if(e.ctrlKey){
    e.preventDefault();
    if(supportsOpacity.value)opacity.value=Math.max(.36,Math.min(1,opacity.value+(e.deltaY<0?.08:-.08)));
    return;
  }
  if(compact.value||changingSize.value||e.shiftKey)return;
  if(editing.value&&!e.altKey&&(e.target as Element).closest('.quote-float-body')&&body.value&&body.value.scrollHeight>body.value.clientHeight+1)return;
  e.preventDefault();const next=Math.max(.6,Math.min(2,zoom.value+(e.deltaY<0?.08:-.08)));
  if(next===zoom.value)return;
  zoom.value=next;pendingZoom=next;
  if(zoomTimer!==undefined)clearTimeout(zoomTimer);
  zoomTimer=setTimeout(()=>{void flushZoom()?.then(queueLayout)},70);
}
function toggleCompact(e?:MouseEvent){
  if(!supportsCompact.value||!d.value||editing.value||finishing.value||compactTask||e?.type==='dblclick'&&(e.target as Element).closest('button'))return;
  changingSize.value=true;
  compactTask=(async()=>{
    await flushZoom();
    try{compact.value=await call<boolean>('float_compact',{compact:!compact.value});error.value=''}catch(e){error.value=String(e)}
  })().finally(()=>{changingSize.value=false;compactTask=null});
}
async function copy(){try{
  const block=editing.value?edit.value:d.value?.sections[part.value];
  if(block?.html&&navigator.clipboard.write&&typeof ClipboardItem!=='undefined'){
    try{await navigator.clipboard.write([new ClipboardItem({'text/plain':new Blob([block.text],{type:'text/plain'}),'text/html':new Blob([cleanHTML(block.html)],{type:'text/html'})})])}
    catch{await navigator.clipboard.writeText(block.text)}
  }else await navigator.clipboard.writeText(block?.text||'');
  copied.value=true;setTimeout(()=>copied.value=false,1200);
}catch(e){error.value=String(e)}}
async function begin(point?:{x:number;y:number}){
  if(editing.value||finishing.value||compactTask||opening)return;
  editor.value?.capture(point);
  original=clone(d.value?.sections[part.value]||{html:'',text:''});edit.value=clone(original);editing.value=true;changed.value=false;error.value='';
  await nextTick();if(body.value){const tools=body.value.querySelector<HTMLElement>('.quote-editor-tools');body.value.scrollTop=tools?.offsetHeight||0}editor.value?.focus();
}
async function saveInner():Promise<DraftWrite>{
  saving.value=true;
  ++loadSeq;
  try{
    await finishPastes();
    if(!d.value||!editing.value)return 'saved';
    const id=d.value.id,section=part.value;
    while(!sameBlock(edit.value,original)){
      const block=clone(edit.value);
      const saved=await call<NoteData>('float_save',{id,section,previous:clone(original),block});
      if(d.value?.id!==id||part.value!==section)return 'failed';
      d.value=saved;original=clone(saved.sections[section]||block);changed.value=false;error.value='';
      if(sameBlock(edit.value,block))break;
    }
    return 'saved';
  }catch(e){error.value=String(e);if(error.value.includes('同一栏已被修改'))changed.value=true;return 'failed'}finally{saving.value=false}
}
const saveEdited=singleFlight(saveInner);
function stopAutosave(){if(autosave!==undefined)clearTimeout(autosave);autosave=undefined}
watch(edit,()=>{
  stopAutosave();
  if(editing.value&&!finishing.value&&!sameBlock(edit.value,original))autosave=setTimeout(()=>void saveEdited(),autoSeconds*1000);
});
async function saveHere(){
  stopAutosave();
  await saveEdited();
}
function saveAndClose(){
  if(!finalWrite){
    finishing.value=true;
    stopAutosave();
    finalWrite=nextTick().then(async()=>{
      const id=d.value?.id;
      const result=await saveEdited();
      if(result==='saved')try{
        await compactTask;await flushZoom();
        await call('float_close',{id});
      }catch(e){error.value=String(e);return 'failed'}
      return result;
    }).finally(()=>{finalWrite=null;finishing.value=false;if(opening)void load()});
  }
  return finalWrite;
}
function escape(e:KeyboardEvent){if(e.key==='Escape'){e.preventDefault();if(needsModel.value)needsModel.value=false;else void saveAndClose()}else if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='s'){e.preventDefault();if(editing.value)void saveHere()}}
async function discardAndReload(){if(finishing.value||!changed.value)return;stopAutosave();editing.value=false;changed.value=false;await load()}
async function scan(images:string[]){const result=await call<{needsModel?:boolean;text?:string}>('ai_scan',{images});if(result.needsModel){needsModel.value=true;return}return result.text}
onMounted(async()=>{
  window.addEventListener('keydown',escape);window.addEventListener('resize',queueLayout);
  listenersReady=Promise.all([listen<{id:number}>('quote-float-open',e=>{if(d.value?.id!==e.payload.id){stopAutosave();d.value=null;edit.value={html:'',text:''};original={html:'',text:''};}compact.value=false;editing.value=false;changed.value=false;void load(true)}).then(()=>{}),nativeWindow.onCloseRequested(event=>{event.preventDefault();void saveAndClose()}).then(off=>{unclose=off}),
  listen<{request:string;windows:string[]}>('quote-float-flush',async e=>{
    if(!e.payload.windows.includes(nativeWindow.label))return;
    const result=await saveAndClose().catch(()=> 'failed');
    if(result==='failed')await action('float_ack',{request:e.payload.request,result});
  }).then(off=>{unflush=off}),
  listen<number>('quote-changed',e=>{if(!document.hidden&&d.value?.id===e.payload)void load()}).then(off=>{unlisten=off}),
  listen('quote-typography-changed',()=>{if(!document.hidden)void load()}).then(off=>{unlistenFonts=off})]);
  try{
    await listenersReady;
    if(await call<boolean>('float_pending'))await load(true);
  }catch(e){error.value=String(e)}
  timer=setInterval(()=>{if(!document.hidden)void load()},15000);
});
onUnmounted(()=>{stopAutosave();cancelPress();unlisten?.();unlistenFonts?.();unflush?.();unclose?.();if(timer)clearInterval(timer);if(layoutTimer)clearTimeout(layoutTimer);if(zoomTimer)clearTimeout(zoomTimer);window.removeEventListener('resize',queueLayout);window.removeEventListener('keydown',escape)});
</script>
<template>
  <div class="quote-float" :class="[part,{'quote-float-compact':compact}]" :style="supportsOpacity?{opacity}:undefined" :inert="finishing" @wheel="scale" @click.capture="stopDragClick" @pointerdown="dragStart" @pointermove="dragMove" @pointerup="dragEnd" @pointercancel="dragEnd" @lostpointercapture="dragEnd">
    <template v-if="!compact"><div v-for="edge in resizeEdges" :key="edge" class="quote-resizer" :data-edge="edge" @mousedown.left.prevent="nativeWindow.startResizeDragging(edge).catch(e=>error=String(e))"></div></template>
    <header class="quote-float-handle" @dblclick="toggleCompact" :title="editing?t('标题栏滚轮或 Alt + 滚轮缩放 · Ctrl + 滚轮调透明度'):undefined">
      <span class="quote-float-folio" aria-hidden="true">{{folio}}</span><strong>{{title}}</strong>
      <div v-if="d" class="quote-float-record" :title="d.title"><span v-if="d.number">{{d.number}}</span><span v-if="d.title">{{shortTitle(d.title)}}</span></div>
      <div class="quote-float-controls">
        <button v-if="d&&!compact" :aria-label="copied?t('已复制'):t('复制内容')" :title="copied?t('已复制'):t('复制内容')" @click="copy"><component :is="copied?Check:Copy" :size="13"/></button>
        <button v-if="supportsCompact&&d&&!editing" :aria-expanded="!compact" :aria-label="t(compact?'展开便笺':'收成标题条')" :title="t(compact?'展开便笺':'收成标题条')" :disabled="changingSize" @click="toggleCompact"><component :is="compact?ChevronDown:ChevronUp" :size="14"/></button>
        <button :aria-label="t('关闭便笺')" :title="t('关闭便笺')+' · Esc'" @click="saveAndClose"><X :size="14"/></button>
      </div>
    </header>
    <template v-if="d&&!compact">
      <div ref="body" class="quote-float-body" @click.self="begin()">
        <QuoteEditor :key="d.id+'-'+part" ref="editor" :model-value="editing?edit:d.sections[part]||{html:'',text:''}" :readonly="!editing" :font="face.font" :size="face.size*zoom" :spacing="face.spacing" :weight="treatmentWeight(face.treatment)" :slant="treatmentStyle(face.treatment)" :label="title" :cargo-tools="part==='goods'" :scan="scan" @activate="begin" @update:model-value="edit=$event"/>
        <span v-if="!editing&&!hasBlock(d.sections[part])" class="quote-empty-note" aria-hidden="true">{{ t('点击填写便笺') }}</span>
      </div>
      <div v-if="editing" class="quote-float-save"><template v-if="changed"><span>{{ t('同一栏已被修改，可先复制当前内容。') }}</span><button :disabled="saving" @click="discardAndReload">{{t('放弃本次修改并载入最新内容')}}</button></template><span v-else>{{t('5 秒自动保存 · Ctrl + S 主动保存')}}</span></div>
    </template>
    <div v-if="needsModel" class="quote-float-save" role="alert"><span>{{t('请在主窗口的连接与设置中配置文字扫描模型。')}}</span><button @click="needsModel=false">{{t('关闭')}}</button></div>
    <p v-if="error" role="alert" class="quote-error">{{error}}</p>
  </div>
</template>
