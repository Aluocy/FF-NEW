<script setup lang="ts">
import { computed } from 'vue';
import { Moon, Sun } from 'lucide-vue-next';
import { useLocale } from './i18n';
import { theme, toggleTheme } from './theme';
const {t}=useLocale();
const label=computed(()=>t(theme.value==='dark'?'切换到浅色模式':'切换到深色模式'));
</script>

<template>
  <button type="button" class="theme-toggle connection" :aria-label="label" :title="label" @click="toggleTheme">
    <Sun v-if="theme==='dark'" :size="17" aria-hidden="true"/><Moon v-else :size="17" aria-hidden="true"/>
  </button>
</template>
