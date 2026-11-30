# FundDesk v1.0.13 release verification

- GitHub Actions workflow: `46352267536`
- Workflow result: success; `meta`, `test-core`, both bundle jobs and `publish` completed successfully.
- Release: https://github.com/JazZ301/FundDesk/releases/tag/v1.0.13
- Published: 2026-11-30 12:22:33 CST, public, not a draft or prerelease.
- Published assets: 9
- SHA-256 entries checked: 8
- Updater manifests checked: `latest.json`, `latest-cn.json`, `latest-cn-v1.0.1.json`
- Live `releases/latest/download/latest.json` is byte-identical to the downloaded `latest.json`.

## Artifact hashes

```text
dded1f99a62129208f3790d476b2ff14457f8aa11d94438619e8fa9bad1c767d  FundDesk-1.0.13-macOS-universal.dmg
9e700690c7076e415363ca299701eae1981657e28986d8edadf06d279c560e69  FundDesk-1.0.13-Windows-x64-setup.exe
726e87038a1bf62462be737c00dec2dd9ace62add7d37993d390a080ca1ec843  FundDesk-1.0.13-macOS-universal.app.tar.gz
```

## Manifest and signature checks

- All three manifests declare version `1.0.13`, use the release-note text verbatim, and reference signatures identical to the published `.sig` assets.
- Both `.sig` trusted comments declare `version:1.0.13`.
- Verified both updater assets with `minisign` and the app's built-in public key.
- macOS updater archive contains `CFBundleShortVersionString` `1.0.13`; DMG image verification is valid.

## Installed application checks

- macOS: installed the official universal DMG into `/Applications/基金看板.app`; version `1.0.13`, `x86_64 arm64`, ad-hoc signature valid, and installed executable hash equals the updater archive executable.
- macOS with isolated demo data: settings → about shows `1.0.13` and `已是最新版本`; market center shows the stable 5+4 market-index layout; no data from the user's normal profile was displayed.
- Windows: official x64 NSIS installed over the previous version in Parallels Windows 10 ARM64 x64 emulation. Installer and app version `1.0.13`, PE machine `0x8664`, Authenticode status `NotSigned`.
- Windows with isolated demo data: settings → about shows `1.0.13` and `已是最新版本`; fund detail has the compact local-holdings row; market center and MACD dual chart render correctly.
- Normal data instances were restored after verification.

## Screenshots

- `macos-market.png`, `macos-about.png`
- `windows-market.png`, `windows-detail.png`, `windows-about.png`, `windows-macd.png`
