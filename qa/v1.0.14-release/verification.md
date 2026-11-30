# FundDesk v1.0.14 发布验证

- 正式发布于北京时间 2026-11-30 22:57:08。GitHub Release ID 为 `463523337`，标签 `v1.0.14` 指向 `2c46badb744a9c3239f41a60c3afc25f4b1801cf`。
- 发布流程 `46442583669` 与主分支构建 `46442584682` 均成功。前端生产构建通过，Rust workspace 97 项通过、3 项忽略。受控界面回归覆盖盘中估算延迟、净值失败、日韩指数预取与缓存回退。
- 公开发布 9 个资产。8 条 SHA-256 全部通过。三份更新清单的版本、说明、资产路径与签名均核对通过。两端 updater 签名均通过应用内置公钥验证，线上最新清单与发布文件逐字节相同。
- macOS 从公开 DMG 安装到 `/Applications/基金看板.app`。镜像、应用 ad-hoc 签名、`arm64 x86_64` 架构与 `1.0.14` 版本均核对通过。22:57 用虚构持仓验证收盘文案与普通样式，悬停显示 3 只基金及 `2026-11-27 14:55:00`。行情中心两项指数均显示报价，手动检查更新显示「已是最新版本」。
- Windows 公开 NSIS 包已在 Parallels Windows 10 ARM 的 x64 仿真环境安装。应用版本为 `1.0.14`，PE machine 为 `0x8664`，安装器 Authenticode 状态为 `NotSigned`。22:57 用相同虚构持仓验证收盘文案与普通样式、日韩指数报价、手动检查更新。
- 验证结束后，两端均恢复常规数据启动。本目录截图均使用隔离的虚构持仓。

## 公开安装包与归档校验和

```text
c4b68e0401391d449e21d8eee56a8a0c03a4a0507da1da444a784241c17dd8cd  FundDesk-1.0.14-Windows-x64-setup.exe
5af60cf784bdbfa2e55172ae9e8ad3f2f8bf963159d98a89a2144bc46ae56b89  FundDesk-1.0.14-macOS-universal.app.tar.gz
75a43c5fc9f80c5fe7bac0d83d0287681eb819b64265e144ef6bc6c01ab3f743  FundDesk-1.0.14-macOS-universal.dmg
```
