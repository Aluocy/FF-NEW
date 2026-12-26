<script setup lang="ts">
import { computed, ref } from 'vue';
import { Plus, Sparkles, Upload, X } from 'lucide-vue-next';
import { cardKinds, cardViews, viewLabels, type CardKind, type CardView, type ReferenceCard } from './referenceCards';

type GenerationJob = {
  id: string; episodeId: string; type: 'card_plan' | 'card_image'; state: string; error?: string;
  result?: { cardIds?: string[]; imageJobIds?: string[]; alreadyActive?: number; submissionUnknown?: number };
  cardImage?: { cardId: string; title: string; label: string };
};
type ImageAsset = { id: string; name: string; mime: string };
const props = defineProps<{
  seriesId: string;
  episodeId: string;
  generationJobs: GenerationJob[];
  generate: () => Promise<void>;
  cards: ReferenceCard[];
  images: ImageAsset[];
  request: (url: string, method?: string, data?: unknown) => Promise<ReferenceCard>;
  refresh: () => Promise<void>;
}>();
const emit = defineEmits<{ close: [] }>();
const draft = ref<ReferenceCard>();
const uploadInput = ref<HTMLInputElement>();
const imageView = ref<CardView>('front');
const existingImage = ref('');
const busy = ref(false);
const error = ref('');
const notice = ref('');
const latestPlan = computed(() => props.generationJobs.find(job => job.type === 'card_plan' && job.episodeId === props.episodeId));
const planRunning = computed(() => ['queued','running'].includes(latestPlan.value?.state ?? ''));
const latestImages = computed(() => {
  const ids = new Set(latestPlan.value?.result?.imageJobIds ?? []);
  return props.generationJobs.filter(job => ids.has(job.id));
});
const imagesFinished = computed(() => latestImages.value.filter(job => job.state === 'succeeded').length);
const failedImages = computed(() => latestImages.value.filter(job => ['failed','interrupted','cancelled','submission_unknown'].includes(job.state)));
const activeImages = computed(() => props.generationJobs.filter(job => job.type === 'card_image' && ['queued','running'].includes(job.state)).length);
async function generate() {
  await handle(async () => {
    await props.generate();
    notice.value = '已提交参考卡生成。';
  });
}
const endpoint = computed(() => '/series/' + props.seriesId + '/reference-cards');
const available = computed(() => {
  const used = new Set(props.cards.flatMap(card => card.images.map(image => image.assetId)));
  for (const image of draft.value?.images ?? []) used.add(image.assetId);
  return props.images.filter(image => !used.has(image.id));
});
const imageSrc = (id: string) => '/media/' + id;
function resetForm() {
  error.value = '';
  notice.value = '';
  existingImage.value = '';
  if (draft.value) imageView.value = cardViews[draft.value.kind][0];
}
function start(kind: CardKind) {
  draft.value = { id: '', seriesId: props.seriesId, revision: 0, kind, title: '', note: '', images: [] };
  resetForm();
}
function open(card: ReferenceCard) {
  draft.value = { ...card, images: card.images.map(image => ({ ...image })) };
  resetForm();
}
function addImage(id: string, view: CardView) {
  const images = draft.value?.images;
  if (id && images && images.length < 32 && !images.some(image => image.assetId === id)) {
    images.push({ assetId: id, view, note: '' });
  }
  existingImage.value = '';
  notice.value = '';
}
async function handle(action: () => Promise<void>) {
  busy.value = true;
  error.value = '';
  notice.value = '';
  try { await action(); }
  catch (err) { error.value = err instanceof Error ? err.message : String(err); }
  finally { busy.value = false; }
}
async function upload(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = '';
  if (!draft.value || !files.length) return;
  const view = imageView.value;
  await handle(async () => {
    if (files.length + (draft.value?.images.length ?? 0) > 32) throw Error('一张卡最多收录 32 张图片');
    try {
      for (const file of files) {
        const query = new URLSearchParams({ seriesId: props.seriesId, kind: 'card_reference', name: file.name });
        const response = await fetch('/api/uploads?' + query, {
          method: 'POST', headers: { 'X-Workbench-Request': '1', 'Content-Type': 'application/octet-stream' }, body: file,
        });
        const image = await response.json();
        if (!response.ok) throw Error(image.error || '图片上传失败');
        addImage(image.id, view);
      }
      notice.value = '图片已上传，请保存卡片。';
    } finally { await props.refresh(); }
  });
}
async function save() {
  const card = draft.value;
  if (!card) return;
  await handle(async () => {
    const stored = await props.request(endpoint.value + (card.id ? '/' + card.id : ''), card.id ? 'PATCH' : 'POST', card);
    open(stored);
    await props.refresh();
    notice.value = '参考卡已保存';
  });
}
async function remove() {
  const card = draft.value;
  if (!card?.id || !confirm('删除这张参考卡？图片会继续保留在作品素材里。')) return;
  await handle(async () => {
    await props.request(endpoint.value + '/' + card.id, 'DELETE', { revision: card.revision });
    draft.value = undefined;
    await props.refresh();
    notice.value = '参考卡已删除';
  });
}
</script>

<template>
  <aside class="floating-panel script-panel cards-panel">
    <div class="panel-heading">
      <h2>参考卡</h2>
      <button class="icon" type="button" title="关闭参考卡" :disabled="busy" @click="emit('close')"><X :size="18" /></button>
    </div>
    <button class="primary wide" type="button" :disabled="busy || !episodeId || planRunning" @click="generate">
      <Sparkles :size="16" />{{ planRunning ? '正在提取本集参考卡' : '自动生成本集参考卡' }}
    </button>
    <p class="hint">根据作品设定和本集剧本生成图片，同一作品后续各集可复用。</p>
    <p v-if="latestPlan?.error" class="card-error" role="alert">{{ latestPlan.error }}</p>
    <p v-if="latestPlan?.result" class="hint" role="status">
      本集提取 {{ latestPlan.result.cardIds?.length ?? 0 }} 张卡片。<template v-if="latestImages.length">新增视图 {{ imagesFinished }} / {{ latestImages.length }} 完成。</template>
      <template v-else-if="!latestPlan.result.alreadyActive && !latestPlan.result.submissionUnknown && latestPlan.result.cardIds?.length">已从作品复用现有图片。</template>
      <template v-if="latestPlan.result.submissionUnknown">有 {{ latestPlan.result.submissionUnknown }} 项需核对模型端提交状态。</template>
    </p>
    <p v-if="activeImages" class="hint" role="status">作品共有 {{ activeImages }} 张参考图正在排队或生成。</p>
    <details v-if="failedImages.length">
      <summary>{{ failedImages.length }} 张参考图未完成</summary>
      <p v-for="job in failedImages" :key="job.id" class="card-error">{{ job.cardImage?.title }} · {{ job.cardImage?.label }} — {{ job.error || '生成已中断' }}</p>
    </details>
    <div class="card-actions">
      <button v-for="(label, kind) in cardKinds" :key="kind" type="button" class="subtle small" :disabled="busy" @click="start(kind)"><Plus :size="14" />{{ label }}</button>
    </div>
    <p v-if="!cards.length && !draft" class="hint">自动生成完成后，人物、道具和服装会出现在这里。</p>
    <div v-if="cards.length" class="cards-list">
      <button v-for="card in cards" :key="card.id" class="card-tile" type="button" :aria-pressed="draft?.id === card.id" :disabled="busy" @click="open(card)">
        <img v-if="card.images[0]" :src="imageSrc(card.images[0].assetId)" alt="" loading="lazy">
        <span><strong>{{ card.title }}</strong><small>{{ cardKinds[card.kind] }} · {{ card.images.length }} 张</small></span>
      </button>
    </div>
    <p v-if="error" class="card-error" role="alert">{{ error }}</p>
    <p v-if="notice" class="hint" role="status">{{ notice }}</p>
    <fieldset v-if="draft" :disabled="busy">
      <legend>{{ cardKinds[draft.kind] }}</legend>
      <label>名称<input v-model="draft.title" maxlength="100"></label>
      <label>设定说明<textarea v-model="draft.note" maxlength="2000" rows="3"
        :placeholder="draft.kind === 'character' ? '记录五官、体型等稳定身份特征' : draft.kind === 'costume' ? '记录服装款式、面料、配饰和适用剧情状态' : '记录轮廓、材质、大小、操作方式与当前状态'" /></label>
      <div v-for="image in draft.images" :key="image.assetId" class="card-image">
        <a :href="imageSrc(image.assetId)" target="_blank" rel="noopener"><img :src="imageSrc(image.assetId)" alt="查看参考原图" loading="lazy"></a>
        <div>
          <label>图片用途<select v-model="image.view"><option v-for="view in cardViews[draft.kind]" :key="view" :value="view">{{ viewLabels[view] }}</option></select></label>
          <label>图片说明<input v-model="image.note" maxlength="500" placeholder="例如：左手疤痕、雨后湿衣"></label>
        </div>
        <button class="icon" type="button" title="从卡片移除图片" @click="draft.images = draft.images.filter(item => item.assetId !== image.assetId)"><X :size="15" /></button>
      </div>
      <label>添加图片的用途<select v-model="imageView"><option v-for="view in cardViews[draft.kind]" :key="view" :value="view">{{ viewLabels[view] }}</option></select></label>
      <input ref="uploadInput" type="file" accept=".png,.jpg,.jpeg,.webp" multiple hidden @change="upload">
      <button class="subtle wide" type="button" :disabled="draft.images.length >= 32" @click="uploadInput?.click()"><Upload :size="15" />上传图片</button>
      <label v-if="available.length">从作品素材挑选<select v-model="existingImage"><option value="">选择图片</option><option v-for="image in available" :key="image.id" :value="image.id">{{ image.name }}</option></select></label>
      <button v-if="available.length" class="subtle small" type="button" :disabled="!existingImage || draft.images.length >= 32" @click="addImage(existingImage, imageView)">加入参考卡</button>
      <div class="button-row">
        <button v-if="draft.id" class="subtle danger" type="button" @click="remove">删除卡片</button>
        <button class="primary" type="button" :disabled="!draft.title.trim()" @click="save">保存卡片</button>
      </div>
    </fieldset>
  </aside>
</template>

<style scoped>
.card-actions { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 12px; }
.cards-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; max-height: 220px; overflow: auto; margin-bottom: 14px; }
.card-tile { min-width: 0; justify-content: flex-start; border: 1px solid var(--border); border-radius: 7px; padding: 7px; text-align: left; }
.card-tile[aria-pressed='true'] { border-color: var(--accent); }
.card-tile img { width: 32px; height: 36px; object-fit: cover; border-radius: 4px; }
.card-tile span { display: grid; gap: 3px; min-width: 0; overflow-wrap: anywhere; }
.card-tile small { color: var(--muted); }
fieldset { min-width: 0; padding: 0; border: 0; }
legend { font-weight: 600; }
.card-image { display: grid; grid-template-columns: 62px minmax(0, 1fr) 25px; align-items: center; gap: 8px; padding: 8px 0; border-bottom: 1px solid var(--border); }
.card-image img { display: block; width: 62px; height: 70px; object-fit: contain; background: #131417; border-radius: 5px; }
.card-image label { margin: 4px 0; gap: 3px; }
.card-image .icon { width: 25px; }
.card-error { overflow-wrap: anywhere; color: #e6ad9c; margin: 8px 0; }
</style>
