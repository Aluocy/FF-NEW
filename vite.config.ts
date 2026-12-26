import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
export default defineConfig({plugins:[vue()],build:{rollupOptions:{input:{main:'index.html',float:'quote-float.html'}}},server:{port:1420,strictPort:true,watch:{ignored:['**/src-tauri/target/**','**/creative/target/**','**/creative/web/dist/**','**/mobile/android-offline/**/build/**','**/releases/**']}},clearScreen:false});
