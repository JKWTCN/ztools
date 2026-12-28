<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RefreshCw, Upload } from "@lucide/vue";

interface ShutterSlot {
  slot: number;
  present: boolean;
  audio: { channels: number; durationMs: number } | null;
}

interface LutEntry {
  name: string;
  hasPreview: boolean;
  hasTable: boolean;
  previewValid: boolean;
  format: "Y3D2" | "Y3D3" | "Y3D4" | null;
  slot: number | null;
}

type Change =
  | { kind: "import"; slot: number; source: string }
  | { kind: "remove"; slot: number }
  | { kind: "import"; preview: string; table: string }
  | { kind: "remove"; name: string };

const props = defineProps<{ cardId: string; root: string; mode: "shutter" | "lut" }>();
const emit = defineEmits<{ slots: [usable: number[]] }>();

const slots = ref<ShutterSlot[]>([]);
const luts = ref<LutEntry[]>([]);
const pending = ref<Change | null>(null);
const busy = ref(false);
const loaded = ref(false);
const error = ref("");
const result = ref("");
const audition = ref<{ slot: number; bytes: ArrayBuffer } | null>(null);
const audioUrl = ref("");

watch(audition, (sample, _, onCleanup) => {
  const url = sample ? URL.createObjectURL(new Blob([sample.bytes], { type: "audio/wav" })) : "";
  audioUrl.value = url;
  if (url) onCleanup(() => URL.revokeObjectURL(url));
});

function filename(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

function changeLabel(change: Change) {
  if ("slot" in change) return `SHUTTER${change.slot}.WAV`;
  if (change.kind === "remove") return change.name;
  return filename(change.preview).slice(0, -4);
}

const confirmation = computed(() => {
  const change = pending.value;
  if (!change) return "";
  const name = changeLabel(change);
  return change.kind === "import"
    ? `将 ${name} 写入 ${props.root}，同名旧文件会先备份到电脑。`
    : `将 ${name} 备份到电脑后，从 ${props.root} 移出。`;
});

async function readEntries() {
  if (props.mode === "shutter") {
    slots.value = await invoke<ShutterSlot[]>("read_card_shutter_slots", { cardId: props.cardId });
    emit("slots", slots.value.filter((entry) => entry.audio).map((entry) => entry.slot));
  } else {
    luts.value = await invoke<LutEntry[]>("read_card_luts", { cardId: props.cardId });
  }
  loaded.value = true;
}

async function run(task: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await task();
  } catch (failure) {
    error.value = String(failure);
  } finally {
    busy.value = false;
  }
}

onMounted(() => void run(readEntries));

async function chooseShutter(slot: number) {
  await run(async () => {
    const source = await open({ title: "选择快门音效", filters: [{ name: "PCM WAV", extensions: ["wav"] }] });
    if (source) pending.value = { kind: "import", slot, source };
  });
}

async function chooseLut() {
  await run(async () => {
    const selected = await open({
      title: "同时选择同名的 LUT 和 Y3D 文件",
      multiple: true,
      filters: [{ name: "照片 3D LUT 文件对", extensions: ["lut", "y3d"] }],
    });
    if (!selected) return;
    const preview = selected.find((path) => path.toLowerCase().endsWith(".lut"));
    const table = selected.find((path) => path.toLowerCase().endsWith(".y3d"));
    if (selected.length !== 2 || !preview || !table ||
      filename(preview).slice(0, -4).toLowerCase() !== filename(table).slice(0, -4).toLowerCase()) {
      throw new Error("请选择一组同名的 .LUT 和 .Y3D 文件。");
    }
    pending.value = { kind: "import", preview, table };
  });
}

async function previewAudio(slot: number) {
  await run(async () => {
    audition.value = null;
    const bytes = await invoke<ArrayBuffer>("preview_card_shutter", { cardId: props.cardId, slot });
    audition.value = { slot, bytes };
  });
}

async function applyChange() {
  const change = pending.value;
  if (!change) return;
  pending.value = null;
  result.value = "";
  audition.value = null;
  await run(async () => {
    const args = { cardId: props.cardId, change };
    const backup = "slot" in change
      ? await invoke<string | null>("change_card_shutter", { ...args, slot: change.slot })
      : await invoke<string | null>("change_card_lut", args);
    const name = changeLabel(change);
    const message = change.kind === "import" ? `已写入 ${name}。` : `已移出 ${name}。`;
    result.value = backup ? `${message}备份位于 ${backup}` : message;
    await readEntries();
  });
}

function lutStatus(entry: LutEntry) {
  if (!entry.hasPreview) return "缺少 .LUT";
  if (!entry.hasTable) return "缺少 .Y3D";
  if (!entry.previewValid || !entry.format) return "格式无效";
  return entry.slot ? `L${String(entry.slot).padStart(2, "0")} · ${entry.format}` : "超出 16 槽";
}

function openConverterGuide() {
  void openUrl("https://github.com/JKWTCN/z7ii-extensions/blob/main/docs/3d-lut.md#转换和安装");
}
</script>

<template>
  <section class="card-panel" :aria-label="mode === 'shutter' ? '卡上快门声' : '卡上 3D LUT'">
    <div class="card-section-heading">
      <h2>{{ mode === 'shutter' ? '卡上快门声' : '卡上 3D LUT' }}</h2>
      <div class="asset-actions">
        <button v-if="mode === 'lut'" type="button" class="card-button card-button-accent" :disabled="busy || pending !== null" @click="chooseLut">
          <Upload :size="15" /> 导入文件对
        </button>
        <button type="button" class="card-button" :disabled="busy || pending !== null" @click="run(readEntries)">
          <RefreshCw :size="15" /> 重新读取
        </button>
      </div>
    </div>

    <p v-if="mode === 'shutter'" class="field-note">卡根目录 · 48 kHz、16 位 PCM WAV，最长 1 秒</p>
    <p v-else class="field-note">LUT/ · 同名 .LUT 和 .Y3D 文件成对安装，机身按文件名排序取前 16 组。</p>

    <p v-if="!loaded && busy" class="field-note" role="status">正在读取存储卡…</p>
    <ul v-if="loaded && mode === 'shutter'" class="asset-list">
      <li v-for="item in slots" :key="item.slot">
        <div class="asset-info">
          <code>SHUTTER{{ item.slot }}.WAV</code>
          <small v-if="item.audio">{{ item.audio.channels === 1 ? '单声道' : '双声道' }} · {{ item.audio.durationMs }} ms</small>
          <small v-else>{{ item.present ? '格式无效' : '空槽' }}</small>
        </div>
        <div class="asset-actions">
          <button v-if="item.audio" type="button" class="card-button" :disabled="busy || pending !== null" @click="previewAudio(item.slot)">试听</button>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="chooseShutter(item.slot)">{{ item.present ? '替换' : '导入' }}</button>
          <button v-if="item.present" type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'remove', slot: item.slot }">移出</button>
        </div>
      </li>
    </ul>
    <div v-if="mode === 'shutter' && audition && audioUrl" class="asset-preview">
      <span>试听 SHUTTER{{ audition.slot }}.WAV</span>
      <audio :src="audioUrl" controls autoplay aria-label="试听卡上快门声" />
    </div>
    <template v-if="loaded && mode === 'lut'">
      <ul v-if="luts.length" class="asset-list">
        <li v-for="entry in luts" :key="entry.name">
          <div class="asset-info"><code>{{ entry.name }}</code><small>{{ lutStatus(entry) }}</small></div>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'remove', name: entry.name }">移出</button>
        </li>
      </ul>
      <p v-else class="field-note">卡上还没有照片 3D LUT。</p>
      <button type="button" class="card-link converter-link" @click="openConverterGuide">
        .cube 转换说明 <ExternalLink :size="13" />
      </button>
    </template>
    <div v-if="pending" class="card-confirmation">
      <p>{{ confirmation }}</p>
      <div class="card-actions">
        <button type="button" class="card-button card-button-accent" :disabled="busy" @click="applyChange">确认{{ pending.kind === 'import' ? '写入' : '移出' }}</button>
        <button type="button" class="card-button" @click="pending = null">取消</button>
      </div>
    </div>
    <p v-if="busy && loaded" class="field-note" role="status">正在处理…</p>
    <p v-if="error" class="file-error" role="alert">{{ error }}</p>
    <p v-if="result" class="field-note" role="status">{{ result }} 下次完整开机后，机身会重新读取卡上的文件。</p>
  </section>
</template>

<style scoped>
.asset-list { list-style: none; padding: 0; margin: 10px 0 0; }
.asset-list li { display: flex; justify-content: space-between; gap: 8px; align-items: center; padding: 7px 0; border-top: 1px solid var(--subtle-border); }
.asset-info { display: grid; min-width: 0; gap: 2px; font-size: 13px; overflow-wrap: anywhere; }
.asset-info small { color: var(--muted); font-size: 11px; }
.asset-actions { display: flex; gap: 6px; flex-wrap: wrap; }
.asset-preview { display: flex; flex-wrap: wrap; align-items: center; gap: 9px; margin-top: 10px; color: var(--muted); font-size: 12px; }
.asset-preview audio { margin-top: 0; height: 34px; }
.converter-link { margin-top: 8px; padding-left: 0; }
</style>
