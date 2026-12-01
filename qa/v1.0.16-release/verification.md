# 基金看板 v1.0.16 正式发布验收

- GitHub Release `464188133` 于北京时间 2026-12-01 10:13:48 公开发布。发布提交 `f65772e4547ce03f9347290e7f30c3f7c42a42b2`，发布流程 `46558749660` 和主分支构建 `46558749507` 均成功。
- 下载全部 9 个公开文件，验证 8 项 SHA-256、两份 updater minisign 签名、3 份更新清单、线上 latest.json、macOS updater 归档版本及 DMG。原始下载在本机 `release/v1.0.16/`。
- macOS universal DMG SHA-256 为 `329d69d5577b194c10165d24aa646dd4df7123565b62010a7aa75405feeb5766`。已从 DMG 安装并核对 1.0.16、ad-hoc 签名及 arm64/x86_64 双架构。包未公证。
- Windows x64 NSIS SHA-256 为 `04dbb5ce5ccdc6c8240230f1f4d45f571c7a2463fbd2592dedbad11d7364a60e`。已在 Parallels Windows 10 ARM 的 x64 仿真环境安装并核对 1.0.16、PE machine `0x8664` 与 Authenticode `NotSigned`。
- 隔离演示持仓中，macOS 两次手动刷新使上证指数依次从 3,659.35 更新至 3,660.21、3,659.68。Windows 依次从 3,659.39 更新至 3,660.21、3,659.68。四次点击均写入新的基金估算检查时间，且发生在下一次自动刷新之前。
- 两端均通过应用内「检查更新」，显示「已是最新版本」，随后恢复常规启动。发布前 Rust 测试 99 项通过、3 项忽略，前端构建、格式和差异检查通过。
