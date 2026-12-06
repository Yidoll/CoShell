# 实施任务

## 1. 验证协议依赖和打包

- [x] 1.1 在 `crates/coshell-rdp` 验证 IronRDP 的直连、TLS 校验接入、NLA 和基本图形解码。优先选择兼容 Rust 1.88 的版本。通过 Intel 和 Apple Silicon 两种 macOS 目标的编译，记录所选版本和许可证。
- [ ] 1.2 在 macOS 上验证 Tauri 二进制通道向 WKWebView 传输画面区域。用 1080p 连续更新样例记录帧延时、CPU、内存和队列上限，确认繁忙时断开命令仍能响应。

## 2. 实现会话及本机认证

- [x] 2.1 在 `crates/coshell-rdp` 实现可取消的连接、协议消息处理、键鼠发送和清理。用受控 RDP 目标验证默认端口、自定义端口和超时，用协议适配测试验证连接断开后 I/O 停止。
- [x] 2.2 在 `crates/coshell-core` 复用目标仓储并加入会话状态和单会话限制。测试同一目标并发合并、其他目标忙碌反馈、取消释放、手动重连及旧消息隔离。
- [x] 2.3 在会话编排和协议适配之间接入证书校验及单次指纹确认。验证受信证书、用户拒绝、过期证书和继续连接时证书更换，检查失败路径在发送登录信息前终止。
- [x] 2.4 通过 `coshell-platform` 的 `SecretStore` 接入 macOS 钥匙串。测试默认临时使用、认证失败时跳过保存、移除凭据、端点变更隔离及钥匙串出错后的手动登录。

## 3. 接入桌面工作台

- [x] 3.1 在 `src-tauri/src/rdp.rs` 及 `apps/desktop/src/lib/backend` 接入宿主能力、会话请求和窗口通道。测试跨窗口请求拒绝、HTTP 不支持、旧版 macOS 平台限制及 Windows 系统客户端启动。
- [x] 3.2 在 `apps/desktop/src/components/SessionWorkspace.vue` 接入内置标签页、证书和登录交互、连接状态和重试。测试重复点击聚焦、提示后取消、关页清理和 SSH 会话保持。
- [x] 3.3 在内置会话组件实现 Canvas 局部更新、等比缩放及键鼠转发。测试画面序号缺口恢复、缩放后坐标、输入顺序及失焦后按键和按钮释放。

## 4. 验收与回归

- [ ] 4.1 在未安装微软 Windows App 的 Intel 和 Apple Silicon Mac 上运行安装包。验证局域网或已接通 VPN 内的默认及自定义端口直连、本地和域账号、受信及自签证书、Retina 操作、断网手动重连和应用退出清理。
- [x] 4.2 验证已有目标读取和从 RDP 切换到 SSH。回归 Windows 系统客户端、macOS 13 和 14 的 RDP 入口限制、Web 不支持以及 SSH 的 WebDAV 快照和还原。
- [x] 4.3 运行 `pnpm architecture`、`pnpm typecheck`、`pnpm test`、`pnpm build`、`cargo fmt --all -- --check`、`cargo check --workspace`、`cargo test --workspace` 及本变更的 OpenSpec 严格校验。记录实际结果和实机覆盖情况。

## 验证记录

- 在 Rust 1.88 下选用 IronRDP 0.13.0，许可证为 MIT 或 Apache-2.0。使用锁定依赖通过 `aarch64-apple-darwin` 和 `x86_64-apple-darwin` 的桌面端交叉检查。
- 启用协议引擎后，8 项测试通过，包括自定义端口的 NLA 登录、位图解码、连接超时和取消后的 I/O 停止。本机 Windows 默认端口 3389 完成 RDP 协商，随后因 TLS 证书签名校验失败终止，未发送凭据。首版 NLA 通过 NTLM 与选定的 RDP 端点认证，仅允许 Kerberos 的环境尚不受支持。
- Windows 验证通过 148 项前端测试和 400 项 Rust 工作区测试。Rust 测试用 GNU/LLVM 链接器运行，并将测试线程设为 1，避免既有恢复测试并发创建同名临时目录。架构检查、类型检查、前端打包、Rust 格式与工作区检查通过。
- 全部 6 项 OpenSpec 变更通过 `openspec validate --all --strict`。批次评审补充了端点变更、取消与重连竞态、凭据保存和画面通道异常的回归验证。
- macOS 实机待完成 WKWebView 1080p 连续更新测量，以及两种 Mac 架构上的安装包与 Windows 目标验收。
