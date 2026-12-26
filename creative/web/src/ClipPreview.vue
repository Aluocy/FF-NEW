<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue';

type Clip = { id:string; title:string; duration:number; visual?:string; videoPrompt?:string; imageAssetId?:string };
type Job = { id:string; type:string; state:string; error?:string; preview?:{ shotId?:string; title?:string; planId?:string; segmentIndices?:number[] }; result?:{ assetId?:string; shots?:Clip[] } };
const props=defineProps<{
  episodeId:string; revision:number; shots:Clip[]; jobs:Job[]; busy:boolean; dirty:boolean;
  request:(url:string,method?:string,data?:unknown)=>Promise<any>;
  save:()=>Promise<unknown>; refresh:()=>Promise<unknown>;
}>();
const emit=defineEmits<{ openJobs:[] }>();
const source=ref('shots');
const planId=ref('');
const pendingPlan=ref('');
const parts=ref<string[]>([]);
const segmentRevision=ref(0);
const chosenParts=ref<number[]>([]);
const chosenShots=ref<string[]>([]);
const seconds=ref(5);
const videoMode=ref('first_frame');
const working=ref(false);
const notice=ref('');
const error=ref('');
const base=computed(()=>'/episodes/'+props.episodeId+'/preview');
const plans=computed(()=>props.jobs.filter(j=>j.type==='preview_storyboard'));
const readyPlans=computed(()=>plans.value.filter(j=>j.state==='succeeded'&&j.result?.shots?.length));
const currentPlan=computed(()=>plans.value.find(j=>j.id===pendingPlan.value));
const currentShots=computed(()=>source.value==='shots'?props.shots:readyPlans.value.find(j=>j.id===planId.value)?.result?.shots||[]);
const clipJobs=computed(()=>props.jobs.filter(j=>j.type==='preview_video'||j.type==='preview_image'));
const disabled=computed(()=>working.value||props.busy);
const states:Record<string,string>={queued:'排队中',running:'生成中',waiting_remote:'等候视频模型',succeeded:'已完成',failed:'失败',submission_unknown:'需核对上游',interrupted:'已中断',cancelled:'已取消'};
const status=(j:Job)=>states[j.state]||j.state;
const partLabel=(j:Job)=>(j.preview?.segmentIndices||[]).map(i=>i+1).join('、');
const frame=(shot:Clip)=>clipJobs.value.find(j=>j.type==='preview_image'&&j.state==='succeeded'&&j.preview?.shotId===shot.id)?.result?.assetId || shot.imageAssetId;
const media=(id:string)=>'/media/'+id;
watch([source,planId],()=>{chosenShots.value=[]});
watch(currentPlan,j=>{
  if(j?.state==='succeeded'&&j.result?.shots?.length){planId.value=j.id;source.value='plan';pendingPlan.value='';notice.value='试片分镜完成，勾选镜头后再提交视频。'}
});
watch(()=>props.revision,()=>{if(!working.value)void run(loadSegments);});
async function run(fn:()=>Promise<unknown>){
  if(working.value)return;
  working.value=true;error.value='';notice.value='';
  try{await fn()}catch(e){error.value=e instanceof Error?e.message:String(e)}finally{working.value=false}
}
async function loadSegments(){
  const data=await props.request(base.value);
  if(JSON.stringify(data.segments)!==JSON.stringify(parts.value))chosenParts.value=[];
  parts.value=data.segments;segmentRevision.value=data.revision;
}
async function saved(){if(props.dirty)await props.save();}
async function makePlan(){await run(async()=>{
  await saved();await loadSegments();
  if(!chosenParts.value.length)throw Error('剧本段落已更新，请重新勾选。');
  const r=await props.request(base.value,'POST',{action:'plan',revision:segmentRevision.value,segmentIndices:chosenParts.value,seconds:seconds.value});
  pendingPlan.value=r.jobs[0].id;
  await props.refresh();notice.value='只为所选剧本段落生成试片分镜。';
});}
async function makeClips(action:'image'|'video'){await run(async()=>{
  await saved();await loadSegments();
  const r=await props.request(base.value,'POST',{action,revision:segmentRevision.value,shotIds:chosenShots.value,planId:source.value==='plan'?planId.value:null,videoMode:videoMode.value});
  await props.refresh();notice.value=action==='video'?'已提交 '+r.jobs.length+' 个视频片段，完成后在下方播放或下载。':'已提交 '+r.jobs.length+' 张试片首帧。';
});}
onMounted(()=>void run(loadSegments));
</script>

<template>
  <div class="clip-preview">
    <p class="hint">每次可选 1–3 段或 1–3 镜。试片单独生成，每镜一个 MP4，正式分镜和成片不受影响。</p>
    <nav class="clip-tabs" aria-label="试片来源">
      <button class="subtle small" :aria-pressed="source==='shots'" @click="source='shots'">正式分镜</button>
      <button class="subtle small" :aria-pressed="source==='script'" @click="source='script'">剧本选段</button>
      <button v-if="readyPlans.length" class="subtle small" :aria-pressed="source==='plan'" @click="planId ||= readyPlans[0].id;source='plan'">临时分镜</button>
    </nav>
    <p v-if="error" class="clip-error" role="alert">{{error}}</p>
    <p v-if="notice" class="clip-notice" role="status">{{notice}}</p>
    <template v-if="source==='script'">
      <p class="hint">剧本按空行分段；只有一段时再按换行或句末标点切分。</p>
      <button v-if="dirty" class="subtle small" :disabled="disabled" @click="run(async()=>{await saved();await loadSegments()})">保存并刷新段落</button>
      <p v-if="!parts.length" class="hint">先在「剧本与分镜」保存剧本，或采用编剧生成的剧本。</p>
      <div class="clip-choices">
        <label v-for="(text,i) in parts" :key="i" class="clip-choice">
          <input v-model="chosenParts" type="checkbox" :value="i" :disabled="disabled||(!chosenParts.includes(i)&&chosenParts.length>=3)">
          <span><strong>第 {{i+1}} 段</strong><span class="clip-text">{{text}}</span></span>
        </label>
      </div>
      <label>临时分镜每镜时长（秒）<input v-model.number="seconds" type="number" min="0.2" max="60" step="0.1"></label>
      <p class="hint">请输入视频模型支持的时长。此步只调用文本模型生成临时分镜。</p>
      <button class="primary wide" :disabled="disabled||dirty||!chosenParts.length||['queued','running'].includes(currentPlan?.state||'')" @click="makePlan">生成所选段落的试片分镜</button>
      <p v-if="currentPlan" class="hint">试片分镜：{{status(currentPlan)}} <template v-if="currentPlan.error">· {{currentPlan.error}}</template></p>
    </template>
    <template v-else>
      <label v-if="source==='plan'">临时分镜批次
        <select v-model="planId"><option v-for="p in readyPlans" :key="p.id" :value="p.id">剧本第 {{partLabel(p)}} 段 · {{p.result?.shots?.length}} 镜 · {{p.id.slice(0,6)}}</option></select>
      </label>
      <p v-if="!currentShots.length" class="hint">采用正式分镜后在这里选镜头，或切换到「剧本选段」试制。</p>
      <div class="clip-choices">
        <label v-for="(shot,i) in currentShots" :key="shot.id" class="clip-choice">
          <input v-model="chosenShots" type="checkbox" :value="shot.id" :disabled="disabled||(!chosenShots.includes(shot.id)&&chosenShots.length>=3)">
          <span><strong>{{i+1}}. {{shot.title||'镜头'}} · {{shot.duration}} 秒</strong><span class="clip-text">{{shot.videoPrompt||shot.visual||'缺少视频提示词'}}</span><small>{{frame(shot)?'已有首帧':'暂无首帧'}}</small></span>
          <img v-if="frame(shot)" :src="media(frame(shot)!)" alt="镜头首帧" loading="lazy">
        </label>
      </div>
      <template v-if="currentShots.length">
        <label>视频生成方式<select v-model="videoMode"><option value="first_frame">使用首帧</option><option value="text">直接文生视频（需模型支持）</option></select></label>
        <div class="button-row">
          <button class="subtle" :disabled="disabled||!chosenShots.length" @click="makeClips('image')">生成试片首帧</button>
          <button class="primary" :disabled="disabled||!chosenShots.length" @click="makeClips('video')">生成 {{chosenShots.length}} 个视频片段</button>
        </div>
      </template>
    </template>
    <section v-if="clipJobs.length" class="clip-results">
      <h3>试片记录</h3>
      <article v-for="job in clipJobs.slice(0,30)" :key="job.id" class="job-card">
        <div><strong>{{job.preview?.title||'镜头'}} · {{job.type==='preview_video'?'视频':'首帧'}}</strong><span :class="['job-state',job.state]">{{status(job)}}</span></div>
        <p v-if="job.error" class="job-error">{{job.error}}</p>
        <template v-if="job.type==='preview_video'&&job.result?.assetId">
          <video :src="media(job.result.assetId)" controls preload="none"></video>
          <a class="subtle small" :href="media(job.result.assetId)+'?download'">下载 MP4</a>
        </template>
      </article>
    </section>
    <button class="subtle small" @click="emit('openJobs')">查看全部任务</button>
  </div>
</template>

<style scoped>
.clip-tabs { display:flex; flex-wrap:wrap; gap:7px; margin:0 0 14px; }
.clip-tabs [aria-pressed="true"] { border-color:var(--accent); color:var(--accent); }
.clip-choices { display:grid; gap:7px; max-height:300px; overflow:auto; }
.clip-choice { display:flex; flex-direction:row; align-items:flex-start; gap:9px; margin:0; padding:10px; border:1px solid var(--border); border-radius:8px; }
.clip-choice > span { flex:1; min-width:0; }
.clip-choice strong { display:block; color:#e5e5ed; }
.clip-text { display:block; white-space:pre-wrap; overflow-wrap:anywhere; margin-top:4px; line-height:1.5; }
.clip-choice small { display:block; margin-top:5px; color:var(--accent); }
.clip-choice img { width:36px; height:48px; object-fit:cover; border-radius:4px; }
.clip-error,.clip-notice { margin:12px 0; line-height:1.6; overflow-wrap:anywhere; }
.clip-error { color:#f2b4a1; }
.clip-notice { color:var(--accent); }
.clip-results { margin:20px 0 10px; }
.clip-results video { display:block; width:100%; max-height:220px; margin:8px 0; background:#111; border-radius:6px; }
.clip-preview > button:last-child { margin-top:12px; }
</style>
