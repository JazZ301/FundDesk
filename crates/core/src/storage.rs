use crate::model::{Board, BoardBackup, Fund};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

pub const DATA_DIR_NAME: &str = "FundDeskDesktop";
pub const LEGACY_DATA_DIR_NAME: &str = "FundDesk";

/// 自动生成的 `board.backup.json` 最多每 30 分钟刷新一次；之前的版本仍保留在磁盘上。
const BACKUP_REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// 研究缓存（`research-v1`）超过 30 天未更新时视为无用缓存，可安全删除，缺失时会重新请求。
pub const CACHE_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// 残留临时文件至少存在这么久才会被清理，避免删掉正在写入的保存/缓存/日志轮转临时文件。
pub const STALE_TEMP_MIN_AGE: Duration = Duration::from_secs(5 * 60);
/// 日志文件超过 512 KB 时只保留最近 128 KB。
pub const LOG_TRIM_THRESHOLD: u64 = 512 * 1024;
pub const LOG_KEEP_BYTES: usize = 128 * 1024;
/// 前端错误日志超过 256 KB 时回收到最近 128 KB，避免错误循环写爆磁盘。
pub const FRONTEND_LOG_MAX_BYTES: u64 = 256 * 1024;
pub const CACHE_DIR_NAME: &str = "research-v1";
pub const FRONTEND_LOG_NAME: &str = "frontend.log";

static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_path(path: &Path) -> PathBuf {
    let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "board.json".to_string());
    path.with_file_name(format!("{name}.{}.{seq}.tmp", std::process::id()))
}

/// 一次清理的结果，用于前端展示释放了多少空间。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupReport {
    pub removed_temp_files: usize,
    pub removed_cache_files: usize,
    pub truncated_logs: usize,
    pub freed_bytes: u64,
}

/// 前端上报的错误条目。字段做长度截断，避免异常堆栈过大写爆日志。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendLogEntry {
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub source: String,
    pub message: String,
    #[serde(default)]
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct OpenResult {
    pub board: Board,
    pub recovered: bool,
    pub source: &'static str,
    pub bytes: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundTripReport {
    pub ok: bool,
    pub path: String,
    pub bytes_in: usize,
    pub bytes_out: usize,
    pub holdings: usize,
    pub snapshots: usize,
    pub observations: usize,
    pub notes: Vec<String>,
}

pub struct BoardStorage {
    directory: PathBuf,
}

impl BoardStorage {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    /// Mirrors `FUND_DESK_DATA_DIR` from the Swift app.
    pub fn from_env() -> Self {
        if let Some(directory) = std::env::var_os("FUND_DESK_DATA_DIR") {
            return Self::new(PathBuf::from(directory));
        }
        let directory = default_data_dir();
        if let Err(error) = migrate_legacy_data(&directory) {
            let _ = fs::create_dir_all(&directory);
            let _ = fs::write(
                directory.join("migration-error.txt"),
                format!("从旧版数据目录迁移失败: {error}\n"),
            );
        }
        Self::new(directory)
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    pub fn board_path(&self) -> PathBuf {
        self.directory.join("board.json")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.directory.join("board.backup.json")
    }

    pub fn catalog_path(&self) -> PathBuf {
        self.directory.join("catalog.json")
    }

    /// Optional data-source configuration. `FUND_DESK_SOURCES_FILE` can point
    /// at a shared or test configuration without touching the main data dir.
    pub fn sources_path(&self) -> PathBuf {
        if let Some(path) = std::env::var_os("FUND_DESK_SOURCES_FILE") {
            return PathBuf::from(path);
        }
        self.directory.join("data-sources.json")
    }

    pub fn open(&self) -> OpenResult {
        for (path, source, recovered) in [
            (self.board_path(), "board.json", false),
            (self.backup_path(), "board.backup.json", true),
        ] {
            if let Ok(data) = fs::read(&path) {
                if let Ok(board) = serde_json::from_slice::<Board>(&data) {
                    return OpenResult {
                        board,
                        recovered,
                        source,
                        bytes: data.len(),
                    };
                }
            }
        }
        OpenResult {
            board: Board::default(),
            recovered: self.board_path().exists(),
            source: "empty",
            bytes: 0,
        }
    }

    pub fn save(&self, board: &Board) -> std::io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let encoded = serde_json::to_vec(board)?;
        let path = self.board_path();

        if self.backup_due() {
            if let Ok(previous) = fs::read(&path) {
                if serde_json::from_slice::<Board>(&previous).is_ok() {
                    let temp = temp_path(&self.backup_path());
                    write_durable(&temp, &previous)?;
                    fs::rename(&temp, self.backup_path())?;
                }
            }
        }

        let temp = temp_path(&path);
        write_durable(&temp, &encoded)?;
        fs::rename(&temp, &path)?;
        Ok(())
    }

    fn backup_due(&self) -> bool {
        match fs::metadata(self.backup_path()).and_then(|meta| meta.modified()) {
            Ok(modified) => modified
                .elapsed()
                .map(|age| age >= BACKUP_REFRESH_INTERVAL)
                .unwrap_or(true),
            Err(_) => true,
        }
    }

    pub fn save_backup(&self, board: &Board) -> std::io::Result<Vec<u8>> {
        fs::create_dir_all(&self.directory)?;
        let backup = BoardBackup {
            version: 4,
            board: board.clone(),
        };
        let mut encoded = serde_json::to_vec_pretty(&backup)?;
        encoded.push(b'\n');
        Ok(encoded)
    }

    pub fn load_catalog(&self) -> Vec<Fund> {
        fs::read(self.catalog_path())
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }

    pub fn save_catalog(&self, funds: &[Fund]) -> std::io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let data = serde_json::to_vec(funds)?;
        let path = self.catalog_path();
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, data)?;
        fs::rename(&temp, path)
    }
}

pub fn roundtrip_file(path: &Path) -> Result<RoundTripReport, String> {
    let data = fs::read(path).map_err(|error| format!("读取失败: {error}"))?;
    let board: Board =
        serde_json::from_slice(&data).map_err(|error| format!("Swift 字段解码失败: {error}"))?;
    let encoded = serde_json::to_vec(&board).map_err(|error| format!("重新编码失败: {error}"))?;
    let second: Board =
        serde_json::from_slice(&encoded).map_err(|error| format!("二次解码失败: {error}"))?;

    let mut notes = Vec::new();
    let dropped = dropped_top_level_keys(&data, &encoded);
    let ok = board == second && dropped.is_none();
    if !ok {
        notes.push("重新编码后的看板与原始数据不等价".to_string());
    }
    if let Some(dropped) = dropped {
        notes.push(format!("重新编码后丢失字段: {}", dropped.join(", ")));
    }
    let unique = board
        .holdings
        .iter()
        .map(|holding| holding.id())
        .collect::<std::collections::HashSet<_>>()
        .len();
    if unique != board.holdings.len() {
        notes.push(format!("发现 {} 只重复基金", board.holdings.len() - unique));
    }
    if let Some(unknown) = unknown_top_level_keys(&data) {
        notes.push(format!("顶层存在未建模字段: {}", unknown.join(", ")));
    }

    Ok(RoundTripReport {
        ok,
        path: path.display().to_string(),
        bytes_in: data.len(),
        bytes_out: encoded.len(),
        holdings: board.holdings.len(),
        snapshots: board.snapshots.len(),
        observations: board
            .observations
            .as_ref()
            .map_or(0, std::collections::HashMap::len),
        notes,
    })
}

fn unknown_top_level_keys(data: &[u8]) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_slice(data).ok()?;
    let object = value.as_object()?;
    let known = [
        "holdings",
        "snapshots",
        "observations",
        "journals",
        "refreshInterval",
        "appearanceTheme",
        "fundColumnOrder",
        "hiddenFundColumnIDs",
        "fundDetailTabOrder",
    ];
    let unknown = object
        .keys()
        .filter(|key| !known.contains(&key.as_str()))
        .cloned()
        .collect::<Vec<_>>();
    (!unknown.is_empty()).then_some(unknown)
}

fn dropped_top_level_keys(original: &[u8], encoded: &[u8]) -> Option<Vec<String>> {
    let before: serde_json::Value = serde_json::from_slice(original).ok()?;
    let after: serde_json::Value = serde_json::from_slice(encoded).ok()?;
    let before = before.as_object()?;
    let after = after.as_object()?;
    let dropped = before
        .keys()
        .filter(|key| !after.contains_key(*key))
        .filter(|key| key.as_str() != "journals")
        .cloned()
        .collect::<Vec<_>>();
    (!dropped.is_empty()).then_some(dropped)
}

fn write_durable(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(DATA_DIR_NAME);
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(app_data) = std::env::var_os("APPDATA") {
            return PathBuf::from(app_data).join(DATA_DIR_NAME);
        }
    }
    std::env::temp_dir().join(DATA_DIR_NAME)
}

pub fn legacy_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return Some(
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join(LEGACY_DATA_DIR_NAME),
            );
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(app_data) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(app_data).join(LEGACY_DATA_DIR_NAME));
        }
    }
    None
}

pub fn migrate_legacy_data(target: &Path) -> std::io::Result<bool> {
    let Some(legacy) = legacy_data_dir() else {
        return Ok(false);
    };
    migrate_data(&legacy, target)
}

fn migrate_data(legacy: &Path, target: &Path) -> std::io::Result<bool> {
    if legacy == target
        || !legacy.is_dir()
        || target.join("board.json").is_file()
        || target.join("board.backup.json").is_file()
    {
        return Ok(false);
    }
    fs::create_dir_all(target)?;
    copy_contents(legacy, target)?;
    for sentinel in ["board.backup.json", "board.json"] {
        let source = legacy.join(sentinel);
        if source.is_file() {
            fs::copy(&source, target.join(sentinel))?;
        }
    }
    Ok(true)
}

fn copy_contents(source: &Path, target: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(
            name.to_string_lossy().as_ref(),
            "trace.log" | "migration-error.txt" | "board.json" | "board.backup.json"
        ) {
            continue;
        }
        let from = entry.path();
        let to = target.join(&name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            fs::create_dir_all(&to)?;
            copy_contents(&from, &to)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// 只清理可安全再生的无用文件：残留临时文件、过期研究缓存、过大的应用日志。
/// 不会触碰 board.json、board.backup.json、catalog.json、data-sources.json、
/// 旧版本遗留的 restore-points、futures-*.json、用户备份或任何未知文件。
pub fn cleanup_useless_files(directory: &Path) -> CleanupReport {
    cleanup_useless_files_at(directory, SystemTime::now())
}

pub fn cleanup_useless_files_at(directory: &Path, now: SystemTime) -> CleanupReport {
    let mut report = CleanupReport::default();

    // 根目录只清理这些已知的原子写入临时文件，且必须是冷却超过 STALE_TEMP_MIN_AGE 的残留。
    for name in [
        "board.json.tmp",
        "board.backup.json.tmp",
        "trace.log.tmp",
        "frontend.log.tmp",
    ] {
        let path = directory.join(name);
        if let Some(freed) = remove_stale_regular_file(&path, now) {
            report.removed_temp_files += 1;
            report.freed_bytes += freed;
        }
    }
    if let Ok(entries) = fs::read_dir(directory) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if is_board_write_temp_name(&name) {
                if let Some(freed) = remove_stale_regular_file(&entry.path(), now) {
                    report.removed_temp_files += 1;
                    report.freed_bytes += freed;
                }
            }
        }
    }

    let cache = directory.join(CACHE_DIR_NAME);
    if let Ok(entries) = fs::read_dir(&cache) {
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            // 只处理缓存目录顶层的普通文件，不跟随符号链接，不递归子目录。
            if !file_type.is_file() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
                continue;
            };
            let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
            if is_cache_temp_name(&name) {
                // 正在写入的缓存临时文件（刚创建或刚更新）不清理。
                if age >= STALE_TEMP_MIN_AGE && fs::remove_file(&path).is_ok() {
                    report.removed_temp_files += 1;
                    report.freed_bytes += size;
                }
                continue;
            }
            if !name.ends_with(".json") {
                continue;
            }
            if age >= CACHE_MAX_AGE && fs::remove_file(&path).is_ok() {
                report.removed_cache_files += 1;
                report.freed_bytes += size;
            }
        }
    }

    for name in ["trace.log", FRONTEND_LOG_NAME] {
        let path = directory.join(name);
        if let Some(freed) = trim_oversized_log(&path, LOG_TRIM_THRESHOLD, LOG_KEEP_BYTES) {
            report.truncated_logs += 1;
            report.freed_bytes += freed;
        }
    }

    report
}

/// `ResearchCache::write` 的临时文件名形如 `key.json.<uuid>.tmp`，只认 `.tmp` 结尾的缓存临时文件。
fn is_cache_temp_name(name: &str) -> bool {
    name.ends_with(".tmp")
}

fn remove_stale_regular_file(path: &Path, now: SystemTime) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?;
    let age = now.duration_since(modified).unwrap_or(Duration::ZERO);
    if age < STALE_TEMP_MIN_AGE {
        return None;
    }
    let size = meta.len();
    fs::remove_file(path).ok().map(|_| size)
}

fn is_board_write_temp_name(name: &str) -> bool {
    name != "board.json.tmp"
        && name != "board.backup.json.tmp"
        && (name.starts_with("board.json.") || name.starts_with("board.backup.json."))
        && name.ends_with(".tmp")
}

/// 追加前端错误日志；超过上限时回收到最近一段，返回是否发生了回收。
pub fn append_frontend_log(directory: &Path, entries: &[FrontendLogEntry]) -> std::io::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(directory)?;
    let path = directory.join(FRONTEND_LOG_NAME);
    let stamp = crate::provider::now_text();
    let mut buffer = String::new();
    for entry in entries.iter().take(50) {
        let level = clean_component(&entry.level, 16, "error");
        let source = clean_component(&entry.source, 48, "frontend");
        let message = clean_field(&entry.message, 500);
        let detail = clean_field(&entry.detail, 4000);
        buffer.push_str(&format!("{stamp} [{level}] [{source}] {message}"));
        if !detail.is_empty() {
            buffer.push_str(&format!(" | {}", detail.replace('\n', " ⏎ ")));
        }
        buffer.push('\n');
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    file.write_all(buffer.as_bytes())?;
    drop(file);
    let size = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    if size > FRONTEND_LOG_MAX_BYTES {
        let _ = trim_oversized_log(&path, FRONTEND_LOG_MAX_BYTES, LOG_KEEP_BYTES);
    }
    Ok(())
}

/// 读取前端错误日志尾部（最多 `max_bytes` 字节），用于在 App 内查看最近错误。
pub fn read_frontend_log(directory: &Path, max_bytes: usize) -> String {
    let path = directory.join(FRONTEND_LOG_NAME);
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return String::new();
    };
    if !meta.is_file() {
        return String::new();
    }
    let size = meta.len();
    let take = (max_bytes as u64).min(size) as usize;
    let Ok(mut file) = fs::File::open(&path) else {
        return String::new();
    };
    if file.seek(SeekFrom::Start(size - take as u64)).is_err() {
        return String::new();
    }
    let mut buffer = vec![0_u8; take];
    if file.read_exact(&mut buffer).is_err() {
        return String::new();
    }
    let mut start = 0;
    if size > take as u64 {
        while start < buffer.len() && (buffer[start] & 0b1100_0000) == 0b1000_0000 {
            start += 1;
        }
    }
    String::from_utf8_lossy(&buffer[start..]).into_owned()
}

fn clean_component(value: &str, max: usize, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|character| !character.is_control())
        .take(max)
        .collect();
    if cleaned.trim().is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn clean_field(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|character| *character != '\r' && *character != '\0')
        .take(max)
        .collect()
}

/// 把超过 `threshold` 字节的日志截断为最后 `keep` 字节；返回释放的字节数。
fn trim_oversized_log(path: &Path, threshold: u64, keep: usize) -> Option<u64> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() <= threshold {
        return None;
    }
    let original = meta.len();
    let keep = keep.min(original as usize).max(1);
    let mut file = fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(original - keep as u64)).ok()?;
    let mut tail = Vec::with_capacity(keep);
    file.read_to_end(&mut tail).ok()?;
    drop(file);
    // 从头丢弃不完整的 UTF-8 续字节与残缺行。
    let mut start = 0;
    while start < tail.len() && (tail[start] & 0b1100_0000) == 0b1000_0000 {
        start += 1;
    }
    let text = String::from_utf8_lossy(&tail[start..]);
    let mut body = text.as_ref();
    if let Some(newline) = body.find('\n') {
        if newline + 1 < body.len() {
            body = &body[newline + 1..];
        }
    }
    let trimmed = body.as_bytes();
    let temp = path.with_extension("log.tmp");
    fs::write(&temp, trimmed).ok()?;
    fs::rename(&temp, path).ok()?;
    Some(original.saturating_sub(trimmed.len() as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("funddesk-{name}-{}-{stamp}", std::process::id()))
    }

    #[test]
    fn migrates_legacy_data_once_without_overwriting_new_board() {
        let root = temp_root("migration");
        let legacy = root.join("legacy");
        let target = root.join("target");
        fs::create_dir_all(legacy.join("research-v1")).unwrap();
        fs::write(legacy.join("board.json"), br#"{"holdings":[]}"#).unwrap();
        fs::write(legacy.join("board.backup.json"), br#"{"holdings":[]}"#).unwrap();
        fs::write(legacy.join("catalog.json"), b"[]").unwrap();
        fs::write(legacy.join("research-v1").join("fund.json"), b"{}").unwrap();
        fs::write(legacy.join("trace.log"), b"old trace").unwrap();

        assert!(migrate_data(&legacy, &target).unwrap());
        assert!(target.join("board.json").is_file());
        assert!(target.join("catalog.json").is_file());
        assert!(target.join("research-v1").join("fund.json").is_file());
        assert!(!target.join("trace.log").exists());

        fs::write(
            target.join("board.json"),
            br#"{"holdings":[{"code":"new"}]}"#,
        )
        .unwrap();
        assert!(!migrate_data(&legacy, &target).unwrap());
        assert_eq!(
            fs::read_to_string(target.join("board.json")).unwrap(),
            r#"{"holdings":[{"code":"new"}]}"#
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_only_removes_regenerable_junk() {
        let root = temp_root("cleanup");
        let cache = root.join("research-v1");
        fs::create_dir_all(cache.join("nested")).unwrap();
        for name in [
            "board.json",
            "board.backup.json",
            "catalog.json",
            "data-sources.json",
            "futures-watchlist.json",
            "window-state.json",
            "board.before-manual.json",
            "notes.txt",
            "board.json.tmp",
            "board.backup.json.tmp",
        ] {
            fs::write(root.join(name), b"keep-or-temp").unwrap();
        }
        fs::create_dir_all(root.join("restore-points")).unwrap();
        fs::write(root.join("restore-points").join("r1.json"), b"point").unwrap();
        fs::create_dir_all(root.join("app-backup.old")).unwrap();
        fs::write(root.join("app-backup.old").join("x"), b"x").unwrap();
        fs::write(cache.join("fresh.json"), b"fresh").unwrap();
        fs::write(cache.join("old.json"), b"old-cache").unwrap();
        fs::write(cache.join("key.json.abc.tmp"), b"temp-cache").unwrap();
        fs::write(cache.join("fresh.json.def.tmp"), b"in-flight").unwrap();
        fs::write(cache.join("nested").join("old.json"), b"nested").unwrap();
        fs::write(root.join("frontend.log.tmp"), b"in-flight-log").unwrap();
        fs::write(root.join("trace.log"), vec![b'a'; 600 * 1024]).unwrap();

        let now = SystemTime::now();
        let stale = now - STALE_TEMP_MIN_AGE - Duration::from_secs(60);
        for path in [
            root.join("board.json.tmp"),
            root.join("board.backup.json.tmp"),
            cache.join("key.json.abc.tmp"),
        ] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(stale)
                .unwrap();
        }
        std::fs::File::options()
            .write(true)
            .open(cache.join("old.json"))
            .unwrap()
            .set_modified(now - CACHE_MAX_AGE - Duration::from_secs(60))
            .unwrap();
        let report = cleanup_useless_files_at(&root, now);

        assert_eq!(report.removed_temp_files, 3);
        assert_eq!(report.removed_cache_files, 1);
        assert_eq!(report.truncated_logs, 1);
        assert_eq!(
            report.freed_bytes,
            12 + 12 + 9 + 10 + (600 * 1024 - LOG_KEEP_BYTES) as u64
        );
        assert!(!root.join("board.json.tmp").exists());
        assert!(!root.join("board.backup.json.tmp").exists());
        assert!(!cache.join("key.json.abc.tmp").exists());
        assert!(!cache.join("old.json").exists());
        // 刚创建/正在写入的临时文件必须保留，避免和并发保存或缓存写入打架。
        assert!(root.join("frontend.log.tmp").is_file());
        assert!(cache.join("fresh.json.def.tmp").is_file());
        // 必须保留：看板、备份、目录、设置、旧版恢复点目录、未知文件和最近缓存。
        for name in [
            "board.json",
            "board.backup.json",
            "catalog.json",
            "data-sources.json",
            "futures-watchlist.json",
            "window-state.json",
            "board.before-manual.json",
            "notes.txt",
        ] {
            assert!(root.join(name).is_file(), "{name} should be kept");
        }
        assert!(root.join("restore-points").join("r1.json").is_file());
        assert!(cache.join("fresh.json").is_file());
        assert!(cache.join("nested").join("old.json").is_file());
        assert!(fs::metadata(root.join("trace.log")).unwrap().len() <= LOG_KEEP_BYTES as u64);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn frontend_log_is_bounded() {
        let root = temp_root("frontend-log");
        for index in 0..120 {
            append_frontend_log(
                &root,
                &[FrontendLogEntry {
                    level: "error".into(),
                    source: "window.error".into(),
                    message: format!("失败 {index} {}", "x".repeat(400)),
                    detail: "stack".repeat(300),
                }],
            )
            .unwrap();
        }
        let path = root.join(FRONTEND_LOG_NAME);
        assert!(fs::metadata(&path).unwrap().len() <= FRONTEND_LOG_MAX_BYTES);
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("失败 119"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_is_not_rewritten_on_every_save() {
        let root = temp_root("backup-throttle");
        let storage = BoardStorage::new(&root);
        let first = Board::default();
        storage.save(&first).unwrap();
        assert!(!storage.backup_path().exists());
        let mut second = first.clone();
        second.appearance_theme = Some("dark".into());
        storage.save(&second).unwrap();
        // 第二次保存时备份上一版，并生成备份文件。
        let backup_first = fs::read(storage.backup_path()).unwrap();
        let mut third = second.clone();
        third.appearance_theme = Some("light".into());
        storage.save(&third).unwrap();
        // 30 分钟内再次保存不再重写备份，但 board.json 已更新。
        assert_eq!(fs::read(storage.backup_path()).unwrap(), backup_first);
        assert!(fs::read_to_string(storage.board_path())
            .unwrap()
            .contains("light"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn concurrent_saves_do_not_collide_on_temp_files() {
        let root = temp_root("concurrent-save");
        let storage = std::sync::Arc::new(BoardStorage::new(&root));
        let mut handles = Vec::new();
        for index in 0..8 {
            let storage = storage.clone();
            handles.push(std::thread::spawn(move || {
                let mut board = Board::default();
                for round in 0..20 {
                    board.appearance_theme = Some(format!("theme-{index}-{round}"));
                    storage.save(&board).expect("concurrent save");
                }
            }));
        }
        for handle in handles {
            handle.join().expect("save thread");
        }
        let board: Board =
            serde_json::from_slice(&fs::read(storage.board_path()).unwrap()).unwrap();
        assert!(board.appearance_theme.is_some());
        fs::remove_dir_all(root).unwrap();
    }
}
