import { convertFileSrc, isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { App, ObjectDirective } from "vue";
import { t } from "./i18n";
import { basename } from "./photoFiles";

type DropHandler = (paths: string[]) => void | Promise<void>;

export function installFileDrop(app: App) {
  const targets = new WeakMap<HTMLElement, DropHandler>();
  let active: HTMLElement | undefined;

  const directive: ObjectDirective<HTMLElement, DropHandler | undefined> = {
    mounted(element, { value }) {
      if (value) targets.set(element, value);
    },
    updated(element, { value }) {
      if (value) targets.set(element, value);
      else targets.delete(element);
    },
    unmounted(element) {
      if (active === element) setActive(undefined);
      targets.delete(element);
    },
  };
  app.directive("file-drop", directive);
  if (!isTauri()) return;

  function setActive(next: HTMLElement | undefined) {
    if (next === active) return;
    active?.classList.remove("file-drop-active");
    active = next;
    active?.classList.add("file-drop-active");
  }

  const listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === "leave") {
      setActive(undefined);
      return;
    }

    const { x, y } = payload.position;
    const scale = window.devicePixelRatio;
    let target = document.elementFromPoint(x / scale, y / scale);
    while (target && !(target instanceof HTMLElement && targets.has(target))) {
      target = target.parentElement;
    }
    const element = target instanceof HTMLElement ? target : undefined;
    if (payload.type === "drop") {
      setActive(undefined);
      if (element && payload.paths.length) void targets.get(element)?.(payload.paths);
    } else {
      setActive(element);
    }
  });
  void listener.catch(console.error);
  app.onUnmount(() => {
    setActive(undefined);
    void listener.then((unlisten) => unlisten(), () => {});
  });
}

export function oneFile(paths: string[], format?: RegExp) {
  if (paths.length !== 1) throw new Error(t('一次请选择一个文件。'));
  const path = paths[0];
  if (format && !format.test(path)) throw new Error(t('文件格式不受支持，请选择符合要求的文件。'));
  return path;
}

export async function droppedFile(path: string) {
  // Tauri grants asset access to paths dropped from the desktop.
  const response = await fetch(convertFileSrc(path));
  if (!response.ok) throw new Error(t('无法读取拖入的文件。'));
  return new File([await response.blob()], basename(path));
}
