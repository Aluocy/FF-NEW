import { createApp } from 'vue';
import App from './App.vue';
import { installDesktopLocale } from './i18n';
import { installWorkspaceTypography } from './workspaceTypography';
import { installTheme } from './theme';
import { mobile } from './mobile/client';
import { isTauri } from '@tauri-apps/api/core';
import { installDesktopClose } from './desktopClose';
import './style.css';
import './chrome.css';
import './select.css';
import './theme.css';
if (mobile) {
  void import('./mobile/MobileDesk.vue').then(({default:MobileDesk})=>createApp(MobileDesk).mount('#app'));
} else {
  document.documentElement.dataset.desktopUi = '';
  installWorkspaceTypography();
  installTheme();
  const detached = new URLSearchParams(location.search).has('quoteFloat');
  if(detached){void import('./quote/QuoteFloat.vue').then(({default:Float})=>{const app=createApp(Float);installDesktopLocale(app,true);app.mount('#app');});}
  else {
    if(isTauri())void installDesktopClose().catch(console.error);
    const desktop=createApp(App);installDesktopLocale(desktop,false);desktop.mount('#app');
  }
}
