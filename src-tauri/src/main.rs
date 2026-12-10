#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod commands;
mod pip;
mod state;
mod tray;

use chrono::Utc;
use tauri::{Emitter, Manager, RunEvent};
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

fn flush_on_exit(state: &AppState) {
    let now_ms = Utc::now().timestamp_millis().max(0) as u64;
    if let Ok(mut poller) = state.eco_poller.lock() {
        if let Some(seg) = poller.flush_boundary(now_ms) {
            if let Err(err) = state.record_activity_segment(&seg) {
                warn!("failed to flush boundary segment on exit: {err}");
            }
        }
    }

    // Best-effort clear Discord Rich Presence on exit without blocking shutdown indefinitely.
    let rpc = state.discord_rpc.clone();
    tauri::async_runtime::spawn(async move {
        let mut guard = rpc.lock().await;
        if let Some(mut client) = guard.take() {
            let _ = client.clear_activity().await;
        }
    });
}

fn main() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("FlowTrackPro"));

            let state = AppState::new(data_dir)
                .map_err(|e| std::io::Error::other(format!("AppState init failed: {e}")))?;

            app.manage(state.clone());
            if let Err(err) = tray::setup_tray(app) {
                warn!("tray icon initialization skipped: {err}");
            }

            background::start_background_services(app.handle(), state);
            info!("FlowTrack Pro Tauri backend initialized");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // App / Window / Tray / PiP
            commands::get_app_version,
            commands::get_data_directory_path,
            commands::window_minimize,
            commands::window_maximize,
            commands::window_close,
            commands::is_window_maximized,
            commands::focus_main_window,
            commands::toggle_always_on_top,
            commands::open_pip_window,
            commands::close_pip_window,
            commands::update_tray_status,
            commands::sync_timer_state,
            commands::request_timer_sync,
            commands::purge_memory,
            // SQLite KV & Domain CRUD
            commands::db_get_kv,
            commands::db_set_kv,
            commands::db_delete_kv,
            commands::db_list_subjects,
            commands::db_upsert_subject,
            commands::db_delete_subject,
            commands::db_list_sessions,
            commands::db_upsert_session,
            commands::db_delete_session,
            commands::db_list_tasks,
            commands::db_upsert_task,
            commands::db_delete_task,
            commands::db_list_flashcards,
            commands::db_upsert_flashcard,
            commands::db_list_notes,
            commands::db_upsert_note,
            commands::db_list_whiteboards,
            commands::db_upsert_whiteboard,
            commands::db_list_mindmaps,
            commands::db_upsert_mindmap,
            commands::db_list_exams,
            commands::db_upsert_exam,
            commands::get_desktop_settings,
            commands::save_desktop_settings,
            // Activity Log, Eco-Loop, Webview & App Blocker
            commands::get_active_window,
            commands::get_foreground_window,
            commands::get_idle_time_ms,
            commands::get_activity_log,
            commands::get_tracked_dates,
            commands::clear_activity_log,
            commands::get_eco_loop_status,
            commands::tracking_capability,
            commands::set_focus_session_active,
            commands::webview_activity_report,
            commands::webview_activity_clear,
            commands::get_active_webview_domain,
            commands::get_block_rules,
            commands::save_block_rules,
            commands::classify_app,
            // WakaTime Heartbeats & .wakatime.cfg
            commands::heartbeat_status,
            commands::heartbeat_get_day,
            commands::heartbeat_stats,
            commands::heartbeat_clear,
            commands::heartbeat_set_config,
            commands::send_test_heartbeat,
            commands::auto_configure_wakatime_cfg,
            // Discord Rich Presence
            commands::discord_get_status,
            commands::discord_update_settings,
            commands::discord_set_activity,
            commands::discord_clear_activity,
            // BreakEngine, SM-2 & FocusScore
            commands::break_engine_status,
            commands::break_engine_tick,
            commands::break_engine_complete,
            commands::sm2_review_card,
            commands::compute_focus_score,
            // Encrypted Backup & Supabase LWW Sync
            commands::export_encrypted_backup,
            commands::import_encrypted_backup,
            commands::set_supabase_config,
            commands::sync_supabase_now,
            // Safe URL Open & Outbound Proxy
            commands::open_external_link,
            commands::secure_proxy_fetch,
            // Search, Git Correlator, Strict Blocker, Exports, Digest, Flowtime & Regex Rules
            commands::search_fts5,
            commands::upsert_search_doc,
            commands::get_git_commits,
            commands::evaluate_strict_block,
            commands::export_raw_csv,
            commands::export_full_json,
            commands::generate_daily_digest,
            commands::get_flowtime_break,
            commands::get_cbt_prompts,
            commands::list_regex_rules,
            commands::save_regex_rules,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            let _ = app_handle.emit("save-session-state-sync", serde_json::json!({}));
            if let Some(state) = app_handle.try_state::<AppState>() {
                flush_on_exit(&state);
            }
        }
    });
}
