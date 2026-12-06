# macOS 远程桌面

## Purpose

在 Mac 上从 CoShell 的连接列表发起到 Windows 主机的 RDP 直连。

## ADDED Requirements

### Requirement: 按 macOS 版本提供 RDP 入口
macOS 15 及以上的桌面版 SHALL 提供 RDP 连接类型。macOS 13 和 14 的桌面版及 Web 版 MUST 隐藏该类型，并对相应操作返回不支持。

#### Scenario: 通过支持的 Mac 管理目标
- **WHEN** 用户在 macOS 15 或更高版本打开桌面版的连接管理
- **THEN** 用户可创建、查看、编辑和删除本机 RDP 资料，默认端口为 3389
- **AND** RDP 资料留在本机，SSH 的 WebDAV 快照不包含或覆盖这些资料

#### Scenario: 通过旧版 macOS 或 Web 使用 CoShell
- **WHEN** 用户在 macOS 13 或 14 打开桌面版，或通过任意系统的浏览器访问 Web 版
- **THEN** 现有连接功能可用，RDP 入口隐藏且相应操作返回不支持

### Requirement: 通过 Windows App 打开已保存目标
系统 SHALL 在用户主动连接后，将有效的主机和端口交给微软 Windows App，以独立窗口打开。系统 MUST 拒绝无效目标，且只反馈客户端交接结果。Windows App 负责登录、证书提示和会话。

#### Scenario: 在已有 SSH 会话时直连 Windows 主机
- **GIVEN** Windows App 可用，目标已启用 RDP 且可通过局域网或已接通的 VPN 访问
- **WHEN** 用户双击有效的已保存目标或点击「连接」
- **THEN** Windows App 以目标的默认或自定义端口进入连接流程，原 SSH 会话继续运行
- **AND** CoShell 在交接成功后显示客户端已打开，并在等待回执期间合并同一目标的重复请求

#### Scenario: 输入不合法的目标
- **WHEN** 用户输入附带额外选项的主机或无效端口
- **THEN** 系统提示相应字段，并拒绝保存或发起连接

#### Scenario: 客户端缺失或交接失败
- **WHEN** 用户发起连接，兼容的 Windows App 未安装或系统拒绝打开
- **THEN** 界面显示对应的安装指引或失败信息，保留目标资料以便重试

### Requirement: 保护临时交接资料
系统 MUST 将生成的交接文件限定为建立目标连接所需的信息，限制为当前用户访问，并在失败或过期后清理。

#### Scenario: 生成临时交接文件
- **WHEN** 系统为有效目标生成交接文件
- **THEN** 文件只携带经校验的目标信息，并交给指定的 Windows App
- **AND** 文件在有读取机会后按生命周期清理，应用重启后可清理过期残留
