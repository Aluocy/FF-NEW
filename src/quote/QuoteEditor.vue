<script setup lang="ts">
import {computed,onMounted,ref,watch} from 'vue';
import {blockFromHTML,cleanHTML,plainHTML,type Block} from './model';
const props=withDefaults(defineProps<{modelValue:Block;readonly?:boolean;font?:string;size?:number;spacing?:number;label?:string}>(),{readonly:false,size:14,spacing:1.7,label:'内容编辑器'});
const emit=defineEmits<{ 'update:modelValue':[value:Block] }>();
const el=ref<HTMLDivElement|null>(null),hint=ref('');
const safe=computed(()=>cleanHTML(props.modelValue?.html||plainHTML(props.modelValue?.text||'')));
function sync(){if(el.value&&document.activeElement!==el.value)el.value.innerHTML=safe.value}
watch(safe,sync);onMounted(sync);
function update(){if(el.value)emit('update:modelValue',blockFromHTML(el.value.innerHTML))}
function paste(e:ClipboardEvent){if(props.readonly)return;e.preventDefault();const html=e.clipboardData?.getData('text/html'),text=e.clipboardData?.getData('text/plain')||'';const safe=html?cleanHTML(html):plainHTML(text);document.execCommand('insertHTML',false,safe);update();hint.value=html?'已统一字体与表格格式':'已按段落粘贴';setTimeout(()=>hint.value='',1800)}
function format(command:string){if(props.readonly)return;el.value?.focus();document.execCommand(command);update()}
</script>
<template><div class="quote-editor"><div v-if="!readonly" class="quote-editor-tools"><span>{{label}}</span><button type="button" aria-label="加粗" @mousedown.prevent @click="format('bold')"><b>B</b></button><button type="button" aria-label="斜体" @mousedown.prevent @click="format('italic')"><i>I</i></button><button type="button" @mousedown.prevent @click="format('insertUnorderedList')">列表</button><button type="button" @mousedown.prevent @click="format('removeFormat')">清除格式</button><small role="status">{{hint}}</small></div><div ref="el" class="quote-rich" :contenteditable="readonly?'false':'true'" :aria-label="label" :role="readonly?undefined:'textbox'" :aria-multiline="readonly?undefined:true" :style="{fontFamily:font,fontSize:size+'px',lineHeight:spacing}" spellcheck="false" @input="update" @paste="paste" @blur="sync"></div></div></template>
