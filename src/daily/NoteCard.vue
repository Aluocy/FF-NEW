<script setup lang="ts">
import { useLocale } from '../i18n';
const { t, locale } = useLocale();
import { nextTick, ref } from 'vue';
import { Circle, CircleCheck, Pencil, Pin, Trash2 } from 'lucide-vue-next';
import { NOTE_LIMIT, type Change, type Note } from './model';

const props = defineProps<{
  note: Note;
  busy: boolean;
  inlineComplete?: boolean;
  completionFlash?: boolean;
  selecting?: boolean;
  selected?: boolean;
  mutate: (action: Change) => Promise<boolean>;
}>();
const emit=defineEmits<{select:[id:number]}>();
const draft = ref<string|null>(null);
const expanded=ref(false);
const editBox = ref<HTMLTextAreaElement|null>(null);
const remove = ref(false);

async function beginEdit() {
  remove.value = false;
  draft.value = props.note.text;
  await nextTick();
  editBox.value?.focus();
}

async function save() {
  if (draft.value === null || !draft.value.trim()) return;
  if (await props.mutate({ kind: 'edit', id: props.note.id, text: draft.value })) draft.value = null;
}
</script>

<template>
  <article class="daily-card" :data-note-id="note.id" :class="{'is-done':note.done,'is-pinned':note.pinned,'just-completed':completionFlash}">
    <span class="daily-sort-grip" :title="t('长按拖动排序')" aria-hidden="true">⠿</span>
    <form v-if="draft!==null" class="daily-edit" @submit.prevent="save">
      <textarea ref="editBox" v-model="draft" :aria-label="t('编辑便签内容')" :maxlength="NOTE_LIMIT" rows="3" :disabled="busy" @keydown.ctrl.enter.prevent="save" @keydown.meta.enter.prevent="save"/>
      <div class="daily-card-actions"><button type="button" class="btn subdued" :disabled="busy" @click="draft=null">{{ t('取消') }}</button><button class="btn primary" :disabled="busy||!draft.trim()">{{ t('保存') }}</button></div>
    </form>
    <template v-else>
      <div class="daily-card-main">
        <input v-if="selecting" type="checkbox" :checked="selected" :aria-label="t('选择便签')" @change="emit('select',note.id)">
        <input v-if="!inlineComplete" type="checkbox" :checked="note.done" :disabled="busy||remove" :aria-label="note.done?t('恢复为待办'):t('标记完成')" :aria-describedby="'daily-note-'+note.id" @click.prevent="mutate({kind:'setDone',id:note.id,done:!note.done})">
        <p :id="'daily-note-'+note.id" dir="auto" :class="{'daily-note-summary':!expanded}">{{note.text}}</p>
      </div>
      <div class="daily-stamp"><time v-if="note.updatedAt" :datetime="new Date(note.updatedAt*1000).toISOString()" :title="t('最后保存时间')">{{new Intl.DateTimeFormat(locale,{year:'numeric',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit',second:'2-digit',hourCycle:'h23'}).format(note.updatedAt*1000)}}</time><span v-else>{{t('无历史保存时间')}}</span><button v-if="note.text.length>45||note.text.split('\n').length>2" class="text-btn" type="button" :aria-expanded="expanded" @click="expanded=!expanded">{{ t(expanded?'收起':'展开全文') }}</button></div>
      <div v-if="remove" class="daily-card-actions daily-remove">
        <span>{{ t('删除这张便签？') }}</span><button type="button" class="text-btn" :disabled="busy" @click="remove=false">{{ t('取消') }}</button><button type="button" class="btn pink-outline" :disabled="busy" @click="mutate({kind:'delete',id:note.id})">{{ t('确认删除') }}</button>
      </div>
      <div v-else class="daily-card-actions">
        <button v-if="inlineComplete" type="button" role="checkbox" class="icon-btn daily-complete" :aria-checked="note.done" :aria-label="note.done?t('恢复为待办'):t('标记完成')" :title="note.done?t('恢复为待办'):t('标记完成')" :aria-describedby="'daily-note-'+note.id" :disabled="busy" @click="mutate({kind:'setDone',id:note.id,done:!note.done})"><component :is="note.done?CircleCheck:Circle" :size="16" aria-hidden="true"/></button>
        <button type="button" class="icon-btn daily-pin" :aria-label="t('置顶便签')" :aria-pressed="note.pinned" :title="note.pinned?t('取消置顶'):t('置顶便签')" :disabled="busy" @click="mutate({kind:'setPinned',id:note.id,pinned:!note.pinned})"><Pin :size="15" aria-hidden="true"/></button>
        <button type="button" class="icon-btn" :title="t('编辑便签')" :aria-label="t('编辑便签')" :disabled="busy" @click="beginEdit"><Pencil :size="15" aria-hidden="true"/></button>
        <button type="button" class="icon-btn" :title="t('删除便签')" :aria-label="t('删除便签')" :disabled="busy" @click="remove=true"><Trash2 :size="15" aria-hidden="true"/></button>
      </div>
    </template>
  </article>
</template>
