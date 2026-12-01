# 基金看板 v1.0.17 正式发布验收

- GitHub Release `464241711` 于北京时间 2026-12-01 11:29 公开发布。发布提交
  `d939404cc8473de78eac47a6ba4a735f5f981319`，标签 `v1.0.17` 指向同一提交。
- 发布流程 `46568192157` 的 meta、test-core、macOS bundle、Windows bundle 和
  publish 全部成功。主分支构建流程 `46568183364` 的 test-core 和双端 bundle 全部成功。
- 下载全部 9 个公开文件，验证 8 项 SHA-256、两份 minisign 文件签名及 trusted
  comment、3 份更新清单、线上 latest、macOS updater 归档版本和 DMG 校验。原始下载在
  `release/v1.0.17/`，机器可读校验脚本和输出在 `qa/v1.0.17-release/verify.py`、
  `qa/v1.0.17-release/verify.log`。
- macOS universal DMG SHA-256 为
  `26977645e97f4e4d3941a177d218c628daed0922eb5466f32f6953d0731eb3af`。公开 DMG
  已覆盖安装到 `/Applications/基金看板.app`，确认版本 1.0.17、ad-hoc 签名及
  arm64/x86_64 双架构；包未公证。
- Windows x64 NSIS SHA-256 为
  `a12f842aed32fa35548256d14a3caa142750534616323eec5f803d641304c239`。已在
  Parallels Windows 10 ARM 的 x64 仿真环境安装，确认版本 1.0.17、PE machine
  `0x8664` 与 Authenticode `NotSigned`。
- 两端隔离数据设置为 5 秒间隔，连续三轮无需点击，指数获取时间与基金估算检查时间均逐轮
  更新。该时段上证报价保持 3,651.21，因此以实际获取时间和检查时间作为刷新完成判据。
  两端右上角「刷新」与底部「马上刷新」均在下一周期到期前更新两类数据。
- 两端应用内「检查更新」显示「已是最新版本」。验收后恢复常规启动。macOS 覆盖截图能力
  本轮未用于像素级复核，界面结论来自实际安装、辅助功能树和隔离数据落盘时间。
- 发布前 `pnpm build`、`cargo fmt --all --check`、`cargo test --workspace --locked`
  和 `git diff --check` 通过；Rust 101 项通过、3 项按配置忽略。
