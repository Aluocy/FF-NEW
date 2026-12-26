<script setup lang="ts">
import {computed,nextTick,onMounted,onUnmounted,ref,watch} from 'vue';
import {Languages,Minus,Plus,X} from 'lucide-vue-next';
import {languages,useLocale} from './i18n';
import {fallbackBoundaries} from './globeBoundaries';
import {theme} from './theme';
import {globeVector,labelsAt,prepareCountryLookup,type MapLabel} from './globeLabels';
import {hitsGlobe} from './globeHit';
const {t,locale}=useLocale();
const compact=ref<HTMLCanvasElement|null>(null),large=ref<HTMLCanvasElement|null>(null),dialog=ref<HTMLElement|null>(null),trigger=ref<HTMLButtonElement|null>(null),expanded=ref(false);
const held=new Set<string>();
const radians=Math.PI/180;
const autoTurnSpeed=.21,reducedTurnSpeed=.036;
const zoomStops=[.33,.5,.65,.8,1,1.25,1.6,2,2.5,3.2,4,5,6.4,8];
const defaultZoom=zoomStops.indexOf(.5);
const zoomIndex=ref(defaultZoom);
const zoom=computed(()=>zoomStops[zoomIndex.value]);
const zoomText=computed(()=>new Intl.NumberFormat(locale.value,{style:'percent'}).format(zoom.value));
let wheelDelta=0;
const availableLocales=[...new Set([
  ...languages.map(item=>item.id),'fr','de','it','nl','pl','tr','ja','ko','vi','th','id','ms','hi','bn','fil',
  'uk','ro','cs','el','he','fa','ta','sw','sv','nb','da','fi','hu','sr','am',
])];
const languageOptions=availableLocales.map(id=>({id,name:new Intl.DisplayNames(id,{type:'language'}).of(id)||id}));
const languageKey='chimon.globe.names-language';
const countryLanguage=ref('');
try{const saved=localStorage.getItem(languageKey);if(saved&&availableLocales.includes(saved))countryLanguage.value=saved}catch{/* Session only. */}
const nameLanguage=computed(()=>countryLanguage.value||locale.value);
const displayNames=computed(()=>new Intl.DisplayNames([nameLanguage.value,'en'],{type:'region',fallback:'none'}));
const labels=ref<MapLabel[]>([]);
let lookup:ReturnType<typeof prepareCountryLookup>|undefined;
type HoverPoint={x:number;y:number};
let hover:HoverPoint|null=null,lastHover:HoverPoint|null=null,hoverInPicker=false,needsLabels=false;
const colors={
  dark:{ocean:['#4d3b58','#2c233a','#141222'],grid:'#b5769b26',border:'#d897b7bd',shade:['#17142100','#12102170'],rim:'#c782a8b5'},
  light:{ocean:['#fffbf8','#f2e4e9','#d1bbc9'],grid:'#8e617a38',border:'#835174c7',shade:['#91677f00','#80516c31'],rim:'#ab7c99'},
};
function projectable(lines:number[][]){return lines.map(line=>{
  const vertices:number[]=[];
  for(let i=0;i<line.length;i+=2){
    const lon=line[i],lat=line[i+1];
    if(i){const previous=line[i-2],dLat=lat-line[i-1],dLon=((lon-previous+540)%360)-180;const n=Math.max(1,Math.ceil(Math.max(Math.abs(dLat),Math.abs(dLon))/4));
      for(let j=1;j<n;j++)vertices.push(...globeVector(previous+dLon*j/n,line[i-1]+dLat*j/n));}
    vertices.push(...globeVector(lon,lat));
  }
  return new Float32Array(vertices);
})}
let boundaries=projectable(fallbackBoundaries);
const grid=projectable([
  ...[-60,-30,0,30,60].map(lat=>Array.from({length:91},(_,i)=>[i*4-180,lat]).flat()),
  ...Array.from({length:12},(_,i)=>Array.from({length:46},(_,n)=>[i*30-180,n*4-90]).flat()),
]);
let lon=22*radians,lat=18*radians,last=0,pointer:number|null=null,px=0,py=0;
let timer:ReturnType<typeof setTimeout>|undefined;
const motion=matchMedia('(prefers-reduced-motion: reduce)');
let needsDraw=true;
let mounted=false;
function draw(canvas:HTMLCanvasElement,scale=1){
  const bounds=canvas.getBoundingClientRect();
  const size=Math.round(Math.min(expanded.value?1600:900,Math.min(bounds.width,bounds.height)*Math.min(devicePixelRatio,1.6)));
  if(size<8)return;
  if(canvas.width!==size){canvas.width=size;canvas.height=size}
  const ctx=canvas.getContext('2d',{alpha:true});if(!ctx)return;
  const ink=colors[theme.value];
  const c=size/2,r=c*scale-1,cosLon=Math.cos(lon),sinLon=Math.sin(lon),cosLat=Math.cos(lat),sinLat=Math.sin(lat);
  ctx.clearRect(0,0,size,size);ctx.save();ctx.beginPath();ctx.arc(c,c,r,0,2*Math.PI);ctx.clip();
  const ocean=ctx.createRadialGradient(c*.62,c*.53,0,c,c,r*1.2);ocean.addColorStop(0,ink.ocean[0]);ocean.addColorStop(.68,ink.ocean[1]);ocean.addColorStop(1,ink.ocean[2]);ctx.fillStyle=ocean;ctx.fillRect(0,0,size,size);
  function trace(lines:Float32Array[],color:string,weight:number){
    if(!ctx)return;ctx.beginPath();
    for(const line of lines){let ox=0,oy=0,oz=-1;
      for(let i=0;i<line.length;i+=3){
        const x=line[i]*cosLon-line[i+2]*sinLon,z=line[i+2]*cosLon+line[i]*sinLon;
        const y=line[i+1]*cosLat-z*sinLat,depth=z*cosLat+line[i+1]*sinLat;
        if(i&&depth>=0&&oz>=0){ctx.lineTo(c+x*r,c-y*r)}
        else if(i&&(depth>=0)!==(oz>=0)){
          const k=oz/(oz-depth),ax=ox+(x-ox)*k,ay=oy+(y-oy)*k;
          if(depth>=0){ctx.moveTo(c+ax*r,c-ay*r);ctx.lineTo(c+x*r,c-y*r)}
          else ctx.lineTo(c+ax*r,c-ay*r);
        }else if(i===0&&depth>=0)ctx.moveTo(c+x*r,c-y*r);
        ox=x;oy=y;oz=depth;
      }
    }
    ctx.strokeStyle=color;ctx.lineWidth=weight;ctx.stroke();
  }
  trace(grid,ink.grid,Math.max(.5,size/850));
  trace(boundaries,ink.border,Math.max(.8,size/650));
  const edge=ctx.createRadialGradient(c,c,r*.65,c,c,r);edge.addColorStop(0,ink.shade[0]);edge.addColorStop(1,ink.shade[1]);ctx.fillStyle=edge;ctx.fillRect(0,0,size,size);ctx.restore();
  ctx.beginPath();ctx.arc(c,c,r,0,2*Math.PI);ctx.strokeStyle=ink.rim;ctx.lineWidth=1;ctx.stroke();
}
function autoRotates(){return !expanded.value||(zoom.value<=1&&pointer===null&&!hover)}
function schedule(){
  if(!mounted||timer!==undefined||document.hidden)return;
  if(!needsDraw&&!needsLabels&&!held.size&&!autoRotates())return;
  timer=setTimeout(advance,expanded.value?30:motion.matches?100:48);
}
function redraw(){needsDraw=true;if(hover)needsLabels=true;schedule()}
watch(theme,redraw);
watch(countryLanguage,value=>{try{localStorage.setItem(languageKey,value)}catch{/* Session only. */}});
watch(nameLanguage,()=>{if(hover){needsLabels=true;schedule()}else previewLastCountry()});
function updateLabels(){
  needsLabels=false;
  if(!hover||!lookup||!large.value)return;
  const b=large.value.getBoundingClientRect();
  if(b.width>0){
    labels.value=labelsAt(lookup,hover.x-b.left,hover.y-b.top,b.width,lon,lat,displayNames.value,zoom.value,Math.max(0,-b.top),Math.min(b.height,window.innerHeight-b.top));
    if(!hoverInPicker)lastHover=labels.value.length?hover:null;
  }
}
function leaveGlobe(){hover=null;hoverInPicker=false;needsLabels=false;labels.value=[];schedule()}
function previewLastCountry(){
  if(!lastHover||!expanded.value||hover)return;
  hover=lastHover;hoverInPicker=true;needsLabels=true;schedule();
}
function leavePicker(){if(hoverInPicker)leaveGlobe()}
function advance(){
  timer=undefined;
  if(document.hidden)return;
  const now=performance.now(),dt=last?Math.min(.2,(now-last)/1000):0;last=now;
  const x=Number(held.has('ArrowRight'))-Number(held.has('ArrowLeft'));
  const y=Number(held.has('ArrowUp'))-Number(held.has('ArrowDown'));
  if(x||y){const step=dt*.9/Math.max(1,zoom.value);lon+=x*step;lat=Math.max(-1.55,Math.min(1.55,lat+y*step));needsDraw=true;if(hover)needsLabels=true}
  else if(autoRotates()){lon=(lon+dt*(motion.matches?reducedTurnSpeed:autoTurnSpeed))%(2*Math.PI);needsDraw=true}
  if(needsDraw){const canvas=expanded.value?large.value:compact.value;if(canvas)draw(canvas,expanded.value?zoom.value:1);needsDraw=false}
  if(needsLabels)updateLabels();
  schedule();
}
let opener: HTMLElement|null = null;
async function show(event?: MouseEvent){
  if(expanded.value)return;
  opener=event?.currentTarget instanceof HTMLButtonElement?event.currentTarget:trigger.value;
  zoomIndex.value=defaultZoom;wheelDelta=0;
  expanded.value=true;
  await nextTick();
  if(large.value)draw(large.value,zoom.value);
  redraw();dialog.value?.focus({preventScroll:true});
}
defineExpose({show});
function changeZoom(step:number){
  const index=Math.max(0,Math.min(zoomStops.length-1,zoomIndex.value+step));
  if(index===zoomIndex.value)return;
  zoomIndex.value=index;
  redraw();
}
function wheelZoom(e:WheelEvent){
  const pixels=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?120:1);
  if(!pixels)return;
  if(wheelDelta*pixels<0)wheelDelta=0;
  wheelDelta+=pixels;
  if(Math.abs(wheelDelta)<32)return;
  changeZoom(wheelDelta<0?1:-1);wheelDelta=0;
}
function zoomShortcut(e:KeyboardEvent){
  if(!expanded.value||!(e.ctrlKey||e.metaKey)||e.altKey)return;
  const step=['+','='].includes(e.key)?1:['-','−','_'].includes(e.key)?-1:0;
  if(step){e.preventDefault();e.stopPropagation();changeZoom(step)}
}
async function close(){
  expanded.value=false;held.clear();pointer=null;lastHover=null;leaveGlobe();
  await nextTick();redraw();opener?.focus({preventScroll:true});opener=null;
}
function key(e:KeyboardEvent){
  if(e.key==='Escape'){e.stopPropagation();e.preventDefault();void close();return}
  if(e.key.startsWith('Arrow')&&!(e.target instanceof HTMLSelectElement)){e.preventDefault();held.add(e.key);schedule()}
  if(e.key==='Tab'){
    const controls=Array.from(dialog.value?.querySelectorAll<HTMLElement>('button,select')??[]);
    if(!controls.length)return;
    const index=controls.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();controls[index===-1?(e.shiftKey?controls.length-1:0):(index+(e.shiftKey?-1:1)+controls.length)%controls.length].focus();
  }
}
function start(e:PointerEvent){if(e.button!==0)return;pointer=e.pointerId;lastHover=null;leaveGlobe();px=e.clientX;py=e.clientY;(e.currentTarget as Element).setPointerCapture(e.pointerId)}
function hoverAt(e:PointerEvent){
  if(e.pointerType==='touch'||e.buttons||pointer!==null)return;
  hover={x:e.clientX,y:e.clientY};hoverInPicker=false;needsLabels=true;schedule();
}
function move(e:PointerEvent){
  if(pointer===null){hoverAt(e);return}
  if(pointer!==e.pointerId)return;
  const gain=.008/zoom.value;
  lon-=(e.clientX-px)*gain;lat=Math.max(-1.55,Math.min(1.55,lat+(e.clientY-py)*gain));px=e.clientX;py=e.clientY;redraw();
}
function stop(){pointer=null;schedule()}
function blur(){held.clear();stop();lastHover=null;leaveGlobe()}
function visibility(){
  if(document.hidden){if(timer!==undefined)clearTimeout(timer);timer=undefined;last=0;blur()}
  else redraw();
}
let observer:ResizeObserver|undefined;
let workspace:HTMLElement|null=null;
let backdropPress:{x:number,y:number}|null=null;
function pressBackdrop(event:PointerEvent){
  backdropPress=null;
  if(event.isPrimary&&event.button===0&&trigger.value&&workspace&&hitsGlobe(trigger.value,workspace,event.clientX,event.clientY)){
    backdropPress={x:event.clientX,y:event.clientY};
  }
}
function cancelBackdrop(){backdropPress=null}
function clickBackdrop(event:MouseEvent){
  const press=backdropPress;
  cancelBackdrop();
  if(!press||!event.detail||event.defaultPrevented||!trigger.value||!workspace)return;
  if(Math.hypot(event.clientX-press.x,event.clientY-press.y)>8)return;
  if(hitsGlobe(trigger.value,workspace,event.clientX,event.clientY))void show();
}
onMounted(()=>{
  mounted=true;
  workspace=trigger.value?.closest<HTMLElement>('.workspace')??null;
  workspace?.addEventListener('pointerdown',pressBackdrop,true);
  workspace?.addEventListener('pointercancel',cancelBackdrop,true);
  workspace?.addEventListener('click',clickBackdrop);
  if(compact.value){observer=new ResizeObserver(redraw);observer.observe(compact.value)}
  window.addEventListener('keydown',zoomShortcut,true);
  window.addEventListener('resize',redraw);window.addEventListener('blur',blur);
  document.addEventListener('visibilitychange',visibility);motion.addEventListener('change',redraw);schedule();
  void import('./globeCountries.json').then(({default:atlas})=>{
    if(mounted){boundaries=projectable(atlas.lines);lookup=prepareCountryLookup(atlas);redraw()}
  }).catch(()=>{});
});
onUnmounted(()=>{
  mounted=false;if(timer!==undefined)clearTimeout(timer);observer?.disconnect();
  workspace?.removeEventListener('pointerdown',pressBackdrop,true);
  workspace?.removeEventListener('pointercancel',cancelBackdrop,true);
  workspace?.removeEventListener('click',clickBackdrop);
  window.removeEventListener('keydown',zoomShortcut,true);
  window.removeEventListener('resize',redraw);window.removeEventListener('blur',blur);
  document.removeEventListener('visibilitychange',visibility);motion.removeEventListener('change',redraw);
});
</script>
<template>
  <button ref="trigger" type="button" class="workspace-globe" :title="t('放大地球仪')" :aria-label="t('放大地球仪')" @click="$event.detail===0&&show($event)"><canvas ref="compact" aria-hidden="true"/></button>
  <Teleport to="body"><div v-if="expanded" class="globe-overlay" :class="{'globe-light':theme==='light'}" @click.self="close"><section ref="dialog" class="globe-dialog" tabindex="-1" role="dialog" aria-modal="true" :aria-label="t('地球仪')" @keydown="key" @keyup="held.delete($event.key)" @focusout="held.clear()">
    <header><h2>{{t('地球仪')}}</h2><button type="button" class="icon-btn" :aria-label="t('关闭')" @click="close"><X :size="21"/></button></header>
    <div class="globe-stage" @click.self="close" @wheel.prevent="wheelZoom">
      <div class="globe-surface">
        <canvas ref="large" :style="{clipPath:`circle(${Math.min(50,zoom*50)}%)`}" :aria-label="t('拖动地球仪')" @pointerenter="hoverAt" @pointerleave="leaveGlobe" @pointerdown="start" @pointermove="move" @pointerup="stop" @pointercancel="stop" @lostpointercapture="stop"/>
        <div class="globe-country-labels" :lang="nameLanguage">
          <span v-for="label in labels" :key="label.name" dir="auto" class="globe-country-label" :class="{'is-active':label.active}" :style="{left:label.x+'%',top:label.y+'%'}">{{label.name}}</span>
        </div>
      </div>
    </div>
    <aside class="globe-tools">
      <label class="globe-language" :title="t('国家名称语言')" @pointerenter="previewLastCountry" @focusin="previewLastCountry" @pointerleave="leavePicker" @focusout="leavePicker">
        <Languages :size="17" aria-hidden="true"/>
        <span>{{t('国家名称语言')}}</span>
        <select v-model="countryLanguage" :aria-label="t('国家名称语言')">
          <option value="">{{t('跟随界面语言')}}</option>
          <option v-for="item in languageOptions" :key="item.id" :value="item.id" :lang="item.id" dir="auto">{{item.name}}</option>
        </select>
      </label>
      <div class="globe-zoom" role="group" :aria-label="t('地球仪缩放')">
        <button type="button" :title="t('缩小')+' (Ctrl −)'" :aria-label="t('缩小')" :aria-disabled="zoomIndex===0" @click="changeZoom(-1)"><Minus :size="16" aria-hidden="true"/></button>
        <output aria-live="polite">{{zoomText}}</output>
        <button type="button" :title="t('放大')+' (Ctrl +)'" :aria-label="t('放大')" :aria-disabled="zoomIndex===zoomStops.length-1" @click="changeZoom(1)"><Plus :size="16" aria-hidden="true"/></button>
      </div>
    </aside>
    <p>{{t('悬停查看国家 · 拖动或用方向键旋转 · 滚轮或 Ctrl +／− 缩放 · Esc 关闭')}}</p>
  </section></div></Teleport>
</template>
<style scoped>
.workspace-globe { position:absolute; inset:auto; left:68.706%; top:50.222%; translate:-50% -50%; border:0; border-radius:50%; clip-path:circle(50%); width:36.24%; aspect-ratio:1; padding:0; background:transparent; pointer-events:auto; }
.workspace-globe:focus-visible {outline-offset:-5px;}
canvas { display:block; width:100%; height:100%; border-radius:50%; }
.globe-overlay { position:fixed; inset:0; z-index:50; overflow:hidden; background:#110c19da; }
.globe-dialog { --globe-gutter:clamp(10px,1.4vw,24px); position:relative; width:100%; height:100%; color:var(--globe-text,#f8e9f3); outline:0; }
.globe-overlay.globe-light { background:#f4edf0ed; --globe-text:#432e3e; --globe-float:#fdf3f5; --globe-edge:#a48298; --globe-selected:#733e5d; --globe-selected-text:#fff5f8; }
.globe-dialog header { position:absolute; z-index:1; inset:12px var(--globe-gutter) auto; display:flex; align-items:center; justify-content:space-between; pointer-events:none; }
.globe-dialog header :is(h2,button) { border:1px solid var(--globe-edge,#94728e); border-radius:7px; background:var(--globe-float,#241b2cee); }
.globe-dialog header h2 { padding:4px 9px; font-size:16px; }
.globe-dialog header button { display:grid; place-items:center; width:36px; height:36px; padding:0; pointer-events:auto; }
.globe-stage { position:absolute; inset:0; overflow:hidden; }
.globe-surface { position:absolute; top:50%; left:50%; width:calc(100% - 2 * var(--globe-gutter)); translate:-50% -50%; pointer-events:none; }
.globe-dialog canvas { width:100%; aspect-ratio:1; height:auto; cursor:grab; touch-action:none; clip-path:circle(50%); pointer-events:auto; }
.globe-dialog canvas:active { cursor:grabbing; }
.globe-country-labels { position:absolute; inset:0; overflow:hidden; pointer-events:none; }
.globe-country-label { position:absolute; translate:-50% -50%; border:1px solid var(--globe-edge,#94728e); border-radius:5px; padding:2px 6px; background:var(--globe-float,#241b2ce8); color:var(--globe-text,#f8e9f3); font-size:12px; line-height:1.3; max-width:min(186px,45%); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; box-shadow:0 2px 5px #21121e35; }
.globe-country-label.is-active { z-index:1; font-weight:700; background:var(--globe-selected,#d38db0); color:var(--globe-selected-text,#211320); border-color:var(--globe-selected,#d38db0); }
.globe-tools { position:absolute; inset-block-start:56px; inset-inline-end:var(--globe-gutter); display:grid; gap:7px; width:158px; }
.globe-language,.globe-zoom { border:1px solid var(--globe-edge,#94728e); border-radius:7px; background:var(--globe-float,#241b2cee); box-shadow:0 3px 14px #21121e32; }
.globe-language { display:grid; grid-template-columns:auto minmax(0,1fr); gap:4px 7px; align-items:center; padding:7px 9px; font-size:12px; }
.globe-zoom { display:grid; grid-template-columns:32px minmax(54px,1fr) 32px; align-items:center; padding:3px; text-align:center; font-variant-numeric:tabular-nums; }
.globe-zoom button { display:grid; place-items:center; height:32px; background:transparent; border:1px solid transparent; border-radius:4px; }
.globe-zoom button[aria-disabled='true'] { opacity:.4; cursor:default; }
.globe-zoom button[aria-disabled='false']:hover { border-color:var(--globe-edge,#94728e); }
.globe-language select { grid-column:2; min-width:0; max-width:100%; border:1px solid transparent; border-radius:3px; background:transparent; color:inherit; font-weight:650; font-size:13px; }
.globe-language select option { background:var(--globe-float,#241b2c); color:var(--globe-text,#f8e9f3); }
.globe-dialog p { position:absolute; bottom:10px; left:50%; translate:-50% 0; width:max-content; max-width:calc(100% - 2 * var(--globe-gutter)); padding:4px 9px; border-radius:5px; background:var(--globe-float,#241b2cee); text-align:center; font-size:12px; pointer-events:none; }
</style>
