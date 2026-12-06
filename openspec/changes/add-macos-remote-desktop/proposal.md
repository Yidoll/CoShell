# macOS 远程桌面连接

## Why

在 Mac 上使用 CoShell 管理服务器时，用户也需要打开 Windows 工作站或服务器的图形桌面。常用目标可保存在连接列表中，适用于局域网办公和已接入 VPN 后的远程维护。

## What Changes

- macOS 15 及以上的 CoShell 桌面版提供 RDP 连接类型。用户可以保存、编辑和删除本机目标。资料包含名称、主机和端口，默认端口为 3389。
- 双击已保存的 RDP 条目或点击「连接」后，由微软 Windows App 在独立窗口处理直连、身份验证、证书提示和会话操作。
- 未安装兼容客户端时，用户仍能管理本机连接资料。点击连接后显示安装指引。
- CoShell 的 macOS 最低版本保持 13。macOS 13 和 14 继续提供既有连接功能，RDP 入口在达到 macOS 15 的桌面宿主开放。首轮在 macOS 15 的 Intel 和 Apple Silicon 上验收。

## Capabilities

### New Capabilities

- `macos-remote-desktop` 定义 macOS 上的 RDP 入口、本机资料复用、Windows App 交接和失败反馈。

### Modified Capabilities

`add-windows-remote-desktop` 尚未归档。本变更实施后，以 `macos-remote-desktop` 规格替代旧规格中针对 macOS 的平台限制。Windows 客户端行为和 Web 不支持约定继续适用。

## Impact

共用 Vue 表单、连接列表及 SQLite RDP 资料。在 Tauri 和 `coshell-platform` 增加 macOS 能力检测与客户端交接。RDP 资料仍限本机，登录信息由外部客户端处理。

范围限局域网或已接入 VPN 后直连。内嵌远程桌面、用户名预填、CoShell 凭据管理、WebDAV 同步、RD Gateway、云桌面和用户导入 `.rdp` 文件均不在此次范围。
