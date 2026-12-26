<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { Brush, Download, Eraser, ImagePlus, RotateCcw, Sparkles, Star, Undo2, Upload } from 'lucide-vue-next';
import './image-studio.css';

type Asset = {id:string; width:number; height:number; kind:string; createdAt:string; prompt?:string; favorite?:boolean; parentId?:string};
type Job = {id:string; state:string; error?:string; prompt:string; createdAt:string; result?:{assetId?:string}};
type Mode = 'generate'|'edit'|'inpaint'|'outpaint';
type Command={x:number;y:number;previous?:{x:number;y:number};erase:boolean;radius:number};
const modes: {id:Mode; name:string; description:string}[]=[
  {id:'generate',name:'文生图',description:'用提示词创建新图。'},
  {id:'edit',name:'参考图编辑',description:'选择最多 4 张参考图，描述要生成或改变的内容。'},
  {id:'inpaint',name:'局部重绘',description:'涂出要修改的位置；选区之外保留原像素。'},
  {id:'outpaint',name:'扩图',description:'把原图放在画布中央，只生成周围的新区域。'},
];
const mode=ref<Mode>('generate'), prompt=ref(''), size=ref('1024x1024'), quality=ref('auto'), quantity=ref(1);
const assets=ref<Asset[]>([]), jobs=ref<Job[]>([]), refs=ref<Asset[]>([]);
const active=ref<Asset|null>(null), preview=ref<Asset|null>(null), showOriginal=ref(false);
const busy=ref(false), configured=ref(false), canEdit=ref(false), error=ref(''), notice=ref('');
const paint=ref<HTMLCanvasElement|null>(null), uploadInput=ref<HTMLInputElement|null>(null);
const brush=ref(48), erase=ref(false), zoom=ref(100), showFavorites=ref(false), expansion=ref('all'), margin=ref(16);
const localTools=ref(false), crop=ref('original'), outputWidth=ref(1024);
const strokes=ref<Command[][]>([]);
let current:Command[]|null=null, last:{x:number;y:number}|null=null, polling:ReturnType<typeof setInterval>|undefined;
const activeJob=ref(''), jobsPending=computed(()=>jobs.value.filter(j=>['queued','running'].includes(j.state)).length);
const history=computed(()=>assets.value.filter(a=>!showFavorites.value||a.favorite));
const source=computed(()=>refs.value[0]);
const displayed=computed(()=>showOriginal.value && preview.value?.parentId ? assets.value.find(a=>a.id===preview.value?.parentId)||preview.value : preview.value);
const editing=computed(()=>mode.value==='inpaint');
const media=(asset:Asset)=>'/media/'+encodeURIComponent(asset.id);
const states:Record<string,string>={queued:'排队中',running:'生成中',succeeded:'已完成',failed:'失败',cancelled:'已取消',interrupted:'已暂停',submission_unknown:'提交状态未知'};
const formatTime=(s:string)=>new Date(s).toLocaleString(undefined,{dateStyle:'short',timeStyle:'short'});
async function api<T>(path:string,method='GET',body?:unknown):Promise<T>{
  const binary=body instanceof Blob;
  const res=await fetch('/api/image-studio'+path,{method,headers:{'X-Workbench-Request':'1',...(body!==undefined?{'Content-Type':binary?'image/png':'application/json'}:{})},body:body!==undefined?(binary?body:JSON.stringify(body)):undefined});
  const data=await res.json();if(!res.ok)throw Error(data.error||'创作服务没有响应');return data as T;
}
async function refresh(){
  const data=await api<{assets:Asset[];jobs:Job[];configured:boolean;canEdit:boolean}>('');
  assets.value=data.assets;jobs.value=data.jobs;configured.value=data.configured;canEdit.value=data.canEdit;
  if(activeJob.value){const job=jobs.value.find(j=>j.id===activeJob.value);if(job?.state==='succeeded'){
    const result=assets.value.find(a=>a.id===job.result?.assetId);if(result){if(mode.value==='inpaint'||mode.value==='outpaint')mode.value='edit';pick(result);}notice.value='图片已保存到本机历史。';activeJob.value='';
  }else if(job&&!['queued','running'].includes(job.state)){error.value=job.error||states[job.state]||job.state;activeJob.value='';}}
}
async function action(work:()=>Promise<void>){if(busy.value)return;busy.value=true;error.value='';notice.value='';try{await work();}catch(e){error.value=e instanceof Error?e.message:String(e);}finally{busy.value=false;}}
onMounted(()=>{void action(refresh);polling=setInterval(()=>{if(!busy.value&&!document.hidden)void refresh().catch(()=>{});},2400);});
onUnmounted(()=>{if(polling)clearInterval(polling);});
function pick(asset:Asset){active.value=asset;preview.value=asset;showOriginal.value=false;}
function use(asset:Asset){
  if(mode.value==='generate')mode.value='edit';
  if(mode.value==='edit') {if(!refs.value.some(r=>r.id===asset.id)&&refs.value.length<4)refs.value=[...refs.value,asset];}
  else refs.value=[asset];
  pick(asset);
}
function setMode(next:Mode){mode.value=next;if(next!=='edit')refs.value=refs.value.slice(0,1);if(next==='inpaint'||next==='outpaint'){if(!source.value&&active.value)refs.value=[active.value];}error.value='';}
function clearSelection(){strokes.value=[];current=null;last=null;draw();}
watch([mode,()=>source.value?.id],()=>{clearSelection();void nextTick(()=>draw());});
function point(e:PointerEvent){const surface=paint.value;if(!surface)return null;const b=surface.getBoundingClientRect();if(!b.width||!b.height)return null;return {x:(e.clientX-b.left)*surface.width/b.width,y:(e.clientY-b.top)*surface.height/b.height};}
function line(context:CanvasRenderingContext2D, command:Command){
  context.globalCompositeOperation=command.erase?'destination-out':'source-over';context.fillStyle=context.strokeStyle='#ff4f8b';context.lineCap='round';context.lineJoin='round';context.lineWidth=command.radius;
  if(command.previous){context.beginPath();context.moveTo(command.previous.x,command.previous.y);context.lineTo(command.x,command.y);context.stroke();}
  else{context.beginPath();context.arc(command.x,command.y,command.radius/2,0,Math.PI*2);context.fill();}
}
function draw(){const surface=paint.value, c=surface?.getContext('2d');if(!surface||!c)return;c.clearRect(0,0,surface.width,surface.height);for(const s of strokes.value)for(const command of s)line(c,command);if(current)for(const command of current)line(c,command);}
function down(e:PointerEvent){if(e.button!==0||busy.value||current)return;const p=point(e);if(!p)return;paint.value?.setPointerCapture(e.pointerId);last=p;current=[{...p,erase:erase.value,radius:brush.value}];draw();}
function move(e:PointerEvent){if(!current)return;const p=point(e);if(!p)return;const command={...p,previous:last||undefined,erase:erase.value,radius:brush.value};current.push(command);last=p;const c=paint.value?.getContext('2d');if(c)line(c,command);}
function up(){if(current&&current.length)strokes.value.push(current);current=null;last=null;}
function undo(){strokes.value.pop();draw();}
function onShortcut(e:KeyboardEvent){if(editing.value&&(e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'&&!(e.target instanceof HTMLElement&&e.target.closest('input,textarea,select'))){e.preventDefault();undo();}}
onMounted(()=>window.addEventListener('keydown',onShortcut));onUnmounted(()=>window.removeEventListener('keydown',onShortcut));
const makeCanvas=(width:number,height:number)=>{const canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;return canvas;};
const png=(canvas:HTMLCanvasElement)=>new Promise<Blob>((resolve,reject)=>canvas.toBlob(b=>b?resolve(b):reject(Error('无法编码 PNG')), 'image/png'));
async function fileBlob(file:File){
  if(file.size>24*1024*1024)throw Error('原图超过 24 MB');
  const bitmap=await createImageBitmap(file).catch(()=>{throw Error('无法打开图片，请使用 PNG、JPEG 或 WebP');});
  try{const scale=Math.min(1,3072/Math.max(bitmap.width,bitmap.height));const canvas=makeCanvas(Math.max(1,Math.round(bitmap.width*scale)),Math.max(1,Math.round(bitmap.height*scale)));canvas.getContext('2d')!.drawImage(bitmap,0,0,canvas.width,canvas.height);return await png(canvas);}finally{bitmap.close();}
}
async function importFiles(files:FileList|null){const incoming=Array.from(files||[]);if(!incoming.length)return;await action(async()=>{for(const file of incoming.slice(0,mode.value==='edit'?Math.max(1,4-refs.value.length):1)){const asset=await api<Asset>('/upload?kind=source','POST',await fileBlob(file));if(mode.value==='generate')mode.value='edit';if(mode.value==='edit'&&refs.value.length===4)refs.value=refs.value.slice(0,3);use(asset);}await refresh();});}
function chooseFiles(e:Event){const target=e.target as HTMLInputElement;void importFiles(target.files);target.value='';}
async function makeMask(){
  const surface=paint.value;if(!surface||!source.value)throw Error('请先选择底图');
  const c=surface.getContext('2d')!, mask=makeCanvas(surface.width,surface.height), ctx=mask.getContext('2d')!;
  const rgba=c.getImageData(0,0,surface.width,surface.height).data;
  const data=ctx.createImageData(mask.width,mask.height);let marked=false;
  for(let i=3;i<rgba.length;i+=4){data.data[i]=255-rgba[i];if(rgba[i]===255)marked=true;}
  if(!marked)throw Error('请先用画笔圈出修改区域');
  ctx.putImageData(data,0,0);return png(mask);
}
async function expanded(base:Asset){
  const image=await createImageBitmap(await (await fetch(media(base))).blob());
  try{
    const dx=Math.round(base.width*margin.value/100),dy=Math.round(base.height*margin.value/100);
    const horizontal=expansion.value!=='vertical',vertical=expansion.value!=='horizontal';
    const x=horizontal?Math.max(1,dx):0,y=vertical?Math.max(1,dy):0;
    const factor=Math.min(1,3072/Math.max(base.width+2*x,base.height+2*y));
    const offX=Math.round(x*factor),offY=Math.round(y*factor),w=Math.round(base.width*factor),h=Math.round(base.height*factor);
    const canvas=makeCanvas(w+2*offX,h+2*offY),mask=makeCanvas(canvas.width,canvas.height),ctx=mask.getContext('2d')!;
    canvas.getContext('2d')!.drawImage(image,offX,offY,w,h);
    ctx.fillStyle='#000';ctx.fillRect(offX,offY,w,h);
    return {image:await png(canvas),mask:await png(mask)};
  }finally{image.close();}
}
function submit(){void action(async()=>{
  await refresh();if(!configured.value)throw Error('请到主窗口「连接与设置 → 创作模型」配置生图 API Key。');
  if(!prompt.value.trim())throw Error('请填写提示词');
  if(mode.value!=='generate'&&(!canEdit.value||!source.value))throw Error(!canEdit.value?'当前模型配置没有启用图片编辑。':'请先选择一张参考图。');
  let ids=mode.value==='generate'?[]:refs.value.map(r=>r.id), maskId='';
  if(mode.value==='inpaint'){ids=ids.slice(0,1);maskId=(await api<Asset>('/upload?kind=mask','POST',await makeMask())).id;}
  if(mode.value==='outpaint'&&source.value){const expandedResult=await expanded(source.value);ids=[(await api<Asset>('/upload?kind=source','POST',expandedResult.image)).id];maskId=(await api<Asset>('/upload?kind=mask','POST',expandedResult.mask)).id;}
  const count=mode.value==='generate'||mode.value==='edit'?quantity.value:1;
  for(let i=0;i<count;i++){
    const job=await api<Job>('','POST',{mode:mode.value,prompt:prompt.value.trim(),size:editing.value||mode.value==='outpaint'?'auto':size.value,quality:quality.value,references:ids,maskId});
    activeJob.value=job.id;
  }
  notice.value=count+' 条任务已加入队列，可以继续浏览素材。';await refresh();
});}
function editSize(){void action(async()=>{
  const selected=preview.value;if(!selected)return;
  const bitmap=await createImageBitmap(await (await fetch(media(selected))).blob());
  try{
    const ratio=({'1:1':1,'3:2':1.5,'2:3':2/3,'16:9':16/9,'9:16':9/16} as Record<string,number>)[crop.value]||bitmap.width/bitmap.height;
    const srcW=Math.min(bitmap.width,bitmap.height*ratio),srcH=srcW/ratio;
    const width=Math.max(1,Math.min(3072,Math.round(Number(outputWidth.value)||1024),Math.floor(3072*ratio)));
    const canvas=makeCanvas(width,Math.max(1,Math.round(width/ratio))),ctx=canvas.getContext('2d')!;
    ctx.imageSmoothingQuality='high';ctx.drawImage(bitmap,(bitmap.width-srcW)/2,(bitmap.height-srcH)/2,srcW,srcH,0,0,canvas.width,canvas.height);
    pick(await api<Asset>('/upload?kind=source','POST',await png(canvas)));await refresh();localTools.value=false;notice.value='已保存裁切后的新图，原图仍保留。';
  }finally{bitmap.close();}
});}
function copyImage(){void action(async()=>{
  if(!preview.value)return;
  if(!navigator.clipboard?.write||!window.ClipboardItem)throw Error('当前窗口不能写入图片剪贴板，请用「导出 PNG」。');
  const item=new ClipboardItem({'image/png':fetch(media(preview.value)).then(r=>r.blob())});
  await navigator.clipboard.write([item]);notice.value='已复制 PNG 到剪贴板。';
});}
function favorite(asset:Asset){void action(async()=>{await api('/assets/'+encodeURIComponent(asset.id),'PATCH',{favorite:!asset.favorite});await refresh();});}
function restorePrompt(job:Job){prompt.value=job.prompt;const result=assets.value.find(a=>a.id===job.result?.assetId);if(result)pick(result);}
const pickedFavorite=computed(()=>assets.value.find(a=>a.id===preview.value?.id)?.favorite||false);
</script>

<template>
 <div class="image-studio">
  <header class="is-header"><div><span class="is-kicker">CHIMON / IMAGE STUDIO</span><h1>生图工作台</h1><p>生成、修图和扩图。采用的图片也可下载，用作视频画布的参考素材。</p></div><div class="is-status"><b :class="{ready:configured}">{{configured?'生图模型已配置':'生图模型未配置'}}</b><span>{{jobsPending?jobsPending+' 条任务处理中':'当前没有排队任务'}}</span><button type="button" @click="action(refresh)"><RotateCcw :size="14"/>刷新</button></div></header>
  <p v-if="!configured" class="is-banner">在主工作台打开「连接与设置 → 创作模型」，填写生图的地址、模型 ID 和 API Key。编辑和局部修正需供应商支持图像编辑及遮罩。</p>
  <div class="is-work">
   <section class="is-panel is-settings" aria-label="生成设置">
    <div class="is-section-title"><b>制作方式</b><span>01</span></div>
    <div class="is-mode"><button v-for="item in modes" :key="item.id" type="button" :aria-pressed="mode===item.id" @click="setMode(item.id)">{{item.name}}</button></div>
    <p class="is-hint">{{modes.find(m=>m.id===mode)?.description}}</p>
    <label class="is-field">提示词<textarea v-model="prompt" rows="7" maxlength="4000" placeholder="例如：把左侧包装改成深蓝色，保留其他细节。"/></label>
    <div v-if="mode!=='generate'" class="is-refs"><div class="is-section-title"><b>{{mode==='edit'?'参考图':'底图'}}</b><button type="button" @click="uploadInput?.click()"><Upload :size="14"/>导入图像</button></div>
     <input ref="uploadInput" type="file" accept="image/png,image/jpeg,image/webp" :multiple="mode==='edit'" hidden @change="chooseFiles">
     <div v-if="refs.length" class="is-ref-row"><span v-for="(item,i) in refs.slice(0,mode==='edit'?4:1)" :key="item.id"><img :src="media(item)" :alt="'参考图 '+(i+1)"><button :aria-label="'移除参考图 '+(i+1)" type="button" @click="refs=refs.filter(x=>x.id!==item.id)">×</button></span></div>
     <p v-else class="is-hint">可导入 PNG、JPEG、WebP，也可以从右侧历史选图。</p>
    </div>
    <div class="is-options">
     <label v-if="mode==='generate'||mode==='edit'" class="is-field">画幅<select v-model="size"><option value="1024x1024">1:1 方图</option><option value="1536x1024">3:2 横图</option><option value="1024x1536">2:3 竖图</option><option value="auto">由模型决定</option></select></label>
     <label class="is-field">画质<select v-model="quality"><option value="auto">模型默认</option><option value="low">快速</option><option value="medium">标准</option><option value="high">精细</option></select></label>
     <label v-if="mode==='generate'||mode==='edit'" class="is-field">生成数量<select v-model.number="quantity"><option :value="1">1 张</option><option :value="2">2 张</option><option :value="3">3 张</option><option :value="4">4 张</option></select></label>
     <template v-if="mode==='outpaint'"><label class="is-field">扩展方向<select v-model="expansion"><option value="all">四周</option><option value="horizontal">左右</option><option value="vertical">上下</option></select></label><label class="is-field">每边扩展 {{margin}}%<input v-model.number="margin" type="range" min="5" max="40" step="1"></label></template>
    </div>
    <button type="button" class="is-primary" :disabled="busy||!configured" @click="submit"><Sparkles :size="17"/>{{busy?'正在处理…':mode==='generate'?'生成图片':mode==='outpaint'?'开始扩图':'提交修正'}}</button>
    <p v-if="error" role="alert" class="is-error">{{error}}</p><p v-if="notice" role="status" class="is-hint">{{notice}}</p>
   </section>
   <section class="is-panel is-canvas" aria-label="图像预览与选区">
    <div class="is-section-title"><b>{{editing?'绘制修改区域':mode==='outpaint'?'扩图底图':'图像预览'}}</b><label>缩放 <input v-model.number="zoom" type="range" min="35" max="180" step="5"> {{zoom}}%</label></div>
    <div class="is-preview">
     <div v-if="editing&&source" class="is-surface" :style="{width:zoom+'%',aspectRatio:source.width+'/'+source.height}">
      <img :src="media(source)" alt="局部修改底图" draggable="false">
      <canvas ref="paint" :width="source.width" :height="source.height" aria-label="局部重绘选区" @pointerdown="down" @pointermove="move" @pointerup="up" @pointercancel="up" @lostpointercapture="up"/>
     </div>
     <div v-else-if="mode==='outpaint'&&source" class="is-expand" :style="{width:zoom+'%',paddingInline:(expansion==='vertical'?0:margin/2)+'%',paddingBlock:(expansion==='horizontal'?0:margin/2)+'%'}"><img :src="media(source)" alt="扩图底图"></div>
     <img v-else-if="displayed" class="is-result" :style="{width:zoom+'%'}" :src="media(displayed)" alt="选中图片">
     <div v-else class="is-empty"><ImagePlus :size="42"/><b>在这里查看图片</b><span>提交生成，或从素材历史里选择一张。</span></div>
    </div>
    <div v-if="editing&&source" class="is-tools"><button type="button" :aria-pressed="!erase" @click="erase=false"><Brush :size="16"/>画笔</button><button type="button" :aria-pressed="erase" @click="erase=true"><Eraser :size="16"/>橡皮</button><label>笔刷 {{brush}} px<input v-model.number="brush" type="range" min="8" max="220"></label><button type="button" :disabled="!strokes.length" @click="undo"><Undo2 :size="16"/>撤销</button><button type="button" :disabled="!strokes.length" @click="clearSelection">清空选区</button></div>
    <div v-if="preview" class="is-tools"><a :href="media(preview)+'?download=1'" :download="preview.id+'.png'"><Download :size="16"/>导出 PNG</a><button type="button" @click="copyImage">复制 PNG</button><button type="button" @click="use(preview)">用作参考</button><button v-if="!editing" type="button" :aria-pressed="localTools" @click="localTools=!localTools;outputWidth=preview.width">裁切与大小</button><button v-if="preview.parentId && !editing" type="button" :aria-pressed="showOriginal" @click="showOriginal=!showOriginal">{{showOriginal?'看结果':'看原图'}}</button><button type="button" :aria-pressed="pickedFavorite" @click="favorite(assets.find(a=>a.id===preview?.id)||preview)"><Star :size="15"/>{{pickedFavorite?'已收藏':'收藏'}}</button><span>{{preview.width}} × {{preview.height}}</span></div>
    <div v-if="preview&&localTools&&!editing" class="is-tools is-local"><label>居中裁切<select v-model="crop"><option value="original">原比例</option><option value="1:1">1:1</option><option value="3:2">3:2</option><option value="2:3">2:3</option><option value="16:9">16:9</option><option value="9:16">9:16</option></select></label><label>输出宽度<input v-model.number="outputWidth" type="number" min="1" max="3072" step="1"> px</label><button type="button" :disabled="busy" @click="editSize">另存新图</button></div>
   </section>
   <aside class="is-panel is-history" aria-label="素材与任务历史">
    <div class="is-section-title"><b>素材历史</b><button type="button" :aria-pressed="showFavorites" @click="showFavorites=!showFavorites"><Star :size="14"/>收藏</button></div>
    <div v-if="history.length" class="is-thumbs"><div v-for="item in history" :key="item.id"><button type="button" :aria-pressed="preview?.id===item.id" :title="item.prompt||'已导入图片'" @click="pick(item)"><img :src="media(item)" alt="历史图片" loading="lazy"></button><button type="button" @click="use(item)">{{item.favorite?'★ ':''}}选用</button></div></div>
    <p v-else class="is-hint">{{showFavorites?'还没有收藏。':'生成及导入的图片会显示在这里。'}}</p>
    <div class="is-section-title"><b>任务记录</b><span>{{jobs.length}}</span></div>
    <div v-if="jobs.length" class="is-jobs"><button v-for="job in jobs" :key="job.id" type="button" @click="restorePrompt(job)"><span>{{states[job.state]||job.state}} · {{formatTime(job.createdAt)}}</span><b>{{job.prompt}}</b><small v-if="job.error">{{job.error}}</small></button></div>
    <p v-else class="is-hint">提交生成后可在此查看状态、结果和提示词。</p>
   </aside>
  </div>
 </div>
</template>
