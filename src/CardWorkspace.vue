<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { AudioLines, Download, ExternalLink, HardDrive, Palette, RefreshCw, Settings, Package } from "@lucide/vue";
import CardAssets from "./CardAssets.vue";

export interface ModuleCard {
  id: string;
  root: string;
  label: string;
  fileSystem: string;
  size: number;
  free: number;
  files: string[];
}

interface UpdateCheck {
  release: { version: string; assetName: string; size: number };
  installed: string | null;
  comparison: "older" | "same" | "newer" | "unknown";
}

type LutSetting = "lutPreview" | "lutBase" | "lutStrength";
type Setting = "iso" | "bitrate" | "shutter" | LutSetting;
type SettingsTab = "settings" | "shutter" | "lut";
interface ModuleSettings extends Record<Setting, number | null> {
  directory: string;
  files: string[];
  shutterSlots: number[];
}

const props = defineProps<{ card: ModuleCard }>();
const emit = defineEmits<{ refresh: [] }>();
const moduleFiles = ["Z72APP.BIN", "Z72MAIN.BIN", "Z72SLV.BIN", "Z72SMAIN.BIN"];
const switches = [
  { key: "iso", label: "双击 ISO 切换自动 ISO", file: "ISO.CFG" },
  { key: "bitrate", label: "提升视频码率", file: "BITRATE.CFG" },
] as const;
const settingFiles = {
  iso: "ISO.CFG", bitrate: "BITRATE.CFG", shutter: "SOUNDDEV.CFG",
  lutPreview: "LUTVIEW.CFG", lutBase: "LUTBASE.CFG", lutStrength: "LUTSTR.CFG",
};
const lutSettings: { key: LutSetting; label: string; options: string[] }[] = [
  { key: "lutPreview", label: "取景预览", options: ["关闭", "开启"] },
  {
    key: "lutBase", label: "基础照片风格",
    options: [
      "自动", "标准", "自然", "鲜艳", "单色", "人像", "风景", "平面",
      "梦幻", "清晨", "流行", "星期天", "低沉", "戏剧", "静寂", "漂白", "忧郁", "纯净",
      "牛仔布", "玩具", "棕褐色", "蓝色", "红色", "粉色", "木炭", "石墨", "双色", "黑碳", "中性",
    ],
  },
  { key: "lutStrength", label: "强度", options: Array.from({ length: 11 }, (_, step) => `${step * 10}%`) },
];

const tab = ref<"version" | SettingsTab>("version");
const settingsTitle = computed(() => tab.value === "shutter" ? "播放设置" : tab.value === "lut" ? "照片 3D LUT 设置" : "模块设置");
const installed = ref<string | null>(null);
const checking = ref(false);
const applying = ref(false);
const confirmation = ref(false);
const checked = ref<UpdateCheck | null>(null);
const result = ref("");
const versionError = ref("");
const versionLoading = ref(true);
const settings = ref<ModuleSettings | null>(null);
const settingsLoading = ref(false);
const saving = ref<Setting | null>(null);
const settingsError = ref("");
const settingsResult = ref("");
const iso = ref(false);
const bitrate = ref(false);
const soundSlot = ref(0);
const soundBurst = ref(0);
const soundVolume = ref(5);
const lutInputs = ref({ lutPreview: 1, lutBase: 1, lutStrength: 10 });
const soundValue = computed(() => (soundVolume.value << 8) | (soundBurst.value << 4) | soundSlot.value);
const usedPercent = computed(() => props.card.size > 0
  ? Math.max(0, Math.min(100, (1 - props.card.free / props.card.size) * 100))
  : 0);

const checkMessage = computed(() => {
  switch (checked.value?.comparison) {
    case "older": return "发现可用更新。";
    case "same": return props.card.files.length === moduleFiles.length ? "卡上模块已是最新正式版。" : "当前版本文件不完整，可以重新写入四个模块。";
    case "newer": return "卡上版本高于最新正式版。";
    case "unknown": return "未能识别卡上版本，可以写入最新正式版。";
    default: return "从 GitHub 检查 Z7II Extensions 的最新正式版。";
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
  return `${(bytes / 1024 ** unit).toLocaleString("zh-CN", { maximumFractionDigits: 1 })} ${units[unit]}`;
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

async function checkUpdate() {
  checking.value = true;
  confirmation.value = false;
  versionError.value = "";
  try {
    checked.value = await invoke<UpdateCheck>("check_module_update", { cardId: props.card.id });
    installed.value = checked.value.installed;
  } catch (error) {
    checked.value = null;
    versionError.value = String(error);
  } finally {
    checking.value = false;
  }
}

async function updateCard() {
  if (!canUpdate.value || !checked.value || applying.value) return;
  applying.value = true;
  confirmation.value = false;
  versionError.value = "";
  result.value = "";
  try {
    const update = await invoke<{ version: string; backupPath: string | null }>("update_card_modules", {
      cardId: props.card.id, version: checked.value.release.version,
    });
    installed.value = update.version;
    checked.value = { ...checked.value, installed: update.version, comparison: "same" };
    result.value = update.backupPath
      ? `已更新至 ${update.version}。原模块备份于 ${update.backupPath}`
      : "卡上的四个模块与发布包一致。";
    emit("refresh");
  } catch (error) {
    versionError.value = String(error);
  } finally {
    applying.value = false;
  }
}

async function readSettings() {
  settingsLoading.value = true;
  settingsError.value = "";
  settingsResult.value = "";
  try {
    const current = await invoke<ModuleSettings>("read_module_settings", { cardId: props.card.id });
    settings.value = current;
    iso.value = current.iso === 1;
    bitrate.value = current.bitrate === 1;
    if (current.shutter !== null) {
      soundSlot.value = current.shutter & 15;
      soundBurst.value = (current.shutter >> 4) & 15;
      soundVolume.value = current.shutter >> 8;
    }
    lutInputs.value = {
      lutPreview: current.lutPreview ?? 1,
      lutBase: current.lutBase ?? 1,
      lutStrength: current.lutStrength ?? 10,
    };
  } catch (error) {
    settings.value = null;
    settingsError.value = String(error);
  } finally {
    settingsLoading.value = false;
  }
}

function openSettings(next: SettingsTab) {
  tab.value = next;
  settingsError.value = "";
  settingsResult.value = "";
  if (!settings.value && !settingsLoading.value) void readSettings();
}

function switchValue(setting: "iso" | "bitrate") {
  return Number(setting === "iso" ? iso.value : bitrate.value);
}

async function save(setting: Setting, value: number) {
  const current = settings.value;
  if (!current || saving.value) return;
  const expected = current[setting];
  if (expected === null) return;
  saving.value = setting;
  settingsError.value = "";
  settingsResult.value = "";
  try {
    await invoke("save_module_setting", { cardId: props.card.id, setting, expected, value });
    current[setting] = value;
    const filename = settingFiles[setting];
    if (!current.files.some((file) => file.toUpperCase() === filename)) {
      current.files = [...current.files, filename].sort();
    }
    settingsResult.value = `已保存 ${filename}。`;
  } catch (error) {
    settingsError.value = String(error);
  } finally {
    saving.value = null;
  }
}

function openRelease() {
  if (!checked.value) return;
  const tag = encodeURIComponent(checked.value.release.version);
  void openUrl(`https://github.com/JKWTCN/z7ii-extensions/releases/tag/${tag}`);
}
</script>

<template>
  <article class="card-workspace">
    <header class="card-device">
      <span class="profile-icon"><HardDrive :size="23" :stroke-width="1.7" /></span>
      <div>
        <h1>{{ card.label || '模块存储卡' }}</h1>
        <p>{{ card.root }} · {{ card.fileSystem }}<template v-if="card.size"> · {{ formatBytes(card.size) }}</template></p>
      </div>
    </header>

    <nav class="card-tabs" aria-label="存储卡管理">
      <button type="button" :aria-current="tab === 'version' ? 'page' : undefined" @click="tab = 'version'">
        <Package :size="16" /> 版本与更新
      </button>
      <button type="button" :aria-current="tab === 'settings' ? 'page' : undefined" :disabled="applying" @click="openSettings('settings')">
        <Settings :size="16" /> 模块设置
      </button>
      <button type="button" :aria-current="tab === 'shutter' ? 'page' : undefined" :disabled="applying" @click="openSettings('shutter')">
        <AudioLines :size="16" /> 快门声
      </button>
      <button type="button" :aria-current="tab === 'lut' ? 'page' : undefined" :disabled="applying" @click="openSettings('lut')">
        <Palette :size="16" /> 照片 3D LUT
      </button>
    </nav>

    <template v-if="tab === 'version'">
      <section class="card-panel" aria-labelledby="card-version">
        <h2 id="card-version">卡载模块</h2>
        <dl class="card-facts">
          <div><dt>当前版本</dt><dd>{{ versionLoading ? '读取中…' : installed ?? '无法识别' }}</dd></div>
          <div><dt>GitHub 最新版</dt><dd>{{ checked?.release.version ?? '待检查' }}</dd></div>
        </dl>
        <p class="field-note">{{ checkMessage }}</p>
        <div class="card-actions">
          <button type="button" class="card-button" :disabled="checking || applying || versionLoading" @click="checkUpdate">
            <RefreshCw :size="15" /> {{ checking ? '检查中…' : '检查更新' }}
          </button>
          <button v-if="canUpdate" type="button" class="card-button card-button-accent" :disabled="applying || checking" @click="confirmation = true">
            <Download :size="15" /> {{ applying ? '下载并更新中…' : '下载并更新' }}
          </button>
          <button v-if="checked" type="button" class="card-link" @click="openRelease">
            发布说明 <ExternalLink :size="13" />
          </button>
        </div>
        <div v-if="confirmation && checked" class="card-confirmation">
          <p>从 GitHub 下载 {{ checked.release.assetName }}（{{ formatBytes(checked.release.size) }}），更新 {{ card.root }} 上的四个模块。原模块会备份到电脑。</p>
          <p class="card-host-note">此卡载包要求相机已安装 1.70-r5 宿主。</p>
          <div class="card-actions">
            <button type="button" class="card-button card-button-accent" @click="updateCard">确认更新 {{ card.root }}</button>
            <button type="button" class="card-button" @click="confirmation = false">取消</button>
          </div>
        </div>
        <p v-if="applying" class="field-note" role="status">正在下载、校验并更新，请保持存储卡连接。</p>
        <p v-if="versionError" class="file-error" role="alert">{{ versionError }}</p>
        <p v-if="result" class="field-note" role="status">{{ result }}</p>
      </section>

      <section class="card-panel" aria-labelledby="card-files">
        <h2 id="card-files">卡上文件</h2>
        <ul class="card-file-list">
          <li v-for="file in moduleFiles" :key="file">
            <code>{{ file }}</code><span>{{ card.files.includes(file) ? '已安装' : '缺失' }}</span>
          </li>
        </ul>
      </section>
    </template>

    <template v-else>
      <CardAssets
        v-if="tab === 'shutter' || tab === 'lut'"
        :key="tab"
        :mode="tab"
        :card-id="card.id"
        :root="card.root"
        @slots="(usable) => { if (settings) settings.shutterSlots = usable; }"
      />
      <section class="card-panel" aria-labelledby="card-settings">
        <div class="card-section-heading">
          <h2 id="card-settings">{{ settingsTitle }}</h2>
          <button type="button" class="card-button" :disabled="settingsLoading || saving !== null" @click="readSettings">
            <RefreshCw :size="15" /> 重新读取
          </button>
        </div>
        <p v-if="settingsLoading" class="field-note" role="status">正在读取卡上设置…</p>
        <template v-else-if="settings">
          <p class="field-note">{{ card.root }}{{ settings.directory }} · 当前配置</p>
          <template v-if="tab === 'settings'">
            <div v-for="item in switches" :key="item.key" class="card-setting-row">
              <label>
                <input v-if="item.key === 'iso'" v-model="iso" type="checkbox" :disabled="settings.iso === null || saving !== null" />
                <input v-else v-model="bitrate" type="checkbox" :disabled="settings.bitrate === null || saving !== null" />
                {{ item.label }}
              </label>
              <span v-if="settings[item.key] === null" class="field-note">{{ item.file }} 格式无法识别</span>
              <button v-else type="button" class="card-button" :disabled="saving !== null || settings[item.key] === switchValue(item.key)" @click="save(item.key, switchValue(item.key))">保存</button>
            </div>
          </template>

          <div v-else-if="tab === 'shutter'" class="card-setting-row card-shutter">
            <p v-if="settings.shutter === null" class="field-note">SOUNDDEV.CFG 格式无法识别。</p>
            <template v-else>
              <div class="form-fields">
                <label>音效
                  <select v-model.number="soundSlot" :disabled="saving !== null">
                    <option :value="0">关闭</option>
                    <option v-for="slot in 5" :key="slot" :value="slot" :disabled="!settings.shutterSlots.includes(slot)">
                      SHUTTER{{ slot }}.WAV{{ settings.shutterSlots.includes(slot) ? '' : '（不可用）' }}
                    </option>
                  </select>
                </label>
                <label>连拍时播放
                  <select v-model.number="soundBurst" :disabled="saving !== null">
                    <option :value="0">仅第一张</option>
                    <option :value="1">每张照片</option>
                    <option :value="2">每张从头播放</option>
                  </select>
                </label>
                <label>音量
                  <select v-model.number="soundVolume" :disabled="saving !== null">
                    <option v-for="volume in 5" :key="volume" :value="volume">{{ volume }}</option>
                  </select>
                </label>
              </div>
              <button type="button" class="card-button" :disabled="saving !== null || soundValue === settings.shutter" @click="save('shutter', soundValue)">保存快门设置</button>
            </template>
          </div>
          <template v-else>
            <div v-for="item in lutSettings" :key="item.key" class="card-setting-row">
              <label class="lut-setting-label">
                {{ item.label }}
                <select v-model.number="lutInputs[item.key]" :disabled="settings[item.key] === null || saving !== null">
                  <option v-for="(label, index) in item.options" :key="index" :value="index">{{ label }}</option>
                </select>
              </label>
              <span v-if="settings[item.key] === null" class="field-note">{{ settingFiles[item.key] }} 格式无法识别</span>
              <button v-else type="button" class="card-button" :disabled="saving !== null || lutInputs[item.key] === settings[item.key]" @click="save(item.key, lutInputs[item.key])">保存</button>
            </div>
          </template>

          <details v-if="tab === 'settings'" class="card-config-list">
            <summary>卡上配置文件（{{ settings.files.length }}）</summary>
            <ul v-if="settings.files.length" class="card-file-list">
              <li v-for="file in settings.files" :key="file"><code>{{ file }}</code></li>
            </ul>
            <p v-else class="field-note">当前配置目录中没有 CFG 文件。</p>
          </details>
        </template>
        <p v-if="settingsError" class="file-error" role="alert">{{ settingsError }}</p>
        <p v-if="settingsResult" class="field-note" role="status">{{ settingsResult }}</p>
      </section>
    </template>

    <footer v-if="card.size" class="card-storage">
      <div class="card-storage-label"><span>存储空间</span><span>{{ formatBytes(card.free) }} 可用 / {{ formatBytes(card.size) }}</span></div>
      <div class="card-meter" role="meter" aria-label="已用存储空间" :aria-valuenow="Math.round(usedPercent)" aria-valuemin="0" aria-valuemax="100">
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
.card-section-heading, .card-setting-row { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; }
.card-section-heading h2 { margin: 0; }
.card-setting-row { min-height: 47px; margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--subtle-border); font-size: 13px; }
.card-setting-row > label { display: flex; align-items: center; gap: 7px; }
.card-setting-row input { margin: 0; accent-color: var(--accent); }
.card-shutter { justify-content: start; gap: 10px; }
.card-shutter .form-fields { width: 100%; }
.lut-setting-label { flex-wrap: wrap; }
.lut-setting-label select { width: auto; }
.card-config-list { margin-top: 13px; border-top: 1px solid var(--subtle-border); }
.card-config-list summary { padding: 10px 0; color: var(--muted); font-size: 13px; cursor: pointer; }
</style>
