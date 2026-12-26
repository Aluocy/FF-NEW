<script setup lang="ts">
import {ref,computed,onMounted,onUnmounted,nextTick,watch} from 'vue';
import ClipPreview from './ClipPreview.vue';
import ReferenceCards from './ReferenceCards.vue';
import { cardKinds, viewLabels, type ReferenceCard } from './referenceCards';
import {ArrowLeft,ChevronDown,Plus,Upload,Image as ImageIcon,Film,AudioLines,BookOpen,Layers,Settings2,Clock,Play,X,Check,Sparkles,MousePointer2,Hand,Minus,Maximize,Save,Download,RefreshCw,Link2,Trash2,ChevronRight,GripVertical,PanelRightClose,Clapperboard,LoaderCircle,Move,Search} from 'lucide-vue-next';
type Obj=Record<string,any>; type Position={x:number,y:number};
const clone=<T,>(v:T):T=>JSON.parse(JSON.stringify(v));
const state=ref<Obj>({series:[],episodes:[],assets:[],jobs:[],agentRuns:[],settings:{},health:{}});
const sid=ref(localStorage.getItem('yx-series')||''),eid=ref(localStorage.getItem('yx-episode')||'');
const editor=ref<Obj|null>(null),baseline=ref(''),selected=ref<string[]>([]),panel=ref(''),modal=ref(''),error=ref(''),toast=ref(''),busy=ref(false),loaded=ref(false);
const projectDraft=ref<Obj>({}),settingsDraft=ref<Obj>({}),newTitle=ref(''),search=ref(''),filter=ref('all'),mode=ref('select'),stage=ref<HTMLElement>(),uploadInput=ref<HTMLInputElement>(),uploadKind=ref('style'),composerMode=ref('image'),quality=ref('hd');
const canvas=ref<Obj>({positions:{},viewport:{x:70,y:100,z:.75}}),canvasRevision=ref(1),canvasDirty=ref(false),canvasSaving=ref(false);
let poll:ReturnType<typeof setInterval>,noticeTimer:ReturnType<typeof setTimeout>,canvasTimer:ReturnType<typeof setTimeout>,source:EventSource|undefined;
let gesture:any=null;
const inspectedKey=ref('');
let canvasEpisodeId='',canvasSaveFlight:Promise<void>|null=null,spaceMode='';
const DRAG_DISTANCE=5,CLICK_DURATION=350;
const series=computed<Obj|undefined>(()=>state.value.series.find((s:Obj)=>s.id===sid.value));
const episodes=computed<Obj[]>(()=>state.value.episodes.filter((e:Obj)=>e.seriesId===sid.value).sort((a:Obj,b:Obj)=>a.number-b.number));
const assets=computed<Obj[]>(()=>state.value.assets.filter((a:Obj)=>a.seriesId===sid.value&&(!a.episodeId||a.episodeId===eid.value||['style','story','character','scene'].includes(a.kind))));
const cards = computed<ReferenceCard[]>(() => (state.value.referenceCards ?? []).filter((card: ReferenceCard) => card.seriesId === sid.value));
const cardImages = computed<Obj[]>(() => state.value.assets.filter((item: Obj) => item.seriesId === sid.value && item.mime?.startsWith('image/')));
const cardViewsByAsset = computed(() => new Map(cards.value.flatMap(card => card.images.map(image => [image.assetId, { card, image }] as const))));
const linkedReferenceIds = computed(() => new Set<string>(shots.value.flatMap(shot => shot.referenceIds ?? [])));
const looseRefs = computed(() => cardImages.value.filter(item => !cardViewsByAsset.value.has(item.id) &&
  (linkedReferenceIds.value.has(item.id) || ['style','story','character','scene','card_reference'].includes(item.kind))));
const refs = computed(() => [...looseRefs.value, ...cardImages.value.filter(item => cardViewsByAsset.value.has(item.id))]);
const jobs=computed<Obj[]>(()=>state.value.jobs.filter((j:Obj)=>j.episodeId===eid.value));
const cardJobs = computed(() => state.value.jobs.filter((job: Obj) => job.seriesId === sid.value && ['card_plan','card_image'].includes(job.type)));
async function generateReferenceCards() {
 const episodeId = editor.value?.id;
 if (!episodeId) throw new Error('请先选择剧集');
 if (dirty.value) await save();
 await api('/episodes/' + episodeId + '/generate-reference-cards', 'POST');
 await refresh();
}
const activeJobs=computed(()=>jobs.value.filter(j=>['queued','running','waiting_remote'].includes(j.state)));
const dirty=computed(()=>!!editor.value&&JSON.stringify(editor.value)!==baseline.value);
const shots=computed<Obj[]>(()=>editor.value?.shots||[]);
const total=computed(()=>shots.value.reduce((n,s)=>n+Number(s.duration),0));
const adopted=computed(()=>shots.value.filter(s=>s.videoAssetId||s.imageAssetId).length);
const selectedShot=computed(()=>selected.value.length===1&&selected.value[0].startsWith('shot:')?shots.value.find(s=>'shot:'+s.id===selected.value[0]):undefined);
const assetDraft=ref<Obj|undefined>();
watch(()=>selected.value.join(','),()=>{let a=selected.value.length===1?assets.value.find(a=>'asset:'+a.id===selected.value[0]):undefined;assetDraft.value=a?clone(a):undefined;});
const selectedAsset=computed(()=>assetDraft.value);
const lastExport=computed(()=>jobs.value.find(j=>j.state==='succeeded'&&j.result?.videoAssetId));
const kinds:Obj={style:'风格',story:'剧情',character:'角色',scene:'场景',card_reference:'卡片图片',image:'图片',video:'视频',voice:'配音',bgm:'音乐'};
const jobNames:Obj={script:'编剧 Agent',storyboard:'分镜 Agent',image:'镜头生图',video:'镜头视频',narrate:'配音',render:'整集合成',demo:'媒体链路演示',preview_storyboard:'试片分镜',preview_image:'试片首帧',preview_video:'试片视频',card_plan:'提取参考卡',card_image:'生成参考图'};
const statusNames:Obj={queued:'排队中',running:'执行中',waiting_remote:'上游生成中',succeeded:'已完成',failed:'失败',submission_unknown:'需核对上游',interrupted:'已中断',cancelled:'已取消'};
const nodes=computed<Obj[]>(()=>{
 let result:Obj[]=[];
 refs.value.forEach((a,i)=>result.push({key:'asset:'+a.id,type:'reference',label:referenceLabel(a),sub:cardViewsByAsset.value.has(a.id)?'参考卡图片':(kinds[a.kind]||'图片')+'参考',asset:a,...(canvas.value.positions['asset:'+a.id]||{x:(i%2)*225,y:Math.floor(i/2)*260}),w:204,h:230}));
 shots.value.forEach((s,i)=>{let visual=asset(s.videoAssetId||s.imageAssetId);result.push({key:'shot:'+s.id,type:'shot',label:s.title,sub:'镜头 '+String(i+1).padStart(2,'0'),shot:s,asset:visual,...(canvas.value.positions['shot:'+s.id]||{x:530+(i%5)*220,y:Math.floor(i/5)*345}),w:198,h:310});});
 let adoptedIds=new Set(shots.value.flatMap(s=>[s.imageAssetId,s.videoAssetId,s.audioAssetId]));
 assets.value.filter(a=>['image','video','voice','bgm'].includes(a.kind)&&!adoptedIds.has(a.id)&&!refs.value.some(ref=>ref.id===a.id)).forEach((a,i)=>result.push({key:'asset:'+a.id,type:'candidate',label:a.name,sub:a.kind==='voice'?'配音候选':(a.demo?'演示素材':'生成候选'),asset:a,...(canvas.value.positions['asset:'+a.id]||{x:530+(i%5)*220,y:Math.ceil(shots.value.length/5)*345+100+Math.floor(i/5)*280}),w:198,h:250}));
 return result.filter(n=>(!search.value||n.label.includes(search.value))&&(filter.value==='all'||filter.value==='shots'&&n.type==='shot'||filter.value==='references'&&n.type==='reference'||filter.value==='candidates'&&n.type==='candidate'));
});
const bounds=computed(()=>{
 const x=Math.min(-40,...nodes.value.map(n=>n.x-40)),y=Math.min(-75,...nodes.value.map(n=>n.y-40));
 const right=Math.max(770,...nodes.value.map(n=>n.x+n.w+40)),bottom=Math.max(350,...nodes.value.map(n=>n.y+n.h+40));
 return {x,y,w:right-x,h:bottom-y};
});
const edges=computed(()=>{let list:Obj[]=[];for(let s of shots.value){let n=nodes.value.find(n=>n.key==='shot:'+s.id);if(!n)continue;for(let id of s.referenceIds||[]){let r=nodes.value.find(n=>n.key==='asset:'+id);if(r)list.push({id:r.key+n.key,x1:r.x+r.w,y1:r.y+r.h/2,x2:n.x,y2:n.y+n.h/2,active:selected.value.includes(n.key)||selected.value.includes(r.key)})}}return list;});
function notify(t:string){toast.value=t;clearTimeout(noticeTimer);noticeTimer=setTimeout(()=>toast.value='',4000)}
function asset(id:string){return state.value.assets.find((a:Obj)=>a.id===id)}
function referenceLabel(item: Obj) {
 const entry = cardViewsByAsset.value.get(item.id);
 return entry ? entry.card.title + ' · ' + viewLabels[entry.image.view] : item.name;
}
function src(id:string){return '/media/'+id}
async function api(url:string,method='GET',data?:any){let r=await fetch('/api'+url,{method,headers:{'Content-Type':'application/json','X-Workbench-Request':'1'},...(data!==undefined?{body:JSON.stringify(data)}:{})});let v=await r.json();if(!r.ok)throw Error(v.error||'操作失败');return v}
async function act(fn:()=>Promise<any>){busy.value=true;error.value='';try{return await fn()}catch(e:any){error.value=e.message}finally{busy.value=false}}
function loadEditor(ep:Obj){editor.value=clone(ep);baseline.value=JSON.stringify(editor.value)}
let refreshFlight:Promise<void>|null=null;
async function refresh():Promise<void>{if(refreshFlight)return refreshFlight;refreshFlight=refreshState();try{await refreshFlight}finally{refreshFlight=null}}
async function refreshState(){try{const s=await api('/state');state.value=s;if(!series.value&&s.series.length)sid.value=s.series[0].id;if(!episodes.value.some(e=>e.id===eid.value))eid.value=episodes.value[0]?.id||'';let ep=s.episodes.find((e:Obj)=>e.id===eid.value);if(ep&&(!editor.value||editor.value.id!==ep.id)){loadEditor(ep);await loadCanvas()}else if(ep&&!dirty.value&&ep.revision!==editor.value?.revision){loadEditor(ep)}if(!ep)editor.value=null;localStorage.setItem('yx-series',sid.value);localStorage.setItem('yx-episode',eid.value);loaded.value=true}catch(e:any){error.value='无法连接 Rust API：'+e.message;loaded.value=true}}
async function loadCanvas(){
 if(!eid.value)return;
 await persistCanvas();
 const loadingId=eid.value,c=await api('/episodes/'+loadingId+'/canvas');
 if(loadingId!==eid.value)return;
 clearTimeout(canvasTimer);canvasEpisodeId=loadingId;canvasRevision.value=c.revision;
 canvas.value={positions:{},...c.data,viewport:{x:70,y:100,z:.75,...c.data?.viewport}};
 canvasDirty.value=false;selected.value=[];inspectedKey.value='';
}
async function save(){
 if(!editor.value)return;
 const snapshot=JSON.stringify(editor.value),savingId=editor.value.id;
 const saved=await api('/episodes/'+savingId,'PATCH',JSON.parse(snapshot));
 if(editor.value?.id===savingId){
  if(JSON.stringify(editor.value)===snapshot)loadEditor(saved);
  else{editor.value.revision=saved.revision;baseline.value=JSON.stringify(saved)}
 }
 await refresh();
}
function changedCanvas(){canvasDirty.value=true;clearTimeout(canvasTimer);canvasTimer=setTimeout(()=>void persistCanvas().catch(e=>error.value=e.message),700)}
async function persistCanvas():Promise<void>{
 clearTimeout(canvasTimer);
 if(canvasSaveFlight){await canvasSaveFlight;if(canvasDirty.value)return persistCanvas();return}
 if(!canvasEpisodeId||!canvasDirty.value)return;
 const savingId=canvasEpisodeId;
 canvasSaving.value=true;
 canvasSaveFlight=(async()=>{
  while(canvasDirty.value&&canvasEpisodeId===savingId){
   const snapshot=JSON.stringify(canvas.value);
   const c=await api('/episodes/'+savingId+'/canvas','PUT',{revision:canvasRevision.value,data:JSON.parse(snapshot)});
   if(canvasEpisodeId!==savingId)return;
   canvasRevision.value=c.revision;canvasDirty.value=JSON.stringify(canvas.value)!==snapshot;
  }
 })();
 try{await canvasSaveFlight}finally{canvasSaveFlight=null;canvasSaving.value=false}
}
async function navigateTo(seriesId:string,episodeId:string){
 const oldSeries=editor.value?.seriesId||sid.value,oldEpisode=editor.value?.id||eid.value;
 sid.value=oldSeries;eid.value=oldEpisode;
 try{
  if(dirty.value)await save();await persistCanvas();
  sid.value=seriesId;eid.value=episodeId;editor.value=null;await refresh();
 }catch(e){sid.value=oldSeries;eid.value=oldEpisode;throw e}
}
async function switchEpisode(){await act(()=>navigateTo(sid.value,eid.value))}
async function chooseSeries(){await act(()=>navigateTo(sid.value,''))}
function openProject(edit=false){projectDraft.value=edit?clone(series.value!):{title:'',premise:'',style:'',characters:'',scenes:'',targetSeconds:60,format:'9:16'};modal.value=edit?'edit-project':'project'}
async function createProject(){await act(async()=>{if(dirty.value)await save();await persistCanvas();let edit=modal.value==='edit-project';let s=await api(edit?'/series/'+sid.value:'/series',edit?'PATCH':'POST',projectDraft.value);if(!edit){let ep=await api('/series/'+s.id+'/episodes','POST',{});sid.value=s.id;eid.value=ep.id;editor.value=null}modal.value='';await refresh()})}
async function newEpisode(){await act(async()=>{if(dirty.value)await save();await persistCanvas();let e=await api('/series/'+sid.value+'/episodes','POST',{title:newTitle.value});eid.value=e.id;editor.value=null;modal.value='';newTitle.value='';await refresh();notify('新一集已继承作品设定与前集摘要')})}
function openSettings(){
 settingsDraft.value=clone(state.value.settings);
 if(settingsDraft.value.text) settingsDraft.value.text.protocol ||= 'chat_completions';
 modal.value='settings';
}
function urlOrigin(value?: string){
 try {return new URL(value ?? '').origin} catch {return ''}
}
const textOriginChanged=computed(()=>urlOrigin(settingsDraft.value.text?.baseUrl)!==urlOrigin(state.value.settings.text?.baseUrl));
async function saveSettings(){await act(async()=>{await api('/settings','PATCH',{limits:settingsDraft.value.limits,rate:settingsDraft.value.rate});modal.value='';await refresh();notify('模型设置已保存')})}
async function openPreview(){await act(async()=>{if(dirty.value)await save();panel.value='preview'})}
async function queue(type:string,shotId?:string){await act(async()=>{if(dirty.value)await save();await api('/episodes/'+eid.value+'/jobs','POST',{type,shotId,quality:quality.value});await refresh();notify('已进入独立 Worker 队列')})}
async function batch(type:string){await act(async()=>{if(dirty.value)await save();await api('/episodes/'+eid.value+'/batch','POST',{type});await refresh();panel.value='jobs'})}
async function apply(j:Obj){await act(async()=>{if(dirty.value)await save();loadEditor(await api('/jobs/'+j.id+'/apply','POST',{revision:editor.value!.revision}));await refresh();notify('候选已采用')})}
async function jobAction(j:Obj,action:string){await act(async()=>{await api('/jobs/'+j.id+'/'+action,'POST',{});await refresh()})}
function addShot(){if(!editor.value)return;let s={id:crypto.randomUUID(),title:'新镜头',order:shots.value.length+1,visual:'',imagePrompt:'',videoPrompt:'',narration:'',subtitle:'',duration:6,trimIn:0,imageAssetId:'',videoAssetId:'',audioAssetId:'',referenceIds:looseRefs.value.filter(a=>['style','character'].includes(a.kind)).map(a=>a.id)};editor.value.shots.push(s);selected.value=['shot:'+s.id];panel.value='';inspectedKey.value='shot:'+s.id;nextTick(()=>focusNode('shot:'+s.id))}
function removeShot(){if(!selectedShot.value||!confirm('移除此镜头？素材仍保留在候选区。'))return;editor.value!.shots=shots.value.filter(s=>s.id!==selectedShot.value!.id);editor.value!.shots.forEach((s:Obj,i:number)=>s.order=i+1);selected.value=[];inspectedKey.value=''}
function reorder(i:number,step:number){let to=i+step;if(to<0||to>=shots.value.length)return;let a=editor.value!.shots;[a[i],a[to]]=[a[to],a[i]];a.forEach((s:Obj,i:number)=>s.order=i+1)}
function selectNode(n:Obj,event:MouseEvent){
 if(event.shiftKey)selected.value=selected.value.includes(n.key)?selected.value.filter(k=>k!==n.key):[...selected.value,n.key];
 else selected.value=[n.key];
 inspectedKey.value=selected.value.length===1?selected.value[0]:'';panel.value='';
 if(n.type==='shot')composerMode.value='image';
}
function inspectNode(key:string){selected.value=[key];inspectedKey.value=key;panel.value='';focusNode(key)}
function pointerDown(event:PointerEvent,n?:Obj){
 if(gesture||![0,1].includes(event.button)||(event.target as Element).closest('button,input,textarea,select,audio,a'))return;
 if(!n&&event.target!==stage.value&&!(event.target as Element).classList.contains('world'))return;
 event.preventDefault();
 const pan=mode.value==='hand'||event.button===1||!n;
 const keys=n?(selected.value.includes(n.key)?[...selected.value]:event.shiftKey?[...selected.value,n.key]:[n.key]):[];
 const positions:Obj={};
 for(const key of keys){const node=nodes.value.find(n=>n.key===key);if(node)positions[key]={x:node.x,y:node.y}}
 gesture={kind:pan?'pan':'nodes',pointerId:event.pointerId,start:{x:event.clientX,y:event.clientY},startedAt:performance.now(),moved:false,origin:{...canvas.value.viewport},positions,keys,node:n,shift:event.shiftKey,selection:[...selected.value],inspected:inspectedKey.value,stored:clone(canvas.value.positions)};
 stage.value?.setPointerCapture(event.pointerId);
}
function pointerMove(e:PointerEvent){
 if(!gesture||gesture.pointerId!==e.pointerId)return;
 const dx=e.clientX-gesture.start.x,dy=e.clientY-gesture.start.y;
 if(!gesture.moved&&Math.hypot(dx,dy)<DRAG_DISTANCE)return;
 gesture.moved=true;inspectedKey.value='';
 if(gesture.kind==='pan'){
  canvas.value.viewport.x=gesture.origin.x+dx;canvas.value.viewport.y=gesture.origin.y+dy;
 }else{
  selected.value=gesture.keys;
  for(const [key,p]of Object.entries(gesture.positions) as [string,Position][])
   canvas.value.positions[key]={x:p.x+dx/gesture.origin.z,y:p.y+dy/gesture.origin.z};
 }
}
function pointerUp(e:PointerEvent){
 if(!gesture||gesture.pointerId!==e.pointerId)return;
 pointerMove(e);
 const g=gesture;gesture=null;
 if(stage.value?.hasPointerCapture(e.pointerId))stage.value.releasePointerCapture(e.pointerId);
 if(g.moved)changedCanvas();
 else if(performance.now()-g.startedAt<=CLICK_DURATION){
  if(g.kind==='nodes')selectNode(g.node,{shiftKey:g.shift} as MouseEvent);
  else if(!g.node&&!g.shift){selected.value=[];inspectedKey.value=''}
 }
}
function cancelGesture(){
 if(!gesture)return;
 const g=gesture;gesture=null;
 canvas.value.positions=g.stored;canvas.value.viewport=g.origin;selected.value=g.selection;inspectedKey.value=g.inspected;
 if(stage.value?.hasPointerCapture(g.pointerId))stage.value.releasePointerCapture(g.pointerId);
}
function zoom(z:number,cx?:number,cy?:number){let el=stage.value;if(!el)return;let v=canvas.value.viewport;let r=el.getBoundingClientRect();let x=cx===undefined?r.width/2:cx-r.left,y=cy===undefined?r.height/2:cy-r.top;let next=Math.max(.02,Math.min(2,z));v.x=x-(x-v.x)/v.z*next;v.y=y-(y-v.y)/v.z*next;v.z=next;changedCanvas()}
function wheel(e:WheelEvent){e.preventDefault();if(gesture)return;if(e.ctrlKey||e.metaKey)zoom(canvas.value.viewport.z*Math.exp(-e.deltaY*.006),e.clientX,e.clientY);else{canvas.value.viewport.x-=e.deltaX;canvas.value.viewport.y-=e.deltaY;changedCanvas()}}
function fit(){let el=stage.value;if(!el)return;let r=el.getBoundingClientRect(),b=bounds.value;let z=Math.max(.02,Math.min(.9,(r.width-120)/b.w,(r.height-120)/b.h));canvas.value.viewport={x:(r.width-b.w*z)/2-b.x*z,y:(r.height-b.h*z)/2-b.y*z,z};changedCanvas()}
function focusNode(key:string){let n=nodes.value.find(n=>n.key===key);if(!n||!stage.value)return;let r=stage.value.getBoundingClientRect();canvas.value.viewport={x:r.width/2-(n.x+n.w/2)*.9,y:r.height/2-(n.y+n.h/2)*.9,z:.9};changedCanvas()}
function arrange(){canvas.value.positions={};changedCanvas();fit();notify('已按参考区、分镜区和候选区整理')}
function requestUpload(kind:string){uploadKind.value=kind;uploadInput.value?.click()}
async function upload(e:Event){const files=(e.target as HTMLInputElement).files;if(!files?.length)return;await act(async()=>{for(let f of Array.from(files)){let q=new URLSearchParams({seriesId:sid.value,episodeId:['style','story','character','scene'].includes(uploadKind.value)?'':eid.value,kind:uploadKind.value,name:f.name,...(selectedShot.value&&['image','video','voice'].includes(uploadKind.value)?{shotId:selectedShot.value.id}:{})});let r=await fetch('/api/uploads?'+q,{method:'POST',headers:{'X-Workbench-Request':'1','Content-Type':'application/octet-stream'},body:f});let a=await r.json();if(!r.ok)throw Error(a.error);if(editor.value&&['style','story','character','scene'].includes(a.kind))editor.value.bible.referenceIds.push(a.id)}if(dirty.value)await save();await refresh();notify('素材已上传，可在画布选中并绑定')});(e.target as HTMLInputElement).value=''}
function toggleReference(id:string){if(!selectedShot.value)return;let r=selectedShot.value.referenceIds;if(r.includes(id))r.splice(r.indexOf(id),1);else r.push(id)}
async function adoptAsset(a:Obj){if(!selectedShot.value)return;await act(async()=>{if(dirty.value)await save();let slot=a.mime.startsWith('image/')?'image':a.mime.startsWith('video/')?'video':'audio';loadEditor(await api('/episodes/'+eid.value+'/adopt','POST',{revision:editor.value!.revision,shotId:selectedShot.value!.id,assetId:a.id,slot}));await refresh()})}
async function noteAsset(){if(!selectedAsset.value)return;await act(async()=>{await api('/assets/'+selectedAsset.value!.id,'PATCH',selectedAsset.value);await refresh();notify('素材说明已保存')})}
async function syncBible(){await act(async()=>{if(dirty.value)await save();loadEditor(await api('/episodes/'+eid.value+'/sync-bible','POST',{revision:editor.value!.revision}));await refresh();notify('本集已同步最新作品设定')})}
async function align(){await act(async()=>{if(dirty.value)await save();loadEditor(await api('/episodes/'+eid.value+'/align','POST',{revision:editor.value!.revision}));await refresh()})}
async function demo(){await act(async()=>{if(dirty.value)await save();await persistCanvas();let d=await api('/demo','POST',{});sid.value=d.series.id;eid.value=d.episode.id;editor.value=null;await refresh();panel.value='jobs';notify('正在运行真实媒体合成；画面为程序测试素材')})}
function keydown(e:KeyboardEvent){
 if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='s'){e.preventDefault();void act(async()=>{await save();await persistCanvas()});return}
 if((e.target as Element).closest('input,textarea,select,[contenteditable=true]'))return;
 if(e.code==='Space'){if(!e.repeat){spaceMode=mode.value;mode.value='hand'}e.preventDefault()}
 if(e.key==='Escape'){cancelGesture();selected.value=[];inspectedKey.value='';panel.value=''}
}
function keyup(e:KeyboardEvent){if(e.code==='Space'&&spaceMode){mode.value=spaceMode;spaceMode=''}}
function blur(){cancelGesture();if(spaceMode){mode.value=spaceMode;spaceMode=''}}
onMounted(async()=>{await refresh();poll=setInterval(()=>void refresh(),4000);source=new EventSource('/api/events');source.addEventListener('state',()=>void refresh());window.addEventListener('keydown',keydown);window.addEventListener('keyup',keyup);window.addEventListener('blur',blur)});
onUnmounted(()=>{clearInterval(poll);clearTimeout(canvasTimer);source?.close();window.removeEventListener('keydown',keydown);window.removeEventListener('keyup',keyup);window.removeEventListener('blur',blur)});
</script>

<template>
<div class="studio">
 <header class="studio-header"><div class="brand"><span class="brand-mark"><Clapperboard :size="21"/></span><div><strong>臆核</strong></div></div><div class="header-divider"/>
 <div class="project-switch"><select v-model="sid" @change="chooseSeries"><option value="" disabled>选择作品</option><option v-for="s in state.series" :value="s.id">{{s.title}}</option></select><button class="icon" title="作品设定" @click="openProject(true)" :disabled="!series"><Settings2 :size="15"/></button></div>
 <button class="icon" title="新建作品" @click="openProject()"><Plus :size="17"/></button><div class="header-space"/>
 <span class="save-state"><span :class="['status-dot',{pending:dirty||canvasDirty}]"/>{{dirty?'内容待保存':canvasDirty?'画布保存中':'已保存'}}</span>
 <button class="subtle" @click="openSettings"><Settings2 :size="16"/>模型设置</button><button class="subtle" @click="act(save)" :disabled="!dirty||busy"><Save :size="16"/>保存</button><button class="primary" @click="panel=panel==='export'?'':'export'" :disabled="!editor"><Clapperboard :size="16"/>导出成片</button>
 </header>
 <div class="workspace-bar"><div class="episode-switch"><span class="muted">当前剧集</span><select v-model="eid" @change="switchEpisode"><option v-for="e in episodes" :value="e.id">{{e.title}}</option></select><button class="icon" title="添加下一集" :disabled="!series" @click="modal='episode'"><Plus :size="16"/></button></div><span class="tiny-tag">{{series?.format||'9:16'}}</span><span class="muted">{{shots.length}} 镜头 · {{total.toFixed(1)}}s</span><div class="header-space"/><div class="canvas-filters"><button v-for="[key,label] in [['all','全部'],['references','参考素材'],['shots','分镜'],['candidates','候选']]" :class="{active:filter===key}" @click="filter=key">{{label}}</button></div><button class="subtle small" @click="arrange" :disabled="!editor"><Layers :size="14"/>整理画布</button></div>
 <main ref="stage" class="canvas-stage" :class="{panning:mode==='hand'}" @pointerdown="pointerDown($event)" @pointermove="pointerMove" @pointerup="pointerUp" @pointercancel="cancelGesture" @lostpointercapture="cancelGesture" @wheel="wheel" @contextmenu.prevent>
 <div class="grid-background" :style="{backgroundPosition:canvas.viewport.x+'px '+canvas.viewport.y+'px',backgroundSize:28*canvas.viewport.z+'px '+28*canvas.viewport.z+'px'}"/>
 <div class="world" :style="{transform:'translate('+canvas.viewport.x+'px,'+canvas.viewport.y+'px) scale('+canvas.viewport.z+')',width:bounds.w+'px',height:bounds.h+'px'}">
  <div v-if="editor" class="zone-title reference-zone"><span>01</span>参考素材<small>角色 / 场景 / 风格 / 剧情</small></div><div v-if="editor" class="zone-title shot-zone"><span>02</span>镜头画布<small>选择镜头，开始创作</small></div>
  <svg class="connections" :width="bounds.w" :height="bounds.h"><path v-for="e in edges" :key="e.id" :class="{active:e.active}" :d="'M'+e.x1+','+e.y1+' C'+(e.x1+100)+','+e.y1+' '+(e.x2-100)+','+e.y2+' '+e.x2+','+e.y2"/></svg>
  <article v-for="n in nodes" :key="n.key" class="canvas-node" :class="[n.type,{selected:selected.includes(n.key)}]" :style="{left:n.x+'px',top:n.y+'px',width:n.w+'px',height:n.h+'px'}" @pointerdown.stop="pointerDown($event,n)">
   <div class="node-heading"><span class="node-type"><Film v-if="n.type==='shot'" :size="12"/><ImageIcon v-else :size="12"/>{{n.sub}}</span><span v-if="n.shot" class="node-duration">{{n.shot.duration}}s</span><GripVertical v-else :size="13" class="muted"/></div>
   <div class="node-media" :class="{'empty-media':!n.asset}"><template v-if="n.asset"><img v-if="n.asset.mime?.startsWith('image/')" :src="src(n.asset.id)" draggable="false"/><video v-else-if="n.asset.mime?.startsWith('video/')" :src="src(n.asset.id)+'#t=0.1'" preload="metadata"/><div v-else class="audio-art"><AudioLines :size="48"/><span>音频素材</span></div><button v-if="n.asset.mime?.startsWith('video/')" class="play-overlay" title="播放视频" @click.stop="modal='preview:'+n.asset.id"><Play :size="19" fill="currentColor"/></button><span v-if="n.asset.demo" class="demo-badge">演示素材</span></template><template v-else><div class="frame-corners"/><span class="empty-number">{{String(n.shot.order).padStart(2,'0')}}</span><span class="empty-description">{{n.shot.visual||'待填写画面描述'}}</span></template></div>
   <div class="node-footer"><strong>{{n.label}}</strong><span v-if="n.shot" :class="['node-state',{ready:n.asset}]"><span/>{{n.asset?'已采用画面':'待生成'}}</span><span v-else class="muted">{{n.asset.note||'选择后添加用途说明'}}</span></div><span class="port input"/><span class="port output"/>
  </article>
  <button v-if="editor&&!shots.length" class="add-first-shot" @click="addShot"><Plus :size="25"/><strong>添加第一个镜头</strong><span>或让分镜 Agent 从剧本开始</span></button>
 </div>
 <div v-if="!series&&loaded" class="empty-project"><span class="empty-logo"><Clapperboard :size="40"/></span><h1>臆核</h1><button class="primary" @click="openProject()"><Plus :size="17"/>创建第一部作品</button><button class="subtle" @click="demo">运行媒体链路演示</button></div>
 <nav class="tool-rail" @pointerdown.stop><button title="上传素材" @click="panel=panel==='assets'?'':'assets'" :class="{active:panel==='assets'}"><Plus :size="22"/></button><i/><button title="剧本与Agent" @click="panel=panel==='script'?'':'script'" :class="{active:panel==='script'}"><BookOpen :size="20"/></button><button title="添加分镜" @click="addShot" :disabled="!editor"><Film :size="20"/></button><button title="声音与合成" @click="panel=panel==='export'?'':'export'"><AudioLines :size="20"/></button><button title="任务与Agent步骤" @click="panel=panel==='jobs'?'':'jobs'" :class="{active:panel==='jobs'}"><Clock :size="20"/><b v-if="activeJobs.length">{{activeJobs.length}}</b></button><i/><button title="作品设定" @click="openProject(true)" :disabled="!series"><Settings2 :size="20"/></button></nav>
 <div class="canvas-caption" v-if="editor"><span class="status-dot"/>{{series?.title}}<span> / </span>{{editor.title}}<small>拖动卡片 · 空格平移 · Ctrl + 滚轮缩放</small></div>
 <div class="canvas-controls" @pointerdown.stop><button title="选择" :class="{active:mode==='select'}" @click="mode='select'"><MousePointer2 :size="17"/></button><button title="平移" :class="{active:mode==='hand'}" @click="mode='hand'"><Hand :size="17"/></button><i/><button title="缩小" @click="zoom(canvas.viewport.z/1.2)"><Minus :size="17"/></button><span>{{Math.round(canvas.viewport.z*100)}}%</span><button title="放大" @click="zoom(canvas.viewport.z*1.2)"><Plus :size="17"/></button><i/><button title="适应画布" @click="fit"><Maximize :size="16"/></button></div>
 <div class="minimap" v-if="nodes.length" @pointerdown.stop><div class="minimap-label">总览 <span>{{nodes.length}} 个节点</span></div><svg :viewBox="[bounds.x,bounds.y,bounds.w,bounds.h].join(' ')" @click="fit"><rect v-for="n in nodes" :x="n.x" :y="n.y" :width="n.w" :height="n.h" :class="{selected:selected.includes(n.key)}" rx="1"/></svg></div>
 </main>
 <aside v-if="panel==='assets'" class="floating-panel asset-panel"><div class="panel-heading"><div><span class="eyebrow">ASSET LIBRARY</span><h2>素材库</h2></div><button class="icon" @click="panel=''"><X :size="18"/></button></div><button class="subtle wide" @click="panel='cards'" :disabled="!series"><Layers :size="15"/>人物、道具、服装参考卡</button><p class="hint">参考素材上传后可绑定到镜头。</p><div class="upload-grid"><button v-for="[k,label] in [['style','风格参考'],['story','剧情参考'],['character','角色参考'],['scene','场景参考'],['image','导入图片'],['video','导入视频'],['voice','导入配音'],['bgm','背景音乐']]" @click="requestUpload(k)" :disabled="!editor"><Upload :size="18"/><span>{{label}}</span></button></div><label class="search"><Search :size="15"/><input v-model="search" placeholder="搜索画布素材"/></label><div class="library-list"><button v-for="a in looseRefs" @click="inspectNode('asset:'+a.id)"><img :src="src(a.id)"/><div><strong>{{a.name}}</strong><span>{{kinds[a.kind]}} · {{a.note||'未添加说明'}}</span></div><ChevronRight :size="15"/></button></div></aside>
 <ReferenceCards v-if="panel==='cards'&&series" :key="sid" :series-id="sid" :cards="cards" :images="cardImages as any" :request="api" :refresh="refresh" :episode-id="eid" :generation-jobs="cardJobs" :generate="generateReferenceCards" @close="panel='assets'" />
 <aside v-if="panel==='script'&&editor" class="floating-panel script-panel"><div class="panel-heading"><div><span class="eyebrow">STORY & DIRECTION</span><h2>剧本与分镜</h2></div><button class="icon" @click="panel=''"><X :size="18"/></button></div><button class="subtle small" @click="syncBible">同步最新作品设定</button><label>本集创作要求<textarea v-model="editor.premise" rows="3" placeholder="这一集发生什么，冲突与悬念是什么？"/></label><details v-if="editor.previousSummary"><summary>上一集发生了什么</summary><p class="hint">{{editor.previousSummary}}</p></details><div class="button-row"><button class="primary" @click="queue('script')" :disabled="busy"><Sparkles :size="15"/>编剧 Agent</button><button class="subtle" @click="queue('storyboard')" :disabled="busy||!editor.script"><Layers :size="15"/>拆分镜</button></div><div class="button-row"><button class="subtle" @click="panel='cards'"><Layers :size="15"/>参考卡</button><button class="subtle" @click="openPreview"><Film :size="15"/>选段试片</button></div><label>剧本<textarea v-model="editor.script" rows="12" placeholder="可以手写剧本，也可以检查并采用 Agent 候选。"/></label><label>本集事实摘要<textarea v-model="editor.summary" rows="3" placeholder="下一集会继承这里的内容"/></label><button class="primary wide" @click="act(save)" :disabled="!dirty||busy"><Save :size="15"/>保存剧本</button></aside>
 <aside v-if="selectedAsset&&!panel&&inspectedKey==='asset:'+selectedAsset.id" class="floating-panel inspector"><div class="panel-heading"><h2>素材详情</h2><button class="icon" @click="selected=[]"><X :size="18"/></button></div><img v-if="selectedAsset.mime?.startsWith('image/')" class="asset-preview" :src="src(selectedAsset.id)"/><video v-else-if="selectedAsset.mime?.startsWith('video/')" class="asset-preview" :src="src(selectedAsset.id)" controls/><audio v-else :src="src(selectedAsset.id)" controls/><span class="tiny-tag">{{kinds[selectedAsset.kind]||selectedAsset.kind}}</span><label>名称<input v-model="selectedAsset.name"/></label><label>参考说明<textarea v-model="selectedAsset.note" rows="4" placeholder="说明需要继承什么、不要带入什么。剧情参考可补充顺序和事件。"/></label><button class="primary wide" @click="noteAsset">保存素材说明</button><p class="hint">选中镜头后，可在参考区绑定这张素材。</p></aside>
 <aside v-if="panel==='preview'&&editor" class="floating-panel script-panel">
  <div class="panel-heading"><div><span class="eyebrow">CLIP PREVIEW</span><h2>选段试片</h2></div><button class="icon" title="返回剧本与分镜" @click="panel='script'"><X :size="18"/></button></div>
  <ClipPreview :key="eid" :episode-id="eid" :revision="editor.revision" :shots="shots as any" :jobs="jobs as any" :busy="busy" :dirty="dirty" :request="api" :save="save" :refresh="refresh" @open-jobs="panel='jobs'"/>
 </aside>
 <aside v-if="selectedShot&&!panel&&inspectedKey==='shot:'+selectedShot.id" class="floating-panel inspector shot-inspector"><div class="panel-heading"><div><span class="eyebrow">SHOT {{String(selectedShot.order).padStart(2,'0')}}</span><h2>镜头设定</h2></div><button class="icon" @click="selected=[]"><X :size="18"/></button></div><label>镜头名称<input v-model="selectedShot.title"/></label><div class="form-pair"><label>时长 / 秒<input v-model.number="selectedShot.duration" type="number" min="0.2" max="60" step=".1"/></label><label>视频入点 / 秒<input v-model.number="selectedShot.trimIn" type="number" min="0" step=".1"/></label></div><label>画面描述<textarea v-model="selectedShot.visual" rows="3" placeholder="角色、景别、场景和动作"/></label><label>旁白 / 台词<textarea v-model="selectedShot.narration" rows="3"/></label><label>字幕<textarea v-model="selectedShot.subtitle" rows="2"/></label><div class="section-label">参考绑定 <span>{{selectedShot.referenceIds.length}}</span></div><div class="reference-picker"><button v-for="a in looseRefs" :title="a.name" :class="{chosen:selectedShot.referenceIds.includes(a.id)}" @click="toggleReference(a.id)"><img :src="src(a.id)"/><Check v-if="selectedShot.referenceIds.includes(a.id)" :size="13"/><span>{{kinds[a.kind]}}</span></button><button class="add-reference" @click="requestUpload('character')"><Plus :size="19"/></button></div><details v-for="card in cards.filter(c=>c.images.length)" :key="card.id" class="shot-card-references">
      <summary>{{cardKinds[card.kind]}} · {{card.title}} · {{card.images.filter(image=>selectedShot!.referenceIds.includes(image.assetId)).length}} / {{card.images.length}}</summary>
      <div class="reference-picker">
        <button v-for="image in card.images" :key="image.assetId" type="button" :title="[viewLabels[image.view],image.note].filter(Boolean).join(' · ')" :aria-label="card.title+' · '+viewLabels[image.view]" :aria-pressed="selectedShot.referenceIds.includes(image.assetId)" :class="{chosen:selectedShot.referenceIds.includes(image.assetId)}" @click="toggleReference(image.assetId)">
          <img :src="src(image.assetId)" alt="" loading="lazy"><Check v-if="selectedShot.referenceIds.includes(image.assetId)" :size="13"/><span>{{viewLabels[image.view]}}</span>
        </button>
      </div>
    </details>
    <button class="subtle small" @click="panel='cards'">管理参考卡</button>
    <div class="section-label">候选与导入素材</div><div class="candidate-list"><button v-for="a in assets.filter(a=>['image','video','voice'].includes(a.kind)&&(!a.shotId||a.shotId===selectedShot?.id))" @click="adoptAsset(a)"><span>{{a.mime?.startsWith('video/')?'视频':a.mime?.startsWith('image/')?'图片':'配音'}}</span>{{a.name}}<Check v-if="[selectedShot.imageAssetId,selectedShot.videoAssetId,selectedShot.audioAssetId].includes(a.id)" :size="14"/></button><button @click="requestUpload('video')"><Upload :size="14"/>导入本镜头素材</button></div><div class="button-row"><button class="primary" @click="act(save)" :disabled="!dirty||busy">保存镜头</button><button class="icon danger" title="移除镜头" @click="removeShot"><Trash2 :size="16"/></button></div></aside>
 <section v-if="selectedShot&&!panel&&inspectedKey==='shot:'+selectedShot.id" class="generation-composer"><div class="composer-tabs"><button :class="{active:composerMode==='image'}" @click="composerMode='image'"><ImageIcon :size="15"/>生成首帧</button><button :class="{active:composerMode==='video'}" @click="composerMode='video'"><Film :size="15"/>生成视频</button><span class="header-space"/><span class="composer-shot">{{selectedShot.title}}</span></div><div class="composer-references"><span><Link2 :size="12"/>参考</span><img v-for="id in selectedShot.referenceIds" :src="src(id)" :title="asset(id) ? referenceLabel(asset(id)!) : ''"/><button @click="requestUpload('style')"><Plus :size="16"/></button><small v-if="!selectedShot.referenceIds.length">在右侧选择参考素材</small></div><textarea v-if="composerMode==='image'" v-model="selectedShot.imagePrompt" placeholder="描述静态首帧：角色外观、场景、光线、构图…"/><textarea v-else v-model="selectedShot.videoPrompt" placeholder="描述动作与运镜，生成将使用本镜头已采用的首帧…"/><div class="composer-bottom"><span class="model-label"><Sparkles :size="13"/>{{state.settings[composerMode]?.model||'模型待配置'}}</span><span>{{series?.format}} · {{selectedShot.duration}}s</span><span class="header-space"/><button class="primary round" :disabled="busy" title="提交生成" @click="queue(composerMode,selectedShot.id)"><ArrowLeft :size="18" style="transform:rotate(90deg)"/></button></div></section>
 <aside v-if="panel==='jobs'" class="floating-panel jobs-panel"><div class="panel-heading"><div><span class="eyebrow">PRODUCTION LOG</span><h2>任务与生成候选</h2></div><button class="icon" @click="panel=''"><X :size="18"/></button></div><div class="service-health"><span :class="{ok:state.health.postgres}">PostgreSQL</span><span :class="{ok:state.health.redis}">任务限流</span><span :class="{ok:state.health.worker}">Rust Worker</span></div><div class="jobs-actions"><button @click="batch('image')" :disabled="!shots.length">批量首帧</button><button @click="batch('video')" :disabled="!shots.length">批量视频</button></div><p v-if="!jobs.length" class="hint">每次模型调用和媒体处理都会留下记录。</p><article v-for="j in jobs" class="job-card"><div><strong>{{jobNames[j.type]}}</strong><span :class="['job-state',j.state]">{{statusNames[j.state]||j.state}}</span></div><p v-if="j.error" class="job-error">{{j.error}}</p><details v-if="j.result"><summary>检查结果</summary><pre>{{JSON.stringify(j.result,null,2)}}</pre></details><button class="primary small" v-if="j.state==='succeeded'&&['script','storyboard','image','video','narrate'].includes(j.type)" @click="apply(j)"><Check :size="13"/>采用候选</button><button class="subtle small" v-if="j.state==='queued'" @click="jobAction(j,'cancel')">取消排队</button><button class="subtle small" v-if="j.remoteId&&['failed','interrupted'].includes(j.state)" @click="jobAction(j,'resume')">继续查询已有任务</button><small v-if="j.attempt">第 {{j.attempt}} 次执行</small></article><div class="section-label">Engine 执行记录</div><article v-for="r in state.agentRuns.filter((r:Obj)=>r.episodeId===eid)" class="job-card"><strong>{{jobNames[r.role]}}</strong><span>{{r.state}}</span><small>Run {{r.id.slice(0,8)}} · 工具与模型步骤已持久化</small></article></aside>
 <aside v-if="panel==='export'&&editor" class="floating-panel export-panel"><div class="panel-heading"><div><span class="eyebrow">ASSEMBLY & EXPORT</span><h2>成片合成</h2></div><button class="icon" @click="panel=''"><X :size="18"/></button></div><div class="export-summary"><strong>{{total.toFixed(1)}}<small>秒</small></strong><span>{{adopted}} / {{shots.length}} 已采用画面<br>{{series?.format}} · 独立后台合成</span></div><p class="hint">这里的镜头顺序决定成片顺序。画布中的位置不影响剪辑。</p><button class="subtle wide" @click="openPreview"><Film :size="15"/>只试制选中镜头</button><div class="sequence-list"><div v-for="(s,i) in shots"><span>{{String(i+1).padStart(2,'0')}}</span><strong @click="inspectNode('shot:'+s.id)">{{s.title}}</strong><small>{{s.duration}}s</small><button @click="reorder(i,-1)" title="前移">↑</button><button @click="reorder(i,1)" title="后移">↓</button></div></div><div class="button-row"><button class="subtle" @click="queue('narrate')"><AudioLines :size="15"/>生成配音</button><button class="subtle" @click="align">同步时长</button></div><p class="hint">配音完成后在任务中检查并采用。默认使用 ai_drama 媒体服务调用本机语音。</p><label>背景音乐<select v-model="editor.composition.bgmAssetId"><option value="">无</option><option v-for="a in assets.filter(a=>a.kind==='bgm')" :value="a.id">{{a.name}}</option></select></label><label>音乐音量<input type="range" v-model.number="editor.composition.bgmVolume" min="0" max="1" step=".01"/></label><label class="checkbox"><input type="checkbox" v-model="editor.composition.burnSubtitles"/>烧录中文字幕，同时输出 SRT</label><details><summary>自定义 SRT</summary><textarea v-model="editor.composition.customSrt" rows="5"/></details><label>输出规格<select v-model="quality"><option value="draft">360p · 草稿</option><option value="hd">720p · 标准</option><option value="full">1080p · 高清</option></select></label><button class="primary wide" @click="queue('render')" :disabled="busy||!shots.length||adopted!==shots.length"><Clapperboard :size="16"/>提交整集合成</button><div v-if="lastExport" class="export-result"><video :src="src(lastExport.result.videoAssetId)" controls/><div class="button-row"><a class="primary" :href="src(lastExport.result.videoAssetId)+'?download'">MP4</a><a class="subtle" :href="src(lastExport.result.subtitleAssetId)+'?download'">SRT</a><a class="subtle" :href="src(lastExport.result.reportAssetId)+'?download'">生产记录</a></div></div></aside>
 <div v-if="error" class="error-toast"><span>{{error}}</span><button @click="error=''"><X :size="17"/></button></div><div v-if="toast" class="success-toast"><Check :size="16"/>{{toast}}</div>
 <input ref="uploadInput" type="file" hidden multiple accept="image/png,image/jpeg,image/webp,video/mp4,video/quicktime,video/webm,audio/wav,audio/mpeg,audio/mp4" @change="upload"/>
 <div v-if="modal" class="modal-backdrop" @click.self="modal=''"><section class="modal" :class="{'settings-modal':modal==='settings'}"><button class="modal-close icon" @click="modal=''"><X :size="20"/></button>
 <template v-if="['project','edit-project'].includes(modal)"><span class="eyebrow">STORY BIBLE</span><h2>{{modal==='project'?'创建一部新作品':'作品设定'}}</h2><label>作品名称<input v-model="projectDraft.title" placeholder="给你的故事起一个名字"/></label><label>故事与世界观<textarea v-model="projectDraft.premise" rows="3"/></label><div class="form-pair"><label>画幅<select v-model="projectDraft.format"><option>9:16</option><option>16:9</option><option>1:1</option></select></label><label>单集目标秒数<input v-model.number="projectDraft.targetSeconds" type="number" min="10" max="600"/></label></div><label>画风<textarea v-model="projectDraft.style" rows="2"/></label><label>角色设定<textarea v-model="projectDraft.characters" rows="3"/></label><label>场景设定<textarea v-model="projectDraft.scenes" rows="2"/></label><button class="primary wide" @click="createProject" :disabled="busy||!projectDraft.title">保存作品</button></template>
 <template v-else-if="modal==='episode'"><span class="eyebrow">NEXT EPISODE</span><h2>创建下一集</h2><p class="hint">继承作品设定、参考素材和上一集事实摘要。</p><label>本集名称<input v-model="newTitle" placeholder="留空自动编号"/></label><button class="primary wide" @click="newEpisode" :disabled="busy">创建下一集</button></template>
 <template v-else-if="modal==='settings'">
  <h2>模型与生产设置</h2>
  <p class="hint">所有模型及 API Key 在主工作台「连接与设置 → 模型连接」。此处只调整任务并发和限流。</p>
  <div class="settings-limits">
   <label v-for="k in ['text','image','video','media']" :key="k">{{k}} 并发<input type="number" v-model.number="settingsDraft.limits[k]" min="1" max="16"/></label>
   <label>共享 RPM<input type="number" v-model.number="settingsDraft.rate.rpm" min="1"/></label>
   <label>视频在途上限<input type="number" v-model.number="settingsDraft.rate.videoInFlight" min="1"/></label>
  </div>
  <button class="primary" @click="saveSettings" :disabled="busy">保存设置</button>
 </template>
 <template v-else-if="modal.startsWith('preview:')"><h2>{{asset(modal.slice(8))?.name}}</h2><video class="preview-video" :src="src(modal.slice(8))" controls autoplay/></template>
 </section></div>
</div>
</template>
