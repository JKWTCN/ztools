<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Usb } from "@lucide/vue";
import { nativeMessage, t } from "./i18n";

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
}

type Change =
  | { kind: "github"; version: string }
  | { kind: "local"; source: string; fingerprint: string; version: string }
  | { kind: "uninstall" }
  | { kind: "finish" };

const status = ref<UsbStatus | null>(null);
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
const slot = computed(() => status.value?.card === "A" ? "A · CFexpress / XQD" : "B · SD");
const packageNumber = computed(() => {
  const id = status.value?.configured;
  return id && id !== 0xFFFFFFFF ? id.toString(16).toUpperCase().padStart(8, "0") : "";
});

async function refresh() {
  if (busy.value) return;
  error.value = "";
  pending.value = null;
  busy.value = "reading";
  try {
    status.value = await invoke<UsbStatus>("usb_module_status");
  } catch (reason) {
    status.value = null;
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
  if (!target || busy.value) return;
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
    try {
      status.value = await invoke<UsbStatus>("usb_module_status");
    } catch {
      status.value = null;
    }
  } finally {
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

    <section class="card-panel" aria-labelledby="usb-module-status">
      <h2 id="usb-module-status">{{ t('正式模块') }}</h2>
      <template v-if="status">
        <p v-if="status.trialBusy" class="field-note">{{ t('开发试用包正在运行或已排队。请先回到正式模块。') }}</p>
        <p v-else-if="restartPending" class="field-note">{{ t('卡上的模块变更已保存，等待相机重启。') }}</p>
        <p v-else-if="status.installed && !(status.mainReady && status.slaveReady)" class="field-note">{{ t('正式模块尚未在双 E6 上就绪。') }}</p>
        <p v-else class="field-note">{{ status.installed ? t('已安装') : t('未安装') }}<template v-if="packageNumber"> · <code>{{ packageNumber }}</code></template></p>
      </template>
      <div class="card-actions">
        <button type="button" class="card-button" :disabled="busy !== null" @click="refresh">{{ t('刷新相机状态') }}</button>
        <template v-if="status && !status.trialBusy">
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
  </main>
</template>
