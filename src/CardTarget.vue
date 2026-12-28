<script setup lang="ts">
import type { ModuleCard } from "./CardWorkspace.vue";
import { cardLabel } from "./cardOutput";

defineProps<{ cards: ModuleCard[]; disabled?: boolean }>();
const target = defineModel<string>({ required: true });
</script>

<template>
  <label v-if="cards.length">目标存储卡
    <select v-model="target" :disabled="disabled">
      <option value="" disabled>选择存储卡</option>
      <option v-for="card in cards" :key="card.id" :value="card.id">{{ cardLabel(card) }} · {{ card.fileSystem }}</option>
    </select>
  </label>
  <p v-else class="field-note">插入 FAT32 或 exFAT 存储卡后即可写卡。</p>
</template>
