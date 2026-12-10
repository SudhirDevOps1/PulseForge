//! Error types for `pulseforge-rpc`.

use thiserror::Error;

/// Errors produced by the Discord Rich Presence IPC client.
#[derive(Debug, Error)]
pub enum RpcError {
    /// Underlying pipe or socket I/O error.
    #[error("IPC I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization/deserialization error.
    #[error("IPC JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// Malformed binary IPC frame.
    #[error("invalid IPC frame: {0}")]
    InvalidFrame(String),

    /// Client is not connected to a Discord IPC pipe.
    #[error("not connected to Discord IPC")]
    NotConnected,

    /// No Discord IPC pipe (`discord-ipc-0..9`) was available.
    #[error("no Discord IPC pipe found (tried 0..=9)")]
    PipeNotFound,
}
