<script setup lang="ts">
import { ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ArrowDownToLine, FolderOpen, Palette } from "@lucide/vue";
import { lutName } from "./photoFiles";

interface LutExport {
  preview: string;
  table: string;
  format: string;
}

const props = defineProps<{ sourceFolder?: string }>();
const desktop = isTauri();
const source = ref("");
const busy = ref(false);
const converting = ref(false);
const result = ref<LutExport | null>(null);
const error = ref("");

async function chooseSource() {
  busy.value = true;
  error.value = "";
  try {
    const path = await open({ title: "选择 SDR 3D Cube", defaultPath: props.sourceFolder, filters: [{ name: "3D Cube", extensions: ["cube"] }] });
    if (path) {
      source.value = path;
      result.value = null;
    }
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = false;
  }
}

async function convert() {
  busy.value = true;
  error.value = "";
  result.value = null;
  try {
    const output = await save({
      title: "保存照片 LUT 文件对",
      defaultPath: `${lutName(source.value)}.LUT`,
      filters: [{ name: "照片 3D LUT", extensions: ["lut"] }],
    });
    if (!output) return;
    converting.value = true;
    result.value = await invoke<LutExport>("convert_photo_lut", { source: source.value, output });
  } catch (failure) {
    error.value = String(failure);
  } finally {
    converting.value = false;
    busy.value = false;
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading firmware">
      <span class="tool-icon"><Palette :size="25" :stroke-width="1.7" /></span>
      <div><h1>照片 3D LUT 转换</h1><p>从 SDR .cube 生成相机所需的 .LUT 和 .Y3D 文件对。</p></div>
    </div>
    <div class="tool-form">
      <section class="form-section" aria-labelledby="cube-source">
        <h2 id="cube-source">源文件</h2>
        <button type="button" class="file-drop" :disabled="!desktop || busy" @click="chooseSource">
          <FolderOpen :size="21" :stroke-width="1.8" />
          <span class="file-caption"><strong>选择 .cube 文件</strong><small>{{ source || '支持 2–65 阶 SDR 3D Cube' }}</small></span>
          <span class="browse-button">浏览…</span>
        </button>
      </section>
      <section v-if="result" class="form-section" aria-labelledby="cube-result">
        <h2 id="cube-result">转换结果</h2>
        <dl class="output-details">
          <div><dt>取景预览</dt><dd>{{ result.preview }}</dd></div>
          <div><dt>{{ result.format }}</dt><dd>{{ result.table }}</dd></div>
        </dl>
      </section>
      <div class="form-footer">
        <div class="tool-feedback">
          <p v-if="error" class="tool-error" role="alert">{{ error }}</p>
          <p v-else-if="converting" role="status">正在生成取景和 JPEG 查找表…</p>
        </div>
        <button type="button" class="primary-button" :disabled="!desktop || !source || busy" @click="convert">
          <ArrowDownToLine :size="17" /> 生成文件对…
        </button>
      </div>
    </div>
  </main>
</template>
