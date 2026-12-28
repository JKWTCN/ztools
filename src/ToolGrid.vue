<script setup lang="ts" generic="Id extends string">
import { t } from './i18n';
import type { Component } from "vue";
import { ArrowRight } from "@lucide/vue";

defineProps<{
  tools: readonly { id: Id; title: string; description: string; icon: Component; format: string }[];
}>();
const emit = defineEmits<{ select: [id: Id] }>();
</script>

<template>
  <div class="tool-grid">
    <button v-for="tool in tools" :key="tool.id" type="button" class="tool-card" :class="tool.id" @click="emit('select', tool.id)">
      <span class="card-top">
        <span class="tool-icon"><component :is="tool.icon" :size="23" :stroke-width="1.7" /></span>
        <span class="format">{{ tool.format }}</span>
      </span>
      <span class="card-title">{{ t(tool.title) }}</span>
      <span class="card-description">{{ t(tool.description) }}</span>
      <span class="card-action">{{ t('打开工具') }} <ArrowRight :size="15" :stroke-width="1.9" /></span>
    </button>
  </div>
</template>
