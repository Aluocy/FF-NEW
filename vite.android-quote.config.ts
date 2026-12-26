import {defineConfig} from 'vite';
import vue from '@vitejs/plugin-vue';

export default defineConfig({
  plugins:[vue()],
  base:'./',
  publicDir:false,
  build:{
    target:'chrome107',
    outDir:'mobile/android-offline/app/build/generated/offlineAssets/quote',
    emptyOutDir:true,
    rollupOptions:{input:'offline-quote.html'},
  },
});
