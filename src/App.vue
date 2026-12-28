<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowDownToLine,
  ArrowRight,
  AudioLines,
  BookOpen,
  Camera,
  CircleHelp,
  Cpu,
  ExternalLink,
  Film,
  HardDrive,
  LayoutGrid,
  Menu,
  Moon,
  Settings,
  Sun,
} from "@lucide/vue";
import FilePicker from "./FilePicker.vue";
import CardWorkspace, { type ModuleCard } from "./CardWorkspace.vue";
import ZrvTool from "./ZrvTool.vue";
import { convertShutterWav } from "./shutterWav";
import brandIcon from "../src-tauri/icons/128x128.png";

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
    description: "查看 RAW 视频信息并导出 CinemaDNG。",
    icon: Film,
    format: "ZRV",
    guide: "/blob/main/tools/zrv_cinemadng/README.md",
  },
] as const;

type ToolId = (typeof tools)[number]["id"];
type Page = "overview" | "settings" | "card" | ToolId;
type Appearance = "light" | "dark";

const page = ref<Page>("overview");
const currentTool = computed(() => tools.find((tool) => tool.id === page.value));
const sidebarPreference = localStorage.getItem("ztools.sidebar-collapsed");
const sidebarCollapsed = ref(sidebarPreference === null ? !isTauri() && matchMedia("(max-width: 490px)").matches : sidebarPreference === "true");
const sidebarAction = computed(() => sidebarCollapsed.value ? "展开侧栏" : "折叠侧栏");
const appearance = ref<Appearance>(localStorage.getItem("ztools.appearance") === "dark" ? "dark" : "light");
const titleBarError = ref(false);
const firmwareFile = ref<File | null>(null);
const shutterFile = ref<File | null>(null);
const slot = ref(1);
const channels = ref<"mono" | "stereo">("mono");
const soundPreview = ref("");
const savingShutter = ref(false);
const shutterResult = ref("");
const shutterError = ref("");
const cards = ref<ModuleCard[]>([]);
const cardId = ref("");
const currentCard = computed(() => cards.value.find((card) => card.id === cardId.value));
let scanTimer: number | undefined;
let scanning = false;

function selectCard(id: string) {
  cardId.value = id;
  page.value = "card";
}

async function refreshCards() {
  if (scanning) return;
  scanning = true;
  try {
    const previous = new Set(cards.value.map((card) => card.id));
    cards.value = await invoke<ModuleCard[]>("list_module_cards");
    if (page.value === "overview") {
      const inserted = cards.value.find((card) => !previous.has(card.id));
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
  if (!isTauri()) return;
  const scan = () => { void refreshCards().catch(console.error); };
  scan();
  scanTimer = window.setInterval(scan, 2500);
});

onUnmounted(() => window.clearInterval(scanTimer));

watch(sidebarCollapsed, (collapsed) => {
  localStorage.setItem("ztools.sidebar-collapsed", String(collapsed));
});

watch(appearance, async (theme) => {
  document.documentElement.dataset.appearance = theme;
  localStorage.setItem("ztools.appearance", theme);
  if (isTauri()) {
    titleBarError.value = false;
    try {
      await getCurrentWindow().setTheme(theme);
    } catch {
      titleBarError.value = true;
    }
  }
}, { immediate: true });

watch(shutterFile, (file, _, onCleanup) => {
  const url = file ? URL.createObjectURL(file) : "";
  soundPreview.value = url;
  shutterResult.value = "";
  shutterError.value = "";
  if (url) onCleanup(() => URL.revokeObjectURL(url));
});

async function saveShutter() {
  const file = shutterFile.value;
  if (!file || savingShutter.value) return;
  const name = `SHUTTER${slot.value}.WAV`;
  const channelCount = channels.value === "mono" ? 1 : 2;
  savingShutter.value = true;
  shutterResult.value = "";
  shutterError.value = "";
  try {
    const wave = await convertShutterWav(file, channelCount);
    if (isTauri()) {
      const path = await save({ defaultPath: name, filters: [{ name: "PCM WAV", extensions: ["wav"] }] });
      if (!path) return;
      await invoke("save_shutter_wav", { path, data: Array.from(new Uint8Array(wave)) });
      shutterResult.value = `已保存到 ${path}`;
    } else {
      const url = URL.createObjectURL(new Blob([wave], { type: "audio/wav" }));
      const link = document.createElement("a");
      link.href = url;
      link.download = name;
      link.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      shutterResult.value = `已生成 ${name}`;
    }
  } catch (error) {
    shutterError.value = error instanceof Error ? error.message : String(error);
  } finally {
    savingShutter.value = false;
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
    <aside class="sidebar" aria-label="侧栏">
      <div class="sidebar-header">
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
        <div class="brand">
          <img class="brand-icon" :src="brandIcon" alt="" />
          <span>ztools</span>
        </div>
      </div>

      <div class="camera-profile">
        <span class="profile-icon"><Camera :size="20" :stroke-width="1.7" /></span>
        <div><strong>Nikon Z 7II</strong><small>Z7II Extensions</small></div>
      </div>

      <nav id="sidebar-navigation" class="navigation" aria-label="工作台导航">
        <div class="nav-group">
          <p v-if="cards.length" class="nav-label">存储卡</p>
          <button
            v-else
            type="button"
            class="nav-item"
            aria-label="存储卡管理"
            :title="sidebarCollapsed ? '存储卡管理' : undefined"
            :aria-current="page === 'card' ? 'page' : undefined"
            @click="selectCard('')"
          >
            <HardDrive :size="17" :stroke-width="1.8" />
            <span>存储卡管理</span>
          </button>
          <button
            v-for="card in cards"
            :key="card.id"
            type="button"
            class="nav-item card-nav-item"
            :aria-current="page === 'card' && cardId === card.id ? 'page' : undefined"
            :aria-label="`${card.label || '模块存储卡'} ${card.root}`"
            :title="`${card.label || '模块存储卡'} ${card.root}`"
            @click="selectCard(card.id)"
          >
            <HardDrive :size="17" :stroke-width="1.8" />
            <span>{{ card.label || '模块存储卡' }} <small>{{ card.root.slice(0, 2) }}</small></span>
          </button>
        </div>
        <div class="nav-group">
          <p class="nav-label">工作区</p>
          <button type="button" class="nav-item" aria-label="总览" :title="sidebarCollapsed ? '总览' : undefined" :aria-current="page === 'overview' ? 'page' : undefined" @click="page = 'overview'">
            <LayoutGrid :size="17" :stroke-width="1.8" />
            <span>总览</span>
          </button>
        </div>
        <div class="nav-group">
          <p class="nav-label">工具</p>
          <button
            v-for="tool in tools"
            :key="tool.id"
            type="button"
            class="nav-item"
            :aria-label="tool.title"
            :title="sidebarCollapsed ? tool.title : undefined"
            :aria-current="page === tool.id ? 'page' : undefined"
            @click="page = tool.id"
          >
            <component :is="tool.icon" :size="18" :stroke-width="1.8" />
            <span>{{ tool.title }}</span>
          </button>
        </div>
      </nav>

      <div class="sidebar-foot">
        <a class="nav-item" aria-label="项目文档" :title="sidebarCollapsed ? '项目文档' : undefined" :href="guideUrl" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event)">
          <BookOpen :size="17" :stroke-width="1.8" />
          <span>项目文档</span>
          <ExternalLink class="nav-external" :size="13" />
        </a>
        <button type="button" class="nav-item" aria-label="设置" :title="sidebarCollapsed ? '设置' : undefined" :aria-current="page === 'settings' ? 'page' : undefined" @click="page = 'settings'">
          <Settings :size="17" :stroke-width="1.8" />
          <span>设置</span>
        </button>
        <div class="app-version">ztools <span>v0.1.0</span></div>
      </div>
    </aside>

    <div class="workspace">
      <KeepAlive>
        <ZrvTool v-if="page === 'zrv'" />
      </KeepAlive>
      <main v-if="page !== 'zrv'" class="main-content" :key="page">
        <template v-if="page === 'overview'">
          <section class="hero" aria-labelledby="hero-title">
            <div class="hero-content">
              <p class="hero-kicker">Z7II EXTENSIONS</p>
              <h1 id="hero-title">Z 7II 工具台</h1>
              <p class="hero-description">准备扩展固件、快门音效与 RAW 视频素材。</p>
              <span class="hero-compatibility"><Camera :size="15" /> Nikon Z 7II <span aria-hidden="true">·</span> C 1.70</span>
            </div>
          </section>

          <section class="tool-section" aria-labelledby="tools-title">
            <h2 id="tools-title">工具</h2>
            <div class="tool-grid">
              <button v-for="tool in tools" :key="tool.id" type="button" class="tool-card" :class="tool.id" @click="page = tool.id">
                <span class="card-top">
                  <span class="tool-icon"><component :is="tool.icon" :size="23" :stroke-width="1.7" /></span>
                  <span class="format">{{ tool.format }}</span>
                </span>
                <span class="card-title">{{ tool.title }}</span>
                <span class="card-description">{{ tool.description }}</span>
                <span class="card-action">打开工具 <ArrowRight :size="15" :stroke-width="1.9" /></span>
              </button>
            </div>
          </section>

          <a class="documentation" :href="guideUrl + '/blob/main/docs/quick-start.md'" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event, '/blob/main/docs/quick-start.md')">
            <span class="documentation-icon"><BookOpen :size="20" :stroke-width="1.7" /></span>
            <span class="documentation-text"><strong>快速开始</strong><small>查看相机兼容性、宿主固件安装与存储卡配置。</small></span>
            <ExternalLink :size="16" :stroke-width="1.8" />
          </a>
        </template>

        <CardWorkspace v-else-if="page === 'card' && currentCard" :key="currentCard.id" :card="currentCard" @refresh="refreshCards" />

        <section v-else-if="page === 'card'" class="card-device">
          <span class="profile-icon"><HardDrive :size="23" :stroke-width="1.7" /></span>
          <div>
            <h1>存储卡管理</h1>
            <p>插入已装有 Z7II Extensions 模块的 FAT32 或 exFAT 卡，应用会自动识别。</p>
          </div>
        </section>

        <template v-else-if="page === 'settings'">
          <h1 class="settings-title">设置</h1>
          <section class="tool-form form-section" aria-label="外观设置">
            <fieldset class="appearance-options">
              <legend>外观</legend>
              <label>
                <input v-model="appearance" type="radio" name="appearance" value="light" />
                <Sun :size="18" :stroke-width="1.8" />
                浅色
              </label>
              <label>
                <input v-model="appearance" type="radio" name="appearance" value="dark" />
                <Moon :size="18" :stroke-width="1.8" />
                深色
              </label>
            </fieldset>
            <p v-if="titleBarError" class="file-error" role="status">窗口标题栏主题切换失败。</p>
          </section>
        </template>

        <template v-else-if="currentTool">
          <div class="tool-heading" :class="currentTool.id">
            <span class="tool-icon"><component :is="currentTool.icon" :size="25" :stroke-width="1.7" /></span>
            <div><h1>{{ currentTool.title }}</h1><p>{{ currentTool.description }}</p></div>
            <span v-if="page === 'firmware'" class="preview-label">界面预览</span>
          </div>

          <div class="tool-form">
            <section class="form-section" aria-labelledby="input-title">
              <h2 id="input-title">源文件</h2>
              <FilePicker v-if="page === 'firmware'" v-model="firmwareFile" accept=".bin" :pattern="/\.bin$/i" hint="选择或拖入尼康原厂 Z7_2_0170.bin" />
              <template v-else>
                <FilePicker v-model="shutterFile" accept=".wav,.mp3,.flac,.m4a,.ogg,.aac,.opus,.aif,.aiff" :pattern="/\.(wav|mp3|flac|m4a|ogg|aac|opus|aif|aiff)$/i" hint="选择或拖入 WAV、MP3、FLAC 等音频文件" />
                <audio v-if="soundPreview" :src="soundPreview" controls preload="metadata" aria-label="试听源音频" />
              </template>
            </section>

            <section class="form-section output-section" aria-labelledby="output-title">
              <h2 id="output-title">输出设置</h2>
              <template v-if="page === 'firmware'">
                <dl class="output-details">
                  <div><dt>宿主版本</dt><dd>1.70-r5</dd></div>
                  <div><dt>输出文件</dt><dd>Z7_2_0170.bin 和 JSON 校验报告</dd></div>
                </dl>
              </template>
              <template v-else>
                <div class="form-fields">
                  <label>卡上文件名
                    <select v-model="slot">
                      <option v-for="number in 5" :key="number" :value="number">SHUTTER{{ number }}.WAV</option>
                    </select>
                  </label>
                  <label>声道
                    <select v-model="channels">
                      <option value="mono">单声道</option>
                      <option value="stereo">双声道</option>
                    </select>
                  </label>
                </div>
                <p class="field-note">取源音频前 1 秒，输出 48 kHz、16 位 PCM WAV。</p>
              </template>
            </section>

            <div v-if="page === 'firmware'" class="form-footer">
              <p><CircleHelp :size="16" /> 当前为界面预览，处理功能待接入。</p>
              <button type="button" class="primary-button" disabled><ArrowDownToLine :size="17" /> 生成宿主固件</button>
            </div>
            <div v-else class="form-footer">
              <div class="tool-feedback">
                <p v-if="shutterError" class="tool-error" role="alert">{{ shutterError }}</p>
                <p v-else-if="shutterResult" role="status">{{ shutterResult }}</p>
              </div>
              <button type="button" class="primary-button" :disabled="!shutterFile || savingShutter" @click="saveShutter">
                <ArrowDownToLine :size="17" /> {{ savingShutter ? '处理中…' : '保存 WAV…' }}
              </button>
            </div>
          </div>

          <a class="tool-help" :href="guideUrl + currentTool.guide" target="_blank" rel="noopener noreferrer" @click="openDocumentation($event, currentTool.guide)">
            查看工具文档 <ExternalLink :size="14" />
          </a>
        </template>
      </main>
    </div>
  </div>
</template>
