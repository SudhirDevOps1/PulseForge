//! Error types for `pulseforge-tracker`.

use thiserror::Error;

/// Errors produced by window sampling or Eco-Loop polling.
#[derive(Debug, Error)]
pub enum TrackerError {
    /// Failed to query the operating system for foreground window or idle state.
    #[error("system sampler error: {0}")]
    SystemSampler(String),

    /// Invalid configuration supplied to the Eco-Loop poller.
    #[error("invalid tracker configuration: {0}")]
    InvalidConfig(String),

    /// Failed to query local Git commit history.
    #[error("git correlator error: {0}")]
    Git(String),
}
