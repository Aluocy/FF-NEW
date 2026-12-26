import {createApp} from 'vue';
import {installDesktopLocale} from './i18n';
import {installWorkspaceTypography} from './workspaceTypography';
import {installTheme} from './theme';
import './style.css';
import './chrome.css';
import './theme.css';

document.documentElement.dataset.desktopUi='';
installWorkspaceTypography();
installTheme();

void import('./quote/QuoteFloat.vue').then(({default:Float})=>{
  const app=createApp(Float);
  installDesktopLocale(app,true);
  app.mount('#app');
});
