# Windows 远程桌面连接

## Why

管理 Windows 工作站或服务器时，用户需要从 CoShell 的连接列表打开图形桌面。将常用 RDP 目标保存在本机，可以减少重复输入地址和切换工具的步骤。

## What Changes

- Windows 桌面版的「新建连接」提供「SSH」和「远程桌面（RDP）」。用户可以新建、编辑、删除 RDP 资料。资料包含名称、主机和端口，默认端口为 3389。
- 用户双击 RDP 条目或选择「连接」时，CoShell 打开独立的 Windows 远程桌面窗口。Windows 客户端负责身份验证、证书提示、断开和重连。
- 支持局域网或 VPN 内直连。目标需要启用 RDP，并允许用户登录。CoShell 根据本机客户端启动结果提供反馈。

## Capabilities

### New Capabilities

- `windows-remote-desktop` 定义平台范围、本机连接资料、系统客户端交接及失败反馈。

## Impact

共享 Vue 工作台通过统一后端接口读取宿主能力。Windows Tauri 宿主提供 RDP 接口，`coshell-core` 编排连接资料操作，`coshell-storage` 通过新增 SQLite 表保存 RDP 资料。现有 `remote-connections` 和 `webdav-connection-backup` 继续描述 SSH 连接及其备份。

首版范围限于本机资料和系统 RDP 窗口。内嵌远程桌面、CoShell 会话跟踪、用户名预填、应用内凭据管理、分组及 WebDAV 同步、RD Gateway、导入 `.rdp` 文件和配置远端服务均留待后续独立提案。
