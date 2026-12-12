# FundDesk（基金看板）交接

## 2026-12-12 后台工作台精简（已上线并验证）

- 用户明确后台只用于管理和查看数据，不需要汇总持仓，要求避免过度设计。已从 `/admin` 工作台移除全局持仓成本、已估值市值/浮盈亏/收益率、资产数据覆盖、近 14 天新增用户、7 日活跃、资产数据说明和热门持仓基金。
- 工作台仅保留：待处理事项（邀请码、登录异常）、可用邀请码、最近注册用户、最近管理员操作及快捷入口；单个用户的持仓和估值仍可在用户详情查看。
- 后端 `app/controller/Dashboard.php` 不再调用 `FundData::refreshMetrics()`、`registeredAggregate()`、`topFunds()`、`userTrend()`，减少不必要的指标刷新和全局 board 统计；同步精简模板 `app/view/dashboard/index.html`。
- 文档：后台 `README.md`、`AGENTS.md` 同步后台定位与工作台口径，明确不在工作台做全局资产/持仓汇总。
- 验证：服务器上 PHP 8.3 `php -l` 通过；部署脚本 composer/migrate/clear/reload 成功；真实管理员会话打开工作台返回 200，页面检查“持仓成本/已估值市值/热门持仓基金/资产数据说明/近 14 天新增用户/7 日活跃”均为 0，保留项均存在。
- 回滚备份：`/www/backup/funddesk/dashboard-simplify-20261212-191629/fundadmin-src.tgz`。
- 提交：后台仓库 `cc7dc16 refactor: simplify admin dashboard` 已推送 Gitee `master`。

## 2026-12-12 后台登录异常红点核对（已上线）

- 问题：侧栏“系统健康”和顶部铃铛的红点来自 24 小时内失败登录总数；安全与审计页只展示日志，没有已核对状态，因此查看页面后红点必然重现。
- 后台仓库：新增 `alert_acknowledgements(scope, acknowledged_through, acknowledged_by, ...)` 表，只写 `funddesk_admin`，不改业务库 `app_login_logs`。红点、铃铛和工作台待办统一按“最近一次核对时间点之后的新增失败登录”计数；历史日志继续保留可查。
- 安全与审计页用户在登录日志 Tab 可点击“标记当前异常已核对”（写权限可见）；接口 `POST /admin/security/ack-login-alerts` 带 CSRF、角色权限和管理员审计。核对后清除 `admin_alert_counts_v3/v2/v1` 缓存，侧栏、铃铛和工作台同步下降；新发生的异常会继续亮红点。
- 关键文件：`app/service/FundData.php`、`app/controller/Dashboard.php`、`app/controller/Security.php`、`app/middleware/AdminAuth.php`、`app/view/security/index.html`、`bin/migrate.php`、`database/schema.sql`、`route/app.php`。
- 验证：服务器上 PHP 8.3 `php -l` 检查 6 个改动 PHP 文件全部通过；内联 JS 语法通过；部署脚本执行 composer、migrate、clear 和 PHP-FPM reload 成功；`alert_acknowledgements` 表已存在。真实管理员会话登录后，安全页显示“还有 3 条 24 小时登录异常未核对”、侧栏铃铛为 3；点击“标记当前异常已核对”返回 `{"ok":true}`，随后页面显示“当前没有未核对的登录异常”、侧栏铃铛消失（摘除 `nav-count`），数据库有 1 条核对记录和 1 条管理员审计。真实点击发现并修复 CSRF 隐藏字段输出形式与 ThinkPHP `Query->execute()` 调用错误。
- 回滚备份：`/www/backup/funddesk/alert-ack-20261212-185000/fundadmin-src.tgz`。
- 提交：后台仓库 `ae7babc feat: clear reviewed login alerts` 已推送 Gitee `master`。
- 验证补提交：后台仓库 `4c276ea fix: apply login alert acknowledgement from admin UI` 已推送 Gitee `master`，对应真实点击发现的两个修复。

## 2026-12-12 上线后真实联调（注册开关与开放注册）

- 后台注册方式：真实管理员会话打开 `/admin/invites`，选择 `invite` 保存后公开配置变为 `inviteRequired=true / registrationMode=invite`；再切回 `open` 后公开配置恢复 `inviteRequired=false / registrationMode=open`。两次后台请求均返回 `ok=true`，生产模式最终为开放注册。
- 开放注册：通过生产 `https://fund.52310.cn/api/auth/register`，使用新设备标识、真实图形验证码、手机号验证码流程，提交空 `inviteCode` 返回 200 并生成会话 Cookie；账号 id=13、`139****5678`，证明开放注册不要求邀请码。验证后已删除测试账号及其孤儿会话/设备，生产账号数恢复为 1。
- 最终状态：`/api/auth/config` 为 open，`/healthz` 200，后台登录页 200。核对表和审计各 1 条，模式切换审计 2 条，均为本次验证产生。

## 2026-12-12 后台注册方式开关（代码完成，已上线；完整功能验证延后）

- 需求：当前内测关闭邀请码要求，但保留邀请码功能，并允许后台随时切回邀请码注册或暂停注册。这里的“关闭邀请码”对应 `open`：仍保留手机号、图形验证码、隐私勾选、设备标识、限流和账号上限校验。
- webserve：新增 `app_settings(name, value, updated_at, updated_by)` 迁移；数据库值优先于启动环境变量 `FUNDDESK_REGISTRATION_MODE`，启动时缺省值写入数据库。`register_account()` 在事务内 `SELECT ... FOR UPDATE` 读取注册方式，避免后台切换后旧内存缓存造成竞态；开放注册传 `invite_hmac=None`，不校验也不消耗邀请码。`crates/webserve/src/store.rs`、`crates/webserve/src/main.rs`
- 接口：新增公开只读 `GET /api/auth/config`，返回 `registrationMode`；新增复用内部签名的 `GET/POST /internal/admin/registration-mode`，POST 写库并记录管理员审计。`crates/webserve/src/main.rs`
- 前端：`src/api.ts` 增加 `authApi.config()`；`src/mobile/screens/AuthScreen.tsx` 按模式显示/隐藏邀请码、注册入口和提示，所有注册模式都加载图形验证码，收到 `registration_closed` 后重新读取配置。新增 `src/mobile/screens/AuthScreen.test.tsx` 覆盖三种模式。
- 管理后台（独立仓库 `/Volumes/Ju SSD/project/fund_backend`）：`InternalApi::call()` 支持带签名的 GET；`/admin/invites` 新增“注册方式”卡片，super_admin/operator 可切换，viewer 只读；保存调用 webserve 内部 API 并写后台管理员操作日志。开放注册时邀请页明确说明邀请码不参与当前注册、历史码仅用于审计和转化。文件：`app/controller/Account.php`、`app/service/InternalApi.php`、`app/view/account/invites.html`、`public/static/admin.css`、`route/app.php`、`README.md`、`AGENTS.md`。
- 近期改动复核：云端备份列表/恢复、`unsynced.marker`、`dataDir` 脱敏、`futures-hidden.json`、Android OTA 均已在 webserve/客户端链路内闭环；本轮未发现需新增后台接口或权限的缺口。后台“邀请码待处理/过期”指标口径未做大改，避免把历史码显示成当前注册阻塞项。
- 验证：`cargo test -p funddesk-webserve` 24 项通过；`pnpm test` 14 文件 87 项通过；`pnpm exec tsc --noEmit`、`pnpm build:mobile` 通过；后台 `git diff --check`、内联 JS 语法和模板标签配对检查通过。本机没有 PHP 8.3、MySQL 客户端和 Docker，未能执行 `php -l`、真实数据库迁移、webserve/后台实机联调或部署；不会把自动化通过冒充为严格全链路自测完成。
- 上线修复：原启动逻辑用 `set_setting` 覆盖数据库模式，会在服务重启后把后台切换结果改回环境变量值；部署前改为 `ensure_setting()`，仅在设置缺失时初始化。数据库已有记录时以后台设置为准。
- 已上线：服务器 `root@139.224.107.146` 已同步 webserve 源码并以 `CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve` 编译；新二进制 SHA-256 `cb423b5d2b27126831f2c2b9db347eb5485d77b6866c3fc85a1be78d3537a330`，`funddesk-web` active。`app_settings` 已创建，并通过签名内部接口切换为 `open`，重启后仍为开放注册。线上 `https://fund.52310.cn/api/auth/config` 返回 `{"registrationMode":"open","inviteRequired":false,"registrationOpen":true}`，`/healthz` 正常。
- 已上线：前端移动端 dist 已部署，首页入口 `assets/index-DB9e9TpX.js`；后台独立仓库已用 `FUNDADMIN_SERVER=root@139.224.107.146 ./scripts/deploy.sh` 部署，composer、migrate、`php think clear` 与 PHP-FPM reload 均成功。后台登录页 200，未登录访问 `/admin/invites` 302 到登录页。
- 回滚备份：`/www/backup/funddesk/registration-switch-20261212-184103/`，含旧 webserve 二进制、旧后台源码、旧 fund-src、旧 dist、当日数据库备份引用和 Nginx 配置。当日数据库备份 `/www/backup/funddesk/funddesk-db-2026-12-12.sql.gz`，凭据加密备份 `/www/backup/funddesk/funddesk-env-2026-12-12.bundle`。
- 延后验证：按要求未执行真实注册、后台登录点击切换、邀请码消耗/切换回邀请模式、多端 UI 回归；这些仍列为后续验收项。本轮也未提交、推送、打包桌面安装包或同步 Gitee Release。

## 2026-12-12 补充手机网页版添加到桌面说明

- 按用户要求完善 `/Users/ju/Desktop/基金看板.docx` 的软件使用说明：新增「手机网页版：安卓与 iOS 添加到桌面」，写明安卓 Chrome/Edge 菜单、iPhone Safari 分享菜单、命名确认和从桌面图标打开的方法；保留原安装包说明与签名提醒样式。
- 同步更新 `docs/guide/使用指南.md`：新增独立的手机网页版章节并重排后续章节编号；补充 `docs/guide/网页版账号与同步.md` 的桌面添加入口与浏览器数据注意事项。
- 以线上 `https://fund.52310.cn/manifest.webmanifest` 与首页为核对依据：网页配置 `display: standalone`、Apple 桌面图标和「基金看板」短名称，说明支持添加到桌面；文档中明确它不同于 Android 原生 APK，数据不通用。
- 本轮仅修改 Word 与 Markdown 文档，未改应用代码，未重建安装包或重新发版。

## 2026-12-12 移动端生产环境复测与同步状态修复（已部署）

- 背景：按用户要求对移动端做整体复测，连接生产环境 `fund.52310.cn`，检查 P1/P2/P3 修复是否引入新问题；使用临时账号和虚构基金，验收后已注销账号。
- 生产核验：线上强制登录、注册邀请码/图形验证码/隐私勾选、错误登录提示、空看板、我的、账号数据卡和全局未同步提示均正常；线上包不含旧版「本机数据目录」或 `/www/wwwroot` 路径，用户截图属于旧缓存/旧版本。
- P2 修复：顶部全局同步成功后，数据页云端备份列表和「另一台设备已同步」提示不再停留在旧值。`syncToCloud` 成功后派发 `funddesk:synced`，`MobileApp` 更新 `syncNoticeVersion`，`DataScreen` 按版本刷新云端备份列表。`src/mobile/cloudSync.ts:26`、`src/mobile/MobileApp.tsx:232`、`src/mobile/screens/DataPages.tsx:108`
- P2 修复：同步锁上移到 `AuthContext`，顶部同步条、「我的」和数据页共用 `syncBusy`，同步中禁用并显示「同步中…」，避免并发同步和重复确认。`src/mobile/auth.tsx:8`、`src/mobile/AuthGate.tsx:14`、`src/mobile/cloudSync.ts:18`、`src/mobile/MobileApp.tsx:688`
- P3 修复：退出登录文案说明服务端工作区优先；行情、注册和免责声明统一为「编辑进入账号工作区，点击同步后生成可恢复的云端备份」；确认、提示与文档统一为「云端最新版」。
- 验证：`pnpm exec tsc --noEmit`、`pnpm test`（13 文件 84 项）、`pnpm build:mobile`、`git diff --check` 通过；构建入口 `assets/index-Da0zu2y-.js`、`MobileRoot-CfzKtqsb.js`，网页构建号 `2026.12.12.9`。证据：`qa/2026-12-12-mobile-production-retest/verification.md`
- 网页部署：已备份旧 `dist` 到 `/www/backup/funddesk/dist-before-20261212-1745-sync-state.tgz`，旧目录保留为 `/www/wwwroot/fund.52310.cn/dist.old.20261212-1745-sync-state`。线上入口 `assets/index-Da0zu2y-.js`、MobileRoot `assets/MobileRoot-CfzKtqsb.js`、Market `assets/Market-CMGwp779.js`，网页构建号 `2026.12.12.9`；线上哈希与本地构建一致，包内含 `funddesk:synced` 且无旧路径。因 Nginx `open_file_cache` 曾返回旧首页，已 `nginx -t` 后 reload 并复测通过。
- 线上复核：`/healthz` 正常，`/sw.js` 与 `manifest.webmanifest` 均 200，未登录 `/api/sync/snapshots` 返回 401；Chrome 390×844 打开新入口仍强制登录，无横向溢出。
- 未覆盖/风险：生产环境未用长期真实账号做完整多设备恢复链路；未在真实 iPhone/Android 真机复测。工作树包含既有未提交改动，本轮未提交、未推送。

## 2026-12-12 网页版 P2 状态与文案（已部署）

- 背景：P1 之后复查网页版「必须登录 + 云端备份」下剩余 3 项 P2 不匹配：备份列表读取失败或离线时被显示成「还没有备份」、云端「最新」标记可能过期、行情页数据归属说明错误。
- 读取失败与空状态分离：云端备份和恢复前备份各自维护读取失败状态；失败且无缓存时显示「读取失败」+「重新读取」，标题为「数量未知」，不再显示「还没有备份」；失败但已有上次列表时保留列表并提示「刷新失败，下面仍是上次读取到的」。`src/mobile/screens/DataPages.tsx:285`
- 最新标记按实际列表：列表中最大版本才标「最新」，不再用登录时的 `auth.sync.version`；列表最大版本高于登录版本时在账号卡提示「另一台设备已同步到版本 N」，并放开「云端最新版本」按钮。`src/mobile/screens/DataPages.tsx:108`
- 行情页文案按登录态：登录时说明持仓保存在手机号账号的云端工作区、需手动同步；未登录（原生端）保留本机文案。`src/mobile/screens/Market.tsx:220`
- 自动化：新增 `src/mobile/screens/Market.test.tsx`，扩充 `DataPages.test.tsx`（读取失败、刷新失败保留列表、跨设备最新标记）；`pnpm test` 12 个文件 83 项通过，`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`git diff --check` 通过。
- 浏览器验收：Chrome 390 × 844、mock 账号与 2 只虚构基金，实测跨设备新版本提示、读取失败状态、行情页云端文案；未读取真实持仓。证据在 `qa/2026-12-12-mobile-p2/`。
- 网页部署：`https://fund.52310.cn` 入口 `assets/index-CaXJcMtB.js`，MobileRoot `assets/MobileRoot-CHmlTFpc.js`，CSS `MobileRoot-uxccTu71.css`，Market `assets/Market-D_W5IC9S.js`，构建号 `2026.12.12.7`；线上资源哈希与本地构建一致。`/healthz`、`/sw.js`、`/manifest.webmanifest` 返回 200，`/api/sync/snapshots` 未登录返回 401。
- 服务端：本轮未改服务端，线上二进制仍为 `44757511d1be9e54c1b01b554d62a2d39ae5cd664d6f07a4d7529bd9dd55c804`，`funddesk-web` active。
- 回滚：旧 dist 备份 `/www/backup/funddesk/dist-before-20261212-1645-p2.tgz`；旧目录 `/www/wwwroot/fund.52310.cn/dist.old.20261212-1645-p2`。
- 未覆盖/风险：未用真实账号在生产环境制造读取失败和多设备版本差；未在真实 iPhone/Android 手机验收；未重建 Android APK、macOS DMG 或 Windows NSIS。工作树包含既有未提交改动，本轮未提交、未推送。P3 文案项仍未处理。

## 2026-12-12 网页版 P1 登录与未同步闭环（已部署）

- 背景：上一轮检查发现网页版「必须登录 + 云端备份」下仍有 6 项 P1 不匹配：未同步编辑没有闭环、未同步状态只在两个页面可见、导入/编辑与文件恢复行为不一致、离线缓存可绕过登录、退出登录不清看板缓存、服务器路径仍残留。
- 严格登录：`AuthGate` 不再用本地缓存账号进入应用；账号状态无法确认时停留在登录页，401/403/退出/注销都会清空本机看板缓存，联网后自动重新校验。退出登录保留草稿，下次登录按规则处理。`src/mobile/AuthGate.tsx:1`
- 全局未同步提示：所有页面顶部常驻「有修改尚未保存到云端」+「同步」；添加基金、编辑持仓、导入持仓的提示改为「尚未同步到云端」。`src/mobile/MobileApp.tsx:449`、`src/mobile/screens/Tools.tsx:588`
- 同步不再回写旧草稿：同步上传的是当前工作区本身，不再把 1.2 秒前的本机草稿作为同步内容；`我的`、数据页和顶部同步条共用 `syncToCloud`。`src/mobile/cloudSync.ts:17`
- 草稿恢复收窄：仅在服务端工作区确实缺少修改时才提示恢复；草稿与服务端一致、或服务端工作区本身有更新的未同步修改时自动丢弃；恢复遇到云端版本冲突先确认。`src/mobile/MobileApp.tsx:449`
- 文件恢复统一为手动同步：恢复电脑端备份或恢复前备份只写入工作区并提示尚未同步，不再隐式上传；云端版本恢复仍直接保存为新版本。
- 服务端保留未同步工作区：工作区有修改时落 `unsynced.marker`（记录首次未同步的云端版本），冷启动优先读取磁盘看板，不再用云端版本覆盖；同步成功后清标记；标记存在但磁盘看板不可读时回退云端并清标记；同步时按标记基线检测多设备冲突。`crates/webserve/src/main.rs:56`、`crates/webserve/src/main.rs:856`
- 路径脱敏：网页响应统一递归清空 `dataDir`，浏览器缓存写入前也置空，旧缓存读取时自动清理。`crates/webserve/src/main.rs:3728`、`src/mobile/cache.ts:37`
- 自动化：`pnpm test` 11 个文件 78 项通过，`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`cargo test -p funddesk-webserve`（23 项，含新增标记与脱敏测试）、`git diff --check` 通过。
- 浏览器验收：Chrome 390 × 844、mock 账号与 2 只虚构基金，实测顶部未同步条、草稿恢复面板、恢复后转未同步、同步后提示消失；未读取真实持仓。证据在 `qa/2026-12-12-mobile-p1/`。本地 legacy 实例实测 `bootstrap` 返回 `dataDir: ""`。
- 网页部署：`https://fund.52310.cn` 入口 `assets/index-C8qXNna3.js`，MobileRoot `assets/MobileRoot-CNe42zMB.js`，CSS `MobileRoot-uxccTu71.css`，构建号 `2026.12.12.6`；线上资源哈希与本地构建一致，包内无 `/www/wwwroot` 路径。`/healthz`、`/sw.js`、`/manifest.webmanifest` 返回 200，`/api/sync/snapshots` 未登录返回 JSON 401。
- 服务端：同步 `crates/webserve/src/main.rs` 到 `/www/wwwroot/fund-src`，`CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve --locked` 成功；新二进制 SHA-256 `44757511d1be9e54c1b01b554d62a2d39ae5cd664d6f07a4d7529bd9dd55c804`，`funddesk-web` active。
- 回滚：旧二进制和源文件在 `/www/backup/funddesk/20261212-1632-p1-sync/`；旧 dist 备份 `/www/backup/funddesk/dist-before-20261212-1545-p1.tgz`、`/www/backup/funddesk/dist-before-20261212-1632-p1-sync.tgz`；旧目录 `/www/wwwroot/fund.52310.cn/dist.old.20261212-1545-p1`、`dist.old.20261212-1632-p1-sync`。
- 未覆盖/风险：未用真实账号做未同步、重启保留和草稿恢复的线上端到端写入；标记基线版本取自工作区所在会话的云端版本，多设备同时编辑同一账号仍以冲突提示兜底而非实体级合并；未在真实 iPhone/Android 手机验收；未重建 Android APK、macOS DMG 或 Windows NSIS。工作树包含既有未提交改动，本轮未提交、未推送。

## 2026-12-12 网页版云端备份与恢复优化（已部署）

- 背景：网页版必须登录且已有云端同步，原「数据与备份」仍显示服务器数据目录，云端只暴露版本数量，无法查看或恢复具体版本；文件恢复后也不会自动进入云端。
- 数据页：网页版顶部改为账号与云端数据卡，显示手机号、云端版本、最后同步、未同步状态和同步/恢复入口；不再展示服务器目录。Android 原生端只显示「本机数据」和数量，不再展示完整沙箱路径。
- 云端备份：新增 `GET /api/sync/snapshots` 和 `POST /api/sync/snapshots/restore`，返回最近 5 个云端版本；恢复旧版本会先保存当前工作区为恢复前备份，再把旧版本写入工作区并保存成一个新的云端版本，避免关闭页面后又被最新版本覆盖。
- 文件恢复：网页版恢复电脑端备份后自动同步到云端；同步前清除恢复前的浏览器草稿，避免旧草稿把刚恢复的数据覆盖。若云端已被其他设备更新，保留工作区并提示先刷新，不静默强制覆盖。
- 同步修复：`sync/upload` 在没有本机草稿时不再提前返回；现在会保存当前服务端工作区，修复「点同步但实际没保存」的问题。手动同步仍使用本机草稿作为异常恢复兜底。
- 恢复前备份：继续在覆盖前自动创建，服务端和原生端统一只保留最近 20 份，避免恢复点无限增长。
- 文案：统一使用「同步到云端」「云端备份」「云端最新版本」「恢复前备份」「净值记录」；网页版不再出现服务器路径和技术备份版本号。
- 自动化：新增 `src/mobile/cloudSync.ts`、云端恢复/文件恢复自动同步测试；`pnpm test` 9 个文件 74 项通过，`pnpm exec tsc --noEmit`、`pnpm build`、`pnpm build:mobile`、`cargo test -p funddesk-core backup::tests`（7 项）、`cargo test -p funddesk-webserve`（20 项）、`git diff --check` 通过。构建仅保留既有的大 chunk 警告。线上只读 SQL 元数据确认 `app_snapshots` 有 2 个版本，`DATE_FORMAT`/`LIMIT` 查询可用；未读取 payload。
- 浏览器验收：Chrome 390 × 844 用本地 mock 账号和 2 只虚构基金检查「我的 → 数据与备份」、云端版本列表和旧版本恢复面板；未读取真实持仓。证据在 `qa/2026-12-12-mobile-backup-restore/`。
- 网页部署：`https://fund.52310.cn` 入口 `assets/index-BQzPxt5G.js`，MobileRoot `assets/MobileRoot-j-Hub6f5.js`，CSS `MobileRoot-Dnq1cjSY.css`，构建号 `2026.12.12.5`；线上包已确认包含「手机号账号 · 云端数据」「云端备份」「恢复前备份」，不含 `/www/wwwroot` 路径。`/healthz`、`/sw.js`、`/manifest.webmanifest` 返回 200，`/api/sync/snapshots` 未登录返回 JSON 401。
- 服务端：同步 `crates/core/src/backup.rs`、`crates/webserve/src/main.rs`、`crates/webserve/src/store.rs` 到 `/www/wwwroot/fund-src`，`CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve --locked` 成功；新二进制 SHA-256 `1ba4a0ac218377429c757423a4baa6aac01530aa282c503b8c64a440ea72b780`，`funddesk-web` active。
- 回滚：旧二进制和三个源文件在 `/www/backup/funddesk/20261212-1515-backup-restore/`；旧 dist 备份 `/www/backup/funddesk/dist-before-20261212-1515-backup-restore.tgz`、`/www/backup/funddesk/dist-before-20261212-1518-backup-restore-v2.tgz`、`/www/backup/funddesk/dist-before-20261212-1519-backup-restore-v3.tgz`；旧目录 `/www/wwwroot/fund.52310.cn/dist.old.20261212-1515-backup-restore`、`dist.old.20261212-1518-backup-restore-v2`、`dist.old.20261212-1519-backup-restore-v3`。
- 未覆盖/风险：未创建真实测试账号做云端恢复端到端写入（仅验证未登录 401、构建、单元测试和 mock 界面）；未在真实 iPhone/Android 手机验收；未重建 Android APK、macOS DMG 或 Windows NSIS。工作树包含既有未提交改动，本轮未提交、未推送。

## 2026-12-12 移动端移除定投温度卡生成（网页已部署）

- 需求：移动端不再提供「生成温度卡」功能；桌面端现有单只/批量温度卡 PNG 与 MP4 保持不变。
- 代码：删除看板基金操作单和基金详情「分组与操作」中的「生成温度卡」入口；移除 `temperature` 移动路由、`TemperatureScreen`、PNG 绘制代码及专用样式。移动端仍保留红利指数的四指数温度展示和指数海报导出，二者不属于基金定投温度卡。
- 回归：新增看板测试，确认红利观察基金的操作单不再出现「生成温度卡」；`pnpm test` 8 个文件 71 项通过，`pnpm exec tsc --noEmit`、`pnpm build`、`pnpm build:mobile`、`git diff --check` 通过。构建产物中「生成温度卡」「保存 PNG 温度卡」「净值温度卡」均为 0。
- 文档：同步 README、`docs/guide/使用指南.md`、`docs/移动端方案.md`、`docs/移动端开发计划.md` 和 `docs/mobile-prototype/android/README.md`，注明温度卡仅桌面端提供，移动设计稿中的相关页面为历史设计。
- 网页部署：`https://fund.52310.cn` 已覆盖本轮移动端构建，入口 `assets/index-BZVKM6_5.js`，MobileRoot `assets/MobileRoot-56UtotLL.js`，CSS `assets/MobileRoot-Dnq1cjSY.css`，红利指数 `assets/RedTemperature-B2zQ5vhC.js`；`/healthz`、`/sw.js`、`/manifest.webmanifest` 均返回 200，线上 MobileRoot 与 RedTemperature 包中温度卡相关字符串为 0。
- 回滚：旧 dist `/www/wwwroot/fund.52310.cn/dist.old.temperature-remove-20261212-1458`，压缩备份 `/www/backup/funddesk/dist-before-temperature-remove-20261212-1458.tgz`。
- 未覆盖/风险：未重建 Android debug APK、macOS DMG 或 Windows NSIS；未在真实手机或 Android 模拟器上手工点按验收。工作树包含既有未提交改动，本轮未提交、未推送。

## 2026-12-12 移动端 P1/P2 体验修复（网页与 Android debug 已更新）

- 需求：白色主题缓存后汇总卡文字仍看不清；按专业 UE/UI 视角整体体验移动端并修复体验报告中的全部 P1/P2 问题。
- P1 可读性：主要页面可见文字提升到至少 11px；浅色 `--muted` / `--faint` 改为 `#566071` / `#626b7a`，深色改为 `#a9b7ca` / `#8fa1b7`；上涨红 `#c23b54`、下跌绿 `#0c7c6a`、警告色 `#8a5a0f`，白色与黑色主题分别复核。
- P1 触控：通用按钮、图标按钮、筛选胶囊、详情页签、文字动作、表格拖动柄和底部面板关闭按钮统一到至少 44px；表格拖动柄为 44 × 44。
- P1 金额：`formatMoney` / `formatSigned` 统一千位分隔，主汇总、指标卡、自选列表、表格、详情和备份读取共用；新增 `src/api.test.ts`，例如 `¥207,151.80`。
- P1 空看板：无基金时隐藏汇总卡、空指标、筛选、搜索和表格入口，首屏显示“从第一只基金开始”及添加/导入主操作；新增 `Dashboard.test.tsx`。
- P2 基金详情：删除正文重复的基金大标题和重复分类，顶部栏只保留名称与代码。
- P2 术语：看板改为“每 30 秒更新”；“快照”改为“备份记录”，“恢复点”改为“自动备份”；移除可见的 v4/v3/TSV/JSON 与技术架构文案；原始数据路径只在“数据与备份”页展示。
- P2 期货：汇总“数据”改为“最近报价”，取全部品种报价时间的最大值；空列表不再显示空汇总和空表头。
- P2 表格：移除顶部重复的“列与排序”入口，只保留内容区“列设置 / 排序 / 卡片”；冻结名称列 124→172px，名称最多两行，行高和字号同步调整；列设置与排序面板辅助说明 9.5→11px。
- 最终全量扫描补修：逐页扫描 DOM 计算样式和有效触控区域后，补齐历史净值“单位/累计净值”切换 30→44px、持仓编辑输入框 38→44px、列设置“恢复推荐顺序”和排序面板说明 9.5→11px，并修复 360px 下返回图标被 flex 压缩到 41px 的问题。
- 文档与证据：体验报告更新为 `docs/体验检查报告-2026-12-12-移动端.md`；终验说明与 13 张截图在 `qa/2026-12-12-mobile-ux-p1-p2/`，新增 `final-history-412.png`、`final-table-sort-412.png`。
- 自动化：`pnpm test` 8 个文件 70 项通过；`pnpm exec tsc --noEmit`、`pnpm build`、`pnpm build:mobile`、`git diff --check`、Android debug APK 构建均通过。
- 模拟器：Android 15 / API 35 下完成 412px 与 360px、白色与黑色主题回归；全量扫描看板、空看板、完整表格、列设置、排序面板、基金详情五个页签、历史净值、持仓编辑、个股详情、数据与备份、导入持仓、行情、指数详情、期货、期货详情、我的、外观、向导、社群、支持、关于与更新、版本说明和免责声明，均无页面级横向溢出，可见文字不小于 11px，有效触控目标不小于 44px。
- Android 包：`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，436 MB，SHA-256 `14f44adba4e2d05a936ed5e00a8669ec28b8161827acb17949167ed794a0dd89`；已安装到 API 35 模拟器并冷启动检查。
- 网页部署：`https://fund.52310.cn` 已覆盖最终构建，入口 `assets/index-DvJQVjFD.js`，移动端 `assets/MobileRoot-D73qA8gD.js`、`assets/MobileRoot-CN58Pe5h.css`，构建号 `2026.12.12.4`；`/healthz`、`/sw.js`、`/manifest.webmanifest` 正常，线上包已确认包含“从第一只基金开始”“备份记录”和构建号。回滚备份 `/www/backup/funddesk/dist-before-20261212-1447-p1p2-final.tgz`，旧目录 `/www/wwwroot/fund.52310.cn/dist.old.20261212-1447-p1p2-final`，过渡目录 `/www/wwwroot/fund.52310.cn/dist.replaced.20261212-1447`。
- 未覆盖/风险：未在真实 Android 手机和 iPhone 上验收；未创建 Android 发行 keystore，未重新打包 macOS DMG / Windows NSIS。工作树包含既有未提交改动，本轮未提交、未推送。

## 2026-12-12 移动端白色主题汇总卡对比度修复与整体体验检查

- 需求：白主题下汇总卡收益数字看不清；同时以 UE/UI 视角检查移动端整体体验。检查覆盖 Android 15 / API 35、白色/黑色主题、10 只虚构持仓、360/412 CSS px 宽度，以及看板、详情、行情、期货、我的、外观、空状态和 PWA 登录页。
- 根因：`.m-hero` 固定为深蓝渐变，但收益数字继承页面级 `--up/--down`。白色主题的 `#cc3b55` 和 `#108471` 在卡面背景上仅约 1.15–1.24:1。汇总卡辅助文字同时存在 9.5px 和 64% 白色过低的问题。
- 修复：新增卡面专用 `--on-brand-up: #ffe3e6`、`--on-brand-down: #a5ffdd`、`--on-brand-muted: rgba(255,255,255,.9)`；收益数字 13→14px、字重 720，辅助文字 9.5→10.5px，提高标题/徽标不透明度；文案「按最近最新净值」改为「按最新披露净值」。仅改移动端。
- 验证：`pnpm test` 66 项通过，`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`git diff --check` 通过；`pnpm tauri android build --debug --apk --target aarch64` 通过，APK 覆盖安装到 `FundDesk_API35` 后冷启动保持白色主题。修复后下跌绿/上涨红对比度约 4.52:1 / 4.99:1，CDP 截图确认颜色、字号和文案生效。证据与 APK SHA-256 见 `qa/2026-12-12-mobile-hero-contrast/verification.md`。
- 体验报告：新增 `docs/体验检查报告-2026-12-12-移动端.md`，按 P1/P2 记录小字号与低对比、44px 触控热区、金额无千位分隔、空看板首屏、详情重复标题、技术术语、期货“数据”时间口径和表格页控制重复等问题。
- 产物：`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，SHA-256 `0e874d7b86aa0e5d4e356c931e2c2f3e14c9217be5fe0166e2ae8796ba751462`。
- 未覆盖/风险：未在真实 Android/iPhone 手机上验收；未部署线上网页、未创建 Android 热更新包。模拟器硬件截屏偶发漏绘卡片顶部，CDP 截图正常，后续移动端 UI 验收优先使用 CDP 截图。工作树改动尚未提交/推送。

## 2026-12-12 移动端原生/网页分支审计（网页已部署）

- 审计范围：`isNative` / `isAndroidNative`、`useNativeUpdate`、Tauri/plugin 直接调用、所有 `ActionRow`/Button 处理器、文件选择/下载/剪贴板/图片保存等跨端 API。
- 修复结论一：关于页除原生更新控制器外，额外加 `!isNative` 保护；即使未来出现非 Android 原生壳，也不会误走网页构建检查或无效原生接口。
- 修复结论二：社群「保存二维码图片」原先用 `<a download>`，Android WebView 可能无反馈，且 WebP 会以 `.png` 扩展名保存。现改为 Canvas 转 PNG 后调用统一 `saveMobileImage`：Android 走原生保存，网页走浏览器下载，并显示“二维码已保存”或错误 Toast。
- 其余检查：所有 `ActionRow` 均有处理函数；原生 hotswap 调用只存在于 `nativeUpdate.ts` 且未启用时不返回控制器；文件导入、备份导出、图片保存均在 `api.ts` 内按 `isNative` 分流；Tauri 事件监听仅在原生注册；Android 原生壳绕过账号登录，网页才走 AuthGate。未发现其他同类死按钮或网页误调原生接口。
- 验证：`pnpm test` 66 项通过；新增社群二维码保存回归测试。另用独立 Chrome 390×844 手机视口、模拟登录态实际走完“我的 → 关于与更新 → 检查更新”和“我的 → 加入社群 → 保存二维码图片”，确认检查结果/Toast、二维码下载文件名与 PNG 数据均正常。
- 网页部署：线上入口 `assets/index-CHVdPhI-.js`，MobileRoot `assets/MobileRoot-Cb_t8y2X.js`，CSS `assets/MobileRoot-CFcGy3YU.css`；备份 `/www/backup/funddesk/dist-before-platform-audit-20261212-1340.tgz`，旧目录 `/www/wwwroot/fund.52310.cn/dist.old.platform-audit-20261212-1340`。
- 未覆盖/风险：只部署网页版，未重建 Android APK、macOS DMG 或 Windows NSIS；未在真实手机上手工点按社群保存与检查更新。工作树改动尚未提交/推送。

## 2026-12-12 「检查更新」可见反馈与网页构建比对（网页已部署）

- 真正根因：`useNativeUpdate` 在网页环境虽然 `enabled=false`，仍返回非空控制器，导致「关于与更新」误走 Android 更新卡；按钮调用原生 `hotswap_check`，网页没有该插件，函数直接返回，所以点击完全无反应。首次修复只改了网页检查逻辑，但实际页面被这个原生分支覆盖。
- 分支修复：`useNativeUpdate` 在未启用时返回 `undefined`；网页版恢复渲染网页构建检查，Android 才显示原生应用更新卡。新增回归测试 `does not expose the native update controller on web`。
- 产品逻辑：网页版请求同源 `/index.html?__check=时间戳`，读取最新构建入口模块并与当前页面入口比对；相同显示“当前已是最新网页版”，不同提示“发现新网页版本，刷新页面后生效”，按钮变为“刷新页面使用新版本”。
- 状态与保护：检查中、已最新、可刷新、失败四态和“上次检查 HH:mm:ss”；检查中按钮禁用并显示旋转指示；成功/失败同时弹 Toast；12 秒超时、in-flight 锁、离开页面时取消。
- 构建标识：网页构建号更新为 `2026.12.12.2`，用于判断手机是否已加载新资源。
- 验证：`pnpm test` 65 项通过；`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`git diff --check` 通过。另用独立 Chrome 390×844 手机视口、模拟登录态实际进入「我的 → 关于与更新」并点击按钮，确认显示网页构建 `2026.12.12.2`、绿色“当前已是最新网页版”、检查时间和 Toast，且不再出现 Android「应用更新」卡。
- 网页部署：线上入口 `assets/index-D5VmjEjZ.js`，MobileRoot `assets/MobileRoot-CeqSYue1.js`，CSS `assets/MobileRoot-CFcGy3YU.css`；最终回滚备份 `/www/backup/funddesk/dist-before-web-update-branch2-20261212-1333.tgz`，旧目录 `/www/wwwroot/fund.52310.cn/dist.old.web-update-branch2-20261212-1333`，上一版 `dist-before-web-update-branch-20261212-1332.tgz` 保留。
- 线上校验：`/healthz` 正常，`/sw.js` 与 `/manifest.webmanifest` 均 200；新包含网页构建检查文案，不再依赖 `api.github.com`。
- 未覆盖/风险：只部署网页版，未重建 Android APK、macOS DMG 或 Windows NSIS；未在真实手机上手工点按验收。工作树改动尚未提交/推送。

## 2026-12-12 「关于与更新」页清理（网页已部署）

- 需求：按手机截图处理三项问题：移除「网页版随服务端部署更新」说明和「复制发布页地址」按钮；修复「应用版本说明」点击无反应；不再展示 Tauri/Rust 等技术架构。
- 关于页：删除公开发布结果里的绿色说明、复制按钮及复制逻辑；版本副标题只保留网页构建日期或 Android 版本号。
- 版本说明：新增 `version-notes` 路由和 `VersionNotesScreen`，从「应用版本说明」进入；展示当前网页构建/Android 版本及 7 条用户向近期更新，不包含框架、签名、WebView、PWA 等实现术语。Android 更新卡同时移除 minisign、HTML/JavaScript 资源包等技术描述。
- 测试：新增入口跳转、版本说明内容和架构文案不出现的前端测试；`pnpm test` 61 项通过，`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`git diff --check` 通过。
- 网页部署：`dist` 已覆盖 `/www/wwwroot/fund.52310.cn/dist`，线上入口 `assets/index-B126WPna.js`，MobileRoot `assets/MobileRoot-BH1R543n.js`，CSS `assets/MobileRoot-Cx4NDqYt.css`；原始回滚备份 `/www/backup/funddesk/dist-before-about-cleanup-20261212-1323.tgz` 和 `/www/wwwroot/fund.52310.cn/dist.old.about-cleanup-20261212-1323`，中间版本在 `dist.old.about-cleanup-20261212-1324`。Nginx `open_file_cache` 曾短暂返回旧首页，已 `nginx -t` 后 reload 清除。
- 线上校验：`/healthz` 正常，`/sw.js` 与 `/manifest.webmanifest` 均 200；新 MobileRoot 中旧说明/复制入口/Tauri/Rust/minisign 字样均为 0，`version-notes`、`近期功能更新`、`应用版本说明` 存在。
- 未覆盖/风险：本轮只改移动端共享界面并部署网页版，未重建 Android APK、macOS DMG 或 Windows NSIS；未在真实手机上手工点按验收。工作树改动尚未提交/推送。

## 2026-12-12 Android 界面热更新红点与「重启以更新」（本地完成，未提交）

- 需求：Android 有新版本时，「我的 → 关于与更新」显示红色角标；进入后出现「重启以更新」，点击自动关闭并重开。
- 方案：新增 `tauri-plugin-hotswap` 0.0.5 的 Android 签名 OTA，只替换 HTML/JS/CSS/图片，不改 Rust 内核和系统权限。公开清单固定为 `https://fund.52310.cn/mobile-update/android/latest.json`，使用现有桌面 updater 的 minisign 公钥验签；私钥仍只在 `~/.tauri/funddesk.key` 或 CI Secret。
- Rust：新增 `src-tauri/src/mobile_update.rs`，从 `tauri.conf.json` 的 updater 公钥解出 minisign `RW...` 行，配置 32 MB 上限、2 个保留版本和 30 分钟轮询；Nginx 对未知路径返回首页 HTML 时按「无更新」处理。`scripts/android/MainActivity.kt` 增加 `FundDeskNative.restartApp()`，通过 Activity 重建自动重开，并给窗口设置主题背景色，修复重建后状态栏黑块。
- 前端：新增 `src/mobile/nativeUpdate.ts`；App 成功显示看板后调用 `notifyReady`，检查、后台下载并监听进度。「我的」红点为 `.m-update-dot`，关于页状态包括检查、准备、已下载、错误；准备完成后按钮为「重启以更新」，点击调用 `hotswap_activate` 后重建页面。网页版仍保留原来的公开发布记录查看。
- 发布工具：新增 `scripts/prepare-mobile-update.sh` 和 `pnpm mobile:update`，支持 `--build`、版本、递增 sequence、min binary version、notes 和输出目录；生成 tar.gz、`.sig`、`latest.json`、`SHA256SUMS.txt`。说明见 `docs/移动端热更新.md`。
- 验证：`pnpm exec tsc --noEmit`、`pnpm test`（59 项，含新增 3 项更新 UI 测试）、`pnpm build`、`pnpm build:mobile`、`git diff --check`、`cargo check -p funddesk`、Android debug APK 构建通过。
- 实机：API 35 模拟器用本地签名清单完成 1.1.1 → 1.1.2 两次升级；红点、下载、重启、版本切换、红点消失、`confirmed=true` 全部通过。证据与步骤在 `qa/2026-12-12-mobile-hot-update/`。
- 正式包：`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，约 436 MB，SHA-256 `0c63884fbf6f07ed080d821aba20bb8e364ac5a7492101dfdb06c7d828e77744`；已清除模拟器测试 OTA 数据并安装，正式包中确认无 `127.0.0.1:8787` 测试地址。
- 未覆盖/风险：尚未向公开清单目录发布首个正式 OTA；未在真实 Android 手机上验收；Activity 重建与状态栏仅在 API 35 模拟器验证；debug APK 仍未创建发行 keystore，热更新不影响完整 APK 的签名发布流程。本轮未提交、未推送。

## 2026-12-12 移动端白色/黑色主题独立于系统（网页已部署）

- 背景：手机系统为黑色时，移动端选择白色仍可能被 WebView/PWA 自动反色；冷启动首屏还会先按系统主题取色，Android 状态栏图标也只跟随系统。
- 根因：`data-theme` 只切换了 CSS 变量，但 `color-scheme` 仍是普通的 `light`/`dark`，没有明确禁止 UA 自动反色；主题仅在看板接口返回后应用；Android 壳的 `enableEdgeToEdge` 初始样式取系统夜间模式。扩大测试后又发现 Android 13 的 WebView 不会自动补状态栏安全区，Android 10 的透明系统栏会保留白色图标。
- 修复：新增 `src/mobile/theme.ts` 统一主题设置归一化、解析、持久化和应用；显式白色/黑色优先于系统，只有“跟随系统”才读取 `prefers-color-scheme`。页面改为 `color-scheme: only light/dark`，并同步 `meta[name=color-scheme]`、`meta[name=theme-color]`。`index.html` 在 React 前读取本地主题上色，避免首屏闪色。外观页选择后立即预览，保存后写入看板与本地，取消返回则恢复原主题；选项文案改为“跟随系统 / 白色 / 黑色”。
- Android：`scripts/android/MainActivity.kt` 增加 `FundDeskNative.setTheme` 桥，按实际页面主题切换状态栏/导航栏明暗图标并记住上次主题；仍关闭 WebView algorithmic darkening（Android 13+）和 `FORCE_DARK`（Android 10–12）。Android 15 以下不再强制 edge-to-edge，改为 `decorFitsSystemWindows` + 主题色系统栏，避免 Android 13 顶部裁切；Android 15+ 继续 edge-to-edge。
- 自动化覆盖：`pnpm exec tsc --noEmit`、`pnpm test`（56 项：主题矩阵、启动前脚本、外观页即时预览/取消/保存失败/旧间隔、表格排序拖动）、`pnpm build:mobile`、桌面 Vite 构建检查、`pnpm tauri android build --debug --apk --target aarch64` 均通过。Android 10（API 29）额外实测旧刷新间隔 `15 → 10` 的保存修复。
- Android 矩阵：API 29/Android 10 实测系统浅色 + 应用白色/黑色及重启；API 33/Android 13 实测系统黑色 + 应用白色/黑色及重启；API 35/Android 15 实测系统黑色 + 应用白色、系统白色 + 应用黑色、跟随系统实时切换及重启。三类系统的状态栏/导航栏图标均随应用主题变化。证据在 `qa/2026-12-12-mobile-theme-matrix/`。
- 界面覆盖：Android 15 白/黑主题下检查看板、行情中心、期货、完整表格、基金详情、我的和外观页；PWA 在 360/390/430 三种宽度、白/黑主题下检查登录页，无横向溢出，页面背景和卡片颜色正确。
- Android 包：`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，约 429 MB，SHA-256 `0e80e62bbd6b1cb9d5f89ef9941e1bd44485d5cafd48e1ed5751da4026ddb3d6`；已安装到 API 29/33/35 三套模拟器，测试结束恢复应用白色、系统黑色。
- 网页部署：移动端 dist 已覆盖 `/www/wwwroot/fund.52310.cn/dist`，入口 `assets/index-67k6CmKd.js`，MobileRoot `assets/MobileRoot-Dv25nijQ.js`，CSS `assets/MobileRoot-DWCdXySo.css`；旧目录 `/www/wwwroot/fund.52310.cn/dist.old.mobile-theme-20261212-121120`，回滚备份 `/www/backup/funddesk/dist-before-mobile-theme-20261212-121120`。线上 `/healthz`、`/sw.js`、`/manifest.webmanifest` 均正常。
- 线上 PWA 验证：Playwright 设置本地主题为白色/黑色后分别得到 `data-theme=light/dark`、`color-scheme=light only/dark only`、`meta[name=color-scheme]=only light/dark`，`theme-color` 与页面背景同步；未启用系统自动反色。
- 未覆盖/风险：未在真实 Android/iPhone 手机上验收；iOS 原生状态栏未加桥接，PWA 依赖 `theme-color`；API 29 模拟器的 `uimode` 被系统镜像锁定为浅色，无法实测“系统黑色 + 应用白色”，但已验证其 `FORCE_DARK_OFF` 编译分支、白色/黑色应用主题和重启。本轮未提交、未推送。桌面端共享 `chart.tsx` 的调色板逻辑已改为只看 `data-theme`，已完成构建检查但未重新打包桌面安装包。

## 2026-12-12 移动端完整表格排序修复、拖动排序与表格测试体系（网页已部署）

- 根因：移动端把隐藏列一起传给只接受可见列的 `reorder_columns`，接口静默不修改；列设置打开时后台刷新会重置本地草稿；表格默认固定按估算涨跌排序且没有“添加顺序”，导致手动顺序不可见。
- 修复：列设置改为先保存可见列、再按精确可见列顺序提交；面板打开期间冻结草稿；默认改为添加顺序；表头/排序面板支持升降序；列顺序和基金行顺序改为 Pointer Events 拖动，支持短拖动、边缘滚动和键盘调序。基金行拖完不会误触详情。
- 默认列：新看板顺序为基金名称、估算涨跌、持有金额、日收益、持有收益、持有收益率、净值涨跌、估算时间；已有自定义顺序不强制覆盖，列设置提供“恢复推荐顺序”。
- 测试体系：新增 Vitest、Testing Library、jsdom 和 32 项前端测试；新增 `src/mobile/tableModel.ts` 承载排序/列计划/拖动落点纯逻辑。`pnpm test`、`pnpm test:table` 均 32 项通过；`cargo test -p funddesk-core --locked` 121 项通过、5 项网络/真实看板测试忽略。
- 实机验证：Android `FundDesk_API35` 实测表头升降序、排序面板、添加顺序、基金行短距离拖动、列拖动保存、恢复推荐顺序、重启持久化，以及浅色/深色表格。证据在 `qa/2026-12-12-mobile-table-sort-drag/`。
- Android：debug universal APK 重新构建并安装，大小约 429 MB，SHA-256 `4fc393de6231abdcf2954de35cc613af8d54f9843fa9972b593c600eb1aa0933`。
- 网页部署：移动端 dist 已覆盖 `/www/wwwroot/fund.52310.cn/dist`，入口 `assets/index-D529IvoN.js`，MobileRoot `assets/MobileRoot-CLuJ4GoP.js`，CSS `assets/MobileRoot-CHAWcj-1.css`，Tools `assets/Tools-Cu_9XdrN.js`；旧 dist 备份 `/www/backup/funddesk/dist-live-before-table-sort-20261212-115016`，`/healthz` 返回 ok。
- 文档：README、CONTRIBUTING、使用指南已补充 `pnpm test`、`pnpm test:table` 和手机端排序/拖动说明。
- 未覆盖/风险：未在真实 iPhone/Android 手机上验收；macOS/Windows 桌面安装包本轮未重建；已有用户的自定义列顺序会保留，需要主动点“恢复推荐顺序”才会切到新默认。本轮改动尚未提交/推送。

## 2026-12-12 移动端完整表格名称代码同列与新浪式涨跌标签（网页已部署）

- 范围：只改移动端 `TableScreen` 和移动端样式，桌面表格结构未改；不改变数据模型、行情接口或持仓数据。
- 名称与代码：完整表格的冻结名称列从 156px 收窄到 124px，名称在上、六位代码在下；代码不再作为独立数据列重复出现。列设置移除独立代码项，基金名称固定显示且不可隐藏。
- 涨跌样式：`estimateRate` 和 `navRate` 改用新浪式实心圆角标签，上涨红底、下跌绿底、无数据灰底；深色主题下提高标签文字对比度。实测与深色表格搭配正常，因此保留该样式。
- 分时图：本轮没有在基金表格中加入分时图。
- 验证：`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`pnpm tauri android build --debug --apk --target aarch64` 通过；Android `FundDesk_API35` 实机核对浅色/深色表格、横向滚动、涨跌标签和列设置。证据在 `qa/2026-12-12-mobile-table-sina-style/`。
- Android：debug universal APK 已重新构建并安装到模拟器，大小约 429 MB，SHA-256 `662abd1f41885f136fd8f11c2a5803579b22ca6b784232c21318dd6d5cb9444a`。
- 网页部署：移动端 dist 已覆盖 `/www/wwwroot/fund.52310.cn/dist`，入口 `assets/index-BP5tJ8Bh.js`，CSS `assets/MobileRoot-xDwzCnyF.css`，Tools `assets/Tools-DZC5ur7R.js`；旧 dist 备份 `/www/backup/funddesk/dist-live-before-table-sina-final-20261212-110135`，`/healthz` 返回 ok。PWA 导航为网络优先，重新打开即可获取新资源。
- 未覆盖/风险：未在真实 iPhone/Android 手机上验收；Windows 和 macOS 桌面表格未改，也未重新打包桌面安装包；本轮改动尚未提交/推送。

## 2026-12-12 移动端刷新/主题/返回滚动与期货移除（v1.0.38 本地构建，网页已部署）

- 范围：桌面端、Android 和网页版移动端；版本号提升到 `1.0.38`（`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`Cargo.lock`、使用指南），新增 `release-notes/v1.0.38.md`。
- 刷新：`MOBILE_REFRESH_SECONDS` 从 15 改为 30；移动端看板、行情、期货前台自动刷新都按 30 秒；主看板和行情的手动刷新继续沿用全局 10 秒最短间隔。`Dashboard`、`Me`、外观页文案已同步。
- 期货移除：`AppState` 新增 `futures_hidden`，内置品种被移除后写入数据目录 `futures-hidden.json`；`futures_quotes` 先按隐藏列表过滤，全部移除时返回空列表而不报“暂无报价”。`remove_futures` 允许移除任意内置/自选品种，`add_futures` 对隐藏的内置品种执行恢复并追加到自定义顺序末尾；桌面端和移动端菜单都显示“移除”，桌面搜索弹窗只把当前列表中的品种标为已添加，移除后可直接搜索重新添加。网页同步文件列表加入 `futures-hidden.json`，同步恢复时同时恢复隐藏列表。
- 主题：移动端主题仍写入 `board.settings.theme`；新增 `scripts/android/MainActivity.kt` 并在 `scripts/sync-android-assets.sh` 构建前覆盖生成工程的 `MainActivity`，Android 13+ 关闭 WebView algorithmic darkening，Android 10–12 关闭 `FORCE_DARK`，避免系统深色时选择浅色仍被 WebView 强制变暗。网页端同时根据实际主题更新 `meta[name=theme-color]`，PWA 状态栏与页面主题一致。外观保存时对旧数据不合法的刷新间隔回退到 10 秒，避免主题保存被间隔校验挡住。
- 返回滚动：`MobileApp` 按稳定路由键记录 `.m-route .m-scroll` 的 `scrollTop`，`push`/浏览器 `popstate` 前保存，返回时在首帧和 360ms 定时器中恢复；基金、指数、行情、期货、设置等从列表进入下一级后返回不再回顶部。
- 验证：`pnpm exec tsc --noEmit`、`pnpm build`、`pnpm build:mobile` 通过；`cargo test -p funddesk-service -p funddesk-webserve` 27 项通过（含新增隐藏期货文件测试）；`cargo check -p funddesk`、`cargo check -p funddesk-webserve` 通过；Android `:app:compileUniversalDebugKotlin` 通过。Chrome 本地 mock 实测浅色主题保存后 `data-theme=light`、页面背景 `rgb(243,245,251)`、返回滚动恢复 500px；Android 模拟器实测深色→浅色切换成功、基金列表进入详情后返回保持原滚动位置、期货 VIX 内置品种可移除并在搜索中重新添加，计数 11→10→11。
- macOS：`release/FundDesk-1.0.38-macOS-universal.dmg` 已构建并 ad-hoc 签名，DMG SHA-256 `269f7123e06ba3d73ac22db745c1958e0aeba18e450c40086313dff7d58fa05c`，大小 17,857,445 字节；旧 1.0.37 应用备份到 `~/Library/Application Support/FundDeskDesktop/app-backup.v1.0.37.20261212-103227`，1.0.38 已用 `ditto` 安装到 `/Applications/基金看板.app`，`CFBundleShortVersionString`/`CFBundleVersion` 均为 `1.0.38`，universal x86_64 + arm64，签名校验通过。实机打开期货页确认每个内置/自选品种行都出现“移除”，新增搜索说明允许移除后重新添加。
- Android：debug universal APK 已重新构建并安装到 `FundDesk_API35`，应用版本 `1.1.0`，APK `src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，大小 428 MB，SHA-256 `dad95715e4a82528d1228e5617d1f1f572bfa4aa0a691f7e71a28b1d70e6a710`；截图证据在 `qa/2026-12-12-mobile-fixes/`。测试结束后 VIX 已恢复、主题恢复浅色，未改动用户持仓/同步数据语义。
- 网页部署：移动端 dist（入口 `assets/index-CND603S4.js`，MobileRoot `assets/MobileRoot-6TvbUKdS.js`，Futures `assets/Futures-ebZ39vZf.js`）已覆盖到 `/www/wwwroot/fund.52310.cn/dist`，线上 Web 构建日期更新为 `2026.12.12`；旧 dist 备份 `/www/backup/funddesk/dist-before-v1.0.38-20261212-1036.tgz`。服务器 `/www/wwwroot/fund-src` 同步 `crates/service/src/lib.rs`、`crates/webserve/src/main.rs` 后 `CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve` 成功，替换后二进制 SHA-256 `24188d9da39ecb129e7e93fce16419a4e7f6c6cd92a86e8c2fdc6ed3945c3cdc`，`funddesk-web` active，`/healthz` 返回 ok，首页和 `/sw.js` 均 200。旧二进制备份 `/www/backup/funddesk/funddesk-webserve.before-futures-hidden-20261212-1036`。
- 线上服务实测：在服务器启动隔离 legacy 实例（端口 18788、临时空看板、`FUNDDESK_AUTH_MODE=legacy`），通过 `/api/invoke` 实测 `futures_quotes` 11 项 → `remove_futures VX` 10 项且写入 `futures-hidden.json` → `add_futures VX` 11 项且隐藏文件清空；测试实例和临时目录已清理。生产 `funddesk-web` 未做真实账号写操作。
- 未覆盖/风险：Windows x64 NSIS 安装包本轮未重建，Parallels Windows 10 虚拟机处于停止状态；未在真实 iPhone/Android 手机上验收，未覆盖弱网和 PWA 旧缓存升级；Android 测试使用 debug APK，未生成发行 keystore 包。工作树改动和 v1.0.38 产物尚未提交/推送或创建 Release。

## 2026-12-12 PWA manifest MIME、注册限流提示与后台删除路由清理（已部署并推送 00:41 CST）

- 范围：网页/PWA 的 manifest 响应头、Service Worker 缓存版本、webserve 注册限流提示，以及 `fund_backend` 后台删除账号路由清理；桌面端、Android 包和业务数据结构未改。
- manifest：线上 `https://fund.52310.cn/manifest.webmanifest` 原返回 `application/octet-stream`；已在 Nginx vhost 的 `location = /manifest.webmanifest` 增加 `default_type application/manifest+json;`。复测响应头为 `application/manifest+json`，manifest 内容正常。
- Service Worker：`public/sw.js` 与 `src/main.tsx` 的 shell cache 从 `funddesk-shell-v5` 升级到 `funddesk-shell-v7`，安装时用 `cache: "reload"` 强制重新获取 manifest，避免已安装 PWA 继续使用旧 manifest 响应缓存；线上 `sw.js` 已确认返回 v7，新的入口为 `assets/index-DfCgy65L.js`。
- 注册限流：`crates/webserve/src/main.rs` 新增 `allow_with_wait`，限流器返回剩余等待时间；注册接口保留 3 次/小时的有效注册额度，并新增 10 次/分钟的请求保护。3 次/小时检查移到验证码校验之后，验证码输错不再消耗小时额度；超限提示显示“约 N 分钟后再试”或剩余秒数。
- 后台清理：删除 `route/app.php` 的 `accounts/:id/delete` 路由和 `app/controller/Account.php` 的 `deleteAccount()`，后台不再保留无界面入口的删除账号调用；用户自助删除与 webserve 内部删除接口保持不变，符合 `AGENTS.md` 的“删除只走内部 API”约定。
- 验证：`pnpm build:mobile` 通过；`cargo test -p funddesk-webserve` 18 项通过；本地隔离 webserve（虚构看板、不接生产库）实测前 10 次注册请求未被 3 次/小时限制，第 11 次返回 429 并提示剩余 59 秒，证明 10 次/分钟请求保护生效；PHP 路由/控制器 `php -l` 通过。`cargo fmt --all -- --check` 仍被 `crates/service/src/lib.rs` 与 `crates/webserve/src/main.rs` 的既有格式差异阻挡，本轮新增行未产生新的格式差异。
- 线上验收：manifest `content-type` 正确；`sw.js` 为 v7；首页入口加载新 bundle；`/healthz` 返回 ok；后台登录页 200；已移除的 `POST /admin/accounts/1/delete` 返回 404；后台 `/admin` 因部署清缓存返回 302 到登录页，属预期。
- 部署与回滚：Nginx 配置备份 `/www/backup/funddesk/fund.52310.cn.conf.before-manifest-mime-20261212-003044`；旧 dist 目录 `/www/wwwroot/fund.52310.cn/dist.old.sw-v7-20261212-004100`，更早备份 `/www/backup/funddesk/dist-before-sw-v6-20261212-003044.tgz`；webserve 新二进制 SHA-256 `69663a0fcd1928dcced1305a81816af4f1b913bd83d3817e5ab559feb6e7e7ac`，旧二进制 `/www/backup/funddesk/funddesk-webserve.before-register-retry-20261212-003044`；后台源文件备份 `fundadmin-route-app.php.before-delete-20261212-003044`、`fundadmin-account-controller.php.before-delete-20261212-003044`。部署脚本里的 `systemctl reload php-fpm-83` 因该 LSB unit 处于 failed/inactive 被忽略；实际 PHP-FPM master 一直在运行，已改用 `/etc/rc.d/init.d/php-fpm-83 reload` 完成重载，当前 master PID `1177314`。`scripts/deploy.sh` 已改为优先 init 脚本重载，再回退 `systemctl`，避免再次静默跳过。
- 代码提交：`fund_win` 提交 `ba169fa`（`feat: add web account sync and PWA hardening`），已推送 GitHub `origin/main` 与 Gitee `gitee/master`；`fund_backend` 提交 `21c1190`（`fix: remove admin account deletion route`），已推送 Gitee `origin/master`。工作树无未提交的业务改动。
- 未覆盖/风险：未在唯一真实生产账号上执行禁用、撤销会话或删除；Android 原生包未重打/重测；已有 PWA 需要关闭重开或等待 Service Worker 更新后确认缓存已到 v7。

## 2026-12-11 管理后台 P2：角色 / 2FA / 系统健康 / 批量 / 邀请漏斗（已部署 23:28 CST）

- 范围：只改 `/Volumes/Ju SSD/project/fund_backend` 管理后台；webserve 二进制、桌面端、网页版业务结构均未改动。线上后台 `https://4qekbpvgf2dwh0xcrji7.52310.cn/admin`。
- 角色权限：`admin_users.role` 支持 `super_admin/operator/viewer`。viewer 的 POST 写请求在 `AdminAuth` 统一 403，只能访问 `/admin/me` 自助改密/2FA；operator 可处理账号、邀请码、审计，但 `/admin/system` 403；仅 super_admin 可管理管理员。侧栏只对 super_admin 显示“管理员”。
- 管理员保护：不能降级/禁用当前登录管理员；不能移除或禁用最后一个可用超级管理员；不能通过管理员页重置自己的 2FA；创建管理员必须选择角色；`bin/create-admin.php` 新建首个管理员时写入 `super_admin`。
- 两步验证：新增 `app/service/Totp.php`（RFC 6238、Base32、±1 窗口、`totp_last_step` 防重放）、8 个一次性恢复码（只存 SHA-256 摘要）、5 分钟 pending session、连续失败 5 次回登录页。新增 `/admin/2fa` 登录第二步和 `/admin/me` 账号安全页。
- 2FA 运维兜底：新增 `php bin/reset-admin-2fa.php <账号>`，服务器命令行可清除唯一超级管理员的 2FA，并写入 `admin_ip=cli` 的审计日志。
- 二维码：Web PHP 的 `exec()` 被禁用，最初服务端 `qrencode` 方案会 500；已改为浏览器端本地 `public/static/lib/qrcode.min.js` 渲染 `otpauth` 链接。手动密钥始终可见，不依赖外部 CDN。
- 管理员页：`/admin/system` 重写为角色、状态、2FA、最近登录和操作列；支持改角色、启用/禁用、重置其他管理员 2FA；原“修改我的密码”迁到 `/admin/me`。
- 批量操作：账号列表支持全选/批量启用/批量禁用/批量撤销会话；禁用必须填写原因。后台在调用内部 API 前校验账号真实存在，避免 webserve 对不存在 ID 返回成功时虚报“成功 1 个”。
- 系统健康：`/admin/health` 已收敛为系统/数据完整性/安全/运营异常，只展示 webserve、指标缓存、账号数据断链、看板 JSON 异常、24h 登录异常和过期邀请码；顶部红点/铃铛只统计这些需要人工介入的异常，并修复 ThinkPHP `max('computed_at')` 被转成浮点导致页面显示“20:26”的问题。
- 健康口径最终修正：用户进一步确认“基金是否估值不属于管理员关心，也不是系统错误，不影响用户使用”。已把待估值、7 天未活跃、7 天未同步、空看板从系统健康页和工作台待办中移除，不显示红点；这些只保留在用户列表/详情和“资产数据说明”里供客服排查。系统健康页新增账号数据断链/看板 JSON 异常两个真正的数据完整性检查，工作台恢复为“今天需要处理什么”，只有登录异常和邀请码异常；当前四类系统异常均为 0，红点完全消失。
- 工作台资产口径：估值覆盖、成本/市值/盈亏、全部看板体积、文件数和热门基金都只统计手机号账号；匿名旧看板不再出现在工作台。没有已估值持仓时，市值、浮盈亏、收益率显示“—”，热门基金显示空状态。
- 匿名旧看板清理：删除旧用户列表/详情、`scope=legacy` 历史数据筛选、旧看板绑定、旧用户删除和文件页旧看板归属逻辑；删除 `User` 控制器和旧模板。`/admin/users` 与 `/admin/users/:id` 兼容重定向到账号列表，`/admin/users/:id/export` 重定向到新的 `/admin/boards/:id/export`。指标缓存只重建手机号账号的看板，旧看板指标行已自动删除；文件列表只显示已绑定账号的文件。
- 死代码清理：删除 `LoginLog::legacyIndex`、`System::legacyLogs` 及 `app/view/login_log/index.html`、`app/view/system/logs.html`；`/admin/logins`、`/admin/logs` 只保留到安全审计页的重定向。服务器同步删除仓库中已不存在的 `User.php` 与旧模板，避免残留可访问代码。
- 邀请转化：邀请页新增“已发出 → 已注册 → 已同步数据 → 7 日活跃”漏斗；只统计 `code_cipher IS NOT NULL` 的新码，20 个历史码单独排除。
- 审计导出：`/admin/security/export?tab=login|admin` 导出当前筛选 CSV（最多 5000 行，UTF-8 BOM），导出动作写管理员操作日志。
- 迁移：`admin_users` 新增 `role/totp_secret/totp_enabled/totp_last_step/recovery_codes`；`bin/migrate.php` 幂等执行并保证至少一个可用超级管理员；文档 `README.md`、`AGENTS.md` 已同步。
- 验证：PHP 全部改动 `php -l` 通过；`node --check public/static/admin.js`、`node --check public/static/lib/qrcode.min.js`、`git diff --check` 通过。`/admin`、`/admin/accounts`、`/admin/invites`、`/admin/health`、`/admin/security`、`/admin/system`、`/admin/me`、`/admin/files` 全部 200；`admin.css/js`、`qrcode.min.js` 均 200。删除服务器死代码并 reload 后再次确认 `/admin/login` 200、`/healthz` 200。
- 真实 2FA 闭环：实际开启 admin 2FA → 获取密钥/恢复码 → 退出后用 TOTP 登录 → 再用一次性恢复码登录（剩余 7 个）→ 重新生成 8 个恢复码 → 关闭 2FA。最终 `totp_enabled=0`、secret/recovery 均为 NULL，避免锁死唯一管理员。
- 角色闭环：创建临时 viewer → 验证侧栏“只读”、无邀请创建表单/作废按钮、无批量栏、`/admin/system` 403、批量写 403；改为 operator 后验证可创建/作废邀请码、`/admin/system` 仍 403。临时管理员已删除。
- 管理员闭环：创建管理员、改角色、禁用后其现有会话立即失效、重新启用、重置其 2FA 均验证通过；临时管理员和对应 QA 审计日志已清理。
- 批量校验：空选择、禁用无原因均返回明确提示；不存在的账号 ID 现在返回 `所选账号不存在`，不会再显示成功。未对真实生产账号执行禁用/撤销会话，避免影响唯一真实用户。
- 系统健康/审计：系统健康页四类异常均为 0，webserve `在线`，指标缓存时间正常；`?refresh=1` 302 回系统健康页。管理员 CSV 49 条数据；登录日志 CSV 只有表头（当前 `app_login_logs` 为 0）。账号页、文件页、旧用户 URL 重定向和 `/admin/boards/28/export` 均实测 200；旧看板 `/admin/boards/2/export` 返回 404。
- 视觉验收：用真实浏览器登录后台，检查工作台、数据健康、管理员、账号安全、邀请与增长桌面全页；移动端 390px 视口 `scrollWidth=innerWidth=390`，页面无横向溢出，健康表格在卡片内横向滚动。截图确认角色标签、2FA 卡片、漏斗、批量栏和告警铃铛样式正常。
- 部署与备份：部署前备份 `/www/backup/funddesk/pre-admin-p2-20261211-224126`（`fundadmin-src.tgz` + `databases.sql.gz`，600）。`scripts/deploy.sh` 执行 composer、`bin/migrate.php`、`php think clear` 和 PHP-FPM reload；本轮多次重新部署以修复 2FA 二维码和批量校验。最终死代码清理前另备份 `/www/backup/funddesk/deadcode-20261211-232808.tgz`（600），删除服务器残留的 `User.php`、`app/view/user/*`、`login_log/index.html`、`system/logs.html`，`service php-fpm-83 reload` 成功；本地核心文件 SHA-256 与线上一致。
- 清理后线上状态：管理员 1 个（`admin`，`super_admin`，2FA 未启用）；手机号账号 1 个；历史邀请码 20 个、新邀请码 0 个；`app_login_logs=0`；临时管理员 id=3/4（viewer/operator/UI QA）、测试邀请码 id=25/26 和对应 QA 审计日志均已删除。旧匿名看板 `web_users.id=2` 的数据库行仍保留，但后台已无入口、已从指标缓存移除；如需物理清理需另行确认。
- 代码提交：后台仓库 `fund_backend` 的 P2 主体已提交 `0faad4b`；匿名旧看板移除与死代码清理提交 `75736e8`（`refactor: remove anonymous legacy board management`），已推送 Gitee `master`（`4d919f9 → 0faad4b → 75736e8`）。
- 后续变更：匿名旧看板移除、告警口径修正和最终死代码清理均已部署并提交；后台仓库工作区干净。
- 未覆盖/风险：未在真实生产账号上执行批量禁用/启用/撤销会话成功路径；未接邮件/短信告警，所有异常只在后台站内展示；TOTP secret 在 `funddesk_admin` 中明文存储，依赖数据库与服务器访问控制；恢复码为 40 bit 随机串的 SHA-256 摘要，若数据库泄露仍建议立即轮换；本轮只改后台，未重打桌面/Windows 安装包。

## 2026-12-11 管理后台 P0/P1 重构（已部署 22:18 CST）

- 范围：只改管理后台与 webserve 的邀请码归属字段；桌面端/网页版界面和业务数据结构不变。
- 数据语义：`FundData::parse()` 不再把缺少净值快照的持仓按 0 元计算。`user_metrics` 新增 `valued_holdings_count/missing_nav_count/valued_cost`；后台统一显示“待估值/部分估值/估值完整”和覆盖数，未估值持仓不计入市值与收益率。用户 #28（15 只基金、0 条净值快照）现在显示“待估值 0/15、市值 —”，不再出现 $0.00 的假数据。
- 信息架构：侧栏改为“工作台 / 用户 / 邀请与增长 / 安全与审计 / 管理员”；用户与账号合并到 `/admin/accounts`，`/admin/users` 和 `/admin/users/:id` 分别重定向到用户列表和账号详情；登录日志与管理员操作合并到 `/admin/security`，旧 `/admin/logins`、`/admin/logs` 重定向。
- 工作台：新增待估值、7 天未同步、邀请码待处理、24h 登录异常；展示估值覆盖、可用邀请码、最近管理员操作和数据健康；资产汇总明确只统计已估值持仓。
- 用户中心：默认排除历史匿名看板，新增正常/已禁用/历史数据筛选和估值缺口筛选。账号详情拆为概览、持仓、设备与会话、登录记录、管理员操作、备注六个标签；重置密码、撤销会话、禁用/启用、导出诊断数据、绑定旧看板均可从详情完成。
- 邀请码：表单布局修复，默认展示“可用”；历史码进入独立分组并明确不可恢复；新码支持完整查看/复制、邀请文案、批量复制、CSV 导出和作废。`app_invites` 新增 `used_by_user_id`，webserve 在注册事务内写入；后台展示使用人手机号/账号与使用时间；删除账号时会把对应邀请码的使用人置空，避免出现已删除账号的断链。
- 审计与安全：禁用账号必须填写原因并写入管理员操作日志；新增账号备注表 `funddesk_admin.account_notes`；手机号默认掩码，查看完整手机号会记录审计；时间统一为 `Y-m-d H:i`，移除页脚 `127.0.0.1` 和用户详情原始 JSON/内部表名。
- 迁移：`php bin/migrate.php` 幂等新增指标列和 `account_notes`，并清空 `user_metrics` 触发重建；`scripts/deploy.sh` 已包含迁移、缓存清理和 PHP-FPM reload。
- 验证：`cargo test -p funddesk-webserve` 18 项通过；`cargo check -p funddesk-webserve`、release 构建通过；后台 PHP 全部 `php -l` 通过、`node --check public/static/admin.js` 通过。线上 `/admin`、`/admin/accounts`、`/admin/invites`、`/admin/security`、`/admin/accounts/3`、`/admin/files` 均 200；桌面 1440 和移动 390 宽度截图检查无页面横向溢出。
- 真实链路：生成临时邀请码 id=23 → 注册测试账号 id=9 → 数据库 `used_by_user_id=9`、后台已使用列表显示 `199****0001`；再用邀请码 id=24 / 账号 id=10 验证删除账号后 `used_by_user_id` 自动置空。两轮测试账号、邀请码、测试登录日志和本轮 QA 写操作日志均已清理，生产恢复为 1 个账号、20 个历史邀请码。
- 部署：webserve 二进制 SHA-256 `a6741038b5458cc4d1715512ba41bda4c3f29f16c4a9ec15c411a6b33118ef20`；后台回滚备份 `/www/backup/funddesk/pre-admin-p1-20261211-221046`（旧二进制与后台源码）。
- 未做/风险：没有真实禁用生产账号，只验证了“禁用原因必填”拦截；历史邀请码仍无法恢复；邀请码 `used_by_user_id` 记录最近使用人，当前业务是一码一账号；管理员角色/2FA 仍属后续 P2；本轮未重打桌面安装包。

## 2026-12-11 设备明细与登录日志（已部署 21:47 CST）

- 数据模型：账号仍以 `app_users.id` 为主键、手机号 `UNIQUE`；`app_devices` 增加 `device_model/os_name/os_version/app_version/ip`；新增 `app_login_logs` 记录每次登录/注册成功、失败和禁用拦截。
- 客户端：网页端新增 `X-Device-Model/X-OS-Name/X-OS-Version/X-App-Version` 请求头；Android 从 UA/UA-CH 提取机型和系统，iOS Safari 只能得到 iPhone/iPad 与 iOS 版本，精确机型需原生 App 上报；服务端对 UA 做兜底解析。
- 服务端：`DeviceInfo` 统一从设备 ID、设备头、UA、IP 生成；登录/注册成功记录设备与日志，密码错误、验证码错误、尝试过多、临时密码过期、账号/设备禁用等失败也写日志；`auth_user` 旧会话首次打开会补记设备。登录日志保留 180 天，启动时清理一次并按天清理。
- 后台：新增 `/admin/logins` 登录日志页（按手机号/设备/IP/原因搜索、结果筛选、分页）；`/admin/accounts/:id` 账号详情页展示手机号、状态、设备明细（型号、系统、应用版本、IP、首次/最近活跃、设备标识）和最近 50 条登录日志；账号列表显示最近设备/系统/IP，并可进入详情。
- 隐私：`AuthScreen` 隐私政策、`Me` 注销提示、网页账号指南和 README 同步说明设备/系统/IP 记录及 180 天保留；注销账号会删除账号、设备记录、登录日志和会话。
- 验证：`cargo test -p funddesk-webserve` 18 项通过；`npx tsc --noEmit`、`pnpm build:mobile` 通过；PHP 全部改动 `php -l` 通过。线上实测错误密码记录 `bad_credentials`，正确登录记录 `success`（含 iPhone/Pixel 型号、系统版本、IP、session_id），禁用后记录 `device_disabled`；后台 `/admin/logins`、`/admin/accounts/3`、`/admin/users/28` 均 200。测试账号和日志已清理，生产仅保留原账号，`app_devices/app_login_logs` 为空。
- 部署：webserve 新二进制 SHA-256 `e29818fc3c4a50ba6b04145a31528c4d0e56f9c37e7e03e877cfe7904fcece49`；前端入口 `assets/index-3e-o6nmt.js`；后台已部署并清理模板缓存。回滚备份 `/www/backup/funddesk/pre-login-logs-20261211-214206`；旧前端目录 `/www/wwwroot/fund.52310.cn/dist.old.login-logs-20261211-2144`。
- 风险/未做：网页 iOS 无法取得精确机型；设备型号/IP 属于个人信息，后台仅管理员可见，日志 180 天清理；本轮未重打桌面安装包。

## 2026-12-11 后台用户详情补齐禁用入口、移除删除按钮（已部署 21:28 CST）

- 反馈：用户在 `/admin/users/28` 仍看到“删除用户”，且看不到禁用功能。根因是上一轮只在“账号管理”补了停用/启用，“用户管理”列表和详情仍是旧页面。
- 改动：`User::detail` 关联 `app_users/app_devices`，用户详情显示手机号、账号状态和登录设备数；用户列表与详情新增“禁用账号/启用账号”按钮，复用 `/admin/accounts/:id/status` 内部写链路。`admin.js` 新增 `[data-user-account-action]` 的 CSRF+AJAX 处理。
- 删除入口：用户详情不再显示“删除用户”，账号列表不再显示“删除账号”；`User::delete` / `Account::deleteAccount` 路由保留给旧匿名数据维护或内部脚本，但后台界面不提供入口。文档和 AGENTS 同步说明“长期封禁用禁用，不用删除”。
- 验证：PHP `php -l` 通过，`node --check public/static/admin.js` 通过；线上登录后台复验 `/admin/users/28` 显示“账号正常 / 禁用账号 / 手机号 185****3363 / 登录设备 0 台 / 看板标识不是设备标识”，页面不再出现“删除用户”；`/admin/users` 显示“禁用账号”，`/admin/accounts` 不再出现“删除账号”。`funddesk-web` active，`/healthz`、后台登录页 200。
- 部署：后台源码、模板、`admin.js?v=3` 已覆盖，`php think clear` 并 reload PHP-FPM；系统设置页同步改为“后台界面不提供删除入口”，未改 webserve 二进制，未重打桌面安装包。

## 2026-12-11 后台手机号搜索、账号设备停用与邀请码完整查看（已部署 21:14 CST）

- 需求：后台按手机号搜索太弱；停用账号后手机号和该账号用过的设备都不能登录；邀请码后台要能完整查看。
- 后台搜索：`Account::index` 与 `User::index` 都支持完整手机号、任意手机号片段、`185****3363` 掩码、账号/看板 ID；用户列表展示关联手机号；账号列表新增“登录设备”数和最近设备时间。搜索统一走 `phone_search_pattern()`，不把掩码发给 SQL。
- 设备标识：网页端生成随机 UUID，保存在 localStorage `funddesk.device.id.v1` 与第一方 Cookie `fd_device`，每次 API 请求带 `X-Device-Id`；服务端只保存 `SHA-256("funddesk-device-v1\0" + id)` 到 `app_devices`，并在 `app_sessions.device_hash` 记录会话设备。
- 停用逻辑：登录/注册强制要求设备标识；登录成功记录 `app_devices`；账号状态非 1 时同时按手机号和设备拦截；已登录请求在 `auth_user` 校验设备，旧会话首次打开时会把设备补记到 `app_sessions.device_hash` 和 `app_devices`；停用账号重新启用后设备和手机号一起恢复；删除账号会删除设备映射。登录停用账号且密码正确时也会补记该设备，避免旧账号没有历史设备记录时漏封。
- 邀请码：`app_invites` 新增 `code_cipher`，使用 `FUNDDESK_AUTH_SECRET` 派生的 AES-256-GCM 密钥加密 6 位明文；后台通过本机内部 API 解密后完整展示和复制。升级前的旧邀请码只存 HMAC/前缀，无法恢复，页面明确显示“历史码未保存”。
- 兼容迁移：`Store::ensure_schema()` 自动新增 `app_sessions.device_hash`、`app_invites.code_cipher`、`app_devices`，已有数据不需要手工迁移。
- 验证：`cargo test -p funddesk-webserve` 15 项通过；`pnpm exec tsc --noEmit`、`pnpm build`、`pnpm build:mobile` 通过；PHP 文件在服务器 `php -l` 通过。线上用临时账号实测：同设备第二账号被停用账号连带拦截（403 `device_disabled`），换设备可登录；停用手机号单独登录返回 403 `account_disabled`；重新启用后同设备恢复；登录后的旧会话在停用后立即返回 403；模拟旧版空 `device_hash` 会话首次请求会补记 `app_sessions` 与 `app_devices`；后台手机号片段/掩码/完整号均能命中；后台可看到完整新邀请码，数据库只存密文。测试账号已删除，`app_users` 仅保留原账号，`app_devices` 归零。
- 部署：服务器 `root@139.224.107.146`；webserve 新二进制 SHA-256 `514df3b3ee03551f28b4864f99b91a07f6d081958429d9c874747331074be733`；前端入口 `assets/index-Gs4EcJxQ.js`，Service Worker `funddesk-shell-v5`；后台已通过 `scripts/deploy.sh` 部署并 `php think clear`，PHP-FPM master 已 reload。回滚备份 `/www/backup/funddesk/pre-device-ban-20261211-211159`（二进制、dist、后台源码、MySQL dump），旧前端目录 `/www/wwwroot/fund.52310.cn/dist.old.device-ban-20261211-2114`。
- 设备唯一性限制：这是“浏览器安装实例”标识，不是硬件唯一编号；清除站点数据、换浏览器、无痕模式或重装 PWA 会生成新标识。网页无法读取 IMEI/序列号/系统机器码；要做到更强的设备唯一性，需要原生客户端使用 Android `ANDROID_ID`/MediaDrm、iOS Keychain/identifierForVendor、macOS IOPlatformUUID、Windows MachineGuid 等平台能力，且仍会受恢复出厂/重装影响。
- 未做/风险：本轮未重新打包桌面安装包（网页/后台改动）；旧 PWA 需要关闭重开一次以加载新资源；历史旧邀请码无法恢复；未做 100+ 设备的高并发压测。

## 2026-12-11 空看板不再生成恢复点

- 问题：恢复点列表出现「0 支基金」记录。恢复点只在恢复备份/恢复点前自动保存当前看板，新注册账号的空看板也被保存成了无意义记录。
- 改动：`crates/core/src/backup.rs` 新增 `board_has_data`，仅当当前看板含持仓、基金观察或 T 交易计划/记录时才调用 `save_restore_point`；`restore_board` 返回 `Option<PathBuf>`，空看板恢复时返回 `None`。桌面 `src-tauri/src/lib.rs` 与网页服务 `crates/webserve/src/main.rs` 的恢复点列表同时过滤历史空记录，已有空文件不删除但不再展示。
- 验证：`cargo test -p funddesk-core --lib backup::` 6 项通过（含新增空/非空看板两条用例），`cargo check -p funddesk-webserve`、`cargo check -p funddesk` 通过。
- 未做：未重新打包桌面安装包；网页端已随 2026-12-11 21:20 的 `funddesk-webserve` 部署生效。

## 2026-12-11 持仓空数据修复 + 数字/涨跌样式（已部署 20:24 CST）

- 问题：账号 `18510683363` 刷新后看板变空。根因是 `hydrate_board` 优先读 Redis，Redis 里缓存的空看板（30B）盖住了 MySQL 里的完整看板（331KB）；已删 Redis 空缓存并把 MySQL 完整看板回写用户目录，账号恢复 15 只持仓。
- 服务端加固（`crates/webserve/src/main.rs`，本轮仅部署这两处改动）：`hydrate_board` 改为优先读 MySQL，Redis 仅作缓存；`/api/sync/upload` 在无非空 draft 时只返回同步状态、不再落盘空看板。
- 前端：`formatMoney` 改为 `toFixed`，全局数字不再加千分逗号；`Futures` 持仓量、`MarketCenter` 涨跌家数、`redIndexPoster` 同步去逗号。移动端 hero 当日收益/持有收益、基金卡日收益、持有收益率改为正红负绿（`mobile.css` 移除白色/灰色覆盖并补 up/down 颜色）。
- 部署：服务器 `/www/wwwroot/fund-src/crates/webserve/src/main.rs` 只同步上述两处服务端改动，`CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve` 后替换 `bin/funddesk-webserve` 并 `systemctl restart funddesk-web`；前端 `pnpm build:mobile` 后覆盖 `/www/wwwroot/fund.52310.cn/dist`，线上入口 `index-XvPb5Zhd.js`，`/healthz` 返回 ok。
- 回滚备份：二进制 `/www/backup/funddesk/funddesk-webserve.before-emptyboard-guard-20261211`；前端 `/www/backup/funddesk/dist-before-format-guard-20261211.tgz` 及同名目录；空看板备份 `/www/backup/funddesk/board-7ffd-empty-20261211.json`。
- 验证：`pnpm exec tsc --noEmit`、`cargo check -p funddesk-webserve`、`pnpm build:mobile` 通过；Redis 中该账号看板已含 15 只持仓；用户需关闭并重开 PWA 后实机确认。

## 2026-12-11 移除「发现本机未同步修改」弹窗（已部署 20:54 CST）

- 用户反馈：未修改持仓也弹「发现本机未同步修改」，且编辑后出现「恢复/丢弃」语义不对。
- 根因：草稿横幅在每次看板变化后按 `draft.savedAt > syncedAt` 重新评估，会话内任何触发脏标记的动作（包括未改值的保存）都会立刻弹横幅；而工作区本身已包含最新修改，横幅的「恢复/丢弃」在会话内没有意义。
- 改动：移除 `MobileApp` 的草稿横幅 UI、提示 effect 和恢复/丢弃逻辑（草稿仍写入 localStorage，供「同步到服务端」使用）；`HoldingEditorScreen.save` 在份额/成本与当前值一致时直接返回，不再触发服务端写入；同步删除 `mobile.css` 的 `.m-draft-banner` 样式；同步更新 `docs/guide/网页版账号与同步.md` 和 `docs/guide/使用指南.md` 的草稿说明。
- 部署：`pnpm build:mobile` 后覆盖 `/www/wwwroot/fund.52310.cn/dist`，线上入口 `index-Dm32-Tak.js`，`/healthz` 正常。回滚备份 `/www/backup/funddesk/dist-before-draft-banner-remove-20261211-205402.tgz` 及同名目录。

## 2026-12-11 高/中优先级评审修复（网页版/服务端/后台）

- 范围：改网页版移动端、服务端和管理后台；桌面版、Android 本地数据模式不变，本轮不重建桌面安装包。
- 注销：`Me.tsx` 注销成功后按账号 scope 调用 `clearMobileCache`，同时清理草稿；隐私政策、注销提示和 `docs/guide/网页版账号与同步.md` 同步说明“清除本机缓存与草稿”。
- 停用账号：`AuthGate` 对 `/api/auth/me` 的 401/403 清会话和缓存用户，只有网络错误或 5xx 才进入离线缓存；`/api/invoke`、`/api/sync/*` 返回“账号已停用”时派发 `funddesk:unauthorized`，已打开页面立即回到登录页并显示服务端原因。
- 只读脏标记：`fund_detail`、`fund_temperature` 不再进入前端 `MUTATING_COMMANDS` 或服务端用户编辑脏集合；服务端保留 `may_update_board`，legacy 模式仍可持久化详情生成的观察数据。
- 同步一致性：新增账号级 `sync_lock` 串行化 upload/restore/download；`Store::save_sync` 在事务内 `SELECT board_version ... FOR UPDATE` 校验 `baseVersion`，由数据库当前版本计算新版本并返回 `SaveSyncOutcome`。非 force 的过期 baseVersion 返回 409，避免两个设备同时写同一快照版本。
- 同步请求体：`/api/sync/*` 统一挂 `DefaultBodyLimit` 16 MB；解密后的 draft 仍限制 8 MB，避免无上限请求体。
- IP 限流：`client_ip` 改为只取 `X-Forwarded-For` 最右侧有效 IP，非法值回退 `X-Real-IP`，不再取首段；新增最右值、非法值、伪造左值三条单元测试。部署侧仍需保证 Nginx 使用 `$remote_addr` 或 `$proxy_add_x_forwarded_for`，不能原样透传客户端 `X-Forwarded-For`。
- 中优先级一并修复：改密成功后的状态刷新失败不再显示成保存失败；改密和同步使用独立 busy 文案；同步冲突提示补充本机版本/时间与覆盖后果；登录失败锁定 SQL 调整赋值顺序，改为第 5 次失败才锁 15 分钟；`auth_user` 每次从数据库刷新同步版本/时间；内部 `set-status` 只接受 0/1。
- 内部管理签名：PHP 后台每次内部调用带 `X-Internal-Actor/Timestamp/Nonce/Signature`，签名绑定管理员会话 ID、Unix 时间戳和一次性随机数；webserve 校验 5 分钟时间窗、HMAC-SHA256 和 nonce 防重放，审计使用签名中的 actor，不再读取请求体 actor。后台和 webserve 必须一起部署，否则旧后台会被拒绝。
- 其他低优先级已修：`auth_logout`/`auth_logout-all` 补 `require_request`；`login_fail` 加入全表过期清理；同步状态增加 `syncedAtUnix`，前端按 Unix 时间比较草稿新旧；验证码改为 5 位并绑定用途与来源 IP；网页版显示独立构建日期；后台手机号搜索改为前缀匹配。
- 后台（`/Volumes/Ju SSD/project/fund_backend`）：账号列表和用户列表改为优先读取 `user_metrics` 汇总，只在缺少缓存时按当前页缺失 ID 回退解析，不再每页全量解析 20 份 `board_json`；绑定旧数据前查询旧看板摘要，目标账号已有同步版本时返回 `confirm_required`，前端展示基金数、分组数、体积、更新时间与目标版本后再二次确认；仍保留 CSRF 和内部 API 写操作。
- 未修的产品项：手机号未做短信归属验证，需要短信通道和产品决策，当前邀请制阶段暂不做。
- 验证：`npx tsc --noEmit`、`pnpm build`、`pnpm build:mobile` 通过；`cargo test -p funddesk-webserve` 12 项通过；PHP 改动用 `php-parser` 语法解析通过，账号页脚本用 `node --check` 通过。`cargo fmt --all -- --check` 仍被本轮之前已存在的 `crates/service/src/lib.rs`、`crates/webserve/src/main.rs`、`redis.rs`、`auth.rs` 格式差异阻挡，未批量格式化以避免扩大无关 diff。
- 待验证：未部署到服务器、未重启 `funddesk-webserve`，后台未部署；双设备并发同步、登录失败第 5 次锁定边界、停用账号已打开页面的真实浏览器流程、Nginx XFF 配置、后台列表汇总缓存、绑定确认流程和内部签名联调仍需线上实测。

### 上线记录（2026-12-11 19:33–19:37 CST）

- 服务器：`root@139.224.107.146`，域名 `fund.52310.cn` 与后台 `4qekbpvgf2dwh0xcrji7.52310.cn`。
- 回滚备份：`/www/backup/funddesk/pre-final-20261211-193110`，含旧 webserve、dist、源码、后台、data 和 MySQL dump。旧前端目录另保留为 `/www/wwwroot/fund.52310.cn/dist.old.final-20261211-193340`。
- 源码：服务器 `/www/wwwroot/fund-src` 使用无 `src-tauri` 的 workspace `Cargo.toml`；`CARGO_BUILD_JOBS=1 cargo build --release -p funddesk-webserve` 成功。
- webserve：新二进制 SHA-256 `0cf2ecef69ca51efd77a2ce0943fc03f35c7272c1ff3febf682b69fbe6dba4a7`，已替换 `/www/wwwroot/fund.52310.cn/bin/funddesk-webserve`，`funddesk-web.service` active，`/healthz` 返回 `{"ok":true,...}`。
- 前端：`dist/index.html` 本地与服务器 SHA-256 均为 `df466c33091c6e814c3d2b3da7ea32126a56655e565b77ffea9e693077bc6b19`，入口 `assets/index-CXszxxf-.js`，`sw.js` 为 `funddesk-shell-v4`。
- 后台：`fund_backend` 已通过 `scripts/deploy.sh` 部署，Composer autoload 更新，`php think clear` 清缓存并 reload `php-fpm-83`。注意清理 runtime 会同时清空后台登录 session，管理员需重新登录。
- 线上验收：首页/`sw.js`/入口 JS 返回 200；`/api/auth/captcha?purpose=register` 返回 PNG data URL；未登录 `/api/invoke` 返回 401；真实管理员登录成功，`/admin/accounts`、`/admin/invites`、`/admin/users` 均 200；内部签名正确请求 200，重放和错误签名均 403。
- 真实写操作验收：通过后台生成临时邀请码 id=19 并作废，数据库 `status=0`，审计记录 actor=1、target=`invite#19`。验收中发现并修复既有缺陷：`Account::revokeInvite()` 原先从 POST body 读 id，实际作废 `id=0`；已改为路由参数 `$id`，重新部署后复测通过。
- 移动端渲染：Chrome `Pixel 7` 视口打开 `https://fund.52310.cn/`，登录页正常渲染，手机号/密码/登录按钮完整，无白屏。
- 仍未覆盖：线上无 `app_users` 账号，无法验证账号登录、同步、绑定旧数据确认；双设备并发同步、停用账号已打开页面、登录失败第 5 次锁定边界仍需有测试账号后实测。

### 账号 18510683363 持仓导入（2026-12-11 19:44 CST）

- 新账号 `app_users.id=3`，初始 `board_version=0`、空看板（`web_users.id=28`）。旧匿名看板 `web_users.id=2` 有 15 只基金，但与本机 `~/Library/Application Support/FundDeskDesktop/board.json` 比对发现 `004857` 份额不同：本机 90263.3，旧看板 94438.3；因此没有直接绑定旧看板，改用本机当前看板导入。
- 导入方式：用本机 board 和 `futures-watchlist.json`/`futures-order.json` 构造 `funddesk-sync-v1` 信封，创建 10 分钟一次性 `app_sessions`，调用 `/api/sync/upload`（baseVersion=0），成功后立即删除临时会话。
- 结果：账号 `board_version=1`，同步时间 `2026-12-11 19:44:44`，`web_users.board_bytes=331270`，`app_snapshots` 1 条（version 1），两个期货文件已落库；账号看板与本机 15 只基金的代码、名称、份额、成本、分组逐项一致。

## 2026-12-11 网页版手机号账号与手动同步（已实现，待部署）

- 范围：只改网页版 `fund.52310.cn`；Android、macOS、Windows 仍为本地数据，无账号。
- 账号：手机号（仅中国大陆 11 位）+ 自设密码（6–64 位）+ 邀请码 + 5 位图形验证码注册；不接短信。邀请码由后台生成，一码一账号、默认 7 天有效；密码使用 Argon2id（19 MiB、t=2、p=1），未知手机号也执行假校验。
- 会话：`fd_session` Cookie，32 字节随机 token，数据库只存 SHA-256；HttpOnly、SameSite=Lax、生产 Secure，30 天滑动过期，单账号最多 5 个会话。登录失败 5 次锁 15 分钟，3 次后要求验证码；管理员重置生成 24 小时一次性临时密码，登录后强制改密。
- 新表：`app_users`、`app_sessions`、`app_invites`、`app_snapshots`、`app_audit`。`app_users.board_key = web_users.token_hash`，沿用 `web_users`/`web_user_files` 存看板；未改旧表结构。`Store::ensure_schema()` 启动时幂等建表。
- 接口：`/api/auth/captcha|register|login|logout|logout-all|me|password`、`/api/account/delete`、`/api/sync/status|draft|restore|upload|download`；`/api/session` 在 enforce 模式返回 410；`/api/invoke` 只接受会话 Cookie，未登录 401 在查库/上游前返回。
- 手动同步：每个账号一份服务端工作副本；编辑/刷新不写 MySQL，只有 `POST /api/sync/upload` 写 `web_users`、`web_user_files` 和 `app_snapshots`。信封 `{format:"funddesk-sync-v1", board, files}`，清空行情 `snapshots` 和观察 `series`，包含 `futures-watchlist.json`/`futures-order.json`；gzip 存快照，未压缩上限 8 MB，保留最近 5 版。
- 网页草稿：编辑后客户端最多每 2 秒调用一次 `/api/sync/draft`，把 `{userId,savedAt,version,text}` 存 localStorage；下次登录发现草稿较新时提示恢复/丢弃。恢复会先建服务端恢复点；关闭页面/重启丢内存工作副本时仍可从本机草稿恢复。
- 前端：新增 `MobileRoot`/`AuthGate`/`AuthScreen`/`ChangePasswordScreen`；“我的”增加账号卡、同步状态、同步/恢复、修改密码、退出、注销。缓存改为 `funddesk.mobile.cache.v2:<userId>`；Service Worker 只缓存应用壳，不再缓存 API，避免换账号串数据。
- 管理后台（`/Volumes/Ju SSD/project/fund_backend`）：新增账号管理、邀请码页面；支持生成/作废一次性邀请码、查看账号状态/版本/最后同步、重置密码、撤销会话、停用/启用、绑定旧 token、删除账号。写操作走 webserve 本机 `127.0.0.1:8789` 内部 API，Nginx 不暴露。
- 迁移：线上现有 15 只基金看板通过“绑定旧数据”挂到新账号；旧 `?token=` 链接不再能直接登录。旧匿名行保留供导出，空行可清理。
- 验证：`cargo test -p funddesk-webserve` 7 项通过；`cargo check -p funddesk-webserve` 通过且无警告；`npx tsc --noEmit`、`pnpm build:mobile`、`pnpm build` 通过。用临时 MariaDB 13.1 实跑：建邀请码、注册、登录、`me`、`invoke`、加基金、`sync/draft`、`sync/upload`（版本 0→1）、编辑后确认 MySQL 未变、`dirty=true`、`sync/download`、管理员重置临时密码、强制改密、旧会话 401、删除账号均通过。PHP 文件用 `php-parser` 语法解析通过；本机没有 PHP，未做后台真实页面/CSRF 联调。
- 部署未做。上线前必须：备份 MySQL/数据/二进制/dist；在服务器设置 `FUNDDSK_MYSQL_URL`、`FUNDDSK_AUTH_SECRET`（≥16 字节）、`FUNDDSK_INTERNAL_TOKEN`、`FUNDDSK_PUBLIC_ORIGIN`、`FUNDDSK_COOKIE_SECURE=true`、`FUNDDSK_INTERNAL_PORT=8789`；默认 `FUNDDSK_REGISTRATION_MODE=invite`，需要暂停注册时设 `closed`；确认 `funddesk_admin` 对 `app_users/app_sessions/app_invites/app_snapshots` 有 SELECT（后台列表），发版时执行 `Store::ensure_schema()`；创建你的账号并用后台绑定旧 15 只基金看板；Nginx 为 `/api/auth/` 加每 IP 10 次/分钟、`/api/invoke` 保持 15 r/s，`/api/sync/` 加低频限制；重启 webserve 并验证注册/登录/同步。
- 风险/未覆盖：手机号未做短信归属验证，批量注册风险依赖邀请码+验证码+限流；仍是单实例；管理后台新页面未在服务器实机联调；未做真实手机弱网/PWA 冷启动；未做 100+ 账号压测；线上 `web_users` 与 MariaDB 测试表的 collation 可能不同，Store 已对看板 key 使用 BINARY 比较并设置连接 collation，部署后仍需验证一次。

## 2026-12-11 线上管理后台（fund_backend）

- 新增独立仓库 `https://gitee.com/jzq301/fund-backend.git`，本地目录 `/Volumes/Ju SSD/project/fund_backend`，首版提交 `c726067` 已推送 `master`。
- 后台基于 ThinkPHP 8.1 + PHP 8.3，线上地址 `https://4qekbpvgf2dwh0xcrji7.52310.cn/admin`；服务器目录 `/www/wwwroot/fundadmin`，Web 根为 `public/`，Nginx vhost 同名，Let's Encrypt 证书已签发并自动续期。
- 数据库：`funddesk_admin` 存管理员、操作日志与 `user_metrics` 汇总缓存；业务数据读取 `funddesk.web_users`、`web_user_files`。后台账号 `funddesk_admin` 对业务库为 SELECT，另对两张业务表授予 DELETE 以支持后台删除用户。
- 功能：概览（用户、活跃、持仓、成本/市值/收益、14 天新增、热门持仓）、用户列表/详情/导出 JSON/二次确认删除、数据文件、系统设置、管理员与操作日志。概览使用 `user_metrics` 增量缓存，避免用户增长后全量解析 `board_json`；`/etc/cron.d/fundadmin-metrics` 每 10 分钟执行 `bin/refresh-metrics.php`。
- 登录已增加 4 位图形验证码（5 分钟有效、一次性使用）；密码或验证码输错后按客户端 IP 冷却 10 秒，前端显示倒计时并禁用提交。提交 `4d919f9` 已推送。
- 登录凭据保存在服务器 `/root/fundadmin-credentials.txt`（600），不要写入仓库。已验证 HTTPS 登录、各页面、导出、删除临时用户、创建管理员与修改密码；未对真实用户执行删除。

## 2026-12-11 从 GitHub/Gitee 历史移除 AI_HANDOFF

- 已用 `git filter-branch --index-filter 'git rm --cached --ignore-unmatch AI_HANDOFF.md' --prune-empty --tag-name-filter cat -- --all` 重写全部分支和标签；`main` 与 Gitee `master` 新 HEAD 均为 `fb9872de4f2d60a28c9eac6d5fe935452c165055`，30 个标签已强制更新。
- 已强制推送 GitHub `main` 与 Gitee `master`，并强制推送 30 个标签。两个远端重新 `--mirror` 克隆验证：`git log --all -- AI_HANDOFF.md` 为 0、`git rev-list --objects --all | grep AI_HANDOFF.md` 为 0，旧 HEAD `28752bd` 与临时 WIP commit 均不存在。
- 重写前备份在服务器 `/root/funddesk-private/rewrite-backup-20261211/`：`history-before-rewrite.bundle`、`dotgit-before-rewrite.tgz`、HEAD/分支/标签/远端清单；本机另有 `/tmp/funddesk-rewrite-backup/worktree-before-rewrite.tgz`。
- 本地工作区 59 个改动已用 `git reset --soft` 保留为暂存状态，尚未提交；`.gitignore` 仍忽略 `AI_HANDOFF.md` 与 `*.pem`/`*.key`。旧克隆需要 `git fetch --all --prune` 后 `git reset --hard origin/main`，或重新克隆。
- 注意：GitHub/Gitee 可能短期保留不可达对象缓存；fresh clone 已确认历史不可见。本地 `.git` 中 Codex 自己的 `refs/codex/turn-diffs/*` 检查点仍含旧快照，但它们不会随普通 `git push` 推送，也不在远端历史中。

## 2026-12-11 私有交接与 ENV 加密备份

- `AI_HANDOFF.md` 已从 git 索引移除并加入 `.gitignore`；权威副本在服务器 `/root/funddesk-private/AI_HANDOFF.md`（目录 700、文件 600）。当前仓库工作区仍保留一份未跟踪副本，便于本地继续维护。
- ENV 备份：`/usr/local/bin/funddesk-env-backup.sh` 每天收集 `/www/wwwroot` 下的 `.env`/`*.env`（排除 `node_modules`、`vendor`、`.git`、`dist`、`target`）以及 `secrets.env`、`token.txt`、`mail.env`、`alert.env`、`db.cnf`，共 8 个文件。
- 加密方式：服务器只保存 RSA-3072 公钥 `/etc/funddesk/env-backup-public.pem`；私钥只在本机 `/Users/ju/.funddesk-backup/private.pem`（600），不在服务器和仓库。ENV 先用随机 AES-256 密钥加密，AES 密钥再用 RSA-OAEP-SHA256 加密，生成 `funddesk-env-YYYY-MM-DD.bundle` 并作为每日邮件附件；本地保留 30 天，邮件随 30 封备份保留策略。
- 解密：本机运行 `sh /Users/ju/.funddesk-backup/decrypt-env.sh funddesk-env-YYYY-MM-DD.bundle [输出.tar.gz]`，默认私钥 `~/.funddesk-backup/private.pem`；恢复时 `sudo tar xzf 输出.tar.gz -C /`。已实测加密→邮件附件→本机解密→读取 `mail.env`、`alert.env`、`secrets.env` 三个关键配置成功。
- 历史限制：`AI_HANDOFF.md` 仍存在于过去 74 个公开提交中；当前只保证以后不再提交。要彻底从公开历史移除，需要重写 git 历史并强制推送 GitHub/Gitee，属于破坏性操作，待确认后执行。

## 2026-12-11 数据恢复自测与飞书卡片样式

- 恢复自测：把 `funddesk-db-2026-12-11.sql.gz` 导入隔离库 `funddesk_restore_test`，再启动第二个 `funddesk-webserve`（端口 18788、独立数据目录、禁用 Redis）。结果：库内 1 个用户 / 785101 字节 / 15 只基金；服务 `bootstrap` 返回 15 行；删除临时 `board.json` 后重启仍返回 15 行；文件备份 `funddesk-2026-12-11.tgz` 中的 `data/board.json` 也解析出 15 只基金。测试库、临时用户、临时目录和 18788 进程已全部清理，生产库仍为 1 个用户 / 785101 字节。
- 飞书告警改为 interactive 卡片（不再用纯文本）：红色=紧急（CPU/内存/OOM/服务/MySQL），橙色=警告（磁盘/5xx/Redis/备份超时），绿色=恢复，蓝色=测试/常规通知；卡片含主机、指标、时间、阈值说明和「打开基金看板」按钮。
- 新增 `--test-style`：一次发送红/橙/绿/蓝 4 张样式卡片；已执行并收到 4 次 `StatusCode:0`。正常告警仍每 60 秒采样，恢复时发送绿色卡片。
- 告警状态新增 `alerted_<key>` 标记，恢复卡片只在确实发过告警后发送，避免日常刷屏。

## 2026-12-11 每日备份邮件（已配置并测试）

- binlog 已按确认关闭，`/etc/my.cnf` 使用 `skip-log-bin`；MySQL 重启后 `log_bin=OFF`。
- 备份链路：03:20 现有 cron 执行 `backup.sh`；03:30 `funddesk-backup-mail.timer` 执行 `/usr/local/bin/funddesk-backup-mail.sh`，若当天 dump 不存在会先补跑 `backup.sh`，然后把 `funddesk-db-YYYY-MM-DD.sql.gz` 与 `funddesk-YYYY-MM-DD.tgz` 作为附件发到 `[备份邮箱]`（实际地址见服务器 `/etc/funddesk/mail.env`）。
- 发信：`/usr/local/bin/funddesk-backup-mail.py`，SMTP 配置在 `/etc/funddesk/mail.env`（600），使用 `smtp.163.com:465` SSL；服务器 25 端口被阿里云封禁，465 实测可达。
- 文件夹直投：当 `MAIL_TO` 与 `SMTP_USER` 相同时，优先通过 `imap.163.com:993` 把整封邮件 `APPEND` 到 `MAIL_FOLDER`（默认 `fund`），失败再回退 SMTP；已补 163 要求的 IMAP `ID` 命令，文件夹不存在时自动创建。实测 `fund` 中已有完整备份（523,638 字节）和测试邮件（794 字节），说明 SMTP 投递和 IMAP 直投两条路径都进入了 `fund`。
- 直投自测：临时把 `MAIL_FOLDER` 改为 `fund_selftest`，脚本自动创建文件夹并追加 794 字节测试邮件；IMAP 校验到 1 封邮件后删除该邮件并删除临时文件夹，`MAIL_FOLDER` 已恢复为 `fund`，`fund` 仍保留 2 封 FundDesk 邮件。
- 保留策略：本地 `backup.sh` 改为 `-mtime +30`，只保留最近 30 天；邮件端 `MAIL_KEEP=30`，每次 IMAP 追加后统计主题含 `[FundDesk] ... 每日备份` 的邮件，超过 30 封才删除最旧的，少于或等于 30 封不动。实测本地 31 天文件被删、29 天文件保留；邮件临时文件夹 4 封备份按 keep=3 删除 1 封、keep=10 不删除，临时文件夹已清理。SMTP 回退路径也会尝试执行清理。
- 失败保护：当天数据库 dump 缺失时，邮件主题改为 `[FundDesk] 备份失败`，不匹配 `每日备份`，因此不会计入 30 封有效备份，也不会挤掉旧的有效备份。
- 已验证 `--dry-run`：生成 504 KB 邮件，包含数据库 dump 和文件备份两个附件；主题「[FundDesk] 每日备份 2026-12-11」。
- 已配置 163 SMTP 客户端授权码（`mail.env` 权限 600），`--test` 测试邮件和带完整附件的正式备份邮件均发送成功，脚本退出码 0；定时器下次运行时间为次日 03:30 左右（含最多 5 分钟随机延迟）。
- 告警脚本新增「最近数据库备份超过 36 小时」检查，每 12 小时冷却，防止备份/邮件任务静默失败。

## 2026-12-11 容量优化收尾：写入合并、MySQL 调优与告警扩展

- 写入合并：`WebUser` 增加 `last_cache_hash` / `last_db_hash` / `last_db_persist`；`refresh_all` 只在距上次落库 60 秒时合并写 Redis + MySQL，用户操作（增删基金/持仓/设置/导入/恢复/期货）仍立即写；内容哈希相同则跳过。重启 `hydrate` 后把当前看板视为已落库，避免所有活跃用户同时重写整份看板。
- Web 端不再每次刷新写 785 KB `board.json`：`AppState.save_on_refresh=false`；桌面端保持原行为。
- Redis：RESP 客户端改为复用长连接（AUTH/SELECT 只做一次，失败自动重连），看板键 TTL 1 小时；128 MB `allkeys-lru` 不变。
- 会话上限：仍允许 500 个注册用户，已加载用户上限从 300 降为 180（实测 200 个 767 KB 看板用户冷启动 web RSS 847 MB、MySQL 峰值 487 MB）；满 500 时优先回收 `board_bytes <= 128` 的空会话，避免匿名会话占满名额。
- MySQL 调优：关闭 binlog（原 binlog 已积累 924 MB，100 个 767 KB 看板每分钟约产生 78 MB）、`performance_schema=OFF`、`max_connections=150`、`max_allowed_packet=32M`、`query_cache=0`；保留 `innodb_flush_log_at_trx_commit=1`。重启后 MySQL RSS 66 MB（调优前空闲 325 MB，压测峰值 760 MB 曾触发 OOM）。systemd `OOMScoreAdjust`：mysqld -500、funddesk-web 300，内存真紧张时优先重启 Web，不杀数据库。
- Nginx：`/api/invoke` 按 IP 限流 15→50 r/s（burst 120），新增按 token 5 r/s（burst 15）和单 IP 并发 20；`client_max_body_size` 80m→16m。
- 告警：在 CPU 连续 3 次 >60% 之外，新增内存 >88%、磁盘 >85%、服务或 `/healthz` 连续 3 分钟异常、MySQL ping、Redis ping、5xx >10/min、OOM 杀进程；30 分钟冷却。测试消息已发送成功（飞书 `StatusCode:0`）。
- 压测（阿里云 2C/1.9 GB，直连 8788，200 个 767 KB 看板，模拟移动端 `refresh_board + bootstrap + indices`）：
  - 100 用户同步一轮：1.2–1.5 秒完成，web CPU 12.3%，RSS 392 MB，0 错误（优化前 3.8 秒、26%、534 MB）。
  - 200 用户同步一轮：3.6–4.3 秒，web CPU 26%，RSS 847 MB，MySQL 冷写峰值 487 MB，0 错误；清理测试数据后 MySQL 空闲 66 MB。
- 结论：767 KB 大看板下 100–150 人在线舒适，180 为已加载上限，200 为短时峰值；500 个注册用户可保留。要稳定 500+ 同时在线，需要 4C4G 以上并拆分 `bootstrap` 大字段、接入 CDN/OSS。
- 验证：旧 token 15 行；删除本地 `board.json` 重启后仍恢复；新会话 0 行→添加基金 1 行；Redis 键存在；40 个并发请求实测 19×200 + 21×429；`fund.52310.cn`、`/healthz` 均 200。
- 未覆盖：未做真实手机弱网；未接 CDN/OSS；未做多实例 Redis 共享会话；MySQL 慢查询未长期观察；压测使用 767 KB 看板，属于最坏情况，新用户实际更小。

## 2026-12-11 MySQL 持久化、Redis 热缓存与飞书告警

- MySQL：新建 `funddesk` 库和独立账号 `funddesk@127.0.0.1/localhost`，不再使用 root。`web_users` 保存 `token_hash CHAR(64) UNIQUE`、`board_json LONGTEXT`、`board_bytes`、`created_at/updated_at/last_seen_at`，索引 `uk_token_hash` 与 `idx_last_seen`；`web_user_files` 保存 `custom-futures.json`、`futures-order.json`，主键 `(token_hash, name)`。源文件仍是 `data/users/<hash32>/`，MySQL 是权威副本，启动/换机时自动回填。
- 写入链路：`add_fund`、`remove_fund`、`set_holding`、设置/列/分组/排序、导入、恢复、详情/温度观测、期货增删排序以及 `refresh_board` 后台刷新后写入 MySQL；`Ctx.user` 首次加载先查 Redis，再查 MySQL，落盘 `board.json` 后交给 `AppState`。实测数据库已有旧账户 785KB 看板；新用户添加基金后 108B 最小看板；删除本地 `board.json` 并重启后仍恢复 1 行持仓。
- 会话：token 只保存 SHA-256，数据库和 Redis 都不存明文 token；启动时从 MySQL 扫描 hash 重建 token→目录映射，重启后原 token 仍可访问原数据。旧 token 继续映射 `data` 根目录，不写入 `data/users`。
- Redis：服务端直接使用已有 Redis（127.0.0.1:6379，无密码），看板缓存键 `funddesk:board:<sha256>`，TTL 1 小时，MySQL 回退；Redis 设置 `maxmemory 128mb` + `allkeys-lru`，避免 500 个 785KB 看板把内存打满。Redis 与 Sea 共用，LRU 只淘汰缓存键，Sea 的缓存可重建。
- 备份：`/etc/funddesk/db.cnf`（600）保存 `funddesk` 账号；`backup.sh` 每日同时打包文件并 `mysqldump --single-transaction --no-tablespaces` 到 `/www/backup/funddesk/funddesk-db-*.sql.gz`，保留 14 天；已手动生成 129KB 压缩备份。
- 告警：`/usr/local/bin/funddesk-alert.py` 每 60 秒采样 `/proc/stat`，连续 3 次 CPU 使用率 >60% 发送飞书文本告警，30 分钟冷却，降到 40% 以下发恢复通知；webhook 在 `/etc/funddesk/alert.env`（600），systemd `funddesk-alert.timer` 已启用。`--test` 测试消息已发送成功（飞书返回 `StatusCode:0`）。
- 运维注意：MySQL root 凭据仅保存在服务器宝塔配置中，不写入仓库；`fund.52310.cn`、`ganhai.52310.cn` 均 200，MySQL `mysqld is alive`。
- 未覆盖：restore-points/完整备份文件仍在文件系统，未进 MySQL；Redis 仅缓存看板，不缓存搜索结果；告警只覆盖 CPU，不含磁盘/内存/5xx；MySQL 慢查询与连接数未做长期监控。

## 2026-12-11 容量压测与当前上限

- 压测环境：阿里云上海 2 vCPU / 1.9 GB，Nginx + 单个 `funddesk-webserve`，100 个测试用户各复制 15 只基金、767 KB `board.json`，服务重启后按 token 懒加载。测试直连 `127.0.0.1:8788`，绕过 Nginx 限流与 gzip，因此结果偏保守。
- 100 个在线用户模拟（每 15 秒 refresh + bootstrap + indices，持续 49 秒）：18.3 req/s，CPU 平均 33%，p50 24 ms、p95 1.0 秒、p99 1.7 秒，0 错误，RSS 292 MB。
- 50 并发 bootstrap：321 req/s，CPU 183%（2 核几乎打满），p50 152 ms、p95 172 ms；单请求约 6 ms CPU。
- 100 个用户同时点刷新：3.6 秒完成，p50 2.0 秒、p95 3.4 秒，0 错误，CPU 约 160%。
- 内存：每个已加载的 15 基金用户约 2 MB（767 KB board 解析后），100 人约 290 MB；已加 10 分钟空闲卸载和最多 300 个已加载用户的上限，注册 token 上限仍为 500。空闲 RSS 约 10 MB。
- 结论（后续已收紧）：**100–150 人同时在线舒适；200–250 人可用；约 300 人是这台 2C2G 的上限**。后续把已加载用户上限降为 180，见上方「容量优化收尾」。500 个注册用户可保留；要稳定支持 500+ 同时在线，需要 4C4G 以上并优化 767 KB 的看板响应（bootstrap 只返回摘要、历史按需加载）。
- 第一次访问：首屏约 79 KB gzip，100 Mbps 出带宽理论约 150 个首屏/秒，实际受 TLS/CPU 影响约 50–100 个/秒；稳态 100 人约 0.2 MB/s，带宽不是当前瓶颈。
- 会话持久化：session token 写入 `data/users/<hash>/token.txt`（600），重启后自动扫描恢复；实测重启前后同一 token 仍返回原持仓。`AppState` 改为共享 4.6 MB 基金目录和共享行情缓存，避免每个用户各存一份目录。

## 2026-12-11 P0 用户隔离与 P1 预热、拆包、图片压缩

- P0 用户隔离：`crates/webserve/src/main.rs` 从单 `AppState` 改为 `Ctx.users: HashMap<token, Arc<WebUser>>`。每个 Web 用户有自己的 `board.json`、恢复点和设置；行情客户端与 `ResearchCache` 共享（缓存键均为基金/市场数据，不含用户成本）。新增 `POST /api/session` 自动发放 32 位 token，用户目录用 token 的 SHA-256 前 16 字节命名，避免 URI/截图泄露 token；旧 `token.txt` 继续映射原数据目录。未知 token 返回 401，用户上限 500，`/api/session` 在 Nginx 限 2 r/s（burst 5）。
- 前端会话：`src/api.ts` 无 token 时自动 `POST /api/session`，401 时清空并重建会话；读取 `?token=` 后立即从地址栏删除，仍写入 `localStorage`。`public/sw.js` 的离线缓存键加入 token，避免换会话后读到上一个用户的数据。
- 验证隔离：两个新会话初始均 0 只基金；A 添加 `000001` 后 A 为 1、B 仍为 0；旧 token 仍为 15 只；未知 token 401。新用户显示空看板且无致命错误。
- P1 后台预热：`background` 每 15 秒刷新最近 5 分钟活跃、最多 50 个用户的看板，全局并发 4，`manual=false` 避免闭市后强拉盘中估值。`refresh_board` 增加 5 秒共享 Sina 估值缓存、5 秒 ETF 报价缓存，多个用户收藏同一基金时共享上游结果；每个用户保留 10 秒刷新闸门，指数仍为全局 10 秒。`ResearchCache` 的临时文件名加入 UUID，防止多个用户同时写同一基金缓存时互相覆盖。
- P1 移动端拆包：`MobileApp.tsx` 对基金详情、行情、期货、红利/温度、工具页使用 `React.lazy`，ECharts 进入独立 `chart-*.js`。实测首屏 JS 从约 436 KB gzip 降到 68.9 KB（index 46.7 + MobileApp 22.3），CSS 约 10 KB；图表块 348 KB gzip 仅在打开详情/行情时加载。已验证基金详情页正常加载 `FundDetail-*` 与 `chart-*`。
- P1 图片压缩：社区微信二维码 467 KB PNG、QQ 二维码 322 KB JPG 转为 WebP（740×740，质量 90/92），分别 90.6 KB、91.3 KB，合计从 789 KB 降到 182 KB（-77%），扫码图案目视清晰。`src/App.tsx` 与 `src/mobile/screens/DataPages.tsx` 同步引用。
- 文案：网页版“我的”改为「账号数据与偏好 / 数据保存在当前实例」，免责声明区分本地版与网页版，避免继续声称“只保存在本机”。
- 部署：服务器使用 `CARGO_BUILD_JOBS=1 cargo build --release`（2 GB 内存下并行编译曾 OOM），二进制备份在 `/www/backup/funddesk/funddesk-webserve.before-*`；前端备份 `dist-before-p0p1.tgz`、`dist-before-p0p1b.tgz`、`dist-before-final.tgz`，线上首页为 `index-DYAeWYd0.js`。Nginx 新增 `/api/session` 限流。
- 未完成：CDN/OSS 未接入，需要云账号、bucket 与 DNS；当前用 Nginx 长缓存 + gzip 代替。token 仍存 `localStorage`，没有找回/注销；500 用户上限与单实例仍是 POC 级。

## 2026-12-11 服务端共享缓存、静态直出与限流

- 背景：`fund.52310.cn` 只有 2 vCPU / 1.9 GB，手机端每 15 秒刷新；原 Web 桥的 `refresh_board` 以手动刷新分支进入，`try_begin_refresh(state, false)` 不会按间隔拦截，多个用户会各自打满上游；期货页每 15 秒轮询也没有缓存；所有静态资源都经 Rust 反代。
- 客户端直连调研：在浏览器（Origin `https://fund.52310.cn`）实测，只有腾讯 `https://qt.gtimg.cn/q=...` 返回 `Access-Control-Allow-Origin: *`；`fundgz.1234567.com.cn` 返回 3.9 KB 反爬 HTML，`push2.eastmoney.com` 空响应、`api.fund.eastmoney.com` 和 `hq.sinajs.cn` 被 CORS/Referer 拦截，`pingzhongdata` 可脚本加载但单只基金 769 KB。指数和 ETF/个股报价虽可直连，但属于所有用户共享的数据，客户端直连会把 1 次/10 秒的服务端缓存变成 N 次/15 秒的上游请求，反而更差；因此共享行情继续由服务端缓存，客户端只保留本地展示缓存。
- Web 刷新闸门：`crates/webserve/src/main.rs` 新增 `WEB_REFRESH_INTERVAL = 10s` 和 `last_board_refresh` / `last_indices_refresh`；`refresh_all` 与 `refresh_indices` 对全站生效，10 秒内重复请求直接返回缓存。实测 10 个并发 `refresh_board`：1 个 0.82 秒，其余 9 个 5–26 毫秒；串行第二次 5.9 毫秒（原来每次 0.54 秒）。
- 共享缓存：`crates/service/src/lib.rs` 新增 `futures_cache`（10 秒，增删/排序期货时失效）和 `futures_fetch` 单飞锁，实测第二次 0.4 毫秒（原来 119 毫秒）；`index_trend` 60 秒、`asian_indices` 60 秒、`market_center` 30 秒、基金搜索 10 分钟、期货搜索 10 分钟。`refresh_board` 内已有的净值历史 7 天、档案/披露/经理 7 天、估值 90 秒、个股报价 60 秒缓存保持不变。搜索关键词可能含中文，缓存文件名改用十六进制编码，避免 `sanitize` 把不同中文关键词折叠成同一个键。
- Nginx：`/www/server/panel/vhost/nginx/fund.52310.cn.conf` 改为静态直出 `dist`，`/assets/` 30 天 immutable、HTML 与 `sw.js` no-cache、`gzip_proxied any`、上游 keepalive 16、`open_file_cache`；新增 `0-funddesk-limit.conf`，`/api/invoke` 限流 15 r/s（burst 40，429），新增 `/healthz` 反代。实测静态资源由 Nginx 返回 `cache-control: public, max-age=2592000, immutable` 和 gzip；API `bootstrap` 从 12,397 B 压到 2,908 B（-76%）；90 次快速请求中 23 次被限流。
- 部署：源码同步到 `/www/wwwroot/fund-src`（服务器工作区 `Cargo.toml` 只保留 `crates/core`、`crates/service`、`crates/webserve`，服务器没有完整 `src-tauri`），`cargo build --release -p funddesk-webserve` 后覆盖 `/www/wwwroot/fund.52310.cn/bin/funddesk-webserve` 并重启 `funddesk-web`；二进制备份在 `/www/backup/funddesk/funddesk-webserve.before-*`，vhost 备份在 `/www/backup/funddesk/fund.52310.cn.conf.before-static-cache-*`。`/healthz` 返回 `{"ok":true,"service":"funddesk-web","version":"0.1.0"}`。
- 验证：`cargo check -p funddesk-service -p funddesk-webserve` 通过；线上页面、手机端 PWA、`bootstrap`、`refresh_board`、`futures_quotes`、`market_center`、`search_funds` 均正常；`funddesk-web` RSS 约 19 MB。
- 未覆盖/风险：仍是单实例、单 `board.json`、共享 token，所有访问者会互相修改持仓，公网多用户前必须做用户隔离；限流按 IP，NAT 下会共享额度；`market_center` 只缓存 30 秒且包含错误结果；未加后台定时刷新、未拆移动端 389 KB gzip 主包、未上 CDN/图片压缩；Redis 仍未使用，只有未来多进程/多实例时才需要。

## 2026-12-11 移动端固定 15 秒刷新与本地缓存

- 需求：桌面软件的刷新间隔维持原样；移动端默认 15 秒、不可设置并隐藏设置项；移动端增加缓存，承受用户手动反复刷新。
- 移动端刷新：新增 `src/mobile/config.ts`，固定 `MOBILE_REFRESH_SECONDS = 15`；`MobileApp.tsx` 的自动刷新计时器不再读取 `board.settings.refreshInterval`，也不再随看板数据更新重置，实测相邻两次 `refresh_board` 间隔 14.997 / 14.999 秒。
- 手动刷新保护：10 秒内再次点击刷新不发请求，只显示「数据刚刚更新过，请稍后再试」；自动刷新和回到前台补拉使用 silent 模式，不弹提示。实测自动刷新后点击刷新，请求数不变且出现提示。
- 本地缓存：新增 `src/mobile/cache.ts`，用 `localStorage` 保存 `{ savedAt, syncedAt, board, indices }`；启动时先用缓存渲染再请求网络，看板/指数变化时写入，指数为空时保留上次值，`syncedAt` 只记录成功刷新时间。刷新页面后 2.3 秒时已显示缓存中的 15 只基金和 7 个指数，当时尚无接口资源记录。
- 设置项：`DataPages.tsx` 的「外观与刷新」改为「外观」，移除 5/10/30/60 秒选项，保留主题和固定说明；`Me.tsx`、`Dashboard.tsx` 文案改为「行情 15 秒刷新」「15 秒前台刷新」；删除无用的 `.m-interval-grid` 样式。保存主题时仍回传服务器现有 `refreshInterval`，桌面端设置不被改写（当前服务器值仍为 5）。
- 验证：`npx tsc --noEmit`、`pnpm build`、`pnpm build:mobile` 通过；`pnpm build:mobile` 重新打包后部署到 `/www/wwwroot/fund.52310.cn/dist`，线上首页指向 `index-BXjjTjKJ.js`。Playwright 390×844 实测看板副标题、外观页隐藏间隔选项、15 秒自动刷新、手动刷新拦截和缓存快照均符合预期。
- 备份：部署前 dist 已备份到 `/www/backup/funddesk/dist-before-mobile-cache.tgz` 和 `dist-before-mobile-cache2.tgz`。服务器数据与 `funddesk-web.service` 未改动。
- 未覆盖：未在真实手机/PWA 冷启动且完全断网时验证「先缓存后网络」的视觉时序；未验证 iOS Safari；多标签页同时打开时冷却各自独立（缓存中的 `syncedAt` 只能约束页面加载后的首次操作）。

## 2026-12-11 顶部栏上证指数行情

- 需求：在「全部自选 / 我的持仓 / MACD 观察 / 红利观察」四个分组页顶部、右侧空白处（刷新按钮左侧）显示上证指数点位、涨跌点数和涨跌幅，红涨绿跌。
- 修改 `src/App.tsx`：新增 `ShanghaiTicker`，从已有 `indexRefresh.quotes` 中取 `sh000001`，显示「上证指数 + 点位 + 涨跌点数 + 涨跌幅」，颜色按涨跌使用 `--up` / `--down`；无行情时显示「—」，`title` 提示行情时间或失败原因。仅在 `showBoard`（四个基金分组）时渲染，行情中心 / 期货 / 设置不显示。
- 修改 `src/styles.css`：新增 `.index-ticker` 系列样式（右对齐、竖向分隔线、等宽数字、16.5px 点位、12px 涨跌），沿用现有主题变量，浅色/深色自动适配。
- 数据来源与刷新：复用原有 `market://indices` 事件和 `api.indices(false)`，与「行情中心」指数条同一份数据，不改 Rust 和接口，不额外发请求。
- 验证：`pnpm build` 通过；`pnpm tauri build --bundles app` 生成并 ad-hoc 签名，覆盖安装 `/Applications/基金看板.app`（旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.ticker.20261211-002418`）。用隔离演示数据 `FUND_DESK_DATA_DIR=.demo-data-desktop-mobileqa` 启动检查浅色、深色两种主题，以及「全部自选」「红利观察」（含「批量生成温度卡」按钮）布局无拥挤；静态页面复核跌时为绿色、无数据时为中性灰。恢复普通数据目录重启，安装版显示真实持仓 15 只，顶部栏显示 `上证指数 3,652.71 +17.64 +0.49%`。证据见 `qa/2026-12-11-index-ticker/`。
- 未覆盖：只验证了上涨（红）与静态页面的下跌（绿）样式，未在真实下跌行情中观察；移动端看板按 2026-12-10 的决定仍不显示指数。

## 2026-12-10 手机看板精简、模板复制与小部件移除

- 需求：手机屏幕小，基金看板不再显示市场指数和观察池汇总，只保留汇总卡、筛选和基金列表；行情统一去「行情」页看。AI 导入模板不再下载 TXT，直接复制到剪贴板；不再支持桌面小部件。
- 看板：`src/mobile/screens/Dashboard.tsx` 移除 `IndexStrip`、`GroupSummary` 和指数刷新失败提示，删除相关 `m-index-*`、`m-group-*`、`m-bucket-*` 样式；「红利指数」分段页和基金详情保持不变。桌面 `src/App.tsx` 同步移除基金列表上方的 `IndexStrip`，全部自选 / 我的持仓 / MACD 观察 / 红利观察四个分组均不再显示市场指数（用户确认桌面版也保留此改动）；「行情中心」内的指数条保留。
- 模板：`src/api.ts` 通过 Vite `?raw` 内联 `src/holdings-import-template.txt`，新增 `copyHoldingsImportTemplate()` 与 `copyText()`（优先 `navigator.clipboard`，退回 `execCommand`）。移除 Rust `save_holdings_import_template`、网页桥同名分支及旧 `saveHoldingsImportTemplate`；桌面和手机文案统一为「复制 AI 导入模板」。
- 小部件：移除「我的」入口、`WidgetScreen`、路由、`refresh_android_widget` 命令、`widget_snapshot`、原生 Provider/布局/资源、Manifest receiver 与字符串；构建脚本改为 `scripts/sync-android-assets.sh`，只同步品牌图标，`tauri.android.conf.json` 已更新。
- 验证：`npx tsc --noEmit`、`pnpm build`、`pnpm build:mobile`、`cargo check -p funddesk-service -p funddesk-webserve -p funddesk` 通过；`pnpm tauri android build --debug --apk --target aarch64` 通过并安装到 `FundDesk_API35`。实机截图确认看板无指数/观察池卡，红利观察页只剩观察基金列表；「我的」无小部件入口；`dumpsys package` 中 widget 关键字为 0。点击「AI 导入模板」出现「已复制」提示和系统剪贴板浮层，粘贴到导入页文本框得到完整模板提示词。证据见 `qa/2026-12-10-mobile-cleanup/verification.md`。
- 手机 Web：用户截图实际是 `https://fund.52310.cn` 的 PWA，服务器此前仍托管 22:01 的旧包（`MobileApp-Cg-Xkb2B.js` 仍含 `m-index-strip`、`m-group-summary` 和「桌面小组件」）。已备份原 dist 到 `/www/backup/funddesk/dist-before-mobile-cleanup.tgz`，用 `pnpm build:mobile` 重新构建后以 tar over ssh 覆盖 `/www/wwwroot/fund.52310.cn/dist`；线上首页已指向 `index-C1jM_NAQ.js` / `MobileApp-B9Khg3GN.js`，新包中 `m-index-strip` 为 0。服务器数据未改动。
- 桌面验证：`pnpm tauri build --target universal-apple-darwin --bundles app`（带入 `TAURI_SIGNING_PRIVATE_KEY`）产出、ad-hoc 签名并生成 updater `.sig`，已覆盖安装到 `/Applications/基金看板.app` 并重启；深色主题下「全部自选」直接显示汇总卡和基金表格，无市场指数区，侧边四个分组共用同一列表布局。
- 未覆盖：未在 Android 真机验证；桌面仅目视检查「全部自选」，其余分组共用同一渲染分支；iOS 未验证。PWA 已安装到主屏幕的设备需要关闭后重新打开一次以加载新资源。

## 2026-12-10 移动端网页版 POC（fund.52310.cn）

- 目标：不依赖安卓/iOS 商店，用手机浏览器 + 添加到主屏幕验证「全部功能」；先给安卓真机测试。
- 架构：新增 `crates/service`（由 `src-tauri/src/service.rs`、`temperature.rs` 迁出，纯 Rust、无 Tauri 依赖；`src-tauri/src/lib.rs` 用 `pub use funddesk_service as service` / `pub use funddesk_service::temperature` 保持原调用路径）。新增 `crates/webserve`：axum 单文件桥，`POST /api/invoke` 复用全部 `service::*`，静态托管 `dist`，参数 `--data` / `--dist` / `--port` / `--token`，请求体上限 80 MB。
- 前端：`src/api.ts` 增加 `isNative` 与 HTTP 通道（Tauri 仍走原 `invoke`，浏览器走 `/api/invoke`；令牌从 `?token=` 读入并写入 localStorage）；备份/持仓/模板/图片导出改为浏览器下载，备份与持仓导入改为浏览器选择文件；`indices` 在 Web 返回最新指数视图；`MobileApp` 仅在 Tauri 环境注册事件监听。新增 `public/manifest.webmanifest`、`public/sw.js`、192/512/180 图标，`index.html` 增加 manifest、theme-color 和 iOS 主屏幕元信息。
- 部署：`https://fund.52310.cn/?token=…`。服务器阿里云上海 x86_64（`[服务器 IP]`），Rust 1.100.1 装在 `/root/.cargo`，源码 `/www/wwwroot/fund-src`；二进制 `/www/wwwroot/fund.52310.cn/bin/funddesk-webserve`，前端 `/www/wwwroot/fund.52310.cn/dist`，数据 `/www/wwwroot/fund.52310.cn/data`（当前为 `demo/board.demo.json` 虚构持仓），令牌在 `/www/wwwroot/fund.52310.cn/token.txt`。systemd `funddesk-web.service` 监听 `127.0.0.1:8788`，Nginx vhost `/www/server/panel/vhost/nginx/fund.52310.cn.conf` 反代；Let's Encrypt 证书已签发，certbot 已建自动续期任务。
- 验证：`pnpm build:mobile` 通过；`cargo check -p funddesk-service -p funddesk-webserve -p funddesk` 通过；公网 HTTPS 页面 200；`bootstrap`、`refresh_board`（8/8 净值与估算）、`search_funds`、`fund_detail`、`futures_quotes`、`red_index_valuation`、`indices`（7 项）均正常返回；390×844 无头浏览器截图确认看板、指数、自选渲染，控制台 0 错误。
- 离线：Service Worker v2 预缓存外壳和 `bootstrap` / `refresh_board` / `indices` 响应，导航与 5xx 均回退缓存；修过一次懒加载 `MobileApp` chunk 未进预缓存的问题，改为按 `performance` 实际资源缓存。实测 `systemctl stop funddesk-web` 后 Chrome 重载仍完整显示上次看板。
- 安卓模拟器自测：`FundDesk_API35` + Chrome（host GPU）打开公网地址，实时数据、安装提示与页面交互正常；`swiftshader` 软件 GPU 下出现卡片/列表合成错位，DOM 矩形正常，判定为模拟器渲染问题，非布局 bug。该模拟器无 Play 服务，点「安装」只落到桌面快捷方式，真机 WebAPK 安装以用户实测为准。
- 限制：当前是**单用户测试实例**，持仓数据存服务器而不是手机；令牌在 URL 中；离线只能看上次缓存，不能离线修改；没有 iOS 安装引导；关于页的 GitHub 更新检查在国内可能失败。
- 备份：服务器每日 03:20 执行 `/www/wwwroot/fund.52310.cn/backup.sh`，把 `board.json`、`board.backup.json` 和恢复点打包到 `/www/backup/funddesk`，保留 14 天；已手动生成一份 39 KB 备份并验证内容。
- iOS：本机只有 Command Line Tools，未安装 Xcode，没有 iOS Simulator；要跑模拟器需先装 Xcode，或直接用真机 Safari 验证「添加到主屏幕」。
- 下一步：安卓真机安装测试；确认体验后把收益/指标计算 wasm 化、存储改 IndexedDB、服务端只保留行情反代，才是可分发给多用户的 PWA；iOS 走 Safari「添加到主屏幕」。

## 2026-12-10 Gitee 国内镜像与下载入口

- 目标：国内用户不依赖 GitHub 下载；每次发版把源码、tag 和安装包同步到 Gitee `jzq301/fundDesk`。
- 新增 `scripts/publish-gitee-release.py`：从 `GITEE_TOKEN` 读取令牌，按 tag 创建或更新 Gitee Release，逐个上传 `--assets-dir` 中的文件，同名附件跳过，报错信息会抹掉令牌。
- 修改 `.github/workflows/release.yml`：`publish` 成功后新增 `gitee` job，强制推送 `HEAD:master` 和当前 tag 到 Gitee，整理非 JSON 资产后调用上面的脚本。`GITEE_TOKEN` 未配置时该 job 明确失败。
- 下载入口：`README.md`、`docs/guide/使用指南.md` 改为优先 Gitee Releases，GitHub 作为备用；应用内更新仍读取 GitHub `latest*.json`，未改动。
- 已执行：源码和全部 tag 已推送到 Gitee（`git push gitee main:master`、`git push gitee --tags`），55 个 tag 引用可查；本地仓库已从 shallow 补全为完整历史，pack 约 68 MiB。
- 已回填 `v1.0.36`：Gitee Release id `1433889`，上传 DMG、EXE、App tar.gz、两个 `.sig` 和 `SHA256SUMS.txt` 共 6 个附件；release 页面与附件列表匿名可见。匿名下载 DMG 16,465,480 字节、EXE 5,522,280 字节，SHA-256 分别为 `a0aa5130…a6a7`、`b3bd0038…befb8`，与 GitHub 发布一致。
- 已配置 GitHub Secret `GITEE_TOKEN`（`JazZ301/FundDesk`），后续 tag 发布会自动同步代码、tag 和安装包。
- 官网：已同步并构建到 v1.0.36，下载按钮、更新日志和页脚改为 Gitee，`pnpm check` 通过，提交 `7ac966e` 已推送 `FundDesk-Site`。首次部署 `48542714153` 因缺少 `CLOUDFLARE_API_TOKEN` 失败；随后在 Cloudflare 创建账户级令牌 `FundDesk Site Deploy`（Pages Write、无过期），配置仓库 Secret 后重跑 `48544639164` 成功。
- 下载按钮已改为直链：`scripts/build-site.mjs` 按版本号生成 Gitee `releases/download/v{版本}/…dmg|…exe`，提交 `ae78e1c`，部署 `48544958120` 成功。
- 线上验证：`https://funddesk-app.pages.dev/?v=<时间戳>` 返回 200，首屏显示 v1.0.36 和「2026年12月10日」；HTML 中三个 Gitee 链接分别为 releases 列表、v1.0.36 DMG 和 EXE，两个直链实测 200 且字节数为 16,465,480 / 5,522,280。Gitee Release 页面匿名打开可见 6 个附件。
- 限制/风险：Gitee 单个 Release 附件上限 100 MB、仓库附件总量 1 GB，需保留约 10–12 个版本并清理旧包；macOS ad-hoc 未公证、Windows 未签名的问题与托管方式无关。

## 2026-12-10 v1.0.36 正式发布验收

- `v1.0.36` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.36>，发布时间为北京时间 2026-12-10 18:06:18。发布提交 `8dc1d673af28fd92c67abdb7c1414cc9a4c69d9a`，annotated tag `v1.0.36`（对象 `2c028d70866642bdbf8212104c2bc8495c3c17f7`）指向同一提交，远端 `main` 已同步。
- 发布流水线 `48518532083` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功。
- 本次包含：红利观察指标解读层与数据时点标识；设置 → 关于官网地址与「访问官网」；红利指数海报左右安全边距与指标条排版优化；同步 README、使用指南和发布说明。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.36`，线上 `latest` 指向 `v1.0.36`。macOS 与 Windows 更新签名均用 minisign 验证通过，trusted comment 分别含 `version:1.0.36`。
- 公开 macOS universal DMG SHA-256 `a0aa5130557ec471ecd12ebb5213d00e12ce5416643fa8c7cee0c8516d26a6a7`，16,465,480 字节，`hdiutil verify` 通过；App 1.0.36、`x86_64 arm64`、ad-hoc 签名、未公证。已用公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.36.20261210-180954/基金看板.app`；启动后进程正常，版本 1.0.36。
- 公开 Windows x64 NSIS SHA-256 `b3bd003893a04c0e5d1cf44566fcb519c20fab23d43743388da991770c1befb8`，5,522,280 字节；CI 日志明确输出 `No Windows signing certificate configured.`，安装器未做 Authenticode 签名。
- 未覆盖/风险：Apple 公证；Windows Authenticode；Windows 1.0.36 实机启动未重复验收；使用指南 `red-observation.png`、`red-metrics.png` 仍是改动前截图；移动端 `m.red-score-card` 紧凑版未同步解释层。

## 2026-12-10 红利观察指标解读层与数据时点标识

- 用户反馈红利观察页的指标太专业，不知道怎么参考；先做了可交互设计稿并确认，再落到桌面端。设计稿在 `/Users/ju/.codex/visualizations/2026/12/10/01a25f40-43b8-72e0-86a1-4962d6a5c7f8/red-observation-design.html`，应用代码不依赖该文件。
- 修改 `src/RedObservation.tsx`：标题右侧增加「数据截至 {updatedDay} · 最新净值 · 非实时」琥珀色时点标识；新增「贵不贵 / 热不热 / 怎么做」三句导读；综合分卡增加四锚小结、方向标签、动态「为什么是这个分数」和「可以怎么用」；两张指标卡增加白话副标题、当前状态、当前解读和截止日期；四锚卡增加分值图例、白话说明和可见计分阈值；底部增加可折叠「指标速查」和日频净值免责声明。动态原因只使用已有字段（`oneYearPercentile`、`fromHigh`、`relativeDifference`、长期锚值），无数据时回退到 `advice`。
- 修改 `src/styles.css`：只增加解释层样式，沿用现有 `--panel`、`--line`、`--brand`、`--warning`、`--up`、`--down` 和 tone 变量；浅色/深色均用 `color-mix` 适配。原四锚、标尺和分位计算未改。
- 数据时点口径：`updatedDay` 是观察序列最新净值日，不是盘中实时行情；页面在标题、综合分卡、指标卡页脚、四锚小标题和免责声明五处重复标注。盘中估算卡仍明确标「盘中估算 / 已收盘」。
- 文档：`docs/guide/使用指南.md` 补充导读、白话解读和「怎么读」表；`README.md` 功能列表补充指标解读与数据时点。`docs/guide/screenshots/red-observation.png`、`red-metrics.png` 仍是改动前截图，尚未刷新。
- 验证：`pnpm build`（`tsc --noEmit` + Vite）通过；`git diff --check` 通过。用临时 Vite 入口挂载真实 `RedObservation` 组件和虚构数据，目视检查浅色、深色和 1280px 内容宽度，确认时点标识、导读、四锚规则、速查和标尺布局正常；临时入口已删除。
- 打包/安装：`pnpm tauri build --bundles app` 生成 ad-hoc 签名的 `基金看板.app`（20.09 MiB），覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.red-guide.20261210-173509/基金看板.app`；最终安装二进制 SHA-256 `be579ddbd3217bde9f92e9fb25d7253dca2c56cee12534b62acf1fd78c2cf532`。安装版用隔离虚拟数据 `FUND_DESK_DATA_DIR` 启动，确认 8 只虚构持仓、市场指数和看板正常加载；观察数据页的最终视觉以真实组件预览截图为准，未完成安装版内逐项点击复核（GUI 自动化会启动第二个真实数据实例，已停止）。
- 后续：已随 v1.0.36 发布；本地 `.app` 用于验收。移动端 `m.red-score-card` 紧凑布局未同步改动，仍是原有简版。`pnpm build` 有既有的大 chunk 警告，与本次无关。

## 2026-12-10 抖音视频成片（小米 MiMo TTS，本地交付）

- 用户确认 PPT 后要求直接做成视频，配音使用 VideoToPost 里的「小米 MiMo」TTS，而不是百度 TTS。
- 成片：`qa/2026-12-10-promo-video/FundDesk-抖音-小米TTS-1080x1920.mp4`，43.77 秒，1080×1920，30fps，H.264 + AAC，约 18 MB；同目录 `封面-小米TTS.jpg`，桌面已同步副本。
- 配音：复用 VideoToPost 已配置的小米 MiMo TTS（模型 `mimo-v2.5-tts`，音色 `mimo_default`，沿用其自然旁白 style prompt），9 段旁白按实测时长排入时间轴。
- 画面：按 9 页竖版 PPT 逐页渲染 1080×1920，加缓慢推近和 0.35 秒交叉淡化；基金名称/代码已打码，金额与收益保留演示数据；不展示赞赏、社群、二维码。
- 关于页：以「检查更新、有新版随时升级」为主，官网随界面自然露出约 34.8–40.0 秒，可暂停抄录；不口播、不放大。
- 验证：`ffprobe` 1080×1920/30fps/43.77s；`ffmpeg -v error -i … -f null -` 解码通过；混音 Integrated -15.9 LUFS，True Peak -3.6 dBTP；抽取 18 个关键帧目视复核。证据见 `qa/2026-12-10-promo-video/verification-mimo.md`。
- 未做/风险：未实际上传抖音，审核结果未知；MiMo 音色未做人耳试听。上一版百度 TTS 试片保留，不作为本次交付。

## 2026-12-10 竖版视频 PPT（HTML，待确认）

- 用户要求先出 HTML 竖版 PPT，确认后再做视频；不能特意强调官网，官网只短暂露出；功能总体介绍，主要强调免费、单机运行。
- 交付：`qa/2026-12-10-promo-ppt/index.html`，9 页 1080×1920，键盘翻页、全屏、`?all=1` 全览；同目录 `README.md`。
- 内容：封面（免费/单机/本地）→ 功能总览 → 持仓总览 → 基金详情 → 行情/红利/期货 → 免费 → 单机运行 → 关于页/检查更新（有新版随时升级，官网只随界面自然出现）→ 片尾；后续按 MiMo TTS 实际时长为 43.77 秒（见上条）。
- 画面：全部使用 `.demo-data-desktop-mobileqa` 的 8 只虚构持仓截图；基金名称和代码已打码；不展示赞赏、社群、二维码；关于页保留官网供暂停抄录，但文案以检查更新为主。
- 验证：Chrome headless 逐页截图检查 9 页；`?all=1` 全览检查；页面无明显排版遮挡，图片资源本地加载正常。
- 下一步：已按该分镜制作小米 MiMo TTS 成片，见上方视频条目；本轮 PPT 自身未提交、未推送。

## 2026-12-10 抖音竖屏试片（本地生成，未发布）

- 用户提供 176 秒 4K 屏幕录制，反馈效果不理想，要求程序化制作、自然配音、用于抖音；设置页不展示赞赏/社群，关于页短暂停留展示官网。
- 成片：`qa/2026-12-10-promo-video/FundDesk-抖音试片-1080x1920.mp4`，46.83 秒，1080×1920，30fps，H.264 + AAC，约 6.5 MB；同目录有 `封面.jpg`，桌面已同步副本。
- 画面：用隔离 `FUND_DESK_DATA_DIR=.demo-data-desktop-mobileqa` 启动安装版，8 只虚构持仓；抓取看板、基金详情、行情中心、红利估值、期货和关于页截图，程序化完成缩放、字幕、底部指数条与转场；未展示赞赏、社群或二维码，关于页只裁右侧内容卡片，网址大字停留约 8 秒。
- 配音：百度 TTS 女声（per=0）共 7 段；背景音乐和转场音效由本地脚本合成；混音 Integrated -15.6 LUFS，True Peak -5.0 dBTP。
- 验证：`ffprobe` 确认 1080×1920/30fps/46.83s；抽取 15 个关键帧目视复核；录制后已恢复普通启动方式，安装版回到正常数据目录（15 只真实持仓），窗口大小已还原。
- 未做/风险：未实际上传抖音，审核结果未知；关于页仍含 GitHub 链接和「提交 Issue」按钮，若审核敏感可进一步裁掉；TTS 自然度未做人耳试听；本轮未提交、未推送、未发布。

## 2026-12-10 关于页增加官网地址（本地安装版，未发布）

- 需求：在「设置 → 关于」中补充软件官网地址。
- 修改 `src/UpdatePanel.tsx`：新增 `SITE_PAGE = "https://funddesk-app.pages.dev"`，在「项目与反馈」卡片首行显示「官网：…」，并增加「访问官网」按钮，与 GitHub 仓库、提交 Issue 并列；沿用原有 500ms 防重复点击和打开失败提示。
- 修改 `src-tauri/capabilities/default.json`：`opener:allow-open-url` 白名单加入官网 URL，否则安装包内点击「访问官网」会被 Tauri 权限拦截。
- 验证：`pnpm build`（`tsc --noEmit` + Vite）通过；`pnpm tauri build --bundles app` 生成并 ad-hoc 签名 `基金看板.app`，覆盖安装 `/Applications/基金看板.app`（1.0.35），旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.website-20261210-154409/基金看板.app`。重启安装版后进入「设置 → 关于」实测显示「官网：https://funddesk-app.pages.dev」和「访问官网」按钮，版本 1.0.35，看板、指数与估算正常加载。
- 后续：已随 v1.0.36 发布；未点击按钮实际拉起浏览器验证。`pnpm tauri build` 因本机未设置 `TAURI_SIGNING_PRIVATE_KEY` 在 updater tar 签名阶段退出（`.app` 已生成），与本次改动无关。

## 2026-12-10 v1.0.35 红利指数海报排版优化（本地安装版，未发布）

- 用户反馈：生成的红利指数海报发到抖音后画面被放大并左右裁切，标题和右侧数值贴边，整体显得拥挤。
- 修改 `src/redIndexPoster.ts`：左右安全边距 64→112px，内容宽 856px；标题、日期和 10Y 国债移入安全区；温度区删去三行权重说明，保留「温度越高 · 估值越贵」；五项指标由五个独立卡片合并为带分隔线的指标条；卡片描边 1.5px、间距 28–40px、最小正文 17–18px；走势图极值标签移入左侧独立槽位；页脚上移。
- 尺寸仍为 1080×1920，文件名、画面不显示指数代码、Rust PNG 尺寸校验均未变。
- 实测：本地重打包并覆盖安装 `/Applications/基金看板.app`（版本 1.0.35），在「红利观察」实际点击「导出全部海报」，生成 4 张 1080×1920 PNG 到 `fund_img/poster-layout-qa-20261210/红利指数估值_四指数_2026-12-09_liHS0L`，`sips` 尺寸校验通过；四张逐张目视复核，并按左右各 65px 裁切模拟抖音全屏，标题与右侧数值均未被截断。
- 验证：`pnpm build`、`git diff --check` 通过；Rust 未改。证据与说明见 `qa/2026-12-10-poster-layout/verification.md`。
- 后续：已随 v1.0.36 发布；未在真实抖音客户端重新发布，不同机型/版本的裁切比例可能略有差异。本地 1.0.35 安装包未覆盖已发布资产。

## 2026-12-10 v1.0.35 正式发布验收

- `v1.0.35` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.35>，Release ID `475478805`，发布时间为北京时间 2026-12-10 00:22:55。发布提交 `2e4796027822e810eb11b50cfbd72920a39a30fd`，annotated tag `v1.0.35`（对象 `64a3dfeefb17daaf695ee46a1e6a2761abb1f38b`）指向同一提交，远端 `main` 已同步。
- 发布流水线 `48344034392` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.35`，线上 `latest` 指向 `v1.0.35`。macOS 与 Windows 更新签名均用 minisign 验证通过，trusted comment 分别含 `version:1.0.35`。
- 公开 macOS universal DMG SHA-256 `c18e8ad24ada8379f11ab1e4c0f4b1ff262d79059b4ac4d4ccea926dfbd2c884`，16,459,095 字节，`hdiutil verify` 通过；App 1.0.35、`x86_64 arm64`、ad-hoc 签名、未公证，二进制 SHA-256 `9eaf3c829af78327b66d835c857d0810e27c082147e2f56832e9eba31618309f`。已用公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.35.20261210-002416/基金看板.app`；启动后看板、指数、持仓和估算正常加载。安装验收时已跨过零点，净值日为 12-09、客户端日期为 12-10，当日收益按设计显示「—」，估算时间列显示 `12-09 16:14`。
- 公开 Windows x64 NSIS SHA-256 `0fb0bd5dbc1645171ee0da928fa3555510b48b321801cd1805648fffb45d727b`，5,519,450 字节；CI 日志明确输出 `No Windows signing certificate configured.`，安装器 `NotSigned`。更新签名 trusted comment 含 `version:1.0.35`。
- macOS updater 归档 SHA-256 `0fadf360a96026bcea26797e2e6f201e2296a64187224dde11b6c903cf00e307`；`.sig` 通过 minisign 验证。
- 未覆盖/风险：Apple 公证；Windows Authenticode；Windows 1.0.35 安装版本轮实机启动（1.0.34 已在 Parallels Windows 10 ARM 的 x64 仿真验证，本轮变更仅涉及跨平台 Rust/前端逻辑）；应用内「检查更新 → 下载 → 重启」全链路。

## 2026-12-09 v1.0.35 ETF 估值基准滚动修复

- 用户反馈：022430 华夏中证A500ETF联接A 的估算涨跌为 `+0.04%`，但日收益 `-¥71.22`、净值涨跌 `-0.45%`，方向相反。
- 根因：腾讯 `qt` 字段 81 是「最新净值」。目标 ETF 512050 在 16:14 前已公布 12-09 净值 `1.0301`，程序仍按「IOPV / 昨日净值」计算，得到 `1.0305 / 1.0301 - 1 = +0.039%`（实际是收盘溢价），乘 0.95 后写入 `+0.037%`。512050 当日官方净值涨跌为 `-0.47%`，乘 0.95 约 `-0.45%`，与联接基金官方 `-0.45%` 一致。
- 修复：
  - `decode_etf_quotes` 增加滚动判定：IOPV 涨幅接近 0（绝对值不超过 0.5 个百分点）且与二级市场涨跌相差至少 0.3 个百分点时，判定字段 81 已滚到今日，`nav_rate` 置空，估值回落到二级市场价格涨跌。
  - `decode_etf_intraday` 用最后一点和字段 32 做同样校验；无法确认昨日净值时返回 `previous_nav=None`，详情页回退新浪财经估值。
  - `Snapshot::merge_estimate` 返回是否真正采纳；只有采纳时才更新 `estimate_source`，避免目标 ETF 估值被新浪轮询误标。
  - 桌面看板估算列在今日官方净值已公布时置灰并显示 `!`，悬停提示「今日官方净值已公布，估算已失效」；手机卡片同步显示「估算已失效」标签。
- 验证：新增 3 个解析回归（512050 当日真实行情、字段 81 未滚动、ETF 分时滚动）；`cargo fmt --all -- --check`、`cargo test --workspace --locked`（142 通过、5 项按配置忽略）、`pnpm build`、`cargo check -p funddesk --features funddesk/custom-protocol`、`git diff --check` 通过。
- 本地预发布 macOS universal DMG：`release/FundDesk-1.0.35-macOS-universal.dmg`，18,792,888 字节，SHA-256 `935a8b2176adf45a2217016a2a004464b326af2dc78b320752d3d7abaa638b24`，`hdiutil verify` 通过；App 1.0.35、`x86_64 arm64`、ad-hoc 签名、未公证；二进制 SHA-256 `7b419baaf9e30ac8013659f7f6b6e02dd8e945442278d14aadcdf8be6029b311`。公开发布资产见上一节。
- 已覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.estimate-rollover.20261209-235605/基金看板.app`；重启后进程正常，版本 1.0.35。
- 安装版实测（23:56）：007339 / 022430 / 023917 / 008701 的 12-09 官方净值均已公布，估算列全部带 `!` 失效标记；022430 保留原 `+0.04%` 历史估算，日收益 `-¥71.22` 仍按官方 `-0.45%` 计算。因今日净值已出，安装版未触发新一轮 ETF 估值；解码层用 512050 当日真实行情（价格 `-0.39%`、IOPV `1.0305`、字段 81 `1.0301`）回归验证会丢弃溢价并改用 `-0.39% × 0.95`。最终包在 00:00 覆盖安装并启动正常；跨过零点后 `navDay` 不再是当日，标记按设计隐藏，当日收益显示 `—`。
- 文档：使用指南盘中估算章节补充字段 81 滚动口径和看板失效标记；新增 `release-notes/v1.0.35.md`。本轮未提交、未推送、未创建 GitHub Release。
- 风险：滚动判定是启发式阈值（0.3 / 0.5 个百分点）；极端溢价波动日可能回落为价格涨跌，但误差通常小于原来的方向错误。现有 `board.json` 里旧的 `estimateSource` 不会追溯改写，下一次采纳新估值后更新。

## 2026-12-09 Android 1.1.0 首版实现与实机验收

- 用户已要求按已完成的 Android 全量页面设计进入开发；本轮完成了 Android 首版应用、真实行情、文件互通、恢复点、红利/期货、温度卡和桌面小组件，不是仅搭壳或静态页面。
- 工程入口：`src/main.tsx` 在 `VITE_APP_TARGET=mobile` 或 `?mobile=1` 时加载 `src/mobile/MobileApp.tsx`，桌面默认仍加载原 `App.tsx`。新增 `pnpm build:mobile`、`pnpm dev:mobile`。
- Android 配置：`src-tauri/tauri.android.conf.json`，identifier `app.funddesk.mobile`，version `1.1.0`，versionCode `1010000`；`src-tauri/capabilities/mobile.json` 的 platforms 为 `android`、`iOS`。移动端数据目录为 `app_data_dir/FundDeskMobile`，实际路径 `/data/user/0/app.funddesk.mobile/FundDeskMobile`。
- 桌面专属能力已按目标平台隔离：托盘、单实例、updater、温度卡 MP4、指数海报文件导出保留桌面；Android 使用 SAF/content URI 读取和保存完整 v4、便携 v3、持仓 TSV、AI 模板、PNG，恢复前自动建立恢复点。
- 新增 Rust 命令 `export_board_portable`、`restore_points`、`restore_restore_point`、`save_mobile_image`、`refresh_android_widget`。温度计算从桌面 `temperature_card` 抽到跨平台 `temperature.rs`，`fund_temperature` 已加入 Android 命令表，修复温度卡“命令不存在”的缺口。
- `reqwest` 改为 `rustls-tls-webpki-roots`，解决 Android TLS 失败；桌面已用隔离演示实例实测行情正常。`CountsView` 新增 `snapshots`，修正“我的”页把观察数当快照数的问题；看板增加常驻“添加”入口。
- Android 页面覆盖：看板四组筛选、完整表格列设置/排序/名称冻结、基金详情（估算、历史、累计收益、持仓、概况、观察、新闻）、九大指数和详情、资金流/板块、11 个期货品种和五周期详情、红利指数完整估值和海报、温度卡 PNG、添加基金、持仓编辑、数据导入导出、恢复点、主题、向导、社群、支持与关于。
- Android 小组件源文件在 `src-tauri/mobile/android-widget/`，`scripts/apply-android-widget.sh` 在构建前写入被 Git 忽略的 `src-tauri/gen/android`，并同步 `src-tauri/icons/android` 品牌图标、Manifest receiver 和字符串资源。组件已在 Pixel 6 Launcher 实际添加，显示上证、涨跌幅、当日收益、持仓金额和更新时间，点击可打开 App。
- 验证：`pnpm exec tsc --noEmit`、`pnpm build:mobile`、`pnpm build`、`cargo fmt --all -- --check`、`cargo check -p funddesk`、`cargo check -p funddesk --features funddesk/custom-protocol`、`cargo test --workspace --locked`、`git diff --check` 全部通过；Rust 主 crate 25 项、core 74 项及其余集成测试通过，4 项联网测试按配置忽略。
- Android APK 构建、`adb install -r`、启动通过。最新 debug universal APK：`src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`，425 MB，SHA-256 `7a83b34f17ee391e8155639177712dc82ad49bc8a4fed1653acaca9ac5a10096`，包名 `app.funddesk.mobile`，版本 `1.1.0 (1010000)`。
- 实机验证：8 只虚构基金真实行情全部刷新；添加 `005693`、编辑 1,000 份/0.70 成本并重启保留；列设置、基金自定义顺序、详情标签顺序保存并重启保留；导入电脑端 v4 备份成功并生成恢复点，恢复点恢复成功；温度卡 `090010` 显示 71° 并保存 187,061 字节 PNG 到 Downloads；下拉刷新、九大指数、日经详情、期货振幅/读数、红利温度色块均复查通过。
- 桌面回归：使用唯一标识 `app.funddesk.desktop.mobileqa` 与 `.demo-data-desktop-mobileqa` 启动最新开发版，避免和正在运行的正式安装版单实例冲突；8 只演示持仓、指数和估算正常，证明 rustls 改动未破坏桌面网络。QA 证据与全部虚构持仓截图见 `qa/2026-12-09-android-mobile/verification.md`。
- 已知限制：仅 API 35 arm64 模拟器、未上真机；当前为 debug APK，未创建发行 keystore；小组件受 Android 约 30 分钟刷新预算限制，未承诺秒级；应用内“检查更新”只读取 Releases 并复制地址，未实现下载后调用系统安装器；温度卡 Android 首版只导出 PNG，不合并 MP4；未验证平板/横屏/360dp/430dp 和低端机帧率。
- 本轮未创建提交、分支或 PR，未推送远端。README、`docs/移动端方案.md`、`docs/移动端开发计划.md` 和设计目录 README 已同步为 Android 1.1.0 实现状态。

## 2026-12-09 Android 全量页面设计（历史交付）

- 用户要求：先把安卓版页面设计出来，确认后再开发；基本保留 PC 全部功能和使用习惯，无法等价满足的再迁就。
- 已确定方向：Android 先行；品牌化 Android；4 Tab（看板 / 行情 / 期货 / 我的）；看板内四组筛选（全部自选 / 我的持仓 / MACD 观察 / 红利观察）；默认卡片视图，可切换完整表格视图；与 PC 使用手动文件互通；PC 菜单栏改为 Android 桌面小组件，数据目录改为恢复点 + 系统分享，自动更新改为应用内检查/系统安装器。
- 新增 `docs/mobile-prototype/android/index.html`、`style.css`、`app.js`：412×915 可点击原型，38 个画面与状态，浅色/深色、底部 Tab、看板筛选、卡片/表格、基金详情 7 标签、行情/期货、红利指数、温度卡、导入/备份/恢复点、社群/支持/更新和空态/弱网态。
- 页面目录、PC 功能覆盖、明确迁就与评审清单见 `docs/mobile-prototype/android/README.md`；已导出 `docs/mobile-prototype/android/overview.png` 和 `screens/` 下 41 张单屏图（38 屏 + 3 张深色），全部为虚构演示数据，不含真实持仓。
- 已用 Chrome headless 实际渲染并逐屏检查；通过交互检查底部 Tab、看板筛选、基金详情标签、添加基金弹层、深色主题、红利指数切换、社区渠道和总览切换；38 个画面无渲染异常。`node --check docs/mobile-prototype/android/app.js`、`git diff --check` 通过。
- 设计说明同步：`docs/移动端方案.md` 顶部标注 v0.3 Android-first 评审稿，旧 7 屏保留为 v0.2 历史基线；README 增加安卓全量设计入口。`docs/移动端开发计划.md` 的任务状态和 Android-first 范围将在设计确认后统一改写。
- 未覆盖：未修改应用代码、依赖、`board.json` schema 或安装包；设计稿未在 Tauri Android 真机验证；温度卡视频、SAF、桌面小组件和应用内更新的原生实现仍待开发阶段验证。

## 2026-12-09 Android 开发环境安装与端到端验证

- 用户要求：安装 Android Studio，准备开发安卓版。本轮只补齐工具链并验证环境，未修改 FundDesk 业务代码、`board.json` schema、桌面构建配置或发布包。
- Android Studio `2026.2.3`（`AI-262.10968.63.2623.17128235`）已通过 Homebrew cask 安装到 `/Applications/Android Studio.app`；首次设置向导已完成，自动识别 SDK 路径，并补装 Build-Tools 36 与 Sources 37.0。
- JDK 使用 Temurin `17.0.21.1`，安装在用户级 `~/Library/Java/JavaVirtualMachines/temurin-17.jdk`。Homebrew 的 pkg 安装需要管理员密码，因此改用 Adoptium 官方压缩包免 sudo 安装；系统原有 OpenJDK 27 保留。
- SDK 实际位于 `/Volumes/Ju SSD/Android/sdk`，`~/Library/Android/sdk` 为符号链接：Platform 37.0/36.0、Build-Tools 37.0.0/36.0.0、Platform-Tools 37.0.3、NDK 29.0.13846066、Emulator 37.3.10、Sources 37.0。`ANDROID_HOME`、`ANDROID_SDK_ROOT`、`NDK_HOME`、`JAVA_HOME` 和 PATH 已写入 `~/.zshenv`，新登录 shell 复验通过。
- 已创建 AVD `FundDesk_API35`：Pixel 6、Android 15 / API 35、Google APIs、arm64-v8a、1080×2400。冷启动约 18–21 秒，`adb devices` 返回 `emulator-5554 device`。
- 为节省内置盘，SDK（9.2GB）、AVD（1.4GB）和 Gradle 缓存（1.3GB）已迁至 `/Volumes/Ju SSD/Android/`；`~/Library/Android/sdk`、`~/.android/avd`、`~/.gradle` 保留符号链接，Android Studio 与 Tauri 配置无需修改。迁移后内置盘可用空间由约 22GB 增至约 34GB。Android Studio 本体（3.2GB）仍在 `/Applications`，避免影响自动更新和签名。外接盘未挂载时 Android 工具链不可用。
- 已补 Rust targets：`aarch64-linux-android`、`armv7-linux-androideabi`、`i686-linux-android`、`x86_64-linux-android`；最小 crate 交叉编译产出 aarch64 ELF `.so`。
- 已执行 `pnpm tauri android init --ci`，生成被 Git 忽略的 `src-tauri/gen/android`（Tauri 2.12.6 模板：Gradle 9.6.1、AGP 9.3.1、compileSdk/targetSdk 37、minSdk 24）。当前 SDK Manager 的平台包名为 `platforms;android-37.0`，Tauri CLI 2.12.6 的安装检查仍引用旧名 `platforms;android-37`，实际构建使用 37.0 包。
- 端到端验证：在 `/tmp/funddesk-android-smoke` 创建独立 Tauri 2.13 vanilla-ts 工程，`pnpm tauri android build --debug --apk` 成功完成四架构 Rust 交叉编译并产出 universal debug APK（439 MB）；APK 安装到 `FundDesk_API35` 后正常启动，`topResumedActivity=app.funddesk.smoke/.MainActivity`，截图显示 Tauri 欢迎页。该结果只证明工具链可用，不代表 FundDesk 移动壳已实现。
- 未覆盖：安卓真机、发行 keystore、FundDesk 自身 Android 构建（M0-01 尚未开始，桌面依赖仍需按计划隔离）；iOS 仍缺完整 Xcode、Simulator、CocoaPods 和 iOS targets。
- 文档：`docs/移动端开发计划.md` 第 12 节已更新实际版本与验证结果；README 已补充 Android 环境入口，使用指南与发布说明未改。证据见 `qa/2026-12-09-android-toolchain/verification.md`。

## 2026-12-08 v1.0.34 正式发布验收

- `v1.0.34` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.34>，Release ID `473488298`，发布时间为北京时间 2026-12-08 17:23:29。发布提交 `3799838d009a07d435405a97fb75f4bb714e8775`，annotated tag `v1.0.34` 指向同一提交，远端 `main` 已同步。
- 发布流水线 `48026959532` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功；主分支构建 `48026945439` 成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.34`，线上 `latest` 指向 `v1.0.34`。macOS 与 Windows 更新签名均用 minisign 验证通过，trusted comment 分别含 `version:1.0.34`。
- 公开 macOS universal DMG SHA-256 `edf6eab2d3e6ad9613c49fff46394e979ebbcd5f80e2a8d4ebd9a620fed5308b`，16,535,779 字节，`hdiutil verify` 通过；DMG 内 App 为 `1.0.34`、`x86_64 arm64`、ad-hoc 签名、未公证，二进制 SHA-256 `c9afad74d169c80a0934b9fdb5e9e131249d6139ab486b909bb348c6f5261aa7`。已用公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.34.20261208-172428/基金看板.app`。
- 公开 macOS 安装版实测：版本 1.0.34；16:38 后刷新 `007339` `+0.3986%`、`008282` `+2.7137%`、`005693` `+3.6595%`、`022951` `-0.2964%`，均为目标 ETF 涨幅 ×0.95；`board.json` 来源为「目标 ETF」。
- 公开 Windows x64 NSIS SHA-256 `eb909e70a3118d27f99eae6f671c8e1936cd90b7fd4d77964b1a22fed6896421`，5,478,551 字节；更新签名 trusted comment 含 `version:1.0.34`。安装器为 32 位 NSIS stub，应用本体由 CI 以 `x86_64-pc-windows-msvc` 构建。已在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装：安装后 `funddesk.exe` 版本 1.0.34、17,922,560 字节、PE machine `0x8664`、SHA-256 `430a191cef72d8959444a45d97305a112145a273a40430254259df069188ef76`、`NotSigned`；应用正常启动，`board.json` 中 008282 估算 `2.7137%`、007339 估算 `0.3986%`，与 0.95 系数一致。测试实例已退出，VM 已挂起。
- macOS updater 归档 SHA-256 `5bd2a7b5fd7e519885bcdd71c4d83058aa0989cdf884eb1ad42f3cbd04badb9e`；`.sig` trusted comment 含 `version:1.0.34`。三份更新清单 SHA-256：`latest.json` `976875d64b9c8336efb37070f04df81516ffe8d78ad4427f7971d927e9071254`，两份国内清单均为 `f07d37ef6861fcf6f600c9815e16b1e004a1bb3b639a908c217ea64852297bbf`。
- 文档：README、使用指南盘中估算章节、`release-notes/v1.0.34.md` 已同步；版本统一到 `1.0.34`。验收证据：`qa/2026-12-08-v1.0.34-estimate-passthrough/verification.md`，本地与公开安装版截图 `funddesk-1.0.34.png`、`funddesk-1.0.34-public.png`。
- 未覆盖：Apple 公证、Windows Authenticode、应用内「检查更新 → 下载 → 重启」全链路未实测。

## 2026-12-08 v1.0.34 估算传导系数优化（发布准备）

- 用户要求：优化 ETF 联接基金按目标 ETF 涨幅 100% 传导的高估问题。
- 历史回测：10 只 ETF 联接基金，2026-06-15–2026-12-07，120 个交易日；目标 ETF 官方净值作为 IOPV 代理，场内价格作为插件 nav2 代理。软件 MAE 0.06pp、RMSE 0.10pp、最大 0.85pp；插件 MAE 0.16–0.18pp、RMSE 0.23–0.32pp、最大 1.31–4.03pp。按当前份额，ETF 组合日均绝对误差约 ¥351，对插件约 ¥750–810。
- 实现：新增 `target_etf_passthrough()` = 0.95（`src-tauri/src/service.rs`）；看板 `etf_estimate` 和详情 `target_etf_series` 都先乘系数，再按昨日净值生成估算；目标 ETF 缺失仍回退新浪，不影响 QDII/主动基金。新增回归 `target_etf_estimate_applies_feeder_passthrough`。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（139 通过、5 项按配置忽略）、`pnpm build`、`cargo check -p funddesk --features funddesk/custom-protocol`、`git diff --check` 通过。
- macOS universal DMG：`release/FundDesk-1.0.34-macOS-universal.dmg`，SHA-256 `747cacafa683b384e5af8d106d0e8372fc04e779bea836d5273bdd19c2196499`；App 1.0.34、`x86_64 arm64`、ad-hoc 签名、未公证；二进制 SHA-256 `65014cf3f188d990c8cfa8c7c8cb2a89b409a0f978593f2bb36df9612047eecc`。已覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.etf-passthrough.20261208-163738/基金看板.app`。
- 安装版实测（16:38，收盘后手动刷新）：007339 `+0.3986%`（旧 `+0.4196%`）、008282 `+2.7137%`（旧 `+2.8565%`）、005693 `+3.6595%`（旧 `+3.8521%`）、022951 `-0.2964%`（旧 `-0.3120%`），均为旧值 ×0.95；界面显示 `+0.40%`、`+2.71%`、`+3.66%`、`-0.30%`。
- 文档：README、使用指南盘中估算章节、`release-notes/v1.0.34.md` 已同步；版本统一到 `1.0.34`。
- 验收证据：`qa/2026-12-08-v1.0.34-estimate-passthrough/verification.md`，截图 `funddesk-1.0.34.png`。
- 未覆盖/风险：Windows x64 安装包由发布流水线构建，发布后核验。0.95 是 10 只基金的历史中位数，黄金 008701 的历史回归约 0.989，当前统一 0.95 会略低估黄金；后续可按基金资产配置中的基金投资比例或分类系数细化，但披露的基金投资比例（89.8–93.9%）低于回归敏感度，不能直接替代。

## 2026-12-08 v1.0.33 正式发布验收

- `v1.0.33` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.33>，Release ID `473370228`，发布时间为北京时间 2026-12-08 15:26:11。发布提交 `57f6abc5e7b16eb773bf58bd870709e58208eba1`，annotated tag `v1.0.33`（对象 `1a6ce5ad114462ecaa276fb824d38505d4cb0dda`）指向同一提交，远端 `main` 已同步。
- 发布流水线 `48008914274` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功；主分支构建 `48008904025` 成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；`latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 均声明 `1.0.33`，线上 `latest` 指向 `v1.0.33`。macOS 与 Windows 更新签名均用 minisign 验证通过，trusted comment 含 `version:1.0.33`。
- 公开 macOS universal DMG SHA-256 `5744900ce564e491bbb70cb7dd62b185624b9bfb9ef6d1715cafd4270e8250fc`，16,537,587 字节，`hdiutil verify` 通过；DMG 内 App 为 `1.0.33`、`x86_64 arm64`、ad-hoc 签名、未公证，二进制 SHA-256 `05a17dbdb99e22ed0e5a7e4af173528e45eeb295741b1c82bcbb7dd6a02ee9a7`。已用公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.33.20261208-152824/基金看板.app`。
- 公开 macOS 安装版实测：005693 在 15:28 显示 `+3.85%`、目标 ETF 512680、来源「目标 ETF」，当日收益约 `+¥2,137.89`；`board.json` 中 `targetEtfCode=512680`、`estimateSource=目标 ETF`。
- 公开 macOS updater 归档 SHA-256 `721af74b957fa98f405d3cb448c730d3a7a5d6f91d9afddc498bbb2f8c3e52e4`；`.sig` 中 trusted comment 为 `timestamp:1796714747 file:基金看板.app.tar.gz version:1.0.33`。
- 公开 Windows x64 NSIS SHA-256 `ff8636bf8cdc1615a3ea6312e07906a8fc611b30f6b7138ed66d87ebacd3cc10`，5,475,444 字节，安装器 `NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中由 MAC 用户交互会话覆盖安装，安装后 `funddesk.exe` 1.0.33、17,922,560 字节、PE `x86_64`、SHA-256 `E33A549D8B779B0457A945749836F093777A24E40C18235FBC736F89939F551F`；用 1000 份虚构持仓验证 005693 估算 `+3.85%`、目标 ETF 512680，随后移除测试持仓、恢复 5 只演示基金并挂起 VM。
- 未覆盖：Apple 公证；Windows 原生 x64 硬件（仅 ARM64 VM 的 x64 仿真）；Windows Authenticode；应用内「检查更新 → 下载 → 重启」全链路实测。

## 2026-12-08 v1.0.33 盘中估算目标 ETF 锚定（开发记录）

- 用户反馈：广发中证军工 ETF 联接 C（005693）前十大持仓普遍大涨，目标 ETF 512680 当日约 +3.5%，但看板和详情估算仅在 +0.01% 与 +1.36% 之间跳动。
- 根因有三处：新浪「指数穿透」一路经常冻结在昨日净值约 1.0001 倍处并返回假 0.0%；「前十大重仓」一路在约 1.1% 与 3.3% 之间间歇跳变；中位数滤波把「涨跌幅」与「中位数净值」相减，单位错误导致滤波器长期拒绝新值并停留在旧值。
- 估算算法改为：ETF 联接基金优先从天天基金披露中解析目标 ETF 代码，按腾讯目标 ETF 行情中的 IOPV 与昨日单位净值计算 `IOPV / 昨日净值 - 1`；详情页估算分时改用目标 ETF 的分时价格。目标 ETF 识别失败、行情不可用或最新净值不在上一交易日时，退回新浪财经两路估值。
- 新增 `Snapshot.target_etf_code`、`Snapshot.estimate_source` 和 `FundRow.estimate_source`，目标 ETF 代码按披露缓存 7 天并落盘到 `board.json`；详情页页头和「估算分时」标题按来源显示「目标 ETF」或「新浪财经」。
- 新浪两路过滤：其中一路冻结在基准净值附近、另一路仍正常跳动时，把冻结一路按缺失处理；中位数滤波改为比较 `percent - median.percent`；连续坏点不再把假 0.0% 或 1.1% 合成进估算。
- 日期保护：新增 `previous_trading_day()`；只有基金最新净值日等于上一交易日、且目标 ETF 报价属于当天时才启用目标 ETF 估算，避免 QDII 等净值滞后基金套用错误日期。006327 因此继续显示新浪最近估值，不强行改成当天。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（138 通过、5 项按配置忽略）、`pnpm build`、`cargo check -p funddesk --features funddesk/custom-protocol` 和 `git diff --check` 通过。新增回归覆盖冻结通道丢弃、持续坏点过滤、ETF IOPV 解析、ETF 代码市场映射和上一交易日计算。
- 联网实测 005693：目标 ETF 512680，IOPV 估算约 +3.85%～+3.95%，详情估算分时 219 个点；旧逻辑同一时段在 +0.01% / +1.36% 间跳。 macOS 安装版 14:47 显示 `0.9622 +3.95% · 目标 ETF`，当日收益 `+¥2,189.75`（旧值 `+¥6.00`）。
- macOS universal DMG：`release/FundDesk-1.0.33-macOS-universal.dmg`，18,843,011 字节，SHA-256 `8321bf1a857f73d6a7f0bdb89da720153cf5f880e95e48e8854c8bfc646346d9`；App 1.0.33、`x86_64 arm64`、ad-hoc 签名、未公证。已覆盖安装 `/Applications/基金看板.app`，安装后二进制 SHA-256 `49b61f400740a9198f48a958a997e6f593f6cf1a39a92e0ecadeb3c6a06ec572`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.etf-estimate-final.20261208-144702/基金看板.app`。
- Windows x64 NSIS：`release/FundDesk-1.0.33-Windows-x64-setup.exe`，5,452,229 字节，SHA-256 `0c3e3cae78bdf49a51e800877aa4f135603f7e072ed44bd2d6763244e39b0b48`，安装器 `NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中由 MAC 用户交互会话覆盖安装，安装后 `funddesk.exe` 1.0.33、PE `x86_64`、SHA-256 `C4C776F13C972F751C3BD808F881232B37D4573B6E100887312C4BD8639CE354`。用 1000 份虚构持仓验证 005693 显示 `+3.85%`、当日收益 `+¥35.66`、目标 ETF 512680；随后移除测试持仓、恢复 5 只演示基金并挂起 VM。
- 文档：README、使用指南盘中估算章节、FAQ 已同步「ETF 联接优先目标 ETF IOPV」口径；新增 `release-notes/v1.0.33.md`。正式发布验收见上一节。

## 2026-12-08 v1.0.32 正式发布验收

- `v1.0.32` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.32>，Release ID `473307993`，发布时间为北京时间 2026-12-08 14:10:23。发布提交 `cf4c66c269631798fa46b18d04d1328395daef43`，annotated tag `v1.0.32` 指向同一提交，远端 `main` 已同步。
- 发布流水线 `47998478503` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功；主分支构建 `47998470346` 成功。
- 本次是**破坏性变更**：移除 v1.0.29 引入的基金详情页「成本管理」标签（原「做T助手」）与持仓列表「年化 vs 现金」列（v1.0.29 发布说明写作「正漂移」列）。`src/DTab.tsx`、`t_view` / `t_averaging` / `t_save_plan` / `t_add_trade` / `t_delete_trade` 五个命令、`FundDetailTab::TAssistant` 枚举、`FundRow.drift_*` 字段与全部 `.t-*` 样式已删除；代码改动 15 个文件，+93 / −3062 行。
- 下线依据：15 只持仓、3.5–14 年全历史回测显示场外基金网格做T 的择时贡献在 ±0.2pp 以内；放宽过滤、动态档位、趋势自适应、并行多腿四种改进全部无效。
- **数据兼容**：`crates/core/src/t_assistant.rs` 保留 `TPlan` / `TCashEntry` / `TTrade` 三个结构与 `Board.t_plans` / `Board.t_trades` 字段，历史 `board.json` 仍可读写；`fund_detail_tab_order` 中的 `"t-assistant"` 由 `filter_map` 静默丢弃，不影响旧文件反序列化。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；三份更新清单均声明 `1.0.32`，线上 `latest` 指向 `v1.0.32`。
- macOS universal DMG SHA-256 `e20a42293aa3261b304e2a808731ed9e7cec222cff1725aa91b4bb26c1faf688`，16,491,229 字节，`hdiutil verify` 通过；DMG 内 App 为 `1.0.32`、`x86_64 arm64`、ad-hoc 签名、未公证，二进制 SHA-256 `43bd209224ccb2742f43df13c025c7db7a6c76977c223a6c5dc56e1a90c4c691`。
- macOS updater 归档 SHA-256 `e55a98cfeeee6638d802cad5ea70c46bb2d0ce208a1dae680e0855da52dc047b`，解压后 `Info.plist` 为 `1.0.32`；两个 `.sig` 的 trusted comment 均含 `version:1.0.32`（v1.0.1 踩过的坑，已规避）。
- Windows x64 NSIS SHA-256 `b1d3c307aa9f91747c5f7aa1d2f11c7b9f0b4fdb64c78aa75d06f2ae3bbd0bbd`，5,457,356 字节，未做 Authenticode 签名。
- 已用公开 DMG 覆盖安装 `/Applications/基金看板.app` 并启动（PID 25381），安装后二进制 SHA 与 DMG 内完全一致；`board.json` 正常读写，15 只持仓、`tTrades` 1 条记录保留。旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.prerelease-1.0.32.20261208-141907/基金看板.app`。
- 新增 `release-notes/v1.0.32.md` 与 `qa/2026-12-08-v1.0.32-release/verification.md`。README 与使用指南无需改动（v1.0.29 只同步了主题新闻口径，未写入成本管理）。
- 未覆盖：Apple 公证、Windows 真机安装、应用内「检查更新 → 下载 → 重启」全链路实测、详情页标签数的人工点验（`BASE_TABS` 代码层面已确认为 7 项）。

## 2026-12-08 v1.0.29 正式发布验收

- `v1.0.29` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.29>，Release ID `473176562`，发布时间为北京时间 2026-12-08 11:00:43。发布提交 `db867f4a98ecd857edb5e342a59da69a9bf10965`，annotated tag `v1.0.29` 指向同一提交，远端 `main` 已同步。
- 发布流水线 `47973600438` 的 meta、test-core、macOS bundle、Windows bundle、publish 五项全部成功；主分支构建 `47973584688` 成功。
- 本次是 `v1.0.22` 之后的第一次发版，累积内容：做T助手（成本管理：持有 vs 现金、加仓摊薄测算、网格计划与成交记录）、持仓列表「正漂移」列、详情页「主题新闻」标签、盘中估算两处修复（两路合成 + 中位数滤波、零变动占位记录识别）。`1.0.23`–`1.0.27` 只有本机构建、未提交未发版，本轮统一收敛到 `1.0.29`。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；三份更新清单均声明 `1.0.29`，线上 `latest` 指向 `v1.0.29`；`latest.json` 的 macOS 双平台签名与 `.sig` 一致，Windows 签名一致。
- macOS updater 归档内 `基金看板.app/Contents/Info.plist` 为 `1.0.29`，`x86_64 arm64`，`codesign --verify --deep --strict` 通过；签名 trusted comment 为 `timestamp:1796698818 file:基金看板.app.tar.gz version:1.0.29`。
- macOS universal DMG SHA-256 `a9d10e582db88b4ce460c8942cc6bef3dea8ee23c2da11078377311cb126944c`，16,616,310 字节，`hdiutil verify` 通过；DMG 内 App 为 `1.0.29`、`x86_64 arm64`、ad-hoc 签名、未公证。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.29.20261208-110213/基金看板.app`，启动后进程正常。
- macOS updater 归档 SHA-256 `f128809adc81a92698fb66fb2a2673d929cb81edcf1334591af7731af0f30b0d`，`latest.json` SHA-256 `b6f69721737c5934317b3aa454866660d946c60ca1d6e38351f05fa991eb6bd4`。
- Windows x64 NSIS SHA-256 `c2ad4cbe5341e06d630c250e16ea4ba78b2d129d9ecedd05e986815a30a150bc`，5,508,110 字节，未做 Authenticode 签名。
- 未覆盖：Apple 公证、Windows 真机安装与更新验证（本轮未启动虚拟机）、应用内「检查更新」到「下载安装重启」全链路真机实测。
- 发布准备阶段新增 `release-notes/v1.0.29.md`（覆盖 `v1.0.22` 之后全部用户可见变更），README 与使用指南已同步主题新闻和成本管理口径；`.gitignore` 新增 `.workbuddy/`，避免本地项目记录入库。

## 2026-12-07 基金详情新增主题新闻（未发版）

- 用户要求：基金详情页为主题基金新增主题新闻模块，按基金主题筛选内容，重点呈现可解释短期涨跌的消息面因素，展示标题、来源、发布时间、摘要和跳转链接，按时间倒序，包含无数据和加载失败提示；非主题基金不展示，样式与现有详情页一致。
- 新增 `funddesk-core::news`：主题白名单按基金名称匹配，命中即主题基金。债券、货币、理财、存单、短债、固收按类型直接排除；沪深300、中证A500、创业板、科创50、红利低波、红利机会、自由现金流等宽基与风格/策略指数不在白名单，不展示该模块。当前白名单 42 个主题（半导体、军工、医药、白酒、黄金、光伏、证券、互联网等），顺序即优先级。
- 资讯来自东财站内资讯搜索 JSONP（`/search/jsonp`，`cb=funddesk`），按时间排序请求 24 条，清洗 `<em>` 和 HTML 实体，本地按主题词复核标题+摘要后截取 12 条。影响标签按“政策 → 价格 → 业绩 → 资金 → 机构”取首个命中，仅作消息面归类，不判断利好利空。
- 数据源新增可选字段 `eastmoney.searchNews`，默认 `https://search-api-web.eastmoney.com`；`missing_required` 不校验该字段，旧配置和空值都会回退内置地址，不阻塞启动。
- `FundDetailView` 新增 `theme`；新增命令 `fund_theme_news(code, force)`，按主题关键词缓存 10 分钟，刷新失败回退缓存并向界面返回 `refreshFailed`。
- 前端：`DETAIL_TITLES.news = 主题新闻`；`FundDetailTab` 新增 `news`（默认追加到标签顺序末尾，旧排序自动补齐）；`availableTabs` 仅在 `detail.theme` 存在时显示该标签；新增 `src/ThemeNews.tsx` 面板，含标题/摘要两行截断、来源、时间、影响标签、原文外链、波动提示和加载/空/失败状态。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（130 通过、5 项按配置忽略）、`pnpm build` 通过；联网 `live_theme_news` 通过。界面三态和深色截图在 `qa/2026-12-07-theme-news/`。
- 未覆盖：本机已运行 1.0.22 安装版，单实例插件会把开发版转发到该实例，本轮未关闭用户实例，真实窗口内的标签点击流程未复测；系统浏览器打开原文未实测。
- 口径提醒：红利低波、红利机会、自由现金流等风格/策略指数不算主题基金。如后续要求覆盖，需要在 `news.rs` 白名单新增主题，并确认关键词不会把宽基误判为主题。
- 已按要求覆盖安装（2026-12-07 14:38）：构建 universal `.app`（1.0.22、ad-hoc），旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.theme-news.20261207-143754/基金看板.app`；新二进制 SHA-256 `97c77ae89c35f34d0e220e793500406851d698e69faa7352e105e7492bad1de6`，包内已含 `fund_theme_news` 命令，`codesign --verify` 通过，已启动并正常加载看板。ju 明确要求：以后每次改完都要构建并覆盖安装，不能只交源码。

## 2026-12-06 v1.0.22 正式发布验收

- `v1.0.22` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.22>，Release ID `471053367`，发布时间为北京时间 2026-12-06 17:26:14。发布提交 `7dff83ebbde91f3814e276562e0053e5142e0ae1`，annotated tag `v1.0.22` 指向同一提交，远端 `main` 已同步。
- 发布流水线 `47632443254` 的 meta、test-core、macOS bundle、Windows bundle 和 publish 五项全部成功；主分支构建 `47632438268` 成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；三份更新清单均声明 1.0.22，线上 `latest` 指向 v1.0.22。macOS updater 归档和 Windows 安装包的 minisign 文件签名、comment 签名及 trusted comment 均验证通过。
- macOS universal DMG SHA-256 `36a4faa24d40f07591fc477deb082d37f2ad326cad44aca7a6b136c6be375d96`，`hdiutil verify` 通过；公开 App 为 1.0.22、`x86_64 arm64`、ad-hoc 签名、未公证，许可资源随包。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.22.20261206-172728/基金看板.app`。
- macOS 公开安装版实测：设置/关于显示 `基金看板 1.0.22`，检查更新为「已是最新版本。」；隔离 3 只虚构红利基金实际生成 4 张指数海报、3 张温度卡封面和 1 个 15.000 秒合集 MP4，全部导出文件名扫描和 4 张海报/3 张封面/视频 1/7/13 秒帧 OCR 均未出现 7 个测试代码。验收后恢复常规数据目录启动。
- Windows x64 NSIS SHA-256 `0b57c1425a2df45b45354484bc5c546191f248d3e8b262808f17ed7c2b47e4f7`，5,406,221 字节，ProductVersion / FileVersion 1.0.22、`NotSigned`。安装后 `funddesk.exe` 为 1.0.22、PE machine `0x8664`、17,631,744 字节、`NotSigned`。
- Windows 公开包在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装：设置/关于显示 1.0.22，检查更新为「已是最新版本。」；实际生成 3 张温度卡封面、1 个 15 秒合集 MP4 和 4 张指数海报，文件名扫描、Apple Vision OCR 和目视复核均无代码。测试实例退出、计划任务注销、环境变量清理、常规安装版重启后 VM 已挂起。
- 发布验收证据在 `qa/2026-12-06-v1.0.22-release/`，汇总见 `verification.md`；Windows 细节见 `windows-public-verification.md`。
- 未覆盖：Apple 公证、Windows 原生 x64 硬件（仅 ARM64 VM 的 x64 仿真）、Windows Authenticode、深色模式和窄窗口像素级检查。

## 2026-12-06 v1.0.22 红利导出移除基金代码

- 用户要求：红利基金导出的海报、视频等不要出现基金代码。现应用内列表和选择器仍保留代码，便于识别；代码只用于内部请求、去重和校验，不进入导出画面或文件名。
- 红利指数海报移除画面中的指数代码，文件名由「红利指数估值_指数名称_代码_日期.png」改为「红利指数估值_指数名称_日期.png」。四指数批量目录仍为 `红利指数估值_四指数_日期_随机后缀`。
- 温度卡封面和视频移除画面中的基金代码，「说明」文本也不再拼接代码。单只与批量文件名改为「红利定投温度_基金名称_净值日」；批量合集视频继续使用「红利定投温度_合集_N只_日期」。
- `write_temperature_assets` / `write_temperature_video` 的入参新增 `name`，Rust 侧清洗 Windows/macOS 非法文件名字符，并用 `_2`、`_3` 等后缀处理同名文件，避免覆盖且不回退到基金代码。代码仍在 payload 中用于原有 6 位校验和重复基金校验，但不会写出。
- README、使用指南中的文件名规则和行为边界已同步。行为先用 `1.0.21` 本地包完成双端实测；发布准备阶段已把 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`Cargo.lock`、使用指南、移动端方案、移动端开发计划和移动端原型统一到 `1.0.22`，并新增 `release-notes/v1.0.22.md`。
- `1.0.22` 发布前验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（119 通过、4 项按配置忽略）、`pnpm build` 和 `git diff --check` 通过。
- macOS universal 发布前本地包：`release/FundDesk-1.0.22-macOS-universal.dmg`，SHA-256 `bfaace5bc0d47a220d182c46b6fefbfed01cda5154721aaeb177100cb549d85f`；App 为 `1.0.22`、`x86_64 arm64`、ad-hoc 签名、未公证，`hdiutil verify` 通过。已从 DMG 覆盖安装 `/Applications/基金看板.app`，旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.prerelease-1.0.22.20261206-171800/基金看板.app`。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（119 通过、4 项按配置忽略）、`pnpm build` 和 `git diff --check` 通过。新增回归覆盖海报/温度卡文件名不含代码、单只 PNG + MP4 命名、同名封面自动追加序号。
- macOS universal 本地包：`release/FundDesk-1.0.21-local-red-export-privacy-macOS-universal.dmg`，SHA-256 `8051836859f16407b28d9a99091846fa879afbf190329aeebc60de84c72777f0`；App 为 `1.0.21`、`x86_64 arm64`、ad-hoc 签名、未公证，`hdiutil verify` 通过。已从 DMG 覆盖安装 `/Applications/基金看板.app`，旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.red-export-privacy.20261206-165719/基金看板.app`。
- macOS 隔离实测使用 3 只虚构红利基金（`999101`–`999103`），历史净值截至 `2026-12-02`，实际生成：
  - 4 张 1080×1920 红利指数海报，文件名和画面均无指数代码；
  - 3 张 1080×1920 批量封面，文件名和画面均无基金代码；
  - 1 个 15.000 秒合集 MP4，1080×1920、24 fps、无音轨，抽帧为 A/B/C 且无基金代码；
  - 单只导出 1 张 PNG + 1 个 5.000 秒 MP4，文件名和画面均无基金代码。
- macOS 对全部导出文件名搜索 7 个测试代码无命中；用 Tesseract 对 4 张海报、3 张封面、合集 1/7/13 秒帧和单只视频 2 秒帧做 OCR，也未检出。证据在 `qa/2026-12-06-red-export-privacy/`，说明见 `verification.md`。
- Windows x64 NSIS 本地包：`release/FundDesk-1.0.21-local-red-export-privacy-Windows-x64-setup.exe`，5,388,597 字节，SHA-256 `59d03517a1e94341669cb312f6797ea62a7dc450af676961c08ed4679d99eeee`；ProductVersion / FileVersion 为 `1.0.21`、`NotSigned`。安装后 `funddesk.exe` 为 `1.0.21`、PE machine `0x8664`、17,515,008 字节、`NotSigned`。
- Windows 在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装并实测：4 张指数海报、3 张批量封面、1 个 15 秒合集 MP4 全部使用名称 + 日期命名，文件名和画面均无代码。全部文件名扫描和 Apple Vision OCR 均未命中 7 个测试代码；测试实例退出、计划任务注销、测试环境变量清理、常规安装版重启后 VM 已挂起。详见 `qa/2026-12-06-red-export-privacy/windows-verification.md`。
- 未覆盖：Apple 公证；Windows 原生 x64 硬件（仅 ARM64 VM 的 x64 仿真）；Windows Authenticode；深色模式、窄窗口和系统缩放大比例下的像素级检查。
- 风险：同名基金现在按导出顺序追加序号，文件名不再携带代码，跨批次识别主要依赖基金名称和净值日；如后续数据源出现包含路径非法字符的名称，后端会替换为下划线，清洗后仍可能产生同名并追加序号。

## 2026-12-03 v1.0.21 正式发布验收

- `v1.0.21` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.21>，Release ID `467573969`，发布时间为北京时间 2026-12-03 18:26。发布提交 `72c242f9ef1cef097a7d9783384a2ce578118fbf`，annotated tag `v1.0.21` 指向同一提交，远端 `main` 已同步。
- 发布流程 `47083745463` 的 meta、test-core、macOS bundle、Windows bundle 和 publish 五项全部成功；主分支构建 `47083733097` 成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；3 份更新清单均声明 1.0.21，线上 `latest` 指向 v1.0.21。macOS updater 归档和 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过。
- macOS universal DMG SHA-256 `c15a47cc4d0dea06f763398f700555d91674255afa42b35203507e7602a5c608`，`hdiutil verify` 通过；公开 App 为 1.0.21、`x86_64 arm64`、ad-hoc 签名，许可资源随包。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.21.20261203-182901`。
- macOS 公开安装版用隔离的 3 只虚构红利基金实测：三行均显示 `2026-12-02（待 12-03）`，`批量导出封面（3 只）` 可用，实际生成 3 张 1080×1920 PNG，完成提示为 `已导出 3 只基金的封面（净值日 2026-12-02）`；设置/关于显示 1.0.21，检查更新为「已是最新版本」。验收后已恢复常规数据目录启动。证据在 `qa/2026-12-03-temperature-export/macos-public-*`。
- Windows x64 NSIS SHA-256 `c8ed9a297dc9c8054088a9a88f26bac372ec0bd8b863dbba6f46da0a781e6f78`，安装器与程序均为 `NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装公开包，安装后的 `funddesk.exe` 为 1.0.21、PE machine `0x8664`。
- Windows 公开包用同一组隔离数据实测：三行均显示 `2026-12-02（待 12-03）`，按钮 `批量导出封面（3 只）` 可用，实际生成 1 个批次目录、3 张 1080×1920 PNG；设置/关于显示 1.0.21，检查更新为「已是最新版本」。验收后已恢复常规安装版并挂起 VM。证据在 `qa/2026-12-03-temperature-export/windows-public-verification.md`。
- 未覆盖：Windows 原生 x64 硬件（仅 Parallels Windows 10 ARM 的 x64 仿真）、Apple 公证、深色模式和窄窗口像素级检查。

## 2026-12-03 温度卡按最新可得净值导出（v1.0.21 发布准备）

- 用户反馈：当天净值尚未发布时，`批量导出封面` 显示 `0/0` 并禁用，按钮失去意义；要求允许导出并写清按哪天的估值。现批量封面改为导出所有已勾选且已有温度读数的基金，使用各基金最新可得净值，不再等待当天净值。
- `src/TemperatureCard.tsx` 统一用 `exportTargets` 作为封面和视频的导出集合；列表状态显示实际净值日，例如 `4° · 2026-12-02（待 12-03）`；选择区显示 `已选 3 只 · 净值日 2026-12-02`；按钮改为 `批量导出封面（3 只）`；说明和完成提示都带实际净值日。多只基金净值日不一致时显示最早至最晚日期范围。
- 发布准备：版本统一为 `1.0.21`（`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`Cargo.lock`），新增 `release-notes/v1.0.21.md`；README、使用指南、移动端方案、移动端开发计划和移动端原型版本基线已同步到 1.0.21。
- 验证：`pnpm build`、`cargo fmt --all -- --check`、`cargo test --workspace --locked`（119 通过、4 项按配置忽略）和 `git diff --check` 通过。
- macOS universal 本地包：`release/FundDesk-1.0.21-local-temperature-export-macOS-universal.dmg`，SHA-256 `969e2f9c2a50117da6b3b47c8dc923313800f73b3b8ddc7a8688ef3f71c0327d`；App 为 1.0.21、`x86_64 arm64`、ad-hoc 签名有效、未公证。已覆盖安装 `/Applications/基金看板.app`，旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.temp-export.20261203-174557`。
- macOS 安装版用隔离的 3 只虚构红利基金实测：历史净值截至 2026-12-02、当天为 2026-12-03 时，按钮 `批量导出封面（3 只）` 可用；实际导出 3 张 1080×1920 PNG，文件名和卡片均标明 `2026-12-02`；完成提示为 `已导出 3 只基金的封面（净值日 2026-12-02）`。设置/关于显示 1.0.21，验收后已恢复常规数据目录启动。证据在 `qa/2026-12-03-temperature-export/`。
- Windows x64 NSIS 本地包：`release/FundDesk-1.0.21-local-temperature-export-Windows-x64-setup.exe`，SHA-256 `1dbf82fb9b832e678c96b54022ea616d3f427598789d9d295ab3e418a4abcf63`，ProductVersion 1.0.21、`NotSigned`。安装器外层为 NSIS 32 位存根（PE `0x014c`），安装后的 `funddesk.exe` 为 1.0.21、PE machine `0x8664`、`NotSigned`。
- Windows 在 Parallels Windows 10 ARM 的 x64 仿真中用隔离数据实测相同场景：三行均显示 `2026-12-02（待 12-03）`，`批量导出封面（3 只）` 启用，实际生成 1 个批次目录、3 张 1080×1920 PNG，完成提示为 `已导出 3 只基金的封面（净值日 2026-12-02）`；设置/关于显示 1.0.21。验收后恢复常规安装版并挂起 VM。证据在 `qa/2026-12-03-temperature-export/windows-verification.md`。
- 未覆盖：Apple 公证；Windows 原生 x64 硬件（仅 Parallels Windows 10 ARM 的 x64 仿真）；深色模式和窄窗口像素级检查。公开包已由 `v1.0.21` 标签流程重建并完成双端安装验证，见上节。

## 2026-12-03 v1.0.20 正式发布验收

- `v1.0.20` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.20>，Release ID `467396018`，发布时间为北京时间 2026-12-03 15:38。发布提交 `0e275b58a9827701216900e5f7bd9527eb469754`，annotated tag `v1.0.20` 指向同一提交，远端 `main` 已同步。
- 发布流程 `47058299653` 的 meta、test-core、macOS bundle、Windows bundle 和 publish 五项全部成功；公开地址为 <https://github.com/JazZ301/FundDesk/actions/runs/47058299653>。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；3 份更新清单均声明 1.0.20，线上 `latest` 指向 v1.0.20。macOS updater 归档和 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过。
- macOS universal DMG SHA-256 `325e8cfa089b7a41c8e8fa7df386969c0d7d839f33d803c1b7197964da5c8244`，`hdiutil verify` 通过；公开 App 为 1.0.20、`x86_64 arm64`、ad-hoc 签名，许可资源随包。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.20.20261203-153928`。
- macOS 公开安装版实测：红利观察四指数、RSI 横评列、RSI KPI、走势、40/70 标记、年度刻度和回测摘要正常，图表按容器宽度铺满；设置页显示 1.0.20，检查更新为“已是最新版本”。
- Windows x64 NSIS SHA-256 `dc9379c62ba7355b77a27c091f0b8c54a18d09567ef7cf9b88f74721fcb08961`，安装器与程序均为 `NotSigned`。在 Windows 虚拟机内从 GitHub 公开地址重新下载，哈希与发布清单一致；覆盖安装后 `funddesk.exe` 为 17,508,864 字节、x86_64、1.0.20。
- Windows 公开包在 Parallels Windows 10 ARM 的 x64 仿真中实测：红利观察横评 RSI 列为 47* / 54* / 54* / 57*，H30269 详情显示 54.1、中性区、RSI 走势、40/70 标记、2019–2026 年度刻度和回测 7.6% vs 5.9%、-16.9% vs -23.0%、2 轮；设置页显示 1.0.20，检查更新为“已是最新版本”。截图见 `qa/2026-12-03-red-index-rsi/windows-public-rsi.png` 和 `windows-public-update.png`。
- 未覆盖：Windows 原生 x64 硬件（仅 ARM 虚拟机 x64 仿真）、Apple 公证、公开包深色模式和窄窗口像素级检查。

## 2026-12-03 红利指数周线 RSI 观察（v1.0.20 发布准备）

- 发布准备：版本统一为 1.0.20（`package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`Cargo.lock`），新增 `release-notes/v1.0.20.md`；README、使用指南、数据源说明和移动端基线已同步。以下为本地验收包，公开包由 `v1.0.20` 标签流程重建，发布后补充公开资产哈希。
- 「红利观察」四指数新增周线 RSI(14)：横评表增加 RSI 列，详情增加当前值、40 附近布局参考区、70 附近止盈参考区、2019 年以来 RSI 走势、布局/止盈标记、最近信号和回测摘要。基金详情「观察数据」的紧凑面板同步显示 RSI 卡和走势，不显示回测摘要。
- RSI 口径固定为 Wilder RSI(14)，按中证指数 `index-perf` 的完整日线收盘价聚合为 ISO 周线；本周未走完时显示带 `*` 的暂定值，信号和回测只使用完整周线。40/70 为观察阈值，不构成买卖建议。
- 回测从 2019-01-02 起，周线收盘产生布局/止盈信号，下一个交易日收盘模拟成交；收益按价格指数计算，不含分红、费用和税费。摘要显示策略年化、躺平年化、最大回撤、已平仓轮次、胜率和持仓时间。
- 修复数据缺口：`fetch_perf` 现在同时保留完整收盘价序列，缺少 PE 的交易日不再从 RSI/价格序列中消失；930955 的 2014–2017 缺口和 931446 的 2014–2020 缺口不再影响周线 RSI。原估值序列继续按有 PE 的交易日计算，10 年分位起算说明保持不变。
- 新增 `RedIndexRsiPoint`、`RedIndexRsiSignal`、`RedIndexRsiBacktest`；`RedIndexValuation` 增加 `rsi`、`rsiAsOf`、`rsiZone`、`rsiProvisional`、`rsiHistory`、`rsiSignals`、`rsiBacktest`，均带 serde 默认值，旧缓存可解码。
- 旧版 6 小时缓存不含 RSI 时不会直接命中；会先联网刷新一次，刷新失败仍回退旧缓存并在面板显示警告。
- RSI 走势图和股债利差走势图改为按容器实际宽度生成 viewBox，宽度 100%，去掉两侧留白；文字和标记不再被横向拉伸。
- RSI 走势图和股债利差走势图补充年度刻度、刻度线和纵向参考线；全页和基金详情紧凑面板使用同一组件。
- 验证：`cargo fmt --all -- --check`、`cargo test -p funddesk-core red_index --lib`（7 项通过）、联网 `live_red_index_valuation`、`pnpm build` 和 `cargo check -p funddesk --features funddesk/custom-protocol` 通过。联网结果：四只指数完整周线 RSI 为 47.8 / 56.5 / 54.8 / 59.7，均为中性区；暂定周值为 47.0 / 54.1 / 54.1 / 57.3。H30269 回测为策略 7.6% vs 躺平 5.9%，最大回撤 -16.9% vs -23.0%，已平仓 2 轮、当前持有。
- 隔离演示数据下已在 macOS 开发版 1160×810 和 980×700 窗口检查布局；RSI 卡、横评列、走势、回测摘要和紧凑基金详情均正常，图表占满容器宽度。
- macOS universal DMG：`release/FundDesk-1.0.20-macOS-universal.dmg`，SHA-256 `b29fc5f5a4887cb75bbe57facf9fa708e9eb54c36d39f7dca6362bade885843c`，`hdiutil verify` 通过；App 为 1.0.20、`x86_64 arm64`、ad-hoc 签名有效。已从 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.rsi-ticks.20261203-151434`。
- macOS 安装版用隔离虚构持仓实测：1160×810 和 980×700 下 RSI 横评列、RSI KPI、走势、40/70 标记、年度刻度、最近信号和回测摘要均显示；走势图按容器宽度铺满，无左右留白。基金详情「观察数据」紧凑面板也显示 RSI 卡、年度刻度与走势。设置页显示 1.0.20，检查更新为「已是最新版本」。
- 升级兼容实测：把 v1.0.19 的四指数缓存原样复制到隔离目录（无 RSI 字段），打开红利观察后缓存被重写为含 RSI 的新数据，界面正常显示 RSI；说明旧缓存不会阻塞新功能，刷新失败仍有旧值回退。
- Windows x64 NSIS：`release/FundDesk-1.0.20-local-rsi-Windows-x64-setup.exe`，5,385,718 字节，SHA-256 `a1e311e1fc39ed5a8238bd41aa6fbce35105a01988a80e9dab32cefef218c5cb`。NSIS 安装器为 x86 引导程序、ProductVersion 1.0.20、`NotSigned`；安装后的 `funddesk.exe` 为 17,508,864 字节、x86_64、1.0.20、`NotSigned`。
- Windows 在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装，用隔离演示数据实测：红利观察横评 RSI 列为 47* / 54* / 54* / 57*，H30269 详情显示 54.1、中性区、RSI 走势、40/70 标记、年度刻度和回测 7.6% vs 5.9%、-16.9% vs -23.0%、2 轮；图表铺满卡片宽度。截图见 `qa/2026-12-03-red-index-rsi/windows-rsi-1160.png`。验收后已重启常规安装版并挂起虚拟机。
- Windows 构建环境发现当前 `cmd copy` 会把未签名 exe 截断成 2,582 字节；本次用 PowerShell `Copy-Item` 取得完整安装包，`scripts/build-win-x64.bat` 已改为 PowerShell 复制，避免后续产出损坏的 NSIS。
- 未覆盖：Windows 原生 x64 硬件（仅 ARM 虚拟机 x64 仿真）、Apple 公证、深色模式和窄窗口像素级检查；公开包由 `v1.0.20` 标签流程重建，发布后补充公开资产复核结果。
- 风险：RSI 是滞后指标，40/70 阈值在震荡市会反复；2019 年以来只有 2–4 个已平仓轮次，统计样本小；回测为价格指数口径，未计分红、费用、税费和跟踪误差；不同数据源的周切分和 RSI 初始化可能带来小数点差异。

## 2026-12-03 v1.0.19 正式发布验收

- `v1.0.19` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.19>，Release ID `466607694`，发布时间为北京时间 2026-12-03 00:40。发布提交 `7b067f0da889940ce58f1e5fb1e8eb2f38df5561`，annotated tag `v1.0.19` 指向同一提交，远端 `main` 已同步。
- 发布流程 `46926549818` 的 meta、test-core、macOS bundle、Windows bundle 和 publish 五项全部成功；主分支构建 `46926530136` 的 test-core 与双端 bundle 全部成功。
- 下载 9 个公开资产，`SHA256SUMS.txt` 中 8 项全部匹配；3 份更新清单均声明 1.0.19，线上 `latest` 指向 v1.0.19。macOS updater 归档和 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过。
- macOS universal DMG SHA-256 `23a63e436a5a984f2dca020c59eddd6990d2d24644532ab7dadd4ef1ebedce32`，`hdiutil verify` 通过；App 为 1.0.19、`x86_64 arm64`、ad-hoc 签名，许可资源随包。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，旧安装备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.public-1.0.18.20261203-004130`。
- macOS 公开包用隔离虚构持仓实测：三只红利基金复选正常，默认每页 5 秒、3 页 15 秒；改为 6 秒后生成 3 张 1080×1920 PNG 和 1 个 18.000 秒合并 MP4，抽帧顺序、同一批次目录和“打开文件夹”均通过；菜单栏点击可收起和恢复主窗口；设置显示 1.0.19，检查更新为“已是最新版本”。验收后恢复常规数据实例。
- Windows x64 NSIS SHA-256 `16ca330478601da2dc6b9754017afb8a69abdd4af4f544b4b7fd6e3c02af76ca`，安装器与程序均为 `NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中安装公开包，程序版本 1.0.19、PE machine `0x8664`、许可资源齐全；实测取消一只后导出 2 张封面、打开资源管理器、全选后以 6 秒生成 3 张 PNG + 1 个 18.000 秒合并 MP4，设置页检查更新为“已是最新版本”。验收后已重启常规安装版。
- 发布验收记录在 `qa/2026-12-03-v1.0.19-release/verification.md`，包含双端截图、导出的封面/视频、三帧联系图和菜单栏切换 trace。
- 未覆盖：Windows 原生 x64 硬件（仅 ARM 虚拟机 x64 仿真）、Apple 公证、深色模式和窄窗口像素级检查。

## 2026-12-03 v1.0.19 发布准备

- `v1.0.19` 汇总温度卡多选导出、单批次目录与「打开文件夹」、多只基金合并为一个 MP4、每页默认 5 秒且可调 1–60 秒，以及 macOS 菜单栏点击切换主窗口。
- 版本已统一为 1.0.19：`package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 和 `Cargo.lock` 中的 `funddesk` 包一致；新增 `release-notes/v1.0.19.md`。
- README、使用指南和移动端基线已同步到 1.0.19；使用指南中的 macOS/Windows 安装包校验文件名已更新，并移除温度卡功能的“本地开发版”边界。
- 发布前验证：`cargo fmt --all -- --check` 通过；`cargo test --workspace --locked` 为 114 通过、4 项按配置忽略；`pnpm build` 通过，仅保留已知的 Vite 大包警告；`git diff --check` 通过。
- 公开标签流程和双端公开安装包实机验收已完成，详细结果见上节。

## 2026-12-02 温度卡多选、单视频合并与页时长

- 用户反馈批量封面会为每只基金各建一个文件夹，且无法选择导出对象。现「批量生成温度卡」增加「导出基金」复选列表，默认勾选全部可计算温度的基金，可逐只勾选、全选或清空；「预览基金」仍单独用于切换左侧卡片。
- 用户随后明确要求视频不能按基金分别生成，而是合成为一个文件；又指出每页节奏应在开发前先确认。现「批量导出封面」仍只处理已勾选且最新净值已到齐的基金；下方「导出」先保存每只基金的封面 PNG，再把全部勾选且已有温度的基金按列表顺序合成一个无字幕 MP4。
- 视频导出新增「每页显示」秒数输入，默认 5 秒，允许 1–60 秒整数；总时长为所选时长 × 勾选基金数量。单只基金视频也使用同一设置。
- 两次操作都在用户选择的父目录下新建唯一的 `红利定投温度_YYYY-MM-DD_HHMMSS` 批次目录。多只基金的视频命名为 `红利定投温度_合集_N只_日期.mp4`；只选 1 只时沿用单基金命名。
- 后端新增 `create_temperature_export_folder`、`write_temperature_video` 和 `open_temperature_folder`。目录创建使用原子 `create_dir` 并在同一秒重名时追加序号；`write_temperature_assets` 写入已有批次目录并返回实际文件路径；`write_temperature_video` 校验每张 1080×1920 PNG 与 1–60 秒时长，在同一个 H.264 编码流中按场景强制关键帧后顺序写入。导出成功后显示「打开文件夹」。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（114 通过、4 项按配置忽略）、`pnpm build` 和 `git diff --check` 通过。新增回归覆盖多张卡片连续编码、场景边界关键帧、时长上下限、双卡 8 秒视频和合集命名。
- 前端 Mock 回归使用 5 只虚构基金验证：默认每页 5 秒；取消 1 只后仅导出 2 张封面；清空后按钮禁用；改为 6 秒后全选，写 4 张封面并只调用一次合并视频接口，生成 24 秒视频任务。
- macOS universal 安装版用 3 只虚构红利基金实测：弹窗默认显示每页 5 秒、共 15 秒；改为 6 秒后总时长变为 18 秒。导出仅生成 3 张 1080×1920 PNG 和 1 个 `红利定投温度_合集_3只_2026-12-02.mp4`；视频为 1080×1920、24 fps、18.000 秒、无音轨。抽取 1/7/13 秒画面依次显示 A/B/C；「打开文件夹」实际打开 Finder 到该目录。
- macOS 本地包：`release/FundDesk-1.0.18-local-temperature-duration-macOS-universal.dmg`，SHA-256 `f6cf0b911a095cc2167b87171fa30d6974a7726d2c4ea664b0a3c7b59dd30c8a`，universal、ad-hoc 签名、未公证。已覆盖安装 `/Applications/基金看板.app`，旧版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.temperature-duration.20261203-001645`。
- Windows x64 NSIS：`release/FundDesk-1.0.18-local-temperature-duration-Windows-x64-setup.exe`，SHA-256 `150ae39f715663e356881d98ea2c47ee8362db18f8c38158fa6697e6efb93c98`，安装器 `NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中静默覆盖安装，安装后 `funddesk.exe` 版本 1.0.18、PE machine `0x8664`；UI Automation 实测默认每页 5 秒，全选后仅生成 3 张封面 + 1 个 15 秒 MP4，且「打开文件夹」打开资源管理器到对应批次目录。
- README 和使用指南已写明支持复选、同一目录、单视频合并、每页默认 5 秒可调 1–60 秒和「打开文件夹」。公开 `v1.0.18` 不含本次改动；这些改动已随 `v1.0.19` 正式发布。
- 未覆盖：Windows 原生 x64 硬件（仅 ARM 虚拟机 x64 仿真）、Apple 公证、窄窗口像素级检查。

## 2026-12-02 菜单栏点击切换主窗口

- 用户反馈点击菜单栏上证报价后，主窗口仍占着前台。原因是左侧点击托盘图标一直调用 `show_main`，即使窗口已经在前台也只会再次聚焦。
- macOS 托盘左键改为切换：主窗口可见且为当前焦点窗口时，保存窗口状态、隐藏窗口并调用 `app.hide()` 释放焦点；窗口已隐藏，或可见但已退到其他应用后面时，仍调用 `show_main` 打开并聚焦。托盘菜单「打开看板」、Dock/LaunchServices 重新打开仍只显示窗口，不参与收起逻辑。
- 验证：安装本地 universal 构建后，用真实鼠标点击菜单栏「上证」区域：前台窗口时窗口数 1 → 0、`frontmost=false`；再次点击 0 → 1 并聚焦；Chrome 在前台、基金看板窗口可见但失焦时点击，记录 `focused=false` 后正常聚焦；隐藏后 `open` 应用可恢复；窗口关闭按钮仍隐藏主窗口并保留菜单栏。
- 本地安装包：`release/FundDesk-1.0.18-local-menu-toggle-macOS-universal.dmg`，SHA-256 `e4099c77bbcc05f57cb63ea0f65951dcf7ab38233cd2d674241bbd698a62f67a`，universal、ad-hoc 签名、未公证。
- 使用指南和 README 已说明菜单栏点击为切换显示。公开 `v1.0.18` 尚未包含该修复，现已随 `v1.0.19` 正式发布。

## 2026-12-02 v1.0.18 发布准备与本地验收

- `v1.0.18` 汇总两组已完成的开发功能：红利观察四指数估值与海报导出；红利观察行菜单定投温度卡、批量封面与单只 PNG + 15 秒无声 MP4。
- 版本已统一为 1.0.18；新增 `release-notes/v1.0.18.md`，README、使用指南和数据说明移除“开发版”边界，移动端方案与设计稿基线同步到 1.0.18。
- 新增 `THIRD_PARTY_NOTICES.md` 中的 OpenH264 BSD-2-Clause 全文和 H.264 专利许可边界；`LICENSE` 与 `THIRD_PARTY_NOTICES.md` 通过 Tauri resources 随 macOS/Windows 安装包分发。免责声明页也显示许可入口。
- OpenH264 仍以默认 `source` 特性编译进应用，不下载 Cisco 二进制。Cisco 的专利池费用承担不覆盖从源码构建并随应用分发的副本；公开发布沿用“本机编码 + BSD 声明 + 专利风险提示”的边界，未改为运行时加载 Cisco 二进制。
- 验证：`cargo fmt --all -- --check`、`cargo test --workspace --locked`（109 通过、3 项按配置忽略）、`pnpm build` 和 `git diff --check` 通过；`live_red_index_valuation` 联网测试通过。
- macOS universal DMG：`release/FundDesk-1.0.18-macOS-universal.dmg`，SHA-256 `d0f6f89b87dbf08e52df43fb6e77ec40a16fd58ad69bcd111eb14d1507209fa7`。App 为 `x86_64 arm64`、ad-hoc 签名、未公证，安装后版本 1.0.18。DMG 已覆盖安装到 `/Applications/基金看板.app`，上一版备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.release-1.0.17.20261202-121839`。
- macOS 隔离验收：红利观察面板显示四指数 57.8 / 69.9 / 69.9 / 75.5；H30269 为 PE 8.75、PB 0.93、股息率 4.50%、利差 9.87pp、PE 1/5/10 年分位 95.9/99.2/79.3%；930955 和 931446 的 PB 显示「—」。批量导出实际生成 4 张 1080×1920 PNG。基金详情自动匹配 090010 → 000922，并可在四指数间切换。
- 温度卡：090010 为 66°、常规观察；008163 为 91°、暂停定投。单只导出实际生成 1080×1920 PNG 和 H.264 MP4，视频为 1080×1920、24 fps、15.000 秒、仅视频流。证据在 `qa/2026-12-02-v1.0.18-release/`。
- Windows x64 NSIS 本地包：`release/FundDesk-1.0.18-local-Windows-x64-setup.exe`，SHA-256 `ace36eb53d08c0f78526be56f6a20cd03517605f8169bfd162df6e9d749cddfd`，产品版本 1.0.18、PE machine `0x8664`、`NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装，确认安装目录含 `THIRD_PARTY_NOTICES.md` 和 `LICENSE`；红利指数四指数值、温度卡 66°、版本与更新状态、免责声明均通过。该本地包未带 updater 签名，公开包由标签流程重建。
- macOS 27.2 SDK 构建保留 `CARGO_PROFILE_RELEASE_STRIP=none` 默认值，避免 Rust proc-macro 元数据被剥离。
- `v1.0.18` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.18>，Release ID `465826396`，发布时间为北京时间 2026-12-02 12:45。发布提交 `143303a5793b9ada6b045534e4f003f1280ea333`，标签 `v1.0.18` 指向同一提交，远端 `main` 已同步。
- 发布流程 `46810428768` 的 meta、test-core、macOS bundle、Windows bundle 和 publish 五项全部成功；主分支构建流程 `46810421827` 的测试及双端 bundle 全部成功。
- 下载 9 个公开资产，8 项 SHA-256 全部匹配；3 份更新清单均声明 1.0.18，线上 `latest` 指向 v1.0.18。macOS updater 归档和 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过；macOS 归档版本为 1.0.18，DMG `hdiutil verify` 通过。
- macOS universal DMG SHA-256 `9a1773c3cc45724334b60f81f23dbcb98d08adb0c8a82698e3d02df100ab95b4`。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，确认版本 1.0.18、`x86_64 arm64` 双架构、ad-hoc 签名有效，资源目录含许可文件。包未经过 Apple 公证；本地 1.0.18 构建备份在 `~/Library/Application Support/FundDeskDesktop/app-backup.local-1.0.18.20261202-125234`。
- Windows x64 NSIS SHA-256 `f53dd114c1062c9baf31522bb08ef437b94020f5adf6fa3a266556e871ff11fe`。已在 Parallels Windows 10 ARM 的 x64 仿真环境安装公开包，确认产品版本 1.0.18、PE machine `0x8664`、Authenticode `NotSigned`，安装目录含 `THIRD_PARTY_NOTICES.md` 和 `LICENSE`。红利指数四指数值、温度卡、版本、检查更新和免责声明均通过；截图在 `qa/2026-12-02-v1.0.18-release/windows-public/`。
- macOS 公开包沿用此前本地安装版的同版本内容；本地安装版已实测红利指数、海报导出、温度卡 PNG + MP4、基金详情联动和检查更新。Windows 公开包已完整重跑同一组界面检查。两端 GUI 验收均使用虚构持仓，结束后恢复常规数据目录/安装版。
- 未覆盖：macOS 公开 DMG 的二次 GUI 重跑（版本、架构、签名和资源已核对，功能与本地 1.0.18 构建同源）；深色模式和窄窗口像素级检查；H.264 专利许可仍沿用“本机源码编码 + BSD 声明 + 风险提示”的边界，未取得专利池许可。

## 2026-12-01 红利指数估值观察

- 「红利观察」分组页新增四只红利指数横评：中证红利 `000922`、红利低波 `H30269`、红利低波 100 `930955`、东证红利低波 `931446`。基金详情「观察数据」同步显示名称匹配的指数详情，并提供四指数切换。
- 为保持分组页与其他页面一致，分组页的「红利指数估值」放在基金列表之后、页脚之前；概览、市场指数条和基金列表的顺序不再改变。
- 「红利指数估值」标题旁新增「导出全部海报」，一次把四只红利指数各导出为 1080×1920 PNG，统一写入新建的日期目录。海报由前端 Canvas 逐只绘制，包含温度、五项核心估值、PE/股债利差分位、52 周位置、利差走势和四指数温度；Rust 校验尺寸、中文文件名和重复代码后批量落盘，缺少 PB 或短历史时保留说明。
- 指标口径：中证指数官方 `index-perf` 提供收盘、涨跌幅和滚动 PE；官方 `indicator.xls` 提供 D/P1 股息率；中债 10 年期国债收益率用于计算 `100/PE - 10Y` 股债利差。PE 与利差按 1/5/10 年计算分位，10 年按全部可用历史降级并标注起算日；另计算 250 日年线偏离、52 周位置、52 周涨幅和回撤。
- 股债利差采用盈利收益率口径：`100/PE − 10Y 国债`，不是「股息率 − 国债」。用 H30269 复核为 `100/8.75 − 1.56 = 9.87pp`，四只指数均与界面一致。为避免外部复核误判，详情来源说明已写明该口径，海报「股债利差」卡片下也标注 `100/PE−10Y国债`。
- 温度沿用图片口径的五维加权：股债利差 35%（反向分位）、PE 20%、PB 15%、年线偏离 15%、价格位置 15%。PB 仅蛋卷覆盖 `000922` 和 `H30269`，其余两只显示「—」并按剩余权重重新归一，同时返回温度覆盖率，不使用估算 PB。
- 新增 `MarketClient::red_index_board`、Tauri 命令 `red_index_valuation` 和前端 `RedIndexPanel`。联网结果缓存到数据目录 `research-v1/red-index.json` 6 小时；刷新失败沿用旧缓存，单只失败时按指数合并旧值，不覆盖其他成功结果。
- 验证：官方联网测试返回四只指数、正 PE、正股息率、正利差和国债收益率；`cargo fmt --all -- --check`、`cargo test -p funddesk-core --locked`（56 单元 + 7 golden + 15 parser + 7 research + 6 roundtrip，3 项忽略）和 `pnpm build` 通过。
- macOS universal 安装版实测：红利观察页显示四指数排序、横评矩阵和选中详情；H30269 显示 PE 8.75、PB 0.93、股息率 4.50%、利差 9.87pp，PE 1/5/10 年分位 95.9/99.2/79.3%，温度 69.9；930955 显示 PB「— / 来源未披露」、温度覆盖 85% 和 2017-05-05 起的短历史说明。基金详情「观察数据」自动匹配 000922，显示 PB 0.90、利差 9.34pp 和对应走势。验收后已恢复常规数据实例。
- 批量导出实测：macOS 安装版以隔离演示数据在红利观察页点击「导出全部海报」，选择空目录后一次生成四张 1080 × 1920 PNG，统一放在 `红利指数估值_四指数_2026-12-01_XXXXXX` 目录，`sips` 逐张校验通过。000922 海报显示温度 57.8、PE 9.17、PB 0.90；930955 显示 PB「— / 来源未披露」、温度覆盖 85%、2017-05-05 起的短历史说明；四指数温度取自各自缓存值（57.8 / 69.9 / 69.9 / 75.5）。样例见 [000922 海报](qa/2026-12-01-red-index/red-index-poster-000922.png) 和 [930955 海报](qa/2026-12-01-red-index/red-index-poster-930955.png)。
- macOS DMG 为 `release/FundDesk-1.0.17-macOS-universal.dmg`，SHA-256 `0d62caece7a3d271283cf75331e9c0b701581c64b74a54d2061e06a4c837b8ee`，universal `x86_64 arm64`、ad-hoc 签名，未公证。
- Windows x64 NSIS 为 `release/FundDesk-1.0.17-local-red-index-Windows-x64-setup.exe`，SHA-256 `072c59465bfe926c69d1494ba4d070f83eb82cdc1f6751af092a6f0236297347`，产品版本 1.0.17、`NotSigned`。在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装，UI Automation 确认概览、市场指数、基金列表之后才是「红利指数估值」；点击「导出全部海报」后通过文件夹对话框选择空目录，实际生成四张同名规则 PNG（000922 / H30269 / 930955 / 931446）。重新打包后另核对详情来源说明包含 `100/PE` 口径文字。截图见 [Windows 批量导出](qa/2026-12-01-red-index/red-index-batch-windows.png)。验收后退出应用并恢复虚拟机挂起状态。
- 未覆盖：缓存纯离线回退的实网中断、深色模式、Windows 基金详情内的指数联动和窄窗口像素级检查。

## 2026-12-01 红利低波定投温度卡（开发版）

- 「红利观察」在基金行末尾「⋯」菜单提供「生成温度卡」，列表不再增加独立操作列。页头可批量生成、切换预览并导出最新有效封面。素材只有基金简称、代码、公开净值数据和个人定投策略分档。
- 近 250 个有效净值日按天天基金披露的日涨跌复利构造复权序列，历史低点和高点映射到 0° 与 100°。整数温度分成绿 0–29°、黄 30–69°、红 70–89°、深红 90–100°。休市、等待披露或缓存回退时保留原净值日期，少于 250 个有效净值日、缺涨跌率或区间持平时显示计算原因。
- 单卡「导出」同时生成 1080 × 1920 封面 PNG 和 15 秒 24 fps 的 H.264 无声 MP4，详情中的「说明」不写入视频。视频整段使用完整温度卡画面，不叠加底部字幕。编码在本机完成。分组批量导出 1080 × 1920 封面 PNG，单只失败不影响其余基金。
- 前端构建、Rust 工作区测试、格式检查和差异检查通过。浏览器回归覆盖列表无新增列、行尾菜单入口、四档显示、等待净值、短历史、批量筛选和 1080 × 1920 卡片，并确认导出请求同时生成图片与视频。macOS arm64 原生预检用公开净值得到 008163 为 88°、012708 为 89°。
- Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装并核对 PE 架构。界面没有独立的温度列，行菜单存在「生成温度卡」，弹窗显示「说明」且保留唯一「导出」，导出说明段已移除。008163 与 012708 分别显示 88°、89°。实际导出 PNG 与无字幕 15 秒 H.264 MP4，视频规格为 1080 × 1920、24 fps。
- 本地验证包为 `release/FundDesk-1.0.17-local-temperature-macOS-universal.dmg` 和 `release/FundDesk-1.0.17-local-temperature-Windows-x64-setup.exe`，校验清单为 `release/FundDesk-1.0.17-local-temperature-SHA256SUMS.txt`。macOS ad-hoc 签名，Windows 安装器未做 Authenticode 签名。本次开发包未公开发布。
- 本地 macOS 使用当前 27.2 SDK 构建时遇到 Rust proc-macro 加载错误，以 `CARGO_PROFILE_RELEASE_STRIP=none` 重建通过，并写入 macOS 打包脚本默认值。已同步 README、使用指南和数据源说明，均以开发版标记。公开发布前需复核素材数据授权，以及 OpenH264 二进制分发相关许可及声明。

## 2026-12-01 v1.0.17 正式发布验收

- `v1.0.17` 已公开发布：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.17>，Release ID `464241711`，发布时间为北京时间 2026-12-01 11:29。发布提交 `d939404cc8473de78eac47a6ba4a735f5f981319`，标签 `v1.0.17` 指向同一提交，远端 `main` 已同步。
- 发布流程 `46568192157` 的元数据、核心测试、macOS bundle、Windows bundle 和 publish 五项全部成功；主分支构建流程 `46568183364` 的测试及双端 bundle 全部成功。
- 下载 9 个公开资产，8 项 SHA-256 全部匹配，3 份更新清单均声明 1.0.17，线上 `latest` 指向 v1.0.17。macOS updater 归档与 Windows 安装包的 minisign 文件签名及 trusted comment 均验证通过，macOS 归档版本为 1.0.17，DMG `hdiutil verify` 通过。
- macOS universal DMG SHA-256 `26977645e97f4e4d3941a177d218c628daed0922eb5466f32f6953d0731eb3af`。已从公开 DMG 覆盖安装 `/Applications/基金看板.app`，确认版本 1.0.17、`x86_64 arm64` 双架构和 ad-hoc 签名。包未经过 Apple 公证。
- Windows x64 NSIS SHA-256 `a12f842aed32fa35548256d14a3caa142750534616323eec5f803d641304c239`。已在 Parallels Windows 10 ARM 的 x64 仿真环境安装，确认产品版本 1.0.17、PE machine `0x8664` 和 Authenticode `NotSigned`。
- 两端均使用隔离虚构持仓和 5 秒间隔连续观察三轮自动周期。上证点位在 3,651.21 保持不变，但指数“获取于”和基金估算检查时间逐轮推进，证明自动周期真实请求并发布了新报价；两个手动按钮也在下一轮到期前分别更新两类数据。盘中价格未变化时以获取时间判定刷新，不把价格静止误判为请求失败。
- 两端应用内「检查更新」均显示「已是最新版本」。验收后恢复常规数据实例。发布前前端构建、Rust 格式检查和差异检查通过，Rust 工作区 101 项通过、3 项按配置忽略。详细记录见 `qa/v1.0.17-release/verification.md`。

## 2026-12-01 v1.0.17 发布准备

- 版本统一为 1.0.17，发布说明覆盖看板自动刷新联动指数、基金详情与行情中心的缓存/部分失败处理、期货刷新忙碌状态、观察概览文案精简，以及移动端规划文档。
- README、使用指南和调度器说明已从“开发版”更新为 v1.0.17 的正式版本边界。移动端方案与计划基线更新到 1.0.17，设计稿“我的”页版本标签同步并重新渲染。
- 生产构建、Rust 格式检查和 `git diff --check` 通过。Rust 工作区 101 项通过、3 项按配置忽略。
- 后续发布流程、公开资产校验和双端公开安装包验收均已完成，结果见上节。

## 2026-12-01 看板自动刷新联动市场指数（承接 v1.0.17 的开发构建）

- 旧安装版以 5 秒间隔复现两次倒计时重置，上证持续显示 3,664.67。11:08:46 点击「马上刷新」后更新到 3,664.93。历史验收覆盖倒计时重置及手动按钮，漏掉了自动周期结束时的指数报价。v1.0.16 的自动周期只调用基金刷新，指数仍使用独立的 60 秒定时器。
- 看板倒计时、两个手动按钮和托盘「刷新行情」统一走 Rust 的看板刷新入口，并行获取基金和七项市场指数。两类请求结束后重置倒计时。指数单独刷新共享在途请求，窗体和托盘共享最近可用报价。指数区以秒显示最近获取时间，并保留独立的源行情时间。整次失败保留上次报价及获取时间，部分响应保留缺失的指数并显示提示。
- 生产构建、Rust 格式检查和 `git diff --check` 通过。Rust 工作区 101 项通过、3 项按配置忽略，含指数部分返回、失败与恢复的回归测试。
- macOS universal DMG `release/FundDesk-1.0.16-local-countdown-macOS-universal.dmg` 校验通过，已由镜像安装到 `/Applications/基金看板.app` 并验签。隔离演示持仓盘中连续三轮无需点击，上证 3,659.09 → 3,659.01 → 3,658.93 → 3,659.32，每轮同时更新指数获取时间与基金估算检查时间。两个手动按钮均在下一次到期前更新两类数据。受控阻断腾讯报价期间，界面保留旧报价及获取时间并显示失败，恢复连接后下一轮自动更新。行情中心关闭窗口 11 秒后重新打开，同一进程显示更新后的报价获取时间。验收后恢复常规启动。
- Windows x64 NSIS `release/FundDesk-1.0.16-local-countdown-Windows-x64-setup.exe` 已在 Parallels Windows 10 ARM 的 x64 仿真环境安装并核对 PE 架构。隔离持仓连续三轮无需点击，上证 3,655.59 → 3,655.71 → 3,655.81 → 3,655.42，指数获取时间及基金估算检查时间均逐轮更新。两个手动按钮也各自更新两类数据。两端已恢复常规启动，均为本地构建。
- 后续回归需要读取真实指数卡片的点位、获取时间及基金检查时间，至少观察连续两轮到期并覆盖手动入口。盘中点位相同的单轮可用实际获取时间核实是否拿到报价。

## 2026-12-01 观察概览文案精简（承接 v1.0.17 的开发构建）

- 「MACD 观察」和「红利观察」共用的概览卡片移除「N 只已填写持仓」和「按已填写成本计算」。持有金额、持有收益及分区标签继续显示，计算口径保持原样。
- 前端生产构建和 `git diff --check` 通过。macOS universal DMG 已构建并通过镜像校验，从 DMG 安装到 `/Applications/基金看板.app` 后，用隔离演示持仓逐页验证文案、卡片标题和分区标签，随后重开常规实例。安装包为 `release/FundDesk-1.0.16-local-observation-macOS-universal.dmg`。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真环境覆盖安装。用隔离演示持仓验证两页文案、卡片标题和分区标签，随后恢复常规实例。安装包为 `release/FundDesk-1.0.16-local-observation-Windows-x64-setup.exe`。两端均为本地构建。

## 2026-12-01 三项刷新修复（承接 v1.0.17 的开发构建）

- 基金详情首次打开沿用短缓存，手动刷新绕过 90 秒估算缓存、60 秒披露个股报价缓存。请求失败时沿用上次可用数据，以行情时间及失败提示标明来源。分时图保留晚于看板估算的分时点，基金档案等低频资料按原缓存策略读取。详情加载失败后可手动重试，切换基金时忽略旧详情请求结果。
- 行情中心按分类和适用周期保留上次成功响应。两市统计、资金流和板块各自更新时间。缺失的分项保留同一查询的旧值及原获取时间，显示刷新失败提示。
- 期货列表的自动和手动报价请求共用按钮的忙碌状态。请求期间按钮禁用并显示「刷新中…」，完成后可再次手动刷新。
- Rust 工作区测试 100 项通过、3 项按原配置忽略。浏览器受控回归覆盖详情首开失败后重试、强制刷新参数和估算/个股回退、行情分项失败、成功恢复、整次连接失败和周期隔离，以及期货自动请求期间的禁用和恢复。
- macOS universal DMG：`release/FundDesk-1.0.16-local-refresh-fixes-macOS-universal.dmg`，SHA-256 `48803d7aaf91bc90100301d00504a2d56069ac41c67f500bafb4bf01c0b35346`。镜像与 app 验签通过，app 含 arm64 和 x86_64。包为本地 ad-hoc 签名构建，未公证。
- 从 DMG 安装到 `/Applications/基金看板.app` 并启动隔离演示数据。110020 连续手动刷新两次均重新写入估算和个股报价缓存，档案缓存时间保持原值。用实例专属失效代理模拟断网，估算与报价保留旧值并各自显示失败，缓存时间保持原值。另点击验证行情中心和期货列表刷新入口，退出隔离实例后重启常规数据实例。

- Windows x64 NSIS：`release/FundDesk-1.0.16-local-refresh-fixes-Windows-x64-setup.exe`，SHA-256 `3008d6d20a8b53de9479bacd81d1848ff64a43ead33d8f7636bcbbd9667f7e64`。在 Parallels Windows 10 ARM 的 x64 仿真环境安装，核对安装程序版本和 PE 架构。隔离数据下通过基金详情双缓存验证、行情中心和期货刷新冒烟，结束后恢复常规启动。两端均为本地构建，未公开发布。

## 2026-12-01 v1.0.16 整体体验检查（只检查）

- 新增 `docs/体验检查报告-2026-12-01.md`：以 1.0.16 macOS 安装版、`main/b013ead` 和 8 只虚构持仓的隔离数据目录为基线，记录看板、基金详情、行情中心、期货、设置、检查更新和文档一致性的实际覆盖与结论。
- 静态验证：`pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked`（99 通过、3 按配置忽略）和 `git diff --check` 通过。安装版为 universal ad-hoc 签名 1.0.16。
- 安装版实机以辅助功能树和控件操作验证：看板两个刷新按钮触发写盘及倒计时重置；110020 五个详情标签、收益说明和编辑/取消；九项指数、五个行情分类、三个排行周期、上证分时及近 1 月/1 年/5 年历史；期货列表与纽约黄金详情；设置八个分类、版本号和检查更新时间。截图未新增：macOS Computer Use 截图通道报 `failedToCreateImageDestination`。
- 报告列出四项待处理缺口：详情手动刷新仍可能命中 60/90 秒缓存却更新「获取于」；行情中心部分失败仍更新时间且用缺失数据覆盖上次成功值；期货静默自动刷新期间手动点击可能被请求锁跳过；「检查更新」缺少可见成功/失败终态。前三项与 1.0.15 本地修复版交接中的「关联入口待处理问题」一致，本轮未修。
- 另建议统一「请求时间/行情时间」语义、显示刷新分项结果、更新移动端方案与开发计划的桌面基线（文档仍写 1.0.13，当前正式版为 1.0.16）、处理前端大包、签名提示和 `qa/` 历史二进制归档。
- 本轮只输出体验文档与交接，不修改应用代码、不重建安装包、不提交。未覆盖 Windows 实机、新截图像素验收、断网/部分失败受控回归、深色模式、拖动排序、原生文件往返及长时间内存采样。检查后恢复常规数据目录启动。

## 2026-12-01 v1.0.16 桌面补丁

- v1.0.16 已公开发布，发布流程 `46558749660` 和主分支构建 `46558749507` 均成功。9 个公开下载、8 项 SHA-256、3 份更新清单及两平台 updater 签名核对通过。
- macOS universal DMG 与 Windows x64 NSIS 均已用公开包安装。Windows 环境为 Parallels Windows 10 ARM 的 x64 仿真。两端用隔离演示持仓验证看板两个按钮都能更新盘中指数点位与基金估算检查时间，并验证应用内更新状态。两端已恢复常规启动。
- 发布验收详情见 `qa/v1.0.16-release/verification.md`，公开包归档在 `release/v1.0.16/`。

## 2026-12-01 看板手动刷新联动市场指数（1.0.15 本地修复版）

- 看板右上角「刷新」、底部「马上刷新」与托盘「刷新行情」共用手动入口，并行请求基金看板和看板上的市场指数。基金与指数各自显示结果或错误。指数自动检查及基金倒计时仍使用原有后台逻辑。
- macOS universal DMG 已校验并安装到 `/Applications/基金看板.app`。用隔离演示数据在盘中实测，10:03:54 右上角刷新使上证从 3,654.35 变为 3,655.00，10:03:59 底部刷新使上证从 3,655.00 变为 3,655.73。两次都写入了新的基金估算检查时间，且发生在下一次自动刷新之前。验收后恢复常规启动。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真环境安装。启动自动检查结束后，10:05:35 右上角刷新使上证从 3,659.60 变为 3,658.55，10:05:38 底部刷新使上证从 3,658.55 变为 3,658.01。两次均写入新的基金估算检查时间，随后恢复常规启动。macOS 另实测行情中心「刷新本页」能更新指数点位。
- 前端生产构建和 Rust 格式检查通过。Rust 工作区测试 99 项通过、3 项忽略。本地构建未发布，macOS 安装包名称含 `local-board-refresh`。
- 关联入口代码检查发现三处待处理问题：基金详情手动刷新可能复用 60 秒个股报价缓存和 90 秒分时估算缓存，界面仍更新获取时间；期货列表静默更新期间按钮可点，手动请求有机会被请求锁跳过；行情中心部分请求失败时仍更新页面获取时间，并用本次缺失数据覆盖上次成功值。三处均未纳入本次看板修复。

## 2026-12-01 v1.0.15 正式发布验收

- `v1.0.15` 已公开发布，发布流程 `46461283153` 和主分支构建 `46461282938` 均成功。9 个公开资产、8 项 SHA-256、3 份更新清单及两端 updater 签名核对通过。
- macOS universal 与 Parallels Windows 10 ARM x64 仿真均已实际安装公开包，隔离验证行情、期货详情及更新检查。Windows 另验证期货添加移除和基金添加落盘。两端均已恢复常规启动。
- 公开包归档在 `release/v1.0.15/`，验收细节见 `qa/v1.0.15-release/verification.md`。

## 2026-12-01 v1.0.15 桌面修复与内存回归

- 行情刷新统一为秒，覆盖日韩指数、行情中心和指数分时。期货移除时同步失效分时缓存与在途请求，分时缓存设 128 项上限。
- 写回自动观察结果时核对当前基金和分组。行情与研究 HTTP 响应改为分块读取，累计上限 10,000,000 字节。
- 发版前用 v1.0.14 本地修复构建安装验证 macOS universal DMG 与 Windows x64 NSIS。Windows 实测环境为 Parallels Windows 10 ARM 的 x64 仿真。两端均恢复常规启动。
- 受控缓存测试 5,000 轮竞态及 15 分钟重复操作均无残留。安装版 macOS 与 Windows 分别完成 16、32 轮期货添加移除，各完成 15 分钟驻留采样。macOS 在同一进程额外补采 3 分钟。构建与测试通过，Rust 99 项通过、3 项忽略。
- 本地包在 `release/` 下，名称含 `local-memory-fix`。采样、校验值与覆盖范围见 `qa/2026-12-01-memory-regression/report.md`。

## 2026-11-30 v1.0.14 正式发布验收

- `v1.0.14` 已公开发布，发布流程 `46442583669`、主分支构建 `46442584682` 成功。9 个公开资产、8 条 SHA-256、3 份更新清单和两端 updater 签名均核对通过。
- 公开包已在 macOS 和 Parallels Windows 10 ARM x64 仿真环境中安装。用虚构持仓验证收盘提示、日韩指数报价及检查更新。macOS 另验证估算悬停。两端均恢复常规启动。
- 发布校验细节与隔离数据截图见 `qa/v1.0.14-release/verification.md`。

## 2026-11-30 桌面版 v1.0.14

- 本次发布包含基金列表收盘提示、净值刷新失败提示和日韩指数启动预取与报价缓存。使用指南已同步版本与操作说明。

## 2026-11-30 基金列表收盘提示（1.0.13 开发版）

- A 股交易日北京时间 15:00 起，页脚以普通样式显示「A 股已收盘 · 显示最近可用数据」。有旧估算时，悬浮显示基金数量及其中最近一次的估算日期和时间。开盘前和午休不显示盘中估算告警，周末和节假日各有休市状态。
- 盘中已有估算超出有效范围时提示「基金的估算暂未更新」。净值历史请求的上次失败记在基金快照中，成功后清除，沿用现有失败重试间隔。页脚单独提示净值刷新失败，悬浮展示失败数量。旧快照无此字段时按尚无刷新失败记录处理。
- `pnpm build`、`cargo test --workspace`（97 通过，3 忽略）和 Chromium 页脚测试通过。覆盖时段边界、收盘普通样式、周末、估算悬浮详情及净值失败与收盘或盘中状态同时显示。盘中及失败界面用受控数据验证。
- macOS universal DMG 校验通过，已从 DMG 安装到 `/Applications/基金看板.app`。北京时间 22:40 用新版安装实例及三只虚构持仓看到收盘提示，鼠标悬浮显示 3 只及 `2026-11-27 14:55:00`。已恢复常规启动。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真中安装，已核对安装后程序为 x64。北京时间 22:42 用同一隔离数据看到普通样式的收盘提示，已恢复常规启动。两端截图在 `qa/2026-11-30-close-status/`。
- 开发包在 `release/`，文件名含 `local-close-status`，未发布。DMG SHA-256 为 `c5a76b6674984291a8318f4230b581013683e8674f1348e9e453b8f5b748a01e`，Windows 安装包 SHA-256 为 `a38852d5571c9b54afc6d483032005379cb25912b7c01325615e0404a918ba6c`。

## 2026-11-30 行情中心日韩指数加载（1.0.13 开发版）

- 旧版 macOS 安装版复现：启动后进入行情中心，其他指数已可读，日经 225 和韩国综合指数仍显示「正在获取行情…」。前端原先在进入行情中心时才调用独立的 `asian_indices` 接口。
- 启动时并行预取日韩报价，窗口可见时按现有刷新设置更新。切换页面直接读取内存报价，重启读取 WebView 中上次成功的公开报价。报价保留原始行情时间，部分请求失败时按指数保留已有值并显示更新提示。
- `pnpm build`、`cargo test --workspace --locked`（96 通过、3 忽略）和受控浏览器回归通过。覆盖启动预取、重复进入、重载时请求挂起、部分成功、手动刷新失败及损坏缓存。首次使用且无缓存时，报价仍需等待数据源返回。
- macOS universal DMG 已打包并通过校验。新版已安装到 `/Applications/基金看板.app`，隔离数据验证首次进入、连续三次切回和重启后立即进入均有两项真实报价，随后恢复常规启动。
- Windows x64 NSIS 开发安装包已构建。Parallels Windows 10 ARM 的 x64 仿真环境实际安装后，验证首次进入及连续三次切回均有两项真实报价，随后恢复常规启动。

## 2026-11-30 撤下移动网页验证实现

- 按反馈从工作区撤下移动网页实验代码、局域网行情服务和 Rust 验证示例，并停止 4177 测试服务。源文件及对应编译产物可在本机废纸篓恢复。
- 保留移动设计稿、技术方案、开发计划及历史验收记录。以下网页验收结果为历史记录；M0-01 尚未开始。

## 2026-11-30 新版网页安卓真机复验

- Android 16 小米系统浏览器检查新版看板、「我的」和导入弹层，修复页面被浏览器强制变深、短页背景断层、导入按钮与焦点样式。400 CSS px 实机无页面横向溢出。
- 同一虚构 v4 文件复验 8 只导入、真实净值、逐只与汇总对账、进程强停重开；新版手机导出文件与原文件逐字节一致。macOS 1.0.13 安装版在隔离数据目录实测恢复 8 只，落盘一致并生成恢复点，随后恢复常规启动。
- Pixel 7 模拟回归通过。仅局域网验收，未启动 M0-01 或公开发布。

## 2026-11-30 网页验证界面对齐移动设计稿

- 将验证页的原始表格改为浅色看板、蓝色总资产卡、三项指标与纵向基金卡片；「我的」承接备份和验证工具，导入改为底部弹层。金额可隐藏。
- Chrome iPhone 15 与 Pixel 7 配置复验无页面横向溢出，8 只虚构持仓导入、净值、对账、重开恢复和 v4 往返均通过。安卓实机此前验收为旧版；改版后截图仅用 Chrome 设备模拟核验。
- 本次仅更新网页验证范围，行情中心、期货和完整详情仍待实现。局域网验证地址已重新启用，未启动 M0-01 或公开发布。

## 2026-11-30 Android 系统浏览器实机验收

- Android 16 小米系统浏览器 20.32.1021111，通过局域网完成同一份 v4 虚构持仓的 8 只导入、真实正式净值、与 Rust 内核逐只及汇总对账、强停进程重开恢复，以及手机原生下载。
- 手机净值日期均为 2026-11-27。总市值 ¥180,356.50，持有收益 ¥13,656.50；当日收益均为空，最近披露日收益逐只匹配。
- 手机下载的备份经 ADB 取回，与原文件逐字节一致。macOS 1.0.13 安装版隔离实例用恢复界面回导成功，持仓字段匹配并生成恢复点，已恢复桌面常规启动。
- iPhone Safari 及独立 Android Google Chrome 实机仍待验证。未开始 M0-01，未公开发布。

## 2026-11-30 Chrome 手机配置模拟验收

- 对局域网验证页用 Chrome 158 模拟 iPhone 15 和 Pixel 7，两个独立浏览器配置分别通过 8 只虚构持仓导入、真实净值、逐只与汇总对账、关闭浏览器后重开恢复、导出及桌面内核回读。两组总市值 ¥180,356.50，持有收益 ¥13,656.50，当日收益为空；逐只最近披露日收益也已对账。
- 自动验收脚本支持选择设备配置及局域网地址。两组均为桌面 Chromium 引擎，真实 iPhone Safari 和 Android Chrome 仍待设备验证。未启动 M0-01，未公开发布。

## 2026-11-30 网页验证的安装版回导与手机准备

- 已用 Mac Chrome 实际导出的完整 v4 文件，在 macOS 安装版 1.0.13 的隔离实例走文件选择、恢复预览和确认。界面显示「看板已恢复」、自选和持仓各 8 只；隔离目录持仓字段与导出一致，已创建恢复点。验收后恢复桌面常规启动。
- 本地验证服务可选择绑定一个私有 IPv4 地址，页面提供同一份虚构备份下载。已核对局域网地址文件与本机样本逐字节一致。
- iPhone Safari、Android Chrome 尚待实机。ADB 无设备，当前无可用 iPhone 调试连接。未启动 M0-01，未公开发布。

## 2026-11-30 网页版可行性验证

- 当时的本机验证页、循环地址行情服务和复跑说明现已从工作区归档；Rust QA helper 复用现有 v4 备份、行情和收益内核。持仓只进隔离浏览器的 IndexedDB，HTTP 行情 GET 只有公开代码。临时虚构备份及验收数据由自动验证清理。
- macOS Chrome 158（390×844）以 8 只虚构持仓验证完整 v4 导入、天天基金正式净值、Chrome 退出重开恢复和文件导出。下载文件与原备份逐字节一致，桌面恢复逻辑在临时目录写盘并重读通过。
- 同批净值按桌面 FundMetrics/Portfolio 对账，逐只与汇总金额误差小于半分。总市值 ¥179,808.10、持有收益 ¥13,108.10；当日收益两端均为空，另逐只验证了最近披露日收益。
- 安装版界面与手机浏览器未实测。未改桌面运行代码，未启动 M0-01，未公开发布。

## 2026-11-30 M0-00 环境准入检查

- M0-00 摸底完成，M0-01 尚未开始。双端模拟器构建均缺前置工具：iOS 仅 CLT，缺完整 Xcode、Simulator、CocoaPods、Rust 移动 targets；Android 仅独立 ADB 和 JDK 27，缺 SDK/NDK、Emulator/AVD、计划所列 JDK 17 和 Rust 移动 targets。
- 实查 `xcodebuild`、`simctl`、签名钥匙串、描述文件目录、`adb devices`、SDK/JDK、`rustup target list --installed`、`pnpm tauri info` 及双端 CLI help。Apple 钥匙串无有效签名身份，ADB 无设备；真机、发布账号与 Android 发行签名仍待核实。
- 使用内置来源配置运行 `cargo test -p funddesk-core --locked --test live -- --ignored`，Mac 实网 2/2 通过。对五家来源做默认路由和显式直连探测，Yahoo 标普历史直连 403，其他抽查响应通过内容标记检查。移动网络及各源展示、缓存和频率条件待复验。
- 证据、补装命令、分发与行情未决项见开发计划第 12 节。当前只更新环境记录和交接，未安装工具或运行移动端 init/build。

## 2026-11-30 移动端文档 v0.2 审查修订

- 同步修订开发计划及技术方案，收紧 M0→M1 门禁，提前约定刷新生命周期，明确移动命令、权限和沙箱边界，细化完整/便携备份的往返与失败恢复验收。
- 默认 iOS 首发、Android 同期签名 APK 内测，双端候选包真机回归；隐私锁、通知和小组件可延期，金额隐藏留在首版。H5 为设计预览，SQLite 单独评估，v5 归入可选 M4。
- README 入口标明 v0.2 为规划。环境记录保持空白，M0-00 仍为 NEXT。本轮仅修订文档，未执行移动构建或实机验证。

## 2026-11-30 移动端开发计划

- 新增 `docs/移动端开发计划.md`：把移动端方案拆成 M0–M4 共 27 个任务，含依赖、状态看板、验收、命令兼容矩阵、文件边界、质量门禁、测试矩阵、交接模板和发布清单。
- 计划规定每个新对话的启动方式：先读开发计划、技术方案、AI_HANDOFF 和 UI 稿，再只领取一个任务；开始改 `IN_PROGRESS`，完成后更新状态并追加交接。
- 当前建议下一任务为 `M0-00 环境准入检查`；环境记录表尚未填写，移动端尚未开始实现。本轮只新增与更新文档，未改应用代码、依赖或构建配置。
- README 已加入移动端方案与开发计划入口；技术方案顶部已链接开发计划。

## 2026-11-30 移动端技术方案与 UI 设计稿

- 新增 `docs/移动端方案.md`：对比 Tauri 2 Mobile、React Native + UniFFI、Flutter 与 PWA，建议以 Tauri 2 Mobile 复用 `funddesk-core`，先做 H5 预览层；覆盖数据迁移、多端同步、前台刷新、小组件/通知限制、上架合规、里程碑、成本与风险。
- 新增 `docs/mobile-prototype/index.html` 与 `docs/mobile-prototype/screens/`：7 张 390×844 高保真界面稿，包括看板、基金详情、行情中心、期货深色模式、我的、添加基金底部弹层和桌面/锁屏小组件。数据为演示虚构持仓。
- UI 稿用 Chrome headless 实际渲染并逐屏检查：总览 `docs/mobile-prototype/overview.png`，单屏为 780×1688（2x）。预览方式 `open docs/mobile-prototype/index.html`，单屏导出参数为 `?only=dashboard` 等。
- README 文档索引已加入移动端方案。本次仅为方案与设计稿，未修改应用代码、`board.json` schema、构建配置或发布包；未在 iOS/Android 真机验证 Tauri 移动端能力。

## 2026-11-30 官网

- 官网已上线：<https://funddesk-app.pages.dev>，使用 Cloudflare Pages 项目 `funddesk-app`。
- 官网源码、构建脚本、部署配置和验收截图已迁移到独立私有仓库，本仓库不包含官网实现，也不包含 Cloudflare 账号信息。

## 2026-11-30 v1.0.13 正式发布

- 发布提交 `e6bc0d4` 和标签 `v1.0.13` 已推送。GitHub Actions 发布工作流 `46352267536` 成功，北京时间 12:22 发布，GitHub Latest 指向 v1.0.13。
- 从正式 Release 下载并核对 9 个资产、8 项 SHA-256、三份更新清单及两份 minisign 签名；公开 `latest.json` 与本地下载文件逐字节一致，版本与发布说明均为 1.0.13。
- macOS 通用 DMG 通过镜像、ad-hoc 签名及双架构检查，覆盖安装至 `/Applications/基金看板.app`。隔离示例持仓下实测「关于」显示 1.0.13 和「已是最新版本」，行情中心为稳定的 5+4 指数布局；安装版可执行文件与更新归档内文件 SHA-256 一致。验收后恢复常规实例。
- Windows x64 NSIS 在 Parallels Windows 10 ARM64 的 x64 仿真中覆盖安装，安装器和程序版本均为 1.0.13，PE machine 为 `0x8664`，Authenticode 状态为 `NotSigned`。隔离示例持仓下实测「关于」、基金详情紧凑持仓行、行情中心和 MACD 双图；验收后恢复常规实例。
- macOS DMG SHA-256 为 `dded1f99a62129208f3790d476b2ff14457f8aa11d94438619e8fa9bad1c767d`，Windows NSIS SHA-256 为 `9e700690c7076e415363ca299701eae1981657e28986d8edadf06d279c560e69`。发布核验记录与截图见 `qa/v1.0.13-release/`。

## 2026-11-30 行情中心市场指数分栏

- 市场指数区不再按 `auto-fit` 连续折行。容器宽于 1100px（窗口约 1310px 以上）时 9 个指数一行；更窄时固定为 5+4，第二行居中，避免拖动窗口时出现 8+1、7+2、6+3 等孤行。
- 指数名称固定单行，防止个别名称换行把同行卡片的高度和数值基线拉歪。看板首页的 7 个指数横向条不受影响。
- `pnpm build` 通过。以隔离示例持仓启动开发版，在 980×700、1160×810、1235×815、1440×810 实际窗口检查。截图见 [1235 窗口](qa/2026-11-30-index-layout/行情中心-1235.png)、[1160 窗口](qa/2026-11-30-index-layout/行情中心-1160.png)、[980 窗口](qa/2026-11-30-index-layout/行情中心-980.png) 和 [1440 窗口](qa/2026-11-30-index-layout/行情中心-1440.png)。
- 该改动纳入 v1.0.13。


## 2026-11-30 基金详情报价区紧凑布局

- 报价卡收成两行。名称、数值、涨跌幅及休市状态并排，时间与来源另起一行，为观察双图腾出高度。
- Chromium 在 980×700 浅色与 1160×810 深色检查报价卡高度约 53 CSS 像素，休市标签、来源和涨跌幅均可见。双图、区间切换、持仓编辑和收益说明回归通过。前端构建、Rust 测试（96 通过、3 忽略）及差异检查通过。
- macOS 和 Parallels Windows 10 已重新打包覆盖安装，用独立示例持仓复测并恢复正常实例。参见[macOS 实机图](docs/guide/screenshots/macd-observation.png)及 [Windows 实机图](qa/2026-11-30-detail-layout/windows-compact-quote.png)。开发包与 SHA-256 清单已更新。

## 2026-11-30 收益说明排版修复

- 复现展开说明时继承单行样式，文字超出浮层，浮层覆盖详情标签。改为在持仓行下方展开同一段说明，窄窗口自然换行。收起后恢复持仓单行和原双图可视范围。
- Chromium 在 980×700 与 1160×810 检查文字不溢出、说明与标签无交叠，以及收起和原双图交互。前端构建、Rust 测试（96 项通过、3 项忽略）和差异检查通过。
- 重打包并覆盖安装到 macOS 和 Parallels Windows 10。用隔离持仓复测说明展开与收起，随后恢复常规实例。见 [macOS 安装版](qa/2026-11-30-detail-layout/macos-help-open.png) 和 [Windows 安装版](qa/2026-11-30-detail-layout/windows-help-open.png)。本地开发包及校验值已更新。

## 2026-11-30 基金详情首屏布局

- 采用方案 A。详情页本地持仓默认单行展示，编辑时展开原表单。「收益说明」在持仓行下方展开单位成本精度提示。窄窗口省去重复的最近净值日期，较长的持仓值可横向滚动。
- MACD 适配度、等级、区间收益、最大回撤和已平仓胜率合为一行。双图填充观察数据可视区域的剩余高度，保留日期轴、信号和区间切换。评分成因、赎回费、样本及回测口径在双图下方展开。持仓和观察数据的来源及计算口径沿用原定义。
- 前端构建、`cargo fmt --all --check`、`cargo test --workspace --locked`（96 项通过，3 项沿用忽略配置）及 `git diff --check` 通过。以示例持仓在 Chromium 验证 980×700 浅色和 1160×810 深色，双图完整、摘要单行、区间切换和上下图悬停联动正常，并检查了收益说明、编辑取消及评分细项。
- macOS 通用 DMG 通过签名及镜像校验，已覆盖安装到 `/Applications/基金看板.app` 并重开。用独立示例持仓确认默认和最小窗口下两图、日期轴、持仓和战法摘要完整显示，并实测区间切换、收益说明和编辑取消。验收后恢复常规实例。见 [macOS 最小窗口](qa/2026-11-30-detail-layout/macos-min.png)。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真下覆盖安装并重开。用独立示例持仓确认观察数据首屏两张图及日期轴完整、区间切换和编辑取消正常，随后恢复常规实例。见 [Windows 安装版首屏](qa/2026-11-30-detail-layout/windows.png)。
- 上述改动纳入 v1.0.13。两端本地开发包及 SHA-256 清单在 `release/2026-11-30-detail-layout/`。

## 2026-11-30 v1.0.12 正式发布

- 发布提交 `737276d` 和标签 `v1.0.12` 已推送。GitHub Actions 发布工作流 `46341703419` 成功，北京时间 10:40 发布，GitHub Latest 指向 v1.0.12。
- 从正式 Release 下载并核对 9 个资产、8 项 SHA-256，以及 `latest.json`、`latest-cn.json`、`latest-cn-v1.0.1.json` 三份更新清单。三项清单版本均为 1.0.12，macOS 更新归档内 `CFBundleShortVersionString` 为 1.0.12。
- 正式 macOS DMG 通过镜像、ad-hoc 签名及 `x86_64 arm64` 检查，已覆盖安装至 `/Applications/基金看板.app` 并重开。安装版与 DMG 内可执行文件一致，旧安装版备份在 `/tmp/funddesk-v1012-backup.Pl0rzv/基金看板.app`。
- 正式 Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装。安装器和程序版本均为 1.0.12，程序 PE machine 为 `0x8664`，Authenticode 状态为 `NotSigned`。隔离演示持仓下，倒计时递减至 1 秒后自动回到 10 秒，在剩 5 秒时点击「马上刷新」后回到 10 秒。验收后恢复常规实例。
- macOS DMG SHA-256 为 `fc23d01287b45a3e2476d167ba040738dfae61aa60cc8bec2461ae828d8dba23`，Windows NSIS SHA-256 为 `013be283a618a9eff7a46707434e77dda0205f4159e1ccd16c562b3328f263c3`。发布核验记录在 `qa/v1.0.12-release/verification.md`。

## 2026-11-30 自选看板刷新倒计时

- 自选看板页脚显示距离下次刷新还有多少秒，旁边提供「马上刷新」。按钮复用页头和快捷键的基金刷新命令，请求进行中防止重复触发。
- 倒计时每秒读取桌面后台的刷新状态。自动和手动行情检查完成后，从当前设置的刷新间隔重新计时。备份还原沿用同一互斥保护，完成后保留上次行情检查的计时基准。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked` 和 `git diff --check` 通过。README 和使用指南已同步正式版功能说明。
- macOS 通用 DMG 完成签名和镜像校验，覆盖安装至 `/Applications/基金看板.app`。隔离演示持仓下实测倒计时从 10 到 1 秒，自动检查后回到 10 秒。在剩 6 秒时点击「马上刷新」，倒计时回到 10 秒。验收后恢复常规实例。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装。隔离演示持仓下实测倒计时递减至 1 秒后自动回到 10 秒，在剩 5 秒时点击「马上刷新」后回到 10 秒。验收后恢复常规实例。
- 该改动纳入 v1.0.12。

## 2026-11-30 v1.0.11 正式发布

- 发布提交 `d7cd6a0` 和标签 `v1.0.11` 已推送，GitHub Actions 发布工作流 `46335642996` 成功，北京时间 09:40 发布，GitHub Latest 指向 v1.0.11。版本号、使用指南、README 和 `release-notes/v1.0.11.md` 同步更新。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked`、`git diff --check` 通过（96 项通过，3 项沿用忽略配置）。从正式发布下载 9 个资产，核对 8 项 SHA-256 与 3 份更新清单，三者版本均为 1.0.11；使用内置公钥验证 Windows 安装器和 macOS 更新归档的 minisign 签名，归档内版本为 1.0.11。
- macOS 通用 DMG 通过镜像、ad-hoc 签名及 `x86_64 arm64` 检查，已覆盖安装至 `/Applications/基金看板.app`。隔离数据下确认期货列表新布局、报价时间精确到秒、可见时约 5 秒自动刷新，纽约黄金详情的价格、均价和 MACD 与 07:00 至次日 06:00 的时段轴对齐；设置 → 关于显示 1.0.11 和「已是最新版本」。验收后恢复常规实例。
- Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装。安装器和程序版本均为 1.0.11，程序 PE machine 为 `0x8664`，Authenticode 状态为 `NotSigned`。隔离数据下确认列表表头、报价秒级时间与自动刷新、黄金详情分时，关于页显示 1.0.11 且检查更新为「已是最新版本」。验收后恢复常规实例；该验收为 x64 仿真，未在原生 x64 硬件上复测。
- 截图位于 `qa/v1.0.11-release/`：`macos-futures.png`、`macos-gold-detail.png` 和 `funddesk-release111-win-*.png`。

## 2026-11-30 期货详情分时与列表对齐

- 列表与详情共用 `futuresSession`。分时从首个有效点画到最新有效点，横轴延伸至新浪提供的时段终点。结束时间缺失时用最新点时间。午休和缺报间隔断开，跨周末跳过整天停盘时间。
- 详情价格、均价与分时 MACD 共用时间范围。MACD 仍按实际价格计算，缺报和未到时段保留空白。价格线颜色按最新分时价相对昨参考价决定。
- 列表和详情共用同一品种的分时缓存。若新浪两次响应的最新点时间不同，保留较新的快照。浏览器用 A50 跨周末和详情响应早一分钟的场景验证列表与详情的位置、端点以及价格、均价、MACD 的留白。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked`、`git diff --check` 通过。96 项自动测试通过，3 项沿用忽略配置。
- macOS 通用 DMG 通过镜像与双架构检查，已覆盖安装并用隔离数据复测。A50 的列表和详情最新分时均为 09:25，横轴 17:00 至 16:35。纽约黄金的列表和详情最新分时均为 09:23，横轴 07:00 至次日 06:00。截图位于 `qa/2026-11-30-futures-detail-session/`。
- Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装。隔离数据实查 A50 列表、分时详情和返回操作。两端本地安装包名称含 `1.0.10-local-futures-detail`。

## 2026-11-30 期货报价与分时列表

- 排查发现设置页的刷新间隔按秒配置，原期货列表把该数值交给按分钟运行的定时器。自动刷新也只取报价，分时缓存要手动刷新或重新进入才会更新。两张反馈截图分别显示约 09:04 和 09:05 的报价。
- 期货页可见时每 5 秒刷新报价，列表每分钟刷新分时。保留手动刷新、请求去重及原始报价时间，列表和详情显示北京时间精确到秒。新浪 `hf_` 报价继续使用最新价和昨参考价，涨跌幅按两者差额除以昨参考价绝对值计算。
- 列表按品种、分时、涨跌幅及最新价、报价时间排列。涨跌幅用红绿颜色区分，涨跌额可悬停查看或进入详情。分时图使用同品种新浪 `hf_代码_i` 返回的交易时段终点，时段匹配失败时按已有数据范围绘制。非交易时段断线，跨周末跳过整天停盘间隔，图上保留实际报价日期供查看。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace` 通过，96 项通过、3 项沿用忽略配置。主动运行原忽略的实时行情用例时，期货报价与黄金分时断言已通过，后续沪深市场成交额为零的断言在开盘前失败。
- macOS 通用 DMG 通过镜像、ad-hoc 签名及双架构校验，已覆盖安装至 `/Applications/基金看板.app`。用独立数据实测期货页报价自动刷新和纽约黄金详情返回。11 个内置品种与新浪公开报价逐一按同一报价秒匹配，最新价及涨跌幅均一致。截图与对照记录在 `qa/2026-11-30-futures-quotes/`。
- Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真内安装并重启验证。隔离数据下确认新版列表、实时自动更新和黄金详情入口，随后恢复常规实例。macOS DMG 和 Windows NSIS 均以 `1.0.10-local-futures` 命名保存在 `release/`，正式发布资产和更新清单继续使用原有版本。
- 报价以新浪公开响应为准，手机 App 未进行同步逐秒对比。沪深实时断言可在交易时段另行复核。

## 2026-11-30 v1.0.10 正式发布

- 发布提交 `9c840a3` 和标签 `v1.0.10` 已推送，GitHub Actions 发布工作流 `46282975109` 成功，北京时间 00:21 发布，GitHub Latest 指向 v1.0.10。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked` 通过（96 项通过，3 项忽略）。从正式发布下载 9 个资产，核对 8 项 SHA-256 与 3 份更新清单。使用内置公钥验证 Windows 安装器和 macOS 更新归档的两份 minisign 签名，归档内版本与签名版本均为 1.0.10。
- 正式 macOS DMG 已覆盖安装到 `/Applications/基金看板.app`，通过镜像校验、ad-hoc 签名及 x86_64/arm64 架构检查。用独立数据验证 Option+↓ 换位、重启恢复和「已是最新版本」，验收后恢复常规实例。macOS 鼠标拖动仍未实机验收。
- 正式 Windows NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装。安装器产品版本为 1.0.10，Authenticode 状态为 `NotSigned`，安装后的程序 PE machine 为 `0x8664`。用独立数据验证 Alt+↓ 换位、重启恢复、鼠标拖动换位和「已是最新版本」，验收后恢复常规实例。截图在 `qa/v1.0.10-release/`。
- macOS DMG SHA-256 为 `a2cc2de7293b98940395cd726d7ed6574f1b9485ce64a9a141d2198c5e90b1d0`，Windows NSIS SHA-256 为 `f8f1070b5a360ee3485f6615545eeb88904df68c91da6d222ddc1858c2a743ac`，macOS 更新归档 SHA-256 为 `a62c0636236cf9eadbc803c71201c69a912f3e3495e2a51344e8465c0797ab73`。

## 2026-11-30 期货拖动排序

- 期货列表在「默认顺序」下支持拖动左侧 ≡ 调整顺序；聚焦某一行后按 Alt+↑/↓（macOS 为 Option+↑/↓）可逐行移动。切换到按涨跌幅排序时两种调整方式都停用。新增自选仍追加在末尾。
- 顺序保存到数据目录的 `futures-order.json`（大写代码数组，读取和写入都会去重、过滤非法代码）。新增后端命令 `reorder_futures`，只接受内置或当前自选品种；`futures_quotes` 按保存顺序返回内置和自选品种，未在顺序表中的品种排在末尾。移除自选期货时同步清理对应顺序记录。
- 主窗口增加 `"dragDropEnabled": false`。Tauri 默认开启原生文件拖放，Windows WebView2 会拦截 HTML5 拖动；应用没有使用原生文件拖放，关闭后期货列表以及原有基金列/行排序的拖动都能正常触发。
- `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace` 通过（96 项通过，3 项沿用原忽略配置）。
- Chromium 模拟数据验证拖动：VIX 拖到纽约黄金前，`reorder_futures` 收到完整展示顺序；980/900 px 下新增拖动列无横向溢出，窄屏继续隐藏涨跌额和报价时间。截图在 `qa/2026-11-30-futures-order/browser-980.png`、`browser-900.png`。
- macOS 通用 DMG 通过镜像、ad-hoc 签名和 x86_64/arm64 校验，覆盖安装到 `/Applications/基金看板.app`。用隔离数据实测 Alt+↓ 将 YM 移到 ES 之后，`futures-order.json` 立即更新为 `ES,YM,…`，重启安装版后顺序保持。DMG SHA-256 为 `4724502eef97f314a56e51e193c8b5a52b4e68a2b2f9f273ee21408c53de85fc`。
- Windows x64 NSIS 已在 Parallels Windows 10 ARM 的 x64 仿真中覆盖安装，产品版本 1.0.9、PE machine `0x8664`、安装器 `NotSigned`。隔离数据验证持久化顺序加载、Alt+↓ 换位和重启恢复；随后用真实鼠标按下并分步拖动，把 ES 与 YM 互换，`futures-order.json` 更新为 `YM,ES,…`，确认 WebView2 中拖动本身可用。日志和截图在 `qa/2026-11-30-futures-order/`。NSIS SHA-256 为 `3295b46c1fc13f8d710f4b07d804e85d00e8e0b882210d3d4783c74074f8c205`。
- 未覆盖：macOS 安装版的拖动由 WKWebView 原生拖动会话承载，当前自动鼠标合成无法触发，因此 macOS 实机使用键盘路径和顺序持久化验证；HTML5 拖动行为已在 Chromium 验证，Windows 安装版已验证真实拖动。

## 2026-11-29 v1.0.9 正式发布

- 发布提交 `77c45bc` 和标签 `v1.0.9` 已推送。GitHub Actions `46277236104` 全部成功，北京时间 23:19 发布，GitHub Latest 指向 v1.0.9；`main` 的构建工作流 `46277236123` 也成功。
- 公开资产共 9 项，8 项 SHA-256 校验通过。三份更新清单均声明 1.0.9，平台 URL、镜像 URL 和签名与资产一致；macOS 更新归档内 App 版本和两份签名 trusted comment 均为 1.0.9，并用应用内置公钥完成两份 minisign 签名校验。
- 从正式通用 DMG 覆盖安装到 `/Applications/基金看板.app`，镜像、ad-hoc 签名、x86_64/arm64 和版本 1.0.9 均通过。用演示持仓检查五张汇总卡的说明图标、行情中心左右分栏、上证指数走势与返回；设置页显示 1.0.9 和「已是最新版本」。验收后恢复正式数据实例。
- 从正式 NSIS 覆盖安装到 Parallels Windows 10 ARM 的 x64 仿真，产品版本为 1.0.9，安装器为 `NotSigned`。用演示持仓验证汇总卡提示、行情中心侧栏、分类和指数详情，设置页显示 1.0.9 和「已是最新版本」。验收后恢复正式数据实例。
- macOS DMG SHA-256 为 `656276a696ab32b374266db796db18681a7db9f0fc9995a790d2a482608f2d91`，Windows NSIS SHA-256 为 `ddc81d55e63e684e51898e5c76a83312bc193f2a021c4f566f72968caa5d63ea`，macOS 更新归档 SHA-256 为 `53e38095caf071e31832395d6efad12f24d6196cfd421449014dcc0248f350d9`。

## 2026-11-29 行情中心改为左右分栏

- 行情中心不再使用全屏 sheet，改为与其他模块一致的左侧导航 + 右侧内容布局。顶部标题栏统一为「行情中心 + 北京时间 + 刷新本页」，更新提醒只保留在侧栏，避免重复。
- 指数走势页仍保留左上角返回：从基金看板指数卡进入时返回原分组，在行情中心内打开时返回行情分类。分类页、指数页和板块页都保持侧栏可见。
- 使用指南补充左侧导航说明并更新行情中心配图；`market.png` 和 `market-index-history.png` 已用安装版重新截取。
- `pnpm build` 通过。浏览器用模拟行情验证 1440/980 px 下侧栏宽 153 px、无横向溢出，指数详情返回和行业板块页正常。
- macOS 通用 DMG 通过镜像与 ad-hoc 签名校验，覆盖安装到 `/Applications/基金看板.app`。用演示数据实测行情中心侧栏、九个指数、指数详情和返回，结束后恢复正式数据实例。本地包为 `release/FundDesk-1.0.8-local-market-layout-macOS-universal.dmg`，SHA-256 为 `ff043a95ec1149136a7c0536e4ce687ede69f9e12827b010d616d1adfe3820df`；Windows 包为 `release/FundDesk-1.0.8-local-market-layout-Windows-x64-setup.exe`。
- Windows x64 NSIS 在 Parallels Windows 10 ARM 的 x64 仿真中使用当前完整源码重新安装依赖后构建，覆盖安装并确认产品版本 1.0.8。UI Automation 实测行情中心侧栏「全部自选」等入口、刷新按钮、大盘资金分类、上证指数详情及「返回行情分类」，结束后恢复正式数据实例。安装器未签名，SHA-256 为 `93793bae6f1651239fd807074d77d00f0e212a2ac3e44814114c308735f91872`。

## 2026-11-29 精简持仓汇总显示

- 「全部自选」和「我的持仓」的五张汇总卡片将净值依据和覆盖信息移入右上角说明图标。鼠标悬停或键盘聚焦可查看，收益卡提示也包含未计入原因及数量。
- 移除「当日收益口径」展开区及逐基金披露日期清单，并同步使用指南。收益计算和基金列表继续使用原有数据。
- 前端生产构建及 diff 检查通过。使用虚构持仓在 980 px 和 1440 px 下验证两个页面的五张卡片、悬停、聚焦及明细区块移除。
- macOS 通用 DMG 已验证镜像校验和、ad-hoc 签名及双架构并覆盖安装。Windows x64 NSIS 已在 Parallels Windows 10 ARM 仿真中覆盖安装。两端均用演示持仓验证两个页面的悬停提示和明细移除，之后恢复常规启动。
- 安装包使用 `1.0.8-local-summary` 文件名，供本地安装。macOS DMG SHA-256 为 `e0c366e7813f2d1753a918d666cf04303a8f32574c3a71f3bc3e0ca4a6ff1137`，Windows NSIS SHA-256 为 `aff6313561de3f6070c80fae846728052189af9c56865e865dd22e26055c11fb`。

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

## 2026-12-11 v1.0.37 发布

- 版本号 `1.0.37`，涉及 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`Cargo.lock` 与使用指南版本文案；新增 `release-notes/v1.0.37.md`。
- 发布提交 `c51d2f388cb5a18d4dd432f3317dbc84d1e2cb12`，标签 `v1.0.37` 指向该提交。标签之后 main 另有 3 个 `[skip ci]` 的 Gitee 补传 CI 修复提交：`38a85de`、`69a8fa1`、`b4e4b94`，未移动标签。
- GitHub Release：<https://github.com/JazZ301/FundDesk/releases/tag/v1.0.37>，9 个资产，`SHA256SUMS.txt` 全量校验通过。
- Gitee Release id `1436239`，已含 Windows x64 安装包及签名、macOS universal DMG、updater 归档及签名、`SHA256SUMS.txt` 和源码包。首次 `release.yml` 大附件上传超时；补传使用 `.github/workflows/gitee-reupload.yml` 从 GitHub Release 下载资产后重传，运行 `48711130066` 成功。`scripts/publish-gitee-release.py` 已为 PATCH 补 `tag_name`、请求超时改为 900 秒、附件最多重试 3 次。不要直接重跑 `release.yml` 失败的 Gitee job，其 artifact 名带 run_attempt。
- 资产 SHA-256：
  - `FundDesk-1.0.37-macOS-universal.dmg` `591952d9b565f66d4660d4a735700c1d4daa40deb35f1f0ac4cf74fd1bbfecfe`（15,505,749 字节）
  - `FundDesk-1.0.37-macOS-universal.app.tar.gz` `bed1efbd760e767d0851601152d9a9f4d5930a05d82a0b895166b6e6a0cd5d30`（15,782,556 字节）
  - `FundDesk-1.0.37-Windows-x64-setup.exe` `56c73ac104255467a967ed8971244b12eedae72b84e06e72543478becfc6ba4d`（5,002,417 字节）
- macOS：DMG 下载后校验通过，`CFBundleShortVersionString`/`CFBundleVersion` 均为 `1.0.37`，`lipo` 为 x86_64 + arm64，ad-hoc 签名 `app.funddesk.desktop`。旧版备份至 `~/Library/Application Support/FundDeskDesktop/app-backup.v1.0.37.20261211-121310`，新版已用 `ditto` 安装到 `/Applications/基金看板.app` 并启动验收。界面顶部显示「上证指数」ticker，基金列表上方无旧指数条，持仓/组合卡片与倒计时正常；桌面刷新间隔保持原设置。
- Windows：Parallels Windows 10 x64 仿真环境静默安装成功，安装目录 `%LOCALAPPDATA%\基金看板`，`funddesk.exe` ProductVersion/FileVersion 均为 `1.0.37`，PE machine `0x8664`（x64），进程启动正常。界面验收同样显示「上证指数」ticker、无旧指数条，倒计时正常。旧 `基金看板-测试` 1.0.0 实例仍在，不影响正式实例。
- 移动网页：固定 15 秒前台刷新（`src/mobile/config.ts` 的 `MOBILE_REFRESH_SECONDS = 15`），设置页不再提供刷新间隔项；新增 localStorage 快照缓存与 Service Worker `funddesk-shell-v3`/`funddesk-api-v3` 缓存，缓存命令为 `bootstrap`、`refresh_board`、`indices`。
- 网站：已执行 `pnpm build:mobile` 并替换服务器 `/www/wwwroot/fund.52310.cn/dist`。旧版备份 `/www/backup/funddesk/dist-before-v1.0.37.tgz` 与 `/www/backup/funddesk/dist-live-before-v1.0.37`。线上 `https://fund.52310.cn/`、`/sw.js`、`/assets/MobileApp-DCkMUzUc.js` 均返回 200，`/healthz` 返回 `{"ok":true,...}`。
- 注意：`release-notes/v1.0.37.md` 含网站侧能力（固定 15 秒、Web 服务端持久化等），桌面端并未全部具备，后续对外说明需区分桌面与移动网页。

## 2026-12-11 网页版手机号账号与手动同步上线

- 仅网页版启用账号：手机号 + 自设密码（6–64 位）、6 位邀请码（字母和数字，不区分大小写）注册、图形验证码、Argon2id 哈希、HttpOnly `fd_session` Cookie（生产 Secure、30 天滑动、每账号最多 5 个会话）。桌面端保持本地数据，不接入账号。
- 登录失败 5 次锁 15 分钟，失败 3 次后要求验证码；管理员重置生成 24 小时临时密码并强制改密；支持自助改密、退出全部设备、注销账号。
- 持仓默认只存在服务端内存工作副本。编辑、刷新和看板轮询不写库；只有用户点击“同步到服务端”才写入 `app_users` 版本号、`web_users` 看板与 `app_snapshots`（压缩、保留最近 5 版）。浏览器草稿按账号隔离，Service Worker 不再缓存 API。
- 服务端环境变量统一为 `FUNDDESK_*`；代码对早期误写的 `FUNDDSK_*` 保留读取回退。线上 `secrets.env` 已写入 `FUNDDESK_AUTH_SECRET`、`FUNDDESK_INTERNAL_TOKEN`、`FUNDDESK_PUBLIC_ORIGIN`、`FUNDDESK_COOKIE_SECURE`、`FUNDDESK_INTERNAL_PORT=8789`、`FUNDDESK_REGISTRATION_MODE=invite`、`FUNDDESK_AUTH_MODE=enforce`。
- Nginx 改为统一代理 `/api/`，匿名会话 `/api/session` 返回 410；`/api/auth/` 每 IP 20 次/分，`/api/sync/` 每账号 30 次/分，`/api/invoke` 每账号 5 次/秒并保留每 IP 限流。限流键无 Cookie 时回退到 IP。二进制新增 `--host` 参数，`run.sh` 指定 `127.0.0.1`，主服务和内部管理接口 `127.0.0.1:8788/8789` 均不监听公网，无法绕过 Nginx 限流。
- 服务器已完成：备份 `/www/backup/funddesk/pre-auth-20261211-142053`；源码同步 `/www/wwwroot/fund-src`；release 编译并替换 `bin/funddesk-webserve`；发布 `dist`（旧目录保留为 `dist.old.deploy`）；部署 `fundadmin` 账号/邀请码后台（页面 `/admin/accounts`、`/admin/invites`）。
- 启动后自动创建 `app_users`、`app_sessions`、`app_invites`、`app_snapshots`、`app_audit`。线上实跑通过：邀请码注册、登录、`me`、添加基金、编辑后库内 `board_bytes` 不变、手动同步后版本与字节数增加、下载恢复、改密后旧密码失效、错误确认被拒、注销删号。`cargo test -p funddesk-webserve` 7 项通过。
- 移动端 390×844 实测登录页正常渲染，注册页包含邀请码、图形验证码和协议勾选文案。线上 `/api/auth/captcha` 返回 PNG data URL，未登录 `/api/invoke` 返回 401。
- 首个正式邀请码已写入服务器 `/root/funddesk-first-invite.txt`（600 权限，7 天有效、一码一账号）。测试用邀请码已撤销，测试账号已删除。
- 待完成：用户使用首个邀请码注册后，需要把 `web_users` 中 `id=2`（785111 字节、15 只基金）的旧看板绑定到新账号；绑定调用内部接口 `/internal/admin/bind-legacy`，需要新账号 ID 与 `token.txt` 中的旧 token。绑定前旧 `?token=` 链接已无法直接访问数据。
- 后台故障修复：部署时误把 `/www/wwwroot/fundadmin/.env` 改成 `600 root`，PHP-FPM 以 `www` 运行读不到，导致 `/admin` 报数据库密码为空；已恢复为 `www:www 640`。邀请码页原先把 Rust 的 camelCase 响应直接交给 snake_case 视图，已改为在 `Account::invites` 统一映射，并去掉日期中的 `T`。
- 后台实测：用临时管理员会话访问 `/admin`、`/admin/accounts`、`/admin/invites` 均返回 200，页面标题和按钮文案正常；通过后台路径实际生成并作废了一个邀请码，返回 `ok`。临时会话文件已删除。重置密码、停用、撤销会话、删除账号仍未用真实管理员逐项点击；桌面端未接入账号，不受本次改动影响。
- 邀请码改为 6 位大写字母/数字（字符集排除易混淆的 `I O 0 1`），输入时自动转大写并忽略空格和连字符；服务端注册校验最低 6 位，生成时对唯一键冲突自动重试。前端输入框限制 6 位并提示“6 位字母或数字”。原 `FD-XXXX-XXXXXX` 正式邀请码已作废，新 6 位正式邀请码仍保存在 `/root/funddesk-first-invite.txt`。已用小写形式完成一次真实注册验证，随后删除测试账号。
