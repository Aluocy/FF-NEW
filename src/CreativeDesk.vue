<script setup lang="ts">
import { onMounted, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { Clapperboard, Download, Film, FolderOpen, Upload } from 'lucide-vue-next';
import { useLocale } from './i18n';
const {t}=useLocale();
const props=defineProps<{image?:boolean}>();
const emit=defineEmits<{settings:[]}>();
const details=ref<{folder:string;ffmpeg:string|null}|null>(null);
const busy=ref(''), status=ref(''), error=ref('');
const zip=[{name:'ZIP',extensions:['zip']}];
async function run(action:string, fn:()=>Promise<void>){
  if(busy.value)return;
  busy.value=action;status.value='';error.value='';
  try{await fn();}catch(e){error.value=String(e);}finally{busy.value='';}
}
async function settings(ffmpegDir?:string){details.value=await invoke('creative_settings',{ffmpegDir});}
onMounted(()=>void run('settings',()=>settings()));
function openCanvas(){void run('open',async()=>{await invoke('creative_open',{image:!!props.image});status.value=props.image?'生图窗口已打开。':'制作画布已打开。';});}
function chooseFfmpeg(){void run('settings',async()=>{const path=await open({directory:true});if(typeof path==='string')await settings(path);});}
function transfer(importing:boolean){void run(importing?'import':'export',async()=>{
  const path=importing?await open({filters:zip}):await save({filters:zip,defaultPath:'Workbench-Creative.zip'});
  if(typeof path!=='string')return;
  await invoke(importing?'creative_import':'creative_export',{path});
  status.value=importing?'作品、素材和任务记录已恢复。':'作图与视频备份已保存。';
});}
</script>

<template>
  <section class="creative-home" aria-labelledby="creative-title">
    <header class="settings-title"><p class="eyebrow"><span></span> CREATIVE STUDIO</p><h1 id="creative-title">{{t(image?'生图工作台':'视频工作台')}}</h1><p>{{t(image?'从提示词生成图片、编辑参考图、局部重绘、扩图和导出 PNG。':'在一张制作画布里管理参考图、分镜、生成候选和导出成片。')}}</p></header>
    <section class="settings-card">
      <div class="set-head"><div class="set-icon"><Clapperboard :size="21"/></div><div><h2>{{t(image?'图像创作':'制作画布')}}</h2><p>{{t('生图和视频 API Key 在主工作台的连接与设置里配置。')}}</p></div></div>
      <p v-if="busy" role="status" class="notice">{{t(busy==='open'?'正在启动作品库与任务服务…':'正在处理，请稍候…')}}</p>
      <p v-if="error" role="alert" class="inline-error">{{error}}</p><p v-if="status" role="status" class="notice">{{t(status)}}</p>
      <div class="creative-actions"><button class="btn primary" :disabled="!!busy" @click="openCanvas"><Film :size="16"/>{{t(image?'打开生图工作台':'打开制作画布')}}</button><button class="btn subdued" type="button" @click="emit('settings')">{{t('前往创作模型设置')}}</button></div>
    </section>
    <section class="settings-card">
      <div class="set-head"><div class="set-icon"><FolderOpen :size="20"/></div><div><h2>{{t('作品库与迁移')}}</h2><p>{{t('先保存并关闭生图和视频窗口，再备份或导入。已有作品库不会被覆盖。')}}</p></div></div>
      <dl v-if="details"><div><dt>{{t('数据保存位置')}}</dt><dd class="creative-path">{{details.folder}}</dd></div><div><dt>FFmpeg / FFprobe</dt><dd class="creative-path">{{details.ffmpeg||t('未配置：导入视频、配音检查和成片需要 FFmpeg。')}}</dd></div></dl>
      <div class="creative-actions">
        <button class="btn subdued" :disabled="!!busy" @click="transfer(false)"><Download :size="15"/>{{t('备份作品与素材')}}</button>
        <button class="btn subdued" :disabled="!!busy" @click="transfer(true)"><Upload :size="15"/>{{t('导入作品备份')}}</button>
        <button class="btn subdued" :disabled="!!busy" @click="chooseFfmpeg"><FolderOpen :size="15"/>{{t('选择 FFmpeg 文件夹')}}</button>
      </div>
    </section>
  </section>
</template>

<style scoped>
.creative-actions{display:flex;gap:10px;flex-wrap:wrap;margin-block-start:12px}
.creative-path{overflow-wrap:anywhere}
</style>
