<script setup lang="ts">
import { nativeMessage, t } from "./i18n";
import { computed, ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ArrowDownToLine, FolderOpen, Palette } from "@lucide/vue";
import { lutName } from "./photoFiles";
import { oneFile } from "./fileDrop";
import CardTarget from "./CardTarget.vue";
import type { ModuleCard } from "./CardWorkspace.vue";
import { confirmCardWrite } from "./cardOutput";

interface LutExport {
  preview: string;
  table: string;
  format: string;
}

const props = defineProps<{ sourceFolder?: string; cards: ModuleCard[] }>();
const cardId = defineModel<string>("cardId", { required: true });
const target = computed(() => props.cards.find((card) => card.id === cardId.value));
const desktop = isTauri();
const source = ref("");
const busy = ref(false);
const converting = ref(false);
const writing = ref(false);
const result = ref<LutExport | null>(null);
const error = ref("");
const name = ref("");
const cardResult = ref("");

async function chooseSource(dropped?: string[]) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    const path = dropped ? oneFile(dropped, /\.cube$/i)
      : await open({ title: t('选择 SDR 3D Cube'), defaultPath: props.sourceFolder, filters: [{ name: "3D Cube", extensions: ["cube"] }] });
    if (path) {
      source.value = path;
      name.value = lutName(path);
      result.value = null;
      cardResult.value = "";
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
      title: t('保存照片 LUT 文件对'),
      defaultPath: `${name.value || lutName(source.value)}.LUT`,
      filters: [{ name: t('照片 3D LUT'), extensions: ["lut"] }],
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

async function writeCard() {
  const card = target.value;
  const stem = name.value;
  if (!source.value || !stem || !card || busy.value) return;
  busy.value = true;
  error.value = "";
  cardResult.value = "";
  try {
    if (!await confirmCardWrite(card, t('LUT\\{0}.LUT 和 LUT\\{1}.Y3D', [stem, stem]))) return;
    writing.value = true;
    converting.value = true;
    const backup = await invoke<string | null>("change_card_lut", {
      cardId: card.id, change: { kind: "importCube", source: source.value, name: stem },
    });
    cardResult.value = t('已写入 {0}LUT\\{1} 文件对{2}', [card.root, stem, backup ? t('。原文件备份于 {0}', [backup]) : ""]);
  } catch (failure) {
    error.value = String(failure);
  } finally {
    writing.value = false;
    converting.value = false;
    busy.value = false;
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading firmware">
      <span class="tool-icon"><Palette :size="25" :stroke-width="1.7" /></span>
      <div><h1>{{ t('照片 3D LUT 转换') }}</h1><p>{{ t('从 SDR .cube 生成相机所需的 .LUT 和 .Y3D 文件对。') }}</p></div>
    </div>
    <div class="tool-form">
      <section class="form-section" aria-labelledby="cube-source">
        <h2 id="cube-source">{{ t('源文件') }}</h2>
        <button v-file-drop="busy ? undefined : chooseSource" type="button" class="file-drop" :disabled="!desktop || busy" @click="chooseSource()">
          <FolderOpen :size="21" :stroke-width="1.8" />
          <span class="file-caption"><strong>{{ t('选择或拖入 .cube 文件') }}</strong><small>{{ source || t('支持 2–65 阶 SDR 3D Cube') }}</small></span>
          <span class="browse-button">{{ t('浏览…') }}</span>
        </button>
      </section>
      <section v-if="desktop" class="form-section">
        <h2>{{ t('写入存储卡') }}</h2>
        <div class="form-fields">
          <CardTarget v-model="cardId" :cards="cards" :disabled="busy" />
          <label v-if="target">{{ t('文件对名称') }}
            <input v-model.trim="name" type="text" maxlength="19" :disabled="busy" />
          </label>
        </div>
      </section>
      <section v-if="result" class="form-section" aria-labelledby="cube-result">
        <h2 id="cube-result">{{ t('转换结果') }}</h2>
        <dl class="output-details">
          <div><dt>{{ t('取景预览') }}</dt><dd>{{ result.preview }}</dd></div>
          <div><dt>{{ result.format }}</dt><dd>{{ result.table }}</dd></div>
        </dl>
      </section>
      <div class="form-footer">
        <div class="tool-feedback">
          <p v-if="error" class="tool-error" role="alert">{{ nativeMessage(error) }}</p>
          <p v-else-if="converting" role="status">{{ t('正在生成取景和 JPEG 查找表…') }}</p>
          <p v-else-if="cardResult" role="status">{{ cardResult }}</p>
          <progress v-if="writing" class="card-write-progress" :aria-label="t('写卡进度')" />
        </div>
        <div class="tool-actions">
          <button type="button" class="card-button" :disabled="!desktop || !source || busy" @click="convert">{{ t('生成到文件夹…') }}</button>
          <button type="button" class="primary-button" :disabled="!desktop || !source || !target || !name || busy" @click="writeCard">
            <ArrowDownToLine :size="17" /> {{ t('转换并写卡') }}
          </button>
        </div>
      </div>
    </div>
  </main>
</template>
