use thiserror::Error;

/// Errors returned by [`crate::SupabaseClient`] and sync operations.
#[derive(Debug, Error)]
pub enum SyncError {
    /// Underlying HTTP transport error.
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    /// Non-success HTTP status returned by Supabase PostgREST.
    #[error("Supabase API error (HTTP {status}): {body}")]
    ApiStatus { status: u16, body: String },

    /// Invalid Supabase configuration or header value.
    #[error("Invalid sync configuration: {0}")]
    Config(String),

    /// JSON serialization or deserialization error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience result alias for `pulseforge-sync`.
pub type SyncResult<T> = Result<T, SyncError>;
