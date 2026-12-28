<script setup lang="ts">
import { t } from './i18n';
import { ref, useTemplateRef } from "vue";
import { FileCheck, Upload } from "@lucide/vue";
import { droppedFile, oneFile } from "./fileDrop";

const file = defineModel<File | null>({ required: true });
const props = defineProps<{ accept?: string; pattern: RegExp; hint: string; disabled?: boolean }>();
const input = useTemplateRef<HTMLInputElement>("input");
const error = ref("");
const reading = ref(false);

function select(candidate?: File) {
  if (!candidate || props.disabled) return;
  if (!props.pattern.test(candidate.name)) {
    error.value = t('文件格式不受支持，请选择符合要求的文件。');
    return;
  }

  error.value = "";
  file.value = candidate;
}

function onChange(event: Event) {
  const picker = event.currentTarget as HTMLInputElement;
  select(picker.files?.[0]);
  picker.value = "";
}

async function onDrop(paths: string[]) {
  reading.value = true;
  error.value = "";
  try {
    select(await droppedFile(oneFile(paths, props.pattern)));
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : String(failure);
  } finally {
    reading.value = false;
  }
}
</script>

<template>
  <div class="file-picker">
    <button
      type="button"
      class="file-drop"
      v-file-drop="disabled || reading ? undefined : onDrop"
      :disabled="disabled || reading"
      @click="input?.click()"
      @dragover.prevent
      @drop.prevent="select($event.dataTransfer?.files[0])"
    >
      <component :is="file ? FileCheck : Upload" :size="21" :stroke-width="1.8" />
      <span class="file-caption"><strong>{{ file?.name ?? t('选择文件') }}</strong><small>{{ file ? t('点击更换文件') : hint }}</small></span>
      <span class="browse-button">{{ t('浏览…') }}</span>
    </button>
    <input ref="input" type="file" :accept="accept" hidden @change="onChange" />
    <p v-if="error" class="file-error" role="alert">{{ error }}</p>
  </div>
</template>
