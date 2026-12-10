use std::time::Duration;

use chrono::Utc;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tracing::{error, info, warn};

use pulseforge_core::break_engine::BreakDecision;
use pulseforge_tracker::{NativeSystemSampler, PollState, SystemSampler};
use pulseforge_wakatime::{
    bind_loopback, local_query_router, wakatime_router, DEFAULT_LOCAL_QUERY_PORT,
    DEFAULT_WAKATIME_PORT,
};

use crate::state::AppState;

/// Payload emitted on `tracker:activity` / `active-window-changed`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerActivityEvent {
    pub process: String,
    pub title: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub is_afk: bool,
}

/// Payload emitted on `tracker:afk` / `user-afk-status-changed`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerAfkEvent {
    pub is_afk: bool,
    pub idle_secs: u64,
    pub poll_state: PollState,
}

/// Payload emitted on `break:tick` and `break:trigger`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakTickEvent {
    pub continuous_seconds: u64,
    pub break_remaining_seconds: u64,
    pub breaks_taken: u32,
    pub triggered: Option<String>,
    pub duration_seconds: Option<u64>,
    pub suppressed_reason: Option<String>,
}

/// Spawns all async background services on Tauri setup:
/// 1. Adaptive Eco-Loop window tracker (`3.0s` -> `4.5s` -> `6.0s`)
/// 2. WakaTime HTTP loopback server (`127.0.0.1:7777`)
/// 3. Optional local query REST API (`127.0.0.1:5001`)
/// 4. BreakEngine 1s tick emitter
pub fn start_background_services(app: &AppHandle, state: AppState) {
    spawn_eco_loop_tracker(app.clone(), state.clone());
    spawn_wakatime_server(state.clone());
    if std::env::var("PULSEFORGE_LOCAL_API").ok().as_deref() == Some("1") {
        spawn_local_query_server(state.clone());
    }
    spawn_break_engine_loop(app.clone(), state);
}

fn spawn_eco_loop_tracker(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        // Initial startup delay matching Electron's 1000ms settle window.
        tokio::time::sleep(Duration::from_millis(1_000)).await;
        let mut last_afk = false;

        loop {
            let now_ms = Utc::now().timestamp_millis().max(0) as u64;
            let tick_res = {
                let mut poller = match state.eco_poller.lock() {
                    Ok(guard) => guard,
                    Err(e) => {
                        error!("eco_poller lock poisoned: {e}");
                        break;
                    }
                };
                poller.tick(now_ms)
            };

            match tick_res {
                Ok(outcome) => {
                    if let Some(seg) = outcome.flushed_segment {
                        if let Err(err) = state.record_activity_segment(&seg) {
                            warn!("failed to persist activity segment: {err}");
                        }
                        if !seg.is_afk
                            && state
                                .focus_session_active
                                .load(std::sync::atomic::Ordering::Relaxed)
                        {
                            if let Ok(decision) = crate::commands::evaluate_strict_block_with_state(
                                &state,
                                &seg.process,
                                &seg.title,
                                true,
                            ) {
                                if decision.blocked {
                                    let _ = app.emit("blocker:triggered", &decision);
                                }
                            }
                        }
                        let payload = TrackerActivityEvent {
                            process: seg.process,
                            title: seg.title,
                            start_ms: seg.start_ms,
                            end_ms: seg.end_ms,
                            is_afk: seg.is_afk,
                        };
                        let _ = app.emit("tracker:activity", &payload);
                        let _ = app.emit("active-window-changed", &payload);
                    }

                    let is_afk = outcome.state == PollState::Afk;
                    if is_afk != last_afk {
                        last_afk = is_afk;
                        let afk_payload = TrackerAfkEvent {
                            is_afk,
                            idle_secs: outcome.idle_secs,
                            poll_state: outcome.state,
                        };
                        let _ = app.emit("tracker:afk", &afk_payload);
                        let _ = app.emit("user-afk-status-changed", &afk_payload);
                    }

                    tokio::time::sleep(outcome.next_delay).await;
                }
                Err(err) => {
                    warn!("eco-loop tick error: {err}");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    });
}

fn spawn_wakatime_server(state: AppState) {
    tauri::async_runtime::spawn(async move {
        match bind_loopback(DEFAULT_WAKATIME_PORT).await {
            Ok((listener, addr)) => {
                info!("WakaTime loopback server listening on http://{addr}");
                state
                    .wakatime_port
                    .store(addr.port(), std::sync::atomic::Ordering::Relaxed);
                state.wakatime.set_port(addr.port());

                let router = wakatime_router(state.wakatime.clone());
                if let Err(err) = axum::serve(listener, router).await {
                    error!("WakaTime loopback server exited with error: {err}");
                }
            }
            Err(err) => {
                warn!("Could not bind WakaTime server on 127.0.0.1:{DEFAULT_WAKATIME_PORT}: {err}");
            }
        }
    });
}

fn spawn_local_query_server(state: AppState) {
    tauri::async_runtime::spawn(async move {
        match bind_loopback(DEFAULT_LOCAL_QUERY_PORT).await {
            Ok((listener, addr)) => {
                info!("Local query API listening on http://{addr}");
                state
                    .local_query_port
                    .store(addr.port(), std::sync::atomic::Ordering::Relaxed);

                let router = local_query_router(state.local_query.clone());
                if let Err(err) = axum::serve(listener, router).await {
                    error!("Local query API exited with error: {err}");
                }
            }
            Err(err) => {
                warn!(
                    "Could not bind optional local query API on 127.0.0.1:{DEFAULT_LOCAL_QUERY_PORT}: {err}"
                );
            }
        }
    });
}

fn spawn_break_engine_loop(app: AppHandle, state: AppState) {
    tauri::async_runtime::spawn(async move {
        let sampler = NativeSystemSampler::new();
        let mut interval = tokio::time::interval(Duration::from_secs(1));

        loop {
            interval.tick().await;
            let idle_ms = sampler.idle_seconds().unwrap_or(0).saturating_mul(1000);

            let event = {
                let mut engine = match state.break_engine.lock() {
                    Ok(guard) => guard,
                    Err(e) => {
                        error!("break_engine lock poisoned: {e}");
                        break;
                    }
                };
                let decision = engine.tick(1, idle_ms, false, false, false);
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

                BreakTickEvent {
                    continuous_seconds: engine.continuous_seconds,
                    break_remaining_seconds: engine.break_remaining_seconds,
                    breaks_taken: engine.breaks_taken,
                    triggered,
                    duration_seconds,
                    suppressed_reason,
                }
            };

            if let Some(ref break_kind) = event.triggered {
                let _ = crate::tray::update_tray_status(&app, &format!("Break: {break_kind}"));
                let _ = app.emit("break:trigger", &event);
            }
            let _ = app.emit("break:tick", &event);
        }
    });
}
