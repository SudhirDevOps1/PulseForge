//! Data models for the WakaTime loopback receiver and local query API.

use serde::{Deserialize, Serialize};

/// Default WakaTime loopback receiver port.
pub const DEFAULT_WAKATIME_PORT: u16 = 7777;
/// Default local query API port (compatible with `web-app/backend.py`).
pub const DEFAULT_LOCAL_QUERY_PORT: u16 = 5001;
/// Maximum number of heartbeats or activity entries retained in memory.
pub const MAX_IN_MEMORY_ENTRIES: usize = 2_000;
/// Maximum HTTP request body size (2 MiB).
pub const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// Configuration for the WakaTime loopback receiver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakatimeConfig {
    /// Port to bind on `127.0.0.1` (`0` for ephemeral test port).
    pub port: u16,
    /// Whether an API key is required on heartbeat endpoints.
    pub require_api_key: bool,
    /// Expected API key when `require_api_key` is true.
    pub api_key: String,
}

impl Default for WakatimeConfig {
    fn default() -> Self {
        Self {
            port: DEFAULT_WAKATIME_PORT,
            require_api_key: false,
            api_key: "00000000-0000-4000-8000-000000000000".to_string(),
        }
    }
}

/// Incoming WakaTime heartbeat payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeartbeatInput {
    /// File path, app, or domain entity.
    pub entity: String,
    /// Heartbeat type (`"file"`, `"app"`, `"domain"`).
    #[serde(default)]
    pub r#type: Option<String>,
    /// Unix timestamp in seconds (fractional allowed).
    #[serde(default)]
    pub time: Option<f64>,
    /// Project or workspace name.
    #[serde(default)]
    pub project: Option<String>,
    /// Git branch name.
    #[serde(default)]
    pub branch: Option<String>,
    /// Programming language.
    #[serde(default)]
    pub language: Option<String>,
    /// Category (e.g. `"coding"`, `"debugging"`).
    #[serde(default)]
    pub category: Option<String>,
    /// Whether this heartbeat was triggered by a file write.
    #[serde(default)]
    pub is_write: Option<bool>,
    /// Total lines in file.
    #[serde(default)]
    pub lines: Option<u64>,
    /// Current line number.
    #[serde(default)]
    pub lineno: Option<u64>,
    /// Current cursor column.
    #[serde(default)]
    pub cursorpos: Option<u64>,
    /// Editor name (optional; inferred from `User-Agent` if omitted).
    #[serde(default)]
    pub editor: Option<String>,
    /// Machine name.
    #[serde(default)]
    pub machine_name: Option<String>,
}

/// Normalized stored heartbeat record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeartbeatRecord {
    /// Deterministic or unique heartbeat identifier.
    pub id: String,
    /// Sanitized entity path (up to 500 chars).
    pub entity: String,
    /// Heartbeat type.
    pub r#type: String,
    /// Unix timestamp in seconds.
    pub time: f64,
    /// Project name.
    pub project: String,
    /// Git branch.
    pub branch: String,
    /// Language.
    pub language: String,
    /// Category.
    pub category: String,
    /// Whether triggered by file write.
    pub is_write: bool,
    /// Total lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u64>,
    /// Line number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lineno: Option<u64>,
    /// Cursor position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursorpos: Option<u64>,
    /// Editor name.
    pub editor: String,
    /// Machine name.
    pub machine_name: String,
}

/// Health response returned by `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    /// Always `true` when healthy.
    pub ok: bool,
    /// Service name.
    pub service: String,
    /// Status string (`"online"`).
    pub status: String,
    /// Bound port.
    pub port: u16,
    /// Number of heartbeats currently buffered for today.
    pub heartbeats_today: usize,
}

/// Query parameters for `GET /api/v1/heartbeats`.
#[derive(Debug, Default, Deserialize)]
pub struct HeartbeatQuery {
    /// Maximum number of recent heartbeats to return.
    pub limit: Option<usize>,
}

/// Incoming activity entry for the optional port 5001 local query API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalActivityInput {
    /// Process or app name.
    pub process: String,
    /// Window title.
    #[serde(default)]
    pub title: String,
    /// Duration in seconds.
    #[serde(default)]
    pub duration_secs: f64,
    /// Timestamp in epoch milliseconds (optional; defaults to now).
    #[serde(default)]
    pub timestamp_ms: Option<u64>,
    /// Optional category.
    #[serde(default)]
    pub category: Option<String>,
}

/// Stored activity entry for the optional port 5001 local query API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalActivityRecord {
    /// Process or app name.
    pub process: String,
    /// Window title.
    pub title: String,
    /// Duration in seconds.
    pub duration_secs: f64,
    /// Timestamp in epoch milliseconds.
    pub timestamp_ms: u64,
    /// Category.
    pub category: String,
}
