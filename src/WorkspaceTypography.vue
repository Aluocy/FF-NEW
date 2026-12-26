<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { RotateCcw, Save } from 'lucide-vue-next';
import { useLocale } from './i18n';
import { fonts,replyCopyStyle,saveReplyCopyStyle } from './quote/typography';
import { defaultInputPreviewSize, defaultWorkspaceTypography, displayScaleBounds, inputSizeBounds, saveWorkspaceTypography, systemWorkspaceFont, workspaceTypography } from './workspaceTypography';

const { t }=useLocale();
const draft=ref(defaultWorkspaceTypography()), notice=ref(''), error=ref('');
const copy=ref(replyCopyStyle()),copySaved=ref(JSON.stringify(copy.value));
const modes=[['display','显示字体','阅读预览'],['input','输入字体','输入示例']] as const;
const sample='青岛 → 新德里 · Air freight · 135 KG';
const example=ref(sample);
const dirty=computed(()=>!workspaceTypography.value||JSON.stringify(draft.value)!==JSON.stringify(workspaceTypography.value)||JSON.stringify(copy.value)!==copySaved.value);

watch(workspaceTypography,value=>{
  draft.value=value?{display:{...value.display},input:{...value.input}}:defaultWorkspaceTypography();
},{immediate:true});
function editNumber(mode: 'display'|'input',event:Event){
  const field=event.target as HTMLInputElement;
  if(mode==='display')draft.value.display.scale=field.valueAsNumber;
  else draft.value.input.size=field.value===''?null:field.valueAsNumber;
}
function stepInput(delta:number){draft.value.input.size=Math.max(inputSizeBounds.min,Math.min(inputSizeBounds.max,(draft.value.input.size??defaultInputPreviewSize)+delta))}
function preview(font:string,size:number){return {fontFamily:font||systemWorkspaceFont,fontSize:size+'px'};}
function save(){
  notice.value='';error.value='';
  try{saveWorkspaceTypography(draft.value);saveReplyCopyStyle(copy.value);copySaved.value=JSON.stringify(copy.value);notice.value='平台字体设置已保存。';}
  catch{error.value='无法保存本机字体设置。';}
}
</script>

<template>
  <form class="typography-settings quote-panel" @submit.prevent="save">
    <div class="typography-panes">
      <fieldset v-for="[mode,label,exampleLabel] in modes" :key="mode" class="typography-pane">
        <legend>{{ t(label) }}</legend>
        <div class="typography-fields">
          <label class="field">{{ t('字体') }}<select v-model="draft[mode].font" :aria-label="t('字体')"><option value="">{{ t('系统默认') }}</option><option v-for="font in fonts" :key="font.value" :value="font.value">{{ t(font.name) }}</option></select></label>
          <label v-if="mode==='display'" class="field">{{ t('缩放比例') }}
            <span class="typography-number"><input :value="Number.isFinite(draft.display.scale)?draft.display.scale:''" type="number" :min="displayScaleBounds.min" :max="displayScaleBounds.max" step="1" required :aria-label="t('缩放比例（%）')" @input="editNumber(mode,$event)"><span aria-hidden="true">%</span></span>
          </label>
          <label v-else class="field">{{ t('字号') }}
            <span class="typography-number"><input class="input-size-custom" :value="draft.input.size??''" :placeholder="String(defaultInputPreviewSize)" type="number" :min="inputSizeBounds.min" :max="inputSizeBounds.max" step="1" :aria-label="t('字号（px）')" @input="editNumber(mode,$event)" @keydown.up.prevent="stepInput(1)" @keydown.down.prevent="stepInput(-1)"><button type="button" class="icon-btn" :aria-label="t('减小字号')" @click="stepInput(-1)">−</button><button type="button" class="icon-btn" :aria-label="t('增大字号')" @click="stepInput(1)">+</button><span aria-hidden="true">px</span></span>
          </label>
        </div>
        <p class="typography-preview-label">{{ t(exampleLabel) }}</p>
        <div v-if="mode==='display'" class="typography-sample" dir="auto">
          <strong :style="preview(draft.display.font,22*(draft.display.scale||100)/100)">{{ t('开发信工作台') }}</strong>
          <p :style="preview(draft.display.font,14*(draft.display.scale||100)/100)">{{ sample }}</p>
        </div>
        <textarea v-else v-model="example" class="typography-sample" :style="preview(draft.input.font,draft.input.size??defaultInputPreviewSize)" :aria-label="t(exampleLabel)" rows="2" dir="auto"/>
      </fieldset>
    </div>
    <fieldset class="typography-pane typography-copy"><legend>{{t('复制询盘回复到邮件')}}</legend><div class="typography-fields"><label class="field">{{t('字体')}}<select v-model="copy.font"><option value="Arial, sans-serif">Arial</option><option v-for="font in fonts" :key="font.value" :value="font.value">{{t(font.name)}}</option></select></label><label class="field">{{t('字号（磅）')}}<input v-model.number="copy.size" required type="number" min="6" max="28" step="0.5"></label></div><small>{{t('默认 10.5 磅，复制时不带底色。编辑器字号不影响这项设置。')}}</small></fieldset>
    <div class="typography-footer">
      <p v-if="error" role="alert">{{ t(error) }}</p><p v-else role="status">{{ t(notice) }}</p>
      <div class="typography-actions">
        <button type="button" class="btn subdued" @click="draft=defaultWorkspaceTypography();copy={font:'Arial, sans-serif',size:10.5}"><RotateCcw :size="14"/>{{ t('恢复默认样式') }}</button>
        <button class="btn primary" :disabled="!dirty"><Save :size="15"/>{{ t('保存设置') }}</button>
      </div>
    </div>
  </form>
</template>

<style scoped>
.typography-settings { container-type:inline-size; }
.typography-panes { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:13px; }
.typography-pane { min-width:0; margin:0; padding:10px 12px 12px; border:1px solid var(--ui-edge); border-top-color:var(--ui-lip); background:var(--ui-paper); border-radius:4px; box-shadow:var(--ui-bevel); }
.typography-pane legend { color:var(--ui-highlight); padding:0 6px; font-weight:650; }
.typography-fields { display:grid; grid-template-columns:minmax(0,1fr) minmax(104px,.7fr); gap:7px 10px; }
.typography-fields .field { margin:0; }
.typography-number { display:flex; align-items:center; gap:6px; }
.typography-number input { width:100%; min-width:0; }
.input-size-custom::-webkit-inner-spin-button, .input-size-custom::-webkit-outer-spin-button { appearance:none; margin:0; }
.typography-number > span { color:var(--muted); direction:ltr; }
.typography-preview-label { margin:10px 0 4px; color:var(--muted); font-size:calc(11px * var(--ui-type-scale,1)); }
.typography-sample { display:block; width:100%; min-height:84px; margin:0; padding:8px; border:1px solid var(--ui-edge); border-radius:3px; background:var(--ui-well); box-shadow:var(--ui-recess); color:#f4edf2; overflow-wrap:anywhere; }
.typography-sample p { margin-top:5px; }
textarea.typography-sample { resize:vertical; }
.typography-footer,.typography-actions { display:flex; align-items:center; flex-wrap:wrap; gap:10px; }
.typography-footer { margin-top:13px; }
.typography-copy { margin-top:12px; }
.typography-actions { margin-inline-start:auto; }
.typography-footer [role='status'] { color:var(--mint); }
.typography-footer [role='alert'] { color:var(--pink); }
@container (max-width:550px) { .typography-panes { grid-template-columns:minmax(0,1fr); } }
</style>
