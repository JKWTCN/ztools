<script setup lang="ts">
import { computed, ref } from "vue";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArrowDownToLine, Clapperboard, FolderOpen } from "@lucide/vue";
import { basename } from "./photoFiles";
import { oneFile } from "./fileDrop";
import { nativeMessage, t } from "./i18n";

interface Clip { frames: number; pairs: number; truncated: boolean; ffmpeg: boolean }
interface Progress { done: number; total: number }
const props = defineProps<{ sourceFolder?: string }>();
const desktop = isTauri();
const mac = navigator.platform.startsWith("Mac");
const source = ref("");
const info = ref<Clip | null>(null);
const busy = ref<"inspect" | "export" | null>(null);
const done = ref(0);
const result = ref("");
const error = ref("");
const missing = computed(() => info.value ? info.value.frames * 1920 - info.value.pairs : 0);

function message(failure: unknown) {
  const text = failure instanceof Error ? failure.message : String(failure);
  if (text.startsWith("FFmpeg:")) return t("请检查 FFmpeg 是否已安装并可从 PATH 运行。");
  if (text.startsWith("Output MKV exists")) return t("请选择新的 MKV 文件名，已有文件不会被覆盖。");
  if (text === "No complete NLC frames") return t("没有可解码的完整画面。");
  return nativeMessage(text);
}

async function choose(paths?: string[]) {
  if (busy.value) return;
  busy.value = "inspect";
  error.value = "";
  try {
    const path = paths ? oneFile(paths) : await open({
      defaultPath: props.sourceFolder,
      filters: [{ name: "N-Log", extensions: ["nlc", "NLC"] }],
    });
    if (!path) return;
    if (!/\.nlc$/i.test(path)) throw new Error(t("请选择 .NLC 文件。"));
    source.value = path;
    result.value = "";
    info.value = null;
    info.value = await invoke<Clip>("inspect_nlc", { source: path });
  } catch (failure) {
    error.value = message(failure);
  } finally {
    busy.value = null;
  }
}

async function convert() {
  if (busy.value || !info.value) return;
  busy.value = "export";
  done.value = 0;
  error.value = result.value = "";
  try {
    const output = await save({
      defaultPath: basename(source.value).replace(/\.nlc$/i, ".mkv"),
      filters: [{ name: "Matroska", extensions: ["mkv"] }],
    });
    if (!output) return;
    const progress = new Channel<Progress>();
    progress.onmessage = (event) => { done.value = event.done; };
    await invoke("export_nlc", { source: source.value, output, progress });
    result.value = output;
  } catch (failure) {
    error.value = message(failure);
  } finally {
    busy.value = null;
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading nlc">
      <span class="tool-icon"><Clapperboard :size="25" :stroke-width="1.7" /></span>
      <div><h1>{{ t('N-Log 内录') }}</h1><p>{{ t('查看 NLC 片段并导出带原始音轨的无损 MKV。') }}</p></div>
    </div>
    <div class="tool-form">
      <section class="form-section">
        <h2>{{ t('源文件') }}</h2>
        <button v-file-drop="busy ? undefined : choose" type="button" class="file-drop" :disabled="!desktop || !!busy" @click="choose()">
          <FolderOpen :size="21" :stroke-width="1.8" />
          <span class="file-caption">
            <strong>{{ source ? basename(source) : t('选择 NLC 文件') }}</strong>
            <small>{{ source || t('选择或拖入 NLOG 文件夹中的 .NLC 片段') }}</small>
          </span>
          <span class="browse-button">{{ t('浏览…') }}</span>
        </button>
        <p class="field-note">{{ t('使用本机 FFmpeg 导出 FFV1 和 PCM 音轨，保留原始色彩，不套用 LUT。') }}</p>
      </section>
      <section v-if="info" class="form-section">
        <h2>{{ t('片段信息') }}</h2>
        <dl class="output-details">
          <div><dt>{{ t('分辨率') }}</dt><dd>1920 × 1080 · 25p</dd></div>
          <div><dt>{{ t('帧数') }}</dt><dd>{{ info.frames }}</dd></div>
          <div><dt>{{ t('已录片长') }}</dt><dd>{{ (info.frames / 25).toFixed(2) }} s</dd></div>
          <div><dt>{{ t('音轨') }}</dt><dd>{{ info.pairs ? 'PCM · 48 kHz · 16-bit · 2 ch' : t('无音轨') }}</dd></div>
        </dl>
        <p v-if="info.pairs && missing" class="field-note">{{ t('缺少 {0} 秒音频，导出时用静音补齐。', [(missing / 48000).toFixed(3)]) }}</p>
        <p v-if="!info.ffmpeg" class="file-error">
          {{ mac ? t('未找到 FFmpeg。已安装 Homebrew 的 Mac 可运行 brew install ffmpeg，然后重新选择片段。')
            : t('未找到 FFmpeg。请将它加入 PATH，或在 Windows 上将 ffmpeg.exe 放在 ztools.exe 旁，然后重新选择片段。') }}
        </p>
        <p v-if="info.truncated" class="field-note">{{ t('文件末尾不完整，仅导出完整帧。') }}</p>
      </section>
      <div class="form-footer">
        <div class="tool-feedback" aria-live="polite">
          <p v-if="busy === 'inspect'">{{ t('正在读取片段信息…') }}</p>
          <template v-if="busy === 'export' && info">
            <p>{{ t('已处理 {0} / {1} 帧', [done, info.frames]) }}</p>
            <progress :value="done" :max="info.frames" :aria-label="t('导出进度')" />
          </template>
          <p v-if="error" class="tool-error" role="alert">{{ error }}</p>
          <button v-if="result" type="button" class="card-button" @click="revealItemInDir(result)">{{ t('在文件管理器中显示') }}</button>
        </div>
        <button type="button" class="primary-button" :disabled="!desktop || !info?.ffmpeg || !!busy" @click="convert">
          <ArrowDownToLine :size="17" /> {{ t('导出无损 MKV…') }}
        </button>
      </div>
    </div>
  </main>
</template>
