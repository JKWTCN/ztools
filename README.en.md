# ztools

[简体中文](README.md) · English · [Download a release](https://github.com/JKWTCN/ztools/releases) · [Changelog](CHANGELOG.md)

ztools is a desktop companion for the Nikon Z 7II. It builds host firmware, installs and updates modules on memory cards, and prepares images, audio, and color files for the camera. It also provides desktop tools for ZRV footage and pixel-shift images. [Z7II Extensions](https://github.com/JKWTCN/z7ii-extensions)

On Windows, **Camera USB Modules** shows the modules on both cards, manages card files and updates, uninstalls or reinstalls stable modules on the startup card. Install all four BIN files from Z7II Extensions v0.49.0 on the startup card, enable **Developer mode** in the Setup Menu and connect over MTP/PTP. USB support is built into `ztools.exe`.

![The ztools workbench in dark mode](docs/images/workbench.png)

## Workbench

Go to **Settings → App Updates** and select **Check for Updates** to check for a stable ztools release. If an update is available, select **View and Download Update** to open the GitHub release page and download the package for your system.

| Tool | What it does |
| --- | --- |
| Host firmware builder | Builds the `1.70-r5.1` host and a JSON verification report from a user-supplied stock C 1.70 `Z7_2_0170.bin`. The default output is a new folder beside the stock firmware, and you can choose another folder. The host BIN can also be built and written directly to the card root. |
| Electronic shutter sound | Imports WAV, MP3, FLAC, and other audio. Choose mono or stereo, adjust gain, and preview the result. The output uses the first second of audio in 48 kHz, 16-bit PCM WAV. |
| N-Log footage | Inspect a single `.NLC` clip from `NLOG/` or a local folder. Export 12-bit 4:2:2 FFV1 in MKV with 48 kHz stereo PCM when available. Missing samples are filled with silence. No LUT is applied. Export requires FFmpeg on PATH or `ffmpeg.exe` next to `ztools.exe` on Windows. On a Mac with Homebrew, run `brew install ffmpeg` and reselect the clip. ztools also checks `/opt/homebrew/bin/ffmpeg` and `/usr/local/bin/ffmpeg`. |
| ZRV tools | Inspect RAW video metadata in `.ZRV` and continuation segments, and export a frame report or a CinemaDNG sequence. A matching MOV / MP4 can supply the export timeline. |
| Photo 3D LUT converter | Converts an SDR `.cube` into a matching `.LUT` and `.Y3D` pair for the camera. Save the pair locally or write it directly to a card. |
| Pixel shift | Aligns and merges NEF files into NEFX with Parsek, checks and repairs NEFX MakerNote compatibility, or merges to DNG and runs algorithm evaluations, benchmarks, and lens calibration. |

## Memory card management

Insert a writable FAT32 or exFAT card and select it in the sidebar. You can install modules on a blank card. Choose or drop files to import them. A progress bar appears after you confirm a write, and ztools backs up files to the computer before replacing them.

| Category | What you can do |
| --- | --- |
| Install and update | Check GitHub for the latest stable module release and install it on the card, or import a local module ZIP or a folder containing the four module BIN files. |
| Composition guides | Import JPEG or PNG images, then move, scale, and rotate them before saving as camera-ready RFG files. Edit an RFG already on the card and save it back to its original slot. |
| NP3 | Import compatible NP3 presets as-is into `CUSTOMPC/` and manage existing `Z72NPCAL.BIN` calibration files. |
| Electronic shutter sound | Preview the sounds on the card or convert new audio for a slot from `SHUTTER1.WAV` to `SHUTTER5.WAV`. |
| Photo 3D LUTs | Convert an SDR `.cube` and write it to the card, or import an existing `.LUT` / `.Y3D` pair into `LUT/`. |

For a first installation, use `1.70-r5.1`. If you have `1.70-r5`, check the module card under **Setup Menu → Custom firmware version**.

- **CFexpress Type B/XQD (`BIN: CFB`)** — No host upgrade is needed. Keep R5 and update all four BIN files on the card.
- **SD (`BIN: SD`)** — We recommend upgrading to R5.1 and updating all four BIN files. R5.1 preloads the entry file, adjusts retry intervals and starts loading on MENU wake.

Use the module card, regardless of where photos or videos are stored. When both cards can load modules, R5 prefers SD and R5.1 prefers CFexpress/XQD. After upgrading, check the BIN indicator and settings on the selected card.

Use v0.49.0 or newer modules with `1.70-r5.1`. Package v0.49.0 also supports r5. For routine updates, replace all four BIN files together. Before installing the host firmware for the first time, read the upstream firmware risks and installation steps. [Z7II Extensions Quick Start](https://github.com/JKWTCN/z7ii-extensions/blob/main/docs/quick-start.md#english)

## Build from source

Install stable Rust, Node.js 22.12 or later, and pnpm 10. Install dependencies from the repository root. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for platform-specific setup.

```sh
pnpm install --frozen-lockfile
```

### Windows x64

Use the Rust MSVC toolchain with Microsoft C++ Build Tools and WebView2 Runtime. The pixel-shift helper also requires MinGW-w64 with `gcc`, `windres`, and winpthreads on `PATH`.

```powershell
pnpm tauri build --no-bundle
```

The standalone executable is built at `src-tauri/target/release/ztools.exe` by default. It requires WebView2 Runtime to run.

### macOS

Install Xcode Command Line Tools, then build the `.app` for your current architecture. If macOS prompts for access to removable volumes, allow it to manage your card.

```sh
pnpm tauri build --bundles app
```

To build a universal app for both Apple Silicon and Intel, run these commands.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
pnpm tauri build --target universal-apple-darwin --bundles app
```

Run `pnpm tauri dev` for local development.

### GitHub Actions

The `Build ztools` workflow runs on pushes to `main` and on pull requests targeting `main`. You can also run it manually from the **Actions** tab. Download the Windows x64 portable package and the universal macOS app from the workflow run's **Artifacts** section. [Build workflow](.github/workflows/build.yml)

To publish a new version, add a heading such as `## v1.2.3` and the release notes to the top of the changelog, then push to `main`. Once both platforms build successfully, the workflow uses that entry to publish a GitHub Release. A suffix such as `-beta.1` marks the release as a prerelease. [Changelog](CHANGELOG.md) · [GitHub Releases](https://github.com/JKWTCN/ztools/releases)

## Upstream code and third-party components

Vendored build and image-processing components retain their respective licenses and attribution notices. [Host firmware builder](src-tauri/vendor/host-builder) · [ZRV tools](src-tauri/src/zrv_engine) · [Photo processing](src-tauri/src/photo_engine) · [Parsek NEFX](src-tauri/vendor/parsek-nefx) · [Advanced pixel shift](src-tauri/vendor/pixelshift)
