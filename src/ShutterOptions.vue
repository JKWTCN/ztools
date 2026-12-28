<script setup lang="ts">
import { t } from "./i18n";

const channels = defineModel<1 | 2>("channels", { required: true });
const gain = defineModel<number>("gain", { required: true });
defineProps<{ disabled: boolean }>();
</script>

<template>
  <label>{{ t('声道') }}
    <select v-model="channels" :disabled="disabled">
      <option :value="1">{{ t('单声道') }}</option>
      <option :value="2">{{ t('双声道') }}</option>
    </select>
  </label>
  <label>{{ t('音频增益') }} · {{ gain > 0 ? '+' : '' }}{{ gain }} dB
    <input v-model.number="gain" type="range" min="-24" max="24" step="1" :disabled="disabled" />
  </label>
</template>

<style scoped>
input { accent-color: var(--accent); }
</style>
