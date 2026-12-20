import { readonly, shallowRef, watchEffect } from 'vue';
import { fonts } from './quote/typography';

export type WorkspaceTypography = {display:{font:string;scale:number};input:{font:string;size:number|null}};
export const displayScaleBounds = {min:75,max:150};
export const inputSizeBounds = {min:10,max:32};
export const defaultInputPreviewSize = 13;
export const systemWorkspaceFont = '"Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC", system-ui, sans-serif';
const key = 'chimon.desktop.workspace-typography';
const state = shallowRef<WorkspaceTypography|null>(null);
export const workspaceTypography = readonly(state);
export const defaultWorkspaceTypography = ():WorkspaceTypography => ({display:{font:'',scale:100},input:{font:'',size:null}});

function inRange(value:unknown,{min,max}:{min:number;max:number}):value is number {
  return typeof value==='number'&&Number.isInteger(value)&&value>=min&&value<=max;
}
function cleanFont(value:unknown):string {
  return fonts.find(font=>font.value===value)?.value??'';
}
function parse(raw:string|null):WorkspaceTypography|null {
  if(!raw)return null;
  try{
    const value=JSON.parse(raw);
    if(!value||typeof value!=='object')return null;
    const display=value.display, input=value.input;
    // Preserve existing input preferences as a fixed size, with 100% retaining each field's default.
    const legacySize=inRange(input?.scale,{min:85,max:125})&&input.scale!==100
      ? Math.round(defaultInputPreviewSize*input.scale/100) : null;
    return {
      display:{font:cleanFont(display?.font),scale:inRange(display?.scale,displayScaleBounds)?display.scale:100},
      input:{font:cleanFont(input?.font),size:input?.size===undefined?legacySize:inRange(input.size,inputSizeBounds)?input.size:null},
    };
  }catch{return null;}
}
export function saveWorkspaceTypography(value:WorkspaceTypography) {
  if(!inRange(value.display.scale,displayScaleBounds)||
    (value.input.size!==null&&!inRange(value.input.size,inputSizeBounds)))throw new RangeError('Typography value out of range.');
  const clean={
    display:{...value.display,font:cleanFont(value.display.font)},
    input:{...value.input,font:cleanFont(value.input.font)},
  };
  localStorage.setItem(key,JSON.stringify(clean));
  state.value=clean;
}
export function installWorkspaceTypography() {
  try{state.value=parse(localStorage.getItem(key));}catch{/* defaults */}
  watchEffect(()=>{
    const {style:root,dataset}=document.documentElement;
    for(const mode of ['display','input'] as const){
      const font=state.value?.[mode];
      if(font?.font)root.setProperty(`--ui-${mode}-font`,font.font);
      else root.removeProperty(`--ui-${mode}-font`);
    }
    root.setProperty('--ui-display-scale',String((state.value?.display.scale??100)/100));
    const size=state.value?.input.size;
    if(size!=null){
      root.setProperty('--ui-input-size',`${size}px`);
      dataset.fixedInputSize='';
    }else{
      root.removeProperty('--ui-input-size');
      delete dataset.fixedInputSize;
    }
  });
  window.addEventListener('storage',event=>{if(event.key===key||event.key===null)state.value=parse(event.newValue);});
}
export function applyWorkspaceFace<T extends {font:string;size:number}>(face:T,mode:keyof WorkspaceTypography):T {
  const preference=state.value;
  if(!preference)return face;
  const font=preference[mode].font||systemWorkspaceFont;
  const size=mode==='display'?face.size*preference.display.scale/100:preference.input.size??face.size;
  return {...face,font,size};
}
