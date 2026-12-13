# Third-Party Notices

This project uses third-party software. This file is a summary, not a replacement for the full license texts.

## Application dependencies

| Component | License | Project |
| --- | --- | --- |
| Tauri | MIT OR Apache-2.0 | https://github.com/tauri-apps/tauri |
| React, React DOM | MIT | https://github.com/facebook/react |
| ECharts | Apache-2.0 | https://github.com/apache/echarts |
| zrender | BSD-3-Clause | https://github.com/ecomfe/zrender |
| TypeScript | Apache-2.0 | https://github.com/microsoft/TypeScript |
| Vite | MIT | https://github.com/vitejs/vite |

## Rust dependencies

The Rust dependency graph is predominantly MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0 and MPL-2.0. MPL-2.0 components identified in `Cargo.lock` include `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, `selectors`; their source is available from crates.io and the corresponding upstream repositories.

The web account service additionally uses `argon2` (MIT OR Apache-2.0), `hmac` (MIT OR Apache-2.0), `flate2` (MIT OR Apache-2.0) and `rand` (MIT OR Apache-2.0).

No GPL-only dependency was identified in the locked dependency graph on 2026-11-27. `r-efi` is offered under MIT OR Apache-2.0 OR LGPL-2.1-or-later; this project relies on the permissive options.

The Android frontend hot-update channel uses:

| Component | License | Project |
| --- | --- | --- |
| tauri-plugin-hotswap | MIT OR Apache-2.0 | https://github.com/denniskribl/tauri-plugin-hotswap |
| minisign-verify | MIT | https://github.com/jedisct1/rust-minisign-verify |

The temperature-card video export adds the following multimedia dependencies:

| Component | License | Project |
| --- | --- | --- |
| OpenH264 / openh264-sys2 | BSD-2-Clause | https://github.com/cisco/openh264 |
| mp4 | MIT | https://github.com/gpac/rust-mp4 |
| png | MIT OR Apache-2.0 | https://github.com/image-rs/image-png |
| base64 | MIT OR Apache-2.0 | https://github.com/marshallpierce/rust-base64 |
| calamine | MIT | https://github.com/tafia/calamine |
| tempfile | MIT OR Apache-2.0 | https://github.com/Stebalien/tempfile |

### OpenH264 and H.264 patent notice

FundDesk compiles the BSD-2-Clause OpenH264 source into the application to encode the
optional 15-second temperature-card video on the local machine. It does not bundle or
download Cisco's separately distributed binary module. Cisco's royalty coverage for the
AVC/H.264 patent portfolio applies to that Cisco-provided binary when it is downloaded by
the end user, not to copies built from source. The BSD-2-Clause license does not grant
patent rights. Anyone who distributes a build containing OpenH264 should independently
evaluate whether an AVC/H.264 patent portfolio license is required for their distribution.

OpenH264 source license:

```text
Copyright (c) 2013, Cisco Systems
All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice, this
  list of conditions and the following disclaimer in the documentation and/or
  other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Market data

No market data, fund database, NAV history, disclosure database or futures database is licensed under this repository's MIT license. Data is requested at runtime by each user's own machine from third-party sources and remains subject to those sources' terms. See `docs/guide/数据来源与开源合规.md`.

## Binary distribution

When distributing a built application, include this notice and the full license texts of the dependencies shipped in that binary. The exact dependency set can be regenerated from `Cargo.lock` and `pnpm-lock.yaml`.
