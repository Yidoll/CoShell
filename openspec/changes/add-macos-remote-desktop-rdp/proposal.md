# macOS 内置远程桌面

## Why

当前 macOS 远程桌面方案把目标交给微软 Windows App，CoShell 只能反馈是否成功打开外部客户端。把 RDP 会话放进 CoShell 工作台后，用户安装 CoShell 即可登录 Windows 桌面，并在 SSH 与远程桌面之间切换。

## What Changes

- 在 macOS 15 及以上的 CoShell 桌面版中，从现有 RDP 连接列表打开内置会话标签页。复用已保存的名称、主机和端口，支持局域网和已接通的 VPN 内直连。
- 首版支持单个 RDP 会话、Windows 用户名和密码登录、服务端证书校验、画面与键鼠操作，以及取消、断开和手动重连。用户可明确选择将登录信息存入 macOS 钥匙串。
- macOS 的「连接」直接进入内置会话。Windows 桌面版继续使用系统 RDP 客户端。macOS 13 和 14、Web、CLI 与 MCP 的 RDP 会话操作返回不支持。
- 首版范围限于直连与交互桌面。剪贴板、音频、设备和磁盘重定向、动态调整远端分辨率、多显示器、RD Gateway、自动重连和 `.rdp` 导入留待后续评估。

## Capabilities

### New Capabilities

- `macos-remote-desktop` 覆盖平台范围、本机连接资料、应用内直连、身份和证书校验、远程画面与输入及会话生命周期。复用尚未归档的 `add-macos-remote-desktop` 的能力路径。当前正式规格目录尚无该能力，本变更提供完整新增规格，作为旧 Windows App 草案的替代候选。

### Modified Capabilities

目前尚无已归档的 RDP 规格。本提案以 Windows 侧独立的系统客户端行为为边界。

## Impact

涉及 Vue 工作台、统一后端接口、Tauri 桌面适配和 Rust 的 RDP 会话模块。继续读取现有 SQLite 目标记录，无需迁移目标资料。凭据与目标资料分开保存，RDP 资料和凭据留在本机。

首版沿用 macOS 15 的 RDP 功能门槛。CoShell 安装包的最低系统版本仍为 macOS 13。内置实现拟随 CoShell 安装包发布，设计阶段将 IronRDP、Rust 工具链以及 Intel 和 Apple Silicon 两种构建的兼容性列为发布验证项。
