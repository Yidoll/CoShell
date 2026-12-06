import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, expect, it, vi } from 'vitest';
import RdpDisplay from '../RdpDisplay.vue';

const frame = (sequence: number, full = false) => ({
  sequence, width: 8, height: 4, x: full ? 0 : 2, y: full ? 0 : 1,
  regionWidth: full ? 8 : 2, regionHeight: full ? 4 : 1,
  rgba: new Uint8Array(full ? 8 * 4 * 4 : 2 * 4),
});

function mountDisplay(sendInput = vi.fn().mockResolvedValue(undefined)) {
  const putImageData = vi.fn();
  const createImageData = vi.fn((width: number, height: number) => ({
    data: new Uint8ClampedArray(width * height * 4), width, height,
  }));
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    putImageData, createImageData,
  } as unknown as CanvasRenderingContext2D);
  const wrapper = mount(RdpDisplay, { attachTo: document.body, props: { active: true, sendInput } });
  const canvas = wrapper.get('canvas');
  vi.spyOn(canvas.element, 'getBoundingClientRect').mockReturnValue(new DOMRect(10, 20, 160, 160));
  return { wrapper, canvas, sendInput, putImageData };
}

afterEach(() => vi.restoreAllMocks());

it('绘制局部画面并在序号缺口时等待完整画面', () => {
  const { wrapper, canvas, putImageData } = mountDisplay();
  wrapper.vm.applyFrame(frame(1, true));
  wrapper.vm.applyFrame(frame(2));
  expect(canvas.element.width).toBe(8);
  expect(canvas.element.height).toBe(4);
  expect(putImageData.mock.calls.map(([, x, y]) => [x, y])).toEqual([[0, 0], [2, 1]]);

  wrapper.vm.applyFrame(frame(4));
  wrapper.vm.applyFrame(frame(5));
  wrapper.vm.applyFrame(frame(3, true));
  expect(wrapper.emitted('refresh')).toHaveLength(1);
  expect(putImageData).toHaveBeenCalledTimes(2);

  wrapper.vm.applyFrame(frame(6, true));
  wrapper.vm.applyFrame(frame(7));
  expect(putImageData).toHaveBeenCalledTimes(4);
  wrapper.unmount();
});

it('按 CSS 画面范围换算坐标并跳过留白，像素密度不改变远端输入', async () => {
  vi.spyOn(window, 'devicePixelRatio', 'get').mockReturnValue(2);
  const { wrapper, canvas, sendInput } = mountDisplay();
  wrapper.vm.applyFrame(frame(1, true));
  await canvas.trigger('pointerdown', { clientX: 90, clientY: 30, button: 0 });
  await canvas.trigger('pointerdown', { clientX: 90, clientY: 100, button: 0 });
  await canvas.trigger('pointermove', { clientX: 169, clientY: 139, button: -1, buttons: 1 });
  await canvas.trigger('pointerup', { clientX: 180, clientY: 151, button: 0 });
  await flushPromises();
  expect(sendInput.mock.calls.map(([input]) => input)).toEqual([
    { type: 'pointerButton', x: 4, y: 2, button: 0, pressed: true },
    { type: 'pointerMove', x: 7, y: 3 },
    { type: 'pointerButton', x: 7, y: 3, button: 0, pressed: false },
  ]);
  wrapper.unmount();
});

it('按提交顺序发送输入并在切走标签页时释放按下的键和按钮', async () => {
  let complete!: () => void;
  const send = vi.fn().mockReturnValueOnce(new Promise<void>(resolve => { complete = resolve; }))
    .mockResolvedValue(undefined);
  const { wrapper, canvas, sendInput } = mountDisplay(send);
  wrapper.vm.applyFrame(frame(1, true));
  canvas.element.focus();
  await canvas.trigger('keydown', { code: 'ShiftRight' });
  await canvas.trigger('pointerdown', { clientX: 90, clientY: 100, button: 2 });
  await wrapper.setProps({ active: false });
  await canvas.trigger('keydown', { code: 'KeyA' });
  expect(sendInput).toHaveBeenCalledTimes(1);
  complete();
  await flushPromises();
  expect(sendInput.mock.calls.map(([input]) => input)).toEqual([
    { type: 'key', code: 'ShiftRight', pressed: true },
    { type: 'pointerButton', x: 4, y: 2, button: 2, pressed: true },
    { type: 'key', code: 'ShiftRight', pressed: false },
    { type: 'pointerButton', x: 4, y: 2, button: 2, pressed: false },
  ]);
  wrapper.unmount();
});

it('失焦后释放已按下的键，重新聚焦时可继续输入', async () => {
  const { wrapper, canvas, sendInput } = mountDisplay();
  wrapper.vm.applyFrame(frame(1, true));
  canvas.element.focus();
  await canvas.trigger('keydown', { code: 'ShiftLeft' });
  canvas.element.blur();
  await canvas.trigger('keydown', { code: 'KeyB' });
  canvas.element.focus();
  await canvas.trigger('keydown', { code: 'KeyA' });
  await canvas.trigger('keyup', { code: 'KeyA' });
  await flushPromises();
  expect(sendInput.mock.calls.map(([input]) => input)).toEqual([
    { type: 'key', code: 'ShiftLeft', pressed: true },
    { type: 'key', code: 'ShiftLeft', pressed: false },
    { type: 'key', code: 'KeyA', pressed: true },
    { type: 'key', code: 'KeyA', pressed: false },
  ]);
  wrapper.unmount();
});

it('拖动时可按住第二个鼠标按钮并独立释放两个按钮', async () => {
  const { wrapper, canvas, sendInput } = mountDisplay();
  wrapper.vm.applyFrame(frame(1, true));
  await canvas.trigger('pointerdown', { clientX: 90, clientY: 100, button: 0, buttons: 1 });
  await canvas.trigger('pointermove', { clientX: 90, clientY: 100, button: 2, buttons: 3 });
  await canvas.trigger('pointermove', { clientX: 90, clientY: 100, button: 0, buttons: 2 });
  await canvas.trigger('pointerup', { clientX: 90, clientY: 100, button: 2, buttons: 0 });
  await flushPromises();
  expect(sendInput.mock.calls.map(([input]) => input)).toEqual([
    { type: 'pointerButton', x: 4, y: 2, button: 0, pressed: true },
    { type: 'pointerButton', x: 4, y: 2, button: 2, pressed: true },
    { type: 'pointerButton', x: 4, y: 2, button: 0, pressed: false },
    { type: 'pointerButton', x: 4, y: 2, button: 2, pressed: false },
  ]);
  wrapper.unmount();
});
