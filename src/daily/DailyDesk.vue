<script setup lang="ts">
import { useLocale } from '../i18n';
const { t, locale } = useLocale();
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { ArrowRight, BriefcaseBusiness, ChevronLeft, ChevronRight, Moon, Plus } from 'lucide-vue-next';
import NoteCard from './NoteCard.vue';
import { mobile, mobileInvoke } from '../mobile/client';
import { dateKey, localDate, NOTE_LIMIT, type Board, type Change, type Lane } from './model';
import { notePalette } from './palette';
import './daily.css';

const props = defineProps<{active:boolean}>();
const native = '__TAURI_INTERNALS__' in window || mobile;
const request = mobile ? mobileInvoke : invoke;
const today = ref(dateKey(new Date()));
const day = ref(today.value);
const data = ref<Board|null>(null);
const loadedDay = ref('');
const busy = ref(false);
const reading = ref(false);
const error = ref('');
const status = ref('');
const doneOpen = reactive<Record<Lane,boolean>>({company:false,home:false});
const lastCompleted = ref<number|null>(null);
const drafts = reactive<Record<string, Partial<Record<Lane, string>>>>({});
const currentDrafts = computed(() => drafts[day.value]);
const board = computed(() => loadedDay.value===day.value ? data.value : null);
const palette = computed(() => notePalette(day.value));
const lanes = [
  { id:'company', label:'公司', icon:BriefcaseBusiness, placeholder:'例如：回客户报价、跟进未确认的舱位' },
  { id:'home', label:'家（晚上）', icon:Moon, placeholder:'例如：整理明早要带的资料' },
] as const;
const groups = computed(() => {
  const bins:Record<Lane,{pending:Board['notes'];done:Board['notes']}> = {
    company:{pending:[],done:[]}, home:{pending:[],done:[]}
  };
  for (const note of board.value?.notes??[]) bins[note.lane][note.done?'done':'pending'].push(note);
  return bins;
});
const selectedDate = computed(() => new Intl.DateTimeFormat(locale.value, {year:'numeric',month:'2-digit',day:'2-digit'}).format(localDate(day.value)));
const weekday = computed(() => new Intl.DateTimeFormat(locale.value,{weekday:'long'}).format(localDate(day.value)));
const previousLabel = computed(() => t(day.value===today.value ? '移到今天' : '移到这天'));
const laneLabel = (lane:Lane) => t(lane==='company'?'公司':'家（晚上）');
let sequence = 0;
let timer:number|undefined;

function syncToday() {
  const next=dateKey(new Date());
  if (next!==today.value) {
    if (day.value===today.value) chooseDay(next);
    today.value=next;
  }
}
function chooseDay(value:string) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value) || value<'0001-01-01' || dateKey(localDate(value))!==value) return;
  if (day.value!==value) {
    day.value=value;
    error.value='';
    status.value='';
    doneOpen.company=false;
    doneOpen.home=false;
    lastCompleted.value=null;
  }
}
function pickDate(event:Event) {
  const input=event.target as HTMLInputElement;
  chooseDay(input.value);
  if (input.value!==day.value) input.value=day.value;
}
function pickRecent(event:Event) {
  const select=event.target as HTMLSelectElement;
  chooseDay(select.value);
  select.value='';
}
function shiftDay(delta:number) {
  const next=localDate(day.value);
  next.setDate(next.getDate()+delta);
  chooseDay(dateKey(next));
}
function setDraft(lane:Lane,text:string) {
  (drafts[day.value]??={})[lane]=text;
}

async function load(quiet=false) {
  if (!native) return;
  const key=day.value, token=++sequence;
  reading.value=true;
  try {
    const result=await request<Board>('daily_board',{day:key});
    if (token!==sequence) return;
    data.value=result;
    loadedDay.value=key;
    error.value='';
  } catch (e) {
    if (!quiet&&token===sequence) error.value='读取便签失败：'+String(e);
  } finally {
    if (token===sequence) reading.value=false;
  }
}

async function mutate(action:Change) {
  if (busy.value || !native) return false;
  const key=day.value;
  const completionLane = action.kind==='setDone' && action.done ? board.value?.notes.find(n=>n.id===action.id)?.lane : undefined;
  busy.value=true;
  error.value='';
  status.value='';
  try {
    await request('daily_change',{action});
    if (day.value===key) {
      switch (action.kind) {
        case 'add': status.value='便签已保存'; break;
        case 'edit': status.value='便签已更新'; break;
        case 'setDone':
          status.value=action.done?'已标记完成':'已恢复待办';
          if (!mobile && completionLane) { doneOpen[completionLane]=true; lastCompleted.value=action.id; }
          break;
        case 'setPinned': status.value=action.pinned?'已置顶':'已取消置顶'; break;
        case 'moveForward': status.value=key; break;
        case 'delete': status.value='便签已删除'; break;
      }
    }
    await load();
    return true;
  } catch (e) {
    error.value='保存失败：'+String(e);
    return false;
  } finally { busy.value=false; }
}

async function add(lane:Lane) {
  const key=day.value, text=drafts[key]?.[lane]??'';
  if (!text.trim()) return;
  if (await mutate({kind:'add',day:key,lane,text}) && drafts[key]?.[lane]===text) {
    delete drafts[key][lane];
    if (!Object.keys(drafts[key]).length) delete drafts[key];
  }
}

watch([day,()=>props.active],([,active])=>{
  if (active) void load();
},{immediate:true});
onMounted(()=>{ timer=window.setInterval(()=>{syncToday();if(props.active&&!busy.value&&!reading.value&&!error.value)void load(true);},5_000); });
onUnmounted(()=>{ if (timer!==undefined) window.clearInterval(timer); });
</script>

<template>
  <section class="daily-desk" :class="{'daily-compact':!mobile}" aria-labelledby="daily-title">
    <header :class="mobile?'daily-heading':'daily-dayline daily-date-strip'">
      <div v-if="mobile"><p class="eyebrow"><span></span> 便签</p><h1 id="daily-title">每日工作</h1><p>随手记下要做的事，按日期分到公司和家里。</p></div>
      <div v-else class="daily-date-readout"><h1 id="daily-title" class="sr-only">{{ t('便签') }}</h1><time :datetime="day">{{ locale==='zh-CN'?day:selectedDate }}</time><span>{{weekday}}</span></div>
      <label v-if="!mobile&&board?.recent.length" class="daily-recent">{{ t('最近记录') }} <select :aria-label="t('跳到最近记录')" @change="pickRecent"><option value="">{{ t('选择日期') }}</option><option v-for="entry in board.recent" :key="entry.day" :value="entry.day">{{entry.day}} · {{ t(entry.pending?'{count} 条待办':'{count} 条已完成',{count:entry.pending||entry.total}) }}</option></select></label>
      <div class="daily-date-tools">
        <div class="daily-date-nav" role="group" :aria-label="t('选择便签日期')">
          <button type="button" class="icon-btn" :aria-label="t('前一天')" :title="t('前一天')" :disabled="day==='0001-01-01'" @click="shiftDay(-1)"><ChevronLeft :size="17" aria-hidden="true"/></button>
          <input type="date" :aria-label="t('便签日期')" min="0001-01-01" max="9999-12-31" :value="day" @change="pickDate">
          <button type="button" class="icon-btn" :aria-label="t('后一天')" :title="t('后一天')" :disabled="day==='9999-12-31'" @click="shiftDay(1)"><ChevronRight :size="17" aria-hidden="true"/></button>
        </div>
        <button type="button" class="btn subdued daily-today" :aria-pressed="day===today" @click="syncToday(); chooseDay(today)">{{ t('今天') }}</button>
      </div>
    </header>
    <p v-if="!native" class="daily-state">{{ t('请在 Windows 桌面版打开每日工作。') }}</p>
    <template v-else>
      <div v-if="error" class="daily-error" role="alert"><span>{{error}}</span><button type="button" class="btn subdued" :disabled="reading||busy" @click="load()">{{ t('重新读取') }}</button></div>
      <p v-if="!board&&reading" class="daily-state" role="status">{{ t('正在读取便签…') }}</p>
      <template v-if="board">
        <div v-if="mobile" class="daily-dayline">
          <div><time :datetime="day">{{day}}</time><span>{{weekday}}</span><span v-if="day===today" class="daily-current-label">{{ t('今天') }}</span></div>
          <label v-if="board.recent.length" class="daily-recent">{{ t('最近记录') }} <select :aria-label="t('跳到最近记录')" @change="pickRecent"><option value="">{{ t('选择日期') }}</option><option v-for="entry in board.recent" :key="entry.day" :value="entry.day">{{entry.day}} · {{ t(entry.pending?'{count} 条待办':'{count} 条已完成',{count:entry.pending||entry.total}) }}</option></select>
          </label>
        </div>
        <details v-if="board.earlierTotal" :key="day" class="daily-backlog">
          <summary><ChevronRight :size="15" aria-hidden="true"/><strong>{{ t('之前未完成') }}</strong><span>{{ t('{count} 条',{count:board.earlierTotal}) }}</span></summary>
          <div class="daily-backlog-content">
            <ul><li v-for="note in board.earlier" :key="note.id">
              <div><button type="button" class="text-btn" :aria-label="t('查看 {date} 的便签',{date:note.day})" @click="chooseDay(note.day)">{{note.day}}</button><span class="daily-backlog-lane" :data-lane="note.lane">{{laneLabel(note.lane)}}</span><p dir="auto">{{note.text}}</p></div>
              <button type="button" class="btn subdued" :disabled="busy" @click="mutate({kind:'moveForward',id:note.id,day})">{{previousLabel}}<ArrowRight :size="14" aria-hidden="true"/></button>
            </li></ul>
            <p v-if="board.earlierTotal>board.earlier.length" class="daily-muted">{{ t('这里显示最近的 {count} 条，可切换到更早的日期查看其余便签。',{count:board.earlier.length}) }}</p>
          </div>
        </details>
        <div class="daily-columns">
          <section v-for="lane in lanes" :key="lane.id" class="daily-lane" :data-lane="lane.id" :data-tone="mobile?undefined:palette[lane.id]" :aria-labelledby="'daily-lane-'+lane.id">
            <header><span class="daily-lane-icon" :title="laneLabel(lane.id)"><component :is="lane.icon" :size="18" aria-hidden="true"/></span><h2 :id="'daily-lane-'+lane.id" :class="{'sr-only':!mobile}">{{laneLabel(lane.id)}}</h2><small>{{ t('{count} 条待办',{count:groups[lane.id].pending.length}) }}</small></header>
            <form class="daily-compose" @submit.prevent="add(lane.id)">
              <textarea dir="auto" :value="currentDrafts?.[lane.id]??''" :aria-label="t('新增{lane}便签内容',{lane:laneLabel(lane.id)})" :placeholder="t(lane.placeholder)" :maxlength="NOTE_LIMIT" rows="2" @input="setDraft(lane.id,($event.target as HTMLTextAreaElement).value)" @keydown.ctrl.enter.prevent="add(lane.id)" @keydown.meta.enter.prevent="add(lane.id)"/>
              <div><kbd :title="t('快捷添加')">Ctrl + Enter</kbd><button class="btn subdued" :disabled="busy||!currentDrafts?.[lane.id]?.trim()"><Plus :size="15" aria-hidden="true"/>{{ t('添加便签') }}</button></div>
            </form>
            <div v-if="groups[lane.id].pending.length" class="daily-stack">
              <NoteCard v-for="note in groups[lane.id].pending" :key="note.id" :note="note" :busy="busy" :mutate="mutate" :inline-complete="!mobile"/>
            </div>
            <p v-else class="daily-empty">{{groups[lane.id].done.length?t('待办已清空。'):t('这天还没有待办。')}}</p>
            <details v-if="groups[lane.id].done.length" :key="day" class="daily-done" :open="!mobile&&doneOpen[lane.id]" @toggle="!mobile&&(doneOpen[lane.id]=($event.target as HTMLDetailsElement).open)">
              <summary>{{ t('已完成') }} <span>{{ t('{count} 条',{count:groups[lane.id].done.length}) }}</span></summary>
              <div class="daily-stack"><NoteCard v-for="note in groups[lane.id].done" :key="note.id" :note="note" :busy="busy" :mutate="mutate" :inline-complete="!mobile" :completion-flash="!mobile&&lastCompleted===note.id"/></div>
            </details>
          </section>
        </div>
      </template>
      <div class="daily-foot"><span>{{mobile?'连接到电脑测试版的便签':t('保存在此电脑')}}</span><span role="status">{{/^\d{4}-\d{2}-\d{2}$/.test(status)?t('已移到 {date}',{date:status}):t(status)}}</span></div>
    </template>
  </section>
</template>
