<script setup lang="ts">
import { language, nativeMessage, t } from "./i18n";
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { oneFile } from "./fileDrop";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AudioLines, Download, ExternalLink, HardDrive, Image, LayoutGrid, Palette, RefreshCw, Package, SwatchBook } from "@lucide/vue";
import CardAssets, { type AssetMode } from "./CardAssets.vue";

export interface ModuleCard {
  id: string;
  root: string;
  label: string;
  fileSystem: string;
  size: number;
  free: number;
  files: string[];
  hostFile: boolean;
}

interface UpdateCheck {
  release: { version: string; assetName: string; size: number };
  installed: string | null;
  comparison: "older" | "same" | "newer" | "unknown";
}

interface LocalModuleInfo {
  version: string;
  fingerprint: string;
}

type ModuleChange =
  | { kind: "github"; release: UpdateCheck["release"] }
  | { kind: "local"; source: string; info: LocalModuleInfo }
  | { kind: "uninstall" };

const props = defineProps<{ card: ModuleCard; showTools?: boolean }>();
const emit = defineEmits<{ refresh: []; host: [] }>();
const moduleFiles = ["Z72APP.BIN", "Z72MAIN.BIN", "Z72SLV.BIN", "Z72SMAIN.BIN"];
const assetTabs = [
  { id: "reference", label: "构图参考图", icon: Image },
  { id: "np3", label: "NP3", icon: SwatchBook },
  { id: "shutter", label: "快门声", icon: AudioLines },
  { id: "lut", label: "照片 3D LUT", icon: Palette },
] as const;
const tab = ref<"version" | "tools" | AssetMode>(props.showTools ? "tools" : "version");
const installed = ref<string | null>(null);
const checking = ref<"github" | "local" | null>(null);
const operation = ref<"install" | "uninstall" | null>(null);
const applying = computed(() => operation.value !== null);
const pending = ref<ModuleChange | null>(null);
const checked = ref<UpdateCheck | null>(null);
const result = ref("");
const versionError = ref("");
const versionLoading = ref(true);
const usedPercent = computed(() => props.card.size > 0
  ? Math.max(0, Math.min(100, (1 - props.card.free / props.card.size) * 100))
  : 0);

const checkMessage = computed(() => {
  switch (checked.value?.comparison) {
    case "older": return t('发现可用更新。');
    case "same": return props.card.files.length === moduleFiles.length ? t('卡上模块已是最新正式版。') : t('当前版本文件不完整，可以重新写入四个模块。');
    case "newer": return t('卡上版本高于最新正式版。');
    case "unknown": return props.card.files.length ? t('未能识别卡上版本，可以写入最新正式版。') : t('这张卡可以安装最新正式版。');
    default: return t('从 GitHub 检查 Z7II Extensions 的最新正式版。');
  }
});

const canUpdate = computed(() => checked.value && (
  checked.value.comparison === "older" ||
  checked.value.comparison === "unknown" ||
  (checked.value.comparison === "same" && props.card.files.length < moduleFiles.length)
));

function formatBytes(bytes: number) {
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  const unit = bytes > 0 ? Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1) : 0;
  return `${(bytes / 1024 ** unit).toLocaleString(language.value, { maximumFractionDigits: 1 })} ${units[unit]}`;
}

onMounted(async () => {
  try {
    installed.value = await invoke<string | null>("read_module_version", { cardId: props.card.id });
  } catch (error) {
    versionError.value = String(error);
  } finally {
    versionLoading.value = false;
  }
});

function reviewGitHub() {
  if (checked.value && canUpdate.value) pending.value = { kind: "github", release: checked.value.release };
}

async function checkUpdate(install = false) {
  checking.value = "github";
  pending.value = null;
  versionError.value = "";
  try {
    checked.value = await invoke<UpdateCheck>("check_module_update", { cardId: props.card.id });
    installed.value = checked.value.installed;
    if (install) reviewGitHub();
  } catch (error) {
    checked.value = null;
    versionError.value = String(error);
  } finally {
    checking.value = null;
  }
}

async function chooseLocalModules(folder: boolean, dropped?: string[]) {
  if (checking.value || applying.value) return;
  checking.value = "local";
  pending.value = null;
  versionError.value = "";
  try {
    const source = dropped ? oneFile(dropped) : folder
      ? await open({ title: t('选择包含四个卡载 BIN 的文件夹'), directory: true })
      : await open({ title: t('选择本地卡载模块 ZIP'), filters: [{ name: t('模块 ZIP'), extensions: ["zip"] }] });
    if (!source) return;
    const info = await invoke<LocalModuleInfo>("inspect_local_modules", { source });
    pending.value = { kind: "local", source, info };
  } catch (error) {
    versionError.value = String(error);
  } finally {
    checking.value = null;
  }
}

async function applyCardChange() {
  const change = pending.value;
  if (!change || applying.value || checking.value) return;
  const firstInstall = props.card.files.length === 0;
  operation.value = change.kind === "uninstall" ? "uninstall" : "install";
  pending.value = null;
  versionError.value = "";
  result.value = "";
  try {
    let backupPath: string | null;
    if (change.kind === "uninstall") {
      backupPath = await invoke<string | null>("uninstall_card_modules", { cardId: props.card.id });
      installed.value = null;
      checked.value = null;
      result.value = t('已卸载卡载模块。');
    } else {
      const update = change.kind === "github"
        ? await invoke<{ version: string; backupPath: string | null }>("update_card_modules", {
          cardId: props.card.id, version: change.release.version,
        })
        : await invoke<{ version: string; backupPath: string | null }>("import_card_modules", {
          cardId: props.card.id, source: change.source, fingerprint: change.info.fingerprint,
        });
      installed.value = update.version;
      checked.value = change.kind === "github" && checked.value
        ? { ...checked.value, installed: update.version, comparison: "same" }
        : null;
      result.value = firstInstall ? t('已安装 {0}。', [update.version]) : t('卡上版本为 {0}。', [update.version]);
      backupPath = update.backupPath;
    }
    if (backupPath) result.value += t(' 原模块备份于 {0}', [backupPath]);
    emit("refresh");
  } catch (error) {
    versionError.value = String(error);
  } finally {
    operation.value = null;
  }
}

function openRelease() {
  if (!checked.value) return;
  const tag = encodeURIComponent(checked.value.release.version);
  void openUrl(`https://github.com/JKWTCN/z7ii-extensions/releases/tag/${tag}`);
}
</script>

<template>
  <article class="card-workspace" :class="{ 'card-workspace-summary': tab === 'version' }">
    <header class="card-device">
      <span class="profile-icon"><HardDrive :size="23" :stroke-width="1.7" /></span>
      <div>
        <h1>{{ card.label || t('存储卡') }}</h1>
        <p>{{ card.root }} · {{ card.fileSystem }}<template v-if="card.size"> · {{ formatBytes(card.size) }}</template></p>
      </div>
    </header>

    <nav class="card-tabs" :aria-label="t('存储卡管理')">
      <button type="button" :aria-current="tab === 'version' ? 'page' : undefined" @click="tab = 'version'">
        <Package :size="16" /> {{ t('模块管理') }}
      </button>
      <button
        v-for="asset in assetTabs"
        :key="asset.id"
        type="button"
        :aria-current="tab === asset.id ? 'page' : undefined"
        :disabled="applying"
        @click="tab = asset.id"
      >
        <component :is="asset.icon" :size="16" /> {{ t(asset.label) }}
      </button>
      <button type="button" :aria-current="tab === 'tools' ? 'page' : undefined" :disabled="applying" @click="tab = 'tools'">
        <LayoutGrid :size="16" /> {{ t('工具') }}
      </button>
    </nav>

    <template v-if="tab === 'version'">
      <section v-file-drop="checking || applying ? undefined : (paths: string[]) => chooseLocalModules(false, paths)" class="card-panel" aria-labelledby="card-version">
        <h2 id="card-version">{{ t('卡载插件和模块') }}</h2>
        <dl class="card-facts">
          <div><dt>{{ t('当前版本') }}</dt><dd>{{ versionLoading ? t('读取中…') : installed ?? (card.files.length ? t('无法识别') : t('未安装')) }}</dd></div>
          <div><dt>{{ t('GitHub 最新版') }}</dt><dd>{{ checked?.release.version ?? t('待检查') }}</dd></div>
        </dl>
        <p class="field-note">{{ checkMessage }}</p>
        <div class="card-actions">
          <button v-if="!card.files.length" type="button" class="card-button card-button-accent" :disabled="checking !== null || applying || versionLoading" @click="checkUpdate(true)">
            <Download :size="15" /> {{ checking === 'github' ? t('正在检查 GitHub…') : t('从 GitHub 安装最新模块…') }}
          </button>
          <button v-else type="button" class="card-button" :disabled="checking !== null || applying || versionLoading" @click="checkUpdate()">
            <RefreshCw :size="15" /> {{ checking === 'github' ? t('检查中…') : t('检查更新') }}
          </button>
          <button v-if="canUpdate && !pending" type="button" class="card-button card-button-accent" :disabled="applying || checking !== null" @click="reviewGitHub">
            <Download :size="15" /> {{ card.files.length ? t('下载并更新') : t('下载并安装') }}
          </button>
          <button type="button" class="card-button" :disabled="checking !== null || applying" @click="chooseLocalModules(false)">{{ t('导入本地 ZIP…') }}</button>
          <button type="button" class="card-button" :disabled="checking !== null || applying" @click="chooseLocalModules(true)">{{ t('导入模块文件夹…') }}</button>
          <button v-if="card.files.length" type="button" class="card-button" :disabled="checking !== null || applying" @click="pending = { kind: 'uninstall' }">{{ t('卸载模块…') }}</button>
          <button v-if="checked" type="button" class="card-link" @click="openRelease">
            {{ t('发布说明') }} <ExternalLink :size="13" />
          </button>
        </div>
        <div v-if="pending" class="card-confirmation">
          <p v-if="pending.kind === 'uninstall'">{{ t('将备份并移除 {0} 根目录中现有的卡载模块 BIN。', [card.root]) }}</p>
          <template v-else>
            <p v-if="pending.kind === 'github'">{{ t('从 GitHub 下载') }} {{ pending.release.assetName }}（{{ formatBytes(pending.release.size) }}）。</p>
            <p v-else>{{ t('本地模块') }} {{ pending.info.version }} · {{ pending.source }}</p>
            <p>{{ t('将主副入口插件和模块共四个 BIN 写入 {0} 根目录。覆盖前会备份原文件。', [card.root]) }}</p>
            <p class="card-host-note">{{ t('1.70-r5.1 宿主请使用 v0.49.0 或更新的卡包。v0.49.0 也支持 1.70-r5。') }}</p>
          </template>
          <div class="card-actions">
            <button type="button" class="card-button card-button-accent" @click="applyCardChange">{{ pending.kind === 'uninstall' ? t('确认卸载') : t('确认写入') }} {{ card.root }}</button>
            <button type="button" class="card-button" @click="pending = null">{{ t('取消') }}</button>
          </div>
        </div>
        <p v-if="operation === 'uninstall'" class="field-note" role="status">{{ t('正在备份并卸载模块，请保持存储卡连接。') }}</p>
        <p v-else-if="applying" class="field-note" role="status">{{ t('正在校验并写入模块，请保持存储卡连接。') }}</p>
        <p v-else-if="checking === 'local'" class="field-note" role="status">{{ t('正在检查本地模块包…') }}</p>
        <progress v-if="applying" class="card-write-progress" :aria-label="t('写卡进度')" />
        <p v-if="versionError" class="file-error" role="alert">{{ nativeMessage(versionError) }}</p>
        <p v-if="result" class="field-note" role="status">{{ result }}</p>
      </section>

      <section class="card-panel" aria-labelledby="card-host">
        <h2 id="card-host">{{ t('宿主固件 1.70-r5.1') }}</h2>
        <p class="field-note">{{ card.hostFile ? t('卡根目录已有 Z7_2_0170.bin') : t('卡根目录尚无 Z7_2_0170.bin') }}</p>
        <div class="card-actions">
          <button type="button" class="card-button" :disabled="applying" @click="emit('host')">{{ t('生成或导入宿主固件…') }}</button>
        </div>
      </section>

      <section class="card-panel" aria-labelledby="card-files">
        <h2 id="card-files">{{ t('卡上文件') }}</h2>
        <ul class="card-file-list">
          <li v-for="file in moduleFiles" :key="file">
            <code>{{ file }}</code><span>{{ card.files.includes(file) ? t('已安装') : t('缺失') }}</span>
          </li>
        </ul>
      </section>
    </template>

    <slot v-else-if="tab === 'tools'" name="tools" />
    <CardAssets v-else :key="tab" :mode="tab" :card-id="card.id" :root="card.root" />

    <footer v-if="card.size" class="card-storage">
      <div class="card-storage-label"><span>{{ t('存储空间') }}</span><span>{{ formatBytes(card.free) }} {{ t('可用 /') }} {{ formatBytes(card.size) }}</span></div>
      <div class="card-meter" role="meter" :aria-label="t('已用存储空间')" :aria-valuenow="Math.round(usedPercent)" aria-valuemin="0" aria-valuemax="100">
        <span :style="{ width: usedPercent + '%' }"></span>
      </div>
    </footer>
  </article>
</template>

<style>
.card-device { display: flex; align-items: center; gap: 13px; margin-bottom: 17px; }
.card-device .profile-icon { width: 46px; height: 46px; }
.card-device h1 { margin: 0; overflow-wrap: anywhere; font-size: 24px; line-height: 1.25; }
.card-device p { margin: 4px 0 0; color: var(--muted); font-size: 12px; }
.card-tabs { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 14px; }
.card-tabs button, .card-button, .card-link {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--surface);
  font-size: 13px;
  cursor: pointer;
}
.card-tabs button[aria-current="page"], .card-button-accent {
  border-color: var(--nav-active);
  background: var(--nav-active);
  color: var(--nav-active-text);
  font-weight: 650;
}
.card-tabs button:hover:not(:disabled), .card-button:hover:not(:disabled) { border-color: var(--accent); }
.card-tabs button:disabled, .card-button:disabled { opacity: .55; cursor: default; }
.card-link { border-color: transparent; background: transparent; color: var(--accent); }
.card-link:hover { text-decoration: underline; }
.card-panel { margin-bottom: 12px; padding: 17px; border: 1px solid var(--border); border-radius: 11px; background: var(--surface); }
.card-panel h2 { margin: 0 0 12px; font-size: 16px; }
.card-facts { display: flex; flex-wrap: wrap; gap: 10px 32px; margin: 0; }
.card-facts dt { margin-bottom: 4px; color: var(--muted); font-size: 12px; }
.card-facts dd { margin: 0; font-size: 14px; font-weight: 650; }
.card-actions { display: flex; flex-wrap: wrap; gap: 7px; margin-top: 12px; }
.card-confirmation { margin-top: 12px; padding: 10px; border: 1px solid var(--border); border-radius: 8px; }
.card-confirmation p { margin: 0; font-size: 13px; overflow-wrap: anywhere; }
.card-confirmation .card-host-note { margin-top: 6px; color: var(--muted); font-size: 12px; }
.card-panel .field-note, .card-panel .file-error { overflow-wrap: anywhere; }
.card-file-list { display: grid; grid-template-columns: repeat(auto-fit, minmax(145px, 1fr)); gap: 8px; margin: 0; padding: 0; list-style: none; }
.card-file-list li { display: flex; justify-content: space-between; gap: 6px; padding: 7px; border: 1px solid var(--subtle-border); border-radius: 6px; font-size: 11px; }
.card-file-list li span { color: var(--muted); }
.card-storage { padding: 11px 14px; border: 1px solid var(--border); border-radius: 9px; background: var(--surface); }
.card-storage-label { display: flex; justify-content: space-between; gap: 8px; margin-bottom: 7px; color: var(--muted); font-size: 12px; }
.card-meter { overflow: hidden; height: 7px; border-radius: 4px; background: var(--nav-active); }
.card-meter span { display: block; height: 100%; background: var(--accent); }
.card-section-heading { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; }
.card-section-heading h2 { margin: 0; }

@media (max-height: 700px) {
  .main-content:has(> .card-workspace-summary) { padding-block: 16px; }
  .card-workspace-summary > .card-panel { margin-bottom: 10px; padding: 12px; }
  .card-workspace-summary > .card-panel h2 { margin-bottom: 9px; }
}
</style>
