import { ref, watchEffect } from 'vue';

const key='chimon.desktop.theme';
export const theme=ref<'dark'|'light'>('dark');

export function installTheme(){
  try{theme.value=localStorage.getItem(key)==='light'?'light':'dark';}catch{/* default */}
  watchEffect(()=>{ document.documentElement.dataset.theme=theme.value; });
  window.addEventListener('storage',event=>{
    if(event.key===key||event.key===null)theme.value=event.newValue==='light'?'light':'dark';
  });
}

export function toggleTheme(){
  theme.value=theme.value==='dark'?'light':'dark';
  try{localStorage.setItem(key,theme.value);}catch{/* apply for this window */}
}
