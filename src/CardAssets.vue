<script setup lang="ts">
import { nativeMessage, t } from "./i18n";
import { computed, onMounted, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RefreshCw, Upload } from "@lucide/vue";
import { lutName } from "./photoFiles";
import ReferenceEditor from "./ReferenceEditor.vue";
import { referenceBytes } from "./referenceImage";

export type AssetMode = "reference" | "np3" | "shutter" | "lut";

interface AssetSlot {
  slot: number;
  present: boolean;
  valid?: boolean;
  audio?: { channels: number; durationMs: number } | null;
}

interface Np3Assets {
  presets: { filename: string; version: string | null }[];
  calibration: boolean;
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
  | { kind: "importData"; slot: number; data: Uint8Array }
  | { kind: "remove"; slot: number }
  | { kind: "import"; preview: string; table: string }
  | { kind: "importCube"; source: string; name: string }
  | { kind: "remove"; name: string }
  | { kind: "import"; sources: string[] }
  | { kind: "remove"; filename: string }
  | { kind: "importCalibration"; source: string }
  | { kind: "removeCalibration" };

const props = defineProps<{ cardId: string; root: string; mode: AssetMode }>();
const panels = {
  reference: {
    title: "构图参考图", note: "卡根目录 · Z72REF1.RFG 至 Z72REF6.RFG",
    change: "change_card_reference",
    guide: ["RFG 转换说明", "composition-reference.md"],
  },
  np3: {
    title: "NP3 预设", note: "CUSTOMPC/ · 相机最多显示 99 个兼容预设",
    change: "change_card_np3",
    guide: ["NP3 兼容性说明", "flexible-color.md"],
  },
  shutter: {
    title: "卡上快门声", note: "卡根目录 · 48 kHz、16 位 PCM WAV，最长 1 秒",
    change: "change_card_shutter",
  },
  lut: {
    title: "照片 3D LUT", note: "LUT/ · 同名 .LUT 和 .Y3D 文件成对安装，机身按文件名排序取前 16 组。",
    change: "change_card_lut",
    guide: [".cube 转换说明", "3d-lut.md#转换和安装"],
  },
} as const;
const panel = computed(() => panels[props.mode]);
const guide = computed(() => "guide" in panel.value ? panel.value.guide : undefined);
const slotMode = computed(() => props.mode === "shutter" || props.mode === "reference");

const slots = ref<AssetSlot[]>([]);
const np3 = ref<Np3Assets>({ presets: [], calibration: false });
const luts = ref<LutEntry[]>([]);
const pending = ref<Change | null>(null);
const referenceInput = ref<HTMLInputElement | null>(null);
const referenceSlot = ref<number | null>(null);
const referenceEdit = shallowRef<{ slot: number; file: File } | null>(null);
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

function slotName(slot: number) {
  return props.mode === "reference" ? `Z72REF${slot}.RFG` : `SHUTTER${slot}.WAV`;
}

function changeLabel(change: Change) {
  if ("slot" in change) return slotName(change.slot);
  if (change.kind === "importCube") return change.name;
  if (change.kind === "importCalibration" || change.kind === "removeCalibration") return "Z72NPCAL.BIN";
  if (change.kind === "remove") return "filename" in change ? change.filename : change.name;
  if ("sources" in change) return change.sources.length === 1 ? filename(change.sources[0]) : t('{0} 个 NP3 文件', [change.sources.length]);
  return filename(change.preview).slice(0, -4);
}

function writesFiles(change: Change) {
  return change.kind === "import" || change.kind === "importData" || change.kind === "importCalibration" || change.kind === "importCube";
}

const confirmation = computed(() => {
  const change = pending.value;
  if (!change) return "";
  const name = changeLabel(change);
  const folder = props.mode === "lut" ? "LUT"
    : props.mode === "np3" && !change.kind.endsWith("Calibration") ? "CUSTOMPC" : "";
  const target = props.root + folder;
  return writesFiles(change)
    ? t('将 {0} 写入 {1}，同名旧文件会先备份到电脑。', [name, target])
    : t('将 {0} 备份到电脑后，从 {1} 移出。', [name, target]);
});

async function readEntries() {
  const args = { cardId: props.cardId };
  if (slotMode.value) {
    const command = props.mode === "reference" ? "read_card_references" : "read_card_shutter_slots";
    slots.value = await invoke<AssetSlot[]>(command, args);
  } else if (props.mode === "np3") {
    np3.value = await invoke<Np3Assets>("read_card_np3", args);
  } else {
    luts.value = await invoke<LutEntry[]>("read_card_luts", args);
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

async function chooseSlot(slot: number) {
  if (props.mode === "reference") {
    referenceSlot.value = slot;
    referenceInput.value?.click();
    return;
  }
  await run(async () => {
    const source = await open({ title: t('选择快门音效'), filters: [{ name: "PCM WAV", extensions: ["wav"] }] });
    if (source) pending.value = { kind: "import", slot, source };
  });
}

async function selectReference() {
  const input = referenceInput.value;
  const file = input?.files?.[0];
  const slot = referenceSlot.value;
  if (input) input.value = "";
  if (!file || slot === null) return;
  error.value = "";
  result.value = "";
  if (/\.rfg$/i.test(file.name)) {
    await run(async () => {
      if (file.size !== referenceBytes) {
        throw new Error(nativeMessage("文件不是 Z7II Extensions 支持的 360×240 RFG 参考图。"));
      }
      pending.value = { kind: "importData", slot, data: new Uint8Array(await file.arrayBuffer()) };
      referenceEdit.value = null;
    });
  } else {
    referenceEdit.value = { slot, file };
  }
}

function reviewReference(data: Uint8Array) {
  if (!referenceEdit.value) return;
  pending.value = { kind: "importData", slot: referenceEdit.value.slot, data };
}

async function chooseNp3() {
  await run(async () => {
    const sources = await open({ title: t('选择 NP3 预设'), multiple: true, filters: [{ name: t('NP3 预设'), extensions: ["np3"] }] });
    if (sources?.length) pending.value = { kind: "import", sources };
  });
}

async function chooseCalibration() {
  await run(async () => {
    const source = await open({ title: t('选择 NP3 校准文件'), filters: [{ name: t('NP3 校准文件'), extensions: ["bin"] }] });
    if (source) pending.value = { kind: "importCalibration", source };
  });
}

async function chooseLut() {
  await run(async () => {
    const selected = await open({
      title: t('同时选择同名的 LUT 和 Y3D 文件'),
      multiple: true,
      filters: [{ name: t('照片 3D LUT 文件对'), extensions: ["lut", "y3d"] }],
    });
    if (!selected) return;
    const preview = selected.find((path) => path.toLowerCase().endsWith(".lut"));
    const table = selected.find((path) => path.toLowerCase().endsWith(".y3d"));
    if (selected.length !== 2 || !preview || !table ||
      filename(preview).slice(0, -4).toLowerCase() !== filename(table).slice(0, -4).toLowerCase()) {
      throw new Error(t('请选择一组同名的 .LUT 和 .Y3D 文件。'));
    }
    pending.value = { kind: "import", preview, table };
  });
}

async function chooseCube() {
  await run(async () => {
    const source = await open({ title: t('选择要转换的 SDR 3D Cube'), filters: [{ name: "3D Cube", extensions: ["cube"] }] });
    if (source) pending.value = { kind: "importCube", source, name: lutName(source) };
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
    const payload = change.kind === "importData" ? { kind: "importData", data: Array.from(change.data) } : change;
    const args = { cardId: props.cardId, change: payload, ...("slot" in change ? { slot: change.slot } : {}) };
    const backup = await invoke<string | null>(panel.value.change, args);
    if (change.kind === "importData") referenceEdit.value = null;
    const name = changeLabel(change);
    const message = writesFiles(change) ? t('已写入 {0}。', [name]) : t('已移出 {0}。', [name]);
    result.value = backup ? t('{0}备份位于 {1}', [message, backup]) : message;
    await readEntries();
  });
}

function lutStatus(entry: LutEntry) {
  if (!entry.hasPreview) return t('缺少 .LUT');
  if (!entry.hasTable) return t('缺少 .Y3D');
  if (!entry.previewValid || !entry.format) return t('格式无效');
  return entry.slot ? `L${String(entry.slot).padStart(2, "0")} · ${entry.format}` : t('超出 16 槽');
}

function openConverterGuide() {
  if (guide.value) void openUrl(`https://github.com/JKWTCN/z7ii-extensions/blob/main/docs/${guide.value[1]}`);
}
</script>

<template>
  <section class="card-panel" :aria-label="t(panel.title)">
    <div class="card-section-heading">
      <h2>{{ t(panel.title) }}</h2>
      <div class="asset-actions">
        <template v-if="mode === 'lut'">
          <button type="button" class="card-button card-button-accent" :disabled="busy || pending !== null" @click="chooseCube">
            <Upload :size="15" /> {{ t('转换 .cube 并写卡') }}
          </button>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="chooseLut">{{ t('导入文件对') }}</button>
        </template>
        <button v-else-if="mode === 'np3'" type="button" class="card-button card-button-accent" :disabled="busy || pending !== null" @click="chooseNp3">
          <Upload :size="15" /> {{ t('导入 NP3') }}
        </button>
        <button type="button" class="card-button" :disabled="busy || pending !== null" @click="run(readEntries)">
          <RefreshCw :size="15" /> {{ t('重新读取') }}
        </button>
      </div>
    </div>

    <p class="field-note">{{ t(panel.note) }}</p>

    <input
      v-if="mode === 'reference'" ref="referenceInput" type="file"
      accept="image/jpeg,image/png,.jpg,.jpeg,.png,.rfg" hidden @change="selectReference"
    />
    <ReferenceEditor
      v-if="referenceEdit" :file="referenceEdit.file" :slot="referenceEdit.slot" :disabled="busy || pending !== null"
      @choose="chooseSlot(referenceEdit.slot)" @cancel="referenceEdit = null" @save="reviewReference"
    />
    <p v-if="!loaded && busy" class="field-note" role="status">{{ t('正在读取存储卡…') }}</p>
    <ul v-if="loaded && slotMode && !referenceEdit" class="asset-list">
      <li v-for="item in slots" :key="item.slot">
        <div class="asset-info">
          <code>{{ slotName(item.slot) }}</code>
          <small v-if="item.audio">{{ item.audio.channels === 1 ? t('单声道') : t('双声道') }} · {{ item.audio.durationMs }} ms</small>
          <small v-else-if="item.valid">360 × 240</small>
          <small v-else>{{ item.present ? t('格式无效') : t('空槽') }}</small>
        </div>
        <div class="asset-actions">
          <button v-if="item.audio" type="button" class="card-button" :disabled="busy || pending !== null" @click="previewAudio(item.slot)">{{ t('试听') }}</button>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="chooseSlot(item.slot)">
            {{ mode === 'reference' ? (item.present ? t('替换图片…') : t('导入图片…')) : (item.present ? t('替换') : t('导入')) }}
          </button>
          <button v-if="item.present" type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'remove', slot: item.slot }">{{ t('移出') }}</button>
        </div>
      </li>
    </ul>
    <div v-if="mode === 'shutter' && audition && audioUrl" class="asset-preview">
      <span>{{ t('试听 SHUTTER') }}{{ audition.slot }}.WAV</span>
      <audio :src="audioUrl" controls autoplay :aria-label="t('试听卡上快门声')" />
    </div>
    <template v-if="loaded && mode === 'np3'">
      <ul class="asset-list">
        <li v-for="entry in np3.presets" :key="entry.filename">
          <div class="asset-info">
            <code>{{ entry.filename }}</code>
            <small>{{ entry.version ? 'NP3 ' + entry.version : t('格式未识别') }}</small>
          </div>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'remove', filename: entry.filename }">{{ t('移出') }}</button>
        </li>
        <li>
          <div class="asset-info"><code>Z72NPCAL.BIN</code><small>{{ t('卡根目录 ·') }} {{ np3.calibration ? t('已安装') : t('未安装') }}</small></div>
          <div class="asset-actions">
            <button type="button" class="card-button" :disabled="busy || pending !== null" @click="chooseCalibration">{{ np3.calibration ? t('替换') : t('导入') }}</button>
            <button v-if="np3.calibration" type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'removeCalibration' }">{{ t('移出') }}</button>
          </div>
        </li>
      </ul>
    </template>
    <template v-if="loaded && mode === 'lut'">
      <ul v-if="luts.length" class="asset-list">
        <li v-for="entry in luts" :key="entry.name">
          <div class="asset-info"><code>{{ entry.name }}</code><small>{{ lutStatus(entry) }}</small></div>
          <button type="button" class="card-button" :disabled="busy || pending !== null" @click="pending = { kind: 'remove', name: entry.name }">{{ t('移出') }}</button>
        </li>
      </ul>
      <p v-else class="field-note">{{ t('卡上还没有照片 3D LUT。') }}</p>
    </template>
    <button v-if="guide" type="button" class="card-link converter-link" @click="openConverterGuide">
      {{ t(guide[0]) }} <ExternalLink :size="13" />
    </button>
    <div v-if="pending" class="card-confirmation">
      <label v-if="pending.kind === 'importCube'" class="asset-name">
        {{ t('LUT 文件名') }} <input v-model.trim="pending.name" type="text" maxlength="19" />
      </label>
      <p>{{ confirmation }}</p>
      <div class="card-actions">
        <button type="button" class="card-button card-button-accent" :disabled="busy || (pending.kind === 'importCube' && !pending.name)" @click="applyChange">{{ writesFiles(pending) ? t('确认写入') : t('确认移出') }}</button>
        <button type="button" class="card-button" @click="pending = null">{{ t('取消') }}</button>
      </div>
    </div>
    <p v-if="busy && loaded" class="field-note" role="status">{{ t('正在处理…') }}</p>
    <p v-if="error" class="file-error" role="alert">{{ nativeMessage(error) }}</p>
    <p v-if="result" class="field-note" role="status">{{ result }} {{ t('下次完整开机后，机身会重新读取卡上的文件。') }}</p>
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
.asset-name { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 8px; font-size: 13px; }
</style>
