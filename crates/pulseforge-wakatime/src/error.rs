//! Error types for `pulseforge-wakatime`.

use thiserror::Error;

/// Errors produced by the WakaTime loopback receiver or local query server.
#[derive(Debug, Error)]
pub enum WakatimeError {
    /// Failed to bind the loopback TCP listener.
    #[error("failed to bind loopback listener on {addr}: {source}")]
    Bind {
        /// Address attempted.
        addr: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// Server runtime error.
    #[error("http server error: {0}")]
    Server(String),
}
