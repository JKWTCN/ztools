import { confirm } from "@tauri-apps/plugin-dialog";
import type { ModuleCard } from "./CardWorkspace.vue";

export function cardLabel(card: ModuleCard) {
  return `${card.label || "存储卡"} · ${card.root}`;
}

export function confirmCardWrite(card: ModuleCard, files: string) {
  return confirm(`将 ${files} 写入 ${cardLabel(card)}。已有的同名文件会先备份到电脑。`, {
    title: "确认写入存储卡",
    kind: "warning",
    okLabel: "写入存储卡",
    cancelLabel: "取消",
  });
}
