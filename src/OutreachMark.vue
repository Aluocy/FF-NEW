<script setup lang="ts">
import {onMounted,onUnmounted,ref,useId} from 'vue';
import {orbitPath, orbitAircraft} from './globeOrbits';
const id=useId();
const outerOrbit=[133,51,-23] as const;
const inner=orbitPath(117,38,26), outer=orbitPath(...outerOrbit);
const initialAngle=2.72;
const plane=ref<SVGGElement|null>(null),planeLayer=ref<SVGGElement|null>(null);
const horizon='url(#'+id+'-horizon)';
const motion=matchMedia('(prefers-reduced-motion: reduce)');
let angle=initialAngle,previous=0,frame=0,wasBehind=false;
function fly(now:number){
  if(previous===0||now-previous>=40){
    const dt=previous?Math.min(100,now-previous):0;
    previous=now;
    angle=(angle+dt*2*Math.PI/(motion.matches?40000:23000))%(2*Math.PI);
    plane.value?.setAttribute('transform',orbitAircraft(...outerOrbit,angle));
    const behind=angle>=Math.PI;
    if(behind!==wasBehind){
      if(behind)planeLayer.value?.setAttribute('mask',horizon);
      else planeLayer.value?.removeAttribute('mask');
      wasBehind=behind;
    }
  }
  frame=requestAnimationFrame(fly);
}
onMounted(()=>{frame=requestAnimationFrame(fly)});
onUnmounted(()=>cancelAnimationFrame(frame));
const aircraft='M0-14 C1.3-14 2.2-11.1 2.2-8.8 L2.2-3.3 13.2 4.7 13.2 7.1 2.2 3.5 2.2 8.8 6 11.8 6 13.2 0 11.3-6 13.2-6 11.8-2.2 8.8-2.2 3.5-13.2 7.1-13.2 4.7-2.2-3.3-2.2-8.8 C-2.2-11.1-1.3-14 0-14Z';
const stars=[[125,99,1.0],[147,43,.65],[157,156,.9],[207,37,1.15],[225,190,.7],[374,25,.8],[395,209,1.0],[415,61,.7]];
</script>

<template>
  <svg class="outreach-mark" viewBox="0 0 425 225" fill="none" aria-hidden="true" focusable="false">
    <defs>
      <mask :id="id+'-horizon'" x="0" y="0" width="425" height="225" maskUnits="userSpaceOnUse">
        <rect width="425" height="225" fill="white"/>
        <circle cx="292" cy="113" r="77.2" fill="black"/>
      </mask>
      <linearGradient :id="id+'-near-outer'" x1="145" y1="162" x2="418" y2="108" gradientUnits="userSpaceOnUse">
        <stop stop-color="var(--orbit-rose)" stop-opacity=".08"/><stop offset=".27" stop-color="var(--orbit-rose)" stop-opacity=".55"/>
        <stop offset=".65" stop-color="var(--orbit-light)"/><stop offset="1" stop-color="var(--orbit-gold)" stop-opacity=".34"/>
      </linearGradient>
      <linearGradient :id="id+'-near-inner'" x1="175" y1="74" x2="411" y2="155" gradientUnits="userSpaceOnUse">
        <stop stop-color="var(--orbit-lilac)" stop-opacity=".18"/><stop offset=".54" stop-color="var(--orbit-lilac)" stop-opacity=".58"/>
        <stop offset="1" stop-color="var(--orbit-rose)" stop-opacity=".15"/>
      </linearGradient>
      <linearGradient :id="id+'-far'" x1="177" y1="47" x2="414" y2="145" gradientUnits="userSpaceOnUse">
        <stop stop-color="var(--orbit-lilac)" stop-opacity=".25"/><stop offset=".51" stop-color="var(--orbit-lilac)" stop-opacity=".67"/>
        <stop offset="1" stop-color="var(--orbit-rose)" stop-opacity=".22"/>
      </linearGradient>
    </defs>
    <g class="orbit-stars" :mask="'url(#'+id+'-horizon)'">
      <circle v-for="[x,y,r] in stars" :key="x" :cx="x" :cy="y" :r="r"/>
    </g>
    <g class="orbit-far" :stroke="'url(#'+id+'-far)'" :mask="'url(#'+id+'-horizon)'">
      <path class="track outer" :d="outer.far" :style="{'--phase':outer.phase+'px'}"/>
      <path class="track inner" :d="inner.far" :style="{'--phase':inner.phase+'px'}"/>
    </g>
    <path class="track outer orbit-halo" :stroke="'url(#'+id+'-near-outer)'" :d="outer.near"/>
    <path class="track outer near-outer" :stroke="'url(#'+id+'-near-outer)'" :d="outer.near"/>
    <path class="track inner near-inner" :stroke="'url(#'+id+'-near-inner)'" :d="inner.near"/>
    <g ref="planeLayer"><g ref="plane" class="orbit-aircraft" :transform="orbitAircraft(...outerOrbit,initialAngle)">
      <path :d="aircraft"/><path class="aircraft-detail" d="M0-8.2v6.4m-6.7 4.7v2.6m13.4-2.6v2.6"/>
    </g></g>
  </svg>
</template>

<style scoped>
.outreach-mark {
  display:block; width:170px; height:auto; aspect-ratio:425 / 225; overflow:visible;
  --orbit-rose:#bf80a4; --orbit-light:#eec2db; --orbit-gold:#e7bd94; --orbit-lilac:#b69ccf;
  --orbit-air:#ecd3e5; --orbit-edge:#694663;
}
:global(html[data-theme='light']) .outreach-mark {
  --orbit-rose:#95567e; --orbit-light:#945a86; --orbit-gold:#ae794a; --orbit-lilac:#80689b;
  --orbit-air:#fff5f9; --orbit-edge:#88516f;
}
.orbit-stars { fill:var(--orbit-lilac); opacity:.28; }
.track { stroke-linecap:round; stroke-dasharray:var(--dash); animation:orbit-flow var(--speed) linear infinite; }
.outer { --dash:16 7 4 7; --step:-34px; --speed:1.65s; }
.inner { --dash:8 8 3 7; --step:26px; --speed:2.7s; }
.orbit-far { opacity:.78; stroke-width:.9; }
.orbit-far .inner { opacity:.66; }
.orbit-halo { stroke-width:5.4; opacity:.15; }
.near-outer { stroke-width:2.5; }
.near-inner { stroke-width:1.6; }
.orbit-aircraft { fill:var(--orbit-air); stroke:var(--orbit-edge); stroke-width:.95; stroke-linejoin:round; opacity:.92; filter:drop-shadow(0 1px 3px #17101c68); }
.aircraft-detail { fill:none; stroke-width:.78; stroke-linecap:round; }
@media (prefers-reduced-motion:reduce) { .track { animation-duration:calc(var(--speed) * 1.8); } }
@keyframes orbit-flow { from { stroke-dashoffset:var(--phase,0px); } to { stroke-dashoffset:calc(var(--phase,0px) + var(--step)); } }
</style>
