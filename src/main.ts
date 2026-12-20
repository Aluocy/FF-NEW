import { createApp } from 'vue';
import App from './App.vue';
import QuoteFloat from './quote/QuoteFloat.vue';
import { installDesktopLocale } from './i18n';
import { installWorkspaceTypography } from './workspaceTypography';
import { installTheme } from './theme';
import { mobile } from './mobile/client';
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
  const desktop = createApp(detached ? QuoteFloat : App);
  installDesktopLocale(desktop, detached);
  desktop.mount('#app');
}
