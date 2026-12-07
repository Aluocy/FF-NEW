import { createApp } from 'vue';
import App from './App.vue';
import QuoteFloat from './quote/QuoteFloat.vue';
import './style.css';
createApp(new URLSearchParams(location.search).has('quoteFloat') ? QuoteFloat : App).mount('#app');
