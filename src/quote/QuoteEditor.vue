<script setup lang="ts">
import { useLocale } from '../i18n';
import {computed,onMounted,onUnmounted,ref,watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {AlignCenter,AlignJustify,AlignLeft,AlignRight,ChevronDown,IndentDecrease,IndentIncrease,List,ListOrdered,ScanText,Undo2,Redo2} from 'lucide-vue-next';
import {blockFromHTML,cleanHTML,isInlineImage,plainHTML,stripFormatting,withoutEmptyParagraphs,type Block} from './model';
import {cargoCompletion,withDensity} from './textTools';
import {trackPaste} from './editorWork';
const {t}=useLocale();
const props=withDefaults(defineProps<{modelValue:Block;readonly?:boolean;font?:string;size?:number;spacing?:number;weight?:number;slant?:'normal'|'italic';label?:string;cargoTools?:boolean;compactPaste?:boolean;scan?:(images:string[])=>Promise<string|undefined>}>(),{readonly:false,size:14,spacing:1.4,label:'内容编辑器',compactPaste:true});
const emit=defineEmits<{ 'update:modelValue':[value:Block]; activate:[point?:{x:number;y:number}] }>();
const el=ref<HTMLDivElement|null>(null),hint=ref(''),scanning=ref(false),working=ref(false),clearOpen=ref(false);
const safe=computed(()=>cleanHTML(props.modelValue?.html||plainHTML(props.modelValue?.text||'')));
let caret:Range|null=null;
const selectedAt=ref<{x:number;y:number}|null>(null),suggestion=ref<{x:number;y:number;value:string}|null>(null),brush=ref<Record<string,string>|null>(null);
const emojis=['😀','😊','👍','🙏','✅','📦','✈️','🚚','📍','⏰','💡','⚠️','⭐','💰','📎','👀'];
const fonts=['Aptos','Arial','Calibri','Cambria','Georgia','Segoe UI','Times New Roman','Verdana','Consolas','Microsoft YaHei','Microsoft JhengHei','SimSun'];
const sizes=[['1','8'],['2','10'],['3','12'],['4','14'],['5','18'],['6','24'],['7','36']];
const actions=[['undo','撤销',Undo2],['redo','重做',Redo2],['justifyLeft','左对齐',AlignLeft],['justifyCenter','居中',AlignCenter],['justifyRight','右对齐',AlignRight],['justifyFull','两端对齐',AlignJustify],['outdent','减少缩进',IndentDecrease],['indent','增加缩进',IndentIncrease],['insertOrderedList','有序列表',ListOrdered],['insertUnorderedList','无序列表',List]] as const;
function sync(){if(el.value&&el.value.innerHTML!==safe.value&&cleanHTML(el.value.innerHTML)!==safe.value){el.value.innerHTML=safe.value;caret=null;selectedAt.value=null;suggestion.value=null}}
watch(safe,sync);watch(()=>props.readonly,()=>{selectedAt.value=null;suggestion.value=null});
onMounted(()=>{sync();document.addEventListener('selectionchange',remember);window.addEventListener('scroll',clearOverlay,true);window.addEventListener('resize',clearOverlay)});
onUnmounted(()=>{document.removeEventListener('selectionchange',remember);window.removeEventListener('scroll',clearOverlay,true);window.removeEventListener('resize',clearOverlay)});
function clearOverlay(){selectedAt.value=null;suggestion.value=null}
function completion(range:Range){
  if(!props.cargoTools||!range.collapsed||!el.value)return '';
  const node=range.startContainer;
  if(node.nodeType===Node.TEXT_NODE&&range.startOffset!==node.textContent?.length)return '';
  const line=(node.parentElement?.closest('p,div,li')||el.value);
  if(!el.value.contains(line))return '';
  const before=range.cloneRange();before.setStart(line,0);
  return cargoCompletion(before.toString().split('\n').at(-1)||'');
}
function remember(){
  const s=getSelection();clearOverlay();
  if(!el.value||!s?.rangeCount||!el.value.contains(s.getRangeAt(0).commonAncestorContainer))return;
  caret=s.getRangeAt(0).cloneRange();
  if(props.readonly||document.activeElement!==el.value)return;
  const box=caret.getBoundingClientRect();if(!box.height)return;
  if(!caret.collapsed&&s.toString().trim())selectedAt.value={x:Math.max(6,Math.min(box.left,innerWidth-190)),y:box.top>42?box.top-38:box.bottom+4};
  else {const value=completion(caret);if(value)suggestion.value={x:box.right,y:box.top,value};}
}
function focus(range=caret){const node=el.value;if(!node)return;node.focus({preventScroll:true});if(range&&node.contains(range.commonAncestorContainer)){const s=getSelection();s?.removeAllRanges();s?.addRange(range)}}
function capture(point?:{x:number;y:number}){
  if(!el.value)return;
  const hit=point?document.caretRangeFromPoint?.(point.x,point.y):null;
  if(hit&&el.value.contains(hit.startContainer)){caret=hit;return}
  caret=document.createRange();caret.selectNodeContents(el.value);caret.collapse(false);
}
defineExpose({focus:()=>focus(),capture});
function activate(e:MouseEvent){if(props.readonly&&e.button===0&&e.detail===1&&getSelection()?.isCollapsed!==false)emit('activate',{x:e.clientX,y:e.clientY})}
function update(){if(el.value){emit('update:modelValue',blockFromHTML(el.value.innerHTML));remember()}}
function format(command:string,value?:string){if(props.readonly)return;focus();document.execCommand(command,false,value);update()}
function replaceAll(transform:(value:string)=>string){if(!el.value||props.readonly)return;const current=el.value.innerHTML,clean=transform(current);if(current===clean)return;const range=document.createRange();range.selectNodeContents(el.value);focus(range);if(!document.execCommand('insertHTML',false,clean||'<br>'))el.value.innerHTML=clean;update();clearOpen.value=false}
function clearEmpty(){replaceAll(withoutEmptyParagraphs);clearOpen.value=false}
function appendText(value:string){if(!el.value)return;const range=document.createRange();range.selectNodeContents(el.value);range.collapse(false);focus(range);document.execCommand('insertText',false,value);update()}
function density(){replaceAll(html=>{const doc=document.createElement('template');doc.innerHTML=html;const walker=document.createTreeWalker(doc.content,NodeFilter.SHOW_TEXT);while(walker.nextNode())(walker.currentNode as Text).data=withDensity((walker.currentNode as Text).data);return doc.innerHTML});}
function paint(){
  if(!el.value||!caret||!el.value.contains(caret.commonAncestorContainer))return;
  if(!brush.value){
    const from=caret.startContainer.nodeType===1?caret.startContainer as Element:caret.startContainer.parentElement;
    if(!from)return;
    const style=getComputedStyle(from);
    brush.value=Object.fromEntries(['font-family','font-size','font-weight','font-style','color'].map(k=>[k,style.getPropertyValue(k)]));
    const decorations=new Set<string>();for(let n:Element|null=from;n&&el.value.contains(n);n=n.parentElement)getComputedStyle(n).textDecorationLine.split(' ').filter(v=>v!=='none').forEach(v=>decorations.add(v));
    if(decorations.size)brush.value['text-decoration']=[...decorations].join(' ');
    return;
  }
  if(caret.collapsed)return;
  const content=document.createElement('div');content.append(caret.cloneContents());
  const raw=document.createElement('template');raw.innerHTML=stripFormatting(content.innerHTML);
  const nodes:Text[]=[];const walker=document.createTreeWalker(raw.content,NodeFilter.SHOW_TEXT);while(walker.nextNode())nodes.push(walker.currentNode as Text);
  for(const node of nodes){const span=document.createElement('span');for(const [k,v] of Object.entries(brush.value))span.style.setProperty(k,v);node.replaceWith(span);span.append(node)}
  focus();document.execCommand('insertHTML',false,raw.innerHTML);brush.value=null;update();
}
function key(e:KeyboardEvent){if(e.key==='Tab'&&!e.shiftKey&&!e.altKey&&!e.ctrlKey&&!e.metaKey&&caret){const value=completion(caret);if(value){e.preventDefault();format('insertText',value);}}}
async function raster(blob:Blob):Promise<string>{
  if(blob.size>25_000_000)throw Error('图片过大');
  const bitmap=await createImageBitmap(blob);
  try{
    const scale=Math.min(1,2000/Math.max(bitmap.width,bitmap.height));
    const canvas=document.createElement('canvas');canvas.width=Math.max(1,Math.round(bitmap.width*scale));canvas.height=Math.max(1,Math.round(bitmap.height*scale));
    const context=canvas.getContext('2d');if(!context)throw Error('无法读取图片');
    context.drawImage(bitmap,0,0,canvas.width,canvas.height);
    const png=canvas.toDataURL('image/png');return png.length<2_000_000?png:canvas.toDataURL('image/webp',.87);
  }finally{bitmap.close()}
}
async function insert(data:DataTransfer|null,allowClipboard:boolean){
  if(props.readonly||(!data&&!allowClipboard))return;
  if(working.value){hint.value='正在粘贴图片，请稍候。';return}
  remember();const range=caret;
  const html=data?.getData('text/html')||'',text=data?.getData('text/plain')||'';
  const blobs=Array.from(data?.items||[]).filter(i=>i.kind==='file'&&i.type.startsWith('image/')).map(i=>i.getAsFile()).filter((b):b is File=>!!b);
  if(!blobs.length)blobs.push(...Array.from(data?.files||[]).filter(f=>f.type.startsWith('image/')));
  const raw=document.createElement('template');const fragment=/<!--\s*StartFragment\s*-->([\s\S]*?)<!--\s*EndFragment\s*-->/i.exec(html);raw.innerHTML=fragment?.[1]?.trim()||html;
  // Word can put an image reference in a VML shape instead of a normal img.
  for(const item of raw.content.querySelectorAll('v\\:imagedata')){
    const shape=item.closest('v\\:shape')||item;if(shape.parentElement?.querySelector('img'))continue;
    const img=document.createElement('img');img.src=item.getAttribute('src')||'';img.alt=item.getAttribute('o:title')||'';shape.replaceWith(img);
  }
  const imageNodes=[...raw.content.querySelectorAll('img')];
  const missing=imageNodes.filter(img=>!isInlineImage(img.getAttribute('src')||''));
  const needsImage=!imageNodes.length||missing.length>0;
  working.value=true;
  try{
    const images:string[]=[];
    if(needsImage)for(const b of blobs.slice(0,5)){try{images.push(await raster(b))}catch{/* Other clipboard formats can still be pasted. */}}
    if(!images.length&&needsImage&&allowClipboard&&(!text.trim()||imageNodes.length||raw.content.querySelector('table'))){
      try{
        const items=await Promise.race([navigator.clipboard.read(),new Promise<ClipboardItems>(resolve=>setTimeout(()=>resolve([]),1200))]);
        for(const item of items){const mime=item.types.find(x=>x.startsWith('image/'));if(mime)images.push(await raster(await item.getType(mime)));if(images.length>=5)break}
      }catch{/* Clipboard reads may be restricted by the OS. */}
    }
    if(!images.length&&needsImage&&allowClipboard&&(!text.trim()||imageNodes.length)){
      if('__TAURI_INTERNALS__' in window)try{
        const bytes=await invoke<ArrayBuffer|number[]>('quote_clipboard_image');
        const data=Array.isArray(bytes)?Uint8Array.from(bytes).buffer:bytes;
        if(data.byteLength>=2){const magic=new Uint8Array(data,0,2);images.push(await raster(new Blob([data],{type:magic[0]===66&&magic[1]===77?'image/bmp':'image/png'})))}
      }catch{/* A clipboard owner can temporarily hold the image. */}
    }
    if(!el.value)return;
    const incomplete=missing.length>images.length;
    for(const img of missing)if(images.length)img.setAttribute('src',images.shift()!);
    const inserted=new Set(imageNodes.map(img=>img.getAttribute('src')||'').filter(isInlineImage));
    let result=html?cleanHTML(raw.innerHTML.trim()):'';
    if(!result&&text)result=plainHTML(text);
    for(const image of images)if(!inserted.has(image)){result+='<p><img alt="" src="'+image+'"></p>';inserted.add(image)}
    if(props.compactPaste&&result){const doc=document.createElement('template');doc.innerHTML=result;const empty=(n:ChildNode|null)=>n instanceof HTMLElement&&n.matches('p,div')&&!n.textContent?.replace(/[\s\u200b]/g,'')&&!n.querySelector('img,table,hr');while(empty(doc.content.firstChild))doc.content.firstChild?.remove();while(empty(doc.content.lastChild))doc.content.lastChild?.remove();result=doc.innerHTML;}
    if(!result){hint.value='没有可读取的剪贴板图像。可直接拖入图片文件。';return}
    if((el.value.innerHTML.length+result.length)>11_800_000){hint.value='此区块的图片与文字过大，请减少图片后重试。';return}
    focus(range);
    if(!document.execCommand('insertHTML',false,result)){
      if(range&&el.value.contains(range.commonAncestorContainer)){range.deleteContents();range.insertNode(range.createContextualFragment(result));range.collapse(false);}
      else el.value.insertAdjacentHTML('beforeend',result);
    }
    update();hint.value=incomplete?'文字已粘贴，部分图片未能读取。可以直接拖入图片文件。':'已粘贴';
  }finally{working.value=false}
}
function paste(e:ClipboardEvent){if(props.readonly)return;e.preventDefault();trackInsert(e.clipboardData,true)}
function trackInsert(data:DataTransfer|null,readClipboard:boolean){trackPaste(insert(data,readClipboard).catch(e=>{hint.value=String(e)}))}
async function scanImage(){
  if(!props.scan||scanning.value||!el.value)return;
  remember();const range=caret;
  const images=[...el.value.querySelectorAll('img')].map(img=>img.getAttribute('src')||'').filter(isInlineImage);
  scanning.value=true;
  try{const text=await props.scan(images);if(text&&el.value){focus(range);document.execCommand('insertHTML',false,plainHTML(text));update()}}
  catch(e){hint.value=String(e)}finally{scanning.value=false}
}
</script>
<template>
  <div class="quote-editor">
    <div v-if="!readonly" class="quote-editor-tools" role="toolbar" :aria-label="t('文字格式')">
      <select :aria-label="t('字体')" @change="format('fontName',($event.target as HTMLSelectElement).value)"><option disabled selected value="">{{t('字体')}}</option><option v-for="fontName in fonts" :key="fontName">{{fontName}}</option></select>
      <select :aria-label="t('字号')" @change="format('fontSize',($event.target as HTMLSelectElement).value)"><option disabled selected value="">{{t('字号')}}</option><option v-for="[sizeValue,label] in sizes" :key="sizeValue" :value="sizeValue">{{label}}</option></select>
      <select :aria-label="t('段落样式')" @change="format('formatBlock',($event.target as HTMLSelectElement).value)"><option disabled selected value="">{{t('段落样式')}}</option><option value="p">{{t('正文')}}</option><option v-for="n in 3" :key="n" :value="'h'+n">{{t('标题')}} {{n}}</option><option value="blockquote">{{t('引用')}}</option></select>
      <button type="button" :aria-label="t('加粗')" :title="t('加粗')" @mousedown.prevent @click="format('bold')"><b>B</b></button>
      <button type="button" :aria-label="t('斜体')" :title="t('斜体')" @mousedown.prevent @click="format('italic')"><i>I</i></button>
      <button type="button" :aria-label="t('下划线')" :title="t('下划线')" @mousedown.prevent @click="format('underline')"><u>U</u></button>
      <button type="button" :aria-label="t('删除线')" :title="t('删除线')" @mousedown.prevent @click="format('strikeThrough')"><s>S</s></button>
      <button type="button" :aria-label="t('上标')" :title="t('上标')" @mousedown.prevent @click="format('superscript')">x²</button>
      <button type="button" :aria-label="t('下标')" :title="t('下标')" @mousedown.prevent @click="format('subscript')">x₂</button>
      <label :title="t('文字颜色')">A<input type="color" value="#d96ba3" :aria-label="t('文字颜色')" @change="format('foreColor',($event.target as HTMLInputElement).value)"></label>
      <label :title="t('突出显示')">▧<input type="color" value="#f4ca79" :aria-label="t('突出显示')" @change="format('hiliteColor',($event.target as HTMLInputElement).value)"></label>
      <button v-for="[command,name,icon] in actions" :key="command" type="button" :title="t(name)" :aria-label="t(name)" @mousedown.prevent @click="format(command)"><component :is="icon" :size="14"/></button>
      <div class="quote-clear" @keydown.esc.stop="clearOpen=false">
        <button type="button" @mousedown.prevent @click="replaceAll(stripFormatting)">{{t('清除格式')}}</button>
        <button type="button" :aria-label="t('更多清除选项')" :aria-expanded="clearOpen" @mousedown.prevent @click="clearOpen=!clearOpen"><ChevronDown :size="13"/></button>
        <button v-if="clearOpen" type="button" class="quote-clear-menu" @mousedown.prevent @click="clearEmpty">{{t('清除空段落和空行')}}</button>
      </div>
      <button v-if="scan" type="button" :disabled="scanning" @mousedown.prevent @click="scanImage"><ScanText :size="15"/>{{t(scanning?'正在扫描…':'文字扫描')}}</button>
      <template v-if="cargoTools"><button type="button" @mousedown.prevent @click="density">{{t('算密度')}}</button><button type="button" @mousedown.prevent @click="appendText(' 最早方案')">{{t('最早')}}</button><button type="button" @mousedown.prevent @click="appendText(' 最便宜方案')">{{t('最便宜')}}</button></template>
      <select :aria-label="t('插入表情')" title="Emoji" value="" @change="format('insertText',($event.target as HTMLSelectElement).value);($event.target as HTMLSelectElement).value=''"><option disabled value="">😀</option><option v-for="emoji in emojis" :key="emoji">{{emoji}}</option></select>
      <button type="button" :aria-pressed="!!brush" :title="t(brush?'选择目标文字，再点格式刷':'选择源文字，再点格式刷')" @mousedown.prevent @click="paint">{{t('格式刷')}}</button>
      <small role="status">{{t(hint)}}</small>
    </div>
    <div ref="el" class="quote-rich" :contenteditable="readonly?'false':'true'" :aria-label="t(label)" :role="readonly?undefined:'textbox'" :aria-multiline="readonly?undefined:true" :style="{fontFamily:font,fontSize:size+'px',lineHeight:spacing,fontWeight:weight,fontStyle:slant}" spellcheck="false" dir="auto" @keydown="key" @input="update" @paste="paste" @click="activate" @pointerup="remember" @keyup="remember" @blur="remember" @dragover.prevent @drop.prevent="trackInsert($event.dataTransfer,false)"></div>
    <Teleport to="body"><div v-if="selectedAt" class="quote-selection-tools" role="toolbar" :aria-label="t('所选文字格式')" :style="{left:selectedAt.x+'px',top:selectedAt.y+'px'}" @mousedown.prevent><button v-for="[command,label,char] in [['bold','加粗','B'],['italic','斜体','I'],['underline','下划线','U']]" :key="command" type="button" :aria-label="t(label)" :title="t(label)" @click="format(command)">{{char}}</button><button type="button" :aria-pressed="!!brush" @click="paint">{{t('格式刷')}}</button></div><span v-if="suggestion" class="quote-inline-suggestion" aria-hidden="true" :style="{left:suggestion.x+'px',top:suggestion.y+'px',fontFamily:font,fontSize:size+'px'}">{{suggestion.value}}</span></Teleport>
  </div>
</template>
