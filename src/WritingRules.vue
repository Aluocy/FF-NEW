<script setup lang="ts">
import { useLocale } from './i18n';
const { t } = useLocale();
import type {WritingRules} from './writing';
const props=defineProps<{disabled?:boolean}>();
const rules=defineModel<WritingRules>({required:true});
</script>
<template>
  <div class="rule-editor">
    <fieldset :disabled="props.disabled"><legend><label><input v-model="rules.introRequired" type="checkbox"> {{ t('必写公司介绍') }}</label></legend>
      <div class="rule-grid"><label class="field">{{ t('发件人') }}<input v-model="rules.sender" maxlength="100"></label><label class="field">{{ t('公司名') }}<input v-model="rules.company" maxlength="180"></label></div>
      <label class="field">{{ t('分支城市（用逗号分隔）') }}<input v-model="rules.offices" maxlength="500"></label>
      <label class="field">{{ t('介绍说明') }}<textarea v-model="rules.introDetails" rows="2" maxlength="700"/></label>
    </fieldset>
    <fieldset :disabled="props.disabled"><legend><label><input v-model="rules.routesRequired" type="checkbox"> {{ t('必写自营航司与航线') }}</label></legend>
      <label class="field">{{ t('航线偏好') }}<textarea v-model="rules.routesGuidance" rows="2" maxlength="700" :placeholder="t('例如：有多个选择时优先介绍中国起飞的路线')"/></label>
      <small>{{ t('航司和路由须来自任务的自营航线文件。') }}</small>
      <small>{{ t('标题和正文都直接用已确认的机场三字代码，例如 via ADD；不要写 via Addis Ababa (ADD)。') }}</small>
    </fieldset>
    <fieldset :disabled="props.disabled"><legend><label><input v-model="rules.clientsRequired" type="checkbox"> {{ t('必写合作客户') }}</label></legend>
      <label class="field">{{ t('客户名（用逗号分隔）') }}<input v-model="rules.clients" maxlength="500"></label>
    </fieldset>
    <fieldset :disabled="props.disabled"><legend><label><input v-model="rules.websiteRequired" type="checkbox"> {{ t('必写官网') }}</label></legend>
      <label class="field">{{ t('网址') }}<input v-model="rules.website" maxlength="220"></label>
    </fieldset>
    <fieldset :disabled="props.disabled"><legend><label><input v-model="rules.inquiryRequired" type="checkbox"> {{ t('必写询价邀请') }}</label></legend>
      <label class="field">{{ t('要询问的英文信息（用逗号分隔）') }}<input v-model="rules.inquiryFields" maxlength="500"></label>
      <label class="field">{{ t('询价话术说明') }}<textarea v-model="rules.inquiryGuidance" rows="2" maxlength="700"/></label>
    </fieldset>
    <fieldset :disabled="props.disabled"><legend>{{ t('结尾署名') }}</legend>
      <label class="field">{{ t('自定义署名（留空则不加署名）') }}<textarea v-model="rules.signature" rows="3" maxlength="400" :placeholder="t('例如：Best regards,\nZeya')"/></label>
    </fieldset>
  </div>
</template>
