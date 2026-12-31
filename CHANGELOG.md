# 更新历史 / Changelog

新版本排在最上方。GitHub Release 使用最新的 `## v版本号` 条目及其正文。

## v0.4.0

### 中文

- Windows 版新增「相机 USB 模块管理」。首次使用请将 Z7II Extensions v0.49.0 的四个 BIN 一起装到启动卡，在相机设定菜单开启「开发者模式」，通过 USB 以 MTP/PTP 模式连接电脑。USB 通信已集成到 `ztools.exe`。
- 可查看 A 卡（CFexpress／XQD）和 B 卡（SD）各自的模块版本、文件大小和缺失文件，并识别启动卡及当前运行版本。
- 可从 GitHub、本地 ZIP 或模块文件夹更新启动卡上的正式模块。写入后会回读校验，重启后核对双核状态。卸载保留管理入口，下次插线即可重装。
- 通过读卡器直接管理存储卡时，可以将根目录的四个 BIN 备份到电脑后卸载，两个卡载入口也会移除。
- 在「相机卡上文件」中切换两张卡，下载文件或整个文件夹、上传文件、新建文件夹，以及重命名、替换和删除普通文件。替换前会回读校验新文件。

### English

- Added **Camera USB Modules** on Windows. Install all four BIN files from Z7II Extensions v0.49.0 on the startup card, enable **Developer mode** in the camera Setup Menu and connect over MTP/PTP. USB support is built into `ztools.exe`.
- Check the version, file sizes and missing modules on card A (CFexpress/XQD) and card B (SD). The app identifies the startup card and the running version.
- Update stable modules on the startup card from GitHub, a local ZIP or a module folder. The camera verifies the transfer and ztools checks both processors after restart. Uninstall keeps the management loader available for USB reinstallation.
- For a card connected through a reader, uninstall backs up the four root BIN files to the computer and removes them, including both loaders.
- In **Camera Card Files**, switch cards, save files or entire folders, upload files, create folders, and rename, replace or delete ordinary files. Replacements are verified by reading the new file back before switching over.

## v0.3.0

### 中文

- 宿主固件生成器已更新到 `1.70-r5.1`。选择尼康 Z 7II 原厂 C 1.70 升级包 `Z7_2_0170.bin`，即可生成 R5.1 固件和 JSON 校验报告。输出目录、版本提示与写卡前的文件校验同步更新。
- 首次安装请使用 R5.1，配合 Z7II Extensions v0.49.0 或更新的卡包。R5.1 支持直接按 MENU 唤醒并加载扩展，可提前读取入口文件，并在打开失败时分阶段重试。
- 已安装 R5 的用户请在「设定菜单 → 自定义固件版本」查看实际加载卡。**CFexpress Type B／XQD（`BIN: CFB`）无需升级宿主，SD（`BIN: SD`）建议升级到 R5.1。** 两卡都可加载时，R5.1 优先 CFexpress／XQD，R5 优先 SD。更新时请将同一版本的四个 BIN 一起复制到加载卡。
- 新增「设置 → 应用更新」，可手动检查 ztools 的最新正式版。发现新版后，可打开 GitHub 发布页查看更新说明并下载。

### English

- The host builder now generates `1.70-r5.1` and a JSON verification report from Nikon’s original Z 7II C 1.70 update, `Z7_2_0170.bin`. The default output folder, version labels and file checks before writing to a card now identify R5.1.
- For new installations, use R5.1 with Z7II Extensions v0.49.0 or later. R5.1 starts loading extensions when you wake the camera with MENU, reads the entry file early and adjusts retry intervals after failed opens.
- On R5, check **Setup Menu → Custom firmware version** to identify the module card. **No host upgrade is needed for CFexpress Type B/XQD (`BIN: CFB`). We recommend R5.1 for SD (`BIN: SD`).** When both cards are ready, R5.1 prefers CFexpress/XQD and R5 prefers SD. Update all four BIN files together on the module card.
- Added **Settings → App Updates** to check for the latest stable version of ztools. If an update is available, open the GitHub release page to read the release notes and download the new version.

## v0.2.0

### 中文

- 新增 N-Log 内录工具。可选择或拖入存储卡 `NLOG/` 目录或电脑上的单个 `.NLC` 文件，查看 1080p25 片段的帧数、时长和音轨信息。
- 使用本机 FFmpeg 将片段导出为 12 位 4:2:2 FFV1 无损 MKV，保留原始 N-Log 色彩。带音轨的片段保留 48 kHz、16 位双声道 PCM，缺失的音频用静音补齐。旧版无音轨片段也支持导出。
- 片段信息可直接查看。导出时可从 PATH 调用 FFmpeg。Windows 也支持把 `ffmpeg.exe` 放在 `ztools.exe` 同一目录，macOS 支持通过 Homebrew 安装 FFmpeg。

### English

- Added an N-Log tool. Select or drop a single `.NLC` clip from the card's `NLOG/` folder or your computer to see its frame count, duration, and audio details at 1080p25.
- Export lossless 12-bit 4:2:2 FFV1 in MKV using local FFmpeg and preserve the original N-Log colors. Clips with audio retain 48 kHz, 16-bit stereo PCM, with silence filling any gaps. Older clips without audio can also be exported.
- Clip inspection works on its own. For export, use FFmpeg on PATH, place `ffmpeg.exe` next to `ztools.exe` on Windows, or install FFmpeg with Homebrew on macOS.

## v0.1.0

### 中文

- 首次发布 Windows x64 免安装版和 macOS 通用应用，界面支持简体中文和英文。
- 支持从尼康 Z 7II 原厂 C 1.70 升级包生成 `1.70-r5` 宿主固件，可保存到独立子目录或直接写卡。
- 支持为空卡从 GitHub 安装模块、检查更新，或导入本地模块包。存储卡管理覆盖构图参考图、NP3、电子快门声和照片 3D LUT，并提供拖放导入和写卡进度。
- 构图参考图支持 JPEG / PNG 转换及卡上 RFG 再编辑。快门声支持调整增益、试听和转换 WAV。照片 LUT 支持将 SDR `.cube` 转成 `.LUT` / `.Y3D` 文件对。
- 支持查看 ZRV 素材和导出 CinemaDNG、合成及修复 NEFX，以及使用高级像素偏移工具生成 DNG。
- 修正 macOS 通用应用的架构校验，确保发布流程检查 Apple 芯片和 Intel 两种架构。

### English

- Initial Windows x64 portable and universal macOS builds with Simplified Chinese and English interfaces.
- Build `1.70-r5` host firmware from the stock Nikon Z 7II C 1.70 update file and save it in a separate subfolder or write it directly to a card.
- Install modules from GitHub on a blank card, check for updates, or import a local module package. Manage composition guides, NP3 presets, shutter sounds, and photo 3D LUTs with drag-and-drop imports and a card write progress bar.
- Convert JPEG / PNG images to composition guides and edit RFG files already on the card. Adjust, preview, and convert shutter sounds to WAV. Convert SDR `.cube` files into `.LUT` / `.Y3D` pairs.
- Inspect ZRV footage and export CinemaDNG, merge and repair NEFX, and create DNG images with the advanced pixel-shift tool.
- Fix macOS universal app validation so the release workflow checks for both Apple silicon and Intel architectures.
