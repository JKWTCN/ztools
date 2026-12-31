<script setup lang="ts">
import { language, nativeMessage, t } from "./i18n";
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { version as appVersion } from "../src-tauri/tauri.conf.json";
import {
  ArrowDownToLine,
  AudioLines,
  BookOpen,
  Camera,
  Clapperboard,
  Cpu,
  ExternalLink,
  Film,
  FolderOpen,
  HardDrive,
  LayoutGrid,
  Layers,
  Menu,
  Monitor,
  Moon,
  Palette,
  RefreshCw,
  ScanLine,
  Settings,
  Sun,
  Usb,
  Wrench,
} from "@lucide/vue";
import FilePicker from "./FilePicker.vue";
import CardWorkspace, { type ModuleCard } from "./CardWorkspace.vue";
import CardTarget from "./CardTarget.vue";
import { confirmCardWrite } from "./cardOutput";
import { oneFile } from "./fileDrop";
import NefTool from "./NefTool.vue";
import PhotoLutTool from "./PhotoLutTool.vue";
import PixelShiftTool from "./PixelShiftTool.vue";
import ShutterOptions from "./ShutterOptions.vue";
import ToolGrid from "./ToolGrid.vue";
import NlcTool from "./NlcTool.vue";
import ZrvTool from "./ZrvTool.vue";
import UsbModuleWorkspace from "./UsbModuleWorkspace.vue";
import { shutterAudioAccept, shutterAudioPattern, useShutterAudio } from "./shutterWav";

const guideUrl = "https://github.com/JKWTCN/z7ii-extensions";

const tools = [
  {
    id: "firmware",
    title: "宿主固件生成",
    description: "基于原厂 C 1.70 升级包生成扩展宿主。",
    icon: Cpu,
    format: "BIN",
    guide: "/blob/main/docs/quick-start.md",
  },
  {
    id: "shutter",
    title: "电子快门声音",
    description: "试听并准备静音拍摄用的快门音。",
    icon: AudioLines,
    format: "WAV",
    guide: "/blob/main/docs/shutter-sound.md",
  },
  {
    id: "zrv",
    title: "ZRV 解析",
    description: "查看 RAW 视频信息，导出 CinemaDNG 和帧报告。",
    icon: Film,
    format: "ZRV",
    guide: "/blob/main/tools/zrv_cinemadng/README.md",
  },
  {
    id: "nlc",
    title: "N-Log 内录",
    description: "查看 NLC 片段并导出带原始音轨的无损 MKV。",
    icon: Clapperboard,
    format: "NLC",
    guide: "",
  },
  {
    id: "lut",
    title: "照片 3D LUT 转换",
    description: "将 SDR .cube 转为 .LUT 和 .Y3D 文件对。",
    icon: Palette,
    format: "CUBE",
    guide: "",
  },
  {
    id: "parsek",
    title: "Parsek NEFX 合成",
    description: "计算 NEF 原片配准，合成尼康像素偏移 NEFX。",
    icon: Layers,
    format: "NEFX",
    guide: "",
  },
  {
    id: "nefxRepair",
    title: "NEFX 兼容修复",
    description: "检查 MakerNote，并为需要修复的 NEFX 另存副本。",
    icon: Wrench,
    format: "NEFX",
    guide: "",
  },
  {
    id: "pixelshift",
    title: "高级像素偏移",
    description: "合成 DNG，运行算法评估、基准与镜头校准。",
    icon: ScanLine,
    format: "DNG",
    guide: "",
  },
] as const;

type ToolId = (typeof tools)[number]["id"];
type Page = "overview" | "settings" | "card" | "usbModules" | ToolId;
type Appearance = "system" | "light" | "dark";

interface HostResult {
  firmware: string;
  report: string;
  sha256: string;
}

interface HostCardResult {
  path: string;
  backupPath: string | null;
}

interface AppUpdateCheck {
  version: string;
  comparison: "older" | "same" | "newer";
}

const desktop = isTauri();
const usbModulesAvailable = desktop && navigator.userAgent.includes("Windows");
const page = ref<Page>("overview");
const currentTool = computed(() => tools.find((tool) => tool.id === page.value));
const dedicatedTool = computed(() => page.value === "zrv" || page.value === "nlc" || page.value === "lut" ||
  page.value === "parsek" || page.value === "nefxRepair" || page.value === "pixelshift" || page.value === "usbModules");
const sidebarPreference = localStorage.getItem("ztools.sidebar-collapsed");
const sidebarCollapsed = ref(sidebarPreference === null ? !isTauri() && matchMedia("(max-width: 490px)").matches : sidebarPreference === "true");
const sidebarAction = computed(() => sidebarCollapsed.value ? t('展开侧栏') : t('折叠侧栏'));
const savedAppearance = localStorage.getItem("ztools.appearance");
const appearance = ref<Appearance>(savedAppearance === "light" || savedAppearance === "dark" ? savedAppearance : "system");
const systemTheme = matchMedia("(prefers-color-scheme: dark)");
const titleBarError = ref(false);
const appUpdate = ref<AppUpdateCheck | null>(null);
const checkingApp = ref(false);
const updateError = ref("");
const releaseOpenFailed = ref(false);
const updateMessage = computed(() => {
  if (checkingApp.value) return t('正在检查 GitHub…');
  if (releaseOpenFailed.value) return t('无法打开 GitHub 发布页。');
  if (updateError.value) return nativeMessage(updateError.value);
  const result = appUpdate.value;
  if (!result) return t('从 GitHub 检查 ztools 的最新正式版。');
  switch (result.comparison) {
    case "older": return t('发现新版本 ztools {0}。', [result.version]);
    case "same": return t('ztools 已是最新正式版。');
    case "newer": return t('当前版本高于最新正式版 {0}。', [result.version]);
  }
});
const firmwareFile = ref("");
const firmwareFolder = ref("");
const hostBusy = ref(false);
const hostWriting = ref(false);
const hostStatus = ref("");
const hostError = ref("");
const hostResult = ref<HostResult | null>(null);
const hostCardResult = ref("");
const shutterFile = ref<File | null>(null);
const slot = ref(1);
const { channels, gain, output: shutterOutput, preview: soundPreview, error: shutterDecodeError } = useShutterAudio(shutterFile);
const savingShutter = ref(false);
const shutterWriting = ref(false);
const shutterResult = ref("");
const shutterError = ref("");
const cards = ref<ModuleCard[]>([]);
const cardId = ref("");
const currentCard = computed(() => cards.value.find((card) => card.id === cardId.value));
const cardToolId = ref("");
const toolCard = computed(() => cards.value.find((card) => card.id === cardToolId.value));
const writeCardId = ref("");
const writeCard = computed(() => cards.value.find((card) => card.id === writeCardId.value));
const cardToolsTab = ref(false);
let scanTimer: number | undefined;
let scanning = false;

async function checkAppUpdate() {
  if (checkingApp.value) return;
  checkingApp.value = true;
  releaseOpenFailed.value = false;
  appUpdate.value = null;
  updateError.value = "";
  try {
    appUpdate.value = await invoke<AppUpdateCheck>("check_app_update");
  } catch (error) {
    updateError.value = String(error);
  } finally {
    checkingApp.value = false;
  }
}

async function openAppRelease() {
  const path = appUpdate.value ? `tag/${appUpdate.value.version}` : "latest";
  try {
    await openUrl(`https://github.com/JKWTCN/ztools/releases/${path}`);
    releaseOpenFailed.value = false;
  } catch {
    releaseOpenFailed.value = true;
  }
}

function selectCard(id: string, toolsTab = false) {
  cardId.value = id;
  cardToolId.value = "";
  cardToolsTab.value = toolsTab;
  page.value = "card";
}

function openTool(tool: ToolId, card?: ModuleCard) {
  cardToolId.value = card?.id ?? "";
  if (card) writeCardId.value = card.id;
  page.value = tool;
}

async function refreshCards() {
  if (scanning) return;
  scanning = true;
  try {
    const previous = new Set(cards.value.map((card) => card.id));
    cards.value = await invoke<ModuleCard[]>("list_cards");
    if (!writeCard.value) writeCardId.value = "";
    if (page.value === "overview") {
      const inserted = cards.value.find((card) => card.files.length && !previous.has(card.id));
      if (inserted) selectCard(inserted.id);
    } else if (page.value === "card" && !currentCard.value) {
      if (cards.value[0]) selectCard(cards.value[0].id);
      else cardId.value = "";
    }
  } finally {
    scanning = false;
  }
}

onMounted(() => {
  systemTheme.addEventListener("change", applyAppearance);
  applyAppearance();
  if (!isTauri()) return;
  const scan = () => { void refreshCards().catch(console.error); };
  scan();
  scanTimer = window.setInterval(scan, 2500);
});

onUnmounted(() => {
  systemTheme.removeEventListener("change", applyAppearance);
  window.clearInterval(scanTimer);
});

watch(sidebarCollapsed, (collapsed) => {
  localStorage.setItem("ztools.sidebar-collapsed", String(collapsed));
});

function applyAppearance() {
  const root = document.documentElement;
  root.dataset.appearance = appearance.value === "system"
    ? (systemTheme.matches ? "dark" : "light")
    : appearance.value;
  if (desktop) {
    const color = getComputedStyle(root).getPropertyValue("--sidebar-background").trim();
    void invoke("set_caption_color", { color }).catch(console.error);
  }
}

watch(appearance, async (preference, _, onCleanup) => {
  applyAppearance();
  localStorage.setItem("ztools.appearance", preference);
  if (desktop) {
    titleBarError.value = false;
    let cancelled = false;
    onCleanup(() => { cancelled = true; });
    try {
      await getCurrentWindow().setTheme(preference === "system" ? null : preference);
    } catch {
      if (!cancelled) titleBarError.value = true;
    }
  }
}, { immediate: true });

watch([shutterFile, channels, gain], () => {
  shutterResult.value = "";
  shutterError.value = "";
});

async function saveShutter(toCard = false) {
  const wave = shutterOutput.value?.wave;
  const card = toCard ? writeCard.value : undefined;
  if (!wave || savingShutter.value || (toCard && !card)) return;
  const selectedSlot = slot.value;
  const name = `SHUTTER${selectedSlot}.WAV`;
  savingShutter.value = true;
  shutterResult.value = "";
  shutterError.value = "";
  try {
    if (card && !await confirmCardWrite(card, name)) return;
    if (card) {
      shutterWriting.value = true;
      const backup = await invoke<string | null>("write_shutter_to_card", {
        cardId: card.id, slot: selectedSlot, data: Array.from(new Uint8Array(wave)),
      });
      shutterResult.value = t('已写入 {0}{1}{2}', [card.root, name, backup ? t('。原文件备份于 {0}', [backup]) : ""]);
    } else if (desktop) {
      const path = await save({ defaultPath: name, filters: [{ name: "PCM WAV", extensions: ["wav"] }] });
      if (!path) return;
      await invoke("save_shutter_wav", { path, data: Array.from(new Uint8Array(wave)) });
      shutterResult.value = t('已保存到 {0}', [path]);
    } else {
      const url = URL.createObjectURL(new Blob([wave], { type: "audio/wav" }));
      const link = document.createElement("a");
      link.href = url;
      link.download = name;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      shutterResult.value = t('已生成 {0}', [name]);
    }
  } catch (error) {
    shutterError.value = error instanceof Error ? error.message : String(error);
  } finally {
    shutterWriting.value = false;
    savingShutter.value = false;
  }
}

async function chooseFirmwarePath(which: "source" | "folder", dropped?: string[]) {
  if (hostBusy.value) return;
  hostBusy.value = true;
  hostError.value = "";
  try {
    const path = dropped ? oneFile(dropped, /\.bin$/i) : which === "source"
      ? await open({ title: t('选择原厂 Nikon Z 7 II C 1.70 固件'), defaultPath: toolCard.value?.root, filters: [{ name: t('固件 BIN'), extensions: ["bin"] }] })
      : await open({ title: t('选择宿主固件输出文件夹'), directory: true });
    if (!path) return;
    if (which === "source") firmwareFile.value = path;
    else firmwareFolder.value = path;
    hostResult.value = null;
    hostCardResult.value = "";
  } catch (error) {
    hostError.value = String(error);
  } finally {
    hostBusy.value = false;
  }
}

async function buildHost() {
  if (!firmwareFile.value || hostBusy.value) return;
  hostBusy.value = true;
  hostStatus.value = t('正在准备生成宿主固件…');
  hostError.value = "";
  hostResult.value = null;
  hostCardResult.value = "";
  try {
    const progress = new Channel<string>();
    progress.onmessage = (stage) => { hostStatus.value = stage; };
    hostResult.value = await invoke<HostResult>("build_host_firmware", {
      source: firmwareFile.value,
      folder: firmwareFolder.value || null,
      progress,
    });
  } catch (error) {
    hostError.value = String(error);
  } finally {
    hostStatus.value = "";
    hostBusy.value = false;
  }
}

async function writeHost(mode: "build" | "copy", dropped?: string[]) {
  const card = writeCard.value;
  if (!card || hostBusy.value || (mode === "build" && !firmwareFile.value)) return;
  let source = mode === "build" ? firmwareFile.value : hostResult.value?.firmware;
  hostBusy.value = true;
  hostError.value = "";
  hostCardResult.value = "";
  try {
    if (dropped) source = oneFile(dropped, /\.bin$/i);
    if (!source) {
      source = (await open({
        title: t('选择已生成的 1.70-r5.1 宿主固件'),
        filters: [{ name: t('宿主固件 BIN'), extensions: ["bin"] }],
      })) ?? undefined;
      if (!source) return;
    }
    if (!await confirmCardWrite(card, t('宿主固件 Z7_2_0170.bin'))) return;
    hostWriting.value = true;
    hostStatus.value = mode === "build" ? t('正在准备生成宿主固件…') : t('正在准备写卡…');
    const progress = new Channel<string>();
    progress.onmessage = (stage) => { hostStatus.value = stage; };
    const result = await invoke<HostCardResult>("write_host_to_card", {
      source, cardId: card.id, build: mode === "build", progress,
    });
    hostCardResult.value = t('已写入并校验 {0}{1}', [result.path, result.backupPath ? t('。原文件备份于 {0}', [result.backupPath]) : ""]);
    void refreshCards().catch(console.error);
  } catch (error) {
    hostError.value = String(error);
  } finally {
    hostWriting.value = false;
    hostStatus.value = "";
    hostBusy.value = false;
  }
}

function openDocumentation(event: MouseEvent, path = "") {
  if (isTauri()) {
    event.preventDefault();
    void openUrl(guideUrl + path);
  }
}
</script>

<template>
  <div class="app-shell" :class="{ 'sidebar-collapsed': sidebarCollapsed }">
    <aside class="sidebar" :aria-label="t('侧栏')">
      <button
        type="button"
        class="sidebar-toggle"
        :aria-label="sidebarAction"
        :aria-expanded="!sidebarCollapsed"
        :title="sidebarAction"
        aria-controls="sidebar-navigation"
        @click="sidebarCollapsed = !sidebarCollapsed"
      >
        <Menu :size="19" :stroke-width="1.8" />
      </button>

      <nav id="sidebar-navigation" class="navigation" :aria-label="t('工作台导航')">
        <div class="nav-group">
          <p v-if="cards.length" class="nav-label">{{ t('存储卡') }}</p>
          <button
            v-else
            type="button"
            class="nav-item"
            :aria-label="t('存储卡管理')"
            :title="sidebarCollapsed ? t('存储卡管理') : undefined"
            :aria-current="page === 'card' ? 'page' : undefined"
            @click="selectCard('')"
          >
            <HardDrive :size="17" :stroke-width="1.8" />
            <span>{{ t('存储卡管理') }}</span>
          </button>
          <button
            v-for="card in cards"
            :key="card.id"
            type="button"
            class="nav-item card-nav-item"
            :aria-current="page === 'card' && cardId === card.id ? 'page' : undefined"
            :aria-label="`${card.label || t('模块存储卡')} ${card.root}`"
            :title="`${card.label || t('模块存储卡')} ${card.root}`"
            @click="selectCard(card.id)"
          >
            <HardDrive :size="17" :stroke-width="1.8" />
            <span>{{ card.label || t('存储卡') }} <small v-if="card.root[1] === ':'">{{ card.root.slice(0, 2) }}</small></span>
          </button>
        </div>
        <div class="nav-group">
          <p class="nav-label">{{ t('工作区') }}</p>
          <button type="button" class="nav-item" :aria-label="t('总览')" :title="sidebarCollapsed ? t('总览') : undefined" :aria-current="page === 'overview' ? 'page' : undefined" @click="page = 'overview'">
            <LayoutGrid :size="17" :stroke-width="1.8" />
            <span>{{ t('总览') }}</span>
          </button>
          <button v-if="usbModulesAvailable" type="button" class="nav-item" :aria-current="page === 'usbModules' ? 'page' : undefined" :aria-label="t('相机 USB 模块管理')" :title="sidebarCollapsed ? t('相机 USB 模块管理') : undefined" @click="page = 'usbModules'">
            <Usb :size="17" :stroke-width="1.8" />
            <span>{{ t('相机 USB 模块管理') }}</span>
          </button>
        </div>
        <div class="nav-group">
          <p class="nav-label">{{ t('工具') }}</p>
          <button
            v-for="tool in tools"
            :key="tool.id"
            type="button"
            class="nav-item"
            :aria-label="t(tool.title)"
            :title="sidebarCollapsed ? t(tool.title) : undefined"
            :aria-current="page === tool.id ? 'page' : undefined"
            @click="openTool(tool.id)"
          >
            <component :is="tool.icon" :size="18" :stroke-width="1.8" />
            <span>{{ t(tool.title) }}</span>
          </button>
        </div>
      </nav>

      <div class="sidebar-foot">
        <a class="nav-item" :aria-label="t('项目文档')" :title="sidebarCollapsed ? t('项目文档') : undefined" :href="guideUrl" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event)">
          <BookOpen :size="17" :stroke-width="1.8" />
          <span>{{ t('项目文档') }}</span>
          <ExternalLink class="nav-external" :size="13" />
        </a>
        <button type="button" class="nav-item" :aria-label="t('设置')" :title="sidebarCollapsed ? t('设置') : undefined" :aria-current="page === 'settings' ? 'page' : undefined" @click="page = 'settings'">
          <Settings :size="17" :stroke-width="1.8" />
          <span>{{ t('设置') }}</span>
        </button>
        <div class="app-version">ztools <span>v{{ appVersion }}</span></div>
      </div>
    </aside>

    <div class="workspace">
      <div v-if="toolCard && currentTool" class="tool-card-context">
        <button type="button" class="card-button" @click="selectCard(toolCard.id, true)">{{ t('返回存储卡工具') }}</button>
        <span>{{ toolCard.label || t('模块存储卡') }} · {{ toolCard.root }}</span>
      </div>
      <KeepAlive>
        <UsbModuleWorkspace v-if="page === 'usbModules'" />
        <ZrvTool v-else-if="page === 'zrv'" :source-folder="toolCard?.root" />
        <NlcTool v-else-if="page === 'nlc'" :source-folder="toolCard?.root" />
        <PhotoLutTool v-else-if="page === 'lut'" v-model:card-id="writeCardId" :cards="cards" :source-folder="toolCard?.root" />
        <NefTool v-else-if="page === 'parsek' || page === 'nefxRepair'" :key="page" :mode="page" :source-folder="toolCard?.root" />
        <PixelShiftTool v-else-if="page === 'pixelshift'" :source-folder="toolCard?.root" />
      </KeepAlive>
      <main v-if="!dedicatedTool" class="main-content" :key="page">
        <template v-if="page === 'overview'">
          <section class="hero" aria-labelledby="hero-title">
            <div class="hero-content">
              <p class="hero-kicker">Z7II EXTENSIONS</p>
              <h1 id="hero-title">{{ t('Z 7II 工具台') }}</h1>
              <p class="hero-description">{{ t('准备扩展固件、快门音效与 RAW 视频素材。') }}</p>
              <span class="hero-compatibility"><Camera :size="15" /> Nikon Z 7II <span aria-hidden="true">·</span> C 1.70</span>
            </div>
          </section>

          <section class="tool-section" aria-labelledby="tools-title">
            <h2 id="tools-title">{{ t('工具') }}</h2>
            <ToolGrid :tools="tools" @select="openTool" />
          </section>

          <a class="documentation" :href="guideUrl + '/blob/main/docs/quick-start.md'" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event, '/blob/main/docs/quick-start.md')">
            <span class="documentation-icon"><BookOpen :size="20" :stroke-width="1.7" /></span>
            <span class="documentation-text"><strong>{{ t('快速开始') }}</strong><small>{{ t('查看相机兼容性、宿主固件安装与存储卡配置。') }}</small></span>
            <ExternalLink :size="16" :stroke-width="1.8" />
          </a>
        </template>

        <CardWorkspace v-else-if="page === 'card' && currentCard" :key="currentCard.id" :card="currentCard" :show-tools="cardToolsTab" @refresh="refreshCards" @host="openTool('firmware', currentCard)">
          <template #tools>
            <ToolGrid :tools="tools" @select="openTool($event, currentCard)" />
          </template>
        </CardWorkspace>

        <section v-else-if="page === 'card'" class="card-device">
          <span class="profile-icon"><HardDrive :size="23" :stroke-width="1.7" /></span>
          <div>
            <h1>{{ t('存储卡管理') }}</h1>
            <p>{{ t('插入 FAT32 或 exFAT 存储卡后，可写入宿主固件、模块和外部文件。') }}</p>
          </div>
        </section>

        <template v-else-if="page === 'settings'">
          <h1 class="settings-title">{{ t('设置') }}</h1>
          <section class="tool-form form-section" :aria-label="t('外观设置')">
            <fieldset class="appearance-options">
              <legend>{{ t('外观') }}</legend>
              <label>
                <input v-model="appearance" type="radio" name="appearance" value="system" />
                <Monitor :size="18" :stroke-width="1.8" />
                {{ t('跟随系统') }}
              </label>
              <label>
                <input v-model="appearance" type="radio" name="appearance" value="light" />
                <Sun :size="18" :stroke-width="1.8" />
                {{ t('浅色') }}
              </label>
              <label>
                <input v-model="appearance" type="radio" name="appearance" value="dark" />
                <Moon :size="18" :stroke-width="1.8" />
                {{ t('深色') }}
              </label>
            </fieldset>
            <p v-if="titleBarError" class="file-error" role="status">{{ t('窗口标题栏主题切换失败。') }}</p>
          </section>
          <section class="tool-form form-section" :aria-label="t('语言设置')">
            <fieldset class="appearance-options">
              <legend>{{ t('语言') }}</legend>
              <label>
                <input v-model="language" type="radio" name="language" value="zh-CN" />
                <span lang="zh-CN">简体中文</span>
              </label>
              <label>
                <input v-model="language" type="radio" name="language" value="en" />
                <span lang="en">English</span>
              </label>
            </fieldset>
          </section>
          <section class="tool-form form-section app-update" aria-labelledby="app-update-title">
            <h2 id="app-update-title">{{ t('应用更新') }}</h2>
            <div class="tool-actions">
              <span class="app-current-version">ztools v{{ appVersion }}</span>
              <button type="button" class="card-button" :disabled="!desktop || checkingApp" @click="checkAppUpdate">
                <RefreshCw :size="15" /> {{ checkingApp ? t('检查中…') : t('检查更新') }}
              </button>
              <button v-if="appUpdate || updateError" type="button" class="card-link" @click="openAppRelease">
                {{ appUpdate?.comparison === 'older' ? t('查看并下载新版') : t('发布说明') }} <ExternalLink :size="13" />
              </button>
            </div>
            <p role="status" :class="updateError || releaseOpenFailed ? 'file-error' : 'field-note'">{{ updateMessage }}</p>
          </section>
        </template>

        <template v-else-if="currentTool">
          <div class="tool-heading" :class="currentTool.id">
            <span class="tool-icon"><component :is="currentTool.icon" :size="25" :stroke-width="1.7" /></span>
            <div><h1>{{ t(currentTool.title) }}</h1><p>{{ t(currentTool.description) }}</p></div>
          </div>

          <div class="tool-form">
            <section class="form-section" aria-labelledby="input-title">
              <h2 id="input-title">{{ t('源文件') }}</h2>
              <button v-if="page === 'firmware'" v-file-drop="hostBusy ? undefined : (paths: string[]) => chooseFirmwarePath('source', paths)" type="button" class="file-drop" :disabled="!desktop || hostBusy" @click="chooseFirmwarePath('source')">
                <FolderOpen :size="21" :stroke-width="1.8" />
                <span class="file-caption"><strong>{{ t('选择或拖入原厂固件') }}</strong><small>{{ firmwareFile || 'Nikon Z 7 II C 1.70 · Z7_2_0170.bin' }}</small></span>
                <span class="browse-button">{{ t('浏览…') }}</span>
              </button>
              <FilePicker v-else v-model="shutterFile" :accept="shutterAudioAccept" :pattern="shutterAudioPattern" :hint="t('选择或拖入 WAV、MP3、FLAC 等音频文件')" :disabled="savingShutter" />
            </section>

            <section v-if="desktop" class="form-section" aria-labelledby="tool-card-target">
              <h2 id="tool-card-target">{{ t('写入存储卡') }}</h2>
              <div class="form-fields">
                <CardTarget v-model="writeCardId" :cards="cards" :disabled="hostBusy || savingShutter" />
              </div>
              <p v-if="page === 'firmware' && writeCard" class="field-note">{{ t('卡根目录 · Z7_2_0170.bin') }}</p>
            </section>

            <section class="form-section output-section" aria-labelledby="output-title">
              <h2 id="output-title">{{ t('输出设置') }}</h2>
              <template v-if="page === 'firmware'">
                <button type="button" class="file-drop" :disabled="!desktop || hostBusy" @click="chooseFirmwarePath('folder')">
                  <FolderOpen :size="21" :stroke-width="1.8" />
                  <span class="file-caption"><strong>{{ t('选择输出文件夹') }}</strong><small>{{ firmwareFolder || t('默认在原厂固件所在目录新建子文件夹') }}</small></span>
                  <span class="browse-button">{{ t('浏览…') }}</span>
                </button>
                <p class="field-note">{{ t('宿主版本 1.70-r5.1') }}</p>
              </template>
              <template v-else>
                <div class="form-fields">
                  <label>{{ t('卡上文件名') }}
                    <select v-model="slot" :disabled="savingShutter">
                      <option v-for="number in 5" :key="number" :value="number">SHUTTER{{ number }}.WAV</option>
                    </select>
                  </label>
                  <ShutterOptions v-model:channels="channels" v-model:gain="gain" :disabled="savingShutter" />
                </div>
                <p class="field-note">{{ t('取源音频前 1 秒，输出 48 kHz、16 位 PCM WAV。') }}</p>
                <audio v-if="soundPreview" :src="soundPreview" controls preload="metadata" :aria-label="t('试听转换后的快门声')" />
                <p v-if="shutterOutput?.clipped" class="tool-error" role="status">{{ t('当前增益会造成削波，可调低增益。') }}</p>
              </template>
            </section>

            <section v-if="page === 'firmware' && hostResult" class="form-section" aria-labelledby="host-result">
              <h2 id="host-result">{{ t('生成结果') }}</h2>
              <dl class="output-details">
                <div><dt>{{ t('宿主固件') }}</dt><dd>{{ hostResult.firmware }}</dd></div>
                <div><dt>{{ t('校验报告') }}</dt><dd>{{ hostResult.report }}</dd></div>
                <div><dt>SHA-256</dt><dd>{{ hostResult.sha256 }}</dd></div>
              </dl>
            </section>
            <div v-if="page === 'firmware'" class="form-footer">
              <div class="tool-feedback">
                <p v-if="!desktop">{{ t('请在 ztools 桌面应用中生成宿主固件。') }}</p>
                <p v-else-if="hostError" class="tool-error" role="alert">{{ nativeMessage(hostError) }}</p>
                <p v-else-if="hostStatus || hostCardResult || hostResult" role="status">{{ nativeMessage(hostStatus) || hostCardResult || t('宿主固件已生成。') }}</p>
                <progress v-if="hostWriting" class="card-write-progress" :aria-label="t('写卡进度')" />
              </div>
              <div class="tool-actions">
                <button type="button" class="card-button" :disabled="!desktop || !firmwareFile || hostBusy" @click="buildHost">{{ t('生成到文件夹') }}</button>
                <button v-if="writeCard" v-file-drop="hostBusy ? undefined : (paths: string[]) => writeHost('copy', paths)" type="button" class="card-button" :disabled="hostBusy" @click="writeHost('copy')">
                  {{ hostResult ? t('复制生成的固件到卡') : t('导入已生成的固件…') }}
                </button>
                <button v-if="desktop" type="button" class="primary-button" :disabled="!firmwareFile || !writeCard || hostBusy" @click="writeHost('build')">
                  <ArrowDownToLine :size="17" /> {{ t('生成并写卡') }}
                </button>
                <button v-if="writeCard && (hostResult || hostCardResult)" type="button" class="card-button" :disabled="hostBusy" @click="selectCard(writeCard.id)">
                  {{ t('到 {0} 安装或导入卡载插件和模块…', [writeCard.root]) }}
                </button>
              </div>
            </div>
            <div v-else class="form-footer">
              <div class="tool-feedback">
                <p v-if="shutterError || shutterDecodeError" class="tool-error" role="alert">{{ nativeMessage(shutterError || shutterDecodeError) }}</p>
                <p v-else-if="shutterFile && !shutterOutput" role="status">{{ t('正在转换音频…') }}</p>
                <p v-else-if="shutterWriting" role="status">{{ t('正在写入存储卡…') }}</p>
                <p v-else-if="shutterResult" role="status">{{ shutterResult }}</p>
                <progress v-if="shutterWriting" class="card-write-progress" :aria-label="t('写卡进度')" />
              </div>
              <div class="tool-actions">
                <button type="button" class="card-button" :disabled="!shutterOutput || savingShutter" @click="saveShutter()">{{ t('保存 WAV…') }}</button>
                <button v-if="desktop" type="button" class="primary-button" :disabled="!writeCard || !shutterOutput || savingShutter" @click="saveShutter(true)">
                  <ArrowDownToLine :size="17" /> {{ savingShutter ? t('处理中…') : t('转换并写卡') }}
                </button>
              </div>
            </div>
          </div>

          <a class="tool-help" :href="guideUrl + currentTool.guide" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event, currentTool.guide)">
            {{ t('查看工具文档') }} <ExternalLink :size="14" />
          </a>
        </template>
      </main>
    </div>
  </div>
</template>
