use crate::auth::DeviceInfo;
use mysql::prelude::*;
use mysql::{Pool, TxOpts};
use serde::Serialize;

pub const MAX_REGISTRATIONS_PER_IP: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterAccountError {
    IpLimit,
    Message(String),
}

impl From<String> for RegisterAccountError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for RegisterAccountError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

#[derive(Clone)]
pub struct Store {
    pool: Pool,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub id: u64,
    pub phone: String,
    pub password_hash: String,
    pub board_key: String,
    pub status: i8,
    pub must_change_password: bool,
    pub temp_password_expired: bool,
    pub board_version: u64,
    pub last_sync_at: Option<String>,
    pub last_sync_at_unix: Option<i64>,
    pub last_sync_hash: String,
    pub failed_attempts: u32,
    pub locked: bool,
    pub locked_until: Option<String>,
    pub last_login_at: Option<String>,
    pub created_at: String,
    pub consent_version: String,
    pub board_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct SessionRow {
    pub id: u64,
    #[allow(dead_code)]
    pub user_id: u64,
    pub device_hash: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotMeta {
    pub version: u64,
    pub bytes: u64,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HoldingBoardRow {
    pub user_id: u64,
    pub phone: String,
    pub board_key: String,
    pub board_json: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteRow {
    pub id: u64,
    pub code_prefix: String,
    pub max_uses: u32,
    pub used_count: u32,
    pub used_by_user_id: Option<u64>,
    pub status: i8,
    pub note: String,
    pub created_by: String,
    pub expires_at: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    #[serde(skip_serializing)]
    pub code_cipher: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub code_state: String,
}

#[derive(Clone, Debug)]
pub struct LoginLogEntry {
    pub user_id: Option<u64>,
    pub phone: String,
    pub device: DeviceInfo,
    pub result: String,
    pub reason: String,
    pub session_id: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct AppSetting {
    pub value: String,
    pub updated_at: String,
    pub updated_by: String,
}

const DEVICE_UPSERT_SQL: &str = "INSERT INTO app_devices (device_hash, user_id, \
    first_seen_at, last_seen_at, user_agent, ip_hash, device_model, os_name, os_version, \
    app_version, ip) VALUES (?, ?, NOW(3), NOW(3), ?, ?, ?, ?, ?, ?, ?) \
    ON DUPLICATE KEY UPDATE last_seen_at = NOW(3), \
    user_agent = IF(VALUES(user_agent) <> '', VALUES(user_agent), user_agent), \
    ip_hash = VALUES(ip_hash), \
    device_model = IF(VALUES(device_model) <> '', VALUES(device_model), device_model), \
    os_name = IF(VALUES(os_name) <> '', VALUES(os_name), os_name), \
    os_version = IF(VALUES(os_version) <> '', VALUES(os_version), os_version), \
    app_version = IF(VALUES(app_version) <> '', VALUES(app_version), app_version), \
    ip = IF(VALUES(ip) <> '', VALUES(ip), ip)";

impl Store {
    pub fn connect(url: &str) -> Result<Self, String> {
        let options = mysql::Opts::from_url(url).map_err(|error| error.to_string())?;
        let options = mysql::OptsBuilder::from_opts(options)
            .init(vec!["SET NAMES utf8mb4 COLLATE utf8mb4_unicode_ci"])
            .pool_opts(
                mysql::PoolOpts::default()
                    .with_constraints(mysql::PoolConstraints::new(2, 32).expect("valid pool")),
            );
        let pool = Pool::new(options).map_err(|error| error.to_string())?;
        Ok(Self { pool })
    }

    pub(crate) fn pool(&self) -> Pool {
        self.pool.clone()
    }

    pub fn ensure_schema(&self) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        for statement in SCHEMA {
            connection
                .exec_drop(*statement, ())
                .map_err(|error| format!("初始化账号表失败：{error}"))?;
        }
        for (table, column, ddl) in [
            (
                "app_sessions",
                "device_hash",
                "ALTER TABLE app_sessions ADD COLUMN device_hash CHAR(64) NOT NULL DEFAULT '' \
                 AFTER ip_hash, ADD KEY idx_session_device (device_hash)",
            ),
            (
                "app_invites",
                "code_cipher",
                "ALTER TABLE app_invites ADD COLUMN code_cipher VARCHAR(128) NULL AFTER code_prefix",
            ),
            (
                "app_invites",
                "used_by_user_id",
                "ALTER TABLE app_invites ADD COLUMN used_by_user_id BIGINT UNSIGNED NULL AFTER used_count",
            ),
            (
                "app_devices",
                "device_model",
                "ALTER TABLE app_devices ADD COLUMN device_model VARCHAR(80) NOT NULL DEFAULT '' \
                 AFTER user_agent",
            ),
            (
                "app_devices",
                "os_name",
                "ALTER TABLE app_devices ADD COLUMN os_name VARCHAR(32) NOT NULL DEFAULT '' \
                 AFTER device_model",
            ),
            (
                "app_devices",
                "os_version",
                "ALTER TABLE app_devices ADD COLUMN os_version VARCHAR(32) NOT NULL DEFAULT '' \
                 AFTER os_name",
            ),
            (
                "app_devices",
                "app_version",
                "ALTER TABLE app_devices ADD COLUMN app_version VARCHAR(32) NOT NULL DEFAULT '' \
                 AFTER os_version",
            ),
            (
                "app_devices",
                "ip",
                "ALTER TABLE app_devices ADD COLUMN ip VARCHAR(45) NOT NULL DEFAULT '' AFTER ip_hash",
            ),
            (
                "app_users",
                "registration_ip_hash",
                "ALTER TABLE app_users ADD COLUMN registration_ip_hash CHAR(64) NOT NULL DEFAULT '' \
                 AFTER consent_version, ADD KEY idx_user_registration_ip (registration_ip_hash)",
            ),
        ] {
            let exists = connection
                .exec_first::<u8, _, _>(
                    "SELECT 1 FROM information_schema.COLUMNS \
                     WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND COLUMN_NAME = ? LIMIT 1",
                    (table, column),
                )
                .map_err(|error| format!("检查账号表字段失败：{error}"))?;
            if exists.is_none() {
                connection
                    .exec_drop(ddl, ())
                    .map_err(|error| format!("升级账号表字段 {table}.{column} 失败：{error}"))?;
            }
        }
        connection
            .exec_drop(
                "UPDATE app_users a \
                 SET a.registration_ip_hash = COALESCE((\
                   SELECT l.ip_hash FROM app_login_logs l \
                   WHERE l.user_id = a.id AND l.result = 'registered' AND l.ip_hash <> '' \
                   ORDER BY l.created_at ASC, l.id ASC LIMIT 1\
                 ), (\
                   SELECT d.ip_hash FROM app_devices d \
                   WHERE d.user_id = a.id AND d.ip_hash <> '' \
                   ORDER BY d.first_seen_at ASC, d.id ASC LIMIT 1\
                 ), '') \
                 WHERE a.registration_ip_hash = ''",
                (),
            )
            .map_err(|error| format!("回填账号注册 IP 摘要失败：{error}"))?;
        connection
            .exec_drop(
                "INSERT INTO app_registration_ip_limits \
                 (ip_hash, registered_count, created_at, updated_at) \
                 SELECT registration_ip_hash, COUNT(*), MIN(created_at), MAX(updated_at) \
                 FROM app_users WHERE registration_ip_hash <> '' \
                 GROUP BY registration_ip_hash \
                 ON DUPLICATE KEY UPDATE \
                 registered_count = GREATEST(registered_count, VALUES(registered_count)), \
                 updated_at = GREATEST(updated_at, VALUES(updated_at))",
                (),
            )
            .map_err(|error| format!("回填注册 IP 限额失败：{error}"))?;
        crate::sip_store::ensure_schema(&mut connection)?;
        Ok(())
    }

    pub fn load_board(&self, hash: &str) -> Result<Option<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<String, _, _>(
                "SELECT board_json FROM web_users WHERE BINARY token_hash = BINARY ? LIMIT 1",
                (hash,),
            )
            .map_err(|error| error.to_string())
    }

    /// 读取所有已注册账号的已同步看板；匿名会话不纳入管理员统计。
    pub fn holding_boards(&self) -> Result<Vec<HoldingBoardRow>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .query::<HoldingBoardRow, _>(
                "SELECT a.id, a.phone, a.board_key, w.board_json \
                 FROM app_users a \
                 JOIN web_users w ON BINARY w.token_hash = BINARY a.board_key \
                 WHERE a.status <> 2 AND w.board_json IS NOT NULL AND w.board_json <> ''",
            )
            .map_err(|error| error.to_string())
    }

    pub fn save(&self, hash: &str, board: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?) \
                 ON DUPLICATE KEY UPDATE board_json = VALUES(board_json), \
                 board_bytes = VALUES(board_bytes), updated_at = CURRENT_TIMESTAMP(3)",
                (hash, board, board.len()),
            )
            .map_err(|error| error.to_string())
    }

    /// 乐观写回看板：只有库里的内容仍是读取时的 `expected` 才更新，
    /// 避免后台回填（例如补净值快照）覆盖并发同步写入的新持仓。
    pub fn save_board_if_unchanged(
        &self,
        hash: &str,
        expected: &str,
        board: &str,
    ) -> Result<bool, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "UPDATE web_users SET board_json = ?, board_bytes = ?, \
                 updated_at = CURRENT_TIMESTAMP(3) \
                 WHERE BINARY token_hash = BINARY ? AND BINARY board_json = BINARY ?",
                (board, board.len(), hash, expected),
            )
            .map_err(|error| error.to_string())?;
        Ok(connection.affected_rows() > 0)
    }

    pub fn hashes(&self) -> Result<Vec<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .query::<String, _>("SELECT token_hash FROM web_users")
            .map_err(|error| error.to_string())
    }

    pub fn load_files(&self, hash: &str) -> Result<Vec<(String, String)>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec::<(String, String), _, _>(
                "SELECT name, content FROM web_user_files WHERE BINARY token_hash = BINARY ?",
                (hash,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn save_file(&self, hash: &str, name: &str, content: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO web_user_files (token_hash, name, content) VALUES (?, ?, ?) \
                 ON DUPLICATE KEY UPDATE content = VALUES(content), \
                 updated_at = CURRENT_TIMESTAMP(3)",
                (hash, name, content),
            )
            .map_err(|error| error.to_string())
    }

    /// 回收一个从未写入真实持仓的空会话，避免匿名会话把 500 个名额占满。
    pub fn evict_one_empty(&self, max_bytes: usize) -> Result<Option<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        let hash = connection
            .exec_first::<String, _, _>(
                "SELECT token_hash FROM web_users WHERE board_bytes <= ? \
                 ORDER BY last_seen_at ASC LIMIT 1",
                (max_bytes,),
            )
            .map_err(|error| error.to_string())?;
        if let Some(hash) = &hash {
            connection
                .exec_drop(
                    "DELETE FROM web_user_files WHERE BINARY token_hash = BINARY ?",
                    (hash,),
                )
                .map_err(|error| error.to_string())?;
            connection
                .exec_drop(
                    "DELETE FROM web_users WHERE BINARY token_hash = BINARY ?",
                    (hash,),
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(hash)
    }

    pub fn touch(&self, hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE web_users SET last_seen_at = CURRENT_TIMESTAMP(3) WHERE BINARY token_hash = BINARY ?",
                (hash,),
            );
        }
    }

    pub fn audit(&self, actor: &str, action: &str, target: &str, detail: &str, ip_hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "INSERT INTO app_audit (actor, action, target, detail, ip_hash, created_at) \
                 VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP(3))",
                (actor, action, target, detail, ip_hash),
            );
        }
    }

    pub fn count_accounts(&self) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .query_first::<u64, _>("SELECT COUNT(*) FROM app_users WHERE status <> 2")
            .map(|value| value.unwrap_or(0))
            .map_err(|error| error.to_string())
    }

    pub fn registration_ip_available(&self, ip_hash: &str) -> Result<bool, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        let count = connection
            .exec_first::<u32, _, _>(
                "SELECT registered_count FROM app_registration_ip_limits \
                 WHERE ip_hash = ? LIMIT 1",
                (ip_hash,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        Ok(count < MAX_REGISTRATIONS_PER_IP)
    }

    pub fn account_by_phone(&self, phone: &str) -> Result<Option<Account>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<Account, _, _>(
                &format!("{} WHERE a.phone = ? LIMIT 1", account_select()),
                (phone,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn account_by_id(&self, id: u64) -> Result<Option<Account>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<Account, _, _>(
                &format!("{} WHERE a.id = ? LIMIT 1", account_select()),
                (id,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn get_setting(&self, name: &str) -> Result<Option<AppSetting>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<(String, String, String), _, _>(
                "SELECT value, DATE_FORMAT(updated_at, '%Y-%m-%d %H:%i:%s'), updated_by \
                 FROM app_settings WHERE name = ? LIMIT 1",
                (name,),
            )
            .map(|row| {
                row.map(|(value, updated_at, updated_by)| AppSetting {
                    value,
                    updated_at,
                    updated_by,
                })
            })
            .map_err(|error| error.to_string())
    }

    pub fn set_setting(&self, name: &str, value: &str, actor: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO app_settings (name, value, updated_at, updated_by) \
                 VALUES (?, ?, NOW(3), ?) \
                 ON DUPLICATE KEY UPDATE value = VALUES(value), \
                 updated_at = NOW(3), updated_by = VALUES(updated_by)",
                (name, value, actor),
            )
            .map_err(|error| error.to_string())
    }

    pub fn ensure_setting(&self, name: &str, value: &str, actor: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT IGNORE INTO app_settings (name, value, updated_at, updated_by) \
                 VALUES (?, ?, NOW(3), ?)",
                (name, value, actor),
            )
            .map_err(|error| error.to_string())
    }

    pub fn register_account(
        &self,
        phone: &str,
        password_hash: &str,
        board_key: &str,
        consent_version: &str,
        invite_hmac: Option<&str>,
        empty_board: &str,
        device: &DeviceInfo,
        registration_ip_hash: &str,
        require_invite: bool,
    ) -> Result<u64, RegisterAccountError> {
        let mut tx = self
            .pool
            .start_transaction(TxOpts::default())
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?;

        if require_invite && invite_hmac.is_none() {
            tx.rollback().ok();
            return Err("当前注册方式需要邀请码。".into());
        }
        let stored_mode = tx
            .exec_first::<String, _, _>(
                "SELECT value FROM app_settings WHERE name = 'registration_mode' FOR UPDATE",
                (),
            )
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?
            .unwrap_or_else(|| "invite".to_string());
        if stored_mode == "closed" {
            tx.rollback().ok();
            return Err("当前暂未开放注册。".into());
        }
        let invite_required = stored_mode == "invite";
        if invite_required != require_invite {
            tx.rollback().ok();
            return Err("注册方式已变化，请刷新页面后重试。".into());
        }

        tx.exec_drop(
            "INSERT INTO app_registration_ip_limits \
             (ip_hash, registered_count, created_at, updated_at) \
             VALUES (?, 0, NOW(3), NOW(3)) \
             ON DUPLICATE KEY UPDATE ip_hash = VALUES(ip_hash)",
            (registration_ip_hash,),
        )
        .map_err(|error| RegisterAccountError::Message(error.to_string()))?;
        let registered_from_ip = tx
            .exec_first::<u32, _, _>(
                "SELECT registered_count FROM app_registration_ip_limits \
                 WHERE ip_hash = ? FOR UPDATE",
                (registration_ip_hash,),
            )
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?
            .unwrap_or(0);
        if registered_from_ip >= MAX_REGISTRATIONS_PER_IP {
            tx.rollback().ok();
            return Err(RegisterAccountError::IpLimit);
        }

        let mut consumed_invite_id: Option<u64> = None;
        if let Some(hmac) = invite_hmac {
            let invite = tx
                .exec_first::<(u64, u32, u32), _, _>(
                    "SELECT id, used_count, max_uses FROM app_invites \
                     WHERE code_hmac = ? AND status = 1 AND expires_at > NOW() FOR UPDATE",
                    (hmac,),
                )
                .map_err(|error| RegisterAccountError::Message(error.to_string()))?;
            let Some((invite_id, used, max)) = invite else {
                return Err("邀请码无效、已过期或已用完。".into());
            };
            if used >= max {
                return Err("邀请码已用完。".into());
            }
            consumed_invite_id = Some(invite_id);
            tx.exec_drop(
                "UPDATE app_invites SET used_count = used_count + 1 WHERE id = ?",
                (invite_id,),
            )
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?;
        }

        tx.exec_drop(
            "INSERT INTO app_users (phone, password_hash, board_key, status, \
             must_change_password, board_version, consent_version, consented_at, \
             registration_ip_hash) \
             VALUES (?, ?, ?, 1, 0, 0, ?, NOW(3), ?)",
            (
                phone,
                password_hash,
                board_key,
                consent_version,
                registration_ip_hash,
            ),
        )
        .map_err(|error| RegisterAccountError::Message(friendly_duplicate(error.to_string())))?;
        let user_id = tx.last_insert_id().ok_or_else(|| {
            RegisterAccountError::Message("创建账号失败：未返回用户 ID。".to_string())
        })?;

        if let Some(invite_id) = consumed_invite_id {
            tx.exec_drop(
                "UPDATE app_invites SET used_by_user_id = ?, last_used_at = NOW(3) WHERE id = ?",
                (user_id, invite_id),
            )
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?;
        }

        tx.exec_drop(
            "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE board_json = VALUES(board_json), \
             board_bytes = VALUES(board_bytes), updated_at = CURRENT_TIMESTAMP(3)",
            (board_key, empty_board, empty_board.len()),
        )
        .map_err(|error| RegisterAccountError::Message(error.to_string()))?;

        tx.exec_drop(
            DEVICE_UPSERT_SQL,
            (
                &device.hash,
                user_id,
                &device.user_agent,
                &device.ip_hash,
                &device.model,
                &device.os_name,
                &device.os_version,
                &device.app_version,
                &device.ip,
            ),
        )
        .map_err(|error| RegisterAccountError::Message(error.to_string()))?;

        tx.exec_drop(
            "UPDATE app_registration_ip_limits \
             SET registered_count = registered_count + 1, updated_at = NOW(3) \
             WHERE ip_hash = ?",
            (registration_ip_hash,),
        )
        .map_err(|error| RegisterAccountError::Message(error.to_string()))?;

        tx.commit()
            .map_err(|error| RegisterAccountError::Message(error.to_string()))?;
        Ok(user_id)
    }

    pub fn create_session(
        &self,
        user_id: u64,
        token_hash: &str,
        device: &DeviceInfo,
        days: u32,
    ) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO app_sessions (user_id, token_hash, user_agent, ip_hash, \
                 device_hash, created_at, last_seen_at, expires_at) \
                 VALUES (?, ?, ?, ?, ?, NOW(3), NOW(3), DATE_ADD(NOW(3), INTERVAL ? DAY))",
                (
                    user_id,
                    token_hash,
                    &device.user_agent,
                    &device.ip_hash,
                    &device.hash,
                    days,
                ),
            )
            .map_err(|error| error.to_string())?;
        Ok(connection.last_insert_id())
    }

    pub fn session_by_hash(&self, token_hash: &str) -> Result<Option<SessionRow>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<SessionRow, _, _>(
                "SELECT id, user_id, device_hash FROM app_sessions \
                 WHERE token_hash = ? AND revoked_at IS NULL AND expires_at > NOW(3) LIMIT 1",
                (token_hash,),
            )
            .map_err(|error| error.to_string())
    }

    /// 一次查询取回会话、账号与设备停用状态，避免每个鉴权请求串行查 3 次数据库。
    pub fn auth_lookup(&self, token_hash: &str) -> Result<Option<AuthLookup>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<AuthLookup, _, _>(&auth_lookup_select(), (token_hash,))
            .map_err(|error| error.to_string())
    }

    pub fn record_device(&self, user_id: u64, device: &DeviceInfo) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                DEVICE_UPSERT_SQL,
                (
                    &device.hash,
                    user_id,
                    &device.user_agent,
                    &device.ip_hash,
                    &device.model,
                    &device.os_name,
                    &device.os_version,
                    &device.app_version,
                    &device.ip,
                ),
            )
            .map_err(|error| error.to_string())
    }

    pub fn log_login(&self, entry: &LoginLogEntry) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO app_login_logs (user_id, phone, device_hash, device_model, os_name, \
                 os_version, app_version, ip, ip_hash, user_agent, result, reason, session_id, \
                 created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NOW(3))",
                mysql::Params::Positional(vec![
                    mysql::Value::from(entry.user_id),
                    mysql::Value::from(entry.phone.as_str()),
                    mysql::Value::from(entry.device.hash.as_str()),
                    mysql::Value::from(entry.device.model.as_str()),
                    mysql::Value::from(entry.device.os_name.as_str()),
                    mysql::Value::from(entry.device.os_version.as_str()),
                    mysql::Value::from(entry.device.app_version.as_str()),
                    mysql::Value::from(entry.device.ip.as_str()),
                    mysql::Value::from(entry.device.ip_hash.as_str()),
                    mysql::Value::from(entry.device.user_agent.as_str()),
                    mysql::Value::from(entry.result.as_str()),
                    mysql::Value::from(entry.reason.as_str()),
                    mysql::Value::from(entry.session_id),
                ]),
            )
            .map_err(|error| error.to_string())
    }

    pub fn purge_login_logs(&self, days: u32) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "DELETE FROM app_login_logs \
                 WHERE created_at < DATE_SUB(NOW(3), INTERVAL ? DAY)",
                (days,),
            )
            .map_err(|error| error.to_string())?;
        Ok(connection.affected_rows())
    }

    pub fn set_session_device(&self, session_id: u64, device_hash: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "UPDATE app_sessions SET device_hash = ? WHERE id = ? AND device_hash = ''",
                (device_hash, session_id),
            )
            .map_err(|error| error.to_string())
    }

    pub fn device_disabled(&self, device_hash: &str) -> Result<bool, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<u8, _, _>(
                "SELECT 1 FROM app_devices d JOIN app_users a ON a.id = d.user_id \
                 WHERE d.device_hash = ? AND a.status <> 1 LIMIT 1",
                (device_hash,),
            )
            .map(|value| value.is_some())
            .map_err(|error| error.to_string())
    }

    pub fn touch_session(&self, session_id: u64, days: u32) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_sessions SET last_seen_at = NOW(3), \
                 expires_at = DATE_ADD(NOW(3), INTERVAL ? DAY) WHERE id = ?",
                (days, session_id),
            );
        }
    }

    pub fn revoke_session(&self, token_hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_sessions SET revoked_at = NOW(3) \
                 WHERE token_hash = ? AND revoked_at IS NULL",
                (token_hash,),
            );
        }
    }

    pub fn revoke_all_sessions(&self, user_id: u64) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_sessions SET revoked_at = NOW(3) \
                 WHERE user_id = ? AND revoked_at IS NULL",
                (user_id,),
            );
        }
    }

    pub fn revoke_other_sessions(&self, user_id: u64, keep_token_hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_sessions SET revoked_at = NOW(3) \
                 WHERE user_id = ? AND token_hash <> ? AND revoked_at IS NULL",
                (user_id, keep_token_hash),
            );
        }
    }

    pub fn active_session_count(&self, user_id: u64) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<u64, _, _>(
                "SELECT COUNT(*) FROM app_sessions \
                 WHERE user_id = ? AND revoked_at IS NULL AND expires_at > NOW(3)",
                (user_id,),
            )
            .map(|value| value.unwrap_or(0))
            .map_err(|error| error.to_string())
    }

    pub fn revoke_oldest_session(&self, user_id: u64) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_sessions SET revoked_at = NOW(3) \
                 WHERE user_id = ? AND revoked_at IS NULL AND expires_at > NOW(3) \
                 ORDER BY created_at ASC LIMIT 1",
                (user_id,),
            );
        }
    }

    pub fn record_login_success(&self, user_id: u64, ip_hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_users SET failed_attempts = 0, locked_until = NULL, \
                 last_login_at = NOW(3), last_login_ip_hash = ?, updated_at = NOW(3) \
                 WHERE id = ?",
                (ip_hash, user_id),
            );
        }
    }

    pub fn record_login_failure(&self, user_id: u64) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE app_users SET \
                 locked_until = IF(failed_attempts + 1 >= 5, DATE_ADD(NOW(3), INTERVAL 15 MINUTE), locked_until), \
                 failed_attempts = failed_attempts + 1, updated_at = NOW(3) WHERE id = ?",
                (user_id,),
            );
        }
    }

    pub fn update_password(
        &self,
        user_id: u64,
        password_hash: &str,
        must_change: bool,
        temp_seconds: Option<u64>,
    ) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        match temp_seconds {
            Some(seconds) => connection.exec_drop(
                "UPDATE app_users SET password_hash = ?, must_change_password = ?, \
                 temp_password_expires_at = DATE_ADD(NOW(3), INTERVAL ? SECOND), \
                 failed_attempts = 0, locked_until = NULL, updated_at = NOW(3) WHERE id = ?",
                (password_hash, must_change as i8, seconds, user_id),
            ),
            None => connection.exec_drop(
                "UPDATE app_users SET password_hash = ?, must_change_password = ?, \
                 temp_password_expires_at = NULL, failed_attempts = 0, locked_until = NULL, \
                 updated_at = NOW(3) WHERE id = ?",
                (password_hash, must_change as i8, user_id),
            ),
        }
        .map_err(|error| error.to_string())
    }

    pub fn set_account_status(&self, user_id: u64, status: i8) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "UPDATE app_users SET status = ?, updated_at = NOW(3) WHERE id = ?",
                (status, user_id),
            )
            .map_err(|error| error.to_string())
    }

    pub fn bind_legacy(
        &self,
        user_id: u64,
        board_key: &str,
        empty_board: &str,
    ) -> Result<(), String> {
        let mut tx = self
            .pool
            .start_transaction(TxOpts::default())
            .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE token_hash = token_hash",
            (board_key, empty_board, empty_board.len()),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "UPDATE app_users SET board_key = ?, updated_at = NOW(3) WHERE id = ?",
            (board_key, user_id),
        )
        .map_err(|error| friendly_duplicate(error.to_string()))?;
        tx.commit().map_err(|error| error.to_string())
    }

    pub fn snapshot_count(&self, user_id: u64) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<u64, _, _>(
                "SELECT COUNT(*) FROM app_snapshots WHERE user_id = ?",
                (user_id,),
            )
            .map(|value| value.unwrap_or(0))
            .map_err(|error| error.to_string())
    }

    pub fn list_snapshots(&self, user_id: u64, limit: u64) -> Result<Vec<SnapshotMeta>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec::<(u64, u64, String), _, _>(
                "SELECT version, payload_bytes, \
                 DATE_FORMAT(created_at, '%Y-%m-%d %H:%i:%s') \
                 FROM app_snapshots WHERE user_id = ? \
                 ORDER BY version DESC LIMIT ?",
                (user_id, limit.max(1)),
            )
            .map(|rows| {
                rows.into_iter()
                    .map(|(version, bytes, created_at)| SnapshotMeta {
                        version,
                        bytes,
                        created_at,
                    })
                    .collect()
            })
            .map_err(|error| error.to_string())
    }

    pub fn load_snapshot(&self, user_id: u64, version: u64) -> Result<Option<Vec<u8>>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<Vec<u8>, _, _>(
                "SELECT payload FROM app_snapshots WHERE user_id = ? AND version = ? LIMIT 1",
                (user_id, version),
            )
            .map_err(|error| error.to_string())
    }

    pub fn create_invite(
        &self,
        code_hmac: &str,
        code_prefix: &str,
        code_cipher: &str,
        days: u32,
        note: &str,
        created_by: &str,
    ) -> Result<u64, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO app_invites (code_hmac, code_prefix, code_cipher, max_uses, \
                 used_count, expires_at, status, note, created_by, created_at) \
                 VALUES (?, ?, ?, 1, 0, DATE_ADD(NOW(), INTERVAL ? DAY), 1, ?, ?, NOW(3))",
                (code_hmac, code_prefix, code_cipher, days, note, created_by),
            )
            .map_err(|error| error.to_string())?;
        Ok(connection.last_insert_id())
    }

    pub fn list_invites(&self, limit: u32) -> Result<Vec<InviteRow>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .query::<InviteRow, _>(&format!(
                "SELECT id, code_prefix, code_cipher, max_uses, used_count, used_by_user_id, status, note, created_by, \
                 DATE_FORMAT(expires_at, '%Y-%m-%dT%H:%i:%s') AS expires_at, \
                 DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%s') AS created_at, \
                 DATE_FORMAT(last_used_at, '%Y-%m-%dT%H:%i:%s') AS last_used_at \
                 FROM app_invites ORDER BY id DESC LIMIT {}",
                limit.clamp(1, 500)
            ))
            .map_err(|error| error.to_string())
    }

    pub fn revoke_invite(&self, id: u64) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "UPDATE app_invites SET status = 0 WHERE id = ? AND used_count = 0",
                (id,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn delete_account(&self, user_id: u64, actor: &str) -> Result<Option<String>, String> {
        let mut tx = self
            .pool
            .start_transaction(TxOpts::default())
            .map_err(|error| error.to_string())?;
        let board_key = tx
            .exec_first::<String, _, _>(
                "SELECT board_key FROM app_users WHERE id = ? FOR UPDATE",
                (user_id,),
            )
            .map_err(|error| error.to_string())?;
        let Some(board_key) = board_key else {
            return Ok(None);
        };
        let sip_plan_count: u64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM sip_plans WHERE user_id = ?",
                (user_id,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        let sip_batch_count: u64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM sip_batches WHERE user_id = ?",
                (user_id,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        let sip_job_count: u64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM sip_batch_jobs WHERE user_id = ?",
                (user_id,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        let sip_baseline_count: u64 = tx
            .exec_first(
                "SELECT COUNT(*) FROM sip_manual_baselines WHERE user_id = ?",
                (user_id,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        let sip_watermark: u64 = tx
            .exec_first(
                "SELECT COALESCE(MAX(committed_watermark), 0) FROM sip_account_state \
                 WHERE user_id = ?",
                (user_id,),
            )
            .map_err(|error| error.to_string())?
            .unwrap_or(0);
        tx.exec_drop("DELETE FROM app_sessions WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM app_devices WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM app_login_logs WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM app_snapshots WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM sip_job_events WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM sip_batch_jobs WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM sip_batches WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM sip_manual_baselines WHERE user_id = ?",
            (user_id,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM sip_account_state WHERE user_id = ?",
            (user_id,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM sip_plan_status_changes WHERE user_id = ?",
            (user_id,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM sip_plan_versions WHERE user_id = ?",
            (user_id,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM sip_plans WHERE user_id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "UPDATE app_invites SET used_by_user_id = NULL WHERE used_by_user_id = ?",
            (user_id,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop("DELETE FROM app_users WHERE id = ?", (user_id,))
            .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM web_user_files WHERE BINARY token_hash = BINARY ?",
            (&board_key,),
        )
        .map_err(|error| error.to_string())?;
        tx.exec_drop(
            "DELETE FROM web_users WHERE BINARY token_hash = BINARY ?",
            (&board_key,),
        )
        .map_err(|error| error.to_string())?;
        let actor: String = actor.chars().take(64).collect();
        let target = format!("user#{user_id}");
        let detail = format!(
            "停止并清理定投计划 {sip_plan_count} 个、批次 {sip_batch_count} 个、\
             任务 {sip_job_count} 个、手动底稿 {sip_baseline_count} 条、账号水位 {sip_watermark}"
        );
        tx.exec_drop(
            "INSERT INTO app_audit (actor, action, target, detail, ip_hash, created_at) \
             VALUES (?, '注销定投计划', ?, ?, '', CURRENT_TIMESTAMP(3))",
            (actor.as_str(), target.as_str(), detail.as_str()),
        )
        .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(Some(board_key))
    }
}

const ACCOUNT_COLUMNS: &str =
    "a.id, a.phone, a.password_hash, a.board_key, a.status, a.must_change_password, \
     a.board_version, a.last_sync_hash, a.failed_attempts, a.consent_version, \
     DATE_FORMAT(a.temp_password_expires_at, '%Y-%m-%dT%H:%i:%s') AS temp_password_expires_at, \
     DATE_FORMAT(a.last_sync_at, '%Y-%m-%dT%H:%i:%s') AS last_sync_at, \
     DATE_FORMAT(a.locked_until, '%Y-%m-%dT%H:%i:%s') AS locked_until, \
     DATE_FORMAT(a.last_login_at, '%Y-%m-%dT%H:%i:%s') AS last_login_at, \
     DATE_FORMAT(a.created_at, '%Y-%m-%dT%H:%i:%s') AS created_at, \
     COALESCE(w.board_bytes, 0) AS board_bytes, \
     (a.locked_until IS NOT NULL AND a.locked_until > NOW(3)) AS locked, \
     (a.temp_password_expires_at IS NOT NULL AND a.temp_password_expires_at <= NOW(3)) AS temp_expired, \
     CAST(UNIX_TIMESTAMP(a.last_sync_at) AS SIGNED) AS last_sync_at_unix";

fn account_select() -> String {
    format!(
        "SELECT {ACCOUNT_COLUMNS} \
         FROM app_users a LEFT JOIN web_users w ON BINARY w.token_hash = BINARY a.board_key"
    )
}

#[derive(Clone, Debug)]
pub struct AuthLookup {
    pub session: SessionRow,
    pub account: Account,
    pub device_disabled: bool,
    pub sip_revision: u64,
}

fn auth_lookup_select() -> String {
    format!(
        "SELECT s.id, s.user_id, s.device_hash, {ACCOUNT_COLUMNS}, \
         EXISTS(SELECT 1 FROM app_devices d JOIN app_users da ON da.id = d.user_id \
                WHERE d.device_hash = s.device_hash AND da.status <> 1) AS device_disabled, \
         COALESCE((SELECT sas.projection_revision FROM sip_account_state sas \
                   WHERE sas.user_id = s.user_id), 0) AS sip_revision \
         FROM app_sessions s \
         JOIN app_users a ON a.id = s.user_id \
         LEFT JOIN web_users w ON BINARY w.token_hash = BINARY a.board_key \
         WHERE s.token_hash = ? AND s.revoked_at IS NULL AND s.expires_at > NOW(3) LIMIT 1"
    )
}

impl FromRow for AuthLookup {
    fn from_row_opt(row: mysql::Row) -> Result<Self, mysql::FromRowError> {
        let session = SessionRow {
            id: row
                .get::<u64, _>(0)
                .ok_or_else(|| mysql::FromRowError(row.clone()))?,
            user_id: row
                .get::<u64, _>(1)
                .ok_or_else(|| mysql::FromRowError(row.clone()))?,
            device_hash: row
                .get::<String, _>(2)
                .ok_or_else(|| mysql::FromRowError(row.clone()))?,
        };
        let account =
            account_from_row_at(&row, 3).ok_or_else(|| mysql::FromRowError(row.clone()))?;
        let device_disabled = row
            .get::<i64, _>(3 + 19)
            .map(|value| value != 0)
            .ok_or_else(|| mysql::FromRowError(row.clone()))?;
        let sip_revision = row
            .get::<u64, _>(3 + 20)
            .ok_or_else(|| mysql::FromRowError(row.clone()))?;
        Ok(Self {
            session,
            account,
            device_disabled,
            sip_revision,
        })
    }
}

fn account_from_row_at(row: &mysql::Row, offset: usize) -> Option<Account> {
    macro_rules! field {
        ($index:expr, $ty:ty) => {
            row.get::<$ty, _>(offset + $index)?
        };
    }
    let id = field!(0, u64);
    let phone = field!(1, String);
    let password_hash = field!(2, String);
    let board_key = field!(3, String);
    let status = field!(4, i8);
    let must_change_password = field!(5, i8);
    let board_version = field!(6, u64);
    let last_sync_hash = field!(7, String);
    let failed_attempts = field!(8, u32);
    let consent_version = field!(9, String);
    let last_sync_at = field!(11, Option<String>);
    let last_sync_at_unix = field!(18, Option<i64>);
    let locked_until = field!(12, Option<String>);
    let last_login_at = field!(13, Option<String>);
    let created_at = field!(14, String);
    let board_bytes = field!(15, u64);
    let locked = field!(16, i64);
    let temp_expired = field!(17, i64);
    Some(Account {
        id,
        phone,
        password_hash,
        board_key,
        status,
        must_change_password: must_change_password != 0,
        temp_password_expired: temp_expired != 0,
        board_version,
        last_sync_at,
        last_sync_at_unix,
        last_sync_hash,
        failed_attempts,
        locked: locked != 0,
        locked_until,
        last_login_at,
        created_at,
        consent_version,
        board_bytes,
    })
}

fn friendly_duplicate(error: String) -> String {
    if error.contains("Duplicate entry") && error.contains("uk_phone") {
        "该手机号已注册，请直接登录。".to_string()
    } else {
        error
    }
}

impl FromRow for Account {
    fn from_row_opt(row: mysql::Row) -> Result<Self, mysql::FromRowError> {
        account_from_row_at(&row, 0).ok_or_else(|| mysql::FromRowError(row.clone()))
    }
}

impl FromRow for SessionRow {
    fn from_row_opt(row: mysql::Row) -> Result<Self, mysql::FromRowError> {
        let (id, user_id, device_hash) = mysql::from_row_opt(row)?;
        Ok(Self {
            id,
            user_id,
            device_hash,
        })
    }
}

impl FromRow for InviteRow {
    fn from_row_opt(row: mysql::Row) -> Result<Self, mysql::FromRowError> {
        let (
            id,
            code_prefix,
            code_cipher,
            max_uses,
            used_count,
            used_by_user_id,
            status,
            note,
            created_by,
            expires_at,
            created_at,
            last_used_at,
        ): (
            u64,
            String,
            Option<String>,
            u32,
            u32,
            Option<u64>,
            i8,
            String,
            String,
            String,
            String,
            Option<String>,
        ) = mysql::from_row_opt(row)?;
        let code_state = if code_cipher.is_some() {
            "unreadable".to_string()
        } else {
            "legacy".to_string()
        };
        Ok(Self {
            id,
            code_prefix,
            max_uses,
            used_count,
            used_by_user_id,
            status,
            note,
            created_by,
            expires_at,
            created_at,
            last_used_at,
            code_cipher,
            code: None,
            code_state,
        })
    }
}

impl FromRow for HoldingBoardRow {
    fn from_row_opt(row: mysql::Row) -> Result<Self, mysql::FromRowError> {
        let (user_id, phone, board_key, board_json) = mysql::from_row_opt(row)?;
        Ok(Self {
            user_id,
            phone,
            board_key,
            board_json,
        })
    }
}

const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS app_users (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     phone CHAR(11) NOT NULL, \
     password_hash VARCHAR(255) NOT NULL, \
     board_key CHAR(64) NOT NULL, \
     status TINYINT NOT NULL DEFAULT 1, \
     must_change_password TINYINT NOT NULL DEFAULT 0, \
     temp_password_expires_at DATETIME(3) NULL, \
     board_version BIGINT UNSIGNED NOT NULL DEFAULT 0, \
     last_sync_at DATETIME(3) NULL, \
     last_sync_hash CHAR(64) NOT NULL DEFAULT '', \
     failed_attempts INT UNSIGNED NOT NULL DEFAULT 0, \
     locked_until DATETIME(3) NULL, \
     last_login_at DATETIME(3) NULL, \
     last_login_ip_hash CHAR(64) NOT NULL DEFAULT '', \
     consent_version VARCHAR(16) NOT NULL DEFAULT '', \
     consented_at DATETIME(3) NULL, \
     registration_ip_hash CHAR(64) NOT NULL DEFAULT '', \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_phone (phone), \
     UNIQUE KEY uk_board_key (board_key), \
     KEY idx_user_registration_ip (registration_ip_hash), \
     KEY idx_last_sync (last_sync_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_registration_ip_limits (\
     ip_hash CHAR(64) NOT NULL, \
     registered_count INT UNSIGNED NOT NULL DEFAULT 0, \
     created_at DATETIME(3) NOT NULL, \
     updated_at DATETIME(3) NOT NULL, \
     PRIMARY KEY (ip_hash)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_sessions (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NOT NULL, \
     token_hash CHAR(64) NOT NULL, \
     user_agent VARCHAR(160) NOT NULL DEFAULT '', \
     ip_hash CHAR(64) NOT NULL DEFAULT '', \
     device_hash CHAR(64) NOT NULL DEFAULT '', \
     created_at DATETIME(3) NOT NULL, \
     last_seen_at DATETIME(3) NOT NULL, \
     expires_at DATETIME(3) NOT NULL, \
     revoked_at DATETIME(3) NULL, \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_session_token (token_hash), \
     KEY idx_session_user (user_id, revoked_at, expires_at), \
     KEY idx_session_device (device_hash)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_invites (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     code_hmac CHAR(64) NOT NULL, \
     code_prefix VARCHAR(16) NOT NULL, \
     code_cipher VARCHAR(128) NULL, \
     max_uses INT UNSIGNED NOT NULL DEFAULT 1, \
     used_count INT UNSIGNED NOT NULL DEFAULT 0, \
     used_by_user_id BIGINT UNSIGNED NULL, \
     expires_at DATETIME NOT NULL, \
     status TINYINT NOT NULL DEFAULT 1, \
     note VARCHAR(100) NOT NULL DEFAULT '', \
     created_by VARCHAR(64) NOT NULL DEFAULT '', \
     created_at DATETIME(3) NOT NULL, \
     last_used_at DATETIME(3) NULL, \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_invite_code (code_hmac), \
     KEY idx_invite_status (status, expires_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_settings (\
     name VARCHAR(64) NOT NULL, \
     value TEXT NOT NULL, \
     updated_at DATETIME(3) NOT NULL, \
     updated_by VARCHAR(64) NOT NULL DEFAULT '', \
     PRIMARY KEY (name)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_devices (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     device_hash CHAR(64) NOT NULL, \
     user_id BIGINT UNSIGNED NOT NULL, \
     first_seen_at DATETIME(3) NOT NULL, \
     last_seen_at DATETIME(3) NOT NULL, \
     user_agent VARCHAR(160) NOT NULL DEFAULT '', \
     ip_hash CHAR(64) NOT NULL DEFAULT '', \
     device_model VARCHAR(80) NOT NULL DEFAULT '', \
     os_name VARCHAR(32) NOT NULL DEFAULT '', \
     os_version VARCHAR(32) NOT NULL DEFAULT '', \
     app_version VARCHAR(32) NOT NULL DEFAULT '', \
     ip VARCHAR(45) NOT NULL DEFAULT '', \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_device_user (device_hash, user_id), \
     KEY idx_device_user (user_id), \
     KEY idx_device_seen (last_seen_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_login_logs (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NULL, \
     phone CHAR(11) NOT NULL DEFAULT '', \
     device_hash CHAR(64) NOT NULL DEFAULT '', \
     device_model VARCHAR(80) NOT NULL DEFAULT '', \
     os_name VARCHAR(32) NOT NULL DEFAULT '', \
     os_version VARCHAR(32) NOT NULL DEFAULT '', \
     app_version VARCHAR(32) NOT NULL DEFAULT '', \
     ip VARCHAR(45) NOT NULL DEFAULT '', \
     ip_hash CHAR(64) NOT NULL DEFAULT '', \
     user_agent VARCHAR(160) NOT NULL DEFAULT '', \
     result VARCHAR(32) NOT NULL, \
     reason VARCHAR(120) NOT NULL DEFAULT '', \
     session_id BIGINT UNSIGNED NULL, \
     created_at DATETIME(3) NOT NULL, \
     PRIMARY KEY (id), \
     KEY idx_login_user (user_id, created_at), \
     KEY idx_login_phone (phone, created_at), \
     KEY idx_login_device (device_hash, created_at), \
     KEY idx_login_result (result, created_at), \
     KEY idx_login_created (created_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_snapshots (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NOT NULL, \
     version BIGINT UNSIGNED NOT NULL, \
     payload LONGBLOB NOT NULL, \
     payload_bytes INT UNSIGNED NOT NULL, \
     payload_sha256 CHAR(64) NOT NULL, \
     source VARCHAR(16) NOT NULL DEFAULT 'web', \
     created_at DATETIME(3) NOT NULL, \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_snapshot_user_version (user_id, version), \
     KEY idx_snapshot_user_created (user_id, created_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS app_audit (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     actor VARCHAR(64) NOT NULL DEFAULT '', \
     action VARCHAR(64) NOT NULL, \
     target VARCHAR(128) NOT NULL DEFAULT '', \
     detail VARCHAR(500) NOT NULL DEFAULT '', \
     ip_hash CHAR(64) NOT NULL DEFAULT '', \
     created_at DATETIME(3) NOT NULL, \
     PRIMARY KEY (id), \
     KEY idx_audit_created (created_at), \
     KEY idx_audit_action (action, created_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
];
