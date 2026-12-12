# FundDesk（基金看板）

Windows 10/11、macOS 桌面版与 Android 手机版，Tauri 2 + Rust + React。英文名为 **FundDesk**，中文名为
「**基金看板**」。桌面 bundle identifier 为 `app.funddesk.desktop`，Android 为
`app.funddesk.mobile`。桌面版与 Swift 原生版标识不同，但显示名相同，安装前请退出并移走同名旧应用。
桌面版和 Android 版的数据保存在本机，不依赖账号或服务端。网页版（`fund.52310.cn`）需要手机号账号；
持仓默认只在当前会话和浏览器草稿中，只有手动点击「同步到云端」才写入账号。

![FundDesk 基金看板](docs/guide/screenshots/dashboard.png)

> 截图使用 `demo/board.demo.json` 中的虚构持仓，不对应任何人的真实账户。

## 功能

- 自选基金、持有金额、总成本、持有收益、持有收益率、当日收益和盘中估算涨跌；ETF 联接基金优先按目标 ETF 的 IOPV 估算，并按约 95% 的净值传导系数折算；目标 ETF 公布当日净值后改用二级市场价格涨跌，避免把收盘溢价当成当日涨跌。其余基金使用新浪财经两路估值并过滤冻结和异常点。今日官方净值公布后，估算列会标记失效。休市日显示最近交易日收益及数据日期。列表底部分别显示收盘、盘中估算暂未更新和净值刷新失败。
- Android 1.1.0 首版：4 个底部 Tab（看板 / 行情 / 期货 / 我的）、卡片与完整表格双视图、基金详情全部标签、添加基金与持仓编辑、SAF 完整/便携/TSV 导入导出、恢复点、九大指数、期货五周期和红利指数。定投温度卡仅保留在桌面端，移动端不提供生成或导出入口。当前提供 debug APK，尚未发布到应用商店。Android 界面支持签名 OTA 热更新：发现新版后「关于与更新」显示红色角标，资源下载完成即可「重启以更新」。
- 网页版账号：手机号 + 自设密码（至少 6 位）、图形验证码、30 天滑动会话；支持修改密码、退出全部设备、注销账号。当前内测为开放注册，不需要邀请码；管理后台可即时切换为邀请码注册或暂停注册。邀请码为 6 位字母和数字，不区分大小写，由管理员发放。持仓编辑默认不自动上传，点「同步到云端」才写入账号；账号保留最近 5 个云端备份，可在「数据与备份」查看和恢复；本机草稿可恢复。管理员禁用账号后，该手机号和该账号记录过的浏览器设备都不能登录，重新启用后恢复。
- 行情中心提供 9 个指数的分时和历史走势，包含日经 225 和韩国综合指数（KOSPI），另有板块排行和资金流。行情中心和指数分时按设置中的秒数自动刷新。
- 基金详情：持仓明细、盘中估算、历史净值、累计收益、基金概况、目标 ETF 披露和持仓股票日线。行业或主题基金另有「主题新闻」：按基金名称识别半导体、军工、医药、白酒等主题，拉取近期相关资讯并按发布时间倒序展示，标注政策、价格、业绩等消息面标签，辅助解释净值短期波动；宽基、债券、货币和红利低波等风格基金不显示该模块。
- MACD 观察、红利观察和本地收益计算；分组页提供组内摘要与评分列，观察数据由公开历史净值自动计算，无需导入评分文件。红利观察页内置指标白话解读、四锚计分说明、数据截止时间和「非实时」标识。
- 红利观察页和基金详情接入四只红利指数的 PE/PB、股息率、股债利差、1/5/10 年分位、年线偏离与 52 周位置；中证指数、中债和蛋卷来源分别标注，并支持一次导出四只指数的 1080×1920 竖版海报。从 v1.0.22 起，海报画面和文件名不显示指数代码。
- 从 v1.0.20 起，红利指数详情增加周线 RSI(14)：40 附近为布局参考、70 附近为止盈参考，显示当前值、区间、历史走势、最近信号和 2019 年以来价格指数回测。RSI 按中证指数完整日线收盘本地计算，本周未走完时以 `*` 标注；回测不含分红、费用和税费。
- 从红利观察基金行菜单生成 9:16 定投温度卡；从 v1.0.19 起可勾选多只基金批量导出封面 PNG，或生成各基金封面并把所选基金按列表顺序合成为一个无字幕 MP4。每页默认显示 5 秒，可调整为 1–60 秒；一次操作统一写入一个新建批次文件夹，完成后可直接打开。从 v1.0.21 起，封面和视频按各基金最新可得净值生成，界面和文件名会标明净值日；当日净值尚未发布时不会阻塞导出。从 v1.0.22 起，导出的封面、视频和文件名不显示基金代码。
- 基金详情将本地持仓和 MACD 战法指标收成紧凑的一行，净值与 MACD 双图随窗口高度伸缩，收益说明和评分口径按需展开。
- 自选看板底部显示下次刷新的倒计时，可点击「马上刷新」立即检查行情。从 v1.0.16 起，右上角「刷新」和底部「马上刷新」同时检查基金数据与市场指数；从 v1.0.17 起，自动倒计时到期也会同时检查这两类数据。
- 全球期货行情与自选品种，支持拖动调整顺序、5 秒报价刷新和对齐的分时详情。
- 复制 AI 模板到剪贴板，直接粘贴给豆包等 AI；通过粘贴文本或打开 TSV/TXT 文件批量导入持仓，并将持仓导出为可重新导入的 TSV 备份。完整看板支持 JSON 备份、预览恢复和自动保存恢复点。
- macOS 菜单栏上证报价，可配置显示点数、涨跌幅和当日持仓收益；点击切换主窗口显示，后台刷新，关闭窗口后继续运行。

核心内核（收益口径、CSV、备份迁移、搜索、MACD/布林带、期货横轴）与 Swift 原实现做过 golden 样本比对。行情带备用源：东方财富 `push2*` 不可达时，涨跌家数切换到新浪全市场快照，资金流切换到新浪行业汇总（仅主力口径，界面会明确标注）。

## 下载与安装

- 国内从 [Gitee Releases](https://gitee.com/jzq301/fundDesk/releases) 下载 macOS universal DMG 或 Windows x64 NSIS 安装包；GitHub Releases 作为备用。
- macOS 要求 12.0+；Windows 要求 10/11 x64（ARM64 通过系统模拟运行），首次安装可能需要联网下载 WebView2。
- 当前 macOS 包为 ad-hoc 签名、未公证；Windows 包未做 Authenticode 签名。系统可能提示，请先核对 `SHA256SUMS.txt`。

详细步骤、截图和常见问题见[使用指南](docs/guide/使用指南.md)。

## 官网

官网：<https://funddesk-app.pages.dev>

官网源码、构建脚本和部署配置单独私有维护，不在本仓库。

## 行情数据

基金看板启动后自动使用内置行情接口，安装后联网即可使用，无需配置。

## 文档

- [使用指南](docs/guide/使用指南.md)
- [网页版账号与手动同步](docs/guide/网页版账号与同步.md)
- [移动端技术方案与 UI 设计（v1.0，Android 1.1.0 实现基线）](docs/移动端方案.md)
- [Android 界面热更新](docs/移动端热更新.md)
- [安卓版全量页面设计（38 屏交互稿，已实现）](docs/mobile-prototype/android/index.html)
- [移动端开发计划（v0.4，Android 首版已验收）](docs/移动端开发计划.md)
- [内置数据源配置（开发维护）](docs/guide/数据源配置.md)
- [数据来源与开源合规评估](docs/guide/数据来源与开源合规.md)

以下为跨平台开发阶段记录，包含当时的界面和验证结果。

- [跨平台方案](docs/跨平台方案.md)
- [P0 验证记录](docs/P0-验证记录.md)
- [P1 内核移植](docs/P1-内核移植.md)
- [P2 行情与调度](docs/P2-行情与调度.md)
- [P3 界面迁移](docs/P3-界面迁移.md)
- [P6 安装包、签名与公证](docs/P6-安装包与签名.md)

## 演示数据

`demo/board.demo.json` 包含 8 只虚构持仓，用于截图、文档和功能演示。启动方式：

```sh
mkdir -p .demo-data
cp demo/board.demo.json .demo-data/board.json
FUND_DESK_DATA_DIR="$PWD/.demo-data" pnpm tauri dev
```

演示数据同样使用内置行情接口。不要把真实的 `board.json`、缓存、日志、数据源凭据或持仓截图提交到仓库。

## 数据、隐私与免责声明

- 本软件仅供学习和研究使用，不构成任何投资建议或操作依据。
- 桌面版和 Android 版没有账号系统、自建服务端或遥测上报；自选、持仓和设置只写入本机数据目录。
- 网页版需要手机号注册和密码登录；手机号仅用于登录和账号管理，不接入短信。当前内测开放注册，不需要邀请码；后台可切换为邀请码注册或暂停注册。网页版会生成一个随机设备标识，用于停用账号后的设备拦截；服务端只保存它的 SHA-256。为了账号安全，服务端还会记录登录时间、结果、设备型号、系统版本和 IP 地址，登录日志保留 180 天。该标识不是硬件唯一编号，清除站点数据、换浏览器或无痕模式会生成新标识。网页版编辑默认只保留在当前会话/浏览器草稿中，手动同步后才写入云端账号；恢复文件备份后也需要手动同步，恢复旧云端版本会生成新版本并保留恢复前备份。有未同步修改时页面顶部会显示同步入口，重新打开时会提示恢复本机草稿。
- 行情、净值、估算、披露和期货数据均来自软件内置的第三方公开接口，可能存在延迟、缺失、口径差异或错误；本软件不对其准确性、完整性和及时性作出保证，亦不承担因使用这些数据而产生的责任。
- 数据版权和授权归各自来源所有；本项目不包含行情数据库，也不授权再分发第三方数据。
- 本项目不提供荐股、代客理财或交易服务。MACD/红利评分和买卖点仅供研究记录，请以基金公司、交易所等官方披露为准，谨慎参考。
- 公开使用前请阅读[数据来源与开源合规评估](docs/guide/数据来源与开源合规.md)。

## 许可证

本项目代码采用 [MIT License](LICENSE)。第三方依赖和数据的授权不因本项目的 MIT 许可证而改变，详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。构建产物会在应用资源目录附带 `LICENSE` 和 `THIRD_PARTY_NOTICES.md`。

## 开发

贡献约定见 [CONTRIBUTING.md](CONTRIBUTING.md)。

```sh
pnpm install
pnpm tauri dev
```

Android 工具链：Android Studio 2026.2.3、SDK 37.0、NDK 29、Temurin 17、API 35 arm64 模拟器。SDK、AVD 与 Gradle 缓存位于外接 SSD `/Volumes/Ju SSD/Android/`，构建前需确保该盘已挂载。

构建 Android debug APK：

```sh
pnpm tauri android build --debug --apk --target aarch64
adb install -r src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

构建前会自动执行 `scripts/sync-android-assets.sh`，同步品牌图标。Android 数据位于 App 沙箱 `FundDeskMobile/`，通过完整备份 v4、便携备份 v3、持仓 TSV 与桌面手动互通。当前未创建发行 keystore，APK 仅供内测；完整验收与已知限制见 [Android 1.1.0 验收](qa/2026-12-09-android-mobile/verification.md)。桌面小组件已按产品决定移除，Android 不再提供小组件入口。

Android 前端热更新包使用 `scripts/prepare-mobile-update.sh` 生成并签名，发布步骤、
服务端目录和验证清单见 [Android 界面热更新](docs/移动端热更新.md)。热更新不改变
原生权限或 Rust 内核；这些改动仍需重新构建 APK。

构建 macOS 通用架构 App + DMG：

```sh
scripts/build-macos-dmg.sh
```

构建 Windows x64 NSIS 安装包：

```bat
scripts\build-win-x64.bat
```

## 测试

```sh
pnpm test
pnpm test:table
cargo test -p funddesk-core

# 读取当前桌面版的真实看板做只读往返（不会写回）
FUND_DESK_REAL_BOARD="$HOME/Library/Application Support/FundDeskDesktop/board.json" \
  cargo test -p funddesk-core -- --ignored real_board_roundtrip
```

## 数据目录

- macOS：`~/Library/Application Support/FundDeskDesktop`
- Windows：`%APPDATA%\FundDeskDesktop`
- Android：App 沙箱内 `FundDeskMobile/`，通过应用内数据与备份页面管理，不要求手动浏览路径
- 可用 `FUND_DESK_DATA_DIR` 覆盖，与 Swift 版一致
- 首次启动若新目录没有看板数据，会自动从旧 `FundDesk` 目录复制看板、缓存、备份和自选期货；
  旧目录保留不删除，两个版本此后独立运行。

## 发布说明

- macOS 安装包为 universal 版本，当前使用 ad-hoc 签名，未经过 Apple 公证。
- Windows 安装包为 x64 NSIS，当前未做 Authenticode 签名，SmartScreen 可能提示。
- 发布前请按[公开到 GitHub 前的检查清单](docs/guide/数据来源与开源合规.md#6-公开到-github-前的检查清单)核对许可证、截图和真实数据。
- 应用运行时每 24 小时自动检查更新，发现新版本后侧栏或行情页标题栏会显示入口。「设置 → 关于」支持手动检查和下载安装。发布流程说明见 [检查更新与自动更新方案](docs/P7-检查更新.md)。
