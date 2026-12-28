import { t } from './i18n';
import { confirm } from "@tauri-apps/plugin-dialog";
import type { ModuleCard } from "./CardWorkspace.vue";

export function cardLabel(card: ModuleCard) {
  return `${card.label || t('存储卡')} · ${card.root}`;
}

export function confirmCardWrite(card: ModuleCard, files: string) {
  return confirm(t('将 {0} 写入 {1}。已有的同名文件会先备份到电脑。', [files, cardLabel(card)]), {
    title: t('确认写入存储卡'),
    kind: "warning",
    okLabel: t('写入存储卡'),
    cancelLabel: t('取消'),
  });
}
