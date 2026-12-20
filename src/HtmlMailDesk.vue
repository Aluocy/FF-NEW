<script setup lang="ts">
import { computed, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { ArrowDownToLine, Copy, Plus, Save, X } from 'lucide-vue-next';
import { useLocale } from './i18n';
import { blankMail, mailDesigns, mailLink, renderMail, type MailDesign, type MailDraft } from './htmlMail';

const props=defineProps<{initial?:{subject:string;body:string}}>();
const emit=defineEmits<{close:[]}>();
const {t}=useLocale();
const templateKey='chimon.desktop.html-mail-template';
type Template=Omit<MailDraft,'subject'|'body'>;
function savedTemplate():{design:MailDesign;fields:Template|undefined} {
  try{
    const value=JSON.parse(localStorage.getItem(templateKey)||'null');
    if(value&&Object.hasOwn(mailDesigns,value.design)&&value.fields){
      const fill=(x:unknown,max:number)=>typeof x==='string'?x.slice(0,max):'';
      const f=value.fields;
      return {design:value.design,fields:{brand:fill(f.brand,90),preheader:fill(f.preheader,150),label:fill(f.label,70),url:fill(f.url,2048),
        secondaryLabel:fill(f.secondaryLabel,70),secondaryUrl:fill(f.secondaryUrl,2048),cards:Array.isArray(f.cards)?f.cards.slice(0,6).map((card:{title?:unknown;text?:unknown}|null)=>({title:fill(card?.title,100),text:fill(card?.text,1400)})):[]}};
    }
  }catch{/* default */}
  return {design:'rose',fields:undefined};
}
const initial=savedTemplate();
const design=ref<MailDesign>(initial.design);
const draft=ref({...blankMail(),...initial.fields,...props.initial});
const error=ref(''), notice=ref(''), saving=ref(false);
const validLinks=computed(()=> [[draft.value.label,draft.value.url],[draft.value.secondaryLabel,draft.value.secondaryUrl]]
  .every(([label,url])=>(!label.trim()&&!url.trim())||!!(label.trim()&&mailLink(url))));
const ready=computed(()=>!!(draft.value.subject.trim()&&draft.value.body.trim()&&validLinks.value));
const rendered=computed(()=>renderMail(draft.value,design.value));
function addCard(){if(draft.value.cards.length<6)draft.value.cards.push({title:'',text:''});}
function saveTemplate(){
  if(!validLinks.value)return;
  const {subject:_,body:__,...fields}=draft.value;
  error.value='';notice.value='';
  try{localStorage.setItem(templateKey,JSON.stringify({design:design.value,fields}));notice.value='HTML 模板已保存到本机。';}
  catch{error.value='无法保存 HTML 模板。';}
}
async function copy(){
  if(!ready.value||saving.value)return;
  error.value='';notice.value='';
  try{
    const {fragment,plain}=rendered.value;
    await navigator.clipboard.write([new ClipboardItem({'text/html':new Blob([fragment],{type:'text/html'}),'text/plain':new Blob([plain],{type:'text/plain'})})]);
    notice.value='已复制 HTML，可粘贴到邮件正文。';
  }catch{error.value='无法复制富文本，可改用另存 HTML。';}
}
async function saveHtml(){
  if(!ready.value||saving.value)return;
  saving.value=true;error.value='';notice.value='';
  try{
    const name=draft.value.subject.replace(/[^\p{L}\p{N}_-]+/gu,'_').slice(0,70)||'outreach';
    const path=await save({title:t('选择保存位置'),defaultPath:name+'.html',filters:[{name:'HTML',extensions:['html']}]});
    if(typeof path!=='string')return;
    await invoke('save_outreach_html',{path:/\.html$/i.test(path)?path:path+'.html',html:rendered.value.html});
    notice.value='HTML 已保存。';
  }catch(e){error.value=String(e);}finally{saving.value=false;}
}
</script>

<template>
  <div class="veil html-mail-veil" @click.self="emit('close')">
    <section class="modal html-mail-modal" role="dialog" aria-modal="true" :aria-label="t('HTML 邮件模板')" @keydown.esc.stop="emit('close')">
      <div class="modal-head"><div><p class="eyebrow"><span/>CHIMON / MAIL</p><h2>{{ t('HTML 邮件模板') }}</h2></div><button type="button" class="icon-btn" :aria-label="t('关闭')" @click="emit('close')"><X :size="18"/></button></div>
      <p>{{ t('用卡片和链接按钮排版开发信。需要填写表单或其他互动时，按钮可链接到网页。') }}</p>
      <div class="html-mail-layout">
        <div class="html-mail-fields">
          <div class="html-mail-pair">
            <label class="field">{{ t('版式') }}<select v-model="design"><option v-for="(item,key) in mailDesigns" :key="key" :value="key">{{ t(item.label) }}</option></select></label>
            <label class="field">{{ t('品牌抬头') }}<input v-model="draft.brand" maxlength="90"></label>
          </div>
          <label class="field">{{ t('开发信标题') }}<input v-model="draft.subject" maxlength="220"></label>
          <label class="field">{{ t('邮件摘要（选填）') }}<input v-model="draft.preheader" maxlength="150"></label>
          <label class="field">{{ t('开发信正文') }}<textarea v-model="draft.body" rows="6" maxlength="14000"/></label>
          <fieldset v-for="(card,i) in draft.cards" :key="i" class="html-mail-card">
            <legend>{{ t('内容卡片') }} {{ i+1 }}</legend>
            <label class="field">{{ t('卡片标题') }}<input v-model="card.title" maxlength="100"></label>
            <label class="field">{{ t('卡片内容') }}<textarea v-model="card.text" rows="3" maxlength="1400"/></label>
            <button type="button" class="text-btn" @click="draft.cards.splice(i,1)">{{ t('移除卡片') }}</button>
          </fieldset>
          <button type="button" class="btn subdued" :disabled="draft.cards.length>=6" @click="addCard"><Plus :size="15"/>{{ t('添加内容卡片') }}</button>
          <div class="html-mail-pair">
            <label class="field">{{ t('按钮文字') }}<input v-model="draft.label" maxlength="70"></label>
            <label class="field">{{ t('按钮链接') }}<input v-model="draft.url" type="url" placeholder="https://…" dir="ltr" maxlength="2048"></label>
            <label class="field">{{ t('辅助链接文字') }}<input v-model="draft.secondaryLabel" maxlength="70"></label>
            <label class="field">{{ t('辅助链接') }}<input v-model="draft.secondaryUrl" type="url" placeholder="https://…" dir="ltr" maxlength="2048"></label>
          </div>
          <p v-if="!validLinks" class="quote-muted">{{ t('添加链接时，请同时填写文字和有效的 HTTPS 地址。') }}</p>
        </div>
        <div class="html-mail-preview"><h3>{{ t('邮件预览') }}</h3><iframe :title="t('邮件预览')" sandbox="" :srcdoc="rendered.html"/></div>
      </div>
      <div v-if="error" class="inline-error" role="alert">{{ t(error) }}</div><p v-if="notice" role="status">{{ t(notice) }}</p>
      <div class="modal-actions">
        <button type="button" class="btn subdued" :disabled="!validLinks||saving" @click="saveTemplate"><Save :size="15"/>{{ t('保存为常用模板') }}</button>
        <button type="button" class="btn subdued" :disabled="!ready||saving" @click="copy"><Copy :size="15"/>{{ t('复制富文本') }}</button>
        <button type="button" class="btn primary" :disabled="!ready||saving" @click="saveHtml"><ArrowDownToLine :size="15"/>{{ t('另存 HTML') }}</button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.html-mail-veil { z-index:28; }
.html-mail-modal { width:min(100%,1040px); }
.html-mail-layout { display:grid; grid-template-columns:minmax(0,1fr) minmax(0,1.15fr); gap:16px; align-items:start; }
.html-mail-pair { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:0 9px; }
.html-mail-card { min-width:0; margin:10px 0; padding:7px 10px; background:var(--ui-well); border:1px solid var(--ui-edge); }
.html-mail-card legend { padding-inline:4px; color:var(--pink); }
.html-mail-preview { display:grid; gap:8px; padding:8px; background:var(--ui-well); border:1px solid var(--ui-edge); }
.html-mail-preview iframe { display:block; width:100%; height:min(58vh,570px); border:0; background:#fcf4f4; }
@media(max-width:760px) { .html-mail-layout { grid-template-columns:minmax(0,1fr); } }
</style>
