# FundDesk v1.0.12 release verification

- GitHub Actions workflow: `46341703419`
- Workflow result: success
- Release: https://github.com/JazZ301/FundDesk/releases/tag/v1.0.12
- Published assets: 9
- SHA-256 entries checked: 8
- Updater manifests checked: `latest.json`, `latest-cn.json`, `latest-cn-v1.0.1.json`

## Artifact hashes

```text
fc23d01287b45a3e2476d167ba040738dfae61aa60cc8bec2461ae828d8dba23  FundDesk-1.0.12-macOS-universal.dmg
013be283a618a9eff7a46707434e77dda0205f4159e1ccd16c562b3328f263c3  FundDesk-1.0.12-Windows-x64-setup.exe
```

## Installed application checks

- macOS: version 1.0.12, `x86_64 arm64`, ad-hoc signature, DMG image valid.
- Windows: installer and application version 1.0.12, PE machine `0x8664`, installer Authenticode status `NotSigned`.
- Windows countdown: observed `10` through `1`, then automatic reset to `10`.
- Windows manual refresh: clicked at remaining `5` seconds, observed reset to `10`.
