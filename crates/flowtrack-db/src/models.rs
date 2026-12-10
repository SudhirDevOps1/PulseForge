use serde::{Deserialize, Serialize};

/// Subject / course record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubjectRecord {
    pub id: String,
    pub name: String,
    pub color: String,
    pub target_hours: Option<f64>,
    pub weekly_goal_minutes: Option<u32>,
    pub emoji: Option<String>,
    pub url: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Study session record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub id: String,
    pub subject_id: String,
    pub start_time: String,
    pub end_time: Option<String>,
    pub planned_minutes: u32,
    pub actual_seconds: u64,
    pub notes: Option<String>,
    pub tags_json: Option<String>,
    pub status: String,
    pub recurrence_json: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Task record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecord {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub subject_id: Option<String>,
    pub estimated_minutes: Option<u32>,
    pub actual_minutes: Option<u32>,
    pub status: String,
    pub priority: Option<String>,
    pub due_date: Option<String>,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub completed_at: Option<String>,
}

/// Spaced-repetition flashcard record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlashcardRecord {
    pub id: String,
    pub subject_id: Option<String>,
    pub front: String,
    pub back: String,
    pub ease_factor: f64,
    pub interval_days: u32,
    pub repetitions: u32,
    pub next_review: String,
    pub last_reviewed: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Study note record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteRecord {
    pub id: String,
    pub title: String,
    pub content: String,
    pub category: String,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Whiteboard deck record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteboardRecord {
    pub id: String,
    pub title: String,
    pub notes_json: String,
    pub frames_json: Option<String>,
    pub connectors_json: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Mind map document record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindMapRecord {
    pub id: String,
    pub title: String,
    pub nodes_json: String,
    pub relationships_json: Option<String>,
    pub layout_mode: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Exam countdown record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamRecord {
    pub id: String,
    pub title: String,
    pub subject_id: Option<String>,
    pub exam_date: String,
    pub target_score: Option<f64>,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Window activity log entry (capped at [`crate::ACTIVITY_LOG_CAP`] = 2000 entries).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityLogRecord {
    pub id: String,
    pub app_name: String,
    pub raw_process: String,
    pub title: String,
    pub duration_seconds: u64,
    pub active_seconds: u64,
    pub afk_seconds: u64,
    pub start_time: String,
    pub date: String,
    pub is_afk: bool,
    pub idle_seconds: u64,
}

/// App analytics usage record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAnalyticsRecord {
    pub id: Option<i64>,
    pub app_name: String,
    pub process_name: Option<String>,
    pub session_start: String,
    pub session_end: Option<String>,
    pub duration_sec: f64,
    pub browser_url: Option<String>,
    pub category: String,
    pub created_at: String,
}

/// Deletion tombstone for offline-first cloud sync replication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TombstoneRecord {
    pub id: String,
    pub table_name: String,
    pub deleted_at: String,
}

/// Full-text search hit returned by [`crate::AppDatabase::search_fts5`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub snippet: String,
    pub rank: f64,
}
