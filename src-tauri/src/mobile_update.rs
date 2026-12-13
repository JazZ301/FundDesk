use std::future::Future;
use std::pin::Pin;

use tauri::plugin::TauriPlugin;
use tauri::Runtime;
use tauri_plugin_hotswap::{Error, HotswapBuilder, HotswapManifest, HotswapResolver, HttpResolver};

use crate::update_key::minisign_public_key;

const DEFAULT_MANIFEST_URL: &str = "https://fund.52310.cn/mobile-update/android/latest.json";
const MAX_BUNDLE_BYTES: u64 = 32 * 1024 * 1024;

struct OptionalHttpResolver {
    inner: HttpResolver,
}

impl OptionalHttpResolver {
    fn new(endpoint: impl Into<String>) -> Self {
        Self {
            inner: HttpResolver::new(endpoint),
        }
    }
}

impl HotswapResolver for OptionalHttpResolver {
    fn check(
        &self,
        context: &tauri_plugin_hotswap::CheckContext,
    ) -> Pin<
        Box<
            dyn Future<Output = tauri_plugin_hotswap::error::Result<Option<HotswapManifest>>>
                + Send,
        >,
    > {
        let request = self.inner.check(context);
        Box::pin(async move {
            match request.await {
                Ok(manifest) => Ok(manifest),
                // The web host falls back to index.html for unknown paths, so an
                // unpublished manifest arrives as 200 + HTML rather than 404.
                Err(Error::Http { status: 404, .. }) | Err(Error::InvalidManifest(_)) => Ok(None),
                Err(error) => Err(error),
            }
        })
    }
}

pub fn install<R: Runtime>(
    context: tauri::Context<R>,
) -> Result<(TauriPlugin<R, serde_json::Value>, tauri::Context<R>), String> {
    let endpoint = option_env!("FUNDESK_MOBILE_UPDATE_ENDPOINT")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(DEFAULT_MANIFEST_URL)
        .trim()
        .to_string();
    let configured_pubkey = context
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|value| value.get("pubkey"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "缺少 updater 公钥，无法启用移动端热更新".to_string())?;
    let pubkey = minisign_public_key(configured_pubkey)?;

    HotswapBuilder::new(pubkey)
        .resolver(OptionalHttpResolver::new(endpoint.clone()))
        .max_bundle_size(MAX_BUNDLE_BYTES)
        .require_https(endpoint.starts_with("https://"))
        .max_retries(2)
        .max_retained_versions(2)
        .build(context)
        .map_err(|error| format!("移动端热更新初始化失败：{error}"))
}
