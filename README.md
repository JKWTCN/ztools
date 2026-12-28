# Tauri + Vue + TypeScript

This template should help get you started developing with Vue 3 and TypeScript in Vite. The template uses Vue 3 `<script setup>` SFCs, check out the [script setup docs](https://v3.vuejs.org/api/sfc-script-setup.html#sfc-script-setup) to learn more.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Vue - Official](https://marketplace.visualstudio.com/items?itemName=Vue.volar) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## Advanced pixel shift build requirements

For Windows builds, add MinGW-w64 `gcc` and `windres` with winpthreads to `PATH` alongside the Tauri prerequisites. Other platforms use the system C compiler. Cargo builds and embeds the pixel-shift helper from the vendored source.

## Build on macOS

Install the Xcode Command Line Tools, stable Rust, Node.js, and pnpm. From the repository root, run:

```sh
pnpm install --frozen-lockfile
pnpm tauri build
```

To build one app for Apple Silicon and Intel, install both Rust targets and pass `--target universal-apple-darwin` to the build command.

Connect a writable, camera-formatted FAT32 or exFAT card and allow access to removable volumes when macOS prompts. Card management uses the mounted card whether or not modules are already installed.
