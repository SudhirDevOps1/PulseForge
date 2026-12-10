use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Instant,
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_shell::ShellExt;

use pulseforge_core::{
    break_engine::{BreakDecision, BreakEnginePhase, BreakSettings},
    categorizer::{classify_application, is_safe_http_url, AppCategory},
    crypto::{decrypt_backup, encrypt_backup, EncryptedBackupEnvelope},
    digest::{generate_daily_digest_markdown, DailyDigestInput},
    flowtime::{calculate_flowtime_break_secs, cbt_distraction_prompts, CbtDistractionPrompt},
    focus_score::{calculate_focus_score, FocusScoreBreakdown, FocusScoreFactors},
    models::AppSettings,
    regex_categorizer::RegexRule,
    sm2::{review_card, ReviewGrade, SM2CardData, ScheduleOptions},
};
use pulseforge_db::{
    ActivityLogRecord, ExamRecord, FlashcardRecord, MindMapRecord, NoteRecord, SearchHit,
    SessionRecord, SubjectRecord, TaskRecord, WhiteboardRecord,
};
use pulseforge_rpc::{DiscordRpcClient, RichPresenceActivity};
use pulseforge_sync::{SupabaseClient, SupabaseConfig, TombstoneEntry};
use pulseforge_tracker::{
    evaluate_strict_block as core_evaluate_strict_block, scan_local_git_commits, ActiveWindowInfo,
    BlockDecision, GitCommitEntry, NativeSystemSampler, PollState, StrictBlockRule, SystemSampler,
};
use pulseforge_wakatime::{HeartbeatInput, HeartbeatRecord, WakatimeConfig};

use crate::state::{
    AppState, BlockRule, BlockRulesState, DiscordSettings, WebviewActivityInfo,
    KV_BLOCK_RULES_KEY, KV_DISCORD_SETTINGS_KEY, KV_REGEX_RULES_KEY, KV_SUPABASE_CONFIG_KEY,
    KV_WAKATIME_CONFIG_KEY,
};

// ============================================================================
// Response / DTO structs
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EcoLoopStatusDto {
    pub poll_state: PollState,
    pub is_dirty: bool,
    pub reading_threshold_secs: u64,
    pub afk_threshold_secs: u64,
    pub focus_session_active: bool,
    pub started_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakatimeStatusDto {
    pub ok: bool,
    pub port: u16,
    pub heartbeats_today: usize,
    pub require_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordStatusDto {
    pub enabled: bool,
    pub connected: bool,
    pub client_id: String,
    pub mask_subject: bool,
    pub has_queued_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakEngineStatusDto {
    pub phase: BreakEnginePhase,
    pub continuous_seconds: u64,
    pub break_remaining_seconds: u64,
    pub breaks_taken: u32,
    pub settings: BreakSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakTickResultDto {
    pub triggered: Option<String>,
    pub duration_seconds: Option<u64>,
    pub suppressed_reason: Option<String>,
    pub status: BreakEngineStatusDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupBundle {
    pub version: u32,
    pub exported_at: String,
    pub settings: AppSettings,
    pub subjects: Vec<SubjectRecord>,
    pub sessions: Vec<SessionRecord>,
    pub tasks: Vec<TaskRecord>,
    pub flashcards: Vec<FlashcardRecord>,
    pub notes: Vec<NoteRecord>,
    pub whiteboards: Vec<WhiteboardRecord>,
    pub mindmaps: Vec<MindMapRecord>,
    pub exams: Vec<ExamRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupabaseSyncSummary {
    pub ok: bool,
    pub subjects_pushed: usize,
    pub subjects_pulled: usize,
    pub sessions_pushed: usize,
    pub sessions_pulled: usize,
    pub tasks_pushed: usize,
    pub tasks_pulled: usize,
    pub tombstones_cleared: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredSupabaseConfig {
    pub base_url: String,
    pub anon_key: String,
}

// ============================================================================
// 1. App, Window, Tray & PiP Controls
// ============================================================================

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub fn get_data_directory_path(state: State<'_, AppState>) -> String {
    state.data_dir.to_string_lossy().to_string()
}

#[tauri::command]
pub fn window_minimize(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    win.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn window_maximize(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let is_max = win.is_maximized().map_err(|e| e.to_string())?;
    if is_max {
        win.unmaximize().map_err(|e| e.to_string())?;
        Ok(false)
    } else {
        win.maximize().map_err(|e| e.to_string())?;
        Ok(true)
    }
}

#[tauri::command]
pub fn window_close(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    win.close().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn is_window_maximized(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    win.is_maximized().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn focus_main_window(app: AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let _ = win.show();
    let _ = win.unminimize();
    win.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn toggle_always_on_top(app: AppHandle, always_on_top: Option<bool>) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let next = match always_on_top {
        Some(v) => v,
        None => !win.is_always_on_top().map_err(|e| e.to_string())?,
    };
    win.set_always_on_top(next).map_err(|e| e.to_string())?;
    Ok(next)
}

#[tauri::command]
pub fn open_pip_window(app: AppHandle, action: Option<String>) -> Result<Value, String> {
    match action.as_deref() {
        Some("close") => crate::pip::close_pip_window(&app),
        Some("minimize") => crate::pip::minimize_pip_window(&app),
        _ => crate::pip::open_pip_window(&app),
    }
}

#[tauri::command]
pub fn close_pip_window(app: AppHandle) -> Result<Value, String> {
    crate::pip::close_pip_window(&app)
}

#[tauri::command]
pub fn update_tray_status(app: AppHandle, label: String) -> Result<(), String> {
    crate::tray::update_tray_status(&app, &label)
}

#[tauri::command]
pub fn sync_timer_state(app: AppHandle, data: Value) -> Result<(), String> {
    if let Some(secs) = data.get("remainingSeconds").and_then(|v| v.as_u64()) {
        let is_running = data.get("isRunning").and_then(|v| v.as_bool()).unwrap_or(false);
        if is_running {
            let mins = secs / 60;
            let rem = secs % 60;
            let _ = crate::tray::update_tray_status(&app, &format!("Focus {mins:02}:{rem:02}"));
        } else {
            let _ = crate::tray::update_tray_status(&app, "");
        }
    }
    app.emit("timer-state-updated", data)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn request_timer_sync(app: AppHandle) -> Result<(), String> {
    app.emit("request-timer-sync", json!({}))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn purge_memory() -> Value {
    json!({ "ok": true, "runtime": "rust-tauri" })
}

// ============================================================================
// 2. SQLite KV & Domain CRUD
// ============================================================================

#[tauri::command]
pub fn db_get_kv(state: State<'_, AppState>, key: String) -> Result<Option<Value>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.get_kv::<Value>(&key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_set_kv(state: State<'_, AppState>, key: String, value: Value) -> Result<(), String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.set_kv(&key, &value).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_delete_kv(state: State<'_, AppState>, key: String) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.delete_kv(&key).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_subjects(state: State<'_, AppState>) -> Result<Vec<SubjectRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_subjects().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_subject(state: State<'_, AppState>, subject: SubjectRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_subject(&subject).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_delete_subject(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    let now = Utc::now().to_rfc3339();
    db.delete_subject(&id, &now).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_sessions(state: State<'_, AppState>) -> Result<Vec<SessionRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_sessions().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_session(state: State<'_, AppState>, session: SessionRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_session(&session).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_delete_session(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    let now = Utc::now().to_rfc3339();
    db.delete_session(&id, &now).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_tasks(state: State<'_, AppState>) -> Result<Vec<TaskRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_tasks().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_task(state: State<'_, AppState>, task: TaskRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_task(&task).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_delete_task(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.delete_task(&id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_flashcards(state: State<'_, AppState>) -> Result<Vec<FlashcardRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_flashcards().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_flashcard(
    state: State<'_, AppState>,
    card: FlashcardRecord,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_flashcard(&card).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_notes(state: State<'_, AppState>) -> Result<Vec<NoteRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_notes().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_note(state: State<'_, AppState>, note: NoteRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_note(&note).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_whiteboards(state: State<'_, AppState>) -> Result<Vec<WhiteboardRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_whiteboards().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_whiteboard(
    state: State<'_, AppState>,
    board: WhiteboardRecord,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_whiteboard(&board).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_mindmaps(state: State<'_, AppState>) -> Result<Vec<MindMapRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_mindmaps().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_mindmap(state: State<'_, AppState>, map: MindMapRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_mindmap(&map).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_list_exams(state: State<'_, AppState>) -> Result<Vec<ExamRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_exams().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn db_upsert_exam(state: State<'_, AppState>, exam: ExamRecord) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_exam(&exam).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_desktop_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state
        .settings
        .read()
        .map(|g| g.clone())
        .map_err(|e| format!("settings lock error: {e}"))
}

#[tauri::command]
pub fn save_desktop_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    state.apply_settings(settings.clone())?;
    Ok(settings)
}

// ============================================================================
// 3. Activity Log, Eco-Loop, Webview & App Blocker
// ============================================================================

#[tauri::command]
pub fn get_active_window(state: State<'_, AppState>) -> Result<ActiveWindowInfo, String> {
    let mut info = NativeSystemSampler::new()
        .active_window()
        .map_err(|e| e.to_string())?;
    if let Ok(guard) = state.webview_activity.read() {
        if let Some(wv) = guard.as_ref() {
            if info.process.eq_ignore_ascii_case("pulseforge")
                || info.process.eq_ignore_ascii_case("pulseforgepro")
            {
                info.title = format!("{} - {}", wv.domain, wv.title);
            }
        }
    }
    Ok(info)
}

#[tauri::command]
pub fn get_foreground_window() -> Result<ActiveWindowInfo, String> {
    NativeSystemSampler::new()
        .active_window()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_idle_time_ms() -> Result<u64, String> {
    let secs = NativeSystemSampler::new()
        .idle_seconds()
        .map_err(|e| e.to_string())?;
    Ok(secs.saturating_mul(1000))
}

#[tauri::command]
pub fn get_activity_log(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ActivityLogRecord>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.list_activity_log(limit.unwrap_or(2000))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_tracked_dates(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    let mut stmt = db
        .connection()
        .prepare("SELECT DISTINCT date FROM activity_log ORDER BY date DESC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_activity_log(state: State<'_, AppState>) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.connection()
        .execute("DELETE FROM activity_log", [])
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_eco_loop_status(state: State<'_, AppState>) -> Result<EcoLoopStatusDto, String> {
    let poller = state
        .eco_poller
        .lock()
        .map_err(|e| format!("eco_poller lock error: {e}"))?;
    Ok(EcoLoopStatusDto {
        poll_state: poller.state(),
        is_dirty: poller.is_dirty(),
        reading_threshold_secs: poller.config().reading_threshold_secs,
        afk_threshold_secs: poller.config().afk_threshold_secs,
        focus_session_active: state.focus_session_active.load(Ordering::Relaxed),
        started_at_ms: state.started_at_ms,
    })
}

#[tauri::command]
pub fn tracking_capability() -> Value {
    json!({
        "supported": true,
        "inProcess": true,
        "platform": std::env::consts::OS,
        "idleDetection": true,
    })
}

#[tauri::command]
pub fn set_focus_session_active(state: State<'_, AppState>, active: bool) -> bool {
    state.focus_session_active.store(active, Ordering::Relaxed);
    active
}

#[tauri::command]
pub fn webview_activity_report(
    state: State<'_, AppState>,
    url: String,
    title: String,
) -> Result<WebviewActivityInfo, String> {
    let domain = extract_domain_from_url(&url);
    let info = WebviewActivityInfo {
        url,
        domain,
        title,
        reported_at_ms: Utc::now().timestamp_millis(),
    };
    let mut guard = state
        .webview_activity
        .write()
        .map_err(|e| format!("webview lock error: {e}"))?;
    *guard = Some(info.clone());
    Ok(info)
}

#[tauri::command]
pub fn webview_activity_clear(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .webview_activity
        .write()
        .map_err(|e| format!("webview lock error: {e}"))?;
    *guard = None;
    Ok(())
}

#[tauri::command]
pub fn get_active_webview_domain(
    state: State<'_, AppState>,
) -> Result<Option<WebviewActivityInfo>, String> {
    let guard = state
        .webview_activity
        .read()
        .map_err(|e| format!("webview lock error: {e}"))?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn get_block_rules(state: State<'_, AppState>) -> Result<BlockRulesState, String> {
    state
        .block_rules
        .read()
        .map(|g| g.clone())
        .map_err(|e| format!("block_rules lock error: {e}"))
}

#[tauri::command]
pub fn save_block_rules(
    state: State<'_, AppState>,
    rules: Vec<BlockRule>,
    global_enabled: bool,
) -> Result<BlockRulesState, String> {
    let next = BlockRulesState {
        global_enabled,
        rules,
    };
    {
        let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        db.set_kv(KV_BLOCK_RULES_KEY, &next)
            .map_err(|e| e.to_string())?;
    }
    let mut guard = state
        .block_rules
        .write()
        .map_err(|e| format!("block_rules lock error: {e}"))?;
    *guard = next.clone();
    Ok(next)
}

#[tauri::command]
pub fn classify_app(process: String, title: String) -> AppCategory {
    classify_application(&process, &title, None)
}

// ============================================================================
// 4. WakaTime Heartbeats & `.wakatime.cfg` Auto-Config
// ============================================================================

#[tauri::command]
pub async fn heartbeat_status(state: State<'_, AppState>) -> Result<WakatimeStatusDto, String> {
    let port = state.wakatime_port.load(Ordering::Relaxed);
    let count = state.wakatime.heartbeat_count();
    let cfg: WakatimeConfig = {
        let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        db.get_kv(KV_WAKATIME_CONFIG_KEY)
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    Ok(WakatimeStatusDto {
        ok: port > 0,
        port,
        heartbeats_today: count,
        require_api_key: cfg.require_api_key,
    })
}

#[tauri::command]
pub async fn heartbeat_get_day(state: State<'_, AppState>) -> Result<Vec<HeartbeatRecord>, String> {
    let port = state.wakatime_port.load(Ordering::Relaxed);
    if port == 0 {
        return Ok(Vec::new());
    }
    let url = format!("http://127.0.0.1:{port}/api/v1/heartbeats");
    let resp = state
        .http_client
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let body: Value = resp.json().await.map_err(|e| e.to_string())?;
    let items = body
        .get("heartbeats")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    serde_json::from_value(items).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn heartbeat_stats(state: State<'_, AppState>) -> Result<Value, String> {
    let records = heartbeat_get_day(state).await?;
    let mut languages: BTreeMap<String, usize> = BTreeMap::new();
    let mut projects: BTreeMap<String, usize> = BTreeMap::new();
    let mut editors: BTreeMap<String, usize> = BTreeMap::new();

    for rec in &records {
        *languages.entry(rec.language.clone()).or_insert(0) += 1;
        *projects.entry(rec.project.clone()).or_insert(0) += 1;
        *editors.entry(rec.editor.clone()).or_insert(0) += 1;
    }

    Ok(json!({
        "totalHeartbeats": records.len(),
        "languages": languages,
        "projects": projects,
        "editors": editors,
    }))
}

#[tauri::command]
pub async fn heartbeat_clear(state: State<'_, AppState>) -> Result<Value, String> {
    let port = state.wakatime_port.load(Ordering::Relaxed);
    if port == 0 {
        return Ok(json!({ "ok": true, "cleared": 0 }));
    }
    let url = format!("http://127.0.0.1:{port}/api/v1/heartbeats");
    let resp = state
        .http_client
        .delete(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    resp.json::<Value>().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn heartbeat_set_config(
    state: State<'_, AppState>,
    config: WakatimeConfig,
) -> Result<WakatimeConfig, String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.set_kv(KV_WAKATIME_CONFIG_KEY, &config)
        .map_err(|e| e.to_string())?;
    Ok(config)
}

#[tauri::command]
pub fn send_test_heartbeat(state: State<'_, AppState>) -> Result<Value, String> {
    let input = HeartbeatInput {
        entity: "pulseforge://diagnostic-test".to_string(),
        r#type: Some("app".to_string()),
        time: None,
        project: Some("PulseForge".to_string()),
        branch: Some("main".to_string()),
        language: Some("Rust".to_string()),
        category: Some("coding".to_string()),
        is_write: Some(false),
        lines: None,
        lineno: None,
        cursorpos: None,
        editor: Some("PulseForge Diagnostic".to_string()),
        machine_name: Some("localhost".to_string()),
    };
    let rec = state
        .wakatime
        .record_heartbeat(input, concat!("PulseForge/", env!("CARGO_PKG_VERSION")))
        .ok_or_else(|| "heartbeat was deduplicated or ignored".to_string())?;
    Ok(json!({ "ok": true, "heartbeat": rec }))
}

/// Builds the `.wakatime.cfg` INI content pointing to the local PulseForge loopback receiver.
pub fn build_wakatime_cfg_content(existing: Option<&str>, port: u16, api_key: &str) -> String {
    let target_url = format!("http://127.0.0.1:{port}/api/v1");
    let mut lines: Vec<String> = existing
        .unwrap_or("")
        .lines()
        .map(ToString::to_string)
        .collect();

    if lines.is_empty() || !lines.iter().any(|l| l.trim() == "[settings]") {
        let mut new_lines = vec!["[settings]".to_string()];
        new_lines.extend(lines);
        lines = new_lines;
    }

    let mut replaced_url = false;
    let mut replaced_key = false;
    for line in &mut lines {
        let trimmed = line.trim_start();
        if trimmed.starts_with("api_url") && trimmed.contains('=') {
            *line = format!("api_url = {target_url}");
            replaced_url = true;
        } else if trimmed.starts_with("api_key") && trimmed.contains('=') {
            *line = format!("api_key = {api_key}");
            replaced_key = true;
        }
    }

    if !replaced_url {
        lines.push(format!("api_url = {target_url}"));
    }
    if !replaced_key {
        lines.push(format!("api_key = {api_key}"));
    }

    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Writes `~/.wakatime.cfg` pointing to `127.0.0.1:<port>/api/v1`.
pub fn write_wakatime_cfg_at(path: &Path, port: u16, api_key: &str) -> Result<String, String> {
    let existing = std::fs::read_to_string(path).ok();
    let content = build_wakatime_cfg_content(existing.as_deref(), port, api_key);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, &content).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn auto_configure_wakatime_cfg(state: State<'_, AppState>) -> Result<Value, String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .ok_or_else(|| "could not resolve user home directory".to_string())?;
    let cfg_path = home.join(".wakatime.cfg");
    let port = match state.wakatime_port.load(Ordering::Relaxed) {
        0 => pulseforge_wakatime::DEFAULT_WAKATIME_PORT,
        p => p,
    };
    let written = write_wakatime_cfg_at(&cfg_path, port, "pulseforge-local")?;
    Ok(json!({ "ok": true, "path": written, "apiUrl": format!("http://127.0.0.1:{port}/api/v1") }))
}

// ============================================================================
// 5. Discord Rich Presence (RPC)
// ============================================================================

#[tauri::command]
pub async fn discord_get_status(state: State<'_, AppState>) -> Result<DiscordStatusDto, String> {
    let cfg = state
        .discord_settings
        .read()
        .map(|g| g.clone())
        .map_err(|e| format!("discord_settings lock error: {e}"))?;

    let guard = state.discord_rpc.lock().await;
    let connected = guard.is_some();
    let has_queued_update = guard.as_ref().is_some_and(|c| c.has_queued_update());

    Ok(DiscordStatusDto {
        enabled: cfg.enabled,
        connected,
        client_id: cfg.client_id,
        mask_subject: cfg.mask_subject,
        has_queued_update,
    })
}

#[tauri::command]
pub async fn discord_update_settings(
    state: State<'_, AppState>,
    settings: DiscordSettings,
) -> Result<DiscordSettings, String> {
    {
        let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        db.set_kv(KV_DISCORD_SETTINGS_KEY, &settings)
            .map_err(|e| e.to_string())?;
    }
    {
        let mut guard = state
            .discord_settings
            .write()
            .map_err(|e| format!("discord_settings lock error: {e}"))?;
        *guard = settings.clone();
    }
    {
        let mut rpc_guard = state.discord_rpc.lock().await;
        if let Some(client) = rpc_guard.as_mut() {
            client.set_mask_subject(settings.mask_subject);
        }
        if !settings.enabled {
            if let Some(mut client) = rpc_guard.take() {
                let _ = client.clear_activity().await;
            }
        }
    }
    Ok(settings)
}

#[tauri::command]
pub async fn discord_set_activity(
    state: State<'_, AppState>,
    activity: RichPresenceActivity,
) -> Result<Value, String> {
    let cfg = state
        .discord_settings
        .read()
        .map(|g| g.clone())
        .map_err(|e| format!("discord_settings lock error: {e}"))?;

    if !cfg.enabled {
        return Ok(json!({ "ok": false, "reason": "discord_rpc_disabled" }));
    }

    let mut rpc_guard = state.discord_rpc.lock().await;
    if rpc_guard.is_none() {
        let client = DiscordRpcClient::connect(&cfg.client_id, cfg.mask_subject)
            .await
            .map_err(|e| e.to_string())?;
        *rpc_guard = Some(client);
    }

    let client = rpc_guard
        .as_mut()
        .ok_or_else(|| "discord client unavailable".to_string())?;
    match client.set_activity(activity, Instant::now()).await {
        Ok(sent) => Ok(json!({ "ok": true, "sentImmediately": sent, "throttled": !sent })),
        Err(err) => {
            *rpc_guard = None;
            Err(err.to_string())
        }
    }
}

#[tauri::command]
pub async fn discord_clear_activity(state: State<'_, AppState>) -> Result<Value, String> {
    let mut rpc_guard = state.discord_rpc.lock().await;
    if let Some(client) = rpc_guard.as_mut() {
        if let Err(err) = client.clear_activity().await {
            *rpc_guard = None;
            return Err(err.to_string());
        }
    }
    Ok(json!({ "ok": true }))
}

// ============================================================================
// 6. BreakEngine, SM-2 & FocusScore Helpers
// ============================================================================

#[tauri::command]
pub fn break_engine_status(state: State<'_, AppState>) -> Result<BreakEngineStatusDto, String> {
    let engine = state
        .break_engine
        .lock()
        .map_err(|e| format!("break_engine lock error: {e}"))?;
    Ok(BreakEngineStatusDto {
        phase: engine.phase,
        continuous_seconds: engine.continuous_seconds,
        break_remaining_seconds: engine.break_remaining_seconds,
        breaks_taken: engine.breaks_taken,
        settings: engine.settings.clone(),
    })
}

#[tauri::command]
pub fn break_engine_tick(
    state: State<'_, AppState>,
    elapsed_seconds: u64,
    idle_ms: u64,
    in_pomodoro_break: bool,
    dnd_enabled: bool,
    is_fullscreen_video: bool,
) -> Result<BreakTickResultDto, String> {
    let mut engine = state
        .break_engine
        .lock()
        .map_err(|e| format!("break_engine lock error: {e}"))?;
    let decision = engine.tick(
        elapsed_seconds,
        idle_ms,
        in_pomodoro_break,
        dnd_enabled,
        is_fullscreen_video,
    );
    let (triggered, duration_seconds, suppressed_reason) = match decision {
        BreakDecision::Trigger {
            break_type,
            duration_seconds,
        } => (
            Some(format!("{break_type:?}")),
            Some(duration_seconds),
            None,
        ),
        BreakDecision::Suppressed { reason } => (None, None, Some(reason.to_string())),
        BreakDecision::None => (None, None, None),
    };
    Ok(BreakTickResultDto {
        triggered,
        duration_seconds,
        suppressed_reason,
        status: BreakEngineStatusDto {
            phase: engine.phase,
            continuous_seconds: engine.continuous_seconds,
            break_remaining_seconds: engine.break_remaining_seconds,
            breaks_taken: engine.breaks_taken,
            settings: engine.settings.clone(),
        },
    })
}

#[tauri::command]
pub fn break_engine_complete(state: State<'_, AppState>) -> Result<BreakEngineStatusDto, String> {
    let mut engine = state
        .break_engine
        .lock()
        .map_err(|e| format!("break_engine lock error: {e}"))?;
    engine.complete_break();
    Ok(BreakEngineStatusDto {
        phase: engine.phase,
        continuous_seconds: engine.continuous_seconds,
        break_remaining_seconds: engine.break_remaining_seconds,
        breaks_taken: engine.breaks_taken,
        settings: engine.settings.clone(),
    })
}

#[tauri::command]
pub fn sm2_review_card(
    card: SM2CardData,
    grade: ReviewGrade,
    card_id: Option<String>,
) -> SM2CardData {
    let opts = ScheduleOptions {
        card_id,
        ..ScheduleOptions::default()
    };
    review_card(&card, grade, &opts)
}

#[tauri::command]
pub fn compute_focus_score(factors: FocusScoreFactors) -> FocusScoreBreakdown {
    calculate_focus_score(&factors)
}

// ============================================================================
// 7. Encrypted Backup Export / Import (AES-256-GCM + PBKDF2-HMAC-SHA256)
// ============================================================================

/// Builds and encrypts a full [`BackupBundle`] from `state`.
pub fn export_encrypted_backup_with_state(
    state: &AppState,
    passphrase: &str,
) -> Result<EncryptedBackupEnvelope, String> {
    let settings = state
        .settings
        .read()
        .map(|g| g.clone())
        .map_err(|e| format!("settings lock error: {e}"))?;

    let bundle = {
        let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        BackupBundle {
            version: 1,
            exported_at: Utc::now().to_rfc3339(),
            settings,
            subjects: db.list_subjects().map_err(|e| e.to_string())?,
            sessions: db.list_sessions().map_err(|e| e.to_string())?,
            tasks: db.list_tasks().map_err(|e| e.to_string())?,
            flashcards: db.list_flashcards().map_err(|e| e.to_string())?,
            notes: db.list_notes().map_err(|e| e.to_string())?,
            whiteboards: db.list_whiteboards().map_err(|e| e.to_string())?,
            mindmaps: db.list_mindmaps().map_err(|e| e.to_string())?,
            exams: db.list_exams().map_err(|e| e.to_string())?,
        }
    };

    let plaintext = serde_json::to_vec(&bundle).map_err(|e| e.to_string())?;
    encrypt_backup(&plaintext, passphrase).map_err(|e| e.to_string())
}

/// Decrypts `envelope` and restores all domain records into `state`.
pub fn import_encrypted_backup_with_state(
    state: &AppState,
    envelope: &EncryptedBackupEnvelope,
    passphrase: &str,
) -> Result<BackupBundle, String> {
    let plaintext = decrypt_backup(envelope, passphrase).map_err(|e| e.to_string())?;
    let bundle: BackupBundle = serde_json::from_slice(&plaintext).map_err(|e| e.to_string())?;

    state.apply_settings(bundle.settings.clone())?;
    {
        let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        for s in &bundle.subjects {
            db.upsert_subject(s).map_err(|e| e.to_string())?;
        }
        for sess in &bundle.sessions {
            db.upsert_session(sess).map_err(|e| e.to_string())?;
        }
        for t in &bundle.tasks {
            db.upsert_task(t).map_err(|e| e.to_string())?;
        }
        for f in &bundle.flashcards {
            db.upsert_flashcard(f).map_err(|e| e.to_string())?;
        }
        for n in &bundle.notes {
            db.upsert_note(n).map_err(|e| e.to_string())?;
        }
        for w in &bundle.whiteboards {
            db.upsert_whiteboard(w).map_err(|e| e.to_string())?;
        }
        for m in &bundle.mindmaps {
            db.upsert_mindmap(m).map_err(|e| e.to_string())?;
        }
        for ex in &bundle.exams {
            db.upsert_exam(ex).map_err(|e| e.to_string())?;
        }
    }

    Ok(bundle)
}

#[tauri::command]
pub fn export_encrypted_backup(
    state: State<'_, AppState>,
    passphrase: String,
) -> Result<EncryptedBackupEnvelope, String> {
    export_encrypted_backup_with_state(&state, &passphrase)
}

#[tauri::command]
pub fn import_encrypted_backup(
    state: State<'_, AppState>,
    envelope: EncryptedBackupEnvelope,
    passphrase: String,
) -> Result<Value, String> {
    let bundle = import_encrypted_backup_with_state(&state, &envelope, &passphrase)?;
    Ok(json!({
        "ok": true,
        "exportedAt": bundle.exported_at,
        "subjects": bundle.subjects.len(),
        "sessions": bundle.sessions.len(),
        "tasks": bundle.tasks.len(),
        "flashcards": bundle.flashcards.len(),
        "notes": bundle.notes.len(),
    }))
}

// ============================================================================
// 8. Supabase Offline-First LWW Sync Trigger
// ============================================================================

#[tauri::command]
pub fn set_supabase_config(
    state: State<'_, AppState>,
    base_url: String,
    anon_key: String,
) -> Result<(), String> {
    let _validated = SupabaseConfig::new(&base_url, &anon_key).map_err(|e| e.to_string())?;
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.set_kv(
        KV_SUPABASE_CONFIG_KEY,
        &StoredSupabaseConfig { base_url, anon_key },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_supabase_now(
    state: State<'_, AppState>,
    base_url: Option<String>,
    anon_key: Option<String>,
) -> Result<SupabaseSyncSummary, String> {
    let (cfg, subjects, sessions, tasks, tombstones) = {
        let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        let stored: Option<StoredSupabaseConfig> =
            db.get_kv(KV_SUPABASE_CONFIG_KEY).map_err(|e| e.to_string())?;

        let (url, key) = match (base_url, anon_key, stored) {
            (Some(u), Some(k), _) => (u, k),
            (_, _, Some(s)) => (s.base_url, s.anon_key),
            _ => {
                return Err("Supabase config not set (provide baseUrl and anonKey)".to_string());
            }
        };

        let cfg = SupabaseConfig::new(url, key).map_err(|e| e.to_string())?;
        let subjects = db.list_subjects().map_err(|e| e.to_string())?;
        let sessions = db.list_sessions().map_err(|e| e.to_string())?;
        let tasks = db.list_tasks().map_err(|e| e.to_string())?;
        let tombstones: Vec<TombstoneEntry> = db
            .list_tombstones(None)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(TombstoneEntry::from)
            .collect();
        (cfg, subjects, sessions, tasks, tombstones)
    };

    let client = SupabaseClient::new(cfg);
    let subj_res = client
        .sync_table(&subjects, "subjects", &tombstones)
        .await
        .map_err(|e| e.to_string())?;
    let sess_res = client
        .sync_table(&sessions, "sessions", &tombstones)
        .await
        .map_err(|e| e.to_string())?;
    let task_res = client
        .sync_table(&tasks, "tasks", &tombstones)
        .await
        .map_err(|e| e.to_string())?;

    let mut tombstones_cleared = 0usize;
    {
        let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
        for s in &subj_res.to_pull {
            db.upsert_subject(s).map_err(|e| e.to_string())?;
        }
        for s in &sess_res.to_pull {
            db.upsert_session(s).map_err(|e| e.to_string())?;
        }
        for t in &task_res.to_pull {
            db.upsert_task(t).map_err(|e| e.to_string())?;
        }
        for t in &tombstones {
            if matches!(t.table_name.as_str(), "subjects" | "sessions" | "tasks")
                && db
                    .remove_tombstone(&t.id, &t.table_name)
                    .map_err(|e| e.to_string())?
            {
                tombstones_cleared += 1;
            }
        }
    }

    Ok(SupabaseSyncSummary {
        ok: true,
        subjects_pushed: subj_res.to_push.len(),
        subjects_pulled: subj_res.to_pull.len(),
        sessions_pushed: sess_res.to_push.len(),
        sessions_pulled: sess_res.to_pull.len(),
        tasks_pushed: task_res.to_push.len(),
        tasks_pulled: task_res.to_pull.len(),
        tombstones_cleared,
    })
}

// ============================================================================
// 9. Safe URL Open & Outbound Proxy Guard
// ============================================================================

/// Validates that `url` is a safe external `http://` or `https://` URL (no `javascript:`, `file:`, SSRF).
pub fn validate_external_url(url: &str) -> Result<(), String> {
    if is_safe_http_url(url) {
        Ok(())
    } else {
        Err(format!("blocked unsafe or non-http external URL: {url}"))
    }
}

#[tauri::command]
pub fn open_external_link(app: AppHandle, url: String) -> Result<(), String> {
    validate_external_url(&url)?;
    #[allow(deprecated)]
    app.shell()
        .open(&url, None)
        .map_err(|e| format!("failed to open external URL: {e}"))
}

#[tauri::command]
pub async fn secure_proxy_fetch(
    state: State<'_, AppState>,
    url: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
) -> Result<Value, String> {
    if !is_safe_http_url(&url) {
        return Err(format!("blocked unsafe proxy target URL: {url}"));
    }

    let req_method = method
        .unwrap_or_else(|| "GET".to_string())
        .to_ascii_uppercase();
    let mut builder = match req_method.as_str() {
        "GET" => state.http_client.get(&url),
        "POST" => state.http_client.post(&url),
        "PUT" => state.http_client.put(&url),
        "PATCH" => state.http_client.patch(&url),
        "DELETE" => state.http_client.delete(&url),
        other => return Err(format!("unsupported HTTP method: {other}")),
    };

    if let Some(hdrs) = headers {
        for (k, v) in hdrs {
            builder = builder.header(&k, &v);
        }
    }
    if let Some(b) = body {
        builder = builder.body(b);
    }

    let resp = builder.send().await.map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let ok = resp.status().is_success();
    let text = resp.text().await.map_err(|e| e.to_string())?;

    Ok(json!({
        "ok": ok,
        "status": status,
        "body": text,
    }))
}

// ============================================================================
// 8. FTS5 Search, Git Correlator, Strict Blocker, Exports, Digest & Flowtime
// ============================================================================

fn search_fts5_with_state(
    state: &AppState,
    query: &str,
    limit: Option<usize>,
) -> Result<Vec<SearchHit>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.search_fts5(query, limit.unwrap_or(20))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn search_fts5(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchHit>, String> {
    search_fts5_with_state(&state, &query, limit)
}

fn upsert_search_doc_with_state(
    state: &AppState,
    id: &str,
    kind: &str,
    title: &str,
    body: &str,
) -> Result<(), String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.upsert_search_doc(id, kind, title, body)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_search_doc(
    state: State<'_, AppState>,
    id: String,
    kind: String,
    title: String,
    body: String,
) -> Result<(), String> {
    upsert_search_doc_with_state(&state, &id, &kind, &title, &body)
}

#[tauri::command]
pub fn get_git_commits(
    repo_path: String,
    since_days: Option<u32>,
) -> Result<Vec<GitCommitEntry>, String> {
    scan_local_git_commits(Path::new(&repo_path), since_days.unwrap_or(7))
        .map_err(|e| e.to_string())
}

fn to_strict_block_rules(rules: &[BlockRule]) -> Vec<StrictBlockRule> {
    rules
        .iter()
        .map(|r| match r.mode.trim().to_ascii_lowercase().as_str() {
            "title" | "url" | "domain" => StrictBlockRule {
                app_pattern: String::new(),
                title_pattern: r.pattern.clone(),
                enabled: r.enabled,
            },
            "both" => StrictBlockRule {
                app_pattern: r.pattern.clone(),
                title_pattern: r.pattern.clone(),
                enabled: r.enabled,
            },
            _ => StrictBlockRule {
                app_pattern: r.pattern.clone(),
                title_pattern: String::new(),
                enabled: r.enabled,
            },
        })
        .collect()
}

pub(crate) fn evaluate_strict_block_with_state(
    state: &AppState,
    app: &str,
    title: &str,
    focus_active: bool,
) -> Result<BlockDecision, String> {
    let guard = state
        .block_rules
        .read()
        .map_err(|e| format!("block_rules lock error: {e}"))?;
    let effective_focus = focus_active && guard.global_enabled;
    let strict_rules = to_strict_block_rules(&guard.rules);
    Ok(core_evaluate_strict_block(
        app,
        title,
        effective_focus,
        &strict_rules,
    ))
}

#[tauri::command]
pub fn evaluate_strict_block(
    state: State<'_, AppState>,
    app: String,
    title: String,
    focus_active: bool,
) -> Result<BlockDecision, String> {
    evaluate_strict_block_with_state(&state, &app, &title, focus_active)
}

fn export_raw_csv_with_state(state: &AppState) -> Result<String, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.export_activity_csv().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_raw_csv(state: State<'_, AppState>) -> Result<String, String> {
    export_raw_csv_with_state(&state)
}

fn export_full_json_with_state(state: &AppState) -> Result<String, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.export_full_json().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_full_json(state: State<'_, AppState>) -> Result<String, String> {
    export_full_json_with_state(&state)
}

#[tauri::command]
pub fn generate_daily_digest(input: DailyDigestInput) -> String {
    generate_daily_digest_markdown(&input)
}

#[tauri::command]
pub fn get_flowtime_break(elapsed_secs: u64) -> u64 {
    calculate_flowtime_break_secs(elapsed_secs)
}

#[tauri::command]
pub fn get_cbt_prompts() -> Vec<CbtDistractionPrompt> {
    cbt_distraction_prompts()
}

fn list_regex_rules_with_state(state: &AppState) -> Result<Vec<RegexRule>, String> {
    let db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.get_kv::<Vec<RegexRule>>(KV_REGEX_RULES_KEY)
        .map(|opt| opt.unwrap_or_default())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_regex_rules(state: State<'_, AppState>) -> Result<Vec<RegexRule>, String> {
    list_regex_rules_with_state(&state)
}

fn save_regex_rules_with_state(
    state: &AppState,
    rules: Vec<RegexRule>,
) -> Result<Vec<RegexRule>, String> {
    let mut db = state.db.lock().map_err(|e| format!("db lock error: {e}"))?;
    db.set_kv(KV_REGEX_RULES_KEY, &rules)
        .map_err(|e| e.to_string())?;
    Ok(rules)
}

#[tauri::command]
pub fn save_regex_rules(
    state: State<'_, AppState>,
    rules: Vec<RegexRule>,
) -> Result<Vec<RegexRule>, String> {
    save_regex_rules_with_state(&state, rules)
}

fn extract_domain_from_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    without_scheme
        .split(['/', '?', '#', ':'])
        .next()
        .unwrap_or("")
        .to_string()
}

// ============================================================================
// Unit Tests for AppState & Command Logic
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use pulseforge_tracker::ActivitySegment;

    #[test]
    fn app_state_initializes_in_memory_and_persists_settings() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        let mut settings = state.settings.read().unwrap().clone();
        assert_eq!(settings.theme, "ocean");

        settings.daily_goal_hours = 6.5;
        settings.mask_subject_in_rpc = true;
        settings.eye_care_2020_enabled = false;
        state.apply_settings(settings.clone()).expect("apply_settings");

        let db = state.db.lock().unwrap();
        let loaded: AppSettings = db
            .get_kv(crate::state::KV_SETTINGS_KEY)
            .unwrap()
            .expect("persisted settings");
        assert_eq!(loaded.daily_goal_hours, 6.5);
        assert!(loaded.mask_subject_in_rpc);
        drop(db);

        let engine = state.break_engine.lock().unwrap();
        assert!(!engine.settings.eye_care_2020_enabled);

        let rpc_cfg = state.discord_settings.read().unwrap();
        assert!(rpc_cfg.mask_subject);
    }

    #[test]
    fn app_state_records_activity_segment_and_enforces_db_persistence() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        let seg = ActivitySegment {
            process: "Code".to_string(),
            title: "commands.rs - PulseForge".to_string(),
            start_ms: 1_700_000_000_000,
            end_ms: 1_700_000_060_000,
            is_afk: false,
        };
        let rec = state
            .record_activity_segment(&seg)
            .expect("record segment");
        assert_eq!(rec.duration_seconds, 60);
        assert_eq!(rec.active_seconds, 60);
        assert_eq!(rec.afk_seconds, 0);

        let db = state.db.lock().unwrap();
        let list = db.list_activity_log(10).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].raw_process, "Code");
    }

    #[test]
    fn encrypted_backup_export_and_import_roundtrips_all_domain_data() {
        let state = AppState::new_in_memory().expect("source state");
        {
            let db = state.db.lock().unwrap();
            db.upsert_subject(&SubjectRecord {
                id: "sub-rust".into(),
                name: "Rust Systems".into(),
                color: "#f97316".into(),
                target_hours: Some(20.0),
                weekly_goal_minutes: Some(420),
                emoji: Some("🦀".into()),
                url: None,
                created_at: Some("2026-01-01T00:00:00Z".into()),
                updated_at: Some("2026-01-02T00:00:00Z".into()),
            })
            .unwrap();
            db.upsert_task(&TaskRecord {
                id: "task-1".into(),
                title: "Wire Tauri commands".into(),
                description: None,
                subject_id: Some("sub-rust".into()),
                estimated_minutes: Some(45),
                actual_minutes: None,
                status: "todo".into(),
                priority: Some("high".into()),
                due_date: None,
                created_at: "2026-01-01T00:00:00Z".into(),
                updated_at: None,
                completed_at: None,
            })
            .unwrap();
        }

        let envelope =
            export_encrypted_backup_with_state(&state, "correct-horse-battery-staple").unwrap();
        assert!(envelope.pulseforge_encrypted);
        assert_eq!(envelope.algorithm, "AES-256-GCM");

        // Wrong passphrase must fail
        let target = AppState::new_in_memory().expect("target state");
        assert!(import_encrypted_backup_with_state(&target, &envelope, "wrong-pass").is_err());

        // Correct passphrase restores records
        let bundle =
            import_encrypted_backup_with_state(&target, &envelope, "correct-horse-battery-staple")
                .unwrap();
        assert_eq!(bundle.subjects.len(), 1);
        assert_eq!(bundle.tasks.len(), 1);

        let db = target.db.lock().unwrap();
        let subjects = db.list_subjects().unwrap();
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].name, "Rust Systems");
    }

    #[test]
    fn wakatime_cfg_builder_creates_and_updates_ini_cleanly() {
        let created = build_wakatime_cfg_content(None, 7777, "pulseforge-local");
        assert!(created.contains("[settings]"));
        assert!(created.contains("api_url = http://127.0.0.1:7777/api/v1"));
        assert!(created.contains("api_key = pulseforge-local"));

        let existing = "[settings]\ndebug = false\napi_url = https://wakatime.com/api/v1\n";
        let updated = build_wakatime_cfg_content(Some(existing), 7778, "custom-key");
        assert!(updated.contains("debug = false"));
        assert!(updated.contains("api_url = http://127.0.0.1:7778/api/v1"));
        assert!(!updated.contains("https://wakatime.com"));
        assert!(updated.contains("api_key = custom-key"));
    }

    #[test]
    fn validate_external_url_blocks_dangerous_schemes_and_private_ips() {
        assert!(validate_external_url("https://github.com/pulseforge").is_ok());
        assert!(validate_external_url("http://example.com/docs").is_ok());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_external_url("http://127.0.0.1:7777/secret").is_err());
        assert!(validate_external_url("http://169.254.169.254/latest/meta-data/").is_err());
    }

    #[test]
    fn sm2_and_focus_score_helpers_compute_expected_values() {
        let card = SM2CardData::default();
        let step1 = sm2_review_card(card, ReviewGrade::Good, Some("card-1".into()));
        assert_eq!(step1.learning_step, 1);
        let graduated = sm2_review_card(step1, ReviewGrade::Easy, Some("card-1".into()));
        assert!(graduated.interval >= 1);
        assert!(graduated.ease_factor >= 1.3);

        let score = compute_focus_score(FocusScoreFactors {
            study_minutes: 120.0,
            completed_sessions: 3,
            total_planned_sessions: 3,
            break_adherence_count: Some(4),
            distraction_seconds: Some(0),
        });
        assert!(score.score >= 80);
    }

    #[test]
    fn extract_domain_from_url_parses_host_cleanly() {
        assert_eq!(
            extract_domain_from_url("https://docs.rs/tauri/latest/tauri/"),
            "docs.rs"
        );
        assert_eq!(
            extract_domain_from_url("http://localhost:5173/#/dashboard"),
            "localhost"
        );
    }

    #[test]
    fn fts5_upsert_and_search_roundtrips_documents() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        upsert_search_doc_with_state(
            &state,
            "note-1",
            "note",
            "Rust Ownership",
            "Borrow checker ensures memory safety without garbage collection.",
        )
        .unwrap();

        let hits = search_fts5_with_state(&state, "ownership", Some(5)).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "note-1");
        assert_eq!(hits[0].kind, "note");
    }

    #[test]
    fn strict_block_evaluates_rules_only_when_focus_and_global_enabled() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        {
            let mut guard = state.block_rules.write().unwrap();
            guard.global_enabled = true;
            guard.rules = vec![
                BlockRule {
                    id: "r1".into(),
                    pattern: "youtube".into(),
                    mode: "title".into(),
                    enabled: true,
                },
                BlockRule {
                    id: "r2".into(),
                    pattern: "discord".into(),
                    mode: "app".into(),
                    enabled: true,
                },
            ];
        }

        let blocked =
            evaluate_strict_block_with_state(&state, "chrome.exe", "YouTube - Music", true)
                .unwrap();
        assert!(blocked.blocked);

        let inactive =
            evaluate_strict_block_with_state(&state, "chrome.exe", "YouTube - Music", false)
                .unwrap();
        assert!(!inactive.blocked);

        {
            let mut guard = state.block_rules.write().unwrap();
            guard.global_enabled = false;
        }
        let disabled_globally =
            evaluate_strict_block_with_state(&state, "Discord.exe", "General", true).unwrap();
        assert!(!disabled_globally.blocked);
    }

    #[test]
    fn raw_csv_and_full_json_exports_include_recorded_activity() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        let seg = ActivitySegment {
            process: "Code".to_string(),
            title: "main.rs - PulseForge".to_string(),
            start_ms: 1_700_000_000_000,
            end_ms: 1_700_000_030_000,
            is_afk: false,
        };
        state.record_activity_segment(&seg).unwrap();

        let csv = export_raw_csv_with_state(&state).unwrap();
        assert!(csv.starts_with("id,app_name,raw_process,title,"));
        assert!(csv.contains("main.rs - PulseForge"));

        let json_str = export_full_json_with_state(&state).unwrap();
        let parsed: Value = serde_json::from_str(&json_str).unwrap();
        assert_eq!(parsed["activityLog"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn daily_digest_flowtime_and_cbt_commands_return_expected_outputs() {
        let md = generate_daily_digest(DailyDigestInput {
            date: "2026-12-10".into(),
            total_focus_secs: 3600,
            completed_sessions: 2,
            completed_tasks: 3,
            focus_score: 92,
            top_subjects: vec![("Rust".into(), 3600)],
            streak_days: 5,
        });
        assert!(md.contains("# Daily Focus Digest — 2026-12-10"));
        assert!(md.contains("**Rust**: 1h 0m"));

        assert_eq!(get_flowtime_break(1500), 300);
        assert_eq!(get_flowtime_break(60), 60);
        assert!(!get_cbt_prompts().is_empty());
    }

    #[test]
    fn regex_rules_list_and_save_roundtrips_via_sqlite_kv() {
        let state = AppState::new_in_memory().expect("in-memory AppState");
        assert!(list_regex_rules_with_state(&state).unwrap().is_empty());

        let rules = vec![RegexRule {
            id: "rx-1".into(),
            app_pattern: Some("Code".into()),
            title_pattern: None,
            category: AppCategory::IdeCode,
            priority: 10,
            enabled: true,
        }];
        let saved = save_regex_rules_with_state(&state, rules.clone()).unwrap();
        assert_eq!(saved, rules);

        let loaded = list_regex_rules_with_state(&state).unwrap();
        assert_eq!(loaded, rules);
    }

    #[test]
    fn get_git_commits_errors_cleanly_on_missing_repo() {
        let missing = std::env::temp_dir().join("pulseforge_missing_repo_test_999");
        let err = get_git_commits(missing.to_string_lossy().to_string(), Some(7)).unwrap_err();
        assert!(!err.is_empty());
    }
}
