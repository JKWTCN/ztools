<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { confirm, open, save } from "@tauri-apps/plugin-dialog";
import { Download, File, Folder, FolderPlus, RefreshCw, Upload } from "@lucide/vue";
import { language, nativeMessage, t } from "./i18n";

export interface UsbCard {
  card: "A" | "B";
  access: "ready" | "unavailable" | "emptyOrUnavailable" | "unsupported" | "error";
  files: Record<string, number>;
  configured: number | null;
  modulePath: string | null;
  version: string | null;
  runningVersion: string | null;
  error: string | null;
  versionError: string | null;
}

interface CardEntry {
  name: string;
  alias: string | null;
  directory: boolean;
  bytes: number;
}

interface FolderLocation {
  name: string;
  path: string;
}

type FileChange =
  | { kind: "mkdir"; name: string }
  | { kind: "rename"; name: string; bytes: number }
  | { kind: "delete"; bytes: number }
  | { kind: "upload"; source: string }
  | { kind: "replace"; source: string; bytes: number };

const props = defineProps<{ device: string; cards: UsbCard[]; writable: boolean; disabled: boolean }>();
const busy = ref(false);
const editing = ref(false);
const downloading = ref("");
const trail = ref<FolderLocation[]>([]);
const entries = ref<CardEntry[]>([]);
const error = ref("");
const result = ref("");
const pendingName = ref<{ entry?: CardEntry; value: string } | null>(null);
const current = computed(() => trail.value[trail.value.length - 1]);
const unavailable = computed(() => props.disabled || busy.value || editing.value || Boolean(downloading.value));
const browsable = computed(() => props.cards.filter((card) => card.access === "ready" || card.access === "emptyOrUnavailable"));
const editableFolder = computed(() => props.writable && current.value && !/^[AB]:\\Z72DEV(?:\\|$)/i.test(current.value.path));
const visibleEntries = computed(() => [...entries.value].sort((a, b) => Number(b.directory) - Number(a.directory)
  || a.name.localeCompare(b.name, language.value, { numeric: true })));

function cardSlot(card: "A" | "B") {
  return card === "A" ? "A · CFexpress / XQD" : "B · SD";
}

function entryPath(entry: CardEntry) {
  return `${current.value?.path.replace(/\\$/, "")}\\${entry.alias || entry.name}`;
}

function editableEntry(entry: CardEntry) {
  if (!editableFolder.value || entry.directory) return false;
  const path = entryPath(entry);
  return !/^[AB]:\\Z72(?:APP|MAIN|SLV|SMAIN)\.BIN$/i.test(path)
    && !/^[AB]:\\ASPEC\\CORE[MS]\.APM$/i.test(path)
    && !/^[AB]:\\(?:EXTENSIONS|Z72EXT)\\(?:DEVMODE|USBREL)\.(?:CFG|BAK|TMP)$/i.test(path);
}

async function openFolder(next: FolderLocation[]) {
  if (unavailable.value || !props.device) return;
  const destination = next[next.length - 1];
  if (!destination) return;
  const device = props.device;
  busy.value = true;
  pendingName.value = null;
  result.value = "";
  error.value = "";
  try {
    const contents = await invoke<CardEntry[]>("usb_list_directory", { device, path: destination.path });
    if (props.device === device) {
      trail.value = next;
      entries.value = contents;
    }
  } catch (reason) {
    error.value = String(reason);
  } finally {
    busy.value = false;
  }
}

async function changeFile(path: string, change: FileChange) {
  const folder = current.value;
  const device = props.device;
  if (!folder || unavailable.value || !editableFolder.value) return;
  editing.value = true;
  pendingName.value = null;
  result.value = "";
  error.value = "";
  try {
    const backup = await invoke<string | null>("usb_edit_entry", { device, path, change });
    if (props.device !== device) return;
    result.value = backup ? t('文件已替换，原文件备份在 {0}。', [backup]) : t('已更新卡上文件。');
    entries.value = await invoke<CardEntry[]>("usb_list_directory", { device, path: folder.path });
  } catch (reason) {
    error.value = String(reason);
  } finally {
    editing.value = false;
  }
}

function submitName() {
  const pending = pendingName.value;
  const folder = current.value;
  if (!pending || !folder || !pending.value.trim()) return;
  if (pending.entry) {
    void changeFile(entryPath(pending.entry), { kind: "rename", name: pending.value, bytes: pending.entry.bytes });
  } else {
    void changeFile(folder.path, { kind: "mkdir", name: pending.value });
  }
}

async function uploadEntry(entry?: CardEntry) {
  const folder = current.value;
  const device = props.device;
  if (!folder || unavailable.value || !editableFolder.value) return;
  try {
    const source = await open({ title: entry ? t('选择替换文件') : t('选择要上传的文件') });
    if (!source || props.device !== device || current.value?.path !== folder.path) return;
    if (entry) {
      if (!await confirm(t('替换相机卡上的 {0}？', [entryPath(entry)]), { title: t('替换文件') })) return;
      if (props.device !== device || current.value?.path !== folder.path) return;
      await changeFile(entryPath(entry), { kind: "replace", source, bytes: entry.bytes });
    } else {
      await changeFile(folder.path, { kind: "upload", source });
    }
  } catch (reason) {
    error.value = String(reason);
  }
}

async function deleteEntry(entry: CardEntry) {
  if (unavailable.value || !editableEntry(entry)) return;
  const path = entryPath(entry);
  const device = props.device;
  try {
    const accepted = await confirm(t('永久删除相机卡上的 {0}？', [path]), { title: t('删除文件'), kind: "warning" });
    if (accepted && props.device === device && entryPath(entry) === path) {
      await changeFile(path, { kind: "delete", bytes: entry.bytes });
    }
  } catch (reason) {
    error.value = String(reason);
  }
}

async function saveEntry(entry: CardEntry) {
  if (unavailable.value || !current.value) return;
  const device = props.device;
  const path = entryPath(entry);
  downloading.value = entry.name;
  result.value = "";
  error.value = "";
  try {
    const destination = await save({
      defaultPath: entry.name,
      title: entry.directory ? t('将相机文件夹另存为…') : t('将相机文件另存为…'),
    });
    if (!destination || props.device !== device) return;
    await invoke("usb_download_entry", { device, path, destination, directory: entry.directory });
    result.value = t('已保存到 {0}', [destination]);
  } catch (reason) {
    error.value = String(reason);
  } finally {
    downloading.value = "";
  }
}

watch([() => props.device, browsable], ([device, readable], [previousDevice]) => {
  const active = trail.value[0];
  if (device === previousDevice && (!active || readable.some((card) => active.path.startsWith(`${card.card}:`)))) return;
  trail.value = [];
  entries.value = [];
  pendingName.value = null;
  error.value = "";
  result.value = "";
});
</script>

<template>
  <section class="card-panel" aria-labelledby="usb-card-files">
    <h2 id="usb-card-files">{{ t('相机卡上文件') }}</h2>
    <p v-if="!browsable.length" class="field-note">{{ t('相机卡文件暂不可读取。') }}</p>
    <div v-else class="card-actions">
      <button v-for="card in browsable" :key="card.card" type="button" class="card-button"
        :class="{ 'card-button-accent': trail[0]?.path.startsWith(card.card) }"
        :disabled="unavailable" @click="openFolder([{ name: cardSlot(card.card), path: `${card.card}:\\` }])">
        {{ cardSlot(card.card) }}
      </button>
    </div>
    <p v-if="browsable.length && !writable" class="field-note">{{ t('更新相机的卡载管理入口后可编辑卡上文件。') }}</p>
    <div v-if="current" class="usb-breadcrumb" :aria-label="t('当前文件夹')">
      <template v-for="(part, index) in trail" :key="part.path">
        <span v-if="index" aria-hidden="true">/</span>
        <strong v-if="index === trail.length - 1">{{ part.name }}</strong>
        <button v-else type="button" class="card-button" :disabled="unavailable" @click="openFolder(trail.slice(0, index + 1))">{{ part.name }}</button>
      </template>
      <button type="button" class="card-button" :aria-label="t('刷新文件列表')" :title="t('刷新文件列表')" :disabled="unavailable" @click="openFolder(trail)">
        <RefreshCw :size="14" />
      </button>
    </div>
    <div v-if="editableFolder" class="card-actions usb-file-actions">
      <button type="button" class="card-button" :disabled="unavailable" @click="uploadEntry()"><Upload :size="15" />{{ t('上传文件') }}</button>
      <button type="button" class="card-button" :disabled="unavailable" @click="pendingName = { value: '' }"><FolderPlus :size="16" />{{ t('新建文件夹') }}</button>
    </div>
    <form v-if="pendingName && editableFolder" class="usb-file-name" @submit.prevent="submitName">
      <label for="usb-card-name">{{ pendingName.entry ? t('新文件名') : t('文件夹名称') }}</label>
      <input id="usb-card-name" v-model="pendingName.value" type="text" required :disabled="unavailable" />
      <button type="submit" class="card-button card-button-accent" :disabled="unavailable || !pendingName.value.trim()">{{ t('确认') }}</button>
      <button type="button" class="card-button" :disabled="unavailable" @click="pendingName = null">{{ t('取消') }}</button>
    </form>
    <p v-if="current && !visibleEntries.length && !busy && !error" class="field-note">{{ t('这个文件夹是空的。') }}</p>
    <div v-if="visibleEntries.length" class="usb-entry-scroll" :aria-busy="busy || Boolean(downloading)">
      <table class="usb-entry-table">
        <thead><tr><th scope="col">{{ t('名称') }}</th><th scope="col">{{ t('大小') }}</th><th scope="col">{{ t('操作') }}</th></tr></thead>
        <tbody>
          <tr v-for="entry in visibleEntries" :key="entry.name">
            <td>
              <button v-if="entry.directory" type="button" class="usb-entry-name" :disabled="unavailable"
                @click="openFolder([...trail, { name: entry.name, path: entryPath(entry) }])"><Folder :size="16" />{{ entry.name }}</button>
              <span v-else class="usb-entry-name"><File :size="15" />{{ entry.name }}</span>
            </td>
            <td>{{ entry.directory ? '—' : entry.bytes.toLocaleString(language) + ' B' }}</td>
            <td><div class="usb-file-row-actions">
              <button type="button" class="card-button" :disabled="unavailable" @click="saveEntry(entry)">
                <Download :size="14" />{{ entry.directory ? t('保存文件夹') : t('保存文件') }}
              </button>
              <template v-if="editableEntry(entry)">
                <button type="button" class="card-button" :disabled="unavailable" @click="pendingName = { entry, value: entry.name }">{{ t('重命名') }}</button>
                <button type="button" class="card-button" :disabled="unavailable" @click="uploadEntry(entry)">{{ t('替换文件') }}</button>
                <button type="button" class="card-button" :disabled="unavailable" @click="deleteEntry(entry)">{{ t('删除文件') }}</button>
              </template>
            </div></td>
          </tr>
        </tbody>
      </table>
    </div>
    <p v-if="downloading" class="field-note" role="status">{{ t('正在从相机复制 {0}…', [downloading]) }}</p>
    <p v-else-if="editing" class="field-note" role="status">{{ t('正在处理卡上文件…') }}</p>
    <p v-else-if="busy" class="field-note" role="status">{{ t('读取中…') }}</p>
    <p v-if="error" class="file-error" role="alert">{{ nativeMessage(error) }}</p>
    <p v-if="result" class="field-note" role="status">{{ result }}</p>
  </section>
</template>

<style scoped>
.usb-breadcrumb { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 14px 0 6px; overflow-wrap: anywhere; }
.usb-entry-scroll { max-height: 360px; overflow: auto; }
.usb-entry-table { width: 100%; border-collapse: collapse; text-align: left; }
.usb-entry-table :is(td, th) { padding: 7px 9px; border-bottom: 1px solid var(--border); }
.usb-entry-table :is(td, th):not(:first-child) { white-space: nowrap; }
.usb-file-actions { margin: 8px 0; }
.usb-file-row-actions, .usb-file-name { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; }
.usb-file-name { margin: 10px 0; }
.usb-file-name input { min-width: 0; min-height: 30px; flex: 1 1 140px; }
.usb-entry-name { display: inline-flex; gap: 7px; align-items: center; overflow-wrap: anywhere; }
.usb-entry-name svg { flex-shrink: 0; }
button.usb-entry-name { color: var(--accent); background: transparent; border: 0; padding: 0; text-align: left; cursor: pointer; }
button.usb-entry-name:disabled { cursor: default; }
</style>
