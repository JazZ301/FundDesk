#[cfg(desktop)]
mod cloud;
mod publish_manifest;
#[cfg(desktop)]
mod red_index_poster;
pub use funddesk_service as service;
pub use funddesk_service::temperature;
#[cfg(target_os = "android")]
mod mobile_update;
#[cfg(desktop)]
mod temperature_card;
#[cfg(target_os = "macos")]
mod tray_quotes;
mod update_key;

use funddesk_core::market::{
    index_session, FuturesIntraday, IndexHistorySeries, IndexQuote, IndexTradingSession,
    IndexTrendData, MarketIndex,
};
#[cfg(desktop)]
use funddesk_core::metrics::Portfolio;
#[cfg(desktop)]
use funddesk_core::model::MenuBarItem;
use funddesk_core::model::{Fund, Nav};
#[cfg(desktop)]
use funddesk_core::provider::now_text;
#[cfg(desktop)]
use rust_decimal::Decimal;
use std::io::Write;
#[cfg(desktop)]
use std::time::Duration;
#[cfg(desktop)]
use tauri::menu::{Menu, MenuItem};
#[cfg(desktop)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
#[cfg(desktop)]
use tauri::WindowEvent;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
#[cfg(desktop)]
use tauri_plugin_dialog::MessageDialogButtons;
use tauri_plugin_fs::{FsExt, OpenOptions};

use service::{
    AppState, BoardView, BootstrapView, FundDetailView, FuturesDetailView, FuturesQuoteView,
    MarketCenterView, ThemeNewsView,
};

#[tauri::command]
fn bootstrap(state: State<'_, AppState>) -> BootstrapView {
    service::bootstrap(&state)
}

#[tauri::command]
fn board_refresh_remaining(state: State<'_, AppState>) -> Option<u64> {
    service::board_refresh_remaining(&state)
}

/// 前端错误日志：写入数据目录 frontend.log（文件有大小上限），便于黑屏等问题事后定位。
#[tauri::command]
fn log_frontend(
    state: State<'_, AppState>,
    entries: Vec<funddesk_core::storage::FrontendLogEntry>,
) {
    let _ = service::append_frontend_log(&state, &entries);
}

#[tauri::command]
fn read_frontend_log(state: State<'_, AppState>) -> String {
    service::read_frontend_log(&state)
}

/// 清理无用文件（临时文件、过期缓存、过大日志），不触碰看板与备份数据。
#[tauri::command]
fn cleanup_useless_files(state: State<'_, AppState>) -> funddesk_core::storage::CleanupReport {
    service::cleanup_useless_files(&state)
}

#[tauri::command]
async fn refresh_board(app: AppHandle) {
    run_board_refresh(&app, true).await;
}

async fn run_board_refresh(app: &AppHandle, manual: bool) {
    let state = app.state::<AppState>();
    if !service::try_begin_refresh(&state, !manual) {
        return;
    }
    tokio::join!(
        async {
            let view = service::refresh_board(&state, manual).await;
            let _ = app.emit("board://updated", &view);
        },
        refresh_indices(app),
    );
    service::finish_refresh(&state, true);
    update_tray(app);
}

#[tauri::command]
async fn indices(app: AppHandle, refresh: bool) {
    if refresh {
        refresh_indices(&app).await;
    } else {
        let state = app.state::<AppState>();
        let latest = state.index_quotes.lock().unwrap();
        let _ = app.emit("market://indices", &*latest);
    }
}

async fn refresh_indices(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(_request) = state.index_refresh.try_lock() else {
        // The active request publishes its result for all refresh entry points.
        drop(state.index_refresh.lock().await);
        return;
    };
    let quotes = state.market.indices().await.unwrap_or_default();
    {
        let mut latest = state.index_quotes.lock().unwrap();
        latest.record(quotes);
        let _ = app.emit("market://indices", &*latest);
    }
    update_tray(app);
}

#[tauri::command]
async fn asian_indices(state: State<'_, AppState>) -> Result<Vec<IndexQuote>, String> {
    let quotes = state.market.asian_indices().await;
    if quotes.is_empty() {
        return Err("暂未取得日韩指数报价".to_string());
    }
    Ok(quotes)
}

#[tauri::command]
async fn red_index_valuation(
    state: State<'_, AppState>,
    force: bool,
) -> Result<funddesk_core::red_index::RedIndexBoard, String> {
    service::red_index_valuation(&state, force).await
}

#[derive(serde::Serialize)]
struct IndexTrendView {
    #[serde(flatten)]
    trend: IndexTrendData,
    session: IndexTradingSession,
}

#[tauri::command]
async fn index_trend(app: AppHandle, index: String) -> Result<IndexTrendView, String> {
    let index = MarketIndex::from_raw(&index).ok_or_else(|| "未知指数".to_string())?;
    let state = app.state::<AppState>();
    let trend = service::index_trend(&state, index).await?;
    Ok(IndexTrendView {
        trend,
        session: index_session(index),
    })
}

#[tauri::command]
async fn index_history(
    app: AppHandle,
    index: String,
    months: u32,
    force: bool,
) -> Result<Vec<Nav>, String> {
    let index = MarketIndex::from_raw(&index).ok_or_else(|| "未知指数".to_string())?;
    let state = app.state::<AppState>();
    service::index_history(&state, index, months, force).await
}

#[tauri::command]
async fn index_bars(
    app: AppHandle,
    index: String,
    months: u32,
    force: bool,
) -> Result<IndexHistorySeries, String> {
    let index = MarketIndex::from_raw(&index).ok_or_else(|| "未知指数".to_string())?;
    let state = app.state::<AppState>();
    service::index_bars(&state, index, months, force).await
}

#[tauri::command]
async fn search_funds(app: AppHandle, keyword: String) -> Result<Vec<Fund>, String> {
    let state = app.state::<AppState>();
    service::search_funds(&state, &keyword).await
}

#[tauri::command]
async fn search_futures(
    state: State<'_, AppState>,
    keyword: String,
) -> Result<Vec<funddesk_core::market::FuturesSuggestion>, String> {
    service::search_futures(&state, &keyword).await
}

#[tauri::command]
async fn add_fund(
    app: AppHandle,
    code: String,
    group: Option<String>,
) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::add_fund(&state, &code, group.as_deref()).await?;
    let _ = app.emit("board://updated", &view);
    if group.is_some() {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let state = handle.state::<AppState>();
            if service::refresh_observations(&state).await {
                let board = service::bootstrap(&state).board;
                let _ = handle.emit("board://updated", &board);
            }
        });
    }
    Ok(view)
}

#[tauri::command]
fn remove_fund(app: AppHandle, code: String) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::remove_fund(&state, &code)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn set_holding(
    app: AppHandle,
    code: String,
    shares: Option<f64>,
    cost: Option<f64>,
) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::set_holding(&state, &code, shares, cost)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

const MAX_IMPORT_FILE_BYTES: u64 = 8 * 1024 * 1024;

const MAX_BOARD_BACKUP_BYTES: u64 = 64 * 1024 * 1024;

#[tauri::command]
async fn read_holdings_import_file(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    read_transfer_file(
        window,
        "选择持仓文本文件",
        &["tsv", "txt"],
        MAX_IMPORT_FILE_BYTES,
    )
    .await
}

async fn read_transfer_file(
    window: tauri::WebviewWindow,
    title: &'static str,
    extensions: &'static [&'static str],
    max_bytes: u64,
) -> Result<Option<String>, String> {
    use std::io::Read;

    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[allow(unused_mut)]
        let mut dialog = window
            .dialog()
            .file()
            .add_filter("备份或导入文件", extensions)
            .set_title(title);
        #[cfg(desktop)]
        {
            dialog = dialog.set_parent(&window);
        }
        let Some(file) = dialog.blocking_pick_file() else {
            return Ok(None);
        };
        let mut options = OpenOptions::new();
        options.read(true);
        let file = app
            .fs()
            .open(file, options)
            .map_err(|error| format!("读取文件失败：{error}"))?;
        let mut bytes = Vec::new();
        file.take(max_bytes + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取文件失败：{error}"))?;
        if bytes.len() as u64 > max_bytes {
            return Err(format!("文件超过 {} MB。", max_bytes / (1024 * 1024)));
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "请选择 UTF-8 编码的文件。".to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BoardBackupPreview {
    text: String,
    funds: usize,
    includes_settings: bool,
    includes_snapshots: bool,
}

#[tauri::command]
async fn read_board_backup(
    window: tauri::WebviewWindow,
) -> Result<Option<BoardBackupPreview>, String> {
    let Some(text) = read_transfer_file(
        window,
        "选择基金看板备份",
        &["json"],
        MAX_BOARD_BACKUP_BYTES,
    )
    .await?
    else {
        return Ok(None);
    };
    let backup = funddesk_core::backup::BoardBackup::decode(text.as_bytes())
        .map_err(|error| error.to_string())?;
    Ok(Some(BoardBackupPreview {
        funds: backup.board.holdings.len(),
        includes_settings: backup.includes_settings(),
        includes_snapshots: backup.includes_snapshots(),
        text,
    }))
}

#[tauri::command]
async fn export_board_backup(window: tauri::WebviewWindow) -> Result<bool, String> {
    let bytes = {
        let state = window.state::<AppState>();
        let board = state.board.lock().unwrap();
        funddesk_core::backup::BoardBackup::export(&board).map_err(|error| error.to_string())?
    };
    if bytes.len() as u64 > MAX_BOARD_BACKUP_BYTES {
        return Err("完整备份超过 64 MB。".to_string());
    }
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let date = chrono::Local::now().format("%Y-%m-%d");
    save_holdings_text(
        window,
        "保存完整备份",
        format!("基金看板-完整备份-{date}.json"),
        "json",
        text,
    )
    .await
}

#[tauri::command]
async fn export_board_portable(window: tauri::WebviewWindow) -> Result<bool, String> {
    let bytes = {
        let state = window.state::<AppState>();
        let board = state.board.lock().unwrap();
        funddesk_core::backup::BoardBackup::export_portable(&board)
            .map_err(|error| error.to_string())?
    };
    if bytes.len() as u64 > MAX_BOARD_BACKUP_BYTES {
        return Err("便携备份超过 64 MB。".to_string());
    }
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let date = chrono::Local::now().format("%Y-%m-%d");
    save_holdings_text(
        window,
        "保存便携备份",
        format!("基金看板-便携备份-{date}.json"),
        "json",
        text,
    )
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct RestorePointView {
    id: String,
    created_at: String,
    funds: usize,
}

#[tauri::command]
fn restore_points(state: State<'_, AppState>) -> Result<Vec<RestorePointView>, String> {
    let directory = state.storage.restore_directory();
    let entries = match std::fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("读取恢复点失败：{error}")),
    };
    let mut points = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|value| value == "json")
        })
        .filter_map(|entry| {
            let id = entry.file_name().to_string_lossy().to_string();
            let board = funddesk_core::backup::restore_point_for(&entry.path()).ok()?;
            if !funddesk_core::backup::board_has_data(&board) {
                return None;
            }
            let created_at = id
                .split_once('.')
                .and_then(|(seconds, _)| seconds.parse::<f64>().ok())
                .and_then(|seconds| {
                    chrono::DateTime::from_timestamp(seconds as i64, 0).map(|value| {
                        value
                            .with_timezone(&chrono::Local)
                            .format("%Y-%m-%d %H:%M:%S")
                            .to_string()
                    })
                })
                .unwrap_or_else(|| "时间未知".to_string());
            Some(RestorePointView {
                id,
                created_at,
                funds: board.holdings.len(),
            })
        })
        .collect::<Vec<_>>();
    points.sort_by(|left, right| right.id.cmp(&left.id));
    points.truncate(50);
    Ok(points)
}

#[tauri::command]
fn restore_restore_point(app: AppHandle, id: String) -> Result<BoardView, String> {
    if id.contains('/') || id.contains('\\') || !id.ends_with(".json") {
        return Err("恢复点标识无效。".to_string());
    }
    let state = app.state::<AppState>();
    if !service::try_begin_refresh(&state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let path = state.storage.restore_directory().join(&id);
    let restored = match funddesk_core::backup::restore_point_for(&path) {
        Ok(restored) => restored,
        Err(error) => {
            service::finish_refresh(&state, false);
            return Err(error.to_string());
        }
    };
    let result = {
        let mut current = state.board.lock().unwrap();
        funddesk_core::backup::restore_board(&state.storage, &restored, &current)
            .map(|_| {
                *current = restored;
            })
            .map_err(|error| error.to_string())
    };
    service::finish_refresh(&state, false);
    result?;
    let view = service::bootstrap(&state).board;
    let _ = app.emit("board://updated", &view);
    update_tray(&app);
    Ok(view)
}

#[tauri::command]
fn restore_board_backup(app: AppHandle, text: String) -> Result<BoardView, String> {
    if text.len() as u64 > MAX_BOARD_BACKUP_BYTES {
        return Err("完整备份超过 64 MB。".to_string());
    }
    let backup = funddesk_core::backup::BoardBackup::decode(text.as_bytes())
        .map_err(|error| error.to_string())?;
    let state = app.state::<AppState>();
    if !service::try_begin_refresh(&state, false) {
        return Err("基金数据正在刷新，请稍后重试。".to_string());
    }
    let result = {
        let mut current = state.board.lock().unwrap();
        let restored = backup.restored_board(&current);
        funddesk_core::backup::restore_board(&state.storage, &restored, &current).map(|_| {
            *current = restored;
        })
    };
    service::finish_refresh(&state, false);
    result.map_err(|error| error.to_string())?;
    let view = service::bootstrap(&state).board;
    let _ = app.emit("board://updated", &view);
    update_tray(&app);
    Ok(view)
}

#[tauri::command]
#[cfg(desktop)]
fn open_data_directory(state: State<'_, AppState>) -> Result<(), String> {
    let path = state.storage.directory();
    std::fs::create_dir_all(path).map_err(|error| error.to_string())?;
    tauri_plugin_opener::open_path(path, None::<&str>).map_err(|error| error.to_string())
}

#[tauri::command]
async fn export_holdings_backup(window: tauri::WebviewWindow) -> Result<bool, String> {
    let text = {
        let state = window.state::<AppState>();
        let board = state.board.lock().unwrap();
        funddesk_core::import::export_holdings_tsv(&board.holdings)
            .ok_or_else(|| "没有可导出的持仓。".to_string())?
    };
    if text.len() as u64 > MAX_IMPORT_FILE_BYTES {
        return Err("持仓备份超过 8 MB。".to_string());
    }
    let date = chrono::Local::now().format("%Y-%m-%d");
    save_holdings_text(
        window,
        "保存持仓备份",
        format!("基金看板-持仓备份-{date}.tsv"),
        "tsv",
        text,
    )
    .await
}

async fn save_holdings_text(
    window: tauri::WebviewWindow,
    title: &'static str,
    filename: String,
    extension: &'static str,
    text: String,
) -> Result<bool, String> {
    save_transfer_bytes(window, title, filename, extension, text.into_bytes()).await
}

async fn save_transfer_bytes(
    window: tauri::WebviewWindow,
    title: &'static str,
    filename: String,
    extension: &'static str,
    bytes: Vec<u8>,
) -> Result<bool, String> {
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[allow(unused_mut)]
        let mut dialog = window
            .dialog()
            .file()
            .add_filter("文本文件", &[extension])
            .set_file_name(filename)
            .set_title(title);
        #[cfg(desktop)]
        {
            dialog = dialog.set_parent(&window);
        }
        let Some(file) = dialog.blocking_save_file() else {
            return Ok(false);
        };
        let mut options = OpenOptions::new();
        options.write(true).truncate(true).create(true);
        let mut file = app
            .fs()
            .open(file, options)
            .map_err(|error| format!("{title}失败：{error}"))?;
        file.write_all(&bytes)
            .map_err(|error| format!("{title}失败：{error}"))?;
        file.sync_all()
            .map_err(|error| format!("{title}失败：{error}"))?;
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn save_mobile_image(
    window: tauri::WebviewWindow,
    filename: String,
    data: String,
) -> Result<bool, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let bytes = STANDARD
        .decode(data.trim())
        .map_err(|_| "图片数据无效。".to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("图片超过 32 MB。".to_string());
    }
    save_transfer_bytes(window, "保存图片", filename, "png", bytes).await
}

#[tauri::command]
async fn import_holdings(
    app: AppHandle,
    rows: Vec<funddesk_core::import::HoldingsImportRow>,
    overwrite: bool,
) -> Result<service::HoldingsImportResult, String> {
    let result = service::import_holdings(&app.state::<AppState>(), rows, overwrite).await?;
    let _ = app.emit("board://updated", &result.board);
    Ok(result)
}

#[tauri::command]
fn save_settings(app: AppHandle, theme: String, interval: i32) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::save_settings(&state, &theme, interval)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn save_menu_bar(app: AppHandle, visible: bool, items: Vec<String>) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::save_menu_bar(&state, visible, &items)?;
    let _ = app.emit("board://updated", &view);
    update_tray(&app);
    Ok(view)
}

#[tauri::command]
fn save_visible_columns(app: AppHandle, columns: Vec<String>) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::save_visible_columns(&state, &columns)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn reorder_columns(app: AppHandle, columns: Vec<String>) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::reorder_columns(&state, &columns)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn move_fund(
    app: AppHandle,
    code: String,
    target: String,
    after: bool,
    visible: Vec<String>,
) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::move_fund(&state, &code, &target, after, &visible)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn set_groups(app: AppHandle, code: String, groups: Vec<String>) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::set_groups(&state, &code, &groups)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
fn move_detail_tab(app: AppHandle, source: String, target: String) -> Result<BoardView, String> {
    let state = app.state::<AppState>();
    let view = service::move_detail_tab(&state, &source, &target)?;
    let _ = app.emit("board://updated", &view);
    Ok(view)
}

#[tauri::command]
async fn fund_temperature(
    app: AppHandle,
    code: String,
    force: bool,
) -> Result<temperature::TemperatureCard, String> {
    service::fund_temperature(&app.state::<AppState>(), &code, force).await
}

#[tauri::command]
async fn fund_detail(
    app: AppHandle,
    code: String,
    force: Option<bool>,
) -> Result<FundDetailView, String> {
    let state = app.state::<AppState>();
    service::fund_detail(&state, &code, force.unwrap_or(false)).await
}

#[tauri::command]
async fn stock_history(
    app: AppHandle,
    symbol: String,
    range: Option<funddesk_core::market::StockHistoryRange>,
) -> Result<funddesk_core::market::StockHistory, String> {
    let state = app.state::<AppState>();
    service::stock_history(&state, &symbol, range.unwrap_or_default()).await
}

#[tauri::command]
async fn fund_disclosure(
    app: AppHandle,
    code: String,
) -> Result<funddesk_core::research::FundDisclosure, String> {
    let state = app.state::<AppState>();
    service::fund_disclosure(&state, &code).await
}

#[tauri::command]
async fn fund_theme_news(
    app: AppHandle,
    code: String,
    force: Option<bool>,
) -> Result<ThemeNewsView, String> {
    let state = app.state::<AppState>();
    service::fund_theme_news(&state, &code, force.unwrap_or(false)).await
}

#[tauri::command]
async fn market_center(app: AppHandle, category: String, period: String) -> MarketCenterView {
    let state = app.state::<AppState>();
    service::market_center(&state, &category, &period).await
}

#[tauri::command]
async fn futures_quotes(app: AppHandle) -> Result<Vec<FuturesQuoteView>, String> {
    let state = app.state::<AppState>();
    service::futures_quotes(&state).await
}

#[tauri::command]
async fn add_futures(
    app: AppHandle,
    symbol: String,
    title: String,
) -> Result<Vec<FuturesQuoteView>, String> {
    let state = app.state::<AppState>();
    service::add_futures(&state, &symbol, &title).await
}

#[tauri::command]
async fn remove_futures(app: AppHandle, symbol: String) -> Result<Vec<FuturesQuoteView>, String> {
    let state = app.state::<AppState>();
    service::remove_futures(&state, &symbol).await
}

#[tauri::command]
fn reorder_futures(app: AppHandle, order: Vec<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    service::reorder_futures(&state, order)
}

#[tauri::command]
async fn futures_intraday(app: AppHandle, symbol: String) -> Result<FuturesIntraday, String> {
    let state = app.state::<AppState>();
    service::futures_intraday(&state, &symbol).await
}

#[tauri::command]
async fn futures_detail(app: AppHandle, symbol: String) -> Result<FuturesDetailView, String> {
    let state = app.state::<AppState>();
    service::futures_detail(&state, &symbol).await
}

#[cfg(desktop)]
fn show_main(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();

    let window = app.get_webview_window("main");
    trace(&format!("show_main found={}", window.is_some()));
    if let Some(window) = window {
        let shown = window.show();
        let unminimized = window.unminimize();
        let focused = window.set_focus();
        trace(&format!(
            "show={shown:?} unminimize={unminimized:?} focus={focused:?} visible={:?}",
            window.is_visible()
        ));
    }
}

#[cfg(desktop)]
fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        save_window_state(app, &window);
        let _ = window.hide();
    }
    #[cfg(target_os = "macos")]
    let _ = app.hide();
    trace("hide_main");
}

#[cfg(target_os = "macos")]
fn toggle_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let focused = window.is_focused().unwrap_or(false);
        trace(&format!("toggle_main visible={visible} focused={focused}"));
        if visible && focused {
            hide_main(app);
            return;
        }
    }
    show_main(app);
}

#[cfg(not(target_os = "macos"))]
#[cfg(desktop)]
fn toggle_main(app: &AppHandle) {
    show_main(app);
}

#[cfg(desktop)]
fn trace(message: &str) {
    let directory = std::env::var_os("FUND_DESK_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(funddesk_core::storage::default_data_dir);
    let _ = std::fs::create_dir_all(&directory);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join("trace.log"))
    {
        let _ = writeln!(file, "{} {message}", now_text());
    }
}

#[cfg(desktop)]
#[derive(serde::Serialize, serde::Deserialize)]
struct WindowState {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[cfg(desktop)]
fn window_state_path(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>()
        .storage
        .directory()
        .join("window-state.json")
}

#[cfg(desktop)]
fn restore_window_state(app: &AppHandle, window: &tauri::WebviewWindow) {
    let Ok(data) = std::fs::read(window_state_path(app)) else {
        return;
    };
    let Ok(state) = serde_json::from_slice::<WindowState>(&data) else {
        return;
    };
    if state.width < 640.0 || state.height < 480.0 {
        return;
    }
    let _ = window.set_size(tauri::LogicalSize::new(state.width, state.height));
    let on_screen = window
        .available_monitors()
        .map(|monitors| {
            monitors.iter().any(|monitor| {
                let scale = monitor.scale_factor().max(0.1);
                let position = monitor.position();
                let size = monitor.size();
                let left = position.x as f64 / scale;
                let top = position.y as f64 / scale;
                let right = left + size.width as f64 / scale;
                let bottom = top + size.height as f64 / scale;
                state.x < right
                    && state.x + state.width > left
                    && state.y < bottom
                    && state.y + state.height > top
            })
        })
        .unwrap_or(false);
    if on_screen {
        let _ = window.set_position(tauri::LogicalPosition::new(state.x, state.y));
    } else {
        let _ = window.center();
    }
}

#[cfg(desktop)]
fn save_window_state(app: &AppHandle, window: &tauri::WebviewWindow) {
    if window.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let scale = window.scale_factor().unwrap_or(1.0).max(0.1);
    let state = WindowState {
        x: position.x as f64 / scale,
        y: position.y as f64 / scale,
        width: size.width as f64 / scale,
        height: size.height as f64 / scale,
    };
    let Ok(data) = serde_json::to_vec(&state) else {
        return;
    };
    let path = window_state_path(app);
    let temp = path.with_extension("json.tmp");
    if std::fs::write(&temp, data).is_ok() {
        let _ = std::fs::rename(temp, path);
    }
}

#[cfg(desktop)]
const TRAY_LABEL: &str = "上证";
#[cfg(desktop)]
const TRAY_PROFIT_LABEL: &str = "持仓";

#[cfg(desktop)]
fn tone_of(value: Decimal) -> i8 {
    match value.cmp(&Decimal::ZERO) {
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
    }
}

#[cfg(desktop)]
fn tray_points_text(quote: &IndexQuote) -> String {
    let text = format!("{:.2}", quote.value.abs());
    if quote.value.is_sign_negative() && !quote.value.is_zero() {
        format!("-{text}")
    } else {
        text
    }
}

#[cfg(desktop)]
fn tray_rate_text(quote: &IndexQuote) -> String {
    let percent = quote
        .rate
        .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    match percent.cmp(&Decimal::ZERO) {
        std::cmp::Ordering::Greater => format!("+{percent}%"),
        std::cmp::Ordering::Less => format!("{percent}%"),
        std::cmp::Ordering::Equal => "0.00%".to_string(),
    }
}

#[cfg(desktop)]
fn tray_change_text(quote: &IndexQuote) -> String {
    let change = quote
        .change
        .round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    match change.cmp(&Decimal::ZERO) {
        std::cmp::Ordering::Greater => format!("+{change}"),
        std::cmp::Ordering::Less => format!("{change}"),
        std::cmp::Ordering::Equal => "0.00".to_string(),
    }
}

#[cfg(desktop)]
fn group_thousands(value: &str) -> String {
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    let mut grouped = String::new();
    for (index, digit) in integer.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let integer = grouped.chars().rev().collect::<String>();
    if fraction.is_empty() {
        integer
    } else {
        format!("{integer}.{fraction}")
    }
}

#[cfg(desktop)]
fn tray_profit_text(profit: Option<Decimal>) -> String {
    let Some(profit) = profit else {
        return "¥—".to_string();
    };
    let rounded =
        profit.round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero);
    let amount = group_thousands(&format!("{:.2}", rounded.abs()));
    match rounded.cmp(&Decimal::ZERO) {
        std::cmp::Ordering::Greater => format!("¥+{amount}"),
        std::cmp::Ordering::Less => format!("¥-{amount}"),
        std::cmp::Ordering::Equal => format!("¥{amount}"),
    }
}

#[cfg(desktop)]
#[derive(Clone, Debug, PartialEq)]
struct TraySegment {
    text: String,
    tone: i8,
}

#[cfg(desktop)]
#[derive(Clone, Debug, PartialEq)]
struct TrayContent {
    prefix: &'static str,
    segments: Vec<TraySegment>,
}

#[cfg(desktop)]
fn tray_content(
    quote: Option<&IndexQuote>,
    items: &[MenuBarItem],
    day_profit: Option<Decimal>,
) -> TrayContent {
    let has_index = items.iter().any(|item| {
        matches!(
            item,
            MenuBarItem::Points | MenuBarItem::Rate | MenuBarItem::Change
        )
    });
    let prefix = if has_index {
        TRAY_LABEL
    } else if items.contains(&MenuBarItem::DayProfit) {
        TRAY_PROFIT_LABEL
    } else {
        TRAY_LABEL
    };
    let mut segments = Vec::new();
    for item in items {
        match item {
            MenuBarItem::Points => {
                if let Some(quote) = quote {
                    segments.push(TraySegment {
                        text: tray_points_text(quote),
                        tone: tone_of(quote.change),
                    });
                }
            }
            MenuBarItem::Rate => {
                if let Some(quote) = quote {
                    segments.push(TraySegment {
                        text: tray_rate_text(quote),
                        tone: tone_of(quote.rate),
                    });
                }
            }
            MenuBarItem::Change => {
                if let Some(quote) = quote {
                    segments.push(TraySegment {
                        text: tray_change_text(quote),
                        tone: tone_of(quote.change),
                    });
                }
            }
            MenuBarItem::DayProfit => segments.push(TraySegment {
                text: tray_profit_text(day_profit),
                tone: day_profit.map(tone_of).unwrap_or(0),
            }),
        }
    }
    TrayContent { prefix, segments }
}

#[cfg(desktop)]
fn tray_tooltip(
    quote: Option<&IndexQuote>,
    items: &[MenuBarItem],
    day_profit: Option<Decimal>,
) -> String {
    let content = tray_content(quote, items, day_profit);
    let mut parts = vec![content.prefix.to_string()];
    parts.extend(content.segments.into_iter().map(|segment| segment.text));
    let mut tooltip = parts.join(" ");
    if let Some(quote) = quote {
        tooltip.push('\n');
        tooltip.push_str(&quote.timestamp);
    }
    tooltip
}

#[cfg(target_os = "macos")]
fn tray_rows(
    quote: Option<&IndexQuote>,
    items: &[MenuBarItem],
    day_profit: Option<Decimal>,
) -> tray_quotes::Rows {
    let content = tray_content(quote, items, day_profit);
    tray_quotes::Rows {
        prefix: Some(content.prefix.to_string()),
        segments: content
            .segments
            .into_iter()
            .map(|segment| tray_quotes::Segment {
                text: segment.text,
                tone: segment.tone,
            })
            .collect(),
    }
}

#[cfg(desktop)]
pub(crate) fn update_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id("main") else {
        return;
    };
    let (visible, items, day_profit, quote) = {
        let state = app.state::<AppState>();
        let board = state.board.lock().unwrap();
        let visible = board.menu_bar_visible_value();
        let items = board.menu_bar_items_value();
        let day_profit = Portfolio::new(&board, chrono::Utc::now()).day_profit();
        drop(board);
        let quote = state
            .index_quotes
            .lock()
            .unwrap()
            .quotes
            .iter()
            .find(|quote| quote.index == MarketIndex::ShanghaiComposite)
            .cloned();
        (visible, items, day_profit, quote)
    };
    let tooltip = if visible {
        tray_tooltip(quote.as_ref(), &items, day_profit)
    } else {
        "基金看板".to_string()
    };
    let _ = tray.set_tooltip(Some(&tooltip));
    #[cfg(target_os = "macos")]
    {
        tray_quotes::apply(&tray, &tray_rows(quote.as_ref(), &items, day_profit));
        tray_quotes::set_visible(&tray, visible);
    }
}

#[cfg(mobile)]
fn update_tray(_app: &AppHandle) {}

#[cfg(desktop)]
fn start_board_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            run_board_refresh(&app, false).await;
        }
    });
}

#[cfg(desktop)]
fn setup_desktop(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(AppState::new());
    let open = MenuItem::with_id(app, "open", "打开看板", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "刷新行情", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &refresh, &quit])?;

    let builder = TrayIconBuilder::with_id("main");
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(
        tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
            .unwrap_or_else(|_| app.default_window_icon().cloned().expect("缺少应用图标")),
    );

    let builder = builder
        .tooltip("基金看板")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "refresh" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { run_board_refresh(&app, true).await });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main(tray.app_handle());
            }
        });

    builder.build(app)?;
    if let Some(window) = app.get_webview_window("main") {
        restore_window_state(app.handle(), &window);
    }
    update_tray(app.handle());
    start_board_loop(app.handle().clone());
    Ok(())
}

#[cfg(mobile)]
fn setup_mobile(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let directory = app.path().app_data_dir()?.join("FundDeskMobile");
    app.manage(AppState::new_at(directory));
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "android")]
    let (mobile_update_plugin, context) =
        mobile_update::install(tauri::generate_context!()).expect("启动移动端热更新失败");
    #[cfg(not(target_os = "android"))]
    let context = tauri::generate_context!();

    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(mobile_update_plugin);

    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());

    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            trace("single-instance callback");
            show_main(app);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init());

    #[cfg(desktop)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        bootstrap,
        refresh_board,
        board_refresh_remaining,
        log_frontend,
        read_frontend_log,
        cleanup_useless_files,
        indices,
        asian_indices,
        red_index_valuation,
        index_trend,
        index_history,
        index_bars,
        search_funds,
        search_futures,
        add_fund,
        remove_fund,
        set_holding,
        read_holdings_import_file,
        export_holdings_backup,
        read_board_backup,
        export_board_backup,
        export_board_portable,
        restore_points,
        restore_restore_point,
        restore_board_backup,
        open_data_directory,
        import_holdings,
        save_settings,
        save_menu_bar,
        save_visible_columns,
        reorder_columns,
        move_fund,
        set_groups,
        move_detail_tab,
        fund_detail,
        fund_temperature,
        temperature_card::choose_temperature_folder,
        temperature_card::create_temperature_export_folder,
        temperature_card::write_temperature_assets,
        temperature_card::write_temperature_video,
        temperature_card::open_temperature_folder,
        red_index_poster::choose_red_index_poster_folder,
        red_index_poster::write_red_index_posters,
        publish_manifest::write_publish_manifest,
        save_mobile_image,
        stock_history,
        fund_disclosure,
        fund_theme_news,
        market_center,
        futures_quotes,
        add_futures,
        remove_futures,
        reorder_futures,
        futures_intraday,
        futures_detail,
        cloud::cloud_captcha,
        cloud::cloud_login,
        cloud::cloud_session,
        cloud::cloud_logout,
        cloud::cloud_sync_upload,
        cloud::cloud_sync_restore
    ]);

    #[cfg(mobile)]
    let builder = builder.invoke_handler(tauri::generate_handler![
        bootstrap,
        refresh_board,
        board_refresh_remaining,
        log_frontend,
        read_frontend_log,
        cleanup_useless_files,
        indices,
        asian_indices,
        red_index_valuation,
        index_trend,
        index_history,
        index_bars,
        search_funds,
        search_futures,
        add_fund,
        remove_fund,
        set_holding,
        read_holdings_import_file,
        export_holdings_backup,
        read_board_backup,
        export_board_backup,
        export_board_portable,
        restore_points,
        restore_restore_point,
        restore_board_backup,
        import_holdings,
        save_settings,
        save_menu_bar,
        save_visible_columns,
        reorder_columns,
        move_fund,
        set_groups,
        move_detail_tab,
        fund_detail,
        fund_temperature,
        save_mobile_image,
        stock_history,
        fund_disclosure,
        fund_theme_news,
        market_center,
        futures_quotes,
        add_futures,
        remove_futures,
        reorder_futures,
        futures_intraday,
        futures_detail
    ]);

    #[cfg(desktop)]
    let builder = builder
        .setup(|app| setup_desktop(app))
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let marker = app
                    .state::<AppState>()
                    .storage
                    .directory()
                    .join("close-hint-shown");
                if let Some(webview) = app.get_webview_window(window.label()) {
                    save_window_state(app, &webview);
                }
                if !marker.exists() {
                    api.prevent_close();
                    let handle = app.clone();
                    window
                        .dialog()
                        .message(
                            "关闭窗口后基金看板会继续在后台刷新行情，可从菜单栏、托盘或 Dock 重新打开。",
                        )
                        .title("基金看板")
                        .buttons(MessageDialogButtons::OkCustom("知道了".to_string()))
                        .show(move |_| {
                            let _ = std::fs::write(&marker, b"1");
                            if let Some(webview) = handle.get_webview_window("main") {
                                let _ = webview.hide();
                            }
                        });
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
            }
        });

    #[cfg(mobile)]
    let builder = builder.setup(|app| setup_mobile(app));

    let app = builder.build(context).expect("启动基金看板失败");

    app.run(|app, event| {
        #[cfg(desktop)]
        if let tauri::RunEvent::ExitRequested { .. } = &event {
            if let Some(window) = app.get_webview_window("main") {
                save_window_state(app, &window);
            }
        }
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = event {
            show_main(app);
        }
        #[cfg(not(desktop))]
        let _ = (app, event);
    });
}

#[cfg(test)]
mod tests {
    use super::{
        group_thousands, tray_change_text, tray_content, tray_points_text, tray_profit_text,
        tray_rate_text,
    };
    use funddesk_core::market::{IndexQuote, MarketIndex};
    use funddesk_core::model::MenuBarItem;
    use rust_decimal::Decimal;

    fn quote(value: i64, change: i64, rate: i64) -> IndexQuote {
        IndexQuote {
            index: MarketIndex::ShanghaiComposite,
            value: Decimal::new(value, 2),
            previous_close: None,
            open: None,
            high: None,
            low: None,
            change: Decimal::new(change, 2),
            rate: Decimal::new(rate, 2),
            timestamp: "2026-11-27 14:30:00".to_string(),
            turnover: None,
            volume: None,
            amount: None,
        }
    }

    #[test]
    fn index_points_have_no_thousands_separator() {
        assert_eq!(tray_points_text(&quote(355527, 5507, 157)), "3555.27");
    }

    #[test]
    fn rate_is_signed_and_percented() {
        assert_eq!(tray_rate_text(&quote(355527, 5507, 157)), "+1.57%");
        assert_eq!(tray_rate_text(&quote(355527, -5507, -157)), "-1.57%");
        assert_eq!(tray_rate_text(&quote(355527, 0, 0)), "0.00%");
    }

    #[test]
    fn change_is_signed_points() {
        assert_eq!(tray_change_text(&quote(355527, 5507, 157)), "+55.07");
        assert_eq!(tray_change_text(&quote(355527, -5507, -157)), "-55.07");
        assert_eq!(tray_change_text(&quote(355527, 0, 0)), "0.00");
    }

    #[test]
    fn profit_has_currency_sign_and_separators() {
        assert_eq!(
            tray_profit_text(Some(Decimal::new(123456, 2))),
            "¥+1,234.56"
        );
        assert_eq!(
            tray_profit_text(Some(Decimal::new(-123456, 2))),
            "¥-1,234.56"
        );
        assert_eq!(tray_profit_text(Some(Decimal::ZERO)), "¥0.00");
        assert_eq!(tray_profit_text(None), "¥—");
        assert_eq!(group_thousands("1234567.89"), "1,234,567.89");
    }

    #[test]
    fn content_follows_requested_order() {
        let quote = quote(355527, 5507, 157);
        let content = tray_content(
            Some(&quote),
            &[
                MenuBarItem::DayProfit,
                MenuBarItem::Change,
                MenuBarItem::Rate,
                MenuBarItem::Points,
            ],
            Some(Decimal::new(123456, 2)),
        );
        assert_eq!(content.prefix, "上证");
        assert_eq!(
            content
                .segments
                .iter()
                .map(|segment| segment.text.as_str())
                .collect::<Vec<_>>(),
            vec!["¥+1,234.56", "+55.07", "+1.57%", "3555.27"]
        );
        assert_eq!(
            content
                .segments
                .iter()
                .map(|segment| segment.tone)
                .collect::<Vec<_>>(),
            vec![1, 1, 1, 1]
        );
    }

    #[test]
    fn profit_only_uses_holding_prefix() {
        let content = tray_content(
            None,
            &[MenuBarItem::DayProfit],
            Some(Decimal::new(-1250, 2)),
        );
        assert_eq!(content.prefix, "持仓");
        assert_eq!(content.segments.len(), 1);
        assert_eq!(content.segments[0].text, "¥-12.50");
        assert_eq!(content.segments[0].tone, -1);
    }

    #[test]
    fn index_fields_wait_for_first_quote() {
        let content = tray_content(None, &[MenuBarItem::Points, MenuBarItem::Rate], None);
        assert_eq!(content.prefix, "上证");
        assert!(content.segments.is_empty());
    }
}
