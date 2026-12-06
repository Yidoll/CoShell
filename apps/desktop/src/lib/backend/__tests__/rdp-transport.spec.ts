import { describe, expect, expectTypeOf, it, vi } from 'vitest';
import * as http from '@/lib/backend/http';
import * as tauri from '@/lib/backend/tauri';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({
  invoke,
  Channel: class<T> { constructor(public onmessage: (value: T) => void) {} },
}));

describe('远程桌面传输契约', () => {
  const input = { id: 'rdp-1', name: '工作站', host: 'pc.example.org' };
  const profile = { ...input, port: 3389 };

  it('接收二进制区域及状态，画面处理后确认序号', async () => {
    invoke.mockReset().mockResolvedValue(undefined).mockResolvedValueOnce('embedded').mockResolvedValueOnce({ sessionId: 's1', reused: false });
    const status = vi.fn();
    const render = vi.fn();
    const streamError = vi.fn();
    await expect(tauri.rdpMode()).resolves.toBe('embedded');
    await tauri.rdpConnect(input.id, { status, frame: render, streamError });
    const args = invoke.mock.calls[1]![1];
    expect(args.profileId).toBe(input.id);
    args.events.onmessage({ type: 'connected', sessionId: 's1' });
    expect(status).toHaveBeenCalledWith({ type: 'connected', sessionId: 's1' });
    const payload = new ArrayBuffer(20);
    const view = new DataView(payload);
    view.setUint32(0, 7, true);
    [10, 20, 2, 3, 1, 1].forEach((value, index) => view.setUint16(4 + 2 * index, value, true));
    args.frames.onmessage(payload);
    expect(render).toHaveBeenCalledWith({ sequence: 7, width: 10, height: 20, x: 2, y: 3, regionWidth: 1, regionHeight: 1, rgba: new Uint8Array(4) });
    expect(invoke).toHaveBeenLastCalledWith('rdp_frame_ack', { sessionId: 's1', sequence: 7 });
    args.frames.onmessage(payload.slice(0, 16));
    expect(render).toHaveBeenCalledTimes(1);
    expect(streamError).toHaveBeenCalledTimes(1);
  });

  it('由 Tauri 宿主报告平台，在连接时只发送已保存的资料标识', async () => {
    invoke.mockReset();
    invoke.mockResolvedValueOnce(true).mockResolvedValueOnce(false)
      .mockResolvedValueOnce([profile]).mockResolvedValueOnce(profile)
      .mockResolvedValueOnce(undefined).mockResolvedValueOnce('windows').mockRejectedValueOnce('RDP_UNSUPPORTED');

    await expect(tauri.rdpSupported()).resolves.toBe(true);
    await expect(tauri.rdpSupported()).resolves.toBe(false);
    await expect(tauri.rdpList()).resolves.toEqual([profile]);
    await expect(tauri.rdpSave(input)).resolves.toEqual(profile);
    await tauri.rdpDelete(input.id);
    expectTypeOf(tauri.rdpLaunch).returns.toEqualTypeOf<Promise<'windows'>>();
    await expect(tauri.rdpLaunch(input.id)).resolves.toBe('windows');
    await expect(tauri.rdpLaunch(input.id)).rejects.toBe('RDP_UNSUPPORTED');
    expect(invoke.mock.calls).toEqual([
      ['rdp_supported', undefined],
      ['rdp_supported', undefined],
      ['rdp_list', undefined],
      ['rdp_save', { input }],
      ['rdp_delete', { id: input.id }],
      ['rdp_launch', { id: input.id }],
      ['rdp_launch', { id: input.id }],
    ]);
  });

  it('HTTP 入口不支持远程桌面，且不会向服务端发送请求', async () => {
    const fetch = vi.spyOn(globalThis, 'fetch');
    try {
      await expect(http.rdpSupported()).resolves.toBe(false);
      await expect(http.rdpMode()).resolves.toBe('unsupported');
      await expect(http.rdpConnect(input.id, { status: vi.fn(), frame: vi.fn() })).rejects.toThrow('RDP_UNSUPPORTED');
      await expect(http.rdpDisconnect('s1')).rejects.toThrow('RDP_UNSUPPORTED');
      await expect(http.rdpList()).rejects.toThrow('RDP_UNSUPPORTED');
      await expect(http.rdpSave(input)).rejects.toThrow('RDP_UNSUPPORTED');
      await expect(http.rdpDelete(input.id)).rejects.toThrow('RDP_UNSUPPORTED');
      await expect(http.rdpLaunch(input.id)).rejects.toThrow('RDP_UNSUPPORTED');
      expect(fetch).not.toHaveBeenCalled();
    } finally {
      fetch.mockRestore();
    }
  });

  it('多个工作区对同一目标的启动共享结果，失败后允许重试', async () => {
    const browser = vi.stubGlobal('__TAURI_INTERNALS__', {});
    try {
      const { rdpLaunch } = await import('@/lib/backend/api');
      let fail!: (reason: string) => void;
      invoke.mockReset();
      invoke.mockReturnValueOnce(new Promise<void>((_, reject) => { fail = reject; }))
        .mockResolvedValueOnce('windows');
      const first = rdpLaunch(input.id);
      const second = rdpLaunch(input.id);
      expect(first).toBe(second);
      const failure = expect(first).rejects.toBe('RDP_LAUNCH_DENIED');
      fail('RDP_LAUNCH_DENIED');
      await failure;
      await expect(rdpLaunch(input.id)).resolves.toBe('windows');
      expect(invoke.mock.calls).toEqual([
        ['rdp_launch', { id: input.id }],
        ['rdp_launch', { id: input.id }],
      ]);
    } finally {
      browser.unstubAllGlobals();
    }
  });
});
