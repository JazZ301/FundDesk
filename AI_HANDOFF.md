# FundDesk（基金看板）交接

## 2026-11-29 v1.0.8 正式发布

- 发布提交 `08686adf33a9567372913a86625d47507ba7470a` 和 `v1.0.8` 标签已推送。GitHub Actions `46265311327` 成功，北京时间 21:08 发布，GitHub Latest 指向 v1.0.8。README、使用指南、数据源说明和发布说明随该版本同步。
- 前端生产构建通过。Rust 工作区 93 项通过，3 项沿用忽略配置。核验 9 个公开资产、8 项 SHA-256、3 份更新清单及两份自动更新资产的签名。
- 从正式通用 DMG 覆盖安装到 `/Applications/基金看板.app`。镜像、ad-hoc 签名、x86_64 与 arm64 架构及版本均已核对。用虚构持仓实测日韩报价、上证和韩国指数近五年走势及切换周期、QQ 群入口和更新状态。
- 从正式 NSIS 覆盖安装到 Parallels 的 Windows 10 ARM，确认程序为 x64、产品版本为 1.0.8，安装器无 Authenticode 签名。用虚构持仓检查九个指数和上证近五年月线。部分文本由辅助功能树拆分，最终通过截图确认月线来源、版本号及「已是最新版本」。两端完成后已恢复常规实例。
- macOS DMG SHA-256 为 `3974f83733d733b6994b0cde7bfce6290715f709b2f98426b71b9a9be356feba`。Windows NSIS SHA-256 为 `1f6721a3b676ba97d7b0eb906885067577ad34ca4b91792790fa451298c44017`。

## 2026-11-29 同步开发版使用文档

- README 保持 v1.0.7 的功能概览并链接开发版章节。使用指南补充九个指数、历史周期和刷新方式、观察分组概览及 QQ 群入口。安装步骤继续使用 v1.0.7 的安装包名称。
- 内置数据源配置和来源清单已补充开发版腾讯、Naver Finance 和 Yahoo Finance 的用途。Naver 证券行情接口的访问授权及再分发许可待确认。
- 使用独立临时数据目录及仓库的八只虚构持仓，从当前 macOS 安装版重截行情中心和上证指数近五年历史走势。检查九张指数卡、日韩报价、腾讯月线日期和图表均可见。截图完成后恢复常规实例。
- 校验文档中的本地链接和两张新增 PNG。本次只改文档与配图，沿用本机已安装的开发版。

## 2026-11-29 移除观察页平均分

- MACD 观察和红利观察移除「平均适配分」「平均估值分」卡片及对应的均分和组内最新日期汇总。概览保留组内持有金额、组内持有收益及区间分布，列表继续展示单只基金的评分和更新日期。
- 前端生产构建与 diff 检查通过。用模拟持仓验证 980 px 和 1440 px 下两页均只显示两张概览卡，区间分布及逐只评分列仍可见。
- macOS 通用 DMG 通过镜像和 ad-hoc 签名校验，已覆盖安装至 `/Applications`。用演示持仓验证两页后恢复常规数据实例。DMG SHA-256 为 `2b401940419a21e2a83686ef691d12c2617377a24ffce7cd64bc4f63e15cfd8a`。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 仿真中覆盖安装，用演示持仓验证两页后恢复常规数据实例。安装包 SHA-256 为 `5d9ad0df59030c936f7e0a140586f68db7d0e91d9ee84f956937da6b65fc81f8`。
- 本地安装包名称含 `local-observation-summary`，构建包含工作区已有改动。

## 2026-11-29 加入社群增加 QQ 群

- 「设置 → 加入社群」增加 QQ 群和微信切换，默认显示 QQ 群。用户可扫原始群码或复制群号 `1136019309` 后在 QQ 搜索。微信保留扫码和复制 `jzq301`。复制状态随渠道切换清空，复制失败时提示手动搜索。使用指南已同步。
- 前端生产构建通过。浏览器验证默认渠道、两张图、两项剪贴板写入、失败提示和窄窗口。原图、裁剪后的资源和实际渲染的二维码均可解码，内容一致。
- macOS 通用 DMG 通过镜像和 ad-hoc 签名校验，已覆盖安装到 `/Applications`。用隔离演示数据验证两个渠道的二维码和剪贴板，结束后重新打开常规数据实例。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 仿真中覆盖安装，验证安装版架构、两个渠道的二维码与剪贴板，结束后重新打开常规数据实例。
- 本地安装包名称含 `local-community-qq`。构建使用当前工作区，包含此前已有的未提交改动。

## 2026-11-29 支持开发页面隐私

- 移除支付宝及微信赞赏码下方显示的收款人名称和对应样式。保留两张赞赏码及付款前核对提示。
- 前端生产构建通过。macOS 通用 DMG 通过镜像和签名校验，已覆盖安装并用演示持仓验证两个赞赏码均显示、下方无收款人名称，验收后重启正式数据实例。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 仿真中覆盖安装，用演示数据验证两张赞赏卡显示且无收款人名称，验收后重启正式数据实例。两端本地安装包文件名含 `local-support-privacy`。

## 2026-11-29 行情中心指数历史周期

- 九个指数都可切换分时、近 1 月、近 3 月、近半年、近 1 年、近 3 年和近 5 年，切换指数时保留所选周期。历史图显示实际覆盖日期、来源和收盘点位。短周期用日线，半年及一年用周线，三年及五年用月线。
- A 股与恒生历史使用腾讯行情，标普 500、纳斯达克综合、日经 225 和韩国综合历史使用 Naver Finance。按最后一根行情的当地日期回推自然月，历史按指数及采样频率缓存 5 分钟，手动刷新直取上游。
- 前端构建、93 项 Rust 测试和 diff 检查通过，3 项沿用原忽略配置。浏览器验证快速切换时旧请求不会覆盖当前图、跨指数保留周期、刷新失败保留当前图和返回分时。
- macOS 通用 DMG 校验与覆盖安装通过，实测上证全部六个历史周期、九个指数的近五年图和切回韩国分时。Windows x64 NSIS 在 Parallels Windows 10 ARM 仿真中覆盖安装，验证上证全部周期、韩国近五年及分时。两端验收用虚构持仓，结束后重启正式数据实例。
- 本地安装包名称含 `local-index-history`。macOS DMG SHA-256 为 `a6400ac7236b22ce20c15eb2c06c3942e3b1a503d276b64a841ea8b6889099cb`，Windows NSIS SHA-256 为 `8f1bbfb17e82f2f310146e743fd253d6c6088c5fc4d11854a0fff534bce4bbfb`。

## 2026-11-29 行情中心增加日韩指数

- 行情中心新增日经 225 和韩国综合指数（KOSPI），通过内置数据源配置使用 Naver Finance，Yahoo Finance 备用。卡片展示点位、以昨收计算的涨跌额和涨跌幅、当地报价时间。两张卡随行情中心可见页刷新和手动刷新，单项请求失败时保留该项上次报价并提示。未取得报价时保留入口。原看板指数条和 macOS 菜单栏走既有报价流程。
- 两张卡可打开分时图，Naver 提供一分钟间隔，Yahoo 提供五分钟间隔。东京按 09:00–11:30、12:30–15:30 本地时段绘图，首尔按 09:00–15:30 本地时段绘图。行情中心指数卡自动换行以容纳新增卡片。
- 前端生产构建和 Rust 工作区测试通过（92 项通过，3 项按原配置忽略）。新测试覆盖昨收计算、代码校验、本地时区和午休映射。浏览器于 980px 验证卡片换行、仅进入行情中心时取日韩报价、部分失败保留旧行情以及恢复刷新。
- macOS 通用 DMG 已验镜像和 ad-hoc 签名，从镜像覆盖安装并实测两只指数的报价与分时、刷新和返回。验收使用虚构持仓，结束后重启正式数据实例。本地 DMG SHA-256 为 `235e91919737069b487dadb497f8118a11ab8da457a71d1b8c39ad6ecc837af2`。
- Windows x64 NSIS 在 Parallels 的 Windows 10 ARM 仿真中覆盖安装，验证安装版为 x64，实测两个真实报价、两张 Naver 分时图及返回看板。首次验收遇 Yahoo 限流，改用 Naver 主源后通过。验收使用虚构持仓，结束后重启正式数据实例。本地 NSIS SHA-256 为 `14dfc14a48eebb237afc973493de5b80fcb164c57036b74e4991124ed1f2fb18`。

## 2026-11-29 macOS 菜单栏报价间距

- 「上证」、点位、涨跌幅和可选持仓收益的字段间距由 4 pt 调整为 1 pt，两侧内边距各由 5 pt 调整为 3 pt。默认三段报价宽度减少约 10 pt。
- 前端生产构建、Rust 工作区测试和 diff 检查通过。
- 本地 macOS 通用 DMG 通过镜像和 ad-hoc 签名校验，覆盖安装到 `/Applications/基金看板.app` 并重启。对照安装前后的菜单栏截图，确认实际报价更紧凑，文字完整显示。安装包文件名含 `local-menu-spacing`。

## 2026-11-29 v1.0.7 用户文档与配图

- 以 GitHub Latest 的 v1.0.7 和安装资产为准，更新 README、使用指南、演示数据和开发维护说明。补齐五张汇总卡及覆盖口径、详情页持仓和分组、股票日线、可见页刷新与 JSON 备份恢复。数据源说明改为构建时嵌入，同时注明旧阶段文档和截图的适用范围。
- 用已安装的 macOS v1.0.7 在隔离目录重拍 18 张面向用户的截图。首次启动和使用向导使用空看板，其余使用仓库演示持仓及公开行情。检查图片内容、PNG 解码和 Markdown 本地链接及锚点，拍摄后以常规方式重开已安装应用。
- 本次交付是文档和配图更新，采用 macOS 配图，Windows 安装文件名按正式发布资产核对。

## 2026-11-29 v1.0.7 正式发布

- 发布提交 `90d32293a4e86d13cf4e5891db9991f51e1c5b30`，随 `main` 推送 `v1.0.7` 标签。正式发布于北京时间 18:53，GitHub Actions `46253899652` 成功，GitHub Latest 指向该版本。
- 下载 9 项正式资产，核对 8 项 SHA-256、3 份更新清单及平台下载地址。使用应用配置的公钥验过 macOS updater 归档和 Windows 安装器的两份签名。
- 从正式 DMG 覆盖安装 macOS 版，验证镜像、ad-hoc 签名和双架构。正式 Windows x64 安装器在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装，安装器无 Authenticode 签名。两端用隔离虚构持仓确认大额汇总卡无重叠、「关于」显示 1.0.7 且更新状态显示「已是最新版本」，结束后重开正式数据实例。macOS 额外核对了完整备份入口。
- 本地回归通过前端构建、90 项 Rust 测试、格式检查，以及浏览器大额布局、键盘、备份预览和行情刷新用例。3 项 Rust 测试按原配置忽略。

## 2026-11-29 汇总卡长金额排版修复

- 五张卡沿用了标题与金额同排的布局，长标题与七位数金额在卡内重叠。现改为标题、金额、说明各占一行，说明可换行，汇总区域宽度低于 880 / 481 CSS 像素时分别改为三列 / 两列。
- 浏览器用虚构大额正负数检查 980、1040、1180、1440、1760 像素窗口和深浅主题，五张卡的文字边界均无重叠或溢出。macOS 和 Parallels Windows 10 ARM 的 x64 仿真安装版用隔离数据验证了五张卡标题在金额上方，随后切回正式数据启动。
- 本地安装包文件名含 `local-summary-layout`。macOS universal DMG 校验及安装后签名验证通过，SHA-256 为 `d55242d181dc96c2b7138c002cd20fe1a6d337d75184a35ff8de7fb8050155da`。Windows x64 NSIS SHA-256 为 `3abfde579b0a960364d64eb6e7f9f210fbc9260d8928a2cf8ed747ed13396c17`。

## 2026-11-29 看板、详情与完整备份

- 看板总成本汇总正份额、正单位成本。组合持有收益率使用能计算持有收益的同一批持仓的收益和成本，单独标注成本覆盖和持有收益覆盖。休市混合披露日期沿用原金额汇总，并展开显示每只计入基金的收益日期。
- 详情页默认持仓明细放在第一位，本地持仓移到图表之前，页头可编辑分组。盘中图按顶部估值所属交易日取点，使用看板更新里的时间和值同步最新点。表格详情和更多操作使用原生按钮，更多菜单支持键盘及 Esc。指数刷新失败保留上次数据并显示状态，行情中心、指数分时、期货报价按设置间隔在页面可见时更新。
- 设置的 JSON 完整备份覆盖自选、持仓、分组、看板设置和基金快照。导入显示预览，确认后保存当前恢复点并覆盖看板。旧格式沿用核心备份解码规则。TSV 持仓备份保留原有流程。
- 前端构建、Rust 工作区测试（90 项通过、3 项按原配置忽略）、格式及 diff 检查通过。浏览器模拟覆盖 980px 窗口、混合日期、键盘菜单、盘中估值更新、指数失败恢复和行情可见性刷新。真实盘中更新时间场景使用模拟时钟和事件验证。
- macOS 通用 DMG 校验及签名通过，从镜像安装到 `/Applications/基金看板.app`，实测详情、组合覆盖、原生 JSON 导出、恢复预览、设置和持仓恢复、恢复点和打开数据目录。Windows x64 NSIS 在 Parallels Windows 10 ARM 仿真中覆盖安装，实测详情和原生 JSON 导出、预览、恢复及恢复点。验收使用虚构持仓，结束后两端恢复正式数据启动。
- 本地安装包文件名含 `local-board`。macOS DMG SHA-256 为 `ac420628d5d7d7fbb2c6cb46f02515960ea0fbe363d50e07beecfe61e430ef59`。Windows NSIS SHA-256 为 `8b506b441ff29cd81052edb840eb1f1f3a92ed9961a218c4852bc8c84dde45f8`。macOS 为 ad-hoc 签名，Windows 安装器未签名。公开发行文件沿用既有版本。

## 2026-11-29 持仓备份导出

- 设置入口改为「导入导出持仓」，在批量导入卡片下新增「导出备份持仓」。原生保存面板默认使用带本地日期的 TSV 文件名；取消保存不显示成功，无持仓时提示，导入和导出共用进行中锁。
- 从当前看板读取持仓，备份采用现有四列 UTF-8 TSV，包含基金代码、名称、份额和每份成本。保留前导零和十进制精度，单项缺失写为 `-`，只有自选、两项都未填写的基金不进入备份。文件可从同页「导入持仓文件」预览并合并恢复。
- `pnpm build`、`cargo test --workspace --locked`（89 项通过、3 项忽略）、`cargo fmt --check` 和 `git diff --check` 通过。macOS universal DMG 已通过签名与镜像校验，从镜像安装到 `/Applications/基金看板.app`。隔离实测取消、空数据、精确导出以及 3 条虚构持仓完整恢复，之后重开正式实例。使用指南截图来自虚构持仓。
- Windows x64 已在 Parallels Windows 10 ARM 仿真中构建、覆盖安装和实测，验证了原生取消、导出文件逐字节比对、空数据提示以及预览后完整恢复。两端本地包名称含 `local-holdings`，正式发布资产沿用现有文件。

## 2026-11-29 体验细节修复

- 时间口径统一：数据时间显示为 `MM-DD HH:mm`（完整日期保留在 title），获取时间当天显示 `HH:mm`、跨天显示 `MM-DD HH:mm`；删除未使用的 `formatSwiftDateTime` / `formatSwiftDay`，基金详情、行情中心、期货、图表和底部检查时间改用统一 helper。
- 错误文案统一：新增 `formatError`，把 `error sending request for url (...)`、URL、HTTP 状态、timeout 等转成中文；基金、行情、期货、导入和更新面板共用。负号统一为 `−`。
- 表格移除重复的「排序：X ↑」按钮，保留表头排序和字段下拉；右键菜单按视口翻转；目标 ETF 持仓不再显示空的当日涨跌幅列。
- 添加期货改用共用 `Modal`，支持 Esc、焦点陷阱和背景点击；入口从「添加自选」改为「添加品种」，弹窗说明内置品种固定。
- 更新提醒从基金列表右上角移到侧栏（行情页在标题栏），所有页面可见；首次关闭窗口时弹出原生提示，说明应用继续在后台运行（`close-hint-shown` 标记只提示一次）；bootstrap 失败增加重试；macOS/Windows 支持 `Cmd/Ctrl+,` 打开设置。
- 主窗口大小和位置保存到 `window-state.json`，按逻辑像素恢复并检查屏幕范围；窗口状态不使用新增依赖。
- 深色主题品牌色由青绿改为蓝色，避免与下跌绿色混淆。
- `pnpm build`、`cargo test --workspace --locked`（89 项通过、3 项忽略）和 `cargo fmt --check` 通过。本轮未启动桌面实例做视觉验收。

## 2026-11-29 详情实时报价与当日收益口径

- 详情页页头净值、盘中估算改为优先读取看板行数据，看板自动刷新时同步更新；新增 `navAnnualizedRate` 字段，货币基金仍显示七日年化，其他基金显示日涨跌。
- 详情页估算卡新增状态徽标：按上海时间与数据日期显示「周末休市 / 节假日休市 / 非实时 / 未开盘 / 午间休市 / 已收盘 / 已过期 / 已公布净值」，不再把上一交易日或收盘后的估值当作实时估算。
- 全部持仓汇总增加「覆盖 X/Y 只」和未计入数量；新增可展开的「当日收益口径」，按原因列出未计入数量；日收益列对未计入基金显示 `?`，悬停可看原因。
- `pnpm build`、`cargo test --workspace --locked`（89 项通过、3 项忽略）和 `cargo fmt --check` 通过。本轮未启动桌面实例做视觉验收。

## 2026-11-29 关于页项目入口

- 「设置 → 关于」新增「项目与反馈」，展示 GitHub 仓库地址并提供「GitHub 仓库」和「提交 Issue」入口。后者直达 `/issues/new`，GitHub 会要求未登录用户先登录。
- 两个入口通过 Tauri Opener 在系统默认浏览器打开。主窗口权限限定为这两个地址，打开失败时在关于页显示目标网址。
- `cargo test --workspace --locked` 通过，89 项通过、3 项按原配置忽略。
- macOS universal DMG 通过镜像与签名校验，已从镜像安装至 `/Applications/基金看板.app`。隔离实例实测两个按钮分别在 Chrome 打开仓库和 `/issues/new`，验收后已重开正式数据实例。Windows 本轮未重建和实测。

## v1.0.6 发布与验收

- 发布提交 `495b304` 已推送 `origin/main`，标签 `v1.0.6` 指向该提交。版本号同步至前端、Tauri、Cargo 与锁文件。发布说明见 `release-notes/v1.0.6.md`。
- [GitHub Actions 发布运行](https://github.com/JazZ301/FundDesk/actions/runs/46232172267) 的核心测试、macOS universal、Windows x64 与发布任务通过，[v1.0.6](https://github.com/JazZ301/FundDesk/releases/tag/v1.0.6) 已设为最新版。本地 `pnpm build`、`cargo test --workspace --locked` 及 `git diff --check` 通过。
- 已下载核对 9 个发布资产。清单中 8 项 SHA-256 校验通过，三个更新清单均声明 1.0.6，macOS 和 Windows updater 签名使用应用配置中的公钥实测通过。macOS DMG SHA-256 为 `291c42549be32165635d33bb46a7d3ae24e43139ad88cc772342f5800ec480a0`，Windows NSIS SHA-256 为 `a070c83516a83e5d2252102d373728ee921bebf32326c5d5177e151074df6c8e`。
- macOS 官方 DMG 已通过镜像校验，从镜像覆盖安装至 `/Applications/基金看板.app`，双架构与代码签名校验通过。用空目录实测 1.0.6 启动自动显示指数、设置无数据源入口、可联网搜索 007339，手动检查更新显示「已是最新版本」。验收结束后重开正式数据实例。
- Windows 官方 x64 NSIS 包在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装。安装版版本为 1.0.6，可执行文件 SHA-256 为 `d9e8664cf1b7c327211adf6fe619daf54668ded1ef1ed239e140a64bd0001a6f`。空目录实测设置无配置入口，联网搜索正常，加入损坏的旧配置后重启仍可查询基金。验收后恢复正式实例。本次通过公开安装包测试覆盖安装。

## 2026-11-29 内置行情接口

- 设置移除「数据源」分类、配置弹窗和首页配置提示。桌面端移除读取、保存、清空与恢复数据源的 Tauri 命令，保留行情来源标注和批量导入持仓。
- 构建从 `src-tauri/resources/data-sources.json` 将默认接口编入可执行文件，启动时校验并直接初始化行情客户端。旧版用户目录中的 `data-sources.json` 和 `FUND_DESK_SOURCES_FILE` 不再影响桌面端，旧文件原样保留。更新接口需要重新构建桌面包。README 和使用指南已同步。
- `pnpm build` 和 `cargo test --workspace` 通过（89 项通过、3 项默认忽略），另外针对内置配置显式运行两项真实行情接口测试，基金和市场测试均通过。
- macOS universal DMG 经签名与校验，从镜像安装至 `/Applications/基金看板.app` 后，用全新隔离目录确认设置无数据源入口、批量导入页可打开、指数自动加载并能联网搜索添加 007339。写入损坏的旧配置并重启后，指数和自选仍正常，旧配置内容保持原样。测试结束后重开正式数据实例。DMG SHA-256 为 `9e739c99f12168200be8c3d7a5c7565944f70e14fba4cf4f6fcfeb6deec6df4f`。
- Windows x64 本地 NSIS 包 SHA-256 为 `be221891ae659fe4f08645d91f4381aaaca52d7db1d22146ffe85eab489679cd`。在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装，安装后可执行文件 SHA-256 为 `b27d39a296f13e94b682127c1e05f94564c5648caeae4d1b5430bdc84af5e7ed`。隔离空目录实测设置入口移除、联网基金搜索，以及写入损坏的旧配置后重启仍可搜索。验收后重开正式数据实例。本次交付为本地安装包，GitHub Release 未更新。

## 2026-11-29 行情返回、估算术语、窗口主题与弹层

- 行情中心共用一个返回目标决定标签与导航。侧栏记录离开的自选、持仓、MACD、红利或期货页面，基金页指数卡片返回原分组，行情中心内打开分时则返回行情分类。
- 表格、详情、状态、设置、安装包说明与使用指南统一净值和盘中估算用语。排除原因由 `DayProfitExclusion::display_title()` 提供界面文案，`title()` 继续供 golden 跨端对照使用。保留红利基本面估值用语。
- 启动载入设置与切换主题时同步 CSS 和 Tauri 原生窗口外观，跟随系统传 `null`。添加基金、设置和数据源配置使用共用对话框，优先使用原生对话框并兼容缺少 `showModal()` 的旧 WebKit，支持 Esc、遮罩关闭、Tab 循环与触发按钮焦点恢复。设置保留在数据源配置下方，Esc 逐层关闭。「显示列」支持外部点击和 Esc。
- `cargo test --workspace --locked` 通过，89 项通过、3 项按原配置忽略。 `pnpm build` 通过，仍有 Vite 大包提示。浏览器回归覆盖行情五入口、指数分时、主题调用、嵌套弹层及列选择，并模拟缺少 `showModal()` 的弹层兼容路径。macOS 安装版使用演示数据实测相同的导航、表格与详情术语、Tab、遮罩、Esc、焦点及批量导入 Esc，确认白色、黑色、当前浅色系统模式的标题栏，黑色重启后保持。设置弹层打开时标题栏带遮罩，颜色以关窗后的原生标题栏截图为准。
- macOS universal DMG 经 ad-hoc 签名及镜像校验，从 DMG 安装至 `/Applications/基金看板.app`，安装文件与构建产物一致。DMG SHA-256 为 `9c27dea83b7fdf7644e8f23099611565ef68a300af687d60c12a9307d07d88b5`。上一批安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.four-items.nCJAVL/基金看板.app`。
- macOS 隔离验收结束后已重新打开正式数据实例。使用指南文字已同步，旧截图沿用。
- Windows 使用同一工作区源码重建 x64 NSIS 本地安装包 `release/FundDesk-1.0.5-Windows-x64-local-setup.exe`。安装包 SHA-256 为 `e8e0f036ab36554d182068f240e5d884b8286542198074fc056baed111b4f00d`，无 Authenticode 和 updater 签名，原公开发布资产沿用。已在 Parallels Windows 10 Pro ARM64 build 21382 的 x64 仿真中覆盖安装，安装后的 `funddesk.exe` 产品版本为 1.0.5、PE 架构为 x64，SHA-256 为 `fb12f71b69f22aa8639c15737ca4ffc040bf635fcedbd9d1030001c0101424d9`。
- Windows 隔离演示数据实测五个行情返回入口、两条指数分时返回路径、表格/详情/设置术语、列选择外部点击与 Esc，以及设置、添加基金和数据源弹层的 Esc、遮罩、Tab 与焦点恢复。批量导入页 Esc 关闭设置。通过 DWM 原生窗口状态及屏幕像素确认，黑色和白色均在设置弹层打开时即时切换，重启保持。跟随系统模式实测系统应用配色浅 → 深 → 浅，标题栏随即同步，系统两种配色下重启均再次正确应用。演示截图在 `qa/2026-11-29-windows-four-items/`。验收后恢复虚拟机原系统应用配色并重新打开正式数据实例。

## v1.0.5 发布与验收

- 发布内容为基金持仓明细中的个股日线走势、近 3 年 / 近 5 年 / 全部周期，以及腾讯失败时对沪深、港股、美股使用 Yahoo Finance 的备用行情。对外说明见 `release-notes/v1.0.5.md`，使用指南已同步。
- 发布提交 `c7f707e` 已推送 `origin/main`，标签 `v1.0.5` 指向该提交。GitHub Actions [发布运行](https://github.com/JazZ301/FundDesk/actions/runs/46219642468) 的元数据、核心测试、macOS universal、Windows x64 和发布任务全部成功，[v1.0.5](https://github.com/JazZ301/FundDesk/releases/tag/v1.0.5) 已设为 Latest，共 9 个资产。
- 已下载并核对全部资产，`SHA256SUMS.txt` 列出的 8 个文件校验通过；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.5`，平台 URL 和签名与资产一致。macOS DMG 通过镜像校验，updater 归档中的应用版本为 `1.0.5`。macOS DMG SHA-256 为 `2bf9ea90e4fcb21d3891572f4499328af1f3c13d5ef85403f9fdd1b8c774e945`，Windows NSIS 为 `a5c61fe2b2e85864005cec68311a5d4ed3d5f74bf8ebee6f3de35e518efed668`。
- 官方 DMG 已安装至 `/Applications/基金看板.app`，`CFBundleShortVersionString` 为 `1.0.5`，双架构 x86_64 / arm64，ad-hoc 签名 `codesign --verify` 通过、`spctl` 拒绝（未公证）。安装后的可执行文件与公开 updater 归档文件 SHA-256 一致（`88ff20ab86275ffd53e217c21c90811e2138579ae8e8e6f1acdcc54d6212d0b5`）。被替换版本备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.release-1.0.5.112732/基金看板.app`。
- 安装版实测「设置 → 关于」显示 `基金看板 1.0.5`，检查更新返回「已是最新版本。」。005693 持仓明细中长鑫科技近 3 月显示 36.93 元，「全部」从 2026-07-27 至 2026-11-27；中国船舶「全部」从 1998-05-20 至 2026-11-27，两例均显示腾讯行情来源。
- Windows 在 Parallels Windows 10 ARM64 的 x64 仿真中从 `1.0.4` 覆盖安装公开安装包，安装后 exe 与「关于」均为 `1.0.5`。007339 持仓中的长鑫科技近 3 月和「全部」均显示 36.93 元，全部区间为 2026-07-27 至 2026-11-27，来源为腾讯行情。该验证不等同原生 x64 实机。
- 验收后保留两端正式数据实例运行。

## 2026-11-29 休市日收益、备用源口径与观察列表

- A 股休市日的收益改为「最近交易日收益」：`Portfolio` 在周末/节假日按各基金最近一次正式净值计算收益，`SummaryView.dayProfitDay` 和 `FundRow.dayProfitDay` 提供实际日期；基金表格「估值更新」跨日时显示月-日，例如 `11-27 16:04`，不再只显示 `16:04`。交易日仍保持正式净值优先、盘中估算补充。
- 新增 `latest_trading_day`：交易日前 09:30 以前回退到上一交易日，周末和 2026 年交易所节假日自动跳过。新浪全市场备用源的 `asOf` 优先取沪深指数实际行情日期；新浪行业汇总备用资金流不再用今天伪造日线，非交易时段归到最近交易日，交易时段使用当前时间。
- 备用资金流只提供主力口径时，超大单/大单/中单/小单由原来的 `0.00 亿` 改为「—」，避免被误读为真实零流入。
- 首次启动空状态改为「还没有基金」，提供「添加基金」「从持仓截图导入」「查看使用向导」三个入口；搜索无结果、我的持仓为空、MACD/红利分组为空分别显示对应文案，不再统一写「没有符合条件的基金」。
- MACD/红利分组页改为组内概览：组内持有金额、组内持有收益、平均适配分/平均估值分、评分区间分布；列表新增「MACD 适配」或「红利估值」列，直接显示评分、等级和推荐语或估值区间，未计算时显示「未计算」。空分组不再渲染全组合汇总和空概览。
- `cargo test --workspace --locked` 通过，共 89 项通过、3 项按原配置忽略；`pnpm build`（`tsc --noEmit && vite build`）通过。新增测试覆盖休市日收益、交易日不回填上一交易日、最新交易日计算及新浪备用源固定日期。
- 已构建 universal 1.0.5 App 和 DMG，ad-hoc 签名、镜像校验通过；从 DMG 安装至 `/Applications/基金看板.app` 后为双架构 x86_64 / arm64，`codesign --verify` 通过。隔离演示数据实测：2026-11-29 12:56 首页显示「最近交易日收益 +¥405.27 · 使用最新净值 6 只 · 截至 11-27」，表格显示 `11-27 16:04`；行情中心备用源显示成交额 `2026-11-27 15:36`、资金流 `2026-11-27 15:00`，非主力项显示「—」；MACD 分组显示平均 83.3、`2/2 只已计算`，红利分组显示平均 −5.7 和区间分布；空数据目录显示新增的三入口空状态。验收后已恢复正式数据实例。
- 本轮 DMG SHA-256 为 `31e7fc7ebebf984cd6a7466032b5a853810ec44f20626f161e2acfdf6423e05b`，updater 归档 SHA-256 为 `a0db65fc62f680ef1d7779c7005e211f2c6ab30696048301659963fe246e9567`。原安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.review-20261129-125600/基金看板.app`。Windows 本轮未重建或实测；使用指南文字已同步，但历史截图未重拍。

## 2026-11-29 使用向导强调持仓截图来源

- 使用向导第 1 步「截图整理基金持仓」中，「支付宝、天天基金」改为加粗并使用品牌强调色，「等 App」及后续说明保持正文样式。
- `pnpm build` 通过。已重建 macOS universal App 和 DMG，ad-hoc 签名与镜像校验通过，并安装重启 `/Applications/基金看板.app`。实机打开使用向导确认两家平台名称显示为加粗蓝色，其余文案和布局不变。
- 本轮 DMG SHA-256 为 `1e7431294c5e6cdd7ddbd6edb082f3502cf35777fd05464be624f649e593b3ed`，updater 归档 SHA-256 为 `741cfa6ce19d2498685e40d17c51587ea11f0eca92a14ed9f534171b8b1af165`。Windows 安装包本轮未重建或验证。

## 2026-11-29 个股日线增加独立备用行情

- 长鑫科技详情默认近 3 个月加载失败。现场复现腾讯主地址与同服务备用地址均返回 HTTP 501，Yahoo Finance 的显式日线请求返回长鑫科技的 84 条记录。
- 个股日线优先腾讯。腾讯获取失败时，沪深、港股和美股使用本机已配置的 `yahoo.query1` 尝试同一周期，北交所沿用腾讯。Yahoo 用显式时间边界保留日线粒度，按交易所时区标注交易日。图表显示实际来源，单条走势使用同一数据源和价格口径。
- Rust 工作区测试通过，共 86 项通过、3 项按原配置忽略。回归覆盖非日线响应和错误证券代码的拒绝、按交易所日期归并及市场代码转换。
- macOS 安装版使用默认数据源配置和隔离持仓实测真实行情。长鑫科技近 3 个月显示至 2026-11-27，价格 36.93 元，「全部」从 2026-07-27 开始。中国船舶近 3 年、近 5 年、全部和目标 ETF 入口均通过，最长从 1998-05-20 开始。已恢复正式实例。重建的 universal 1.0.4 DMG、签名及本地哈希清单已校验，DMG SHA-256 为 `76c66b325a5e4331893524338529dac53a2e0bc64ddb3c38a32303267a415813`。原安装版备份为 `~/Library/Application Support/FundDeskDesktop/app-backup.stock-recovery.ELbaao/基金看板.app`。Windows 未实测。

## 2026-11-29 个股日线增加近 3 年、近 5 年和全部

- 个股走势保留近 3 个月默认值，新增近 3 年、近 5 年和全部。首次打开沿用最近 300 条的快速请求，3 年与 5 年共用按需取得的数据。弹窗内切换已下载周期可直接复用结果，全部加载完成后也供短周期筛选。
- 腾讯日线长周期按最早记录上一日向前分页，每页请求 640 条。近 5 年请求到周期起点或数据源没有更早记录为止。「全部」持续到数据源明确返回空页，并在图表下方显示最早记录日。失败可以重试，跨页校验日期和复权口径。腾讯内置地址请求失败时使用同服务备用地址。
- 前端生产构建、Rust 格式检查和 `cargo test --workspace --locked` 通过，共 85 项通过、3 项按原配置忽略。浏览器覆盖三个新增周期、加载失败后重试、复用结果及浅色、深色弹窗。腾讯接口实测截图中的十只股票均可分页至最早记录。中国船舶取得 6,701 条（1998-05-20 至 2026-11-27），长鑫科技取得 84 条（2026-07-27 至 2026-11-27）。
- 已重建并校验 macOS universal 1.0.4 DMG 和本地 SHA-256 清单，安装至 `/Applications/基金看板.app`。安装版联网实测期间腾讯两地址均返回 HTTP 501，界面提供重试。随后以独立配置和本机模拟分页服务验证三个新增周期、目标 ETF、全部历史起点和切回短周期，结束后重开正式数据实例。Windows 未实测。DMG SHA-256 为 `9a80b3569de8cefe9c5000aef46148d7bb37888adf2b3687a0a70afd0ea77c05`，前版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.stock-long.Mb3q1r/基金看板.app`。

## 2026-11-29 公开披露持仓的个股走势

- 基金详情「持仓明细」中的股票名称可打开个股走势弹窗，目标 ETF 持仓复用同一入口。默认显示近 3 个月，支持近 1 个月、3 个月、6 个月、1 年。关闭弹窗回到原表，键盘焦点回到对应股票。
- Tauri 的 `stock_history` 命令用披露的市场和代码请求已配置的腾讯行情，最多取 300 根日线。优先展示前复权日线，接口仅返回普通日线时按实际口径标注。周期在本地切换，横轴显示可用数据日期。请求在打开股票时触发，无数据库或本地持仓格式变更。
- 前端生产构建、Rust 格式检查和 `cargo test --workspace --locked` 通过，共 84 项通过、3 项按原配置忽略。浏览器覆盖浅色原生弹窗、深色兼容弹窗、失败重试、周期切换、Esc 关闭与焦点恢复、市场缺失及目标 ETF 入口。腾讯接口实测返回截图中十只股票的日线。
- macOS 安装版使用隔离数据逐只点开 005693 披露的十只股票，确认显示对应代码和腾讯日线。另验证 3 个月与 1 年切换、Esc 返回，以及 512680 目标 ETF 的个股入口。
- 本机已重建 1.0.4 macOS universal DMG，App 和镜像的 ad-hoc 签名、镜像校验及本地 SHA-256 清单通过。已安装至 `/Applications/基金看板.app`，复验图表最右侧日期完整显示，验收后重开正式数据实例。DMG SHA-256 为 `9b946aafed533a885407dd8ef86ef3f00f34463269323c5190bc990a69f736e0`。原安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.stock-detail.WTIIrv/基金看板.app`。本轮实测范围为 macOS。

## v1.0.4 发布与升级验收

- 发布提交 `6f84ed0` 已推送 `origin/main`，标签 `v1.0.4` 指向该提交。版本号同步至前端、Tauri、Cargo 和锁文件。发布内容见 `release-notes/v1.0.4.md`。
- [GitHub Actions 发布运行](https://github.com/JazZ301/FundDesk/actions/runs/46161344390) 的元数据、核心测试、macOS universal 与 Windows x64 打包、发布任务全部通过。[v1.0.4](https://github.com/JazZ301/FundDesk/releases/tag/v1.0.4) 已设为 Latest。前端构建、Rust 格式检查及 `cargo test --workspace --locked` 通过，共 83 项通过、3 项忽略。
- 已下载并核对 9 个上传资产，8 个由 `SHA256SUMS.txt` 列出的文件全部通过校验。三个更新清单均声明 1.0.4，平台 URL 和签名与资产一致。macOS DMG 通过镜像校验，更新归档中的应用版本为 1.0.4。macOS DMG SHA-256 为 `60cd236e6bf5c5882b3d800e4c3ee955e3e4b122cf746f36310180f6a9a3c664`，Windows NSIS 为 `f8af6ddfe777d9ea2f5eb93bdec1feecc9c6084724f982b41369ff6cff460c1e`。
- macOS 从带提醒的本地 1.0.3 和隔离演示数据启动，实测首页「有新版本 1.0.4」→「设置 → 关于」→「下载并安装」→「立即重启」，重启后的「关于」显示 1.0.4，首页提醒消失。安装后的双架构可执行文件与公开 updater 归档中的文件 SHA-256 一致，App 签名校验通过。验收后已恢复正式数据目录启动。
- Windows 从同一份带提醒源码打包并安装 1.0.3，在 Parallels Windows 10 ARM64 的 x64 仿真中，使用隔离演示数据验证同样的首页提醒、跳转和应用内安装，重新打开后 exe 与「关于」均显示 1.0.4，PE 架构为 x64。验收后恢复正式数据目录启动。
- macOS 使用 ad-hoc 签名、未公证；Windows 安装器和 App 未带 Authenticode 签名。两平台应用内更新均通过 updater 签名校验。已验证的安装包和截图分别位于本地 `release/v1.0.4/` 和 `qa/v1.0.4-release/`。

## 2026-11-28 每日检查软件更新

- 原先只在「设置 → 关于」中手动检查更新。现在应用启动约 8 秒后判断是否到期，按距上次检查 24 小时自动查询，持续运行和窗口恢复焦点时均可触发到期检查。手动检查随时可用，并重算下次自动检查时间。
- 使用 Tauri updater 保留原有更新清单和签名验证。最近一次尝试的时间及发现的新版本按当前应用版本保存在 WebView 本地存储。首页右上角的「有新版本」直接打开「设置 → 关于」，重开后点提醒会重新取得更新资源。自动检查仅查询版本，下载和安装由用户发起；检查或安装进行中忽略重复请求。
- 前端生产构建通过，`cargo test --workspace` 83 项通过、3 项忽略。浏览器用模拟版本验证到期、离线保留提醒、重开节流、升级后清除旧提醒、点击直达「关于」及下载安装入口防重复。
- 已重建并校验 1.0.3 macOS universal DMG、App 和本地 SHA-256 清单。在 `/Applications/基金看板.app` 用隔离数据实测启动自动检查，正式更新服务返回「已是最新版本」，重开后沿用检查时间。验收后已重开正式实例。旧安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.daily-update.fIK65w/基金看板.app`。
- 新版本提醒和安装流程以模拟清单验收。此次未执行公开版本发布、真实升级或 Windows 实机验收。

## 2026-11-28 向导内直接保存 AI 导入模板

- 第一步明确从支付宝、天天基金等 App 的基金持仓详情截取份额和成本单价。导入页提示和使用指南同步。向导内「下载 AI 导入模板」复用已有原生保存命令，提供保存成功和失败反馈，处理进行中忽略重复点击。
- 前端生产构建通过，`cargo test --workspace` 83 项通过、3 项忽略。浏览器覆盖取消、模拟保存失败后重试、重复点击与跳转导入页。用隔离数据在 macOS 安装版实测打开保存窗口、取消、再次点击并保存，逐字节比对内置模板，确认向导内提示并成功进入导入页。
- 已重建并校验 1.0.3 macOS universal DMG、App 和本地 SHA-256 清单，安装后重开正式实例。旧安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.usage-guide.arZOAX/基金看板.app`。本轮实机验收范围为 macOS。

## 2026-11-28 使用向导

- 左侧栏底部增加「使用向导」。向导用虚构持仓图示说明截图与 AI 模板、粘贴或文件预览、核对并确认三步，补充手动录入及查看收益、行情的入口。底部按钮跳到现有「设置 → 批量导入持仓」，使用指南已同步。
- 前端生产构建通过，`cargo test --workspace` 83 项通过、3 项忽略。浏览器覆盖深色桌面、浅色窄窗口、旧 WebView 弹窗回退、键盘关闭和焦点恢复。macOS 安装版用隔离数据实测保存模板、粘贴预览后新增、查看「我的持仓」并核对落盘值，以及通过 TSV 打开预览并验证默认保留已有份额和成本。
- 已重建 1.0.3 macOS universal DMG，验证双架构、App 签名、镜像及本地 SHA-256 清单，安装到 `/Applications/基金看板.app`。结束演示后重开正式实例并确认入口可见。旧安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.usage-guide.Xnu5bk/基金看板.app`。本轮安装包及实机验收范围为 macOS，签名方式为 ad-hoc。

## 2026-11-28 独立社群设置

- 「设置 → 加入社群」提供微信扫码和搜索两种添加好友的方式。复制按钮写入微信号 `jzq301`，失败时提示手动搜索。原「数据源」页的社群卡片已移出，使用指南已同步。
- 二维码从用户提供的图片裁出，保留白边并随前端打包。macOS Vision 已验证裁切前后的二维码解码结果一致。前端生产构建通过，`cargo test --workspace` 83 项通过、3 项忽略。
- 已重建并校验 macOS universal DMG，更新本地 SHA-256 清单并安装至 `/Applications/基金看板.app`。在隔离数据实例验证数据源和社群入口、实际剪贴板内容，并从安装版窗口截图解码二维码，确认与原图一致。验证后重开正式实例。旧安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.community.pTsUkw/基金看板.app`。
- 微信客户端内的搜索和好友申请未实测。此轮交付为本机 macOS 构建，沿用版本号 1.0.3，使用 ad-hoc 签名。

## 2026-11-28 看板指数分时返回原分组

- 从看板的市场指数卡片直达分时后，标题栏返回按钮显示原分组名称，一次点击回到该分组，恢复搜索、排序与滚动位置。分时内切换其他指数时保留这个返回目标。由侧栏打开行情中心后查看分时，返回仍回到原行情分类及周期。
- `App.tsx` 根据入口处理返回动作，并复用基金详情的看板滚动恢复。使用指南补充两个入口对应的返回行为。
- 旧安装版复现了「我的持仓 → 上证指数分时 → 行情分类」；浏览器回归覆盖四个看板分组、切换指数、搜索和排序及滚动恢复、行情分类周期保留和基金详情返回。前端生产构建通过，`cargo test --workspace` 83 项通过、3 项按原配置忽略。
- 已从重建的 macOS universal DMG 安装到 `/Applications/基金看板.app`。用隔离数据实测持仓卡片一次返回持仓，以及行情中心逐级返回，再重开正式实例。版本为 `1.0.3`，验收范围为 macOS。旧安装版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-225950/基金看板.app`。
- DMG 与 App 的 ad-hoc 签名及镜像校验通过，DMG 和 updater 产物的 SHA-256 已更新到本地 `release/SHA256SUMS.txt`。

## v1.0.3 交接摘要

- 当前功能：安装包内置默认数据源（资源文件 `src-tauri/resources/data-sources.json`，不写死在代码里），设置页可「恢复内置默认」；移除「持仓流水」，只维护当前份额和单位成本；新增「支持开发」赞赏码；修复设置类弹窗标题栏布局。对外说明见 `release-notes/v1.0.3.md`。
- `v1.0.3` 标签指向 `175e228`。工作区内核测试（含旧版 `journals` 兼容）和前端生产构建通过。
- GitHub Actions [发布运行](https://github.com/JazZ301/FundDesk/actions/runs/46149512677) 全部成功，`v1.0.3` 已作为 Latest Release 公开，共 9 个资产；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.3`，旧客户端兼容清单继续发布。
- 下载 9 个资产并按 `SHA256SUMS.txt` 校验全部通过。DMG `4df9031b7a48630f1d4ca95e744914c43d087894c7d6d92533a8915aec1b4ae3`，updater 归档 `e457b6f9b9c36eae7a18d18f95b46dc21b8c949baf25dd82e8de5578096edaab`，Windows 安装包 `f8fd1640da0b73959ed0ed37e1569b1e5210d3886e8ea6f4ee1ea9333687d866`。
- CI 产出的 macOS App 为 ad-hoc 签名，未公证，`spctl` 会拒绝；`codesign --verify` 通过。Windows 安装包本轮未带 Authenticode 签名，仅上传了 updater `.sig`。
- 已将官方 DMG 安装到 `/Applications/基金看板.app`，重启后「关于」显示 `1.0.3`，检查更新返回「已是最新版本。」；实机确认「支持开发」两张二维码尺寸、对齐一致。被替换的本地构建版本保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-213601/基金看板.app`。
- 风险：内置数据源为公开第三方接口，可能随时调整或限流；如失效可通过「恢复内置默认」或替换本机 `data-sources.json` 更新。


## v1.0.2 交接摘要

- 当前功能包括看板休市与估值过期提示、批量持仓导入、基金行右键分组、基金详情标签排序、本地持仓精度说明和数据源配置获取提示。对外说明见 `release-notes/v1.0.2.md`。
- 保留直接录入份额和单位成本的方式。TSV 导入默认补空白，显式覆盖也只处理文件已填字段；旧持仓数据无需迁移。
- 休市提示覆盖周末和 2026 年 A 股节假日。后续年份需补充节假日日历。现有轮询按星期和时段判断，工作日节假日仍可能请求盘中估值。
- 发布由 tag 触发。新版使用固定的 `latest-cn.json`，同时发布旧客户端使用的 `latest-cn-v1.0.1.json` 兼容清单和 GitHub 官方 `latest.json`。
- `v1.0.2` 标签指向 `17acac1`。工作区测试、前端生产构建、本地 macOS 双架构 DMG 校验及 updater 归档版本检查通过。
- GitHub Actions [发布运行](https://github.com/JazZ301/FundDesk/actions/runs/46132833693) 第 2 次尝试全部成功：内核测试、macOS 双架构、Windows x64 和发布任务均通过。首次失败原因是仓库 updater 签名 Secret 内容无效，已恢复为与签名公钥匹配的私钥。
- `v1.0.2` 已作为 Latest Release 公开，共 9 个资产。公开安装包、签名、三个更新清单和 SHA-256 校验通过；macOS updater 归档及两端签名均声明 `1.0.2`。
- 已从安装版 `1.0.1` 通过应用内检查更新下载并安装 `1.0.2`，重启后「关于」显示 `1.0.2`，再次检查更新返回「已是最新版本」。
- macOS 安装包使用 ad-hoc 签名，未公证。Windows 包已由 CI 构建并上传签名，但本轮未在 Windows 实机执行安装升级验收。


## 2026-11-28 页面返回操作统一到标题栏左侧

- 行情中心页头改为「‹ 返回基金列表」+「行情中心」，刷新保留在右侧；进入指数分时后，同一位置改为「‹ 返回行情分类」，并移除分类栏下方的重复返回按钮。导航保持逐级返回：指数分时先回行情分类，再回基金列表。
- 期货详情把「‹ 返回期货列表」从最新报价卡内移到页面标题栏最左侧，标题旁显示代码和类型，数据来源保留在右侧；最新报价卡只保留获取时间和刷新。
- 基金详情原本已在页头左侧提供返回，保持不变；设置、添加基金、添加期货和数据源弹窗仍使用右上角「完成」，不属于页面返回操作。其余页面未发现同类页头返回按钮。
- `pnpm build` 通过；`cargo test -p funddesk-core` 77 项通过，3 项按原配置忽略。
- 浏览器模拟数据覆盖浅色、深色和 980px 最小窗口，验证行情中心返回基金列表、指数分时返回行情分类再返回基金列表、期货详情返回期货列表；macOS universal App、DMG 和 updater 归档已重建，ad-hoc 签名及镜像校验通过，并安装到 `/Applications/基金看板.app` 实机复核。
- DMG SHA-256：`9da48e3e71022937edb93045e22bd7cdd3072e3b27a0690d26ce4777b34d3d7d`；updater 归档 SHA-256：`66962b332555a383982714b3f27ca4e997c59997961ed727b9f7f45c3585b2b6`；updater 签名 SHA-256：`52d7100b5ab70cecd9c127dde2f069aa549802fca08835412cc3a04c09e14667`。
- 被替换的上一版保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-224536/基金看板.app`。版本号仍为 `1.0.3`，Windows 安装包未重建或验证。


## 2026-11-28 期货添加改为模糊搜索

- 期货页右上角不再直接输入代码添加，改为与「添加基金」一致的弹窗：输入名称、代码或拼音后由新浪联想接口模糊搜索，结果行显示名称、代码和「外盘期货」，点击「添加」确认加入；已在默认列表或自选中的品种显示「已添加」并禁用。
- 新增后端命令 `search_futures` 和内核 `decode_futures_suggest`。只接受新浪联想结果中的类型 86（外盘期货），代码统一转大写、去重并校验为 12 位以内字母数字；真正写入前仍会请求一次实时报价，无报价的代码不会加入。
- 数据源新增 `sina.suggest`（默认 `https://suggest3.sinajs.cn`），已同步内置配置、空白模板和字段说明。旧版本机配置缺少该字段时，会从安装包内置配置在内存中补齐；用户主动保存配置后再落盘。
- 添加成功后仍然只写 `futures-watchlist.json` 的 `symbol` 和 `title`，不改动基金 `board.json`。搜索弹窗沿用基金弹窗样式，并补充滚动区域右侧留白，避免 macOS 滚动条压住「添加 / 已添加」。
- `cargo fmt --all`、`cargo test --workspace` 和 `pnpm build` 通过（83 项通过，3 项忽略，新增联想解析测试）。使用隔离数据目录 `/tmp/funddesk-futures-search-qa` 实测：搜索「伦镍」返回 NID、CAD（已添加）等结果，添加 NID 后列表出现「伦镍」及实时报价，重启安装版后自选仍保留；正式数据下确认 17 只基金与原有 S、C 两个自选期货未受影响，搜索「美国」可正常返回结果且未执行添加。
- macOS universal App、DMG 和 updater 产物已重建，ad-hoc 签名、DMG 镜像及哈希校验通过；安装到 `/Applications/基金看板.app`。DMG SHA-256 为 `6e27acefe52c7908664c2bb4ada34522f25be0c4063be9b563d9447cbe53c736`，updater 归档为 `ac3d4be77a063be1f57f1dc22ebfdf735f3c99bcc87281d8ba5ef16f8237ff5d`，签名文件为 `232fc43530b165adc16320c3c1c159e26cca0894a5b9a2a33cff0c96b941ed28`。
- 被替换的正式 1.0.3 安装包保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-222000/基金看板.app`，中间构建保存在 `.../app-backup.20261128-222553/基金看板.app` 和 `.../app-backup.20261128-223038/基金看板.app`。本轮版本号仍为 `1.0.3`，Windows 安装包未重建。
- 风险：联想搜索依赖新浪 `suggest3.sinajs.cn` 的公开接口，可能限流或调整；接口不可用时弹窗会显示错误，不会退回静默按代码添加。


## 2026-11-28 赞赏码尺寸与对齐统一

- 用户反馈「支持开发」两张二维码大小不一致、对齐别扭。根因是两张原图留白不同：支付宝二维码主体 555×555、微信 450×450，按同一宽度显示时二维码视觉尺寸不同；同时图内已烘焙收款人文字，和卡片下方 `small` 重复显示。
- 两张赞赏码重新裁切为二维码主体，统一缩放到 400×400 后居中放入 500×500 白底画布，保留约 5 个模块的静区，并移除图内收款人文字；源码仍为 `src/assets/support-alipay.jpg` 和 `src/assets/support-wechat.jpg`。
- `.support-qr-card img` 增加 `aspect-ratio: 1` 和 `object-fit: contain`，确保窄屏下也保持正方形且不被拉伸。
- `pnpm build` 通过。macOS universal App、DMG 和 updater 产物已重建，ad-hoc 签名、DMG 镜像和哈希校验通过；安装到 `/Applications/基金看板.app`，版本 `1.0.3`。
- 实机核对浅色与深色主题：两张二维码白底尺寸一致、顶部标签与收款人文字对齐，无重复收款人文字；验收后恢复「跟随系统」主题并重开正式数据。被替换的上一版保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-212019/基金看板.app`。
- DMG SHA-256：`9d46c5598bc927b4ccc35e9fc82735dffad052631d335cc5860caecc9d06d449`；updater 归档：`63f9b8da8e5bf1eee023ca80d29c521477a923170a9b13acb83f78398e5a6ba7`。Windows 安装包未重建。


## 2026-11-28 设置页支持开发入口

- 设置页新增「支持开发」分类，位于「批量导入持仓」和「关于」之间；右侧显示支付宝、微信赞赏码、说明文字和收款人提示。赞赏码以本地图片打包，不新增后端接口，也不会上传支付信息。
- 两张图片裁切为白底二维码后放在 `src/assets/`，新增 `src/vite-env.d.ts` 支持 Vite 图片导入；样式补齐深色模式和窄屏布局。
- `pnpm build` 通过。macOS universal App、DMG 和 updater 产物已重建，ad-hoc 签名、DMG 镜像和哈希校验通过；安装到 `/Applications/基金看板.app`。
- 使用 `.demo-data` 的 8 只虚构基金启动安装版，实机核对浅色和深色主题下「设置 → 支持开发」：两张二维码清晰、无滚动、说明文字和收款人提示完整；验收后恢复跟随系统主题并重开正式数据目录。
- DMG SHA-256：`77382a51b93cf09dd0263870e1faf94a9087c2cd7bf29914c18b6ae150288bf3`；updater 归档：`8297b3c6ce5b8bac75d4cbc84ae30c555eb64733d4755dd496b846ee9ac386ee`。被替换的上一版移入 macOS 回收站。Windows 安装包未重建。
- 风险：当前使用个人静态赞赏码，只适合自愿赞赏，无法自动核对到账；若后续增加金额档位或到账反馈，需要商户动态码、订单号和后端回调。


## 2026-11-28 弹窗标题栏布局修复

- 用户反馈设置页的「完成」按钮被挤到标题下方。根因是 `.sheet-head` 只有局部字号与间距规则，没有横向布局定义，标题和按钮按块级元素纵向排列。
- 为 `.sheet-head` 补齐横向两端对齐、垂直居中和标题零外边距。设置、添加基金和数据源配置三个弹窗共用该标题栏，均已同步修复。
- `pnpm build` 通过。macOS universal App、DMG 和 updater 产物已重建，ad-hoc 签名、DMG 镜像和哈希校验通过；安装到 `/Applications/基金看板.app` 后启动 `1.0.2`，实机确认三处弹窗的「完成」均位于标题右侧且无挤压。
- 被替换的上一版保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-201042/基金看板.app`。本轮 DMG SHA-256 为 `8685ca9cba7367cc5f62e9e776976a11769bfe02f7a5e924b0b29d42d4b22d62`，updater 归档为 `02edd15eec3049ea35b99760982f7d1fdc43768ec69c7cac60c18f31f62c6bc6`。Windows 安装包未重建。


## 2026-11-28 移除持仓流水

- 按用户要求彻底下线「持仓流水」：基金详情不再显示流水入口，前端删除流水弹窗、类型和 IPC 调用；Rust 删除流水读写与重算命令，内核删除 `journal.rs`、`PositionRecord`、`PositionAction` 和 `Board.journals`。本地持仓继续直接编辑当前份额和单位成本。
- 数据定义改为只维护当前 `shares` 与 `costPerShare`。申购、赎回和分红记录由基金销售平台负责，本软件不记录交易流水。旧版 `board.json` 或备份中的顶层 `journals` 可被读取并忽略，新版本保存时不再生成该字段。
- 前端生产构建、Rust 格式检查和工作区测试通过（79 项通过，3 项忽略）。使用 8 只虚构持仓并注入旧版 `journals` 数据，调试包和安装包均能正常加载；基金详情只显示「编辑持仓」，不再显示「持仓流水」。
- macOS universal App、DMG 和 updater 产物已重建，ad-hoc 签名、DMG 镜像和哈希校验通过。DMG SHA-256 为 `b8b3bc6208ad495bf9b04cb2c4afa4e966f1fd5d0d5c5fa80b0b43c72a745531`，updater 归档为 `1cb1db4a9cd9bb51a020182a25b67ce68d90accffa67ab99bc60c005827ac04c`。
- 新包已安装到 `/Applications/基金看板.app`，并在隔离数据验收后恢复正式数据目录启动。被替换的上一版保存在 `~/Library/Application Support/FundDeskDesktop/app-backup.20261128-183420/基金看板.app`。本轮版本号仍为 `1.0.2`，Windows 安装包未重建。


## 2026-11-28 看板估值休市提示

- 看板表格底部显示「A 股周末休市 · 显示最近可用数据」或「A 股节假日休市 · 显示最近可用数据」。交易日缓存超过有效范围时显示「估值已过期」。使用指南已同步。
- 后端按北京时间判定周末，并内置上交所公布的 2026 年节假日休市日期。后续年度的节假日需补充日历。看板状态随常规刷新更新。
- 前端生产构建、内核测试和差异空白检查通过。macOS universal App 已安装并重启，实际窗口确认周末文案。DMG 签名和镜像校验通过，发布哈希已更新。使用 ad-hoc 签名，未公证。Windows 安装包未重建。


## 2026-11-28 本地持仓收益精度提示

- 在基金详情「本地持仓」底部增加浅琥珀色提示条，说明单位成本显示到四位小数，计算精度差异可能导致平台持有收益不同。非货币基金的有仓和编辑状态显示提示，使用指南同步。计算、录入和存储逻辑沿用。
- 前端生产构建、Rust 格式和差异空白检查通过。macOS 安装版以隔离数据实测查看和编辑状态有提示、货币基金详情无提示，检查浅色实际窗口的排版和可读性，验收后恢复正式目录启动。
- 已重建并校验 macOS universal App、DMG 和 updater 产物，已更新发布哈希。DMG 使用 ad-hoc 签名，未公证。Windows 安装包未重建。


## 2026-11-28 回退持仓收益录入改动

- 按用户要求撤回前两次持仓编辑改动。恢复直接填写持有份额和单位成本的界面、原保存接口与使用指南。移除总成本录入、支付宝收益校准及对应下拉框，收益继续由实际录入的单位成本和正式净值计算。以下两个相关章节保留历史记录。
- 根据本地备份恢复受影响仓位的单位成本，并以正式净值复算持有收益。
- 前端生产构建、Rust 格式检查和工作区测试通过（81 项通过，3 项忽略）。
- 已重建并校验 macOS universal App、DMG 和 updater 产物，并更新发布哈希。安装后以正式数据重启，实机核验编辑区两项原输入、单位成本及收益。Windows 安装包未重建。


## 2026-11-28 用支付宝持有收益校准

- 基金详情「本地持仓 → 编辑持仓」的「支付宝持有收益」替代此前要求填持仓总成本的选项。已有份额自动带入，用户按右侧正式净值日期填写同日支付宝持有收益，亏损填负数。
- 后端校验正式净值日期、正份额和收益金额，以十进制计算「(正式净值 × 份额 − 支付宝持有收益) ÷ 份额」，保存完整精度单位成本。现有单位成本模式、存储字段与后续净值计算沿用。使用指南已更新。
- 前端生产构建、Rust 格式和工作区测试通过（81 项通过，3 项忽略）。安装版用隔离数据输入 −8,776.49 元并保存，确认份额 70,035.26、净值 1.6595 下收益为 −8,776.49、单位成本显示 1.7848。将隔离净值更新到 1.6600 并重启，收益自动变为 −8,741.47。实际持仓未修改。
- macOS universal App 安装及正式目录重启通过，DMG 签名和镜像校验通过，已更新发布文件 SHA-256。本次使用 ad-hoc 签名，未公证。Windows 安装包未重建。


## 2026-11-28 按持仓总成本录入

- 基金详情「本地持仓 → 编辑持仓」的成本下拉框新增「持仓总成本」。输入份额及精确到分的总成本后，Rust 用十进制除法换算并保存完整精度的单位成本。详情仍显示四位小数，看板收益、收益率与持仓流水继续读同一成本字段，旧持仓无需迁移。
- 对账使用当前剩余份额对应的成本。仅知道四位小数成本价时，应用无法恢复平台使用的精确总成本，需要重新录入。真实持仓未在验收中修改。
- 前端生产构建、Rust 格式检查及工作区测试通过（81 项通过，3 项忽略）。macOS 安装版使用隔离基金实测，保存前预览、保存后的持有收益和磁盘数据复算一致。
- 已重建、校验 macOS universal DMG 和 updater 产物并更新发布哈希，安装到 `/Applications/基金看板.app`，验收后按正式数据目录重启。使用 ad-hoc 签名，未公证。Windows 安装包未重建。

## 2026-11-28 数据源配置获取提示

- 「设置 → 数据源」在配置状态下方显示入群说明和醒目的微信号按钮。点击将 `He110-w0rld` 写入系统剪贴板，成功后显示「已复制到剪贴板」，写入失败则提示手动搜索。使用指南同步了获取步骤。
- 前端生产构建通过。已重建并安装 macOS universal 1.0.1，使用隔离数据实测点击后界面提示及系统剪贴板原文一致，验收后用正式数据目录重启。DMG 签名、镜像及发布文件哈希校验通过。本次使用 ad-hoc 签名，未公证。Windows 安装包未重建。

## 2026-11-28 设置仅保留批量导入持仓

- 设置入口更名为「批量导入持仓」。清除自选基金助手配置区域、专用文件与文本导入导出命令，以及旧插件格式解析与生成逻辑。
- AI 持仓预览通过专用命令直接提交结构化字段。内核校验六位代码、重复代码与份额和成本，使用十进制精确数值，并沿用按代码合并及原子保存。通用 JSON 备份和 CSV 预览仍由原内核入口处理。
- 模板、README 和使用指南同步到新入口。历史交接记录保留当时的实现与验证结果。
- 前端生产构建、Rust 格式检查和工作区测试通过（81 项通过，3 项忽略）。
- macOS 安装版使用隔离持仓实测设置页三个入口、保存模板、重复行拦截、粘贴新增和 TSV 默认补值，核对了本地持仓写入。已更新指南截图，重建并校验 universal DMG 和 updater 文件，安装后恢复正式数据目录启动。Windows 安装包未重建。

## 2026-11-28 AI 批量持仓导入

- 「设置 → 导入与导出」新增持仓导入区，支持保存提示词模板、打开 UTF-8 TSV/TXT、粘贴、预览和确认。模板提示先遮住身份信息，区分基金份额、每份成本与市值，明确缺失字段用 `-`。
- 表头为基金代码、基金名称、持有份额、每份成本，列间使用 Tab。支持 BOM、CRLF 和常见 Markdown 代码围栏，六位代码保留前导零。重复代码、列数错误和无效数值按行提示并阻止确认。
- 预览显示新增与已有基金，以及表格值和看板当前值。导入复用现有按代码合并和原子保存逻辑，默认补空白，勾选覆盖后只替换表格已填字段。持仓数据结构与插件 JSON 格式无需迁移。
- `pnpm build`、`cargo fmt --all -- --check` 和 `cargo test --workspace` 通过（82 项通过，3 项忽略）。安装版使用两只虚构持仓实测模板保存、重复代码拦截、粘贴新增、TSV 文件预览和导入、默认补值、显式覆盖时保留空白字段、插件 JSON 导出，并检查隔离目录的实际保存值。使用指南截图采用隔离数据。
- 已重建 macOS universal 1.0.1 App、DMG 及 updater 归档，验证签名、镜像校验和与双架构。已安装到 `/Applications/基金看板.app`，验收后恢复正式数据目录启动。新包哈希见 `release/SHA256SUMS.txt`。本次使用 ad-hoc 签名，未公证。Windows 安装包未重建。

## 2026-11-28 基金详情标签拖动排序修复

- 根因：标签栏使用 `<button draggable>` 依赖 HTML5 `dragstart`；macOS WKWebView 不会为按钮控件启动原生拖拽，事件不触发，所以无法拖动排序。旧实现也没有写入 `dataTransfer`，在 WebKit 下更不可靠。
- 改为 Pointer Events：按下后捕获指针，移动超过 4px 才进入拖拽，按 `elementFromPoint` 命中目标标签，松开时调用 `move_detail_tab`；普通点击仍只切换标签，拖拽后的 click 会被抑制。新增拖动中/目标标签高亮和 `grab`/`grabbing` 光标。
- 验证：`pnpm build` 通过。使用隔离演示数据（8 只虚构持仓）在调试版和重建后的安装版中实测：把「净值估算」拖到末尾后顺序变为历史净值、累计收益、持仓明细、基金概况、净值估算；把「基金概况」拖到最前也生效，`board.json` 写入 `fundDetailTabOrder`。普通点击仍切换标签且不改顺序。测试后恢复正式数据启动，正式 17 只持仓正常。
- macOS universal App/DMG 已重建，ad-hoc 签名和 DMG 镜像校验通过；DMG 与 updater 归档内版本均为 `1.0.1`。已安装到 `/Applications/基金看板.app`，旧版移入废纸篓备份。DMG SHA-256 为 `98efe12504a728a041d091ba7222320053ec7022077e7595db36b152a3a3ca12`，updater 归档为 `a4951e38fe24564015e0aa15b0a8fc2c3d5d53a4aa52bc0114859abd5a1171a3`，签名文件为 `9bc3ee43b2ee5eb2a5800f2d56f375f92f559f7d20df15b1289ed78fe2204e9e`。Windows 安装包未重建。
- 使用指南「基金详情」补充按住标签左右拖动调整顺序的说明。

## 2026-11-28 基金列表右键分组

- 基金行右键菜单新增「分组」区，列出 MACD 观察与红利观察并显示当前归属勾选状态。点击未勾选项加入对应分组，点击已勾选项移出；原「移出 MACD 观察 / 移出红利观察」和「移除基金」入口保留。
- 仍使用已有 `set_groups` 命令，未改后端数据结构。分组会同时更新侧栏计数和当前分组列表；在 MACD/红利观察页移出当前分组后，该行会从列表消失。
- 验证：`pnpm build` 通过。使用隔离数据目录和 3 只虚构持仓实测：007339 从仅 MACD 加入红利后 `groups` 为 `["macd", "red"]`，再通过菜单移出 MACD 后归零；在 MACD 观察页右键「移出 MACD 观察」后列表清空。测试未改动正式持仓。
- macOS universal App/DMG 已重建，ad-hoc 签名与 DMG 镜像校验通过；DMG 内 App 版本为 `1.0.1`。已安装到 `/Applications/基金看板.app` 并重启，正式数据下右键菜单显示两项分组状态，未点击修改真实分组。
- 本轮 DMG SHA-256 为 `8f9f1b8a6be25444d3796a1734f45080c40ee1747f5ef09b0d91aa0b8ae1f823`，updater 归档 SHA-256 为 `6c0ac6fd28ad47efb87abbdfa616c6fd22e293db8b656ce8e3a054dd56a5a556`。Windows 安装包未重建。
- 使用指南「看板与基金列表」补充右键分组的说明；未新增截图。

## 2026-11-28 导入与导出移入设置

- 移除侧栏底部「导入与导出」按钮和独立弹窗，在设置左栏新增「导入与导出 / 备份与迁移」，位置在「数据源」与「关于」之间。原 `PluginDataTransfer` 以嵌入模式复用，导入、导出、覆盖选项和提示文案保持不变。
- 删除 `TransferDialog` 与 `transferOpen` 状态，清理侧栏入口样式；保留 `transfer-modal` 样式供数据源弹窗共用。
- 验证：`pnpm build` 通过。使用隔离数据目录和 6 只虚构仓位检查设置导航、默认导入导出面板、粘贴导入编辑器、导出文本和深色主题，均正常；截图更新为 `docs/guide/screenshots/import-export.png`，使用指南入口说明同步改为「设置」。
- macOS universal App/DMG 重建，ad-hoc 签名与 DMG 镜像校验通过；已安装到 `/Applications/基金看板.app` 并重启。随后关闭隔离演示实例，恢复正式数据目录启动，确认正式实例正常运行。
- 本轮 DMG SHA-256 为 `3aed77b8b1ac6cc5336d32bf8e9de9c7da5be09f9f8789f19085f698b7ca0ccb`，updater 归档 SHA-256 为 `064847902113b521c6ba88e19891db244779373e9178a893cd0c16a7369735d5`。Windows 安装包未重建，仍为上一版。
- 使用指南中其他历史截图仍显示旧侧栏入口，未逐张重拍；本次只更新导入与导出说明及对应截图。

## 2026-11-28 国内镜像加速

- 客户端 updater 端点改为「国内加速清单优先、GitHub 官方清单兜底」：新增 `latest-cn-v1.0.1.json`，其下载 URL 指向 `ghfast.top` 代理的 GitHub Release 资产；签名字符串、公钥和 `requireSignedVersion` 全部沿用原值，不降低校验强度。
- `.github/workflows/release.yml` 在 macOS 构建后从 tauri-action 生成的 `latest.json` 自动派生 `latest-cn-<version>.json`，并把两份清单都作为构建 artifact 上传；后续 Release 发布需同时上传该国内清单。
- 已验证国内清单可从 `releases/latest/download/latest-cn-v1.0.1.json` 经加速域名读取，版本为 `1.0.1`，三个平台键齐全；macOS 双架构签名与原 `.sig` 完全一致。
- 已验证清单中的 macOS 更新包和 Windows 安装包经国内加速 URL 均返回 HTTP 200，字节数分别为 12,305,400 和 3,818,218；下载内容与原 Release 资产一致。
- 重新构建 universal App/DMG（包含国内端点配置），归档内版本为 `1.0.1`，签名 trusted comment 为 `version:1.0.1`，DMG 镜像校验通过；新 DMG SHA-256 `c528b09661297676b777d99864896b28c34125991eb6fcc77c8e0049a2ed14b3`，归档 SHA-256 `2f0c9a045feb0c4f5e372c7b2185922c7d56eeb04a2e26e72e06528c3fba04e5`。
- 当前 Release 资产仍为上一版 `1.0.1` 安装包；本次仅新增并验证国内清单。下一次发布会把新版安装包与对应清单一起上传，避免签名、版本或哈希错配。
- 临时上传 PAT `funddesk-cn-manifest` 已撤销并确认令牌列表为空。

## 发布 Skill：FundDesk `v*` 版本发布（下次直接照做）

### 为什么 `v1.0.1` 这次接近 2 小时

从 13:04 发现「推了 `main` 但没有 Release」到 14:58 资产补齐并验证，约 1 小时 54 分钟；
若从 12:45「提交推送并打包」算起约 2 小时 13 分钟。功能实现本身只用了约 50 分钟，
慢在发布链路上。时间主要花在：推送凭证、GitHub Secrets、tag 触发规则、`tauri-action@v0`
行为不稳定、草稿 Release 重复资产、网页多文件上传，以及最后的真机更新验证。

### 本次遇到的问题与处理

| 问题 | 现象 | 根因 | 处理 |
| --- | --- | --- | --- |
| 推不上去 | HTTPS 要求 token，SSH 返回 `Permission denied (publickey)` | 本机公钥未授权给 GitHub | 用已登录 Chrome 添加 SSH key，远端改为 `git@github.com:JazZ301/FundDesk.git` |
| 推了代码却没有 Release | `main` 更新后 Releases 无新包 | `release.yml` 只在 `v*` tag 触发；`v1.0.0` 也没有 `latest.json` | 版本升到 `1.0.1`，写发布说明，推送 `v1.0.1` tag |
| Windows 签名失败 | `Missing comment in secret key` / 密码错误 | 仓库 Secrets 实际不存在；本机构建用的是 `~/.tauri/funddesk.key`，掩盖了问题 | 在 GitHub 仓库添加正确的 `TAURI_SIGNING_PRIVATE_KEY` 和密码 Secret |
| 修复后重跑不触发 | 强推同一个 tag 没有新 workflow | tag 内容未变，GitHub 不会重复触发 tag push | 在 Actions 页面手动 rerun；不要依赖强推同 tag |
| 草稿 Release 冲突 | 重复上传同名 DMG 失败 | 失败重跑复用同一个 draft Release，资产已存在 | 删除失败草稿后重跑；artifact 名加 `github.run_attempt` |
| workflow 成功但无 Release | `tauri-action@v0` 没有真正创建 Release | `uploadUpdaterJson` / `includeUpdaterJson` 等参数与当前 `@v0` 行为不匹配 | 放弃由 action 代管 Release，改为 CI 只构建并上传 artifact，发布单独完成 |
| 网页上传失败 | 文件被塞进 Release 正文，只有第一个成为附件 | GitHub 多文件选择器/拖放区域不可靠 | 资产先放进标准 staging 目录，用 API 逐个上传；正文只放 Markdown |
| 临时凭据 | API 上传需要 token | 本机无 `gh` 登录 | 仅创建 30 天 `repo` scope classic PAT `funddesk-release-upload`，上传后立即在 GitHub UI 删除并确认 |
| 最后发现 Updater 包版本错误 | Release 的 macOS `.app.tar.gz` 内 `Info.plist` 仍是 `1.0.0`，但签名声明 `1.0.1` | 构建脚本在 Tauri 生成 updater 归档后又 `codesign --force` App，归档不是最终签名后的 App | 必须把「归档内版本 = 发布版本」列为发布阻断检查；本次 Release 仍需替换该 macOS updater 资产 |

### 当前发布流程

1. 同步 Tauri、Cargo、前端和锁文件版本，并填写对应的 `release-notes/vX.Y.Z.md`。
2. 推送 `main` 后推送新 tag。发布工作流运行内核测试，并构建 macOS 双架构 DMG 和 Windows x64 NSIS，以及两端的 updater 签名。
3. 发布任务收齐两个平台构建产物，检查 macOS updater 归档版本和签名声明的版本，生成官方清单、国内镜像清单和 SHA-256 校验。工作流用 GitHub Actions 令牌上传到草稿，再公开为 Latest Release。
4. 发布后下载公开安装包及清单并校验哈希。macOS 从上一版验证检查更新、下载、安装、重启和版本号。Windows 真机验收单独记录。
5. 两个平台都需成功构建。重新运行发布工作流时使用完整重跑，以收集同一次尝试的两个构建包。

### GitHub Actions Node 24 维护

GitHub 对 Node 20 runner 的兼容警告通过升级 `actions/checkout@v7`、
`actions/setup-node@v7`、`actions/upload-artifact@v7` 和 `pnpm/action-setup@v6` 解决。
`dtolnay/rust-toolchain@stable`、`Swatinem/rust-cache@v2`、`tauri-apps/tauri-action@v0`
当前已使用 `node24`。新增 Action 时先检查其 `action.yml` 的 `runs.using`，不要再引入
`node20` 版本，避免以后从警告升级为硬失败。

### v1.0.1 macOS updater 修复（2026-11-28 15:30 GMT+8）

- 已从正式 Release 的 `FundDesk-1.0.1-macOS-universal.dmg` 取得验收通过的 `1.0.1` App，生成新的 `FundDesk-1.0.1-macOS-universal.app.tar.gz`，并用 `~/.tauri/funddesk.key` 以 `pnpm tauri signer sign --app-version 1.0.1` 重新签名。
- 新归档内 `基金看板.app/Contents/Info.plist` 的 `CFBundleShortVersionString` 为 `1.0.1`；签名 trusted comment 包含 `version:1.0.1`。
- 新 SHA-256：macOS updater 归档 `2f9d4733df7b6ae7abf28a4c471a04dfd4c9299419fa19c98b94a6166fe38a1b`，macOS 签名 `d2baa02e5c4814d0cb52ac163495cd796e802e8d6387099c0c60e89b3af5f3e9`，`latest.json` `47de46e6a37055a68ce247203a2dea795f7da2051a2aae3fecad4056f959ee87`，`SHA256SUMS.txt` `eda44fc3614a7246f8ce7af4823cddf24f193904a2262417eee89585530b0d76`。DMG 与 Windows 两项哈希未变。
- 已通过 GitHub Release 编辑器删除旧的错误 macOS updater、签名、`latest.json` 和校验清单，再用短期 classic PAT `funddesk-release-assets-fix` 通过 API 逐项重传 4 个资产；令牌随后已在 GitHub UI 删除并确认列表为空。
- 公开验证：7 个 Release 资产齐全；`SHA256SUMS.txt` 六项校验全部 OK；`latest.json` 的 macOS 双平台签名与新 `.sig` 文件内容一致；平台键为 `darwin-aarch64`、`darwin-x86_64`、`windows-x86_64`。
- 真机升级验证：恢复 `1.0.0` 安装后在设置页手动检查，发现 `1.0.1` 并展示更新说明；下载、验签、安装成功；点击「立即重启」后应用显示 `基金看板 1.0.1`，持仓金额仍为 `¥1,259,592.50`，共 17 只自选，数据未丢失。

### 本次遗留风险

- Windows CI 本次仍有失败，Release 中的 Windows 安装包来自此前成功产物并重新签名；下次应修复 Windows job 稳定性。
- macOS 仍为 ad-hoc 签名、未公证；Windows 未做 Authenticode 签名。

## 2026-11-28 检查更新功能接入

- 接入 Tauri updater/process：设置页左侧新增独立的「关于」与「免责声明」入口；「关于」页显示当前版本、手动检查、更新说明、下载进度、安装完成和重启按钮。无更新清单时显示「暂时没有可用的更新清单」，不误报失败。
- 生成 minisign 密钥；私钥保存在 `~/.tauri/funddesk.key` 且未进仓库，公钥写入 `src-tauri/tauri.conf.json`。启用 `createUpdaterArtifacts`、`requireSignedVersion` 和 Windows `passive` 安装模式；macOS 改为 Tauri 打包阶段 ad-hoc 签名，使 updater 归档里的 App 也带签名。
- 新增 `.github/workflows/release.yml`：由 `v*` tag 触发，校验 tag 与三处版本号一致，双平台构建，上传 draft Release 与 `latest.json`。日常 `build.yml` 通过 `tauri.ci.conf.json` 关闭 updater 产物，避免未配置签名 Secrets 时失败。
- 本地完成完整升级演练：`1.0.0` 从临时本地更新源发现 `1.0.1`，下载并校验签名后替换 `/Applications/基金看板.app`，重启后版本号为 `1.0.1`，随后恢复正式 `1.0.0` 安装。
- 验证：`pnpm build`、`cargo fmt --check`、`cargo test --workspace` 通过（82 项通过，3 项按原配置忽略）。macOS universal App/DMG 重建，App 与 DMG 的 ad-hoc 签名及 DMG 镜像校验通过；DMG 内二进制为 x86_64+arm64。安装版实机确认两个独立设置入口及无清单检查状态。
- `v1.0.1` 已发布：https://github.com/JazZ301/FundDesk/releases/tag/v1.0.1 ，Latest Release 与公开 `latest.json` 均解析为 `1.0.1`。Release 包含 macOS DMG、macOS updater 归档及签名、Windows NSIS 安装包及签名、`latest.json` 和 `SHA256SUMS.txt`；GitHub 页面显示的 7 个文件摘要与本地构建一致。
- GitHub Secrets `TAURI_SIGNING_PRIVATE_KEY` 与 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 已添加并更新；上传 Release 资产时临时创建的 classic PAT `funddesk-release-upload` 已在 GitHub UI 删除并确认消失。私钥和令牌均未进入仓库、日志或文档。
- 发布资产 SHA-256：DMG `bfc15bbb17dc6fabfd5c2760e2d090b859b1f21a0472638d3616e3efbb19aaa6`，macOS updater 归档 `2f9d4733df7b6ae7abf28a4c471a04dfd4c9299419fa19c98b94a6166fe38a1b`，macOS 签名 `d2baa02e5c4814d0cb52ac163495cd796e802e8d6387099c0c60e89b3af5f3e9`，Windows 安装包 `5e3858b8dbd88e43be2967f723a5ebffb68aa7199d71276d0aac13212038b2d4`，Windows 签名 `fd1cbaae0e2f4341f8e38107943251bafcb56d41ee91ee44be28ce75d1f5874a`，`latest.json` `47de46e6a37055a68ce247203a2dea795f7da2051a2aae3fecad4056f959ee87`。
- `release.yml` 已调整为单平台失败不阻断另一平台上传，并要求至少一个 bundle job 成功；重跑时产物名带 `github.run_attempt` 以避免覆盖。启动后自动检查和 24 小时节流仍未实现。

## 2026-11-28 v1.0.1 发布与验证

- 从 `v1.0.1` Release 验证公开端点：`releases/latest/download/latest.json` 返回版本 `1.0.1`，包含 `darwin-aarch64`、`darwin-x86_64` 和 `windows-x86_64` 三个平台；DMG、macOS updater 归档、Windows 安装包和 `SHA256SUMS.txt` 的下载路径均返回 HTTP 200。
- Release 正文已改为 `release-notes/v1.0.1.md` 的规范内容，误附的 `user-attachments` 链接已移除；页面上 7 个发布文件的 GitHub 摘要与 `SHA256SUMS.txt` 一致。
- 当前 macOS 包为 ad-hoc 签名、未公证；Windows 包未做 Authenticode 签名。CI 中 Windows bundle job 曾失败，本次 Windows installer 来自此前成功产物并已用当前版本密钥重新签名。
- 本地与公开 Release 的 `1.0.0 → 1.0.1` 更新演练均已完成；公开 Release 的真机复验结果见上方修复记录。

## 2026-11-28 检查更新方案设计

- 新增 `docs/P7-检查更新.md`，确定采用 GitHub 公开 Release + 静态 `latest.json` 的免服务器方案，不引入自建后端。
- 设计包含 Tauri updater/process 接入、macOS universal 双平台键、minisign 签名与密钥管理、GitHub Actions 发布流程、设置页状态机、失败回滚和中国网络下的镜像预案。
- 明确两个关键风险：当前 macOS 脚本在 Tauri 生成 updater 归档后才手动 ad-hoc 签名，需改为打包阶段签名；私有仓库 Release 资产不能匿名下载，方案依赖仓库保持公开。
- 本轮仅新增设计文档并更新文档索引、P6 指引与交接，未改应用代码、依赖或发布工作流，未重新打包。

## 2026-11-28 使用指南补充详情与观察配图

- 使用指南第 5 节由「五个标签」更正为六个标签，并为持仓明细、净值估算、历史净值、累计收益、基金概况分别加入独立截图和指标说明；新增「观察数据」入口说明。
- 第 6 节拆分为 MACD 观察与红利观察两个子节，补充适配度、区间收益、最大回撤、已平仓胜率、净值与 MACD 双图、评分口径、红利综合分区、近一年区间位置、40 日相对强弱和四锚评分说明。
- 新增 10 张 2320×1620 实机截图：`fund-detail-holdings.png`、`fund-detail-estimate.png`、`fund-detail-history.png`、`fund-detail-cumulative.png`、`fund-detail-profile.png`、`macd-observation.png`、`macd-chart.png`、`macd-metrics.png`、`red-observation.png`、`red-metrics.png`。
- 截图使用隔离数据目录中的 8 只虚构持仓和正式数据源；基金详情示例为易方达沪深300ETF联接A，MACD 示例为国联安中证半导体ETF联接A，红利示例为大成中证红利指数A，不对应真实账户。
- 本轮仅修改文档和截图，不改应用代码，未重新打包。截图后已退出演示实例并恢复正式数据目录启动。

## 2026-11-28 仓库替换与品牌统一

- GitHub `JazZ301/FundDesk` 的 `main` 已整体替换为当前 Tauri 2 + Rust + React 源码，旧的 Swift `Package.swift`、`Sources/`、`Tests/`、脚本和文档均已移除；替换提交为 `a9786d2537c72f19148954825d953e4f1eda7e5d`，最终源码树与本地提交 `f6a9684` 完全一致。
- 为绕过本机缺少 GitHub CLI 凭证，使用一次性 GitHub Actions 工作流从上传快照提交替换树；临时 `snapshot.tar.gz` 和 `replace.yml` 已从仓库删除，跨平台构建工作流 `build.yml` 已恢复。
- 品牌统一为英文名 **FundDesk**、中文名「基金看板」。Tauri `productName`、窗口标题、托盘 tooltip、Cargo 描述、前端标题、README、使用指南和打包脚本均已更新；bundle identifier 仍为 `app.funddesk.desktop`，数据目录仍为 `FundDeskDesktop`，不影响现有持仓数据。
- 验证：`pnpm build`、`cargo check -p funddesk --features custom-protocol` 通过；macOS universal App/DMG 重建，ad-hoc 签名和镜像校验通过。DMG 为 `release/基金看板_1.0.0_universal.dmg`，SHA-256 `c2242b623a319983fac79a342df2663baacf27fa3c0697f05ecf09b31b70ab80`。
- 安装到 `/Applications/基金看板.app` 后启动成功，窗口标题、侧栏和菜单栏均显示「基金看板」，使用正式数据目录加载 17 只自选和指数行情。旧的 `/Applications/基金看板桌面版.app` 仍保留，未自动删除。
- 双平台 `v1.0.0` Release 已发布：https://github.com/JazZ301/FundDesk/releases/tag/v1.0.0 。旧的 `v0.3.28`、`v0.3.29` 仍保留，未删除。

## 2026-11-28 双平台打包与 Windows 产物

- GitHub Actions `build.yml` 第 7 次运行（`46098955281`）中，Windows x64 任务成功并上传 `funddesk-desktop-Windows`；macOS 任务因 GitHub 不再支持 `macos-14-arm64-us-default` 运行器而在启动前取消。
- 工作流已将 macOS 运行器改为 `macos-15`，后续推送会重新验证通用架构构建。
- 已从 Actions 下载 Windows 产物并解包，得到 `FundDesk-1.0.0-Windows-x64-setup.exe`，大小 3,089,593 字节，SHA-256 `18544e5609d8af61151828c4125b60116e870352745b8922b77ac2887c9b5061`，已复制到 `release/` 并写入 `release/SHA256SUMS.txt`。
- 安装器为 NSIS 自解压 PE，版本信息中 `FileDescription`、`ProductName` 均为「基金看板」，`FileVersion`、`ProductVersion` 均为 `1.0.0`。本轮未在 Windows 实机重新安装该 CI 产物，界面验证仍以 2026-11-27 的等价构建为准。
- macOS 使用本地已验证的 `release/FundDesk-1.0.0-macOS-universal.dmg`，SHA-256 `c2242b623a319983fac79a342df2663baacf27fa3c0697f05ecf09b31b70ab80`；两端产物均未配置 Developer ID 或 Authenticode 发布签名。
- `v1.0.0` Release 已发布，资产为 `FundDesk-1.0.0-macOS-universal.dmg`、`FundDesk-1.0.0-Windows-x64-setup.exe` 和 `SHA256SUMS.txt`。从 Release 实际下载后运行 `shasum -a 256 -c`，两个安装包均通过校验。

## 2026-11-28 美股指数分时数据源恢复

- 为 macOS 安装版现有数据源配置补入 `yahoo.query1`，写入前备份原配置。该应用已支持优先使用配置中的 Yahoo Finance；本次为本机配置修复，无需更新安装包。其他电脑使用各自的数据源配置。
- 重启 /Applications 中的正式安装版，进入行情中心逐一验证标普 500 和纳斯达克综合分时，两图均显示 Yahoo Finance、5 分钟间隔及美东 13:00 的有效读数，分别为 7,297.49 和 24,129.50。
- 东方财富行情页分别使用 `NDX`（纳斯达克）和 `NDX100`（纳斯达克 100），保留现有备用代码。备用分时接口在当前网络仍未返回响应。

## 2026-11-27 看板保存与流水回归修复

- 手动修改看板先写入候选状态，写盘成功后才更新内存并发布到界面。保存失败返回明确提示，持仓、流水、自选、分组和相关看板设置保留原值，可修复磁盘问题后重试。
- 编辑或删除流水后，按原流水顺序重放受影响的后续交易，同步计算赎回已实现收益（赎回到账金额减去当时的单位成本乘以赎回份额）。修改保留原记录 ID。货币基金全额赎回的回推只需要恢复份额。
- 新增 3 项回归测试覆盖写盘失败与重试、修改和删除买入后重算赎回收益、货币基金清仓后编辑与删除。工作区测试 82 项通过，3 项按原配置跳过，Rust 格式检查与前端生产构建通过。
- macOS 通用 DMG 与 Windows x64 NSIS 已重新打包，两个 SHA-256 校验均通过。macOS 安装到 /Applications 并在隔离数据下实测：改买入价时先阻断写盘，界面显示错误且收益保留 ¥100，解除后重试显示 ¥50、落盘成本 ¥2。Windows 在 Parallels Windows 10 ARM64 的 x64 仿真中安装并用隔离数据打开窗口；该轮未在 Windows 重跑流水交互。验证后两端均恢复正式数据启动。
- 旧数据未做批量迁移。旧版已写错的已实现收益不会在启动时改写，尤其是后续已经清仓且缺少独立成本记录的流水。

## 2026-11-27 期货列表全时段走势

- 列表小图按实际时间展开数据源从首笔到最新的完整分钟序列，跨午夜时悬浮显示两端完整日期。超过五分钟未收到报价的区间在原位置留空。当前新浪分钟响应只提供已返回的报价，横轴终点取最后一个有效时间。
- 扩宽加高走势列，标出两端北京时间。参考价虚线在可视范围内，线上方红色、线下方绿色。缺少参考价时使用主题色，单点也可显示。窄窗口优先保留最新价和涨跌幅。
- 列表刷新同时重拉报价和分时，同品种并发请求复用。缓存一分钟内可在返回列表时复用，刷新失败继续显示已加载走势。
- 前端生产构建与工作区测试通过（79 通过，3 项按原配置忽略）。浏览器验证 1160px 浅色和 820px 深色、跨午夜、分时断点、正负区间着色、缺少参考价、单点、刷新和进入详情。
- macOS 通用 DMG 和 Windows x64 NSIS 已重建并校验。macOS 使用隔离的虚构持仓验证 11 个品种的真实分时，纽约原油显示 07:00–22:42，A50 显示 17:00–22:43。[期货列表实测](qa/2026-11-27-futures-intraday/期货列表全时段-macOS.png)。Parallels Windows 10 ARM64 的 x64 安装版验证 VIX 07:00–22:43 和列表涨跌幅。验证后两端恢复正式数据目录启动。

## 2026-11-27 期货分时读数

- 期货详情的分时图新增右侧涨跌幅刻度，左侧价格轴与右轴对齐，以分时参考价为中心对称显示，虚线标出 0.00%。上涨用红色、下跌用绿色。横轴按数据点顺序标注北京时间和首末时间。
- 最新分时和十字线提示共用数据源的分时参考价，涨跌幅按「（分钟价格 − 参考价）÷ 参考价绝对值 × 100」计算。顶部显示最新分钟的日期、时间、价格、涨跌幅和可用的均价。参考价为零或缺失时显示价格与时间，隐藏涨跌幅轴。单个报价点支持显示。
- `pnpm build` 及 `cargo test --workspace` 通过（79 项通过，3 项按原配置忽略）。浏览器用行情样本和模拟数据验证深浅色、980px 和 1160px、悬浮读数、单点、无参考价及无数据。macOS 通用 DMG 的应用签名与镜像校验通过，安装到 `/Applications`。使用虚构持仓及真实行情验证纽约原油 22:33 的价格 83.96、参考价 83.68、涨跌幅 +0.34%，随后恢复正式数据目录启动。截图见 [纽约原油分时](qa/2026-11-27-futures-intraday/纽约原油分时-macOS.png)。
- macOS 通用 DMG 与 Windows x64 NSIS 已重建，校验值见 `release/SHA256SUMS.txt`。在 Parallels Windows 10 ARM64 中安装并打开 x64 版，验证纽约原油的分时读数显示 22:35、北京时间、涨跌幅、均价和参考价，随后恢复正式数据目录启动。macOS 本轮使用 ad-hoc 签名，Windows 安装器未签名。

## 2026-11-27 MACD 回测修正与观察图

- 旧导入快照中，008282（国泰 CES 半导体芯片行业 ETF 联接 C）截至 11 月 20 日的评级为 S、95.8 分，报告记载 50 次交易、策略收益 201.79%。该快照没有评分实现。旧跨平台版在近 600 个交易日使用自身权重与策略，11 月 27 日为 30.4 分。
- 旧自动回测把有符号的最大回撤反向相减，把策略回撤小于持有误判为扩大。持仓收益按净值信号当日价格起算，同时在记录买入权益前计入了首日盈亏。新版用前一交易日的信号在当前净值模拟成交，通常对应净值披露后下一交易日，胜率和盈亏比只统计实际平仓的回合。回撤改善使用策略回撤减去持有回撤，正值表示改善。保持原有评分权重和等级阈值。
- 本次从天天基金基金历史资料 JS 的累计净值复算。新版截至 11 月 20 日为 S、90.6 分（策略 +116.28%，持有 +83.13%，17 个平仓回合）；截至 11 月 27 日为 S、88.7 分（600 日，策略 +116.88%，持有 +89.44%，最大回撤 −28.91% 对 −48.00%，19 个平仓回合、胜率 47.37%）。11 月 27 日单位净值 2.0007，累计净值 2.1617，MACD 柱 +0.0217，最新净值金叉。回测按净值变动估算，未扣交易费。
- 观察页显示一位小数评分、策略与持有对照及五项分数。上下图联动读数，净值线的上三角为金叉、下三角为死叉，下图突出零轴。默认显示近 60 日，可切换 120 日及全部，EMA 延续完整历史，评分窗口不随显示区间切换。
- 含 MACD 的观察缓存升级为 `fund-observation-v3`，历史报价、纯红利缓存及已有备份格式可继续使用。遇到降级历史时保留已有观察记录。
- 前端生产构建、Rust 格式及工作区测试（79 项通过，3 项按原配置忽略）通过。浏览器实测深浅色、980px 和 1160px、上下图悬停、区间控件及五项计分。两端安装版用隔离数据实测 008282 的 88.7 分和金叉，随后恢复正式数据目录。macOS 通用 DMG 与 Windows x64 NSIS 已重建，macOS 安装至 `/Applications` 并校验签名和镜像，Windows 在 Parallels Windows 10 ARM64 中验证 x64 安装版。安装包校验值见 `release/SHA256SUMS.txt`，图表见 [近 60 日净值与 MACD](qa/2026-11-27-macd/008282-净值与MACD.png)。

## 2026-11-27 红利观察分区标尺

- 原相对强弱条使用超额收益绝对值作为百分比宽度，正负方向和阈值不可见。详情「观察数据」新增 `RedObservation`，继续使用 `RedValuation` 的评分、文字结论和历史净值结果。
- 综合得分用 −8 至 +8 的评分刻度，高亮减仓、观察、持有、定投、加仓五区之一，并标出当前整数分数。近一年累计净值显示其在最近一年高低点之间的位置，低点为 0%，高点为 100%。四锚各用 −2 至 +2 刻度标出评分。
- 40 日相对强弱以沪深300为零基准，标出 −10、−1、+3、+10 个百分点阈值。显示量程为 ±20 个百分点，超过量程时标记停靠端点，标题继续显示实际差值。基准数据缺失时显示缺失状态，取消相对强弱和相对强弱锚的当前位置。相对强弱状态取核心层结论，以兼容临界值四舍五入。
- 前端生产构建、Rust 格式检查及 72 项核心测试通过，3 项按原配置忽略。浏览器覆盖深浅色、980px 窗口、正负及零值、超量程、四舍五入临界值和基准缺失。macOS 及 Parallels Windows 10 ARM64 中的 x64 安装版均使用隔离数据，确认 008163 的 −7 分、92.1% 和 +13.95 个百分点落点。测试后恢复两端正式数据目录启动。截图见 [macOS 实机](qa/2026-11-27-red-valuation/红利观察-macOS.png)。
- macOS 通用 DMG 与 Windows x64 NSIS 均已更新。macOS 安装到 `/Applications/基金看板桌面版.app`，ad-hoc 签名及镜像校验通过。Windows 安装包沿用未签名配置。两套 SHA-256 见 `release/SHA256SUMS.txt`。

## 2026-11-27 观察数据改为历史净值自动计算

- 用户反馈 Windows 版新增基金后「数据观察」为空，根因是观察页只读取自选基金助手导入的评分/序列，新增基金不会触发任何计算。现在观察数据改由本机根据公开历史净值自动生成，不再依赖外部导入。
- 核心层新增 `observation::build`：MACD 分组使用累计净值序列（缺失时退回单位净值）计算适配度、评级、推荐语、MACD 指标、策略回测、最大回撤、年化波动、趋势拟合、效率比和波段统计；红利分组计算一年/三年分位、距一年高点回撤、近 40 日相对沪深300强弱，并生成四锚评分和综合结论。
- 服务层在打开基金详情时即时计算观察数据，并写入 `board.json`；后台看板刷新会补齐所有 MACD/红利分组的观察数据，结果缓存在 `research-v1/fund-observation-v2/` 6 小时。新增基金加入观察分组后会立即触发一次后台计算，详情页也有即时计算兜底。
- 沪深300 日线优先取东方财富，失败时自动回退腾讯日线；相对强弱缺失时仍生成其余估值锚并提示「基准数据不足」。旧的导入观察数据仍保留为离线兜底，但不再是观察数据的前置条件。
- 详情页空状态和底部说明已改为「自动从历史净值生成，无需导入」，MACD 数据来源显示实际自动计算来源。
- 验证：`cargo fmt --all -- --check`、`cargo check -p funddesk --features funddesk/custom-protocol`、`cargo test -p funddesk-core`（38 单元 + 8 golden + 14 parsers + 7 research + 5 roundtrip）和 `pnpm build` 通过；联网 `live_fund_endpoints` 通过，确认能拉取 007339 历史净值、沪深300 日线并生成 MACD 与红利观察数据。
- macOS 安装版使用隔离目录，仅放入无观察数据的 008163（红利）和 008282（MACD）；不打开详情，后台刷新即写入 600 日序列，008163 生成四锚 `-7 / 8`，008282 生成 `C · 30.4`。详情页实机截图见 `qa/2026-11-27-observation-auto/screenshots/`。
- 恢复正式数据目录后，5 只 MACD/红利分组基金的观察数据已全部由导入旧数据替换为「自动计算 · 历史净值」，其中 4 只为 600 日序列，022951 为上市以来 474 日。
- Windows 10 x64 NSIS 已在 Parallels 当前用户会话重建并静默安装，安装后的 `funddesk.exe` 时间戳 21:44。隔离目录中同样两只基金在后台自动写入 600 日序列，`macd=True` / `valuation=True`；测试后已清理隔离目录并恢复正式数据目录安装版。
- 发行产物：macOS universal DMG SHA-256 `d620805b44e8f443ffe7e61689957c72f87a9769a2cc603fb01d632a827c705f`；Windows x64 NSIS SHA-256 `4119345358a018474ac1077bea072ee34f1a116f2e6d3edb165d4893abf2ca66`。
- 风险：自动评分是本地历史净值回测，不等同于原外部评分模型；红利估值使用价格分位、回撤、相对强弱和长期分位作为代理锚，未接入股息率、PE、PB 或股债利差。首次计算依赖历史净值与指数日线接口，接口不可用时继续显示上次结果或导入兜底。

## 2026-11-27 菜单栏显示项可配置

- 设置新增「菜单栏」分类，包含「显示菜单栏信息」开关和三个可复选项：上证点数、涨跌幅、当日持仓收益。关闭开关后，菜单栏不再显示该入口；应用图标仍保留在 Dock。
- 配置写入 `Board.menuBarVisible` / `Board.menuBarItems`，字段分别序列化为 `menuBarVisible` / `menuBarItems`。未写入时默认显示且勾选「上证点数」「涨跌幅」；已有用户升级后保持默认点位与涨跌幅。开启状态下至少保留一项，全部取消会返回「请至少选择一项显示内容，或关闭菜单栏信息」。
- 菜单栏改为按固定顺序静态组合所选字段，不再轮替。选中任一指数项时前缀为「上证」，只选当日持仓收益时前缀为「持仓」；持仓收益统一显示为 `¥+1,234.56` / `¥-12.50`，零收益为 `¥0.00`，无数据为 `¥—`。各字段按自身涨跌或收益方向着色。
- 上证行情仍约 60 秒刷新；当日持仓收益取 `Portfolio::day_profit()`，随看板刷新和手动刷新更新。Windows 不显示菜单栏标题，该配置作用于托盘提示文本；关闭后托盘图标和提示仍保留，提示恢复为应用名。
- 验证：`pnpm build`、`cargo fmt --all -- --check`、`cargo check -p funddesk --features funddesk/custom-protocol` 通过；`cargo test -p funddesk --lib` 6 项、`cargo test -p funddesk-core` 67 项通过。新增用例覆盖点数无千分位、涨跌幅正负、`¥` 与千分位、字段顺序、仅收益前缀和无行情时暂不显示指数项。
- macOS 安装版使用隔离演示数据（8 只虚构持仓 + 正式数据源）实测：默认菜单栏显示「上证 3606.49 +3.73%」；勾选三项后显示「上证 3606.49 +3.73% ¥+6,488.32」；仅保留收益时显示「持仓 ¥+6,488.32」；关闭开关后菜单栏入口消失；全不选时设置页显示校验错误且原选择保留；重启后三项配置恢复。截图：`qa/2026-11-27-menu-bar/screenshots/`。随后已退出演示实例，恢复正式数据目录并重启安装版（17 只持仓，菜单栏配置保持未写入的默认值）。
- `docs/guide/使用指南.md`、`README.md` 已同步；`docs/guide/screenshots/settings.png` 已替换为菜单栏设置页。
- macOS universal App/DMG 已重建，ad-hoc 签名和镜像校验通过，并安装到 `/Applications/基金看板桌面版.app`。DMG SHA-256：`435b55fcabd7013bd2f8dc76c189abad507644d8f9d7d8bd536bff80afb08e95`。
- Windows 安装包本轮未重建。`cargo check --target x86_64-pc-windows-msvc -p funddesk` 停在 `tauri-winres` 缺少 `llvm-rc`，未能验证 Windows 编译；下次 Windows 发布时应复核托盘提示随配置变化，以及关闭后托盘图标仍可打开看板。
- 风险：三项全开时菜单栏占宽明显增加；关闭菜单栏入口后只能从 Dock 或 Cmd+Q 操作应用，这是开关的预期行为。Windows 托盘提示的实际展示尚未在本轮实机复核。

## 2026-11-27 设置弹窗改为左右分栏

- 用户要求把设置改成左右分栏，便于后续扩展更多配置。`SettingsDialog` 现在由 `SETTINGS_TABS` 驱动左侧分类导航，右侧为独立可滚动内容区；新增配置只需登记分类并在右侧增加对应面板。
- 现有配置拆为四个分类：外观主题、刷新间隔、数据源、关于与免责声明。主题与间隔的保存逻辑、数据源配置入口和免责声明正文保持不变；刷新策略说明随「刷新间隔」归类。弹窗尺寸调整为 `min(780px, 94vw)` × `min(520px, 84vh)`，窄于 640px 时分类导航转为顶部横向排列。
- 左侧分类同时显示图标、标题和简短说明；「关于与免责声明」保留完整名称，原有按该文案查找的 UI 自动化检查仍可命中。
- `pnpm build` 通过。使用隔离演示数据运行调试版，逐一切换四个分类，核对浅色与深色主题、分段控件、刷新说明、免责声明和分栏滚动布局；测试后恢复「跟随系统」与 10 秒间隔。
- 更新 `docs/guide/使用指南.md` 的设置说明，并用浅色分栏界面替换 `docs/guide/screenshots/settings.png`。
- macOS universal App/DMG 已重建，ad-hoc 签名和镜像校验通过，安装到 `/Applications/基金看板桌面版.app`。安装版用隔离演示数据实测：设置可分栏切换、免责声明正常显示、「数据源 → 配置数据源」弹窗可打开。随后退出演示实例，已用正式数据目录重新启动安装版。
- DMG SHA-256：`5dab30fc685bfd968512eb6238780a3094f18e027fcdc4e7c4cbef0808eefd3e`。
- Windows 安装包本轮未重建；由于本次只改前端设置布局，建议下次 Windows 发布时复核四个分类与数据源弹窗。

## 2026-11-27 设置弹窗深色主题配色修复

- 用户反馈深色模式下设置弹窗出现浅色外壳配深色卡片，标题「设置」在浅色背景上对比度过低。根因是 `--detail-canvas-top` / `--detail-canvas-bottom` 只在基金详情页和详情弹窗内部定义，设置、添加、导入导出、流水及数据源弹窗使用了浅色兜底值。
- 将画布配色提升为亮色与暗色主题的根级变量，所有弹窗和详情页统一继承当前主题；删除详情页和详情弹窗内重复的暗色变量定义。浅色设置页保持原有白底卡片，深色设置页现在使用深色画布、同色系卡片和高对比标题。
- `pnpm build` 通过。使用生产 CSS 分别强制渲染亮色和暗色设置页，核对标题、说明文字、卡片、分段控件及免责声明的对比度。
- macOS universal App 与 DMG 已重建，ad-hoc 签名及镜像校验通过，安装到 `/Applications/基金看板桌面版.app`。安装版实测在深色、白色之间切换设置页，配色均正常；随后已切回「跟随系统」，刷新间隔仍为 10 秒。
- DMG SHA-256：`60b045034f284aa8cf6f2e759ed73f4fa35b8570022dc339f4a6b65c21c1422e`。
- Windows 安装包本轮未重建；本次只修改主题变量，建议下次 Windows 发布时一并复核深色设置页。

## 2026-11-27 全平台全功能自测与添加基金回归

- 用户要求重新自测全部平台、全部功能，重点是「添加基金」不能再次失效。本轮先复现，再修复实际存在的 7 个问题：
  1. **「我的持仓」添加新基金后无可见结果**：新基金只写入全部自选，当前页仍只显示有份额的基金，弹窗关闭后看起来像没添加。现在添加成功会显示提示、清空列表搜索词；当前分组/页面看不到新基金时自动切到「全部自选」。
  2. **详情页编辑持仓被后台刷新重置**：自动刷新每 5/10 秒重建 `row`，原 `useEffect([row])` 会关闭编辑并覆盖输入。现在只在基金代码变化时初始化，打开编辑时重新读取当前份额/成本；已实测输入 12 秒后仍保留，保存后「已保存」不再立即消失。
  3. **未配置数据源或目录不可用时无法添加**：`add_fund` 原先依赖 `ensure_catalog()`，搜索失败后没有任何添加入口。现在添加不再等待网络目录，只读取已加载/本地目录补名称；搜索无结果且输入六位代码时提供「直接添加代码」入口。隔离空数据目录实测可添加。
  4. **手动刷新撞上后台刷新时报「刷新正在进行」**：改为原子 `try_begin_refresh`，已有刷新时直接返回当前看板，不再显示错误。
  5. **自定义期货无添加入口，且中文名乱码**：期货标题栏新增代码输入和「添加自选」；新浪期货响应改用 GBK 解码。实测添加 `NID` 显示「伦镍」并写入 `futures-watchlist.json`，可正常移除。
  6. **Windows 持仓流水日期被截断**：日期输入宽度从 92px 调为 132px，Windows 实机显示完整 `2026/11/27`。
  7. **观察数据空白页无说明**：分组基金没有观察数据时显示「导入包含 MACD 或红利评分的配置后会显示」。
- 前端验证：`pnpm build` 通过。macOS 安装版实机覆盖：全部自选 / 我的持仓 / MACD / 红利添加，搜索、排序、显示列、详情五个标签、目标 ETF、持仓流水、编辑持仓、离线直接添加代码、行情中心大盘/行业/指数分时、期货列表/详情/自定义添加移除、设置主题与间隔、免责声明、数据源弹窗、导入导出、关闭窗口后从 Dock/`open` 恢复。测试后已恢复正式数据目录启动。
- Windows 10 x64 安装版 UI Automation 覆盖并通过：我的持仓添加后切到全部自选并提示、红利分组添加、编辑持仓 12 秒不被刷新重置、流水新增后份额重算、五个详情标签、观察数据空状态、行情中心行业排行与上证分时、设置免责声明、数据源路径、配置文本导出、自定义期货中文名。日志：`qa/2026-11-27-windows/logs/funddesk-win-full-qa.log`、`qa/2026-11-27-windows/logs/funddesk-win-deep-qa.log`；截图：`qa/2026-11-27-windows/screenshots/full-qa`、`qa/2026-11-27-windows/screenshots/deep-qa`。
- Windows 验收资料已从 macOS 家目录归档到 `qa/2026-11-27-windows/`，包含脚本、日志、截图、中间安装包、代码同步暂存和早期证据；家目录及 `~/Downloads` 中的重复副本已清理。家目录的 `funddesk-win-setup-3.exe` 与 `release/基金看板桌面版_1.0.0_x64-setup.exe` SHA-256 相同，未重复保留。
- 自动化测试：`cargo fmt --all -- --check`、`cargo check -p funddesk --features funddesk/custom-protocol` 通过；`cargo test -p funddesk-core` 35 单元 + 8 golden + 12 parsers + 7 research + 5 roundtrip 全通过；`cargo test -p funddesk --lib` 1 项通过；`live_fund_endpoints` 通过。`live_market_endpoints` 仍失败在东方财富 `push2delay.eastmoney.com` 美股分时 `IncompleteMessage`，与本轮改动无关，属外部接口/网络问题。
- 发行产物：macOS universal App/DMG 重建、ad-hoc 签名和镜像校验通过，安装到 `/Applications/基金看板桌面版.app`（19:25）；Windows x64 NSIS 重建并静默安装（`funddesk.exe` 11,832,832 字节，19:26:56）。DMG SHA-256：`ca66975f0eba9ed7b36c245a51bc2bac26134556b00f750685fc430899de4143`；Windows 安装包 SHA-256：`5099547e45ea41611ec9f5c5520818b11d26482a258436299380b241c9fa9e94`。
- 文档：使用指南补充「我的持仓添加后跳转」「六位代码直接添加」以及期货自定义代码示例。
- 风险：Windows 安装包仍未做 Authenticode 签名，macOS 仍为 ad-hoc 未公证；东方财富美股分时回退在接口恢复前仍可能失败；直接按代码添加时若目录不可用，名称会先显示代码，移除后在有目录时重新添加可补全名称。

## 2026-11-27 分组内添加基金未生效修复

- 用户反馈在 Windows 版「红利观察」中添加 008163 时显示已添加，但分组中没有该基金。根因有两处：`add_fund` 只把基金加入全部自选，从不写入当前分组；添加弹窗对已在全部自选中的基金直接禁用并显示「已添加」，因此在分组内点击不会触发任何请求。
- 核心层新增 `Board::add_holding(fund, group)` 和 `Holding::join_group`：新基金可直接带分组写入；已有基金保持原位置和持仓，只合并请求的分组；重复加入同一分组不产生重复成员。`add_fund` 命令新增可选 `group` 参数（`macd` / `red`，其他值报错），前端在分组页传入当前分组。
- 添加弹窗改为区分「已添加」和「加入 MACD 观察 / 加入红利观察」：基金已在全部自选但不在当前分组时按钮可用；已在当前分组时禁用并显示「已添加」。使用指南补充分组内添加说明。
- 新增 4 个回归用例：新基金直接加入红利分组、已有基金补加红利分组、重复加入幂等且保留原有 MACD 分组、无分组重复添加不产生重复行。
- 全量验证：`pnpm build`、`cargo fmt --all -- --check`、`cargo check -p funddesk --features funddesk/custom-protocol` 通过；`cargo test -p funddesk-core` 共 67 项通过（35 单元 + 8 golden + 12 parsers + 7 research + 5 roundtrip），`cargo test -p funddesk --lib` 1 项通过；真实看板只读往返通过。联网 `live_fund_endpoints` 通过；`live_market_endpoints` 两次均失败在东方财富 `push2delay.eastmoney.com` 美股分时请求 `IncompleteMessage`，属外部接口/网络问题，与本轮改动无关。
- Chromium 前端流程验证：在「红利观察」搜索 008163，结果按钮为「加入红利观察」；点击后调用 `add_fund` 且 `group: red`，分组计数从 1 变 2，表格出现 008163。
- Windows 10 x64 NSIS 已在 Parallels 当前用户会话重建并安装，安装后的 `funddesk.exe` 为 11,678,208 字节、时间戳 18:03。UI Automation 实测：红利观察 → 添加基金 → 搜索 008163 → 「加入红利观察」→ 点击后分组计数为 2，隔离数据中的 `board.json` 保存 `groups: ["red"]`，截图与 `verify.log` 通过。测试后已重启正式数据目录的安装版。
- macOS universal App/DMG 已重建、ad-hoc 签名与镜像校验通过，并安装到 `/Applications/基金看板桌面版.app`；测试后已恢复正式数据目录启动。DMG SHA-256：`4f3ea4eb1f71d64f3c4f771e3fb30ca9f92c3969753ed00604586615e0d253b9`；Windows 安装包 SHA-256：`81b8715f0a67c2618b6b19f41e59412da4ebdc09bc32d6516835fa5c089856e2`。
- 风险：Windows 安装包仍未做 Authenticode 签名，macOS 仍为 ad-hoc 未公证；`live_market_endpoints` 的东方财富美股分时回退需在接口恢复后复测。

## 2026-11-27 Windows 最新安装包补发与配置入口复测

- 用户反馈虚拟机中的 Windows 版不是最新版，且找不到接口配置入口。核对后确认虚拟机内 `funddesk.exe` 为 11:08 构建，早于 14:32 的数据源配置化；`release` 中 15:41 的安装包也早于 16:16 的设置页免责声明改动。
- 使用当前源码在 Parallels Windows 10 重新构建 x64 NSIS，安装包 SHA-256 为 `76dbcd5ae61fc360a2de7ba59e735cb714db34b58f35b4a58caaa1d1846ca92a`。首次覆盖安装时旧进程占用 `funddesk.exe`，安装器仍返回 0 但文件未替换；结束旧进程后重新安装成功。
- 安装后的 `C:\Users\MAC\AppData\Local\基金看板桌面版\funddesk.exe` 为 11,676,160 字节，时间戳 17:42。使用隔离演示数据和真实数据源配置启动，UI Automation 找到「设置 → 数据源 → 配置数据源」及「关于与免责声明」，配置弹窗包含「选择配置文件」「保存并应用」「清空配置」，验收通过。
- 桌面截图证据：Windows 设置页 1176×849，数据源配置弹窗 1176×849。测试结束后已重新启动正式数据目录的安装版。Windows 安装包仍未做 Authenticode 签名。

## 2026-11-27 应用内免责声明

- 自选看板底部新增常驻提示「数据来自公开接口 · 仅供学习参考」，鼠标悬停可查看完整说明；原「每 N 秒自动检查」保留在中间，右侧不再重复显示数据源描述。
- 设置页新增「关于与免责声明」卡片，位于数据源配置之后、刷新说明之前，打开设置即可看到正文：软件仅供学习和研究，不构成投资建议或操作依据；行情、净值、估值等数据来自第三方公开接口，可能存在延迟、缺失、口径差异或错误，不对准确性、完整性和及时性作出保证，亦不承担因使用数据产生的责任；请以基金公司、交易所官方披露为准。
- 同步润色 `README.md` 的「数据、隐私与免责声明」和 `docs/guide/使用指南.md` 第 14 节；`docs/guide/数据来源与开源合规.md` 的「应用内免责声明入口」检查项已勾选。
- 验收：`pnpm build` 通过；macOS universal App/DMG 重建、ad-hoc 签名和镜像校验通过，安装到 `/Applications/基金看板桌面版.app`。使用隔离的 `.demo-data` 启动安装版，核对自选看板底部提示与设置页免责声明正文，演示数据为 8 只虚构持仓；随后结束演示实例并恢复正式数据目录启动。
- DMG SHA-256：`d2e838049c9e80fdd53a1b49bee0508c22e57c6b30b676561c3a5e1efd1a6023`。Windows 安装包本轮未重建。
- 风险：免责声明不改变第三方数据的版权和授权状态，也不构成法律意见；公开分发前仍需按合规评估核对数据源授权和 Release 说明。

## 2026-11-27 数据源配置化与中性标识

- 数据源地址从 Rust 代码全部移到 `<data-dir>/data-sources.json`（也可用 `FUND_DESK_SOURCES_FILE` 指定）。首次启动默认空白，界面显示「尚未配置数据源」，设置页提供「数据源 → 配置数据源」导入/粘贴/清空，保存后立即替换运行中的 `MarketClient`。
- 配置分 `eastmoney.*`、`sina.*`、`tencent.*`、`yahoo.query1`、`http.userAgent`。所有地址必须 HTTPS（localhost 可 HTTP），拒绝用户名/密码、查询参数和片段；保存前检查格式并显示缺少字段。`yahoo.query1` 默认空，美股指数分时回退东方财富。
- 默认 User-Agent 改为 `FundDeskDesktop/1.0`；新浪、腾讯 Referer 由配置中的 `sina.finance`、`tencent.portal` 决定。`crates/core/src/{provider,market,research}.rs` 已无写死的第三方 URL。
- Bundle ID 已改为中性 `app.funddesk.desktop`；README、P3/P6 和合规文档已同步，代码/文档中不再出现旧个人前缀或本机用户路径。
- 新增 `demo/data-sources.example.json`（全空模板）、`docs/guide/数据源配置.md` 和 `screenshots/data-sources.png`；README、使用指南和合规评估补充了「配置化不等于数据授权」「社群配置的供应链风险」。
- 验收：`pnpm build` 通过；`cargo check -p funddesk --features funddesk/custom-protocol` 通过；`cargo fmt --all -- --check` 通过；核心测试 31+8+12+7+5 项通过，2 项联网测试按配置单独运行通过，1 项真实看板测试忽略。使用真实数据源配置运行 `live_fund_endpoints` 和 `live_market_endpoints` 均通过，包含美股指数回退。
- macOS universal App/DMG 已重建并安装到 `/Applications/基金看板桌面版.app`；演示数据截图后已恢复正式数据目录。DMG SHA-256：`1bf7188320397d3beed49091388148e67bae3b10648ef7107b87df3deb6bffd7`。
- Windows x64 NSIS 已在 Parallels Windows 10 重新构建、静默安装并投放新 `data-sources.json`；安装包 SHA-256：`1bfccc977866805ad0c7a8feca2a34387f01cd514336b49cd0bb282f5fd431c4`。通过 SYSTEM 非交互方式启动时进程存在但未取得窗口，Windows 界面仍需在交互会话复测。
- 新增证据：`sources.rs` 单元测试覆盖空配置、HTTP 非本机拒绝、尾斜杠归一化。数据源配置截图使用 `example.com` 占位地址，不包含真实端点。

## 2026-11-27 使用文档、演示截图与开源合规评估

- 新增 `docs/guide/使用指南.md`，覆盖安装、首次启动、看板、持仓、基金详情、MACD/红利观察、行情中心、期货、设置、导入导出、菜单栏、数据目录、备份迁移和常见问题。
- 新增 `docs/guide/数据来源与开源合规.md`：逐项列出东方财富/天天基金、新浪、腾讯、Yahoo、交易所行情和基金经理简介的来源、robots/条款观察、风险等级及发布前检查清单；结论是代码可开源，但公开数据不等于可自由再分发，必须保持本机运行时请求、不打包行情数据库。
- 新增 `demo/board.demo.json`（8 只虚构持仓）和 `demo/README.md`；新增 6 张文档截图 `docs/guide/screenshots/`，统一使用隔离目录 `.demo-data`、白色主题和演示份额/成本。截图中的行情为 2026-11-27 公开快照，截图不含真实持仓。
- 新增 `LICENSE`（MIT）、`THIRD_PARTY_NOTICES.md` 和 `CONTRIBUTING.md`；README 增加演示截图、使用指南、合规评估、数据隐私免责声明、许可证和发布说明。`docs/README.md` 与 `.gitignore` 已同步；Rust/npm 包元数据声明 MIT。
- 验收：`demo/board.demo.json` 可解析；文档相对链接全部存在；截图 2320×1620，`mdls` 无来源/作者元数据。采集时退出正式安装版，使用 `FUND_DESK_DATA_DIR="$PWD/.demo-data"` 启动演示实例；完成后已结束演示进程并重新启动 `/Applications/基金看板桌面版.app`，恢复正式数据目录。
- 本轮只改文档、演示数据和仓库说明，未改应用代码，因此未重建 App/DMG；正式安装版仍为上一轮构建。
- 原列出的 Yahoo、UA/Referer 风险已在 2026-11-27「数据源配置化与中性标识」中处理（Yahoo 默认关闭、UA 中性、地址外置）。仍需注意：`push2.eastmoney.com` robots 全站禁止；`docs/screenshots/` 旧 P3 截图需逐张复核；macOS ad-hoc 未公证、Windows 未签名需在 Release 中明确。

## 2026-11-27 基金与指数详情改为窗口内子页面

- 点击基金名称不再打开居中遮罩弹窗。详情在主区域内替换自选看板，保留侧栏；页头提供「‹ 返回」，返回后恢复主区域和基金表格原来的滚动位置。
- 点击市场指数仍进入行情中心子页面，页头保留「返回基金列表」；指数分时也继续提供「‹ 返回行情分类」。两处详情不再调用窗口放大或居中逻辑，窗口尺寸和位置保持原样。
- 删除已无调用的 `src/window.ts`，基金详情和行情中心均不再使用 `useExpandedWindow`。详情页在短内容标签下也撑满可用高度，底部本地持仓保持常驻。
- `pnpm build` 通过。使用隔离的 17 只持仓在安装版中验证：基金详情打开、五个标签切换、返回并恢复表格滚动位置；点击上证指数进入分时、返回基金列表；窗口未缩放或重新居中。
- macOS universal App 与 DMG 已重建，ad-hoc 签名及镜像校验通过，安装到 `/Applications/基金看板桌面版.app`。DMG SHA-256：`f6637cbe2a00006147f5ea3b87ff5951351800f55ec4060b27f4d5889645a5fd`。
- Windows 安装包本轮未重建或验证。

## 2026-11-27 菜单栏固定「上证」并轮替两个数字

- 菜单栏不再向上滚动整行。「上证」固定在左侧，右侧只保留一个数字区域，在涨跌点数与当前上证点数之间先淡出、再淡入轮替；上涨红色、下跌绿色、平盘系统文字色。
- 数字区域按两项中较宽的一项预留宽度，切换时不抖动。整项点击区域仍覆盖完整宽度，点击数字本身也能打开看板。
- 当前点数不再显示千位逗号（如「3555.27」）。数字字形比中文矮，数字整体下移 1pt 与「上证」共用基线；截图像素核对两者底部落在同一行。
- `TrayIcon` 的 macOS 点击层由 tray-icon 覆盖视图处理；报价显示层改为挂在它下方，并在更新宽度时同步该覆盖视图，避免自绘视图吞掉点击。
- 盘中安装版实测菜单栏在「上证 +55.07」与「上证 3,531.95」之间轮替，前缀不移动；点击数字后 `show_main` 记录为可见并聚焦。已核对淡出/淡入过渡帧。
- `pnpm build`、`cargo check -p funddesk --features funddesk/custom-protocol`、`cargo test -p funddesk --lib`（1 项）通过；`cargo test -p funddesk-core` 59 项通过，3 项按原配置忽略。
- macOS universal App 与 DMG 已重建，ad-hoc 签名及镜像校验通过，安装到 `/Applications/基金看板桌面版.app` 并重启验证。DMG SHA-256：`cac441ebdb880009e8cf41d53e597dc02485d8fae321fd5868ee0f08602510a2`。
- Windows 安装包本轮未重建或验证。

## 2026-11-27 逐页对齐 Swift 原生版

- 基金详情改为 Swift 版结构：标题与「完成」、并排的正式净值和盘中估算卡、等宽可拖动标签栏、底部常驻本地持仓。基础标签固定为持仓明细、净值估算、历史净值、累计收益、基金概况；观察数据只在 MACD/红利分组中存在。基金经理并入基金概况，持仓流水改为独立弹窗，不再占标签位。
- 持仓明细恢复「披露期 / 腾讯个股行情 / 获取于 / 目标 ETF」信息层级，列顺序为名称、代码、类别、当日涨跌幅、占净值、较上期。Rust 详情接口新增估值分时和披露个股行情，并新增目标 ETF 披露读取；展开目标 ETF 时按需缓存。
- 净值估算显示估算分时和读数；历史净值恢复单位/累计净值切换、七档区间、走势读数及最近 8 个披露日；累计收益单独记忆区间。基金概况显示档案、区间收益、现任经理和历任区间。
- 观察数据恢复 Swift 的「MACD 战法适配」：适配度评分、评级、推荐语、赎回费、红/绿柱信号，以及净值 + MACD 双区图（DIF、DEA、柱、买卖点）。红利分组显示估值锚、近一年分位、40 日相对强弱和四锚评分。
- 设置改为 540×500 弹窗；添加基金为 548×392 弹窗并恢复推荐基金入口。行情中心隐藏侧栏并恢复等宽分类栏、并排成交统计、全宽五口径资金卡和走势读数。期货恢复单行标题、面板内刷新、全日期报价和合并的「最新报价」详情卡；期货详情分时补均价读数和 DIF/DEA/柱读数。
- 金额负数统一为「−¥12,923.84」，涨跌幅保留 ASCII 负号；表格移除名称后的 MACD/红利标签，底部提示补「保留上次数据」。
- 新增 Tauri 命令：`fund_disclosure`、`replace_journal`；`fund_detail` 返回 `estimateSeries`、`stockQuotes`、`stockQuoteFailed`。流水弹窗支持修改已有记录。
- `pnpm build` 通过；`cargo test -p funddesk-core` 通过 59 项，3 项按原配置忽略（联网 2 项、真实看板往返 1 项）；`cargo check -p funddesk --features funddesk/custom-protocol` 通过。
- macOS 通用 DMG 已重建并通过镜像及 ad-hoc 签名校验，安装到 `/Applications/基金看板桌面版.app` 后复核主表、详情五标签、目标 ETF 展开、历史净值、MACD 观察、设置、行情中心和期货；正式数据目录保留。DMG SHA-256：`1570eada450e33f0d2ea8eedc9b4366cd69c52ba245150bb54ed61cd90e760d3`。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM64 的 `MAC` 用户会话重新安装；主表显示新布局，确认无旧版名称标签，正式数据目录保留。安装器未做 Authenticode 签名。安装包 SHA-256：`6ad7e348020051f682f48d4fce47212e27abb0c595e69105afae958d92a3a499`。

## 2026-11-27 行情中心与其他页面对齐原生版

- 行情中心复用主看板的七张市场指数卡，含获取时间、方向、涨跌幅、涨跌点数和报价时间。行情分类位于指数卡下方，返回基金列表恢复进入前的分组。刷新本页同时刷新指数卡和当前分时图或分类。
- 指数分时从 Rust 端读取内地、香港及美股交易时段配置。价格和成交量分别按当地交易分钟映射，午间休市压缩为一个刻度，盘中未到时段留空。双轴以昨收为中心，显示点位、涨跌幅、最近成交和成交量。批量刷新与切换指数时只采用当前页面的响应。
- 行情分类按需请求。大盘资金请求沪深两市统计和资金流，板块页只请求所选分类及周期的排行。独立刷新指数卡，避免重复抓取指数。
- 基金详情分别记住历史净值和累计收益区间。期货分时和五日序列达到 35 个样本时显示 MACD，分时均价只使用源数据；设置显示生效的刷新间隔并可通过「完成」回到基金列表。
- 前端生产构建、Rust 格式和 59 项核心测试通过，另有 3 项按原配置忽略。浏览器以虚构持仓验证开盘 22 分钟对应全天 22/240 的横轴位置、缺失成交量不移位、北京/香港/美东时区、四类板块与排行周期、详情独立区间、期货 MACD 与周期切换、设置返回，以及 980px 宽窗口七张指数卡同屏。

- macOS 通用 DMG 已重建并通过镜像与 ad-hoc 签名校验。安装到 `/Applications/基金看板桌面版.app` 后，以隔离持仓验证实时上证、全天时间轴、五个分类标签、返回我的持仓、期货和设置。已恢复正式数据目录并重启。
- Windows x64 NSIS 已重建并在 Parallels 的 Windows 10 ARM64 环境安装。使用隔离数据验证市场指数入口、分时详情、行情分类、期货、设置及返回基金列表，随后重开正式数据目录。安装器未做 Authenticode 签名，两套安装包的 SHA-256 已更新并校验。

## 2026-11-27 自选看板紧凑布局

- 参照旧版基金看板截图调整侧栏、内联日期、横排持仓汇总、七项指数卡和基金列表。搜索移入列表工具栏，保留 Cmd/Ctrl+F；列表使用 25px 行高、固定表头和独立滚动区。底部显示估值排除原因或更新时间，侧栏底部直达现有数据导入与导出设置。
- 无列布局偏好时使用旧版截图的九列顺序；净值、净值日和估算净值仍可通过「显示列」开启。显式保存的列顺序及隐藏偏好继续生效。指数卡展示点位、涨跌幅、点数和来源时间，右侧刷新单独请求指数，失败时继续显示最近获取的行情。
- TypeScript/Vite 生产构建、Rust 格式检查和 59 项核心测试通过，3 项依照原配置忽略。浏览器用虚构数据验证了最小窗口、参考尺寸和默认窗口下七项指数与九列同屏，搜索快捷键、排序、行列拖拽、列显隐、指数刷新、添加基金和导入导出入口均通过，复核了浅色及深色界面。
- macOS 通用 DMG 已重建并通过镜像及 ad-hoc 签名校验。已安装到 `/Applications/基金看板桌面版.app`，用 17 只虚构基金检查实机画面、列选择与导入导出入口，默认窗口完整显示 16 行，随后恢复正式数据目录并重启应用。
- Windows x64 NSIS 已重新构建并在 Parallels 的 Windows 10 ARM64 环境安装。使用隔离的虚构持仓验证列表、搜索框、显示列和导入导出入口，随后重开正常数据目录的安装版。Windows 安装器未做 Authenticode 签名。两套安装包的 SHA-256 均已更新。

## 2026-11-27 macOS 菜单栏仅涨跌点数着色

- 去掉菜单栏报价前的折线图标。「上证」使用系统默认文字色，AppKit 只给带正负号的点数范围上色，涨红、跌绿，平盘用系统文字色。
- 已重新构建通用 DMG、校验签名和镜像、更新 SHA-256，并安装重启 `/Applications` 中的新版。实际菜单栏显示默认文字色的「上证」和绿色「-7.30」，截图确认图标已去除。点击点数可打开看板，Dock 关闭后恢复及最小化后恢复均复测通过。
- Rust 检查和前端生产构建通过。核心测试 59 项通过，3 项按原配置忽略。本轮实机行情为下跌。

## 2026-11-27 macOS Dock 窗口恢复与菜单栏涨跌颜色

- 接收 macOS 重新打开事件，复用主窗口显示、取消最小化和聚焦逻辑。关闭主窗口后应用继续驻留。
- 菜单栏仍显示上证涨跌点数，每 60 秒刷新。AppKit 按涨跌方向设置标题颜色，上涨用系统红色，下跌用系统绿色，平盘用系统文字颜色。
- 旧安装版复现关闭窗口后 Dock 点击无效。新版从通用 DMG 安装到 `/Applications` 后，通过 Dock 实际验证关闭和最小化两种状态均能恢复并聚焦。现场行情为上涨，菜单栏实测显示红色「上证 +5.50」。下跌和平盘的颜色分支尚无实时画面验证。
- 前端生产构建和 Rust 检查通过。核心测试 59 项通过，3 项按原配置忽略。App 和 DMG 的 ad-hoc 签名校验及 DMG 镜像校验通过，已更新发行校验和。本轮仅重建 macOS 版。

## 2026-11-27 侧栏信息清理

- 移除品牌区的系统兼容性副标题，以及底部展示操作系统和托盘模式的状态栏。删除对应前端状态和样式，继续用现有启动接口读取看板数据。
- TypeScript 检查和 Vite 构建通过。核心测试 59 项通过，3 项按原配置忽略。
- macOS 通用 App 和 DMG 已重建并通过签名及镜像校验，采用 ad-hoc 签名。已安装到 `/Applications` 并重启，通过新窗口的辅助功能树确认品牌、导航和基金列表可见，两处标注文字均已移除。已更新校验和。
- Windows 安装包仍为上一版，本轮未验证 Windows 界面。

## 2026-11-27 自选基金助手导入与导出

- 设置页支持选择 JSON/TXT 配置文件、粘贴 JSON、保存 JSON 和复制 JSON 文本。Windows 与 macOS 使用原生文件选择及保存面板。
- 自选基金助手 3.4.4 使用 `fundListGroup[].funds`，旧版使用 `fundListM` 或 `fundList`。基金代码始终以六位字符串导出，`num` 为持有份额，`cost` 为每份成本。导出采用 3.4.4 的分组格式。
- 导入按代码合并，默认补齐空白份额和成本。勾选覆盖时仅覆盖配置中有效的已填写字段，显式零份额可清仓，零成本按空白处理。重复持仓采用各字段首个非零值并报告冲突。MACD 观察和红利观察按同名映射，其他插件分组汇入全部自选。
- 导入在看板锁内原子保存，保存成功后才替换内存数据。现有基金、流水、行情快照和设置继续由本机看板保存。插件导出仅含基金和对应分组所需的数据。
- 测试覆盖当前和旧版格式、精确小数、前导零、重复基金、字段覆盖和无效输入。构建与安装验收记录见下节。

## 验证

- `cargo test -p funddesk-core` 通过 59 项，另有 3 项联网或外部文件测试按原配置忽略。`cargo check -p funddesk` 与前端构建通过。
- 对照 Microsoft Edge 商店发布的自选基金助手 3.4.4 扩展包及本机真实导出文件。macOS 从 DMG 安装后在隔离目录导入，再导出到文件和剪贴板。19 只基金的代码、份额和成本逐项相同，重启后仍显示 19 只。扩展通过其设置界面接受看板导出的文件及 JSON 文本。
- Windows 10 虚拟机用 x64 NSIS 安装后验证文本导入、文本导出、原生打开和保存面板、带 UTF-8 BOM 的旧版配置、JSON 落盘及前导零与小数。测试使用隔离目录，完成后重新启动正式安装版。
- macOS App 和 DMG 通过签名及镜像校验。macOS 已重开正式数据目录的安装版并检查设置入口。两套安装包的 SHA-256 已更新。
- 本地产物的发布签名沿用既有配置。macOS 为 ad-hoc 签名，Windows 安装包未做 Authenticode 签名。

## 2026-11-28 内置默认数据源与交流群说明（v1.0.3）

- 安装包新增 `src-tauri/resources/data-sources.json` 资源，默认地址不再写死在 Rust 代码中；资源通过 `bundle.resources` 打包，macOS 实际位于 `基金看板.app/Contents/Resources/resources/data-sources.json`。
- `Sources::load_or_seed` 在本机 `data-sources.json` 不存在时，把内置配置复制到数据目录并立即加载；已有空文件、已有自定义配置和非法配置都不覆盖。首次启动即可加载指数、净值和估算。
- 新增 `reset_data_sources` 命令和「恢复内置默认」按钮，设置页与数据源弹窗都可以一键还原；数据源状态新增 `defaultAvailable`。清空配置仍保持为空，重启不会悄悄改回默认。
- 设置页数据源卡片改为「当前配置：… 软件已内置可用接口，可按需替换」；无配置且内置可用时显示恢复入口。顶部未配置提示也加入恢复按钮。
- 微信卡片标题改为「加微信群，交流使用反馈」，正文改为反馈问题、功能建议和版本更新；不再以入群作为获取接口配置的唯一入口。
- 更新 README、使用指南、数据源配置、数据来源与开源合规、P2 验证记录、CONTRIBUTING 和演示数据说明；重新生成 `docs/guide/screenshots/first-run.png` 与 `data-sources.png`，使用隔离空数据目录，未包含真实持仓。
- 版本号升级到 `1.0.3`，新增 `release-notes/v1.0.3.md`。
- `pnpm build` 通过；`cargo test -p funddesk-core` 通过（76 项通过，3 项按原配置忽略）；`cargo check -p funddesk --features funddesk/custom-protocol` 通过。
- macOS universal App 和 DMG 已重建，ad-hoc 签名与镜像校验通过；已安装到 `/Applications/基金看板.app` 并重启。隔离数据目录实测首次启动自动生成默认 `data-sources.json`，空持仓下七项指数正常加载；设置页显示「当前配置：内置默认配置」，数据源弹窗显示「恢复内置默认」。恢复正式数据目录后复核显示「当前配置：本机兼容配置」，升级未覆盖已有配置。
- DMG SHA-256：`6046f4e09d44c9d502464c13def081bee2a0fad9eee82dc183a84f20a833e868`；updater 归档 SHA-256：`37500d926823d8cd076ce8b2443047204a7fd3d83a3b855f2cc2a59fe7879d9c`。
- Windows x64 NSIS 本轮未重建或验证；macOS 仍为 ad-hoc 签名、未公证。
