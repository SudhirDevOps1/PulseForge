use rusqlite::Connection;

use crate::error::DbResult;

/// Initial SQLite PRAGMAs enforcing WAL mode, normal sync, and foreign key integrity.
const INIT_PRAGMAS: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;
"#;

/// Migration v1: Unified FlowTrack Pro schema across all 12 core tables.
const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS kv_store (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_analytics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    app_name TEXT NOT NULL,
    process_name TEXT,
    session_start TEXT NOT NULL,
    session_end TEXT,
    duration_sec REAL NOT NULL DEFAULT 0,
    browser_url TEXT,
    category TEXT NOT NULL DEFAULT 'neutral',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_app_analytics_start ON app_analytics(session_start);
CREATE INDEX IF NOT EXISTS idx_app_analytics_app ON app_analytics(app_name);

CREATE TABLE IF NOT EXISTS subjects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    color TEXT NOT NULL,
    target_hours REAL,
    weekly_goal_minutes INTEGER,
    emoji TEXT,
    url TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    description TEXT,
    subject_id TEXT,
    estimated_minutes INTEGER,
    actual_minutes INTEGER,
    status TEXT NOT NULL,
    priority TEXT,
    due_date TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT,
    completed_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_tasks_subject ON tasks(subject_id);
CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);

CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    subject_id TEXT NOT NULL,
    start_time TEXT NOT NULL,
    end_time TEXT,
    planned_minutes INTEGER NOT NULL DEFAULT 0,
    actual_seconds INTEGER NOT NULL DEFAULT 0,
    notes TEXT,
    tags_json TEXT,
    status TEXT NOT NULL,
    recurrence_json TEXT,
    created_at TEXT,
    updated_at TEXT,
    FOREIGN KEY (subject_id) REFERENCES subjects(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_sessions_subject ON sessions(subject_id);
CREATE INDEX IF NOT EXISTS idx_sessions_start ON sessions(start_time);
CREATE INDEX IF NOT EXISTS idx_sessions_updated ON sessions(updated_at);

CREATE TABLE IF NOT EXISTS flashcards (
    id TEXT PRIMARY KEY,
    subject_id TEXT,
    front TEXT NOT NULL,
    back TEXT NOT NULL,
    ease_factor REAL NOT NULL DEFAULT 2.5,
    interval_days INTEGER NOT NULL DEFAULT 0,
    repetitions INTEGER NOT NULL DEFAULT 0,
    next_review TEXT NOT NULL,
    last_reviewed TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_flashcards_subject ON flashcards(subject_id);
CREATE INDEX IF NOT EXISTS idx_flashcards_next_review ON flashcards(next_review);

CREATE TABLE IF NOT EXISTS notes (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    category TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_notes_category ON notes(category);

CREATE TABLE IF NOT EXISTS whiteboards (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    notes_json TEXT NOT NULL,
    frames_json TEXT,
    connectors_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mindmaps (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    nodes_json TEXT NOT NULL,
    relationships_json TEXT,
    layout_mode TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS exams (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    subject_id TEXT,
    exam_date TEXT NOT NULL,
    target_score REAL,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_exams_date ON exams(exam_date);

CREATE TABLE IF NOT EXISTS activity_log (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    app_name TEXT NOT NULL,
    raw_process TEXT NOT NULL,
    title TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    active_seconds INTEGER NOT NULL DEFAULT 0,
    afk_seconds INTEGER NOT NULL DEFAULT 0,
    start_time TEXT NOT NULL,
    date TEXT NOT NULL,
    is_afk INTEGER NOT NULL DEFAULT 0,
    idle_seconds INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_activity_log_date ON activity_log(date);

CREATE TABLE IF NOT EXISTS tombstones (
    id TEXT NOT NULL,
    table_name TEXT NOT NULL,
    deleted_at TEXT NOT NULL,
    PRIMARY KEY (id, table_name)
);
CREATE INDEX IF NOT EXISTS idx_tombstones_table ON tombstones(table_name);
"#;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

/// Migration v2: FTS5 virtual table for unified full-text search.
const MIGRATION_V2: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS search_index USING fts5(
    id UNINDEXED,
    kind UNINDEXED,
    title,
    body
);
"#;

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_unified_schema",
        sql: MIGRATION_V1,
    },
    Migration {
        version: 2,
        name: "fts5_search_index",
        sql: MIGRATION_V2,
    },
];

/// Configures WAL/foreign-key PRAGMAs and runs all pending schema migrations idempotently.
pub fn configure_and_migrate(conn: &mut Connection) -> DbResult<()> {
    conn.execute_batch(INIT_PRAGMAS)?;

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL DEFAULT (datetime('now'))
        );",
    )?;

    let current_version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    for migration in MIGRATIONS {
        if migration.version > current_version {
            let tx = conn.transaction()?;
            tx.execute_batch(migration.sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)",
                rusqlite::params![migration.version, migration.name],
            )?;
            tx.commit()?;
        }
    }

    Ok(())
}
