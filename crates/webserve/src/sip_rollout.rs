use mysql::prelude::Queryable;
use mysql::Pool;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::store::Store;
use crate::Ctx;

pub(crate) const SIP_ROLLOUT_POLICY_SETTING: &str = "sip_rollout_policy";
pub(crate) const SIP_ENTRY_MODE_ENV: &str = "FUNDDESK_SIP_ENTRY_MODE";
pub(crate) const SIP_INTERNAL_ACCOUNT_IDS_ENV: &str = "FUNDDESK_SIP_INTERNAL_ACCOUNT_IDS";
const MAX_INTERNAL_ACCOUNTS: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SipEntryMode {
    Off,
    Internal,
    All,
}

impl SipEntryMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Internal => "internal",
            Self::All => "all",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "disabled" | "false" | "0" => Some(Self::Off),
            "internal" | "allowlist" => Some(Self::Internal),
            "all" | "public" | "everyone" | "open" => Some(Self::All),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipRolloutPolicy {
    pub(crate) mode: SipEntryMode,
    pub(crate) internal_account_ids: BTreeSet<u64>,
}

impl Default for SipRolloutPolicy {
    fn default() -> Self {
        Self {
            mode: SipEntryMode::Off,
            internal_account_ids: BTreeSet::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SipRolloutPolicyDocument {
    mode: SipEntryMode,
    internal_account_ids: Vec<u64>,
}

impl SipRolloutPolicy {
    pub(crate) fn new(
        mode: SipEntryMode,
        internal_account_ids: impl IntoIterator<Item = u64>,
    ) -> Result<Self, String> {
        let mut validated = BTreeSet::new();
        for user_id in internal_account_ids {
            if user_id == 0 {
                return Err("内部账号 ID 必须为正整数。".to_string());
            }
            validated.insert(user_id);
            if validated.len() > MAX_INTERNAL_ACCOUNTS {
                return Err(format!(
                    "内部账号名单最多允许 {MAX_INTERNAL_ACCOUNTS} 个账号。"
                ));
            }
        }
        Ok(Self {
            mode,
            internal_account_ids: validated,
        })
    }

    pub(crate) fn from_env() -> Self {
        let mode = match crate::env_value(SIP_ENTRY_MODE_ENV) {
            Some(value) => SipEntryMode::parse(&value).unwrap_or_else(|| {
                eprintln!("{SIP_ENTRY_MODE_ENV} 无效，定投新入口按 off 处理");
                SipEntryMode::Off
            }),
            None => SipEntryMode::Off,
        };
        let ids = match crate::env_value(SIP_INTERNAL_ACCOUNT_IDS_ENV) {
            Some(value) => match parse_account_ids(&value) {
                Ok(ids) => ids,
                Err(error) => {
                    eprintln!("{SIP_INTERNAL_ACCOUNT_IDS_ENV} 无效，内部名单按空处理：{error}");
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        Self::new(mode, ids).unwrap_or_else(|error| {
            eprintln!("定投灰度初始策略无效，按全部关闭处理：{error}");
            Self::default()
        })
    }

    pub(crate) fn from_storage_json(value: &str) -> Result<Self, String> {
        let document: SipRolloutPolicyDocument = serde_json::from_str(value)
            .map_err(|error| format!("定投灰度策略 JSON 无效：{error}"))?;
        Self::new(document.mode, document.internal_account_ids)
    }

    pub(crate) fn to_storage_json(&self) -> String {
        serde_json::json!({
            "mode": self.mode.as_str(),
            "internalAccountIds": self.internal_account_ids.iter().copied().collect::<Vec<_>>(),
        })
        .to_string()
    }

    pub(crate) fn allows_new_entry(&self, user_id: u64) -> bool {
        match self.mode {
            SipEntryMode::All => true,
            SipEntryMode::Internal => self.internal_account_ids.contains(&user_id),
            SipEntryMode::Off => false,
        }
    }
}

fn parse_account_ids(value: &str) -> Result<Vec<u64>, String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let user_id = part
                .parse::<u64>()
                .map_err(|_| format!("账号 ID `{part}` 不是无符号整数"))?;
            if user_id == 0 {
                return Err("账号 ID 不能为 0".to_string());
            }
            Ok(user_id)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SipEntryCapabilities {
    pub(crate) build_enabled: bool,
    pub(crate) entry_enabled: bool,
    pub(crate) existing_access: bool,
}

pub(crate) fn resolve_capabilities(
    build_enabled: bool,
    policy: &SipRolloutPolicy,
    user_id: u64,
    has_existing_state: bool,
) -> SipEntryCapabilities {
    let entry_enabled = build_enabled && policy.allows_new_entry(user_id);
    SipEntryCapabilities {
        build_enabled,
        entry_enabled,
        existing_access: entry_enabled || has_existing_state,
    }
}

pub(crate) async fn capabilities(ctx: &Ctx, user_id: u64) -> SipEntryCapabilities {
    let build_enabled = ctx.config.sip_entry_build_enabled;
    let Some(store) = ctx.store.clone() else {
        return resolve_capabilities(
            build_enabled,
            &ctx.config.sip_rollout_policy,
            user_id,
            false,
        );
    };
    let fallback = ctx.config.sip_rollout_policy.clone();
    let result = tokio::task::spawn_blocking(move || {
        let policy_allows = match load_policy(&store, &fallback) {
            Ok(policy) => policy.allows_new_entry(user_id),
            Err(error) => {
                eprintln!(
                    "读取定投灰度策略失败，按关闭处理：{}",
                    crate::sip_worker::sanitize_log_text(&error)
                );
                false
            }
        };
        let existing = has_existing_sip_state(&store.pool(), user_id).unwrap_or_else(|error| {
            eprintln!(
                "读取已有定投状态失败，按不可用处理：{}",
                crate::sip_worker::sanitize_log_text(&error)
            );
            false
        });
        (policy_allows, existing)
    })
    .await;
    match result {
        Ok((policy_allows, existing)) => SipEntryCapabilities {
            build_enabled,
            entry_enabled: build_enabled && policy_allows,
            existing_access: (build_enabled && policy_allows) || existing,
        },
        Err(error) => {
            eprintln!(
                "定投灰度策略任务失败，按关闭处理：{}",
                crate::sip_worker::sanitize_log_text(&error.to_string())
            );
            SipEntryCapabilities {
                build_enabled,
                entry_enabled: false,
                existing_access: false,
            }
        }
    }
}

pub(crate) async fn has_existing_sip_fund_state(
    ctx: &Ctx,
    user_id: u64,
    fund_code: String,
) -> bool {
    let Some(store) = ctx.store.clone() else {
        return false;
    };
    let result = tokio::task::spawn_blocking(move || {
        has_existing_sip_fund_state_in_pool(&store.pool(), user_id, &fund_code)
    })
    .await;
    match result {
        Ok(Ok(exists)) => exists,
        Ok(Err(error)) => {
            eprintln!(
                "读取已有基金定投资格失败，按不可用处理：{}",
                crate::sip_worker::sanitize_log_text(&error)
            );
            false
        }
        Err(error) => {
            eprintln!(
                "读取已有基金定投资格任务失败，按不可用处理：{}",
                crate::sip_worker::sanitize_log_text(&error.to_string())
            );
            false
        }
    }
}

pub(crate) fn load_policy(
    store: &Store,
    fallback: &SipRolloutPolicy,
) -> Result<SipRolloutPolicy, String> {
    match store.get_setting(SIP_ROLLOUT_POLICY_SETTING)? {
        Some(setting) => SipRolloutPolicy::from_storage_json(&setting.value),
        None => Ok(fallback.clone()),
    }
}

pub(crate) fn has_existing_sip_state(pool: &Pool, user_id: u64) -> Result<bool, String> {
    let mut connection = pool.get_conn().map_err(|error| error.to_string())?;
    let exists: Option<u8> = connection
        .exec_first(
            "SELECT (EXISTS(SELECT 1 FROM sip_account_state WHERE user_id = ?) \
                OR EXISTS(SELECT 1 FROM sip_plans WHERE user_id = ?) \
                OR EXISTS(SELECT 1 FROM sip_manual_baselines WHERE user_id = ?) \
                OR EXISTS(SELECT 1 FROM sip_batches WHERE user_id = ?)) AS has_state",
            (user_id, user_id, user_id, user_id),
        )
        .map_err(|error| error.to_string())?;
    Ok(exists.unwrap_or(0) != 0)
}

fn has_existing_sip_fund_state_in_pool(
    pool: &Pool,
    user_id: u64,
    fund_code: &str,
) -> Result<bool, String> {
    let mut connection = pool.get_conn().map_err(|error| error.to_string())?;
    let exists: Option<u8> = connection
        .exec_first(
            "SELECT (EXISTS(SELECT 1 FROM sip_plans WHERE user_id = ? AND fund_code = ?) \
                OR EXISTS(SELECT 1 FROM sip_manual_baselines \
                          WHERE user_id = ? AND fund_code = ?) \
                OR EXISTS(SELECT 1 FROM sip_batches \
                          WHERE user_id = ? AND fund_code = ?)) AS has_state",
            (user_id, fund_code, user_id, fund_code, user_id, fund_code),
        )
        .map_err(|error| error.to_string())?;
    Ok(exists.unwrap_or(0) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_is_single_json_document_and_requires_explicit_ids() {
        let policy = SipRolloutPolicy::new(SipEntryMode::Internal, [11, 22, 11]).unwrap();
        let encoded = policy.to_storage_json();
        assert_eq!(
            SipRolloutPolicy::from_storage_json(&encoded).unwrap(),
            policy
        );
        assert!(policy.allows_new_entry(11));
        assert!(!policy.allows_new_entry(33));
        assert!(!SipRolloutPolicy::default().allows_new_entry(11));
        assert!(SipRolloutPolicy::new(SipEntryMode::Internal, [0]).is_err());

        let all = SipRolloutPolicy::new(SipEntryMode::All, []).unwrap();
        assert!(all.allows_new_entry(11));
        assert!(all.allows_new_entry(123_456_789));
        let encoded = all.to_storage_json();
        assert_eq!(SipRolloutPolicy::from_storage_json(&encoded).unwrap(), all);
        assert_eq!(SipEntryMode::parse("all"), Some(SipEntryMode::All));
        assert_eq!(SipEntryMode::parse("public"), Some(SipEntryMode::All));
    }

    #[test]
    fn build_switch_only_controls_new_entry_not_existing_compatibility() {
        let internal = SipRolloutPolicy::new(SipEntryMode::Internal, [7]).unwrap();
        let enabled = resolve_capabilities(true, &internal, 7, false);
        assert!(enabled.build_enabled);
        assert!(enabled.entry_enabled);
        assert!(enabled.existing_access);

        let no_build = resolve_capabilities(false, &internal, 7, true);
        assert!(!no_build.build_enabled);
        assert!(!no_build.entry_enabled);
        assert!(no_build.existing_access);

        let outsider = resolve_capabilities(true, &internal, 8, false);
        assert!(!outsider.entry_enabled);
        assert!(!outsider.existing_access);

        let all = SipRolloutPolicy::new(SipEntryMode::All, []).unwrap();
        let public_user = resolve_capabilities(true, &all, 8, false);
        assert!(public_user.build_enabled);
        assert!(public_user.entry_enabled);
        assert!(public_user.existing_access);
        let no_build_all = resolve_capabilities(false, &all, 8, false);
        assert!(!no_build_all.entry_enabled);
        assert!(!no_build_all.existing_access);
    }

    #[test]
    fn env_account_list_rejects_partial_invalid_values() {
        assert_eq!(parse_account_ids("1, 2,3").unwrap(), vec![1, 2, 3]);
        assert!(parse_account_ids("1,abc,3").is_err());
        assert!(parse_account_ids("1,0,3").is_err());
        assert!(parse_account_ids(" , ").unwrap().is_empty());
    }
}
