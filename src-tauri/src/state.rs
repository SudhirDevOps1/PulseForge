use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU16},
        Arc, Mutex, RwLock,
    },
};

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use pulseforge_core::{
    break_engine::{BreakEngine, BreakSettings},
    categorizer::classify_application,
    models::AppSettings,
};
use pulseforge_db::{ActivityLogRecord, AppDatabase};
use pulseforge_rpc::{DiscordRpcClient, DEFAULT_CLIENT_ID};
use pulseforge_tracker::{ActivitySegment, EcoLoopConfig, EcoLoopPoller, NativeSystemSampler};
use pulseforge_wakatime::{LocalQueryState, WakatimeConfig, WakatimeState};

/// KV store key for persisted [`AppSettings`].
pub const KV_SETTINGS_KEY: &str = "desktop_settings";
/// KV store key for persisted [`DiscordSettings`].
pub const KV_DISCORD_SETTINGS_KEY: &str = "discord_settings";
/// KV store key for persisted [`BlockRulesState`].
pub const KV_BLOCK_RULES_KEY: &str = "block_rules";
/// KV store key for persisted custom regex categorization rules.
pub const KV_REGEX_RULES_KEY: &str = "regex_rules";
/// KV store key for persisted [`WakatimeConfig`].
pub const KV_WAKATIME_CONFIG_KEY: &str = "wakatime_config";
/// KV store key for persisted Supabase sync credentials.
pub const KV_SUPABASE_CONFIG_KEY: &str = "supabase_config";

/// Discord Rich Presence user configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordSettings {
    pub enabled: bool,
    pub client_id: String,
    pub mask_subject: bool,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: DEFAULT_CLIENT_ID.to_string(),
            mask_subject: false,
        }
    }
}

/// Active web portal view metadata reported by `WebPortalsPage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebviewActivityInfo {
    pub url: String,
    pub domain: String,
    pub title: String,
    pub reported_at_ms: i64,
}

/// Distraction blocker rule entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockRule {
    pub id: String,
    pub pattern: String,
    pub mode: String,
    pub enabled: bool,
}

/// Persisted app/site blocking configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockRulesState {
    pub global_enabled: bool,
    pub rules: Vec<BlockRule>,
}

/// Shared Tauri application state wiring all 6 PulseForge workspace crates.
#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<AppDatabase>>,
    pub wakatime: WakatimeState,
    pub local_query: LocalQueryState,
    pub discord_rpc: Arc<tokio::sync::Mutex<Option<DiscordRpcClient>>>,
    pub discord_settings: Arc<RwLock<DiscordSettings>>,
    pub break_engine: Arc<Mutex<BreakEngine>>,
    pub eco_poller: Arc<Mutex<EcoLoopPoller<NativeSystemSampler>>>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub focus_session_active: Arc<AtomicBool>,
    pub webview_activity: Arc<RwLock<Option<WebviewActivityInfo>>>,
    pub block_rules: Arc<RwLock<BlockRulesState>>,
    pub data_dir: PathBuf,
    pub http_client: reqwest::Client,
    pub wakatime_port: Arc<AtomicU16>,
    pub local_query_port: Arc<AtomicU16>,
    pub started_at_ms: i64,
}

impl AppState {
    /// Initializes persistent [`AppState`] backed by `<data_dir>/pulseforge.db`.
    pub fn new(data_dir: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        let db_path = data_dir.join("pulseforge.db");
        // One-time continuity for data created before the FlowTrack -> PulseForge rename.
        let legacy_db_path = data_dir.join("flowtrack.db");
        if !db_path.exists() && legacy_db_path.exists() {
            let _ = std::fs::rename(&legacy_db_path, &db_path);
        }
        let db = AppDatabase::open(db_path)?;
        Self::from_database(db, data_dir)
    }

    /// Initializes an in-memory [`AppState`] suitable for unit tests.
    #[cfg(test)]
    pub fn new_in_memory() -> anyhow::Result<Self> {
        let db = AppDatabase::open_in_memory()?;
        let data_dir = std::env::temp_dir().join(format!("pulseforge-test-{}", uuid::Uuid::new_v4()));
        Self::from_database(db, data_dir)
    }

    fn from_database(db: AppDatabase, data_dir: PathBuf) -> anyhow::Result<Self> {
        let settings: AppSettings = db
            .get_kv(KV_SETTINGS_KEY)
            .ok()
            .flatten()
            .unwrap_or_default();

        let mut discord_settings: DiscordSettings = db
            .get_kv(KV_DISCORD_SETTINGS_KEY)
            .ok()
            .flatten()
            .unwrap_or_default();
        discord_settings.mask_subject = settings.mask_subject_in_rpc || discord_settings.mask_subject;

        let block_rules: BlockRulesState = db
            .get_kv(KV_BLOCK_RULES_KEY)
            .ok()
            .flatten()
            .unwrap_or_default();

        let wakatime_cfg: WakatimeConfig = db
            .get_kv(KV_WAKATIME_CONFIG_KEY)
            .ok()
            .flatten()
            .unwrap_or_default();

        let break_settings = BreakSettings {
            eye_care_2020_enabled: settings.eye_care_2020_enabled,
            continuous_focus_50_enabled: settings.continuous_focus_50_enabled,
            posture_stretch_90_enabled: settings.posture_stretch_90_enabled,
            ..BreakSettings::default()
        };

        let eco_poller = EcoLoopPoller::new(NativeSystemSampler::new(), EcoLoopConfig::default())?;

        Ok(Self {
            db: Arc::new(Mutex::new(db)),
            wakatime: WakatimeState::new(wakatime_cfg),
            local_query: LocalQueryState::new(),
            discord_rpc: Arc::new(tokio::sync::Mutex::new(None)),
            discord_settings: Arc::new(RwLock::new(discord_settings)),
            break_engine: Arc::new(Mutex::new(BreakEngine::new(break_settings))),
            eco_poller: Arc::new(Mutex::new(eco_poller)),
            settings: Arc::new(RwLock::new(settings)),
            focus_session_active: Arc::new(AtomicBool::new(false)),
            webview_activity: Arc::new(RwLock::new(None)),
            block_rules: Arc::new(RwLock::new(block_rules)),
            data_dir,
            http_client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()?,
            wakatime_port: Arc::new(AtomicU16::new(0)),
            local_query_port: Arc::new(AtomicU16::new(0)),
            started_at_ms: Utc::now().timestamp_millis(),
        })
    }

    /// Persists a completed [`ActivitySegment`] from the Eco-Loop into SQLite `activity_log`.
    pub fn record_activity_segment(&self, segment: &ActivitySegment) -> Result<ActivityLogRecord, String> {
        let duration_secs = segment.duration_ms() / 1000;
        let (active_seconds, afk_seconds) = if segment.is_afk {
            (0, duration_secs)
        } else {
            (duration_secs, 0)
        };

        let start_dt: DateTime<Utc> = Utc
            .timestamp_millis_opt(segment.start_ms as i64)
            .single()
            .unwrap_or_else(Utc::now);

        let category = classify_application(&segment.process, &segment.title, None);
        let app_name = format!("{:?}", category);

        let record = ActivityLogRecord {
            id: format!("seg-{}-{}", segment.start_ms, segment.process),
            app_name: if segment.process.is_empty() {
                app_name
            } else {
                segment.process.clone()
            },
            raw_process: segment.process.clone(),
            title: segment.title.clone(),
            duration_seconds: duration_secs,
            active_seconds,
            afk_seconds,
            start_time: start_dt.to_rfc3339(),
            date: start_dt.format("%Y-%m-%d").to_string(),
            is_afk: segment.is_afk,
            idle_seconds: if segment.is_afk { duration_secs } else { 0 },
        };

        let mut db = self.db.lock().map_err(|e| format!("db lock poisoned: {e}"))?;
        db.insert_activity(&record)
            .map_err(|e| format!("failed to insert activity: {e}"))?;

        if !record.is_afk && (!record.app_name.is_empty() || !record.title.is_empty()) {
            let _ = db.upsert_search_doc(&record.id, "activity", &record.app_name, &record.title);
        }

        Ok(record)
    }

    /// Updates [`AppSettings`] in memory, SQLite `kv_store`, and syncs [`BreakEngine`] settings.
    pub fn apply_settings(&self, new_settings: AppSettings) -> Result<(), String> {
        {
            let mut db = self.db.lock().map_err(|e| format!("db lock poisoned: {e}"))?;
            db.set_kv(KV_SETTINGS_KEY, &new_settings)
                .map_err(|e| format!("failed to persist settings: {e}"))?;
        }

        if let Ok(mut guard) = self.settings.write() {
            *guard = new_settings.clone();
        }

        if let Ok(mut engine) = self.break_engine.lock() {
            engine.settings.eye_care_2020_enabled = new_settings.eye_care_2020_enabled;
            engine.settings.continuous_focus_50_enabled = new_settings.continuous_focus_50_enabled;
            engine.settings.posture_stretch_90_enabled = new_settings.posture_stretch_90_enabled;
        }

        if let Ok(mut rpc_cfg) = self.discord_settings.write() {
            rpc_cfg.mask_subject = new_settings.mask_subject_in_rpc;
        }

        Ok(())
    }
}
