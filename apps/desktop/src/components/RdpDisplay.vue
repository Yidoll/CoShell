<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import type { RdpDisplayFrame, RdpDisplayInput, RdpPointerButton } from '@/lib/rdp-display';

const props = defineProps<{
  active: boolean;
  sendInput: (input: RdpDisplayInput) => Promise<void>;
}>();

const emit = defineEmits<{
  refresh: [];
  inputError: [error: unknown];
}>();

const canvas = ref<HTMLCanvasElement>();
let lastSequence: number | undefined;
let hasFrame = false;
let waitingForFullFrame = false;

function requestFullFrame() {
  if (waitingForFullFrame) return;
  waitingForFullFrame = true;
  emit('refresh');
}

function applyFrame(frame: RdpDisplayFrame) {
  const element = canvas.value;
  if (!element) return;
  const sequenceDistance = lastSequence === undefined ? 1 : (frame.sequence - lastSequence) >>> 0;
  if (sequenceDistance === 0 || sequenceDistance >= 0x80000000) return;
  lastSequence = frame.sequence;

  const { width, height, x, y, regionWidth, regionHeight } = frame;
  if (x < 0 || y < 0 || regionWidth <= 0 || regionHeight <= 0 ||
      x + regionWidth > width || y + regionHeight > height ||
      frame.rgba.byteLength !== regionWidth * regionHeight * 4) {
    requestFullFrame();
    return;
  }

  const sizeChanged = element.width !== width || element.height !== height;
  const fullFrame = x === 0 && y === 0 && regionWidth === width && regionHeight === height;
  if (!fullFrame && (!hasFrame || sizeChanged || sequenceDistance !== 1 || waitingForFullFrame)) {
    requestFullFrame();
    return;
  }

  const context = element.getContext('2d', { alpha: false });
  if (!context) return;
  if (sizeChanged) {
    element.width = width;
    element.height = height;
  }
  const image = context.createImageData(regionWidth, regionHeight);
  image.data.set(frame.rgba);
  context.putImageData(image, x, y);
  hasFrame = true;
  waitingForFullFrame = false;
}

const pressedKeys = new Set<string>();
const pressedButtons = new Set<RdpPointerButton>();
let lastPoint = { x: 0, y: 0 };
const pendingInput: RdpDisplayInput[] = [];
let sendingInput = false;

function queueInput(input: RdpDisplayInput) {
  const last = pendingInput.at(-1);
  if (input.type === 'pointerMove' && last?.type === 'pointerMove') {
    pendingInput[pendingInput.length - 1] = input;
  } else {
    pendingInput.push(input);
  }
  if (!sendingInput) void sendPendingInput();
}

async function sendPendingInput() {
  sendingInput = true;
  const send = props.sendInput;
  try {
    let input: RdpDisplayInput | undefined;
    while ((input = pendingInput.shift()) !== undefined) {
      await send(input);
    }
  } catch (error) {
    pendingInput.length = 0;
    pressedKeys.clear();
    pressedButtons.clear();
    canvas.value?.blur();
    emit('inputError', error);
  } finally {
    sendingInput = false;
  }
}

function canSendInput() {
  return props.active && hasFrame && document.activeElement === canvas.value;
}

function keyDown(event: KeyboardEvent) {
  if (!canSendInput() || !event.code) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.code === 'Escape' && event.shiftKey) {
    canvas.value?.blur();
    return;
  }
  pressedKeys.add(event.code);
  queueInput({ type: 'key', code: event.code, pressed: true });
}

function keyUp(event: KeyboardEvent) {
  if (!canSendInput() || !pressedKeys.delete(event.code)) return;
  event.preventDefault();
  event.stopPropagation();
  queueInput({ type: 'key', code: event.code, pressed: false });
}

function pointAt(event: MouseEvent, clipToScreen: boolean) {
  const element = canvas.value;
  if (!element || !hasFrame) return;
  const bounds = element.getBoundingClientRect();
  const scale = Math.min(bounds.width / element.width, bounds.height / element.height);
  if (scale <= 0) return;
  const x = (event.clientX - bounds.left - (bounds.width - element.width * scale) / 2) / scale;
  const y = (event.clientY - bounds.top - (bounds.height - element.height * scale) / 2) / scale;
  if (!clipToScreen && (x < 0 || x >= element.width || y < 0 || y >= element.height)) return;
  return {
    x: Math.max(0, Math.min(element.width - 1, Math.floor(x))),
    y: Math.max(0, Math.min(element.height - 1, Math.floor(y))),
  };
}

function pointerButton(button: number): RdpPointerButton | undefined {
  if (button === 0 || button === 1 || button === 2) return button;
}

const buttonMasks = { 0: 1, 1: 4, 2: 2 } as const;

function setButton(button: RdpPointerButton, pressed: boolean) {
  if (pressedButtons.has(button) === pressed) return false;
  if (pressed) pressedButtons.add(button);
  else pressedButtons.delete(button);
  queueInput({ type: 'pointerButton', ...lastPoint, button, pressed });
  return true;
}

function pointerDown(event: PointerEvent) {
  if (!props.active) return;
  const button = pointerButton(event.button);
  const point = pointAt(event, false);
  if (button === undefined || !point || pressedButtons.has(button)) return;
  const element = canvas.value;
  element?.focus({ preventScroll: true });
  if (!canSendInput()) return;
  if (event.pointerId >= 0) element?.setPointerCapture?.(event.pointerId);
  lastPoint = point;
  setButton(button, true);
}

function pointerMove(event: PointerEvent) {
  if (!canSendInput()) return;
  const point = pointAt(event, pressedButtons.size > 0);
  if (!point) return;
  lastPoint = point;
  // Browsers report intermediate button changes during a drag as pointermove.
  const button = pointerButton(event.button);
  if (button !== undefined && setButton(button, Boolean(event.buttons & buttonMasks[button]))) return;
  queueInput({ type: 'pointerMove', ...point });
}

function pointerUp(event: PointerEvent) {
  const button = pointerButton(event.button);
  if (button === undefined || !pressedButtons.has(button)) return;
  lastPoint = pointAt(event, true) ?? lastPoint;
  setButton(button, false);
}

function wheel(event: WheelEvent) {
  if (!canSendInput()) return;
  const point = pointAt(event, false);
  if (!point || (!event.deltaX && !event.deltaY)) return;
  event.preventDefault();
  queueInput({
    type: 'wheel',
    ...point,
    deltaX: Math.sign(event.deltaX) * 120,
    deltaY: Math.sign(event.deltaY) * 120,
  });
}

function releaseButtons() {
  for (const button of pressedButtons) {
    queueInput({ type: 'pointerButton', ...lastPoint, button, pressed: false });
  }
  pressedButtons.clear();
}

function releaseInput() {
  for (const code of pressedKeys) {
    queueInput({ type: 'key', code, pressed: false });
  }
  pressedKeys.clear();
  releaseButtons();
}

watch(() => props.active, (active) => {
  if (!active) {
    releaseInput();
    canvas.value?.blur();
  }
});

onMounted(() => window.addEventListener('blur', releaseInput));
onBeforeUnmount(() => {
  releaseInput();
  window.removeEventListener('blur', releaseInput);
});

defineExpose({ applyFrame });
</script>

<template>
  <canvas
    ref="canvas"
    class="rdp-display"
    :tabindex="active ? 0 : -1"
    aria-label="远程桌面，按 Shift+Esc 退出键盘控制"
    aria-keyshortcuts="Shift+Escape"
    @keydown="keyDown"
    @keyup="keyUp"
    @pointerdown="pointerDown"
    @pointermove="pointerMove"
    @pointerup="pointerUp"
    @pointercancel="releaseButtons"
    @lostpointercapture="releaseButtons"
    @wheel="wheel"
    @contextmenu.prevent
    @blur="releaseInput"
  />
</template>

<style scoped>
.rdp-display {
  display: block;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  object-fit: contain;
  background: #000;
}

.rdp-display:focus-visible {
  outline: 2px solid var(--accent, #6fa9ff);
  outline-offset: -2px;
}
</style>
