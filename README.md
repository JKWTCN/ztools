# ztools

简体中文 · [English](README.en.md) · [下载发布版](https://github.com/JKWTCN/ztools/releases) · [更新历史](CHANGELOG.md)

ztools 是 Nikon Z 7II 的桌面配套工具，用于生成宿主固件、安装和更新存储卡上的模块，以及转换相机用的图片、音频和色彩文件。工作台也提供 ZRV 和像素偏移素材的后期处理工具。 [Z7II Extensions](https://github.com/JKWTCN/z7ii-extensions)

Windows 版的「相机 USB 模块管理」可查看双卡模块信息、读写卡上文件，以及升级、卸载和重装启动卡上的正式模块。首次使用请将 Z7II Extensions v0.49.0 的四个 BIN 一起装到启动卡，在相机设定菜单开启「开发者模式」，通过 USB 以 MTP/PTP 模式连接电脑。USB 通信已集成到 `ztools.exe`。

![ztools 深色模式工作台](docs/images/workbench.png)

## 工作台

在「设置 → 应用更新」中点击「检查更新」，可查询 ztools 的最新正式版。发现新版后，点击「查看并下载新版」打开 GitHub 发布页，下载对应系统的压缩包。

| 工具 | 用途 |
| --- | --- |
| 宿主固件生成 | 使用用户提供的原厂 C 1.70 `Z7_2_0170.bin` 生成 `1.70-r5.1` 宿主和 JSON 校验报告。默认在原厂固件旁新建子文件夹，也可指定输出目录。宿主 BIN 可直接生成并写入卡根目录。 |
| 电子快门声 | 导入 WAV、MP3、FLAC 等音频，选择单声道或双声道，调整增益并试听。输出取源音频的前 1 秒，格式为 48 kHz、16 位 PCM WAV。 |
| ZRV 解析 | 读取 `.ZRV` 及续段，查看 RAW 视频信息，导出帧报告或 CinemaDNG 序列。支持按配套 MOV / MP4 的时间线导出。 |
| N-Log 内录 | 从卡上的 `NLOG/` 或电脑导入单个 `.NLC`，检查片长和音轨，导出 FFV1 12 位 4:2:2 MKV。保留 48 kHz 双声道 PCM，缺失部分补静音。旧版无音轨片段也可读取。 |
| 照片 3D LUT | 将 SDR `.cube` 转成相机用的同名 `.LUT` 和 `.Y3D` 文件对，可保存到电脑或直接写卡。 |
| 像素偏移 | 用 Parsek 将 NEF 原片对齐并合成为 NEFX，检查和修复 NEFX 的 MakerNote 兼容性，或合成 DNG 并运行算法评估、性能测试和镜头校准。 |

N-Log 片段信息可直接查看。导出 MKV 需要 FFmpeg，支持从 PATH 读取。Windows 也可以把 `ffmpeg.exe` 放在 `ztools.exe` 同一目录。在已安装 Homebrew 的 Mac 上运行 `brew install ffmpeg` 后重新选择片段即可。ztools 也会检查 `/opt/homebrew/bin/ffmpeg` 和 `/usr/local/bin/ffmpeg`。每个分段单独导出，不自动套用 LUT。

## 存储卡管理

插入可写的 FAT32 或 exFAT 存储卡后，在侧栏选择对应卡。空卡也可以直接安装模块。导入支持文件选择和拖放，确认写卡后会显示进度。替换同名文件时，ztools 会先将旧文件备份到电脑。

| 分类 | 支持的操作 |
| --- | --- |
| 安装与更新 | 检查 GitHub 上的最新正式版并下载写卡，也可导入本地模块 ZIP 或包含四个模块 BIN 的文件夹。 |
| 构图参考图 | 从 JPEG 或 PNG 导入，调整位置、缩放和旋转，再保存为相机使用的 RFG。卡上已有的 RFG 可重新编辑并保存回原槽位。 |
| NP3 | 将兼容的 NP3 预设按原样导入 `CUSTOMPC/`，并管理已有的 `Z72NPCAL.BIN` 校准文件。 |
| 电子快门声 | 试听卡上的音效，或将新音频转换后写入 `SHUTTER1.WAV` 至 `SHUTTER5.WAV` 中的指定槽位。 |
| 照片 3D LUT | 将 SDR `.cube` 转换后写卡，或将已有的 `.LUT` / `.Y3D` 文件对导入 `LUT/`。 |

首次安装请使用 `1.70-r5.1`。已安装 `1.70-r5` 时，按「设定菜单 → 自定义固件版本」显示的模块加载卡决定是否升级。

- **CFexpress Type B／XQD（`BIN: CFB`）**　无需升级宿主。保留 R5，更新卡上的四个 BIN 即可。
- **SD（`BIN: SD`）**　建议升级到 R5.1，并更新卡上的四个 BIN。R5.1 支持提前读取入口文件、分阶段重试和按 MENU 唤醒加载。

以实际加载模块的卡为准，与照片或视频的保存位置无关。若两卡都能加载，R5 优先 SD，R5.1 优先 CFexpress／XQD。升级后请复查 `BIN` 和该卡上的配置。

`1.70-r5.1` 请配合 v0.49.0 或更新的卡包。v0.49.0 也支持原有 r5 宿主，日常更新只需替换卡上四个 BIN。首次安装宿主固件前，请阅读上游的刷机风险说明和安装步骤。 [Z7II Extensions 快速开始](https://github.com/JKWTCN/z7ii-extensions/blob/main/docs/quick-start.md#简体中文)

## 从源码构建

准备稳定版 Rust、Node.js 22.12 或更高版本以及 pnpm 10。在仓库根目录安装依赖。平台相关依赖见 [Tauri 构建环境说明](https://v2.tauri.app/start/prerequisites/)。

```sh
pnpm install --frozen-lockfile
```

### Windows x64

使用 Rust MSVC 工具链，并准备 Microsoft C++ Build Tools 和 WebView2 Runtime。构建像素偏移工具还需要在 `PATH` 中提供 MinGW-w64 的 `gcc`、`windres` 和 winpthreads。

```powershell
pnpm tauri build --no-bundle
```

默认生成的免安装程序位于 `src-tauri/target/release/ztools.exe`。运行时需要 WebView2 Runtime。

### macOS

安装 Xcode Command Line Tools，然后构建当前架构的 `.app`。首次访问存储卡时，如果 macOS 提示访问可移动宗卷，请允许。

```sh
pnpm tauri build --bundles app
```

兼容 Apple Silicon 和 Intel 的通用版本可用以下命令构建。

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
pnpm tauri build --target universal-apple-darwin --bundles app
```

本地开发可运行 `pnpm tauri dev`。

### GitHub Actions

`Build ztools` 工作流会在推送到 `main` 或提交针对 `main` 的拉取请求时构建，也可以在 **Actions** 页面手动运行。每次构建的 Windows x64 免安装包和 macOS 通用应用包都可从该次运行的 **Artifacts** 下载。 [构建工作流](.github/workflows/build.yml)

发布新版本时，在更新历史最上方添加 `## v1.2.3` 格式的版本标题和说明，然后推送到 `main`。两个平台构建成功后，工作流会读取该条目并发布 GitHub Release。带有 `-beta.1` 等后缀的版本会标记为预发行版。 [更新历史](CHANGELOG.md) · [GitHub Releases](https://github.com/JKWTCN/ztools/releases)

## 上游代码与第三方组件

仓库内的构建器和图像处理组件保留了各自的许可证和来源说明。 [宿主固件生成器](src-tauri/vendor/host-builder) · [ZRV 工具](src-tauri/src/zrv_engine) · [照片处理](src-tauri/src/photo_engine) · [Parsek NEFX](src-tauri/vendor/parsek-nefx) · [高级像素偏移](src-tauri/vendor/pixelshift)
