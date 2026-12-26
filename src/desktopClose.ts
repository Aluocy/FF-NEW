import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { ref } from 'vue';
import { closeWithLegacyHost, createDesktopClose } from './quote/writeQueue';

let beforeClose: (() => Promise<boolean>) | undefined;
export const desktopCloseError = ref('');
export const desktopClosing = ref(false);

export function registerDesktopCloseWork(work: () => Promise<boolean>) {
  beforeClose = work;
  return () => { if (beforeClose === work) beforeClose = undefined; };
}

export async function installDesktopClose() {
  const window=getCurrentWindow();
  let unlisten: (()=>void)|undefined;
  const destroy=closeWithLegacyHost(()=>invoke('finish_desktop_close'),async()=>{
    await unlisten?.();
    unlisten=undefined;
    try { await window.close(); }
    catch(error){ unlisten=await listen(); throw error; }
  });
  const close = createDesktopClose(() => beforeClose?.() ?? Promise.resolve(true),
    destroy, message => { desktopCloseError.value = message; }, value => { desktopClosing.value = value; });
  const listen=()=>window.onCloseRequested(event => {
    event.preventDefault();
    return close();
  });
  unlisten=await listen();
  return ()=>unlisten?.();
}
