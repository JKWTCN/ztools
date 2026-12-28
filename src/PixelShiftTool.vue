<script setup lang="ts">
import { nativeMessage, t } from "./i18n";
import { ref } from "vue";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { FolderOpen, ScanLine } from "@lucide/vue";
import { basename } from "./photoFiles";
import { oneFile } from "./fileDrop";

interface PixelshiftResult {
  exitCode: number | null;
  cancelled: boolean;
}

const props = defineProps<{ sourceFolder?: string }>();
const desktop = isTauri();
const mode = ref<"merge" | "advanced">("merge");
const sources = ref<string[]>([]);
const directory = ref("");
const algorithm = ref("adaptive");
const scale = ref("");
const motion = ref("");
const localMotion = ref(false);
const command = ref("help");
const argumentsText = ref("");
const busy = ref<"choose" | "run" | null>(null);
const cancelling = ref(false);
const log = ref<string[]>([]);
const status = ref("");
const error = ref("");
const commands = [
  ["merge", "合成 DNG"],
  ["synth", "生成测试 NEF"],
  ["eval", "评估算法"],
  ["bench", "性能基准"],
  ["lenscal", "生成 Lensfun 镜头校准"],
  ["help", "查看参数"],
  ["version", "查看版本"],
  ["licenses", "查看许可证"],
] as const;

async function choose(folder = false, dropped?: string[]) {
  if (busy.value) return;
  busy.value = "choose";
  error.value = "";
  try {
    const selected = dropped ? (folder ? oneFile(dropped) : dropped) : folder
      ? await open({ title: t('选择 NEF 文件夹'), directory: true, defaultPath: props.sourceFolder })
      : await open({
        title: t('选择用于合成的 NEF 原片'),
        defaultPath: props.sourceFolder,
        multiple: true,
        filters: [{ name: "Nikon NEF", extensions: ["nef"] }],
      });
    if (typeof selected === "string") {
      directory.value = selected;
      sources.value = [];
    } else if (selected) {
      if (selected.some((path) => !/\.nef$/i.test(path))) throw new Error(t('文件格式不受支持，请选择符合要求的文件。'));
      sources.value = selected;
      directory.value = "";
    }
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = null;
  }
}

async function run() {
  busy.value = "choose";
  error.value = "";
  let output: string | null = null;
  try {
    const argumentsList: string[] = [];
    if (mode.value === "merge") {
      const filename = sources.value.length ? basename(sources.value[0]).replace(/\.nef$/i, ".dng") : "PixelShift.dng";
      output = await save({
        title: t('保存像素偏移 DNG'),
        defaultPath: (props.sourceFolder ?? "") + filename,
        filters: [{ name: "Adobe DNG", extensions: ["dng"] }],
      });
      if (!output) return;
      argumentsList.push("merge");
      if (directory.value) argumentsList.push("--input", directory.value);
      else argumentsList.push("--files", ...sources.value);
      argumentsList.push("--output", output, "--algorithm", algorithm.value);
      if (motion.value) argumentsList.push("--motion-compensation", motion.value);
      if (scale.value && algorithm.value !== "legacy") argumentsList.push("--scale", scale.value);
      if (localMotion.value && ["adaptive", "handheld"].includes(algorithm.value)) argumentsList.push("--local-motion");
    } else {
      argumentsList.push(command.value);
      if (!["help", "version", "licenses"].includes(command.value)) {
        argumentsList.push(...argumentsText.value.split(/\r?\n/).filter((argument) => argument.trim() !== ""));
      }
    }
    busy.value = "run";
    log.value = [];
    status.value = t('正在运行…');
    const logs = new Channel<string>();
    logs.onmessage = (line) => {
      log.value.push(line);
      if (log.value.length > 2000) log.value.shift();
    };
    const result = await invoke<PixelshiftResult>("run_pixelshift", { arguments: argumentsList, logs });
    if (result.cancelled) status.value = t('已取消任务。');
    else if (result.exitCode === 0) status.value = output ? t('已生成 {0}', [output]) : t('运行完成。');
    else {
      status.value = "";
      error.value = result.exitCode === null ? t('任务提前结束，请查看日志。') : t('退出代码 {0}，请查看日志。', [result.exitCode]);
    }
  } catch (failure) {
    status.value = "";
    error.value = String(failure);
  } finally {
    busy.value = null;
    cancelling.value = false;
  }
}

async function cancel() {
  cancelling.value = true;
  try {
    await invoke("cancel_pixelshift");
  } catch (failure) {
    error.value = String(failure);
    cancelling.value = false;
  }
}
</script>

<template>
  <main class="main-content">
    <div class="tool-heading zrv">
      <span class="tool-icon"><ScanLine :size="25" :stroke-width="1.7" /></span>
      <div><h1>{{ t('高级像素偏移') }}</h1><p>{{ t('从 NEF 合成 DNG，运行算法评估、基准或镜头校准。') }}</p></div>
    </div>
    <div class="tool-form">
      <section class="form-section">
        <h2>{{ t('任务') }}</h2>
        <div class="form-fields">
          <label>{{ t('操作方式') }}
            <select v-model="mode" :disabled="busy !== null">
              <option value="merge">{{ t('合成 DNG') }}</option>
              <option value="advanced">{{ t('命令参数') }}</option>
            </select>
          </label>
          <label v-if="mode === 'advanced'">{{ t('命令') }}
            <select v-model="command" :disabled="busy !== null">
              <option v-for="[value, label] in commands" :key="value" :value="value">{{ t(label) }} · {{ value }}</option>
            </select>
          </label>
        </div>
        <label v-if="mode === 'advanced' && !['help', 'version', 'licenses'].includes(command)" class="tool-arguments">
          {{ t('参数（每行一个，带空格的路径直接填写）') }}
          <textarea v-model="argumentsText" rows="6" spellcheck="false" :disabled="busy !== null" />
        </label>
      </section>
      <template v-if="mode === 'merge'">
        <section v-file-drop="busy ? undefined : (paths: string[]) => choose(false, paths)" class="form-section">
          <h2>{{ t('NEF 原片') }}</h2>
          <div class="tool-actions">
            <button type="button" class="card-button" :disabled="!desktop || busy !== null" @click="choose()"><FolderOpen :size="16" /> {{ t('选择 NEF…') }}</button>
            <button v-file-drop="busy ? undefined : (paths: string[]) => choose(true, paths)" type="button" class="card-button" :disabled="!desktop || busy !== null" @click="choose(true)">{{ t('选择文件夹…') }}</button>
          </div>
          <p class="field-note">{{ t('可将文件拖到此处。') }}</p>
          <p v-if="directory" class="field-note">{{ directory }}</p>
          <ul v-else-if="sources.length" class="tool-file-list">
            <li v-for="file in sources" :key="file"><span :title="file">{{ basename(file) }}</span></li>
          </ul>
        </section>
        <section class="form-section">
          <h2>{{ t('合成选项') }}</h2>
          <div class="form-fields">
            <label>{{ t('算法') }}
              <select v-model="algorithm" :disabled="busy !== null">
                <option v-for="name in ['adaptive', 'fast', 'handheld', 'legacy', 'reference']" :key="name">{{ name }}</option>
              </select>
            </label>
            <label>{{ t('输出倍率') }}
              <select v-model="scale" :disabled="busy !== null || algorithm === 'legacy'">
                <option value="">{{ t('自动') }}</option>
                <option value="1">1×</option>
                <option value="2">2×</option>
              </select>
            </label>
            <label>{{ t('运动补偿') }}
              <select v-model="motion" :disabled="busy !== null">
                <option value="">{{ t('按算法默认') }}</option>
                <option value="auto">{{ t('自动') }}</option>
                <option value="on">{{ t('开启') }}</option>
                <option value="off">{{ t('关闭') }}</option>
              </select>
            </label>
          </div>
          <label class="tool-check"><input v-model="localMotion" type="checkbox" :disabled="busy !== null || !['adaptive', 'handheld'].includes(algorithm)" /> {{ t('搜索局部运动') }}</label>
        </section>
      </template>
      <section v-if="log.length" class="form-section">
        <h2>{{ t('运行日志') }}</h2>
        <pre class="tool-log">{{ log.join("\n") }}</pre>
      </section>
      <div class="form-footer">
        <div class="tool-feedback">
          <p v-if="error" class="tool-error" role="alert">{{ nativeMessage(error) }}</p>
          <p v-else-if="status" role="status">{{ cancelling ? t('正在取消…') : status }}</p>
        </div>
        <button v-if="busy === 'run'" type="button" class="primary-button" :disabled="cancelling" @click="cancel">{{ t('取消任务') }}</button>
        <button v-else type="button" class="primary-button" :disabled="!desktop || busy !== null || (mode === 'merge' && !sources.length && !directory)" @click="run">
          {{ mode === 'merge' ? t('合成 DNG…') : t('运行命令') }}
        </button>
      </div>
    </div>
  </main>
</template>
