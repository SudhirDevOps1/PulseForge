use thiserror::Error;

/// Errors returned by [`crate::AppDatabase`] operations.
#[derive(Debug, Error)]
pub enum DbError {
    /// Underlying SQLite error.
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// JSON serialization/deserialization error.
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    /// Requested record was not found.
    #[error("Record not found in {table}: {id}")]
    NotFound { table: &'static str, id: String },

    /// Invalid migration or schema state.
    #[error("Migration error: {0}")]
    Migration(String),
}

/// Convenience result alias for `pulseforge-db`.
pub type DbResult<T> = Result<T, DbError>;
