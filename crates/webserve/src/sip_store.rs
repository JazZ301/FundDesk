use chrono::NaiveDate;
use funddesk_core::sip::{
    SipBatchPosting, SipBatchStatus, SipCalendar, SipManualBaseline, SipPlanOccurrence,
    SipPlanVersion, SipStatusChange,
};
use mysql::prelude::Queryable;
use mysql::PooledConn;
use rust_decimal::Decimal;

#[cfg(test)]
pub(crate) static SIP_DB_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
const SIP_TABLES: &[&str] = &[
    "sip_plans",
    "sip_plan_versions",
    "sip_plan_status_changes",
    "sip_account_state",
    "sip_manual_baselines",
    "sip_batches",
    "sip_fund_calendar_cache",
    "sip_official_nav_archive",
    "sip_batch_jobs",
    "sip_job_events",
];

const SIP_SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS sip_plans (\
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     fund_code VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     revision BIGINT UNSIGNED NOT NULL DEFAULT 1, \
     confirmed_through DATE NULL, \
     schedule_scanned_through DATE NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (user_id, plan_id), \
     KEY idx_sip_plan_account_fund (user_id, fund_code), \
     KEY idx_sip_plan_account_updated (user_id, updated_at), \
     KEY idx_sip_plan_scan_cursor (schedule_scanned_through, user_id, plan_id), \
     CONSTRAINT fk_sip_plan_user FOREIGN KEY (user_id) REFERENCES app_users (id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_plan_versions (\
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     version BIGINT UNSIGNED NOT NULL, \
     effective_from DATE NOT NULL, \
     schedule_json JSON NOT NULL, \
     amount DECIMAL(65,28) NOT NULL, \
     fee_rate DECIMAL(65,28) NOT NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (user_id, plan_id, version), \
     UNIQUE KEY uk_sip_plan_version_effective (user_id, plan_id, effective_from), \
     CONSTRAINT fk_sip_plan_version_plan FOREIGN KEY (user_id, plan_id) \
       REFERENCES sip_plans (user_id, plan_id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_plan_status_changes (\
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     effective_from DATE NOT NULL, \
     status VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (user_id, plan_id, effective_from), \
     CONSTRAINT fk_sip_status_change_plan FOREIGN KEY (user_id, plan_id) \
       REFERENCES sip_plans (user_id, plan_id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_account_state (\
     user_id BIGINT UNSIGNED NOT NULL, \
     committed_watermark BIGINT UNSIGNED NOT NULL DEFAULT 0, \
     projection_revision BIGINT UNSIGNED NOT NULL DEFAULT 0, \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (user_id), \
     CONSTRAINT fk_sip_account_state_user FOREIGN KEY (user_id) REFERENCES app_users (id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_manual_baselines (\
     user_id BIGINT UNSIGNED NOT NULL, \
     fund_code VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     shares DECIMAL(65,28) NOT NULL, \
     cost_basis DECIMAL(65,28) NULL, \
     watermark BIGINT UNSIGNED NOT NULL, \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (user_id, fund_code), \
     CONSTRAINT fk_sip_manual_baseline_user FOREIGN KEY (user_id) REFERENCES app_users (id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_batches (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     fund_code VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     effective_date DATE NOT NULL, \
     plan_version BIGINT UNSIGNED NOT NULL, \
     calendar_version BIGINT UNSIGNED NOT NULL, \
     scheduled_dates_json JSON NOT NULL, \
     planned_amount DECIMAL(65,28) NOT NULL, \
     planned_fee_rate DECIMAL(65,28) NOT NULL, \
     status VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     sequence BIGINT UNSIGNED NULL, \
     nav_date DATE NULL, \
     nav DECIMAL(65,28) NULL, \
     posting_amount DECIMAL(65,28) NULL, \
     posting_fee_rate DECIMAL(65,28) NULL, \
     posting_shares DECIMAL(65,28) NULL, \
     posting_cost_basis_delta DECIMAL(65,28) NULL, \
     applied_at DATETIME(3) NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_sip_batch_account_plan_date (user_id, plan_id, effective_date), \
     UNIQUE KEY uk_sip_batch_account_sequence (user_id, sequence), \
     KEY idx_sip_batch_account_status_date (user_id, status, effective_date), \
     KEY idx_sip_batch_account_date (user_id, effective_date), \
     KEY idx_sip_batch_account_fund_date (user_id, fund_code, effective_date, plan_id), \
     KEY idx_sip_batch_status_date (status, effective_date, user_id), \
     CONSTRAINT fk_sip_batch_plan FOREIGN KEY (user_id, plan_id) \
       REFERENCES sip_plans (user_id, plan_id) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_batch_jobs (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     effective_date DATE NOT NULL, \
     state VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'ready', \
     reason VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NULL, \
     attempts INT UNSIGNED NOT NULL DEFAULT 0, \
     lease_owner VARCHAR(128) CHARACTER SET ascii COLLATE ascii_bin NULL, \
     lease_token BIGINT UNSIGNED NOT NULL DEFAULT 0, \
     lease_acquired_at DATETIME(3) NULL, \
     lease_expires_at DATETIME(3) NULL, \
     next_attempt_at DATETIME(3) NULL, \
     completed_at DATETIME(3) NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (id), \
     UNIQUE KEY uk_sip_job_batch (user_id, plan_id, effective_date), \
     KEY idx_sip_job_claim (state, next_attempt_at, lease_expires_at, id), \
     KEY idx_sip_job_lease (state, lease_expires_at, id), \
     KEY idx_sip_job_account_state (user_id, state), \
     KEY idx_sip_job_terminal (state, completed_at, updated_at), \
     CONSTRAINT fk_sip_job_batch FOREIGN KEY (user_id, plan_id, effective_date) \
       REFERENCES sip_batches (user_id, plan_id, effective_date) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_job_events (\
     id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT, \
     user_id BIGINT UNSIGNED NOT NULL, \
     plan_id VARCHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     effective_date DATE NOT NULL, \
     event VARCHAR(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     from_state VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NULL, \
     to_state VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NULL, \
     reason VARCHAR(48) CHARACTER SET ascii COLLATE ascii_bin NULL, \
     attempt INT UNSIGNED NULL, \
     actor_type VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     actor VARCHAR(128) NOT NULL, \
     message VARCHAR(500) NULL, \
     created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3), \
     PRIMARY KEY (id), \
     KEY idx_sip_event_batch (user_id, plan_id, effective_date, id), \
     KEY idx_sip_event_created (created_at, id), \
     CONSTRAINT fk_sip_event_batch FOREIGN KEY (user_id, plan_id, effective_date) \
       REFERENCES sip_batches (user_id, plan_id, effective_date) ON DELETE CASCADE\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_fund_calendar_cache (\
     fund_code VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     calendar_version BIGINT UNSIGNED NOT NULL, \
     calendar_json JSON NOT NULL, \
     source_name VARCHAR(64) NOT NULL, \
     valid_from DATE NULL, \
     valid_through DATE NULL, \
     fetched_at DATETIME(3) NOT NULL, \
     expires_at DATETIME(3) NULL, \
     PRIMARY KEY (fund_code, calendar_version), \
     KEY idx_sip_calendar_fund_expiry (fund_code, expires_at), \
     KEY idx_sip_calendar_retention (expires_at, valid_through)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
    "CREATE TABLE IF NOT EXISTS sip_official_nav_archive (\
     fund_code VARCHAR(16) CHARACTER SET ascii COLLATE ascii_bin NOT NULL, \
     nav_date DATE NOT NULL, \
     unit_nav DECIMAL(65,28) NOT NULL, \
     source_name VARCHAR(64) NOT NULL, \
     source_ref VARCHAR(255) NOT NULL DEFAULT '', \
     fetched_at DATETIME(3) NOT NULL, \
     PRIMARY KEY (fund_code, nav_date), \
     KEY idx_sip_nav_fetched (fetched_at)\
     ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci",
];

const SIP_INDEX_UPGRADES: &[(&str, &str, &str)] = &[
    (
        "sip_plans",
        "idx_sip_plan_scan_cursor",
        "ALTER TABLE sip_plans ADD INDEX idx_sip_plan_scan_cursor \
         (schedule_scanned_through, user_id, plan_id)",
    ),
    (
        "sip_batches",
        "idx_sip_batch_account_fund_date",
        "ALTER TABLE sip_batches ADD INDEX idx_sip_batch_account_fund_date \
         (user_id, fund_code, effective_date, plan_id)",
    ),
    (
        "sip_batch_jobs",
        "idx_sip_job_terminal",
        "ALTER TABLE sip_batch_jobs ADD INDEX idx_sip_job_terminal \
         (state, completed_at, updated_at)",
    ),
    (
        "sip_batch_jobs",
        "idx_sip_job_lease",
        "ALTER TABLE sip_batch_jobs ADD INDEX idx_sip_job_lease \
         (state, lease_expires_at, id)",
    ),
    (
        "sip_fund_calendar_cache",
        "idx_sip_calendar_retention",
        "ALTER TABLE sip_fund_calendar_cache ADD INDEX idx_sip_calendar_retention \
         (expires_at, valid_through)",
    ),
];

pub(crate) fn ensure_schema(connection: &mut PooledConn) -> Result<(), String> {
    let settings_value_type: Option<String> = connection
        .exec_first(
            "SELECT DATA_TYPE FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'app_settings' \
               AND COLUMN_NAME = 'value' LIMIT 1",
            (),
        )
        .map_err(|error| format!("检查灰度策略存储列失败：{error}"))?;
    if matches!(settings_value_type.as_deref(), Some(kind) if kind != "text" && kind != "mediumtext" && kind != "longtext")
    {
        connection
            .exec_drop(
                "ALTER TABLE app_settings MODIFY COLUMN value TEXT NOT NULL",
                (),
            )
            .map_err(|error| format!("升级灰度策略存储列失败：{error}"))?;
    }
    for statement in SIP_SCHEMA {
        connection
            .exec_drop(*statement, ())
            .map_err(|error| format!("初始化定投表失败：{error}"))?;
    }
    for (table, index, statement) in SIP_INDEX_UPGRADES {
        let exists: Option<u8> = connection
            .exec_first(
                "SELECT 1 FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? \
                   AND INDEX_NAME = ? LIMIT 1",
                (*table, *index),
            )
            .map_err(|error| format!("检查定投索引失败：{error}"))?;
        if exists.is_none() {
            connection
                .exec_drop(*statement, ())
                .map_err(|error| format!("升级定投索引失败：{error}"))?;
        }
    }
    let has_projection_revision: Option<u8> = connection
        .exec_first(
            "SELECT 1 FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'sip_account_state' \
             AND COLUMN_NAME = 'projection_revision' LIMIT 1",
            (),
        )
        .map_err(|error| format!("检查定投账号状态投影版本字段失败：{error}"))?;
    if has_projection_revision.is_none() {
        connection
            .exec_drop(
                "ALTER TABLE sip_account_state \
                 ADD COLUMN projection_revision BIGINT UNSIGNED NOT NULL DEFAULT 0 \
                 AFTER committed_watermark",
                (),
            )
            .map_err(|error| format!("升级定投账号状态投影版本字段失败：{error}"))?;
    }
    connection
        .exec_drop(
            "UPDATE sip_account_state s SET s.projection_revision = 1 \
             WHERE s.projection_revision = 0 AND (\
               s.committed_watermark > 0 \
               OR EXISTS(SELECT 1 FROM sip_manual_baselines m WHERE m.user_id = s.user_id) \
               OR EXISTS(SELECT 1 FROM sip_batches b \
                         WHERE b.user_id = s.user_id AND b.sequence IS NOT NULL)\
             )",
            (),
        )
        .map_err(|error| format!("回填定投账号状态投影版本失败：{error}"))?;
    connection
        .exec_drop(
            "INSERT IGNORE INTO sip_batch_jobs (user_id, plan_id, effective_date) \
             SELECT user_id, plan_id, effective_date FROM sip_batches WHERE status = 'pending'",
            (),
        )
        .map_err(|error| format!("补齐定投任务失败：{error}"))?;
    Ok(())
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanRecord {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) revision: u64,
    pub(crate) confirmed_through: Option<NaiveDate>,
    pub(crate) schedule_scanned_through: Option<NaiveDate>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanVersionRecord {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) version: SipPlanVersion,
    pub(crate) created_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipPlanStatusChangeRecord {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) change: SipStatusChange,
    pub(crate) created_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipAccountStateRecord {
    pub(crate) user_id: u64,
    pub(crate) committed_watermark: u64,
    pub(crate) updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipManualBaselineRecord {
    pub(crate) user_id: u64,
    pub(crate) fund_code: String,
    pub(crate) baseline: SipManualBaseline,
    pub(crate) updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipBatchRecord {
    pub(crate) user_id: u64,
    pub(crate) plan_id: String,
    pub(crate) fund_code: String,
    pub(crate) plan_occurrence: SipPlanOccurrence,
    pub(crate) status: SipBatchStatus,
    pub(crate) sequence: Option<u64>,
    pub(crate) posting: Option<SipBatchPosting>,
    pub(crate) applied_at: Option<String>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipFundCalendarCacheRecord {
    pub(crate) fund_code: String,
    pub(crate) calendar: SipCalendar,
    pub(crate) source_name: String,
    pub(crate) valid_from: Option<NaiveDate>,
    pub(crate) valid_through: Option<NaiveDate>,
    pub(crate) fetched_at: String,
    pub(crate) expires_at: Option<String>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SipOfficialNavArchiveRecord {
    pub(crate) fund_code: String,
    pub(crate) nav_date: NaiveDate,
    pub(crate) unit_nav: Decimal,
    pub(crate) source_name: String,
    pub(crate) source_ref: String,
    pub(crate) fetched_at: String,
}

#[cfg(test)]
mod tests {
    use super::{ensure_schema, SIP_DB_TEST_LOCK, SIP_TABLES};
    use chrono::{Duration, NaiveDate};
    use funddesk_core::sip::{SipCalendar, SipFrequency, SipPlanVersion, SipSchedule};
    use mysql::prelude::Queryable;
    use mysql::{Pool, PooledConn, TxOpts};
    use rust_decimal::Decimal;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;
    use std::str::FromStr;
    use uuid::Uuid;

    struct Fixture {
        pool: Pool,
        user_id: u64,
        phone: String,
        board_key: String,
        board_json: String,
        snapshot_payload: Vec<u8>,
        snapshot_hash: String,
        file_content: String,
        sip_fund_code: String,
        active: bool,
    }

    impl Fixture {
        fn create(pool: &Pool, label: &str) -> Self {
            let mut connection = pool.get_conn().unwrap();
            let phone = format!("199{:08}", Uuid::new_v4().as_u128() % 100_000_000);
            let board_key = format!(
                "{:032x}{:032x}",
                Uuid::new_v4().as_u128(),
                Uuid::new_v4().as_u128()
            );
            let board_json = format!(
                "{{\"holdings\":[{{\"fund\":{{\"code\":\"000001\",\"name\":\"{label}\"}},\
                 \"shares\":\"12.34\",\"costPerShare\":\"1.2345\"}}]}}"
            );
            let snapshot_payload = format!(
                "{{\"format\":\"funddesk-sync-v1\",\"board\":{board_json},\"label\":\"{label}\"}}"
            )
            .into_bytes();
            let snapshot_hash = hex::encode(Sha256::digest(&snapshot_payload));
            let file_content = format!("[\"{label}\"]");
            let sip_fund_code = format!("T{:012}", Uuid::new_v4().as_u128() % 1_000_000_000_000);
            connection
                .exec_drop(
                    "INSERT INTO app_users (phone, password_hash, board_key) VALUES (?, ?, ?)",
                    (phone.as_str(), "fixture-password-hash", board_key.as_str()),
                )
                .unwrap();
            let user_id = connection.last_insert_id();
            connection
                .exec_drop(
                    "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?)",
                    (
                        board_key.as_str(),
                        board_json.as_str(),
                        board_json.len() as u64,
                    ),
                )
                .unwrap();
            connection
                .exec_drop(
                    "INSERT INTO web_user_files (token_hash, name, content) VALUES (?, ?, ?)",
                    (
                        board_key.as_str(),
                        "futures-watchlist.json",
                        file_content.as_str(),
                    ),
                )
                .unwrap();
            connection
                .exec_drop(
                    "INSERT INTO app_snapshots (user_id, version, payload, payload_bytes, \
                     payload_sha256, source, created_at) \
                     VALUES (?, 1, ?, ?, ?, 'test', NOW(3))",
                    (
                        user_id,
                        snapshot_payload.clone(),
                        snapshot_payload.len() as u64,
                        snapshot_hash.as_str(),
                    ),
                )
                .unwrap();
            Self {
                pool: pool.clone(),
                user_id,
                phone,
                board_key,
                board_json,
                snapshot_payload,
                snapshot_hash,
                file_content,
                sip_fund_code,
                active: true,
            }
        }

        fn assert_intact(&self, connection: &mut PooledConn) {
            let account: (String, String) = connection
                .exec_first(
                    "SELECT phone, board_key FROM app_users WHERE id = ?",
                    (self.user_id,),
                )
                .unwrap()
                .unwrap();
            assert_eq!(account, (self.phone.clone(), self.board_key.clone()));

            let board_json: String = connection
                .exec_first(
                    "SELECT board_json FROM web_users WHERE BINARY token_hash = BINARY ?",
                    (self.board_key.as_str(),),
                )
                .unwrap()
                .unwrap();
            assert_eq!(board_json, self.board_json);

            let snapshot: (Vec<u8>, String) = connection
                .exec_first(
                    "SELECT payload, payload_sha256 FROM app_snapshots \
                     WHERE user_id = ? AND version = 1",
                    (self.user_id,),
                )
                .unwrap()
                .unwrap();
            assert_eq!(snapshot.0, self.snapshot_payload);
            assert_eq!(snapshot.1, self.snapshot_hash);

            let file_content: String = connection
                .exec_first(
                    "SELECT content FROM web_user_files \
                     WHERE BINARY token_hash = BINARY ? AND name = ?",
                    (self.board_key.as_str(), "futures-watchlist.json"),
                )
                .unwrap()
                .unwrap();
            assert_eq!(file_content, self.file_content);
        }

        fn cleanup(&mut self) {
            if !self.active {
                return;
            }
            if let Ok(mut connection) = self.pool.get_conn() {
                for table in [
                    "sip_batches",
                    "sip_manual_baselines",
                    "sip_account_state",
                    "sip_plan_status_changes",
                    "sip_plan_versions",
                    "sip_plans",
                ] {
                    let _ = connection.exec_drop(
                        format!("DELETE FROM `{table}` WHERE user_id = ?"),
                        (self.user_id,),
                    );
                }
                let _ = connection.exec_drop(
                    "DELETE FROM sip_fund_calendar_cache WHERE fund_code = ?",
                    (self.sip_fund_code.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM sip_official_nav_archive WHERE fund_code = ?",
                    (self.sip_fund_code.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM app_snapshots WHERE user_id = ?",
                    (self.user_id,),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM web_user_files WHERE BINARY token_hash = BINARY ?",
                    (self.board_key.as_str(),),
                );
                let _ = connection.exec_drop(
                    "DELETE FROM web_users WHERE BINARY token_hash = BINARY ?",
                    (self.board_key.as_str(),),
                );
                let _ = connection.exec_drop("DELETE FROM app_users WHERE id = ?", (self.user_id,));
            }
            self.active = false;
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.cleanup();
        }
    }

    fn test_pool() -> Pool {
        let url = std::env::var("FUNDDESK_SIP_TEST_MYSQL_URL")
            .expect("set FUNDDESK_SIP_TEST_MYSQL_URL to the local funddesk_sip_test database");
        Pool::new(mysql::Opts::from_url(&url).expect("valid MySQL URL")).expect("connect MariaDB")
    }

    fn assert_local_test_database(connection: &mut PooledConn) {
        let database: String = connection
            .query_first("SELECT DATABASE()")
            .unwrap()
            .unwrap();
        assert_eq!(database, "funddesk_sip_test");
        let version: String = connection.query_first("SELECT VERSION()").unwrap().unwrap();
        assert!(
            version.starts_with("13.1.2-MariaDB"),
            "unexpected MariaDB version: {version}"
        );
    }

    fn table_exists(connection: &mut PooledConn, table: &str) -> bool {
        connection
            .exec_first::<u8, _, _>(
                "SELECT 1 FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? LIMIT 1",
                (table,),
            )
            .unwrap()
            .is_some()
    }

    fn sip_table_names(connection: &mut PooledConn) -> Vec<String> {
        let mut names: Vec<String> = connection
            .query(
                "SELECT TABLE_NAME FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = DATABASE() AND LEFT(TABLE_NAME, 4) = 'sip_' \
                 ORDER BY TABLE_NAME",
            )
            .unwrap();
        names.sort();
        names
    }

    fn legacy_table_names(connection: &mut PooledConn) -> Vec<String> {
        let mut names: Vec<String> = connection
            .query(
                "SELECT TABLE_NAME FROM information_schema.TABLES \
                 WHERE TABLE_SCHEMA = DATABASE() AND LEFT(TABLE_NAME, 4) <> 'sip_' \
                 ORDER BY TABLE_NAME",
            )
            .unwrap();
        names.sort();
        names
    }

    fn table_ddl(connection: &mut PooledConn, table: &str) -> String {
        let (_, ddl): (String, String) = connection
            .query_first(format!("SHOW CREATE TABLE `{table}`"))
            .unwrap()
            .unwrap();
        ddl
    }

    fn table_snapshot(connection: &mut PooledConn) -> BTreeMap<String, (String, u64)> {
        legacy_table_names(connection)
            .into_iter()
            .map(|table| {
                let ddl = table_ddl(connection, &table);
                let checksum: Option<u64> = connection
                    .query_first::<(String, Option<u64>), _>(format!("CHECKSUM TABLE `{table}`"))
                    .unwrap()
                    .unwrap()
                    .1;
                (table, (ddl, checksum.unwrap_or_default()))
            })
            .collect()
    }

    fn drop_sip_tables_if_empty(connection: &mut PooledConn) {
        for table in SIP_TABLES {
            if table_exists(connection, table) {
                let count: u64 = connection
                    .query_first(format!("SELECT COUNT(*) FROM `{table}`"))
                    .unwrap()
                    .unwrap();
                assert_eq!(count, 0, "refusing to drop non-empty SIP table {table}");
            }
        }
        for table in SIP_TABLES.iter().rev() {
            connection
                .query_drop(format!("DROP TABLE IF EXISTS `{table}`"))
                .unwrap();
        }
    }

    fn insert_plan(connection: &mut PooledConn, user_id: u64, plan_id: &str, fund_code: &str) {
        connection
            .exec_drop(
                "INSERT INTO sip_plans \
                 (user_id, plan_id, fund_code, revision, created_at, updated_at) \
                 VALUES (?, ?, ?, 1, NOW(3), NOW(3))",
                (user_id, plan_id, fund_code),
            )
            .unwrap();
    }

    fn insert_batch<Q: Queryable>(
        connection: &mut Q,
        user_id: u64,
        plan_id: &str,
        fund_code: &str,
        effective_date: NaiveDate,
        status: &str,
        sequence: Option<u64>,
    ) -> Result<(), mysql::Error> {
        let date = effective_date.format("%Y-%m-%d").to_string();
        let scheduled_dates = format!("[\"{date}\"]");
        if status == "applied" {
            connection.exec_drop(
                "INSERT INTO sip_batches \
                 (user_id, plan_id, fund_code, effective_date, plan_version, calendar_version, \
                  scheduled_dates_json, planned_amount, planned_fee_rate, status, sequence, \
                  nav_date, nav, posting_amount, posting_fee_rate, posting_shares, \
                  posting_cost_basis_delta, applied_at) \
                 VALUES (?, ?, ?, ?, 1, 1, ?, 100.0000000000000000000000000000, \
                         0.0000000000000000000000000000, 'applied', ?, ?, 1.0000000000000000000000000000, \
                         100.0000000000000000000000000000, 0.0000000000000000000000000000, \
                         100.0000000000000000000000000000, 100.0000000000000000000000000000, NOW(3))",
                (
                    user_id,
                    plan_id,
                    fund_code,
                    date.as_str(),
                    scheduled_dates.as_str(),
                    sequence.unwrap_or_default(),
                    date.as_str(),
                ),
            )
        } else {
            connection.exec_drop(
                "INSERT INTO sip_batches \
                 (user_id, plan_id, fund_code, effective_date, plan_version, calendar_version, \
                  scheduled_dates_json, planned_amount, planned_fee_rate, status, sequence) \
                 VALUES (?, ?, ?, ?, 1, 1, ?, \
                         100.0000000000000000000000000000, \
                         0.0000000000000000000000000000, ?, ?)",
                (
                    user_id,
                    plan_id,
                    fund_code,
                    date.as_str(),
                    scheduled_dates.as_str(),
                    status,
                    sequence,
                ),
            )
        }
    }

    fn assert_core_contract_round_trips(
        connection: &mut PooledConn,
        user_id: u64,
        fund_code: &str,
    ) {
        let effective_from = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let schedule = SipSchedule {
            frequency: SipFrequency::Monthly { day: 18 },
            start_date: effective_from,
            end_date: None,
        };
        let amount = Decimal::from_str("1.1234567890123456789012345678").unwrap();
        let fee_rate = Decimal::from_str("0.006").unwrap();
        let plan_version =
            SipPlanVersion::new(1, effective_from, schedule, amount, fee_rate).unwrap();
        connection
            .exec_drop(
                "INSERT INTO sip_plan_versions \
                 (user_id, plan_id, version, effective_from, schedule_json, amount, fee_rate) \
                 VALUES (?, 'plan-a', 1, ?, ?, ?, ?)",
                (
                    user_id,
                    effective_from.format("%Y-%m-%d").to_string(),
                    serde_json::to_string(&plan_version.schedule).unwrap(),
                    plan_version.amount.to_string(),
                    plan_version.fee_rate.to_string(),
                ),
            )
            .unwrap();
        let stored: (String, String, String) = connection
            .exec_first(
                "SELECT schedule_json, CAST(amount AS CHAR), CAST(fee_rate AS CHAR) \
                 FROM sip_plan_versions \
                 WHERE user_id = ? AND plan_id = 'plan-a' AND version = 1",
                (user_id,),
            )
            .unwrap()
            .unwrap();
        let rebuilt = SipPlanVersion::new(
            1,
            effective_from,
            serde_json::from_str(&stored.0).unwrap(),
            Decimal::from_str(&stored.1).unwrap(),
            Decimal::from_str(&stored.2).unwrap(),
        )
        .unwrap();
        assert_eq!(rebuilt, plan_version);

        connection
            .exec_drop(
                "INSERT INTO sip_plan_status_changes \
                 (user_id, plan_id, effective_from, status) \
                 VALUES (?, 'plan-a', '2026-12-20', 'paused')",
                (user_id,),
            )
            .unwrap();
        connection
            .exec_drop(
                "INSERT INTO sip_account_state (user_id, committed_watermark) VALUES (?, 0)",
                (user_id,),
            )
            .unwrap();

        let mut calendar = SipCalendar::standard(7);
        calendar
            .closed_dates
            .insert(NaiveDate::from_ymd_opt(2026, 12, 18).unwrap());
        calendar
            .open_dates
            .insert(NaiveDate::from_ymd_opt(2026, 12, 19).unwrap());
        connection
            .exec_drop(
                "INSERT INTO sip_fund_calendar_cache \
                 (fund_code, calendar_version, calendar_json, source_name, \
                  valid_from, valid_through, fetched_at, expires_at) \
                 VALUES (?, 7, ?, 'fixture', NULL, NULL, NOW(3), NULL)",
                (fund_code, serde_json::to_string(&calendar).unwrap()),
            )
            .unwrap();
        let stored_calendar: String = connection
            .exec_first(
                "SELECT calendar_json FROM sip_fund_calendar_cache \
                 WHERE fund_code = ? AND calendar_version = 7",
                (fund_code,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            serde_json::from_str::<SipCalendar>(&stored_calendar).unwrap(),
            calendar
        );

        let shares = Decimal::from_str("0.1234567890123456789012345678").unwrap();
        let cost_basis = Decimal::from_str("2.1234567890123456789012345678").unwrap();
        connection
            .exec_drop(
                "INSERT INTO sip_manual_baselines \
                 (user_id, fund_code, shares, cost_basis, watermark) \
                 VALUES (?, ?, ?, ?, 0)",
                (
                    user_id,
                    fund_code,
                    shares.to_string(),
                    cost_basis.to_string(),
                ),
            )
            .unwrap();
        let stored_baseline: (String, String) = connection
            .exec_first(
                "SELECT CAST(shares AS CHAR), CAST(cost_basis AS CHAR) \
                 FROM sip_manual_baselines \
                 WHERE user_id = ? AND fund_code = ?",
                (user_id, fund_code),
            )
            .unwrap()
            .unwrap();
        assert_eq!(Decimal::from_str(&stored_baseline.0).unwrap(), shares);
        assert_eq!(Decimal::from_str(&stored_baseline.1).unwrap(), cost_basis);

        connection
            .exec_drop(
                "INSERT INTO sip_official_nav_archive \
                 (fund_code, nav_date, unit_nav, source_name, source_ref, fetched_at) \
                 VALUES (?, '2026-12-18', ?, 'fixture', 'fixture-ref', NOW(3))",
                (fund_code, shares.to_string()),
            )
            .unwrap();
        let stored_nav: String = connection
            .exec_first(
                "SELECT CAST(unit_nav AS CHAR) FROM sip_official_nav_archive \
                 WHERE fund_code = ? AND nav_date = '2026-12-18'",
                (fund_code,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(Decimal::from_str(&stored_nav).unwrap(), shares);
    }

    fn index_columns(connection: &mut PooledConn, table: &str, index: &str) -> Vec<String> {
        connection
            .exec(
                "SELECT COLUMN_NAME FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ? AND INDEX_NAME = ? \
                 ORDER BY SEQ_IN_INDEX",
                (table, index),
            )
            .unwrap()
    }

    fn explain_key(connection: &mut PooledConn, sql: &str, user_id: u64) -> Option<String> {
        let rows: Vec<mysql::Row> = connection.exec(sql, (user_id,)).unwrap();
        let row = rows.first().expect("EXPLAIN returned a row");
        let key_index = row
            .columns_ref()
            .iter()
            .position(|column| column.name_str() == "key")
            .expect("EXPLAIN includes key column");
        row.get::<Option<String>, _>(key_index).flatten()
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_01_t_db_02_migration_is_preserving_idempotent_and_rollback_safe() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        drop_sip_tables_if_empty(&mut connection);
        let mut fixture = Fixture::create(&pool, "migration");
        let legacy_before = table_snapshot(&mut connection);

        ensure_schema(&mut connection).unwrap();

        let mut expected_sip_tables: Vec<String> = SIP_TABLES
            .iter()
            .map(|table| (*table).to_string())
            .collect();
        expected_sip_tables.sort();
        assert_eq!(sip_table_names(&mut connection), expected_sip_tables);
        // app_settings.value 会从 legacy VARCHAR(64) 幂等升级为 TEXT，以容纳完整灰度策略 JSON。
        let mut legacy_after_first = table_snapshot(&mut connection);
        let settings_snapshot = legacy_after_first
            .remove("app_settings")
            .expect("app_settings snapshot exists");
        let settings_value_type: String = connection
            .query_first(
                "SELECT DATA_TYPE FROM information_schema.COLUMNS \
                 WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'app_settings' \
                   AND COLUMN_NAME = 'value'",
            )
            .unwrap()
            .unwrap();
        assert_eq!(settings_value_type, "text");
        assert_eq!(legacy_after_first, {
            let mut without_settings = legacy_before.clone();
            without_settings.remove("app_settings");
            without_settings
        });
        fixture.assert_intact(&mut connection);
        legacy_after_first.insert("app_settings".to_string(), settings_snapshot);

        let sip_before: BTreeMap<String, String> = SIP_TABLES
            .iter()
            .map(|table| (table.to_string(), table_ddl(&mut connection, table)))
            .collect();
        ensure_schema(&mut connection).unwrap();
        let sip_after: BTreeMap<String, String> = SIP_TABLES
            .iter()
            .map(|table| (table.to_string(), table_ddl(&mut connection, table)))
            .collect();
        assert_eq!(sip_after, sip_before);
        assert_eq!(table_snapshot(&mut connection), legacy_after_first);

        fixture.cleanup();
        let legacy_after_cleanup = table_snapshot(&mut connection);
        drop_sip_tables_if_empty(&mut connection);
        assert!(sip_table_names(&mut connection).is_empty());
        assert_eq!(table_snapshot(&mut connection), legacy_after_cleanup);

        ensure_schema(&mut connection).unwrap();
        assert_eq!(sip_table_names(&mut connection), expected_sip_tables);
        assert_eq!(table_snapshot(&mut connection), legacy_after_cleanup);
    }

    #[test]
    #[ignore = "requires local MariaDB database funddesk_sip_test"]
    fn t_db_03_t_db_04_t_db_05_account_scope_constraints_and_indexes() {
        let _lock = SIP_DB_TEST_LOCK
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let pool = test_pool();
        let mut connection = pool.get_conn().unwrap();
        assert_local_test_database(&mut connection);
        drop_sip_tables_if_empty(&mut connection);
        ensure_schema(&mut connection).unwrap();
        let mut account_a = Fixture::create(&pool, "account-a");
        let mut account_b = Fixture::create(&pool, "account-b");

        insert_plan(&mut connection, account_a.user_id, "plan-a", "000001");
        insert_plan(&mut connection, account_a.user_id, "plan-b", "000001");
        insert_plan(&mut connection, account_b.user_id, "plan-a", "000001");
        insert_plan(&mut connection, account_b.user_id, "plan-b-only", "000001");
        assert_core_contract_round_trips(
            &mut connection,
            account_a.user_id,
            &account_a.sip_fund_code,
        );

        let first_day = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let next_day = first_day + Duration::days(1);
        insert_batch(
            &mut connection,
            account_a.user_id,
            "plan-a",
            "000001",
            first_day,
            "pending",
            None,
        )
        .unwrap();
        insert_batch(
            &mut connection,
            account_a.user_id,
            "plan-b",
            "000001",
            first_day,
            "pending",
            None,
        )
        .unwrap();
        insert_batch(
            &mut connection,
            account_a.user_id,
            "plan-a",
            "000001",
            next_day,
            "pending",
            None,
        )
        .unwrap();
        insert_batch(
            &mut connection,
            account_b.user_id,
            "plan-a",
            "000001",
            first_day,
            "pending",
            None,
        )
        .unwrap();

        let duplicate = insert_batch(
            &mut connection,
            account_a.user_id,
            "plan-a",
            "000001",
            first_day,
            "pending",
            None,
        )
        .unwrap_err();
        println!("T-DB-04 duplicate batch rejected: {duplicate}");
        assert!(
            duplicate
                .to_string()
                .contains("uk_sip_batch_account_plan_date"),
            "unexpected duplicate error: {duplicate}"
        );
        let cross_account = insert_batch(
            &mut connection,
            account_a.user_id,
            "plan-b-only",
            "000001",
            first_day,
            "pending",
            None,
        );
        assert!(cross_account.is_err());

        let account_a_plans: Vec<(String, String)> = connection
            .exec(
                "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d') FROM sip_batches \
                 WHERE user_id = ? ORDER BY plan_id, effective_date",
                (account_a.user_id,),
            )
            .unwrap();
        assert_eq!(
            account_a_plans,
            vec![
                ("plan-a".to_string(), "2026-12-18".to_string()),
                ("plan-a".to_string(), "2026-12-19".to_string()),
                ("plan-b".to_string(), "2026-12-18".to_string()),
            ]
        );
        let account_b_plans: Vec<(String, String)> = connection
            .exec(
                "SELECT plan_id, DATE_FORMAT(effective_date, '%Y-%m-%d') FROM sip_batches \
                 WHERE user_id = ? ORDER BY plan_id, effective_date",
                (account_b.user_id,),
            )
            .unwrap();
        assert_eq!(
            account_b_plans,
            vec![("plan-a".to_string(), "2026-12-18".to_string())]
        );
        connection
            .exec_drop("DELETE FROM app_users WHERE id = ?", (account_b.user_id,))
            .unwrap();
        let remaining_batches: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_batches WHERE user_id = ?",
                (account_b.user_id,),
            )
            .unwrap()
            .unwrap();
        let remaining_plans: u64 = connection
            .exec_first(
                "SELECT COUNT(*) FROM sip_plans WHERE user_id = ?",
                (account_b.user_id,),
            )
            .unwrap()
            .unwrap();
        assert_eq!(remaining_batches, 0);
        assert_eq!(remaining_plans, 0);

        assert_eq!(
            index_columns(
                &mut connection,
                "sip_batches",
                "uk_sip_batch_account_plan_date"
            ),
            vec!["user_id", "plan_id", "effective_date"]
        );
        assert_eq!(
            index_columns(
                &mut connection,
                "sip_batches",
                "uk_sip_batch_account_sequence"
            ),
            vec!["user_id", "sequence"]
        );
        assert_eq!(
            index_columns(
                &mut connection,
                "sip_batches",
                "idx_sip_batch_account_status_date"
            ),
            vec!["user_id", "status", "effective_date"]
        );
        assert_eq!(
            index_columns(&mut connection, "sip_batches", "idx_sip_batch_account_date"),
            vec!["user_id", "effective_date"]
        );
        assert_eq!(
            index_columns(&mut connection, "sip_batches", "idx_sip_batch_status_date"),
            vec!["status", "effective_date", "user_id"]
        );
        assert_eq!(
            index_columns(
                &mut connection,
                "sip_batches",
                "idx_sip_batch_account_fund_date"
            ),
            vec!["user_id", "fund_code", "effective_date", "plan_id"]
        );
        assert_eq!(
            index_columns(&mut connection, "sip_plans", "idx_sip_plan_scan_cursor"),
            vec!["schedule_scanned_through", "user_id", "plan_id"]
        );
        assert_eq!(
            index_columns(&mut connection, "sip_batch_jobs", "idx_sip_job_terminal"),
            vec!["state", "completed_at", "updated_at"]
        );
        assert_eq!(
            index_columns(&mut connection, "sip_batch_jobs", "idx_sip_job_lease"),
            vec!["state", "lease_expires_at", "id"]
        );
        assert_eq!(
            index_columns(
                &mut connection,
                "sip_fund_calendar_cache",
                "idx_sip_calendar_retention"
            ),
            vec!["expires_at", "valid_through"]
        );
        connection
            .exec_drop(
                "ALTER TABLE sip_batches DROP INDEX idx_sip_batch_account_fund_date",
                (),
            )
            .unwrap();
        ensure_schema(&mut connection).unwrap();
        ensure_schema(&mut connection).unwrap();
        assert_eq!(
            index_columns(
                &mut connection,
                "sip_batches",
                "idx_sip_batch_account_fund_date"
            ),
            vec!["user_id", "fund_code", "effective_date", "plan_id"]
        );

        let mut transaction = pool.start_transaction(TxOpts::default()).unwrap();
        for offset in 0..240 {
            let date = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap() + Duration::days(offset);
            insert_batch(
                &mut transaction,
                account_a.user_id,
                "plan-a",
                "000001",
                date,
                "pending",
                None,
            )
            .unwrap();
        }
        for offset in 0..300 {
            let date = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap() + Duration::days(offset);
            insert_batch(
                &mut transaction,
                account_a.user_id,
                "plan-b",
                "000001",
                date,
                "applied",
                Some(offset as u64 + 1),
            )
            .unwrap();
        }
        transaction.commit().unwrap();
        connection.query_drop("ANALYZE TABLE sip_batches").unwrap();

        let pending_key = explain_key(
            &mut connection,
            "EXPLAIN SELECT id FROM sip_batches \
             WHERE user_id = ? AND status = 'pending' \
             ORDER BY effective_date DESC LIMIT 20",
            account_a.user_id,
        );
        assert_eq!(
            pending_key.as_deref(),
            Some("idx_sip_batch_account_status_date")
        );
        let recent_key = explain_key(
            &mut connection,
            "EXPLAIN SELECT id FROM sip_batches \
             WHERE user_id = ? ORDER BY effective_date DESC LIMIT 20",
            account_a.user_id,
        );
        assert_eq!(recent_key.as_deref(), Some("idx_sip_batch_account_date"));
        println!(
            "T-DB-05 pending EXPLAIN key={}",
            pending_key.as_deref().unwrap_or("NULL")
        );
        println!(
            "T-DB-05 recent EXPLAIN key={}",
            recent_key.as_deref().unwrap_or("NULL")
        );

        account_a.cleanup();
        account_b.cleanup();
    }
}
