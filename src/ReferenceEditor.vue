<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, shallowRef, watch } from "vue";
import { decodeReference, decodeReferenceImage, encodeReference, referenceHeight, referenceWidth } from "./referenceImage";
import { nativeMessage, t } from "./i18n";

const props = defineProps<{ source: File | ArrayBuffer; slot: number; disabled?: boolean }>();
const emit = defineEmits<{ choose: []; cancel: []; save: [data: Uint8Array] }>();
const filename = computed(() => props.source instanceof File ? props.source.name : `Z72REF${props.slot}.RFG`);
const canvas = ref<HTMLCanvasElement | null>(null);
const image = shallowRef<ImageBitmap | HTMLImageElement | HTMLCanvasElement | null>(null);
const loading = ref(false);
const error = ref("");
const view = reactive({ x: 0, y: 0, width: 0, height: 0, scale: 1, degrees: 0 });
const pointers = new Map<number, { x: number; y: number }>();

function closeImage(source: typeof image.value) {
  if (source && "close" in source) source.close();
}

function reset() {
  Object.assign(view, {
    x: Math.floor((referenceWidth - view.width) / 2) + view.width / 2,
    y: Math.floor((referenceHeight - view.height) / 2) + view.height / 2,
    scale: 1,
    degrees: 0,
  });
}

function referenceCanvas(data: ArrayBuffer) {
  const pixels = decodeReference(data);
  const source = document.createElement("canvas");
  source.width = referenceWidth;
  source.height = referenceHeight;
  const context = source.getContext("2d");
  if (!context) throw new Error(t('无法打开构图预览。'));
  context.putImageData(new ImageData(pixels, referenceWidth, referenceHeight), 0, 0);
  return source;
}

watch(() => props.source, async (source, _, onCleanup) => {
  let cancelled = false;
  onCleanup(() => { cancelled = true; });
  closeImage(image.value);
  image.value = null;
  pointers.clear();
  error.value = "";
  loading.value = true;
  try {
    const decoded = source instanceof File ? await decodeReferenceImage(source) : referenceCanvas(source);
    if (cancelled) {
      closeImage(decoded);
      return;
    }
    const fit = Math.min(referenceWidth / decoded.width, referenceHeight / decoded.height);
    view.width = Math.max(1, Math.round(decoded.width * fit));
    view.height = Math.max(1, Math.round(decoded.height * fit));
    reset();
    image.value = decoded;
  } catch (failure) {
    if (!cancelled) error.value = failure instanceof Error ? failure.message : String(failure);
  } finally {
    if (!cancelled) loading.value = false;
  }
}, { immediate: true });

onUnmounted(() => closeImage(image.value));

function render() {
  const context = canvas.value?.getContext("2d", { willReadFrequently: true });
  if (!context || !image.value) return;
  context.clearRect(0, 0, referenceWidth, referenceHeight);
  context.save();
  context.translate(view.x, view.y);
  context.rotate(view.degrees * Math.PI / 180);
  context.scale(view.scale, view.scale);
  context.imageSmoothingQuality = "high";
  context.drawImage(image.value, -view.width / 2, -view.height / 2, view.width, view.height);
  context.restore();
}

watch([image, canvas, view], render, { flush: "post" });

function point(event: PointerEvent, element: HTMLCanvasElement) {
  const bounds = element.getBoundingClientRect();
  return {
    x: (event.clientX - bounds.left) * referenceWidth / bounds.width,
    y: (event.clientY - bounds.top) * referenceHeight / bounds.height,
  };
}

function gesture() {
  const [a, b] = pointers.values();
  return b ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, span: Math.hypot(a.x - b.x, a.y - b.y) }
    : { ...a, span: 0 };
}

function startDrag(event: PointerEvent) {
  const element = canvas.value;
  if (!element || !image.value || props.disabled || event.button !== 0 || pointers.size >= 2) return;
  pointers.set(event.pointerId, point(event, element));
  element.setPointerCapture(event.pointerId);
}

function drag(event: PointerEvent) {
  const element = canvas.value;
  if (!element || props.disabled || !pointers.has(event.pointerId)) return;
  const before = gesture();
  pointers.set(event.pointerId, point(event, element));
  const after = gesture();
  const scale = before.span ? Math.max(0.25, Math.min(5, view.scale * after.span / before.span)) : view.scale;
  view.x = after.x + (view.x - before.x) * scale / view.scale;
  view.y = after.y + (view.y - before.y) * scale / view.scale;
  view.scale = scale;
}

function stopDrag(event: PointerEvent) {
  pointers.delete(event.pointerId);
}

function nudge(event: KeyboardEvent) {
  if (!image.value || props.disabled) return;
  const direction = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
  if (!direction) return;
  event.preventDefault();
  const step = event.shiftKey ? 12 : 3;
  view.x += direction[0] * step;
  view.y += direction[1] * step;
}

function rotate(amount: number) {
  const degrees = view.degrees + amount;
  view.degrees = degrees < -180 ? degrees + 360 : degrees > 180 ? degrees - 360 : degrees;
}

function save() {
  const context = canvas.value?.getContext("2d", { willReadFrequently: true });
  if (!context || !image.value || props.disabled) return;
  if (props.source instanceof ArrayBuffer && view.scale === 1 && view.degrees === 0 &&
      view.x === referenceWidth / 2 && view.y === referenceHeight / 2) {
    emit("save", new Uint8Array(props.source));
    return;
  }
  render();
  emit("save", encodeReference(context.getImageData(0, 0, referenceWidth, referenceHeight).data));
}
</script>

<template>
  <section class="reference-editor" aria-labelledby="reference-edit-heading">
    <div class="reference-controls">
      <h3 id="reference-edit-heading">{{ t('编辑构图参考图 · 槽位 {0}', [slot]) }}</h3>
      <p class="field-note reference-filename" :title="filename">{{ filename }}</p>
      <p v-if="loading" class="field-note" role="status">{{ t('正在读取图片…') }}</p>
      <p v-if="error" class="file-error" role="alert">{{ nativeMessage(error) }}</p>
      <fieldset :disabled="disabled || !image">
        <legend class="reference-visually-hidden">{{ t('调整构图') }}</legend>
        <label>
          <span>{{ t('缩放') }} <output>{{ Math.round(view.scale * 100) }}%</output></span>
          <input type="range" min="25" max="500" :value="Math.round(view.scale * 100)" @input="view.scale = Number(($event.target as HTMLInputElement).value) / 100" />
        </label>
        <label>
          <span>{{ t('旋转') }} <output>{{ view.degrees }}°</output></span>
          <input v-model.number="view.degrees" type="range" min="-180" max="180" />
        </label>
        <div class="tool-actions">
          <button type="button" class="card-button" @click="rotate(-90)">{{ t('左转 90°') }}</button>
          <button type="button" class="card-button" @click="rotate(90)">{{ t('右转 90°') }}</button>
          <button type="button" class="card-button" @click="reset">{{ t('重置') }}</button>
        </div>
      </fieldset>
      <div v-if="!disabled" class="tool-actions reference-save">
        <button type="button" class="card-button" @click="emit('choose')">{{ t('更换图片…') }}</button>
        <button type="button" class="card-button" @click="emit('cancel')">{{ t('取消') }}</button>
        <button type="button" class="primary-button" :disabled="!image" @click="save">{{ t('保存到槽位 {0}…', [slot]) }}</button>
      </div>
    </div>
    <figure>
      <figcaption id="reference-preview-label">{{ t('取景构图预览') }} · {{ referenceWidth }} × {{ referenceHeight }}</figcaption>
      <canvas
        v-if="image" ref="canvas" :width="referenceWidth" :height="referenceHeight" tabindex="0"
        aria-labelledby="reference-preview-label" aria-describedby="reference-gesture"
        @pointerdown="startDrag" @pointermove="drag" @pointerup="stopDrag" @pointercancel="stopDrag" @lostpointercapture="stopDrag"
        @keydown="nudge"
      />
      <p id="reference-gesture" class="field-note">{{ t('拖动或使用方向键移动图片，双指捏合可缩放。') }}</p>
    </figure>
  </section>
</template>

<style scoped>
.reference-editor { display: grid; grid-template-columns: minmax(230px, 1fr) minmax(210px, 360px); gap: 16px; margin-top: 14px; }
.reference-controls { min-width: 0; }
.reference-controls h3, .reference-editor figure { margin: 0; }
.reference-editor figcaption { margin-bottom: 6px; color: var(--muted); font-size: 12px; }
.reference-editor canvas { display: block; width: 100%; height: auto; touch-action: none; cursor: grab; border-radius: 7px; outline: 1px solid var(--border); background: repeating-conic-gradient(var(--surface) 0% 25%, var(--nav-hover) 0% 50%) 0 0 / 16px 16px; }
.reference-editor canvas:active { cursor: grabbing; }
.reference-editor canvas:focus-visible { outline: 2px solid var(--accent); }
.reference-editor fieldset { display: grid; gap: 8px; min-width: 0; margin: 12px 0 0; padding: 0; border: 0; }
.reference-editor fieldset:disabled { opacity: .6; }
.reference-editor label { display: grid; gap: 4px; color: var(--muted); font-size: 13px; }
.reference-editor label span { display: flex; justify-content: space-between; }
.reference-editor input { width: 100%; margin: 0; accent-color: var(--accent); }
.reference-filename { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.reference-save { margin-top: 12px; }
.reference-visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
@media (max-width: 700px) {
  .reference-editor { grid-template-columns: 1fr; }
  .reference-editor figure { order: -1; }
}
</style>
