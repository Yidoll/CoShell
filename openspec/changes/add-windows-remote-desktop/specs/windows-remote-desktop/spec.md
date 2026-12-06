# Windows 远程桌面

## Purpose

在 Windows 桌面版管理本机 RDP 目标，并将图形桌面连接交给系统远程桌面客户端。

此规格记录 Windows 首版范围。`add-macos-remote-desktop` 实施后，macOS 的平台行为以其 `macos-remote-desktop` 规格为准。

## ADDED Requirements

### Requirement: 按宿主平台提供远程桌面
Windows 桌面版 SHALL 提供「远程桌面（RDP）」连接类型。macOS 桌面版和 Web 版 MUST 隐藏该类型并拒绝调用 RDP 操作。

#### Scenario: 从 Windows 桌面版新建
- **WHEN** 用户打开 Windows 桌面版的「新建连接」
- **THEN** 界面提供 SSH 和远程桌面两种连接类型

#### Scenario: 使用不支持的入口
- **WHEN** 用户在 macOS 桌面版或 Web 版打开连接管理，包括在 Windows 上访问 Web 版
- **THEN** 界面仅提供现有连接功能，底层 RDP 调用返回不支持

### Requirement: 管理本机远程桌面资料
系统 SHALL 支持创建、查看、编辑和删除 RDP 资料。资料包含名称、主机和端口，默认端口为 3389。RDP 资料 MUST 独立于 SSH 凭据和 WebDAV 备份保存在本机。

#### Scenario: 保存常用目标
- **WHEN** 用户输入有效名称和主机并保存
- **THEN** 界面显示标注 RDP 的连接条目，重新打开应用后仍可选择该目标
- **AND** 用户可编辑端口及其他资料，或确认删除该条目

#### Scenario: 输入无效地址或端口
- **WHEN** 用户输入 URL、附带额外选项的主机，或超出 1 至 65535 范围的端口
- **THEN** 系统提示需要修改的字段，保留输入且拒绝保存或启动

#### Scenario: 同时保存两类连接
- **GIVEN** 本机已有 SSH 和 RDP 资料
- **WHEN** 用户备份或恢复 SSH 连接快照
- **THEN** RDP 资料不会进入快照，也不会被 SSH 恢复覆盖

### Requirement: 使用 Windows 客户端打开已保存目标
系统 SHALL 在用户明确连接已保存的 RDP 目标后，使用其主机和端口打开独立的 Windows 远程桌面窗口。系统 MUST 只提供客户端启动结果，并由 Windows 客户端处理登录、证书和会话。

#### Scenario: 在 SSH 工作期间打开远程桌面
- **GIVEN** 用户正在使用 SSH 会话并保存了 RDP 目标
- **WHEN** 用户双击 RDP 条目或选择「连接」
- **THEN** Windows 客户端以所选主机和端口打开，原 SSH 会话继续运行
- **AND** CoShell 显示客户端启动结果，等待启动回执时忽略重复连接请求

#### Scenario: 客户端无法启动
- **WHEN** 系统远程桌面客户端缺失或操作系统拒绝启动
- **THEN** CoShell 显示可理解的失败信息，用户可以返回连接列表重试
