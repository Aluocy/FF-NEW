<script setup lang="ts">
import { Globe, ChevronDown } from 'lucide-vue-next';
import { languages, useLocale } from './index';
const { locale, current, t } = useLocale();
</script>

<template>
  <label class="language-switcher connection" dir="ltr">
    <Globe :size="15" aria-hidden="true"/>
    <span class="language-current" :lang="current.id" aria-hidden="true">{{ current.label }}</span>
    <select v-model="locale" :aria-label="t('界面语言')" :title="t('切换界面语言')">
      <option v-for="language in languages" :key="language.id" :value="language.id" :lang="language.id" dir="ltr">{{ language.label }}</option>
    </select>
    <ChevronDown class="language-chevron" :size="13" aria-hidden="true"/>
  </label>
</template>

<style scoped>
.language-switcher {
  position:relative; display:flex; align-items:center; gap:7px;
  min-height:30px; padding:4px 8px; max-width:100%; color:#efd0e1; cursor:pointer;
  background:var(--ui-paper); border:1px solid var(--ui-lip); border-radius:var(--ui-corner); box-shadow:var(--ui-bevel);
}
.language-switcher svg { flex: none; }
.language-current { overflow-wrap: anywhere; line-height: 1.25; }
.language-chevron { margin-inline-start: auto; color: var(--muted); }
.language-switcher select {
  position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer;
}
.language-switcher :is(select,option) { direction:ltr; text-align:left; }
.language-switcher:hover, .language-switcher:has(select:focus-visible) { border-color: var(--ui-lip); background: var(--ui-selected); }
.language-switcher:has(select:focus-visible) { outline: 2px solid var(--pink); outline-offset: -2px; }
@media (max-width: 650px) { .language-switcher { min-height: 26px; gap: 4px; } }
</style>
