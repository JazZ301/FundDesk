# FundDesk v1.0.20 发布验收

日期：2026-12-03（北京时间）

## 发布信息

- Release：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.20>
- Release ID：`467396018`
- 发布提交：`0e275b58a9827701216900e5f7bd9527eb469754`
- 标签：annotated `v1.0.20`，指向同一提交
- GitHub Actions：<https://github.com/JazZ301/FundDesk/actions/runs/47058299653>

## 公开资产

- `FundDesk-1.0.20-macOS-universal.dmg`
  - SHA-256：`325e8cfa089b7a41c8e8fa7df386969c0d7d839f33d803c1b7197964da5c8244`
- `FundDesk-1.0.20-macOS-universal.app.tar.gz`
  - SHA-256：`81556151007109d0eb79ef34d3a5ec1f9003ebf4a42853f4c640fab808072b5b`
- `FundDesk-1.0.20-Windows-x64-setup.exe`
  - SHA-256：`dc9379c62ba7355b77a27c091f0b8c54a18d09567ef7cf9b88f74721fcb08961`

`SHA256SUMS.txt` 中 8 项校验和全部匹配。3 份更新清单均声明 1.0.20，macOS updater 归档与 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过。

## macOS

- 公开 DMG 通过 `hdiutil verify`。
- 已从公开 DMG 覆盖安装 `/Applications/基金看板.app`。
- App 版本 1.0.20，架构 `x86_64 arm64`，ad-hoc 签名校验通过。
- 旧安装备份：`~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.20.20261203-153928`
- 实机确认：红利观察四指数、RSI 横评列、RSI KPI、40/70 标记、2019–2026 年度刻度和回测摘要正常；图表铺满容器宽度。
- 设置页显示 1.0.20，检查更新显示“已是最新版本”。

## Windows

- 在 Windows 虚拟机内从 GitHub 公开地址重新下载安装包，SHA-256 与发布清单一致。
- 静默安装返回 `ExitCode=0`，安装后的 `funddesk.exe` 为 17,508,864 字节、x86_64、1.0.20、`NotSigned`。
- 实机确认：横评 RSI 为 47* / 54* / 54* / 57*；H30269 详情显示 54.1、中性区、40/70 标记、2019–2026 年度刻度和回测摘要。
- 设置页显示 1.0.20，检查更新显示“已是最新版本”。
- 证据：`windows-public-rsi.png`、`windows-public-update.png`。
- 运行环境为 Parallels Windows 10 ARM 的 x64 仿真，不是原生 x64 硬件。

## 未覆盖

- Apple 公证：公开 macOS 包仍为 ad-hoc 签名，未公证。
- Windows Authenticode：安装器和程序均未签名。
- 公开包未重跑深色模式和窄窗口的像素级检查。
- Windows 未在原生 x64 硬件验证。
