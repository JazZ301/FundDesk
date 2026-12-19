use std::sync::atomic::Ordering;
use std::sync::Arc;

use funddesk_core::model::Board;

use crate::sip_repo::{SipCacheInvalidator, SipCacheKey, SipRepository};
use crate::store::Store;
use crate::{Ctx, WebUser};

pub(crate) fn refresh_user_board(
    store: &Store,
    user: &WebUser,
    user_id: u64,
    revision: u64,
) -> Result<(), String> {
    if user.dirty.load(Ordering::Relaxed) {
        return Ok(());
    }
    let account = store
        .account_by_id(user_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "账号不存在。".to_string())?;
    let Some(board_json) = store.load_board(&account.board_key)? else {
        return Ok(());
    };
    let board: Board =
        serde_json::from_str(&board_json).map_err(|error| format!("看板格式无效：{error}"))?;
    let repository = SipRepository::new(store.pool());
    let projections = repository
        .account_projections(user_id)
        .map_err(|error| error.to_string())?;
    let merged = crate::sip_sync::apply_sip_projections(&board, &projections);
    let merged_json =
        serde_json::to_string(&merged).map_err(|error| format!("看板序列化失败：{error}"))?;
    {
        let mut guard = user
            .state
            .board
            .lock()
            .map_err(|_| "看板缓存锁定失败。".to_string())?;
        *guard = merged.clone();
    }
    let _ = user.state.storage.save(&merged);
    crate::seed_user_hashes(user, &merged_json);
    user.sip_revision.store(revision, Ordering::Relaxed);
    Ok(())
}

pub(crate) struct CtxSipCacheInvalidator {
    ctx: Arc<Ctx>,
}

impl CtxSipCacheInvalidator {
    pub(crate) fn new(ctx: Arc<Ctx>) -> Self {
        Self { ctx }
    }
}

impl SipCacheInvalidator for CtxSipCacheInvalidator {
    fn invalidate(&self, key: &SipCacheKey) -> Result<(), String> {
        let SipCacheKey::Account { user_id } = *key;
        let store = self
            .ctx
            .store
            .as_ref()
            .ok_or_else(|| "账号存储不可用。".to_string())?;
        let cached_user = {
            let users = self
                .ctx
                .users
                .lock()
                .map_err(|_| "账号会话缓存不可用。".to_string())?;
            users.get(&Ctx::account_key(user_id)).cloned()
        };
        let board_key = match &cached_user {
            Some(user) => user.board_key.clone(),
            None => store
                .account_by_id(user_id)
                .map_err(|error| error.to_string())?
                .map(|account| account.board_key)
                .ok_or_else(|| "账号不存在。".to_string())?,
        };
        if let Some(redis) = &self.ctx.redis {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let redis = redis.clone();
                let redis_key = format!("funddesk:board:{board_key}");
                handle.spawn(async move {
                    let _ = redis.del(&redis_key).await;
                });
            }
        }
        if let Some(user) = cached_user {
            if !user.dirty.load(Ordering::Relaxed) {
                let repository = SipRepository::new(store.pool());
                let revision = repository
                    .projection_revision(user_id)
                    .map_err(|error| error.to_string())?;
                refresh_user_board(store, &user, user_id, revision)?;
            }
        }
        Ok(())
    }
}
