import {createApp} from 'vue';
import App from './App.vue';
import ImageStudio from './ImageStudio.vue';
import './style.css';
const image=new URLSearchParams(window.location.search).get('studio')==='image';
if(image)document.title='生图工作台';
createApp(image?ImageStudio:App).mount('#app');
