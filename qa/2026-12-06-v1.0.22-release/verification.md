# FundDesk v1.0.22 公开发布验收

## 发布

- Release：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.22>
- Release ID：`471053367`
- 发布时间：`2026-12-06T09:26:14Z`（北京时间 17:26:14）
- 状态：非 draft、非 prerelease；GitHub latest 指向 `v1.0.22`
- 发布提交：`7dff83ebbde91f3814e276562e0053e5142e0ae1`
- annotated tag：`v1.0.22`，指向同一提交；`main` 已同步
- 发布流水线：<https://github.com/JazZ301/FundDesk/actions/runs/47632443254>
- 主分支构建：<https://github.com/JazZ301/FundDesk/actions/runs/47632438268>
- 两条流水线均为 `success`；发布流水线的 `meta`、`test-core`、macOS bundle、
  Windows bundle 和 `publish` 全部成功

## 公开资产

下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配：

| 资产 | SHA-256 |
| --- | --- |
| `FundDesk-1.0.22-macOS-universal.dmg` | `36a4faa24d40f07591fc477deb082d37f2ad326cad44aca7a6b136c6be375d96` |
| `FundDesk-1.0.22-macOS-universal.app.tar.gz` | `4622d7931c824f49f7f7e7fe1fab6c6c6c197bfc18e06374ec0015666ce29407` |
| `FundDesk-1.0.22-macOS-universal.app.tar.gz.sig` | `97adaef018315b95d6ece1cb5674ce6e6fba590d25159237f71270cce85815d0` |
| `FundDesk-1.0.22-Windows-x64-setup.exe` | `0b57c1425a2df45b45354484bc5c546191f248d3e8b262808f17ed7c2b47e4f7` |
| `FundDesk-1.0.22-Windows-x64-setup.exe.sig` | `1b03ccec5adf0ab0094dc5e605025eb1184a2be3bb0ddc99c30f991f49e886d9` |
| `latest.json` | `4ea04abd9614d21337e0ba11577d5b38310c412c6ab51e3183954fd18aab5bd0` |
| `latest-cn.json` | `04af33717d841e8fe92e4e9722ca31792629a65fa6066c7cfd015602c68c438f` |
| `latest-cn-v1.0.1.json` | `04af33717d841e8fe92e4e9722ca31792629a65fa6066c7cfd015602c68c438f` |

- 三份更新清单均为 `version: 1.0.22`，包含 macOS arm64、macOS x86_64 和
  Windows x86_64 三个平台。
- macOS updater 归档和 Windows 安装包的 minisign 文件签名、comment
  签名及 trusted comment 均验证通过；trusted comment 均声明 `version:1.0.22`。

## macOS 公开包

- DMG `hdiutil verify` 通过；App 为 `1.0.22`、`x86_64 arm64`、
  ad-hoc 签名、未公证；许可资源随包。
- 已从公开 DMG 覆盖安装 `/Applications/基金看板.app`；旧版备份：
  `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.22.20261206-172728/基金看板.app`。
- 设置/关于显示 `基金看板 1.0.22`；点击检查更新显示「已是最新版本。」
- 使用隔离的 3 只虚构红利基金实测：
  - 4 张红利指数海报，1080×1920；文件名和画面无指数代码；
  - 3 张温度卡封面，1080×1920；文件名和画面无基金代码；
  - 1 个合集 MP4，H.264、1080×1920、24 fps、15.000 秒、无音轨；
  - 全部导出文件名扫描 7 个测试代码无命中；
  - 对 4 张海报、3 张封面和视频 1/7/13 秒帧做 OCR，7 个测试代码均未命中。
- 验收后退出测试实例，常规数据目录的安装版已重新启动。
- 证据：`macos-public-version.png`、`macos-public-exported.png`、
  `macos-export/`、`macos-frames/`、`macos-ocr/`、
  `macos-public-export-SHA256SUMS.txt`、`macos-public-evidence-SHA256SUMS.txt`。

## Windows 公开包

- 安装包 5,406,221 字节，SHA-256 与公开清单和 GitHub asset digest 一致。
- ProductVersion / FileVersion 为 `1.0.22`；NSIS 外层 PE `0x014c`；
  Authenticode `NotSigned`。
- 安装后 `funddesk.exe` 为 `1.0.22`、PE machine `0x8664`、
  17,631,744 字节、`NotSigned`。
- 在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装公开包：
  - 设置/关于显示 `基金看板 1.0.22`；
  - 检查更新显示「已是最新版本。」；
  - 实际导出 3 张温度卡封面、1 个 15 秒合集 MP4 和 4 张红利指数海报；
  - 全部文件名扫描 7 个测试代码无命中；
  - Apple Vision OCR 与目视复核均未发现代码。
- 测试实例退出、临时计划任务注销、测试环境变量清理后，常规安装版已重启，
  VM 已挂起。
- 详细记录见 `windows-public-verification.md`。

## 未覆盖

- Apple 公证；macOS 公开包仍为 ad-hoc 签名。
- Windows 原生 x64 硬件；本次仅 Parallels Windows 10 ARM64 的 x64 仿真。
- Windows Authenticode；公开安装器和应用仍为 `NotSigned`。
- 深色模式、窄窗口和系统缩放大比例下的像素级检查。
