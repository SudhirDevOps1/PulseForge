//! SQLite WAL persistence, atomic KV state, activity log capping, and sync tombstones.

pub mod db;
pub mod error;
pub mod migrations;
pub mod models;

pub use db::{AppDatabase, ACTIVITY_LOG_CAP};
pub use error::{DbError, DbResult};
pub use models::{
    ActivityLogRecord, AppAnalyticsRecord, ExamRecord, FlashcardRecord, MindMapRecord, NoteRecord,
    SearchHit, SessionRecord, SubjectRecord, TaskRecord, TombstoneRecord, WhiteboardRecord,
};

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
