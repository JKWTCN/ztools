<script setup lang="ts">
import { language, nativeMessage, t } from "./i18n";
import { computed, ref } from "vue";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Layers, Wrench } from "@lucide/vue";
import { basename } from "./photoFiles";
import { oneFile } from "./fileDrop";

interface PhotoProgress {
  percent: number | null;
  message: string;
}

interface RepairResult {
  source: string;
  output: string | null;
  error: string | null;
}

const props = defineProps<{ mode: "parsek" | "nefxRepair"; sourceFolder?: string }>();
const parsek = computed(() => props.mode === "parsek");
const desktop = isTauri();
const files = ref<string[]>([]);
const busy = ref(false);
const correctCa = ref(true);
const referenceMotion = ref(false);
const progress = ref<PhotoProgress | null>(null);
const log = ref<string[]>([]);
const repairs = ref<RepairResult[]>([]);
const result = ref("");
const error = ref("");

async function choose(folder = false, dropped?: string[]) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    const selection = dropped ? (folder ? oneFile(dropped) : dropped) : folder
      ? await open({ title: t('选择 NEFX 文件夹'), directory: true, defaultPath: props.sourceFolder })
      : await open({
        title: parsek.value ? t('选择 NEF 原片') : t('选择 NEFX 文件'),
        defaultPath: props.sourceFolder,
        multiple: true,
        filters: [{ name: parsek.value ? "Nikon NEF" : "Nikon NEFX", extensions: [parsek.value ? "nef" : "nefx"] }],
      });
    if (!selection) return;
    const selected = typeof selection === "string" ? [selection] : selection;
    const format = parsek.value ? /\.nef$/i : /\.nefx$/i;
    if (!folder && selected.some((path) => !format.test(path))) {
      throw new Error(t('文件格式不受支持，请选择符合要求的文件。'));
    }
    if (parsek.value) selected.sort((a, b) => basename(a).localeCompare(basename(b), undefined, { numeric: true }));
    const merged = [...new Set([...files.value, ...selected])];
    if (parsek.value && merged.length > 32) {
      error.value = t('一次最多可选择 32 张 NEF。');
      return;
    }
    files.value = merged;
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = false;
  }
}

function setReference(path: string) {
  files.value = [path, ...files.value.filter((file) => file !== path)];
}

async function run(merge = false, chooseRepairFolder = false) {
  busy.value = true;
  error.value = "";
  try {
    const output = merge ? await save({
      title: t('保存像素偏移合成文件'),
      defaultPath: (props.sourceFolder ?? "") + basename(files.value[0]).replace(/\.nef$/i, ".NEFX"),
      filters: [{ name: "Nikon NEFX", extensions: ["nefx"] }],
    }) : null;
    if (merge && !output) return;
    const folder = chooseRepairFolder ? await open({
      title: t('选择修复副本输出位置'),
      directory: true,
      defaultPath: props.sourceFolder,
    }) : null;
    if (chooseRepairFolder && !folder) return;

    result.value = "";
    repairs.value = [];
    log.value = [];
    progress.value = { percent: 0, message: t('正在准备…') };
    const channel = new Channel<PhotoProgress>();
    channel.onmessage = (message) => {
      if (message.percent === null) log.value.push(message.message);
      else progress.value = message;
    };
    if (parsek.value) {
      await invoke("run_parsek", {
        files: files.value,
        output,
        options: { correctCa: correctCa.value, referenceMotion: referenceMotion.value, english: language.value === "en" },
        progress: channel,
      });
      result.value = output ? t('已生成 {0}', [output]) : t('配准完成。');
    } else {
      repairs.value = await invoke<RepairResult[]>("repair_nefx", { inputs: files.value, folder, progress: channel });
    }
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = false;
    progress.value = null;
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading zrv">
      <span class="tool-icon"><component :is="parsek ? Layers : Wrench" :size="25" :stroke-width="1.7" /></span>
      <div>
        <h1>{{ parsek ? t('Parsek NEFX 合成') : t('NEFX 兼容修复') }}</h1>
        <p>{{ parsek ? t('计算原片配准，合成尼康像素偏移 .NEFX。') : t('检查尼康 MakerNote，为需要修复的文件另存兼容副本。') }}</p>
      </div>
    </div>
    <div class="tool-form">
      <section v-file-drop="busy ? undefined : (paths: string[]) => choose(false, paths)" class="form-section">
        <h2>{{ t('源文件') }}</h2>
        <div class="tool-actions">
          <button type="button" class="card-button" :disabled="!desktop || busy" @click="choose()">
            <FolderOpen :size="16" /> {{ parsek ? t('添加 NEF…') : t('添加 NEFX…') }}
          </button>
          <button v-if="!parsek" v-file-drop="busy ? undefined : (paths: string[]) => choose(true, paths)" type="button" class="card-button" :disabled="!desktop || busy" @click="choose(true)">{{ t('添加文件夹…') }}</button>
          <button v-if="files.length" type="button" class="card-button" :disabled="busy" @click="files = []">{{ t('清空') }}</button>
        </div>
        <p class="field-note">{{ t('可将文件拖到此处。') }}</p>
        <p v-if="parsek" class="field-note">{{ files.length }} {{ t('张 · 合成支持 4、8、16 或 32 张') }}</p>
        <ul v-if="files.length" class="tool-file-list">
          <li v-for="(file, index) in files" :key="file">
            <span :title="file">{{ basename(file) }} <small v-if="parsek && index === 0">{{ t('· 参考帧') }}</small></span>
            <button v-if="parsek && index" type="button" class="card-button" :disabled="busy" @click="setReference(file)">{{ t('设为参考帧') }}</button>
            <button type="button" class="card-button" :disabled="busy" :aria-label="t('从列表移除 {0}', [basename(file)])" @click="files = files.filter((item) => item !== file)">{{ t('移除') }}</button>
          </li>
        </ul>
      </section>
      <section v-if="parsek" class="form-section">
        <h2>{{ t('合成选项') }}</h2>
        <div class="tool-actions">
          <label class="tool-check"><input v-model="referenceMotion" type="checkbox" :disabled="busy" /> {{ t('运动区域使用参考帧') }}</label>
          <label class="tool-check"><input v-model="correctCa" type="checkbox" :disabled="busy" /> {{ t('校正横向色差') }}</label>
        </div>
      </section>
      <section v-if="log.length || repairs.length" class="form-section">
        <h2>{{ parsek ? t('处理日志') : t('检查结果') }}</h2>
        <pre v-if="log.length" class="tool-log">{{ log.join("\n") }}</pre>
        <ul v-if="repairs.length" class="tool-file-list tool-results">
          <li v-for="repair in repairs" :key="repair.source">
            <strong :title="repair.source">{{ basename(repair.source) }}</strong>
            <span>{{ repair.error ? nativeMessage(repair.error) : repair.output || t('已兼容') }}</span>
          </li>
        </ul>
      </section>
      <div class="form-footer">
        <div class="tool-feedback">
          <p v-if="error" class="tool-error" role="alert">{{ nativeMessage(error) }}</p>
          <template v-else-if="progress">
            <p role="status">{{ nativeMessage(progress.message) }}</p>
            <progress :value="progress.percent ?? undefined" max="100" :aria-label="t('处理进度')" />
          </template>
          <p v-else-if="result" role="status">{{ result }}</p>
        </div>
        <div class="tool-actions">
          <template v-if="parsek">
            <button type="button" class="card-button" :disabled="!desktop || busy || files.length < 2" @click="run()">{{ t('计算配准') }}</button>
            <button type="button" class="primary-button" :disabled="!desktop || busy || ![4, 8, 16, 32].includes(files.length)" @click="run(true)">{{ t('合成 NEFX…') }}</button>
          </template>
          <template v-else>
            <button type="button" class="card-button" :disabled="!desktop || busy || !files.length" @click="run(false, true)">{{ t('修复并另存到…') }}</button>
            <button type="button" class="primary-button" :disabled="!desktop || busy || !files.length" @click="run()">{{ t('检查并修复') }}</button>
          </template>
        </div>
      </div>
    </div>
  </main>
</template>
