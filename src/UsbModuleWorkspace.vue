<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Usb } from "@lucide/vue";
import { language, nativeMessage, t } from "./i18n";
import UsbCardBrowser, { type UsbCard } from "./UsbCardBrowser.vue";

interface UsbStatus {
  device: string;
  card: "A" | "B";
  configured: number;
  booted: number;
  trialBusy: boolean;
  mainReady: boolean;
  slaveReady: boolean;
  cleanupPending: boolean;
  installed: boolean;
  managementAvailable: boolean;
  activeTrial: number;
}

interface UsbOverview { status: UsbStatus; cards: UsbCard[]; writable: boolean }

type Change =
  | { kind: "github"; version: string }
  | { kind: "local"; source: string; fingerprint: string; version: string }
  | { kind: "uninstall" }
  | { kind: "finish" };

const status = ref<UsbStatus | null>(null);
const cards = ref<UsbCard[]>([]);
const writable = ref(false);
const moduleFiles = ["Z72APP.BIN", "Z72MAIN.BIN", "Z72SLV.BIN", "Z72SMAIN.BIN"];
const busy = ref<"reading" | "applying" | null>(null);
const pending = ref<Change | null>(null);
const error = ref("");
const result = ref("");
const errorText = computed(() => {
  if (error.value === 'Enable Developer mode and install the USB module management loader.')
    return t('请开启相机的开发者模式，并确认启动卡已安装支持 USB 模块管理的入口。');
  if (error.value === 'Expected one Z 7II connected to Windows in MTP/PTP mode.')
    return t('请通过 USB 连接一台处于 MTP/PTP 模式的 Z 7II。');
  return nativeMessage(error.value);
});
const restartPending = computed(() => status.value !== null && status.value.configured !== status.value.booted);
const cleanupCanFinish = computed(() => status.value?.cleanupPending &&
  (!status.value.configured || (status.value.mainReady && status.value.slaveReady)));
const slot = computed(() => status.value ? cardSlot(status.value.card) : "");
const startupCard = computed(() => cards.value.find((card) => card.card === status.value?.card));
const runningVersion = computed(() => startupCard.value?.runningVersion ||
  (!restartPending.value && !status.value?.activeTrial ? startupCard.value?.version : null));

function cardSlot(card: "A" | "B") {
  return card === "A" ? "A · CFexpress / XQD" : "B · SD";
}

function packageNumber(id: number | null | undefined) {
  return id && id !== 0xFFFFFFFF ? id.toString(16).toUpperCase().padStart(8, "0") : "";
}

function cardState(card: UsbCard) {
  if (card.access === "unsupported") return t('卡文件服务不可用');
  if (card.access === "error") return t('读取失败');
  if (card.access === "unavailable") return t('存储卡未就绪');
  if (card.access === "emptyOrUnavailable") return t('未读到卡上文件');
  if (card.configured === 0 || !card.modulePath || (card.card === status.value?.card && !status.value.installed && !status.value.mainReady)) return t('未安装');
  return card.version || t('无法识别版本');
}

async function loadOverview() {
  const overview = await invoke<UsbOverview>("usb_module_status");
  status.value = overview.status;
  cards.value = overview.cards;
  writable.value = overview.writable;
}

async function refresh() {
  if (busy.value) return;
  error.value = "";
  pending.value = null;
  busy.value = "reading";
  try {
    await loadOverview();
  } catch (reason) {
    status.value = null;
    cards.value = [];
    error.value = String(reason);
  } finally {
    busy.value = null;
  }
}

async function choosePackage(source: "github" | "zip" | "folder") {
  busy.value = "reading";
  pending.value = null;
  error.value = "";
  result.value = "";
  try {
    if (source === "github") {
      const release = await invoke<{ version: string }>("usb_module_latest");
      pending.value = { kind: "github", version: release.version };
    } else {
      const path = source === "folder"
        ? await open({ directory: true, title: t('选择包含四个卡载 BIN 的文件夹') })
        : await open({ title: t('选择本地卡载模块 ZIP'), filters: [{ name: t('模块 ZIP'), extensions: ["zip"] }] });
      if (!path) return;
      const info = await invoke<{ version: string; fingerprint: string }>("inspect_local_modules", { source: path });
      pending.value = { kind: "local", source: path, ...info };
    }
  } catch (reason) {
    error.value = String(reason);
  } finally {
    busy.value = null;
  }
}

async function apply(change: Change) {
  const target = status.value;
  if (!target?.managementAvailable || busy.value) return;
  pending.value = null;
  error.value = "";
  result.value = "";
  busy.value = "applying";
  try {
    status.value = await invoke<UsbStatus>("change_usb_modules", { target, change });
    result.value = change.kind === "uninstall" ? t('已卸载卡载模块。')
      : change.kind === "finish" ? t('已核对相机的正式模块状态。') : t('相机已启动正式模块 {0}。', [change.version]);
  } catch (reason) {
    error.value = String(reason);
  } finally {
    try {
      await loadOverview();
    } catch (reason) {
      if (!error.value) error.value = String(reason);
      status.value = null;
      cards.value = [];
    }
    busy.value = null;
  }
}

onMounted(refresh);
</script>

<template>
  <main class="main-content">
    <header class="card-device">
      <span class="profile-icon"><Usb :size="23" :stroke-width="1.7" /></span>
      <div>
        <h1>{{ t('相机 USB 模块管理') }}</h1>
        <p>{{ status ? `Nikon Z 7II · ${slot}` : t('打开相机的开发者模式并连接 USB。') }}</p>
      </div>
    </header>

    <section v-if="cards.length" class="card-panel" aria-labelledby="usb-card-modules">
      <h2 id="usb-card-modules">{{ t('各卡模块') }}</h2>
      <div class="usb-cards">
        <article v-for="card in cards" :key="card.card" class="usb-card">
          <h3>{{ cardSlot(card.card) }}<span v-if="card.card === status?.card">{{ t('启动卡') }}</span></h3>
          <p class="usb-card-version">{{ cardState(card) }}<template v-if="packageNumber(card.configured)"> · <code>{{ packageNumber(card.configured) }}</code></template></p>
          <p v-if="card.modulePath && card.configured !== 0" class="field-note"><code>{{ card.modulePath }}</code></p>
          <dl v-if="card.access === 'ready'" class="usb-module-files">
            <div v-for="file in [...moduleFiles, ...Object.keys(card.files).filter((name) => !moduleFiles.includes(name))]" :key="file">
              <dt><code>{{ file }}</code></dt>
              <dd>{{ card.files[file] === undefined ? t('缺失') : card.files[file].toLocaleString(language) + ' B' }}</dd>
            </div>
          </dl>
          <p v-if="card.access === 'error' && card.error" class="file-error">{{ nativeMessage(card.error) }}</p>
          <p v-else-if="card.versionError" class="field-note">{{ t('无法读取这一版本对应的模块文件。') }}</p>
        </article>
      </div>
    </section>

    <section class="card-panel" aria-labelledby="usb-module-status">
      <h2 id="usb-module-status">{{ t('正式模块') }}</h2>
      <template v-if="status">
        <p v-if="status.mainReady" class="field-note">
          {{ t('当前运行版本') }} <strong>{{ runningVersion || t('无法识别版本') }}</strong>
          <template v-if="packageNumber(status.activeTrial || status.booted)"> · <code>{{ packageNumber(status.activeTrial || status.booted) }}</code></template>
        </p>
        <p v-if="!status.managementAvailable" class="field-note">{{ t('更新启动卡上的管理入口后即可通过 USB 升级和卸载。') }}</p>
        <p v-if="status.trialBusy" class="field-note">{{ t('开发试用包正在运行或已排队。请先回到正式模块。') }}</p>
        <p v-else-if="restartPending" class="field-note">{{ t('卡上的模块变更已保存，等待相机重启。') }}</p>
        <p v-else-if="status.installed && !(status.mainReady && status.slaveReady)" class="field-note">{{ t('正式模块尚未在双 E6 上就绪。') }}</p>
        <p v-else-if="!status.installed && !status.mainReady" class="field-note">{{ t('未安装') }}</p>
      </template>
      <div class="card-actions">
        <button type="button" class="card-button" :disabled="busy !== null" @click="refresh">{{ t('刷新相机状态') }}</button>
        <template v-if="status?.managementAvailable && !status.trialBusy">
          <button v-if="restartPending || cleanupCanFinish" type="button" class="card-button card-button-accent" :disabled="busy !== null" @click="apply({ kind: 'finish' })">{{ t('完成待处理变更') }}</button>
          <template v-else>
            <button type="button" class="card-button card-button-accent" :disabled="busy !== null || status.cleanupPending" @click="choosePackage('github')">{{ status.installed ? t('从 GitHub 更新模块…') : t('从 GitHub 安装最新模块…') }}</button>
            <button type="button" class="card-button" :disabled="busy !== null || status.cleanupPending" @click="choosePackage('zip')">{{ t('导入本地 ZIP…') }}</button>
            <button type="button" class="card-button" :disabled="busy !== null || status.cleanupPending" @click="choosePackage('folder')">{{ t('导入模块文件夹…') }}</button>
            <button v-if="status.installed" type="button" class="card-button" :disabled="busy !== null" @click="pending = { kind: 'uninstall' }">{{ t('卸载模块…') }}</button>
          </template>
        </template>
      </div>

      <div v-if="pending && status" class="card-confirmation">
        <p v-if="pending.kind === 'uninstall'">{{ t('从 {0} 卸载正式模块。相机重启后仍可通过 USB 安装模块。', [slot]) }}</p>
        <p v-else-if="pending.kind !== 'finish'">{{ t('将正式模块 {0} 写入 {1}，随后重启相机。', [pending.version, slot]) }}</p>
        <div class="card-actions">
          <button type="button" class="card-button card-button-accent" @click="apply(pending)">{{ pending.kind === 'uninstall' ? t('确认卸载') : t('确认写入') }}</button>
          <button type="button" class="card-button" @click="pending = null">{{ t('取消') }}</button>
        </div>
      </div>
      <p v-if="busy === 'applying'" class="field-note" role="status">{{ t('正在处理模块并核对重启结果，请保持相机开机和 USB 连接。') }}</p>
      <p v-else-if="busy === 'reading'" class="field-note" role="status">{{ t('读取中…') }}</p>
      <p v-if="error" class="file-error" role="alert">{{ errorText }}</p>
      <p v-if="result" class="field-note" role="status">{{ result }}</p>
    </section>
    <UsbCardBrowser v-if="status && cards.length" :device="status.device" :cards="cards" :writable="writable" :disabled="busy !== null" />
  </main>
</template>

<style scoped>
.usb-cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr)); gap: 10px; }
.usb-card { border: 1px solid var(--border); border-radius: 8px; padding: 12px; min-width: 0; }
.usb-card h3 { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; margin: 0; font-size: 14px; }
.usb-card h3 span { color: var(--accent); font-size: 12px; }
.usb-card-version { margin: 7px 0; font-weight: 600; }
.usb-module-files { display: grid; gap: 4px; margin: 8px 0 0; }
.usb-module-files div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 5px; }
.usb-module-files dd { margin: 0; color: var(--muted); }
</style>
