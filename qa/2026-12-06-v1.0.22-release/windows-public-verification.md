# FundDesk v1.0.22 Windows 公开发布验收

## 发布

- Release：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.22>
- Release ID：`471053367`
- 发布时间：`2026-12-06T09:26:14Z`（北京时间 17:26:14）
- 状态：非 draft、非 prerelease；GitHub latest 指向 `v1.0.22`
- 发布流水线：<https://github.com/JazZ301/FundDesk/actions/runs/47632443254>
- 流水线结论：`success`
- `meta`、`test-core`、macOS bundle、Windows bundle、`publish` 均成功

## 公开 Windows 资产

从 GitHub Release 下载：

- `FundDesk-1.0.22-Windows-x64-setup.exe`
- `FundDesk-1.0.22-Windows-x64-setup.exe.sig`
- `SHA256SUMS.txt`
- `latest.json`
- `latest-cn.json`
- `latest-cn-v1.0.1.json`

安装包：

- 大小：`5,406,221` 字节
- SHA-256：
  `0b57c1425a2df45b45354484bc5c546191f248d3e8b262808f17ed7c2b47e4f7`
- 与公开 `SHA256SUMS.txt` 一致：是
- 与 GitHub asset digest 一致：是
- ProductVersion / FileVersion：`1.0.22` / `1.0.22`
- NSIS 外层 PE machine：`0x014c`
- Authenticode：`NotSigned`

安装后 `funddesk.exe`：

- 版本：`1.0.22`
- 大小：`17,631,744` 字节
- PE machine：`0x8664`
- Authenticode：`NotSigned`

更新签名：

- `.sig` 文件经 base64 解码后用 Tauri 内置公钥验证通过
- trusted comment：`timestamp:1796549021  file:基金看板_1.0.22_x64-setup.exe  version:1.0.22`

更新清单：

- `latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json`
- 三份均为 `version: 1.0.22`
- Windows URL 指向公开的 `FundDesk-1.0.22-Windows-x64-setup.exe`
- 国内镜像清单使用 `ghfast.top` 前缀

## 安装版界面

使用 Parallels `Windows 10`，客户机为 Windows 10 10.0.21382 ARM64；
运行的是 x64 仿真。覆盖安装公开包后，用独立
`FUND_DESK_DATA_DIR` 和 `WEBVIEW2_USER_DATA_FOLDER` 启动。

实测：

- 设置 → 关于显示 `基金看板 1.0.22`
- 点击 `检查更新` 显示 `已是最新版本。`
- 截图：`windows-public-about-version.png`、`windows-public-update-latest.png`

## 导出验收

测试数据为 `qa/2026-12-02-temperature-batch/test-data` 的三只虚构红利基金，
以及 `.demo-data-rsi/research-v1/red-index.json` 的公开指数缓存。

### 温度卡与合并视频

封面目录：

`C:\dev\funddesk-1022-public-qa\public-20261206-172727\export\covers\红利定投温度_2026-12-06_172740`

- `红利定投温度_公开测试红利基金 A_2026-12-02.png`，1080×1920，1,388,394 字节
- `红利定投温度_公开测试红利基金 B_2026-12-02.png`，1080×1920，1,380,344 字节
- `红利定投温度_公开测试红利基金 C_2026-12-02.png`，1080×1920，1,384,876 字节

视频目录：

`C:\dev\funddesk-1022-public-qa\public-20261206-172727\export\videos\红利定投温度_2026-12-06_172746`

- 同三张 PNG
- `红利定投温度_合集_3只_2026-12-02.mp4`
- H.264，1080×1920，yuv420p，24 fps，360 帧，15.000 秒，仅视频流、无音频，
  217,350 字节

### 红利指数海报

实际点击 `导出全部海报`，生成 4 张 PNG：

`C:\dev\funddesk-1022-public-qa\public-20261206-172727\export\posters\红利指数估值_四指数_2026-12-04_xMU4gw`

- `红利指数估值_东证红利低波_2026-12-04.png`，1080×1920，408,325 字节
- `红利指数估值_中证红利_2026-12-04.png`，1080×1920，394,474 字节
- `红利指数估值_红利低波100_2026-12-04.png`，1080×1920，411,956 字节
- `红利指数估值_红利低波_2026-12-04.png`，1080×1920，392,334 字节

## 代码不出现核验

文件名扫描：

- 基金代码 `999101`、`999102`、`999103`
- 指数代码 `000922`、`H30269`、`930955`、`931446`
- 结果：全部导出文件名均未命中

画面 OCR / 目视：

- 对 3 张温度卡、MP4 的 2.5/7.5/12.5 秒抽帧、4 张海报做 Apple Vision OCR
  （简体中文 + 英文）
- OCR 正常识别基金名称、净值日、温度、指数名称和日期
- 全部 7 个禁止代码未命中
- 三帧联系图和四张海报联系图已目视复核，画面无代码

证据：

- `windows-public-temperature-export/`
- `windows-public-red-index-posters/`
- `windows-public-video-frames/contact-sheet.png`
- `windows-public-posters-contact-sheet.png`
- `windows-public-ocr/all-images.txt`
- `windows-public-export-manifest.txt`

## 收尾

- 测试实例已退出
- 临时计划任务 `FundDesk1022PublicQA20261206` 已注销
- 用户级/机器级测试环境变量均为 absent
- 已在不设置测试环境变量的情况下重启常规安装版
- 随后挂起 Parallels VM

## 未覆盖

- Windows 原生 x64 硬件：仅 Parallels Windows 10 ARM64 的 x64 仿真
- Authenticode：公开安装器和应用仍为 `NotSigned`
- 深色模式、窄窗口和系统缩放大比例下的像素级检查
