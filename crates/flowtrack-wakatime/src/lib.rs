//! Loopback WakaTime & ActivityWatch HTTP receiver (`127.0.0.1:7777`)
//! and optional local query API (`127.0.0.1:5001`).

pub mod error;
pub mod middleware;
pub mod models;
pub mod server;

pub use error::WakatimeError;
pub use middleware::{
    is_allowed_loopback_origin, is_valid_loopback_host, loopback_security_middleware,
};
pub use models::{
    HealthResponse, HeartbeatInput, HeartbeatQuery, HeartbeatRecord, LocalActivityInput,
    LocalActivityRecord, WakatimeConfig, DEFAULT_LOCAL_QUERY_PORT, DEFAULT_WAKATIME_PORT,
    MAX_BODY_BYTES, MAX_IN_MEMORY_ENTRIES,
};
pub use server::{bind_loopback, local_query_router, wakatime_router, LocalQueryState, WakatimeState};

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
