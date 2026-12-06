# CoShell 0.1.2

- macOS 15 及以上支持在 CoShell 标签页内通过 RDP 直连 Windows，无需安装 Microsoft Windows App。可同时保留 SSH 会话，按需保存登录凭据到系统钥匙串，并在断开后手动重连。
- Windows 桌面版可保存远程桌面目标，并从连接列表打开系统远程桌面客户端。
- 内置 RDP 适用于局域网或已接通的 VPN。服务端须启用 RDP 并允许通过 NTLM 完成 NLA 登录。
- 更新时，退出 CoShell，再从 GitHub Releases 下载新版安装包并覆盖安装。Windows x64 使用 EXE。macOS 可在“关于本机”确认芯片类型，Intel 使用 x64 DMG，Apple 芯片使用 arm64 DMG。打开 DMG 后，将 CoShell 拖到“应用程序”并替换同名应用。
- Release 中的 `SHA256SUMS.txt` 可用来核对下载文件。Windows 包未签名，macOS 包使用临时签名且未公证，系统可能显示安全提示。
