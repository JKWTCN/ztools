<script setup lang="ts">
import { language, nativeMessage, t } from "./i18n";
import { computed, ref } from "vue";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArrowDownToLine, ExternalLink, Film, FolderOpen } from "@lucide/vue";
import { basename } from "./photoFiles";
import { oneFile } from "./fileDrop";

interface ClipInfo {
  width: number;
  height: number;
  fps: number;
  frames: number;
  parts: number;
  droppedFrames: number;
  audio: string;
  blackLevel: number | null;
  endLabel: string;
}

interface Progress {
  done: number;
  total: number;
}

interface SyncVideo {
  path: string;
  frames: number;
  timeout: number;
  sync: number;
  unknown: number;
}

interface FrameReport {
  path: string;
  summary: string;
}

const guide = "https://github.com/JKWTCN/z7ii-extensions/blob/main/tools/zrv_cinemadng/README.md";
const props = defineProps<{ sourceFolder?: string }>();
const desktop = isTauri();
const source = ref("");
const movie = ref<SyncVideo | null>(null);
const movieError = ref("");
const mode = ref<"info" | "source" | "sync">("info");
const blackLevel = ref<number | "">("");
const missingFrame = ref<"" | "previous" | "black">("");
const busy = ref<"choose" | "inspect" | "export" | "report" | null>(null);
const cancelling = ref(false);
const info = ref<ClipInfo | null>(null);
const progress = ref<Progress | null>(null);
const result = ref("");
const resultPath = ref("");
const error = ref("");
const canSync = computed(() => /\.zrv$/i.test(source.value));
const action = computed(() => mode.value === "info" ? t('读取片段信息') : t('导出 CinemaDNG…'));

function parentFolder(path: string) {
  const separator = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  // Include the separator so root directories such as C:\ remain absolute.
  return separator >= 0 ? path.slice(0, separator + 1) : undefined;
}

async function chooseSource(dropped?: string[]) {
  if (busy.value) return;
  busy.value = "choose";
  error.value = "";
  try {
    const path = dropped ? oneFile(dropped)
      : await open({ title: t('选择 .ZRV 首段或 .Z00 等续段'), defaultPath: props.sourceFolder });
    if (!path) return;
    if (!/\.(zrv|z\d{2,})$/i.test(path)) throw new Error(t('请选择 .ZRV 首段或 .Z00 等续段。'));
    if (source.value !== path) {
      source.value = path;
      movie.value = null;
      movieError.value = "";
      info.value = null;
      result.value = "";
      resultPath.value = "";
      blackLevel.value = "";
      missingFrame.value = "";
      if (mode.value === "sync") mode.value = "source";
      busy.value = "inspect";
      info.value = await invoke<ClipInfo>("inspect_zrv", { source: path });
      if (canSync.value) {
        try {
          movie.value = await invoke<SyncVideo | null>("inspect_zrv_movie", { source: path });
          if (movie.value) mode.value = "sync";
        } catch (failure) {
          movieError.value = String(failure);
        }
      }
    }
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : String(failure);
  } finally {
    busy.value = null;
  }
}

async function chooseMovie(dropped?: string[]) {
  if (busy.value) return;
  busy.value = "choose";
  error.value = "";
  try {
    const path = dropped ? oneFile(dropped, /\.(mov|mp4)$/i) : await open({
      title: t('选择与 ZRV 首段同名的同步视频'),
      defaultPath: parentFolder(source.value),
      filters: [{ name: t('同步视频'), extensions: ["mov", "mp4"] }],
    });
    if (path) {
      movie.value = await invoke<SyncVideo>("inspect_zrv_movie", { source: source.value, movie: path });
      movieError.value = "";
    }
  } catch (failure) {
    movieError.value = String(failure);
  } finally {
    busy.value = null;
  }
}

async function run() {
  if (!source.value || busy.value) return;
  error.value = "";
  result.value = "";
  resultPath.value = "";
  progress.value = null;
  try {
    if (mode.value === "info") {
      busy.value = "inspect";
      info.value = await invoke<ClipInfo>("inspect_zrv", { source: source.value });
      return;
    }

    if (blackLevel.value !== "" && (!Number.isInteger(blackLevel.value) || blackLevel.value < 0 || blackLevel.value > 4094)) {
      throw new Error(t('黑电平必须为 0–4094 的整数。'));
    }
    busy.value = "choose";
    const folder = await open({
      title: t('选择 CinemaDNG 输出位置'),
      directory: true,
      defaultPath: props.sourceFolder ?? parentFolder(source.value),
    });
    if (!folder) return;
    busy.value = "export";
    const channel = new Channel<Progress>();
    channel.onmessage = (message) => { progress.value = message; };
    const output = await invoke<string | null>("export_zrv", {
      source: source.value,
      folder,
      movie: mode.value === "sync" ? movie.value?.path : null,
      blackLevel: blackLevel.value === "" ? null : blackLevel.value,
      missingFrame: missingFrame.value || null,
      progress: channel,
    });
    resultPath.value = output ?? "";
    result.value = output ? t('已导出到 {0}', [output]) : t('已取消导出。');
  } catch (failure) {
    error.value = failure instanceof Error ? failure.message : String(failure);
  } finally {
    busy.value = null;
    cancelling.value = false;
  }
}

async function exportReport(details: boolean) {
  busy.value = "choose";
  error.value = "";
  try {
    const folder = await open({ title: t('选择 CSV 输出位置'), directory: true, defaultPath: props.sourceFolder ?? parentFolder(source.value) });
    if (!folder) return;
    busy.value = "report";
    result.value = "";
    resultPath.value = "";
    const report = await invoke<FrameReport | null>("export_zrv_report", {
      source: source.value,
      folder,
      details,
      movie: mode.value === "sync" ? movie.value?.path : null,
    });
    resultPath.value = report?.path ?? "";
    result.value = report ? `${nativeMessage(report.summary)} ${report.path}` : t('这个片段没有超时帧明细。');
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = null;
  }
}

async function revealResult() {
  try {
    await revealItemInDir(resultPath.value);
  } catch (failure) {
    error.value = String(failure);
  }
}

async function cancelExport() {
  cancelling.value = true;
  try {
    await invoke("cancel_zrv_export");
  } catch (failure) {
    error.value = String(failure);
    cancelling.value = false;
  }
}

function openGuide(event: MouseEvent) {
  if (desktop) {
    event.preventDefault();
    void openUrl(guide);
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading zrv">
      <span class="tool-icon"><Film :size="25" :stroke-width="1.7" /></span>
      <div><h1>{{ t('ZRV 解析') }}</h1><p>{{ t('查看 RAW 视频信息，导出 CinemaDNG 和帧报告。') }}</p></div>
    </div>

    <div class="tool-form">
      <section class="form-section" aria-labelledby="zrv-source-title">
        <h2 id="zrv-source-title">{{ t('源文件') }}</h2>
        <button v-file-drop="busy ? undefined : chooseSource" type="button" class="file-drop" :disabled="!desktop || busy !== null" @click="chooseSource()">
          <FolderOpen :size="21" :stroke-width="1.8" />
          <span class="file-caption">
            <strong>{{ source ? basename(source) : t('选择 ZRV 文件') }}</strong>
            <small>{{ source || t('选择或拖入 .ZRV 首段或 .Z00 等续段') }}</small>
          </span>
          <span class="browse-button">{{ t('浏览…') }}</span>
        </button>
        <button v-if="mode === 'sync'" v-file-drop="busy ? undefined : chooseMovie" type="button" class="file-drop zrv-companion" :disabled="busy !== null" @click="chooseMovie()">
          <FolderOpen :size="21" :stroke-width="1.8" />
          <span class="file-caption">
            <strong>{{ movie ? basename(movie.path) : t('选择同步视频') }}</strong>
            <small>{{ movie?.path || t('选择与 ZRV 首段同名的 MOV 或 MP4') }}</small>
          </span>
          <span class="browse-button">{{ t('浏览…') }}</span>
        </button>
        <p v-if="movieError" class="file-error">{{ nativeMessage(movieError) }}</p>
        <p v-else-if="mode === 'sync' && movie" class="field-note">
          {{ movie.frames }} {{ t('帧 · 超时') }} {{ movie.timeout }} {{ t('· 同步') }} {{ movie.sync }}<template v-if="movie.unknown"> {{ t('· 待确认') }} {{ movie.unknown }}</template>
        </p>
      </section>

      <section class="form-section" aria-labelledby="zrv-output-title">
        <h2 id="zrv-output-title">{{ t('输出设置') }}</h2>
        <div class="form-fields">
          <label>{{ t('处理方式') }}
            <select v-model="mode" :disabled="busy !== null">
              <option value="info">{{ t('仅查看片段信息') }}</option>
              <option value="source">{{ t('按 ZRV 时间线导出 CinemaDNG') }}</option>
              <option value="sync" :disabled="!canSync">{{ t('按 MOV / MP4 时间线导出 CinemaDNG') }}</option>
            </select>
          </label>
          <template v-if="mode !== 'info'">
            <label>{{ t('黑电平') }}
              <input v-model.number="blackLevel" type="number" min="0" max="4094" step="1" :placeholder="t('自动 ({0})', [info?.blackLevel ?? 256])" :disabled="busy !== null" />
            </label>
            <label>{{ t('缺帧填充') }}
              <select v-model="missingFrame" :disabled="busy !== null">
                <option value="">{{ t('自动') }}</option>
                <option value="previous">{{ t('沿用上一帧') }}</option>
                <option value="black">{{ t('填充黑帧') }}</option>
              </select>
            </label>
          </template>
        </div>
        <p class="field-note">{{ t('选择首段可处理同名续段，选择单独续段可处理该段。') }}</p>
      </section>

      <section v-if="info" class="form-section" aria-labelledby="zrv-info-title">
        <h2 id="zrv-info-title">{{ t('片段信息') }}</h2>
        <dl class="output-details">
          <div><dt>{{ t('分辨率') }}</dt><dd>{{ info.width }} × {{ info.height }}</dd></div>
          <div><dt>{{ t('帧率') }}</dt><dd>{{ info.fps.toLocaleString(language, { maximumFractionDigits: 3 }) }} fps</dd></div>
          <div><dt>{{ t('帧数') }}</dt><dd>{{ info.frames }} {{ t('帧 ·') }} {{ info.parts }} {{ t('段') }}</dd></div>
          <div><dt>{{ t('超时帧') }}</dt><dd>{{ info.droppedFrames }}</dd></div>
          <div><dt>{{ t('音轨') }}</dt><dd>{{ nativeMessage(info.audio) }}</dd></div>
          <div><dt>{{ t('黑电平') }}</dt><dd>{{ info.blackLevel ?? t('未记录') }}</dd></div>
        </dl>
        <p class="field-note">{{ nativeMessage(info.endLabel) }}</p>
        <div class="tool-actions">
          <button type="button" class="card-button" :disabled="busy !== null" @click="exportReport(true)">{{ t('导出逐帧明细 CSV…') }}</button>
          <button type="button" class="card-button" :disabled="busy !== null || (mode === 'sync' && !movie)" @click="exportReport(false)">
            {{ mode === 'sync' ? t('导出同步报告 CSV…') : t('导出超时帧 CSV…') }}
          </button>
        </div>
      </section>

      <div class="form-footer">
        <div class="tool-feedback" aria-live="polite">
          <p v-if="!desktop">{{ t('请在 ztools 桌面应用中打开 ZRV 文件。') }}</p>
          <p v-else-if="busy === 'inspect'">{{ t('正在读取片段信息…') }}</p>
          <p v-else-if="busy === 'report'">{{ t('正在导出帧报告…') }}</p>
          <template v-else-if="busy === 'export'">
            <p>{{ cancelling ? t('正在取消…') : progress ? t('已处理 {0} / {1} 帧', [progress.done, progress.total]) : t('正在准备导出…') }}</p>
            <progress :value="progress?.done" :max="progress?.total" :aria-label="t('导出进度')" />
          </template>
          <p v-if="error" class="tool-error" role="alert">{{ nativeMessage(error) }}</p>
          <p v-else-if="result" role="status">{{ result }}</p>
          <button v-if="resultPath && busy === null" type="button" class="card-button" @click="revealResult">{{ t('在文件管理器中显示') }}</button>
        </div>
        <button v-if="busy === 'export'" type="button" class="primary-button" :disabled="cancelling" @click="cancelExport">{{ t('取消导出') }}</button>
        <button v-else type="button" class="primary-button" :disabled="!desktop || !source || busy !== null || (mode === 'sync' && !movie)" @click="run">
          <ArrowDownToLine :size="17" /> {{ action }}
        </button>
      </div>
    </div>

    <a class="tool-help" :href="guide" target="_blank" rel="noopener noreferrer" @click="openGuide">
      {{ t('查看工具文档') }} <ExternalLink :size="14" />
    </a>
  </main>
</template>
