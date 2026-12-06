import { flushPromises, mount } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import ConnectionsPage from "@/components/ConnectionsPage.vue";
import TerminalView from "@/components/TerminalView.vue";
const terminalWrite = vi.hoisted(() => vi.fn());
vi.mock("@/components/TerminalView.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return { default: defineComponent({ name: "TerminalView", props: ["output", "disabled"], emits: ["data", "paste", "resize"], setup(_, { expose }) { expose({ write: terminalWrite, focus: () => {}, activate: () => {}, eraseLast: () => {}, ready: async () => true }); return () => h("div", { "data-test": "terminal", tabindex: 0 }); } }) };
});
async function typeLine(wrapper: any, text: string) { const t = wrapper.getComponent(TerminalView); t.vm.$emit("data", text); await wrapper.vm.$nextTick(); t.vm.$emit("data", "\r"); await flushPromises(); }


const backend = vi.hoisted(() => ({
  connectionList: vi.fn(), connectionSave: vi.fn(), connectionCopy: vi.fn(), connectionDelete: vi.fn(), groupList: vi.fn(), groupSave: vi.fn(), sshOpen: vi.fn(), sshCancel: vi.fn(),
  groupDelete: vi.fn(),
  sessionRead: vi.fn(), sessionSubmit: vi.fn(), sessionClose: vi.fn(), sessionWrite: vi.fn(), sessionResize: vi.fn(),
  serverOverview: vi.fn(), serverOverviewCancel: vi.fn(),
  sshPasswordState: vi.fn(), sshPasswordDecision: vi.fn(),
  sshKeySaved: vi.fn(), sshKeySave: vi.fn(), sshKeyDelete: vi.fn(), sshKeyOperationStatus: vi.fn(),
  remoteRealpath:vi.fn(),remoteList:vi.fn(),remoteStat:vi.fn(),remoteRead:vi.fn(),remotePrepare:vi.fn(),remoteConfirm:vi.fn(),remoteCommit:vi.fn(),remoteCancel:vi.fn(),
  savedCommandList:vi.fn(),savedCommandSave:vi.fn(),savedCommandDelete:vi.fn(),sessionRunSaved:vi.fn(),
  rdpSupported: vi.fn(), rdpList: vi.fn(), rdpSave: vi.fn(), rdpDelete: vi.fn(), rdpLaunch: vi.fn(),
  rdpMode: vi.fn(), rdpConnect: vi.fn(), rdpConfirm: vi.fn(), rdpLogin: vi.fn(), rdpDisconnect: vi.fn(),
  rdpRemoveCredentials: vi.fn(), rdpInput: vi.fn(), rdpRefresh: vi.fn(),
}));
vi.mock("@/lib/backend/api", () => backend);

const profile = { id: "c1", name: "服务器", host: "example.org", port: 22, username: "root", authentication: "password", groupId: null, notes: "", production: false, alwaysConfirm: true, version: 0 };

describe("连接管理", () => {
  beforeEach(() => {
    localStorage.clear();
    Object.defineProperty(window, 'innerWidth', { value: 1280, configurable: true });
    vi.resetAllMocks();
    terminalWrite.mockReset();
    backend.connectionList.mockResolvedValue([profile]);
    backend.groupList.mockResolvedValue([]);
    backend.rdpSupported.mockResolvedValue(false);
    backend.rdpMode.mockResolvedValue('unsupported');
    backend.rdpList.mockResolvedValue([]);
    backend.sessionRead.mockResolvedValue({ output: "", closed: false });
    backend.sessionClose.mockResolvedValue(undefined);
    backend.sessionWrite.mockResolvedValue(undefined); backend.sessionResize.mockResolvedValue(undefined);
    backend.sshCancel.mockResolvedValue(undefined);
    backend.sshPasswordState.mockResolvedValue("missing");
    backend.sshPasswordDecision.mockResolvedValue(undefined);
    backend.sshKeySaved.mockResolvedValue(false); backend.sshKeySave.mockResolvedValue(undefined); backend.sshKeyDelete.mockResolvedValue(undefined);
    backend.serverOverview.mockRejectedValue("不可用");
    backend.serverOverviewCancel.mockResolvedValue(undefined);
    backend.remoteRealpath.mockResolvedValue('/root');backend.remoteList.mockResolvedValue([]);backend.remoteCancel.mockResolvedValue(undefined);backend.savedCommandList.mockResolvedValue([]);
  });

  async function manualPasswordConnect(wrapper: ReturnType<typeof mount>, secret: string) {
    await wrapper.get("[data-test=password]").setValue(secret);
    await wrapper.get("[data-test=start-connect]").trigger("click");
    await flushPromises();
  }

  it('不支持远程桌面的宿主沿用 SSH 表单，也不请求 RDP 资料', async () => {
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get('[data-test=new]').trigger('click');
    expect(wrapper.find('[data-test=connection-type]').exists()).toBe(false);
    expect(wrapper.get('[data-test=username]').isVisible()).toBe(true);
    expect(backend.rdpList).not.toHaveBeenCalled();
    wrapper.unmount();
  });

  it('创建、编辑和删除本机 RDP 资料，保存失败时保留输入', async () => {
    const saved = { id: 'rdp-1', name: '工作站', host: 'pc.example.org', port: 3389 };
    backend.rdpSupported.mockResolvedValue(true);
    backend.rdpMode.mockResolvedValue('external');
    backend.rdpList.mockResolvedValueOnce([]).mockResolvedValueOnce([saved])
      .mockResolvedValueOnce([{ ...saved, port: 3390 }]).mockResolvedValueOnce([]);
    backend.rdpSave.mockRejectedValueOnce('RDP_INVALID_HOST').mockResolvedValueOnce(saved)
      .mockResolvedValueOnce({ ...saved, port: 3390 });
    const wrapper = mount(ConnectionsPage, { attachTo: document.body });
    try {
      await flushPromises();
      const opener = wrapper.get<HTMLButtonElement>('[data-test=new]');
      opener.element.focus();
      await opener.trigger('click');
      expect(wrapper.get<HTMLSelectElement>('[data-test=connection-type]').element.value).toBe('ssh');
      await wrapper.get('[data-test=connection-type]').setValue('rdp');
      expect(wrapper.find('[data-test=username]').exists()).toBe(false);
      expect(wrapper.get<HTMLInputElement>('[data-test=rdp-port]').element.value).toBe('3389');
      await wrapper.get('[data-test=rdp-name]').setValue(saved.name);
      await wrapper.get('[data-test=rdp-host]').setValue('http://invalid');
      await wrapper.get('[data-test=rdp-form]').trigger('submit');
      await flushPromises();
      expect(wrapper.get('[data-test=rdp-editor-error]').text()).toContain('主机');
      expect(wrapper.get<HTMLInputElement>('[data-test=rdp-host]').element.value).toBe('http://invalid');
      await wrapper.get('[data-test=rdp-host]').setValue(saved.host);
      await wrapper.get('[data-test=rdp-port]').setValue('');
      await wrapper.get('[data-test=rdp-form]').trigger('submit');
      await flushPromises();
      expect(backend.rdpSave).toHaveBeenLastCalledWith({ ...saved, id: expect.any(String) });
      expect(wrapper.get('[data-test=rdp-row]').text()).toContain('RDP');
      expect(document.activeElement).toBe(opener.element);

      await wrapper.get('[data-test=rdp-edit]').trigger('click');
      await wrapper.get('[data-test=rdp-port]').setValue(3390);
      await wrapper.get('[data-test=rdp-form]').trigger('submit');
      await flushPromises();
      expect(backend.rdpSave).toHaveBeenLastCalledWith({ ...saved, port: 3390 });
      expect(wrapper.get('[data-test=rdp-row]').text()).toContain(':3390');
      await wrapper.get('[data-test=rdp-delete]').trigger('click');
      await wrapper.get('[data-test=rdp-delete-dialog]').trigger('keydown', { key: 'Escape' });
      expect(backend.rdpDelete).not.toHaveBeenCalled();
      expect(wrapper.find('[data-test=rdp-delete-dialog]').exists()).toBe(false);
      await wrapper.get('[data-test=rdp-delete]').trigger('click');
      await wrapper.get('[data-test=rdp-confirm-delete]').trigger('click');
      await flushPromises();
      expect(backend.rdpDelete).toHaveBeenCalledWith(saved.id);
      expect(wrapper.find('[data-test=rdp-row]').exists()).toBe(false);
    } finally {
      wrapper.unmount();
    }
  });

  it('SSH 会话继续运行，等待 Windows 客户端启动时忽略重复连接', async () => {
    backend.rdpSupported.mockResolvedValue(true);
    backend.rdpMode.mockResolvedValue('external');
    backend.rdpList.mockResolvedValue([{ id: 'rdp-1', name: '工作站', host: 'pc.example.org', port: 3389 }]);
    backend.sshOpen.mockResolvedValueOnce({ status: 'connected', sessionId: 's1' });
    let complete!: (client: 'windows') => void;
    backend.rdpLaunch.mockReturnValueOnce(new Promise<'windows'>(resolve => { complete = resolve; }));
    const wrapper = mount(ConnectionsPage);
    try {
      await flushPromises();
      await wrapper.get('[data-test=connect]').trigger('click');
      await manualPasswordConnect(wrapper, 'temporary');
      const row = wrapper.get('[data-test=rdp-row]');
      await row.trigger('dblclick');
      await row.trigger('dblclick');
      expect(backend.rdpLaunch).toHaveBeenCalledExactlyOnceWith('rdp-1');
      expect(wrapper.get<HTMLButtonElement>('[data-test=rdp-connect]').element.disabled).toBe(true);
      expect(wrapper.find('[data-test=terminal]').exists()).toBe(true);
      expect(backend.sessionClose).not.toHaveBeenCalled();
      complete('windows');
      await flushPromises();
      expect(wrapper.get('[data-test=rdp-launch-status]').text()).toContain('已打开 Windows 远程桌面客户端');
      backend.rdpLaunch.mockRejectedValueOnce('RDP_CLIENT_MISSING');
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      await flushPromises();
      expect(wrapper.get('[data-test=rdp-list-error]').text()).toContain('未找到 Windows 远程桌面客户端');
      expect(wrapper.get<HTMLButtonElement>('[data-test=rdp-connect]').element.disabled).toBe(false);
    } finally {
      wrapper.unmount();
    }
  });

  it('macOS 内置标签页可确认或取消证书，重复连接聚焦已有标签，SSH 继续运行', async () => {
    const saved = { id: 'rdp-mac', name: '工作站', host: 'pc.example.org', port: 3390 };
    backend.rdpMode.mockResolvedValue('embedded');
    backend.rdpList.mockResolvedValue([saved]);
    backend.sshOpen.mockResolvedValueOnce({ status: 'connected', sessionId: 's1' });
    backend.rdpConnect.mockResolvedValueOnce({ sessionId: 'r1', reused: false })
      .mockResolvedValueOnce({ sessionId: 'r2', reused: false });
    backend.rdpDisconnect.mockResolvedValue(undefined);
    backend.rdpConfirm.mockResolvedValue(undefined);
    backend.rdpLogin.mockResolvedValue(undefined);
    const wrapper = mount(ConnectionsPage);
    try {
      await flushPromises();
      await wrapper.get('[data-test=connect]').trigger('click');
      await manualPasswordConnect(wrapper, 'temporary');
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      await flushPromises();
      expect(backend.rdpConnect).toHaveBeenCalledExactlyOnceWith(saved.id, expect.any(Object));
      expect(wrapper.get('[data-test=rdp-tab]').attributes('aria-selected')).toBe('true');
      await wrapper.get('[data-test=session-tab]').trigger('click');
      await flushPromises();
      expect(wrapper.get('[data-test=terminal]').isVisible()).toBe(true);
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      expect(backend.rdpConnect).toHaveBeenCalledTimes(1);
      expect(wrapper.get('[data-test=rdp-tab]').attributes('aria-selected')).toBe('true');

      const certificate = { type: 'certificate', target: 'pc.example.org:3390', reason: 'unknownIssuer', fingerprint: 'ab' };
      const first = backend.rdpConnect.mock.calls[0]![1];
      first.status({ ...certificate, sessionId: 'r1' });
      await flushPromises();
      expect(wrapper.get('[data-test=rdp-certificate]').text()).toContain('pc.example.org:3390');
      await wrapper.get('[data-test=rdp-reject]').trigger('click');
      await flushPromises();
      expect(backend.rdpConfirm).toHaveBeenCalledWith('r1', 'ab', false);
      first.status({ type: 'failed', sessionId: 'r1', code: 'RDP_CERTIFICATE_INVALID' });
      await flushPromises();
      await wrapper.get('[data-test=rdp-retry]').trigger('click');
      await flushPromises();
      first.status({ type: 'connected', sessionId: 'r1' });
      const second = backend.rdpConnect.mock.calls[1]![1];
      second.status({ ...certificate, sessionId: 'r2' });
      await flushPromises();
      await wrapper.get('[data-test=rdp-accept]').trigger('click');
      expect(backend.rdpConfirm).toHaveBeenLastCalledWith('r2', 'ab', true);
      second.status({ type: 'login', sessionId: 'r2' });
      await flushPromises();
      await wrapper.get('[data-test=rdp-username]').setValue('domain\\user');
      await wrapper.get('[data-test=rdp-password]').setValue('temporary');
      await wrapper.get('[data-test=rdp-login]').trigger('submit');
      await flushPromises();
      expect(backend.rdpLogin).toHaveBeenCalledWith('r2', { username: 'domain\\user', password: 'temporary', save: false });
      second.status({ type: 'connected', sessionId: 'r2' });
      second.streamError();
      await flushPromises();
      expect(wrapper.get('[data-test=rdp-retry]').isVisible()).toBe(true);
      expect(wrapper.text()).toContain('远程桌面画面或输入连接中断');
      await wrapper.get('[data-test=rdp-close]').trigger('click');
      await flushPromises();
      expect(backend.rdpDisconnect).toHaveBeenCalledWith('r2');
      expect(wrapper.find('[data-test=rdp-tab]').exists()).toBe(false);
      expect(backend.rdpLaunch).not.toHaveBeenCalled();
      expect(backend.sessionClose).not.toHaveBeenCalled();
    } finally {
      wrapper.unmount();
    }
  });

  it('等待连接返回后再关闭 RDP 标签，断开失败时保留后端状态订阅', async () => {
    backend.rdpMode.mockResolvedValue('embedded');
    backend.rdpList.mockResolvedValue([{ id: 'rdp-mac', name: '工作站', host: 'pc.example.org', port: 3390 }]);
    let complete!: (start: { sessionId: string; reused: boolean }) => void;
    backend.rdpConnect.mockReturnValueOnce(new Promise(resolve => { complete = resolve; }));
    backend.rdpDisconnect.mockRejectedValueOnce('RDP_CONNECT_TIMEOUT').mockResolvedValueOnce(undefined);
    const wrapper = mount(ConnectionsPage);
    try {
      await flushPromises();
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      await wrapper.get('[data-test=rdp-close]').trigger('click');
      expect(wrapper.find('[data-test=rdp-tab]').exists()).toBe(true);
      expect(wrapper.get<HTMLButtonElement>('[data-test=rdp-close]').element.disabled).toBe(true);
      complete({ sessionId: 'r1', reused: false });
      await flushPromises();
      expect(backend.rdpDisconnect).toHaveBeenCalledExactlyOnceWith('r1');
      backend.rdpConnect.mock.calls[0]![1].status({ type: 'login', sessionId: 'r1' });
      await flushPromises();
      expect(wrapper.find('[data-test=rdp-login]').exists()).toBe(true);
      await wrapper.get('[data-test=rdp-close]').trigger('click');
      await flushPromises();
      expect(wrapper.find('[data-test=rdp-tab]').exists()).toBe(false);
    } finally {
      wrapper.unmount();
    }
  });

  it('已连接的目标端口变更后，发起连接时提示先断开旧会话', async () => {
    const profile = { id: 'rdp-mac', name: '工作站', host: 'pc.example.org', port: 3390 };
    backend.rdpMode.mockResolvedValue('embedded');
    backend.rdpList.mockResolvedValueOnce([profile]).mockResolvedValue([{ ...profile, port: 3391 }]);
    backend.rdpConnect.mockResolvedValue({ sessionId: 'r1', reused: false });
    backend.rdpDisconnect.mockResolvedValue(undefined);
    const wrapper = mount(ConnectionsPage);
    try {
      await flushPromises();
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      await flushPromises();
      await wrapper.get('[data-test=session-tab]').trigger('click');
      await flushPromises();
      await wrapper.get('[data-test=rdp-connect]').trigger('click');
      expect(wrapper.get('[data-test=rdp-tab]').attributes('aria-selected')).toBe('false');
      expect(wrapper.text()).toContain('请先断开现有远程桌面会话');
      expect(backend.rdpConnect).toHaveBeenCalledTimes(1);
    } finally {
      wrapper.unmount();
    }
  });

  it("首次认证成功后只用令牌确认保存，重新打开会话时自动使用已存密码", async () => {
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s1", passwordSaveToken: "first-token" });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    await manualPasswordConnect(wrapper, "temporary");
    expect(wrapper.find("[data-test=password]").exists()).toBe(false);
    expect(backend.sshPasswordDecision).not.toHaveBeenCalled();
    await wrapper.get("[data-test=save-password]").trigger("click");
    await flushPromises();
    expect(backend.sshPasswordDecision).toHaveBeenCalledWith("first-token", expect.any(String), true);
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    wrapper.unmount();

    backend.sshPasswordState.mockResolvedValueOnce("available");
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s2" });
    const next = mount(ConnectionsPage);
    await flushPromises();
    await next.get("[data-test=connect]").trigger("click");
    await flushPromises();
    expect(backend.sshOpen).toHaveBeenLastCalledWith("c1", null, expect.any(String), undefined, null, null, false, true);
    expect(next.find("[data-test=password]").exists()).toBe(false);
    expect(next.find("[data-test=password-save-dialog]").exists()).toBe(false);
    next.unmount();
  });

  it("关闭密码保存提示只放弃保存，之后仍可手动连接", async () => {
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s1", passwordSaveToken: "decline-token" });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await manualPasswordConnect(wrapper, "temporary");
    await wrapper.get("[data-test=password-save-dialog]").trigger("keydown", { key: "Escape" });
    await flushPromises();
    expect(backend.sshPasswordDecision).toHaveBeenCalledWith("decline-token", expect.any(String), false);
    expect(backend.sessionClose).not.toHaveBeenCalled();
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    wrapper.unmount();

    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s2" });
    const next = mount(ConnectionsPage);
    await flushPromises();
    await next.get("[data-test=connect]").trigger("click");
    await manualPasswordConnect(next, "temporary");
    expect(next.find("[data-test=password-save-dialog]").exists()).toBe(false);
    next.unmount();
  });

  it("保存的密码仍需等待首次主机指纹确认", async () => {
    backend.sshPasswordState.mockResolvedValueOnce("available");
    backend.sshOpen
      .mockResolvedValueOnce({ status: "host_key_confirmation", host: "example.org", port: 22, algorithm: "ssh-ed25519", fingerprint: "SHA256:test" })
      .mockResolvedValueOnce({ status: "connected", sessionId: "s1" });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await flushPromises();
    expect(wrapper.text()).toContain("SHA256:test");
    expect(backend.sshOpen).toHaveBeenCalledTimes(1);
    expect(wrapper.find("[data-test=password]").exists()).toBe(false);
    const confirm = wrapper.get('[aria-labelledby=connect-title]').findAll('button').find(button => button.text() === '接受并连接');
    await confirm!.trigger("click");
    await flushPromises();
    expect(backend.sshOpen).toHaveBeenLastCalledWith("c1", null, expect.any(String), "SHA256:test", null, null, false, true);
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    wrapper.unmount();
  });

  it("取消密码连接后忽略迟到的已保存状态", async () => {
    let finish!: (state: 'available') => void;
    backend.sshPasswordState.mockReturnValueOnce(new Promise(resolve => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get(".modal-backdrop").trigger("keydown", { key: "Escape" });
    finish("available");
    await flushPromises();
    expect(backend.sshOpen).not.toHaveBeenCalled();
    expect(wrapper.find("[data-test=password]").exists()).toBe(false);
    wrapper.unmount();
  });

  it("已保存密码被拒绝后提供手动输入且不自动重试", async () => {
    backend.sshPasswordState.mockResolvedValueOnce("available");
    backend.sshOpen.mockRejectedValueOnce("SSH_SAVED_PASSWORD_REJECTED");
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await flushPromises();
    expect(backend.sshOpen).toHaveBeenCalledTimes(1);
    expect(wrapper.text()).toContain("服务器拒绝了已保存的密码");
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s1", passwordSaveToken: "replacement" });
    await manualPasswordConnect(wrapper, "replacement-password");
    expect(backend.sshOpen).toHaveBeenLastCalledWith("c1", "replacement-password", expect.any(String), undefined, null, null, false, false);
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(true);
    wrapper.unmount();
  });

  it("系统凭据不可用时可以手输，保存失败时保留当前会话", async () => {
    backend.sshPasswordState.mockResolvedValueOnce("unavailable");
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s1", passwordSaveToken: "save-failure" });
    backend.sshPasswordDecision.mockRejectedValueOnce("store failure");
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await flushPromises();
    expect(backend.sshOpen).not.toHaveBeenCalled();
    expect(wrapper.text()).toContain("已保存的密码不可用");
    await manualPasswordConnect(wrapper, "temporary");
    await wrapper.get("[data-test=save-password]").trigger("click");
    await flushPromises();
    expect(wrapper.text()).toContain("未能保存 SSH 密码");
    expect(backend.sessionClose).not.toHaveBeenCalled();
    expect(wrapper.find("[data-test=password-save-dialog]").exists()).toBe(false);
    wrapper.unmount();
  });

  it('连接工作台按连接侧栏、终端、文件夹和命令侧栏组织', async () => {
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    expect(wrapper.find('[data-test=connection-workspace-layout]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="连接管理"]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="SSH 会话"]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="服务器文件夹"]').exists()).toBe(true);
    expect(wrapper.find('[aria-label="右侧命令管理"]').exists()).toBe(true);
    wrapper.unmount();
  });

  it('面板收起状态可恢复且不取消会话', async () => {
    localStorage.clear();
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    await wrapper.get('[data-test=toggle-command-sidebar]').trigger('click');
    expect(localStorage.getItem('coshell.panel.commands')).toBe('collapsed');
    expect(wrapper.get('[aria-label="右侧命令管理"]').text()).toContain('展开');
    expect(wrapper.find('[aria-label="SSH 会话"]').exists()).toBe(true);
    await wrapper.get('[data-test=toggle-command-sidebar]').trigger('click');
    expect(localStorage.getItem('coshell.panel.commands')).toBe('open');
    wrapper.unmount();
  });

  it('未连接也常驻三列，连接列表和命令分别处于左右侧栏', async () => {
    const wrapper = mount(ConnectionsPage); await flushPromises();
    const layout = wrapper.get('[data-test=connection-workspace-layout]');
    expect(layout.element.contains(wrapper.get('[data-test=connect]').element)).toBe(true);
    expect(wrapper.get('[data-test=connect]').element.closest('.workbench-left')).not.toBeNull();
    expect(wrapper.get('[aria-label="右侧命令管理"]').element.parentElement).toBe(layout.element);
    expect(wrapper.find('[aria-label="服务器文件夹"]').exists()).toBe(true);
    expect(wrapper.find('.workspace-heading').exists()).toBe(false);
    expect(wrapper.find('.resource-tabs').exists()).toBe(false);
    wrapper.unmount();
  });

  it('顶栏新建命令使用右侧唯一实例，收起再展开保留草稿', async () => {
    const wrapper = mount(ConnectionsPage); await flushPromises();
    (wrapper.vm as unknown as {createCommand: () => void}).createCommand(); await flushPromises();
    const input = wrapper.get('[data-test=command-name]');
    await input.setValue('未保存的命令');
    const editor = input.element;
    await wrapper.get('[data-test=toggle-command-sidebar]').trigger('click');
    await wrapper.get('[data-test=toggle-command-sidebar]').trigger('click');
    expect(wrapper.get('[data-test=command-name]').element).toBe(editor);
    expect((editor as HTMLInputElement).value).toBe('未保存的命令');
    (wrapper.vm as unknown as {createCommand: () => void}).createCommand(); await flushPromises();
    expect((wrapper.get('[data-test=command-name]').element as HTMLInputElement).value).toBe('未保存的命令');
    expect(backend.savedCommandSave).not.toHaveBeenCalled();
    wrapper.unmount();
  });

  it('双击保存命令绑定版本独立执行，确认前不执行',async()=>{
    backend.connectionList.mockResolvedValue([{...profile,production:true}]);
    backend.sshOpen.mockResolvedValue({status:'connected',sessionId:'s1'});
    backend.savedCommandList.mockResolvedValue([{id:'cmd',name:'查看日志',content:'tail /var/log/test',category:'默认分类',version:3}]);
    backend.sessionRunSaved.mockResolvedValueOnce({status:'confirmation_required',token:'permit',risk:'unknown',categories:[]}).mockResolvedValueOnce({status:'sent',output:'done\n'});
    const wrapper=mount(ConnectionsPage);await flushPromises();await wrapper.get('[data-test=connect]').trigger('click');await wrapper.get('[data-test=password]').setValue('secret');await wrapper.get('[data-test=start-connect]').trigger('click');await flushPromises();
    await flushPromises();await wrapper.get('[data-test=command-item]').trigger('dblclick');await flushPromises();
    expect(backend.sessionRunSaved).toHaveBeenLastCalledWith('s1','cmd',3,undefined);expect(backend.sessionWrite).not.toHaveBeenCalled();expect(backend.sessionSubmit).not.toHaveBeenCalled();
    const dialog=wrapper.get('[aria-label=确认保存命令]');expect(dialog.text()).toContain('tail /var/log/test');await dialog.findAll('button').find(b=>b.text()==='确认执行')!.trigger('click');await flushPromises();expect(backend.sessionRunSaved).toHaveBeenLastCalledWith('s1','cmd',3,'permit');expect(terminalWrite).toHaveBeenCalledWith(expect.stringContaining('done'));wrapper.unmount();
  });

  it('删除已保存私钥期间无法取消连接对话框', async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, authentication: 'private_key' }]); backend.sshKeySaved.mockResolvedValue(true);
    let done!: () => void; backend.sshKeyDelete.mockReturnValue(new Promise<void>(resolve => { done = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await flushPromises();
    const dialog = wrapper.get('[role=dialog]');
    await dialog.findAll('button').find(b => b.text().includes('删除已保存私钥'))!.trigger('click');
    await dialog.trigger('keydown', { key: 'Escape' }); await flushPromises();
    expect(wrapper.find('[role=dialog]').exists()).toBe(true);
    done(); await flushPromises(); wrapper.unmount();
  });

  it('保存私钥进行中不能关闭其标签', async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, authentication: 'private_key' }]);
    let done!: () => void; backend.sshKeySave.mockReturnValue(new Promise<void>(resolve => { done = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await flushPromises(); await wrapper.get('[data-test=private-key]').setValue('temporary'); await wrapper.get('[data-test=save-key]').setValue(true);
    await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    await wrapper.get('[data-test=session-tab]').trigger('contextmenu'); await wrapper.get('[data-test=close-tab]').trigger('click'); await flushPromises();
    expect(wrapper.find('[data-test=private-key]').exists()).toBe(true);
    done(); await flushPromises(); wrapper.unmount();
  });

  it('复制会话需要重新认证，不同标签的按键只发送到当前会话', async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValueOnce({ status: 'connected', sessionId: 's1' }).mockResolvedValueOnce({ status: 'connected', sessionId: 's2' });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('first'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    await wrapper.get('[data-test=session-tab]').trigger('contextmenu'); await wrapper.get('[data-test=duplicate-tab]').trigger('click'); await flushPromises();
    const dialogs = wrapper.findAll('[data-test=password]'); expect(dialogs).toHaveLength(1); expect((dialogs[0]!.element as HTMLInputElement).value).toBe('');
    await dialogs[0]!.setValue('second'); await wrapper.findAll('[data-test=start-connect]')[0]!.trigger('click'); await flushPromises();
    const terminals = wrapper.findAllComponents(TerminalView); expect(terminals).toHaveLength(2);
    terminals[1]!.vm.$emit('data', 'b'); await flushPromises(); expect(backend.sessionWrite).toHaveBeenLastCalledWith('s2', 'b');
    await wrapper.findAll('[data-test=session-tab]')[0]!.trigger('click'); terminals[0]!.vm.$emit('data', 'a'); await flushPromises();
    expect(backend.sessionWrite).toHaveBeenLastCalledWith('s1', 'a'); wrapper.unmount();
  });

  it("普通会话按顺序发送终端按键，多行粘贴取消时不发送", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    let finish!: () => void;
    backend.sessionWrite.mockReturnValueOnce(new Promise<void>((resolve) => { finish = resolve; })).mockResolvedValue(undefined);
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    const terminal = wrapper.getComponent(TerminalView);
    terminal.vm.$emit('data', 'a'); terminal.vm.$emit('data', '\t'); await flushPromises();
    expect(backend.sessionWrite).toHaveBeenCalledTimes(1);
    finish(); await flushPromises(); expect(backend.sessionWrite).toHaveBeenNthCalledWith(2, 's1', '\t');
    terminal.vm.$emit('paste', 'one\ntwo'); await flushPromises();
    expect(wrapper.find('[aria-label="确认多行粘贴"]').exists()).toBe(true);
    await wrapper.get('[aria-label="确认多行粘贴"] button').trigger('click'); await flushPromises();
    expect(backend.sessionWrite).toHaveBeenCalledTimes(2); wrapper.unmount();
  });

  it("收到输出后立即继续读取，不对每个输出块等待 300 毫秒", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionRead.mockResolvedValueOnce({ output: "first", closed: false }).mockReturnValue(new Promise(() => {}));
    const timer = vi.spyOn(globalThis, 'setTimeout');
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    expect(backend.sessionRead).toHaveBeenCalledTimes(2);
    expect(timer.mock.calls.some(([, delay]) => delay === 300)).toBe(false);
    wrapper.unmount(); timer.mockRestore();
  });

  it("生产命令完成后先显示输出再显示提示符，并正确处理换行", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, production: true }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockResolvedValue({ status: "sent" });
    backend.sessionRead.mockResolvedValueOnce({ output: "one\ntwo\n", closed: false });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    terminalWrite.mockClear(); await typeLine(wrapper, 'pwd');
    const writes = terminalWrite.mock.calls.map(([value]) => value).join('');
    expect(writes).toContain('one\r\ntwo\r\n');
    expect(writes.indexOf('one')).toBeLessThan(writes.lastIndexOf('$ '));
    wrapper.unmount();
  });

  it("输入失败后丢弃排队按键，resize 顺序合并为最新尺寸", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    let fail!: (reason: string) => void; let resized!: () => void;
    backend.sessionWrite.mockReturnValueOnce(new Promise<void>((_, reject) => { fail = reject; }));
    backend.sessionResize.mockReturnValueOnce(new Promise<void>((resolve) => { resized = resolve; })).mockResolvedValue(undefined);
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    const terminal = wrapper.getComponent(TerminalView);
    terminal.vm.$emit('resize', 80, 24); terminal.vm.$emit('resize', 90, 25); terminal.vm.$emit('resize', 100, 30);
    await flushPromises(); expect(backend.sessionResize).toHaveBeenCalledTimes(1);
    resized(); await flushPromises(); expect(backend.sessionResize).toHaveBeenNthCalledWith(2, 's1', 100, 30);
    terminal.vm.$emit('data', 'a'); terminal.vm.$emit('data', 'b'); await flushPromises();
    fail('发送结果未知'); await flushPromises();
    expect(backend.sessionWrite).toHaveBeenCalledTimes(1);
    expect(terminal.props('disabled')).toBe(true); wrapper.unmount();
  });

  it("关闭旧会话会丢弃待确认粘贴，不向新会话发送", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValueOnce({ status: 'connected', sessionId: 's1' }).mockResolvedValueOnce({ status: 'connected', sessionId: 's2' });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    wrapper.getComponent(TerminalView).vm.$emit('paste', 'one\ntwo'); await flushPromises();
    await wrapper.get('.terminal-heading button').trigger('click'); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    expect(wrapper.find('[aria-label="确认多行粘贴"]').exists()).toBe(false);
    expect(backend.sessionWrite).not.toHaveBeenCalled(); wrapper.unmount();
  });

  it("输入发送失败导致断线时关闭粘贴确认", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    let fail!: (reason: string) => void;
    backend.sessionWrite.mockReturnValueOnce(new Promise<void>((_, reject) => { fail = reject; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    const terminal = wrapper.getComponent(TerminalView); terminal.vm.$emit('data', 'a'); await flushPromises();
    terminal.vm.$emit('paste', 'one\ntwo'); await flushPromises(); expect(wrapper.find('[aria-label="确认多行粘贴"]').exists()).toBe(true);
    fail('发送结果未知'); await flushPromises(); expect(wrapper.find('[aria-label="确认多行粘贴"]').exists()).toBe(false); wrapper.unmount();
  });

  it("卸载后不发送队列中剩余的按键", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    let finish!: () => void;
    backend.sessionWrite.mockReturnValueOnce(new Promise<void>((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    wrapper.getComponent(TerminalView).vm.$emit('data', 'a'); wrapper.getComponent(TerminalView).vm.$emit('data', 'b'); await flushPromises();
    wrapper.unmount(); finish(); await flushPromises(); expect(backend.sessionWrite).toHaveBeenCalledTimes(1);
  });

  it("输入积压超过上限时停止后续发送", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    let finish!: () => void; backend.sessionWrite.mockReturnValueOnce(new Promise<void>((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await wrapper.get('[data-test=password]').setValue('secret'); await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    const terminal = wrapper.getComponent(TerminalView); terminal.vm.$emit('data', 'a'); await flushPromises();
    terminal.vm.$emit('data', 'x'.repeat(65536)); await flushPromises();
    expect(wrapper.text()).toContain('输入积压过多'); finish(); await flushPromises();
    expect(backend.sessionWrite).toHaveBeenCalledTimes(1); expect(terminal.props('disabled')).toBe(true); wrapper.unmount();
  });

  it("展示真实指标中的零值、缺失原因，并在断线后标记非实时", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.serverOverview.mockResolvedValue({ connectionId: "c1", collectedAt: "2026-11-11T00:00:00Z", online: true, hostname: "host", operatingSystem: "Linux", kernel: null, architecture: null, bootTime: null, uptime: { value: 0, unit: "s", unavailableReason: null }, cpuUsage: { value: null, unit: "%", unavailableReason: "权限不足" }, logicalCores: null, memoryTotal: null, memoryUsed: null, load: null, diskTotal: null, diskUsed: null, swapTotal: null, swapUsed: null });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    expect(wrapper.get("[aria-label='服务器概览']").text()).toContain("0 s");
    expect(wrapper.get("[aria-label='服务器概览']").text()).toContain("权限不足");
    expect(backend.serverOverview).toHaveBeenCalledWith("s1", expect.any(String));
    wrapper.unmount();
  });

  it("切换或关闭会话时取消采集并忽略迟到结果", async () => {
    let finish!: (value: unknown) => void;
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.serverOverview.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await wrapper.get(".terminal-heading button").trigger("click"); await flushPromises();
    expect(backend.serverOverviewCancel).toHaveBeenCalledWith("s1", expect.any(String));
    finish({ connectionId: "c1", hostname: "迟到主机" }); await flushPromises();
    expect(wrapper.get("[aria-label='服务器概览']").text()).not.toContain("迟到主机"); wrapper.unmount();
  });

  it("定时刷新保持单次采集，过期数据标记陈旧并在关闭时取消", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    const snapshot = { connectionId: "c1", collectedAt: "2026-11-11T00:00:00Z", online: true, hostname: "host", operatingSystem: "Linux", kernel: null, architecture: null, bootTime: null, uptime: null, cpuUsage: null, logicalCores: null, memoryTotal: null, memoryUsed: null, load: null, diskTotal: null, diskUsed: null, swapTotal: null, swapUsed: null };
    backend.serverOverview.mockResolvedValueOnce(snapshot).mockReturnValue(new Promise(() => {}));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    vi.useFakeTimers({ toFake: ["Date", "setInterval", "clearInterval"] });
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(backend.serverOverview).toHaveBeenCalledTimes(2);
    expect(wrapper.get("[aria-label='服务器概览']").text()).toContain("数据已过期");
    await wrapper.get(".terminal-heading button").trigger("click"); await flushPromises();
    expect(backend.serverOverviewCancel).toHaveBeenCalledWith("s1", expect.any(String));
    await vi.advanceTimersByTimeAsync(30_000);
    expect(backend.serverOverview).toHaveBeenCalledTimes(2);
    wrapper.unmount(); vi.useRealTimers();
  });

  it("连接编辑弹窗捕获键盘焦点，Esc 关闭后返回触发按钮", async () => {
    const wrapper = mount(ConnectionsPage, { attachTo: document.body }); await flushPromises();
    const trigger = wrapper.get<HTMLButtonElement>("[data-test=new]"); trigger.element.focus();
    await trigger.trigger("click"); await flushPromises();
    const dialog = wrapper.get("[role=dialog]");
    expect(dialog.element.contains(document.activeElement)).toBe(true);
    const controls = dialog.element.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled)");
    controls[controls.length - 1]!.focus();
    await wrapper.get(".modal-backdrop").trigger("keydown", { key: "Tab" });
    expect(document.activeElement).toBe(controls[0]);
    await wrapper.get(".modal-backdrop").trigger("keydown", { key: "Escape" }); await flushPromises();
    expect(wrapper.find("[role=dialog]").exists()).toBe(false);
    expect(document.activeElement).toBe(trigger.element);
    wrapper.unmount();
  });

  it("命令确认接管焦点，Esc 取消并返回命令输入", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockResolvedValue({ status: "confirmation_required", token: "token", risk: "dangerous", categories: [] });
    const wrapper = mount(ConnectionsPage, { attachTo: document.body }); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    const input = wrapper.get<HTMLElement>("[data-test=terminal]"); input.element.focus(); await typeLine(wrapper, "rm -rf /tmp/x");
    const dialog = wrapper.get("[aria-label='确认命令']"); expect(dialog.element.contains(document.activeElement)).toBe(true);
    await dialog.trigger("keydown", { key: "Escape" }); await flushPromises();
    expect(wrapper.find("[aria-label='确认命令']").exists()).toBe(false); expect(document.activeElement).toBe(input.element);
    expect(backend.sessionSubmit).toHaveBeenCalledTimes(1); wrapper.unmount();
  });

  it("确认请求进行时不能取消，并阻止焦点离开确认区域", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    let finish!: (value: { status: "sent" }) => void;
    backend.sessionSubmit.mockResolvedValueOnce({ status: "confirmation_required", token: "token", risk: "dangerous", categories: [] }).mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage, { attachTo: document.body }); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await typeLine(wrapper, "rm -rf /tmp/x");
    const dialog = wrapper.get("[aria-label='确认命令']");
    wrapper.get<HTMLButtonElement>("[data-test=new]").element.focus();
    expect(dialog.element.contains(document.activeElement)).toBe(true);
    await dialog.get(".danger-button").trigger("click");
    expect(dialog.get("[data-test=cancel-command]").attributes("disabled")).toBeDefined();
    await dialog.trigger("keydown", { key: "Escape" });
    expect(wrapper.find("[aria-label='确认命令']").exists()).toBe(true);
    finish({ status: "sent" }); await flushPromises(); wrapper.unmount();
  });

  it("搜索与分组筛选连接，并创建分组", async () => {
    backend.groupList.mockResolvedValue([{ id: "g1", name: "运维", parentId: null }]);
    backend.connectionList.mockResolvedValue([profile, { ...profile, id: "c2", name: "数据库", host: "db.local", groupId: "g1" }]);
    backend.groupSave.mockResolvedValue(undefined);
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=search]").setValue("db.local");
    expect(wrapper.text()).toContain("数据库"); expect(wrapper.text()).not.toContain("root@example.org");
    await wrapper.get("[data-test=search]").setValue(""); await wrapper.get("[data-test=group-filter]").setValue("g1");
    expect(wrapper.text()).toContain("数据库"); expect(wrapper.text()).not.toContain("root@example.org");
    await wrapper.get("[data-test=new-group]").trigger("click"); await wrapper.get("[data-test=group-name]").setValue("研发"); await wrapper.get(".dialog form").trigger("submit"); await flushPromises();
    expect(backend.groupSave).toHaveBeenCalledWith(expect.objectContaining({ name: "研发" })); wrapper.unmount();
  });

  it("可编辑分组，并确认删除分组", async () => {
    backend.groupList.mockResolvedValue([{ id: "g1", name: "运维", parentId: null }]);
    backend.groupSave.mockResolvedValue(undefined); backend.groupDelete.mockResolvedValue(true);
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=group-filter]").setValue("g1");
    await wrapper.get("[data-test=edit-group]").trigger("click"); await wrapper.get("[data-test=group-name]").setValue("运维组"); await wrapper.get(".dialog form").trigger("submit"); await flushPromises();
    expect(backend.groupSave).toHaveBeenCalledWith({ id: "g1", name: "运维组", parentId: null });
    await wrapper.get("[data-test=delete-group]").trigger("click"); await wrapper.get("[data-test=confirm-delete-group]").trigger("click"); await flushPromises();
    expect(backend.groupDelete).toHaveBeenCalledWith("g1"); wrapper.unmount();
  });

  it("复制连接并允许取消删除", async () => {
    backend.connectionCopy.mockResolvedValue({ ...profile, id: "copy", name: "服务器 副本" });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=copy]").trigger("click"); await wrapper.get("[data-test=copy-form]").trigger("submit"); await flushPromises();
    expect(backend.connectionCopy).toHaveBeenCalledWith("c1", expect.any(String), "服务器 副本");
    await wrapper.get("[data-test=copy]").trigger("click"); await wrapper.get("[data-test=copy-name]").setValue("第二份副本"); await wrapper.get("[data-test=copy-form]").trigger("submit"); await flushPromises();
    expect(backend.connectionCopy).toHaveBeenLastCalledWith("c1", expect.any(String), "第二份副本");
    await wrapper.get("[data-test=delete]").trigger("click"); expect(wrapper.text()).toContain("确定删除");
    await wrapper.get("[data-test=cancel-delete]").trigger("click"); expect(backend.connectionDelete).not.toHaveBeenCalled(); wrapper.unmount();
  });

  it("删除失败时保留连接并展示活动会话提示", async () => {
    backend.connectionDelete.mockRejectedValue("该连接存在活动会话，请先关闭会话");
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=delete]").trigger("click"); await wrapper.get("[data-test=confirm-delete]").trigger("click"); await flushPromises();
    expect(wrapper.text()).toContain("该连接存在活动会话"); expect(wrapper.text()).toContain("root@example.org"); wrapper.unmount();
  });

  it("创建连接并保留生产标识", async () => {
    backend.connectionSave.mockImplementation(async (value) => value);
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    expect(wrapper.text()).toContain("服务器");
    await wrapper.get("[data-test=new]").trigger("click");
    await wrapper.get("[data-test=name]").setValue("测试机");
    await wrapper.get("[data-test=host]").setValue("example.net");
    await wrapper.get("[data-test=username]").setValue("alice");
    await wrapper.get("[data-test=production]").setValue(true);
    await wrapper.get("form").trigger("submit");
    await flushPromises();
    expect(backend.connectionSave).toHaveBeenCalledWith(expect.objectContaining({ name: "测试机", port: 22, production: true }));
    wrapper.unmount();
  });

  it("取消主机指纹确认不重试连接", async () => {
    backend.sshOpen.mockResolvedValue({ status: "host_key_confirmation", host: "example.org", port: 22, algorithm: "ssh-ed25519", fingerprint: "SHA256:test" });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=password]").setValue("secret");
    await wrapper.get("[data-test=start-connect]").trigger("click");
    await flushPromises();
    expect(wrapper.text()).toContain("SHA256:test");
    await wrapper.get("[data-test=reject-host]").trigger("click");
    expect(backend.sshOpen).toHaveBeenCalledTimes(1);
    expect(wrapper.text()).not.toContain("SHA256:test");
    wrapper.unmount();
  });

  it("需要确认的命令取消后不会执行", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockResolvedValue({ status: "confirmation_required", token: "token", risk: "dangerous", categories: ["recursive_delete"] });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=password]").setValue("secret");
    await wrapper.get("[data-test=start-connect]").trigger("click");
    await flushPromises();
    await typeLine(wrapper, "rm -rf /tmp/demo");
    await flushPromises();
    expect(wrapper.text()).toContain("危险");
    await wrapper.get("[data-test=cancel-command]").trigger("click");
    expect(backend.sessionSubmit).toHaveBeenCalledTimes(1);
    wrapper.unmount();
  });

  it("生产命令确认后才执行，并说明独立执行限制", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, production: true }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockResolvedValueOnce({ status: "confirmation_required", token: "token", risk: "dangerous", categories: ["recursive_delete"] }).mockResolvedValueOnce({ status: "sent" });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    expect(wrapper.text()).toContain("每条命令独立执行");
    expect(wrapper.text()).toContain("不保留工作目录和环境变量");
    await typeLine(wrapper, "rm -rf /tmp/demo");
    expect(backend.sessionSubmit).toHaveBeenCalledTimes(1);
    expect(backend.sessionSubmit).toHaveBeenLastCalledWith("s1", "rm -rf /tmp/demo", undefined);
    await wrapper.get(".danger-button").trigger("click"); await flushPromises();
    expect(backend.sessionSubmit).toHaveBeenLastCalledWith("s1", "rm -rf /tmp/demo", "token");
    wrapper.unmount();
  });

  it("修改命令后使确认失效且不回显临时密码", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockResolvedValue({ status: "confirmation_required", token: "token", risk: "unknown", categories: [] });
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=password]").setValue("private-password-value");
    await wrapper.get("[data-test=start-connect]").trigger("click");
    await flushPromises();
    expect(wrapper.html()).not.toContain("private-password-value");
    await typeLine(wrapper, "echo first");
    await flushPromises();
    expect(wrapper.find("[role=alertdialog]").exists()).toBe(true);
    await wrapper.get("[data-test=cancel-command]").trigger("click");
    expect(wrapper.find("[role=alertdialog]").exists()).toBe(false);
    expect(backend.sessionSubmit).toHaveBeenCalledTimes(1);
    wrapper.unmount();
  });

  it("取消正在连接的请求后关闭迟到的会话", async () => {
    let finish!: (value: { status: "connected"; sessionId: string }) => void;
    backend.sshOpen.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=password]").setValue("secret");
    await wrapper.get("[data-test=start-connect]").trigger("click");
    await wrapper.get(".dialog-actions button").trigger("click");
    expect(backend.sshCancel).toHaveBeenCalledOnce();
    finish({ status: "connected", sessionId: "late" });
    await flushPromises();
    expect(backend.sessionClose).toHaveBeenCalledWith("late");
    expect(wrapper.find(".terminal-panel").exists()).toBe(false);
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=password]").setValue("new-secret");
    expect(wrapper.get("[data-test=start-connect]").attributes("disabled")).toBeUndefined();
    wrapper.unmount();
  });

  it("旧会话迟到的确认结果不影响新会话", async () => {
    backend.sshOpen.mockResolvedValueOnce({ status: "connected", sessionId: "s1" }).mockResolvedValueOnce({ status: "connected", sessionId: "s2" });
    let finish!: (value: { status: "confirmation_required"; token: string; risk: "dangerous"; categories: string[] }) => void;
    backend.sessionSubmit.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await typeLine(wrapper, "rm -rf /tmp/demo");
    await wrapper.get(".terminal-heading button").trigger("click");
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    wrapper.getComponent(TerminalView).vm.$emit("data", "rm -rf /tmp/demo");
    finish({ status: "confirmation_required", token: "old", risk: "dangerous", categories: [] }); await flushPromises();
    expect(wrapper.find("[role=alertdialog]").exists()).toBe(false);
    wrapper.unmount();
  });

  it("关闭结果未知时保留会话并可重试", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionClose.mockRejectedValueOnce(new Error("关闭结果未知"));
    const wrapper = mount(ConnectionsPage);
    await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await wrapper.get(".terminal-heading button").trigger("click"); await flushPromises();
    expect(wrapper.text()).toContain("关闭结果未知");
    expect(wrapper.find(".terminal-panel").exists()).toBe(true);
    await wrapper.get(".terminal-heading button").trigger("click"); await flushPromises();
    expect(wrapper.find(".terminal-panel").exists()).toBe(false);
    wrapper.unmount();
  });

  it("保存期间不能取消编辑并发起其他操作", async () => {
    let finish!: (value: typeof profile) => void;
    backend.connectionSave.mockReturnValue(new Promise((resolve) => { finish = resolve; }));
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=new]").trigger("click");
    await wrapper.get("[data-test=name]").setValue("测试"); await wrapper.get("[data-test=host]").setValue("host"); await wrapper.get("[data-test=username]").setValue("user");
    await wrapper.get("form").trigger("submit");
    expect(wrapper.get(".dialog-actions button").attributes("disabled")).toBeDefined();
    await wrapper.get(".modal-backdrop").trigger("click");
    expect(wrapper.find("form").exists()).toBe(true);
    finish(profile); await flushPromises(); wrapper.unmount();
  });

  it("发送结果未知后禁止继续输入并提示重连", async () => {
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.connectionList.mockResolvedValue([{ ...profile, alwaysConfirm: false }]);
    backend.sessionWrite.mockRejectedValue("发送结果未知，请勿自动重试");
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await typeLine(wrapper, "ls");
    expect(wrapper.getComponent(TerminalView).props("disabled")).toBe(true);
    expect(wrapper.text()).toContain("请关闭会话并重新连接");
    wrapper.unmount();
  });

  it("生产执行结果未知后立即禁止输入", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, production: true }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    backend.sessionSubmit.mockRejectedValue("执行结果未知，请关闭并重新连接");
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click"); await wrapper.get("[data-test=password]").setValue("secret"); await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    await typeLine(wrapper, "ls");
    expect(wrapper.getComponent(TerminalView).props("disabled")).toBe(true);
    wrapper.unmount();
  });

  it("私钥与口令仅用于本次连接并在成功后从界面移除", async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, authentication: "private_key" }]);
    backend.sshOpen.mockResolvedValue({ status: "connected", sessionId: "s1" });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get("[data-test=connect]").trigger("click");
    await wrapper.get("[data-test=private-key]").setValue("test-private-key-material");
    await wrapper.get("[data-test=passphrase]").setValue("test-private-passphrase");
    await wrapper.get("[data-test=start-connect]").trigger("click"); await flushPromises();
    expect(backend.sshOpen).toHaveBeenCalledWith("c1", null, expect.any(String), undefined, "test-private-key-material", "test-private-passphrase", false, false);
    expect(wrapper.html()).not.toContain("test-private-key-material");
    expect(wrapper.html()).not.toContain("test-private-passphrase");
    wrapper.unmount();
  });

  it('保存私钥到系统存储，并在下次选择已保存密钥连接', async () => {
    backend.connectionList.mockResolvedValue([{ ...profile, authentication: 'private_key' }]);
    backend.sshOpen.mockResolvedValue({ status: 'connected', sessionId: 's1' });
    const wrapper = mount(ConnectionsPage); await flushPromises();
    await wrapper.get('[data-test=connect]').trigger('click'); await flushPromises();
    await wrapper.get('[data-test=private-key]').setValue('private-key');
    await wrapper.get('[data-test=passphrase]').setValue('passphrase');
    await wrapper.get('[data-test=save-key]').setValue(true);
    await wrapper.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    expect(backend.sshKeySave).toHaveBeenCalledWith('c1', 'private-key', 'passphrase');
    expect(wrapper.html()).not.toContain('private-key');
    wrapper.unmount();
    backend.sshKeySaved.mockResolvedValue(true);
    const next = mount(ConnectionsPage); await flushPromises();
    await next.get('[data-test=connect]').trigger('click'); await flushPromises();
    expect(next.find('[data-test=private-key]').exists()).toBe(false);
    await next.get('[data-test=start-connect]').trigger('click'); await flushPromises();
    expect(backend.sshOpen).toHaveBeenLastCalledWith('c1', null, expect.any(String), undefined, null, null, true, false);
    next.unmount();
  });
});
