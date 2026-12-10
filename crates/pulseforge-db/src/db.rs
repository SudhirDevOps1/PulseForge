use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};

use crate::error::DbResult;
use crate::migrations::configure_and_migrate;
use crate::models::{
    ActivityLogRecord, AppAnalyticsRecord, ExamRecord, FlashcardRecord, MindMapRecord, NoteRecord,
    SearchHit, SessionRecord, SubjectRecord, TaskRecord, TombstoneRecord, WhiteboardRecord,
};

/// Maximum number of `activity_log` entries retained in SQLite (mirrors Electron's 2,000-entry cap).
pub const ACTIVITY_LOG_CAP: usize = 2000;

/// Thread-confined SQLite WAL persistence handle for PulseForge.
pub struct AppDatabase {
    conn: Connection,
}

impl AppDatabase {
    /// Opens (or creates) a file-backed SQLite WAL database and runs pending migrations.
    pub fn open<P: AsRef<Path>>(path: P) -> DbResult<Self> {
        let mut conn = Connection::open(path)?;
        configure_and_migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Opens an in-memory SQLite database with all migrations applied (for unit tests).
    pub fn open_in_memory() -> DbResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        configure_and_migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Returns a reference to the underlying `rusqlite::Connection`.
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Queries the active SQLite `journal_mode` pragma (e.g. `"wal"` for file-backed DBs).
    pub fn journal_mode(&self) -> DbResult<String> {
        let mode: String = self
            .conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        Ok(mode)
    }

    /// Queries whether `foreign_keys` pragma is enabled.
    pub fn foreign_keys_enabled(&self) -> DbResult<bool> {
        let enabled: i64 = self
            .conn
            .query_row("PRAGMA foreign_keys;", [], |row| row.get(0))?;
        Ok(enabled == 1)
    }

    // -------------------------------------------------------------------------
    // Atomic KV Store
    // -------------------------------------------------------------------------

    /// Atomically saves a serializable value under `key` in `kv_store`.
    pub fn set_kv<T: Serialize>(&mut self, key: &str, value: &T) -> DbResult<()> {
        let json = serde_json::to_string(value)?;
        let now = Utc::now().to_rfc3339();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO kv_store (key, value_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                 value_json = excluded.value_json,
                 updated_at = excluded.updated_at",
            params![key, json, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Retrieves and deserializes a value from `kv_store`, returning `None` if absent.
    pub fn get_kv<T: DeserializeOwned>(&self, key: &str) -> DbResult<Option<T>> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value_json FROM kv_store WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Deletes a key from `kv_store`, returning `true` if a row was removed.
    pub fn delete_kv(&self, key: &str) -> DbResult<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM kv_store WHERE key = ?1", params![key])?;
        Ok(changed > 0)
    }

    // -------------------------------------------------------------------------
    // Activity Log (2000-entry cap)
    // -------------------------------------------------------------------------

    /// Inserts an activity log entry and atomically prunes oldest rows to stay <= [`ACTIVITY_LOG_CAP`].
    pub fn insert_activity(&mut self, entry: &ActivityLogRecord) -> DbResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO activity_log (
                id, app_name, raw_process, title, duration_seconds,
                active_seconds, afk_seconds, start_time, date, is_afk, idle_seconds
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                app_name = excluded.app_name,
                raw_process = excluded.raw_process,
                title = excluded.title,
                duration_seconds = excluded.duration_seconds,
                active_seconds = excluded.active_seconds,
                afk_seconds = excluded.afk_seconds,
                start_time = excluded.start_time,
                date = excluded.date,
                is_afk = excluded.is_afk,
                idle_seconds = excluded.idle_seconds",
            params![
                entry.id,
                entry.app_name,
                entry.raw_process,
                entry.title,
                entry.duration_seconds as i64,
                entry.active_seconds as i64,
                entry.afk_seconds as i64,
                entry.start_time,
                entry.date,
                i32::from(entry.is_afk),
                entry.idle_seconds as i64,
            ],
        )?;

        tx.execute(
            "DELETE FROM activity_log
             WHERE seq NOT IN (
                 SELECT seq FROM activity_log ORDER BY seq DESC LIMIT ?1
             )",
            params![ACTIVITY_LOG_CAP as i64],
        )?;

        tx.commit()?;
        Ok(())
    }

    /// Lists activity log entries ordered from newest to oldest.
    pub fn list_activity_log(&self, limit: usize) -> DbResult<Vec<ActivityLogRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, raw_process, title, duration_seconds,
                    active_seconds, afk_seconds, start_time, date, is_afk, idle_seconds
             FROM activity_log
             ORDER BY seq DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(ActivityLogRecord {
                id: row.get(0)?,
                app_name: row.get(1)?,
                raw_process: row.get(2)?,
                title: row.get(3)?,
                duration_seconds: row.get::<_, i64>(4)? as u64,
                active_seconds: row.get::<_, i64>(5)? as u64,
                afk_seconds: row.get::<_, i64>(6)? as u64,
                start_time: row.get(7)?,
                date: row.get(8)?,
                is_afk: row.get::<_, i32>(9)? != 0,
                idle_seconds: row.get::<_, i64>(10)? as u64,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Returns the total number of rows currently in `activity_log`.
    pub fn count_activity_log(&self) -> DbResult<usize> {
        let count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM activity_log", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    // -------------------------------------------------------------------------
    // Tombstones
    // -------------------------------------------------------------------------

    /// Records a deletion tombstone for offline-first sync replication.
    pub fn record_tombstone(&self, id: &str, table_name: &str, deleted_at: &str) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO tombstones (id, table_name, deleted_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(id, table_name) DO UPDATE SET
                 deleted_at = excluded.deleted_at",
            params![id, table_name, deleted_at],
        )?;
        Ok(())
    }

    /// Lists all tombstones, optionally filtered by `table_name`.
    pub fn list_tombstones(&self, table_name: Option<&str>) -> DbResult<Vec<TombstoneRecord>> {
        if let Some(tbl) = table_name {
            let mut stmt = self.conn.prepare(
                "SELECT id, table_name, deleted_at
                 FROM tombstones
                 WHERE table_name = ?1
                 ORDER BY deleted_at ASC",
            )?;
            let rows = stmt.query_map(params![tbl], |row| {
                Ok(TombstoneRecord {
                    id: row.get(0)?,
                    table_name: row.get(1)?,
                    deleted_at: row.get(2)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, table_name, deleted_at
                 FROM tombstones
                 ORDER BY deleted_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(TombstoneRecord {
                    id: row.get(0)?,
                    table_name: row.get(1)?,
                    deleted_at: row.get(2)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        }
    }

    /// Removes a tombstone after it has been replicated to the remote server.
    pub fn remove_tombstone(&self, id: &str, table_name: &str) -> DbResult<bool> {
        let changed = self.conn.execute(
            "DELETE FROM tombstones WHERE id = ?1 AND table_name = ?2",
            params![id, table_name],
        )?;
        Ok(changed > 0)
    }

    // -------------------------------------------------------------------------
    // Subjects CRUD
    // -------------------------------------------------------------------------

    /// Inserts or updates a subject.
    pub fn upsert_subject(&self, subject: &SubjectRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO subjects (
                id, name, color, target_hours, weekly_goal_minutes, emoji, url, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                color = excluded.color,
                target_hours = excluded.target_hours,
                weekly_goal_minutes = excluded.weekly_goal_minutes,
                emoji = excluded.emoji,
                url = excluded.url,
                created_at = COALESCE(excluded.created_at, subjects.created_at),
                updated_at = excluded.updated_at",
            params![
                subject.id,
                subject.name,
                subject.color,
                subject.target_hours,
                subject.weekly_goal_minutes.map(i64::from),
                subject.emoji,
                subject.url,
                subject.created_at,
                subject.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieves a subject by ID.
    pub fn get_subject(&self, id: &str) -> DbResult<Option<SubjectRecord>> {
        self.conn
            .query_row(
                "SELECT id, name, color, target_hours, weekly_goal_minutes, emoji, url, created_at, updated_at
                 FROM subjects WHERE id = ?1",
                params![id],
                |row| {
                    Ok(SubjectRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        color: row.get(2)?,
                        target_hours: row.get(3)?,
                        weekly_goal_minutes: row.get::<_, Option<i64>>(4)?.map(|v| v as u32),
                        emoji: row.get(5)?,
                        url: row.get(6)?,
                        created_at: row.get(7)?,
                        updated_at: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    /// Lists all subjects ordered by name.
    pub fn list_subjects(&self) -> DbResult<Vec<SubjectRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, color, target_hours, weekly_goal_minutes, emoji, url, created_at, updated_at
             FROM subjects ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SubjectRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                target_hours: row.get(3)?,
                weekly_goal_minutes: row.get::<_, Option<i64>>(4)?.map(|v| v as u32),
                emoji: row.get(5)?,
                url: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Deletes a subject and records a tombstone if deleted.
    pub fn delete_subject(&mut self, id: &str, deleted_at: &str) -> DbResult<bool> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute("DELETE FROM subjects WHERE id = ?1", params![id])?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO tombstones (id, table_name, deleted_at)
                 VALUES (?1, 'subjects', ?2)
                 ON CONFLICT(id, table_name) DO UPDATE SET deleted_at = excluded.deleted_at",
                params![id, deleted_at],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    // -------------------------------------------------------------------------
    // Sessions CRUD
    // -------------------------------------------------------------------------

    /// Inserts or updates a study session.
    pub fn upsert_session(&self, session: &SessionRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO sessions (
                id, subject_id, start_time, end_time, planned_minutes,
                actual_seconds, notes, tags_json, status, recurrence_json, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                subject_id = excluded.subject_id,
                start_time = excluded.start_time,
                end_time = excluded.end_time,
                planned_minutes = excluded.planned_minutes,
                actual_seconds = excluded.actual_seconds,
                notes = excluded.notes,
                tags_json = excluded.tags_json,
                status = excluded.status,
                recurrence_json = excluded.recurrence_json,
                created_at = COALESCE(excluded.created_at, sessions.created_at),
                updated_at = excluded.updated_at",
            params![
                session.id,
                session.subject_id,
                session.start_time,
                session.end_time,
                i64::from(session.planned_minutes),
                session.actual_seconds as i64,
                session.notes,
                session.tags_json,
                session.status,
                session.recurrence_json,
                session.created_at,
                session.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all study sessions ordered by `start_time` descending.
    pub fn list_sessions(&self) -> DbResult<Vec<SessionRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, subject_id, start_time, end_time, planned_minutes,
                    actual_seconds, notes, tags_json, status, recurrence_json, created_at, updated_at
             FROM sessions ORDER BY start_time DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                subject_id: row.get(1)?,
                start_time: row.get(2)?,
                end_time: row.get(3)?,
                planned_minutes: row.get::<_, i64>(4)? as u32,
                actual_seconds: row.get::<_, i64>(5)? as u64,
                notes: row.get(6)?,
                tags_json: row.get(7)?,
                status: row.get(8)?,
                recurrence_json: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Deletes a study session and records a tombstone if deleted.
    pub fn delete_session(&mut self, id: &str, deleted_at: &str) -> DbResult<bool> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        if changed > 0 {
            tx.execute(
                "INSERT INTO tombstones (id, table_name, deleted_at)
                 VALUES (?1, 'sessions', ?2)
                 ON CONFLICT(id, table_name) DO UPDATE SET deleted_at = excluded.deleted_at",
                params![id, deleted_at],
            )?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    // -------------------------------------------------------------------------
    // Tasks CRUD
    // -------------------------------------------------------------------------

    /// Inserts or updates a task.
    pub fn upsert_task(&self, task: &TaskRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO tasks (
                id, title, description, subject_id, estimated_minutes, actual_minutes,
                status, priority, due_date, created_at, updated_at, completed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                description = excluded.description,
                subject_id = excluded.subject_id,
                estimated_minutes = excluded.estimated_minutes,
                actual_minutes = excluded.actual_minutes,
                status = excluded.status,
                priority = excluded.priority,
                due_date = excluded.due_date,
                updated_at = excluded.updated_at,
                completed_at = excluded.completed_at",
            params![
                task.id,
                task.title,
                task.description,
                task.subject_id,
                task.estimated_minutes.map(i64::from),
                task.actual_minutes.map(i64::from),
                task.status,
                task.priority,
                task.due_date,
                task.created_at,
                task.updated_at,
                task.completed_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all tasks ordered by `created_at` descending.
    pub fn list_tasks(&self) -> DbResult<Vec<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, description, subject_id, estimated_minutes, actual_minutes,
                    status, priority, due_date, created_at, updated_at, completed_at
             FROM tasks ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TaskRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                subject_id: row.get(3)?,
                estimated_minutes: row.get::<_, Option<i64>>(4)?.map(|v| v as u32),
                actual_minutes: row.get::<_, Option<i64>>(5)?.map(|v| v as u32),
                status: row.get(6)?,
                priority: row.get(7)?,
                due_date: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
                completed_at: row.get(11)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Deletes a task by ID.
    pub fn delete_task(&self, id: &str) -> DbResult<bool> {
        let changed = self
            .conn
            .execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    // -------------------------------------------------------------------------
    // Flashcards, Notes, Whiteboards, MindMaps, Exams, AppAnalytics
    // -------------------------------------------------------------------------

    /// Inserts or updates a flashcard.
    pub fn upsert_flashcard(&self, card: &FlashcardRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO flashcards (
                id, subject_id, front, back, ease_factor, interval_days,
                repetitions, next_review, last_reviewed, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                subject_id = excluded.subject_id,
                front = excluded.front,
                back = excluded.back,
                ease_factor = excluded.ease_factor,
                interval_days = excluded.interval_days,
                repetitions = excluded.repetitions,
                next_review = excluded.next_review,
                last_reviewed = excluded.last_reviewed,
                updated_at = excluded.updated_at",
            params![
                card.id,
                card.subject_id,
                card.front,
                card.back,
                card.ease_factor,
                i64::from(card.interval_days),
                i64::from(card.repetitions),
                card.next_review,
                card.last_reviewed,
                card.created_at,
                card.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all flashcards.
    pub fn list_flashcards(&self) -> DbResult<Vec<FlashcardRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, subject_id, front, back, ease_factor, interval_days,
                    repetitions, next_review, last_reviewed, created_at, updated_at
             FROM flashcards ORDER BY next_review ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(FlashcardRecord {
                id: row.get(0)?,
                subject_id: row.get(1)?,
                front: row.get(2)?,
                back: row.get(3)?,
                ease_factor: row.get(4)?,
                interval_days: row.get::<_, i64>(5)? as u32,
                repetitions: row.get::<_, i64>(6)? as u32,
                next_review: row.get(7)?,
                last_reviewed: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts or updates a study note.
    pub fn upsert_note(&self, note: &NoteRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO notes (id, title, content, category, pinned, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                content = excluded.content,
                category = excluded.category,
                pinned = excluded.pinned,
                updated_at = excluded.updated_at",
            params![
                note.id,
                note.title,
                note.content,
                note.category,
                i32::from(note.pinned),
                note.created_at,
                note.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all study notes.
    pub fn list_notes(&self) -> DbResult<Vec<NoteRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, content, category, pinned, created_at, updated_at
             FROM notes ORDER BY pinned DESC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(NoteRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                content: row.get(2)?,
                category: row.get(3)?,
                pinned: row.get::<_, i32>(4)? != 0,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts or updates a whiteboard deck.
    pub fn upsert_whiteboard(&self, board: &WhiteboardRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO whiteboards (
                id, title, notes_json, frames_json, connectors_json, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                notes_json = excluded.notes_json,
                frames_json = excluded.frames_json,
                connectors_json = excluded.connectors_json,
                updated_at = excluded.updated_at",
            params![
                board.id,
                board.title,
                board.notes_json,
                board.frames_json,
                board.connectors_json,
                board.created_at,
                board.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all whiteboards.
    pub fn list_whiteboards(&self) -> DbResult<Vec<WhiteboardRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, notes_json, frames_json, connectors_json, created_at, updated_at
             FROM whiteboards ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(WhiteboardRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                notes_json: row.get(2)?,
                frames_json: row.get(3)?,
                connectors_json: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts or updates a mind map document.
    pub fn upsert_mindmap(&self, map: &MindMapRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO mindmaps (
                id, title, nodes_json, relationships_json, layout_mode, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                nodes_json = excluded.nodes_json,
                relationships_json = excluded.relationships_json,
                layout_mode = excluded.layout_mode,
                updated_at = excluded.updated_at",
            params![
                map.id,
                map.title,
                map.nodes_json,
                map.relationships_json,
                map.layout_mode,
                map.created_at,
                map.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all mind map documents.
    pub fn list_mindmaps(&self) -> DbResult<Vec<MindMapRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, nodes_json, relationships_json, layout_mode, created_at, updated_at
             FROM mindmaps ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(MindMapRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                nodes_json: row.get(2)?,
                relationships_json: row.get(3)?,
                layout_mode: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts or updates an exam countdown.
    pub fn upsert_exam(&self, exam: &ExamRecord) -> DbResult<()> {
        self.conn.execute(
            "INSERT INTO exams (
                id, title, subject_id, exam_date, target_score, notes, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                subject_id = excluded.subject_id,
                exam_date = excluded.exam_date,
                target_score = excluded.target_score,
                notes = excluded.notes,
                updated_at = excluded.updated_at",
            params![
                exam.id,
                exam.title,
                exam.subject_id,
                exam.exam_date,
                exam.target_score,
                exam.notes,
                exam.created_at,
                exam.updated_at,
            ],
        )?;
        Ok(())
    }

    /// Lists all exam countdowns.
    pub fn list_exams(&self) -> DbResult<Vec<ExamRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, subject_id, exam_date, target_score, notes, created_at, updated_at
             FROM exams ORDER BY exam_date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ExamRecord {
                id: row.get(0)?,
                title: row.get(1)?,
                subject_id: row.get(2)?,
                exam_date: row.get(3)?,
                target_score: row.get(4)?,
                notes: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts an app analytics record and returns its assigned row ID.
    pub fn insert_app_analytics(&self, record: &AppAnalyticsRecord) -> DbResult<i64> {
        self.conn.execute(
            "INSERT INTO app_analytics (
                app_name, process_name, session_start, session_end,
                duration_sec, browser_url, category, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                record.app_name,
                record.process_name,
                record.session_start,
                record.session_end,
                record.duration_sec,
                record.browser_url,
                record.category,
                record.created_at,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Lists app analytics records ordered by `session_start` descending.
    pub fn list_app_analytics(&self, limit: usize) -> DbResult<Vec<AppAnalyticsRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, process_name, session_start, session_end,
                    duration_sec, browser_url, category, created_at
             FROM app_analytics ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(AppAnalyticsRecord {
                id: Some(row.get(0)?),
                app_name: row.get(1)?,
                process_name: row.get(2)?,
                session_start: row.get(3)?,
                session_end: row.get(4)?,
                duration_sec: row.get(5)?,
                browser_url: row.get(6)?,
                category: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    // -------------------------------------------------------------------------
    // FTS5 Unified Search
    // -------------------------------------------------------------------------

    /// Inserts or replaces a document in the FTS5 `search_index` virtual table.
    pub fn upsert_search_doc(
        &mut self,
        id: &str,
        kind: &str,
        title: &str,
        body: &str,
    ) -> DbResult<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM search_index WHERE id = ?1 AND kind = ?2",
            params![id, kind],
        )?;
        tx.execute(
            "INSERT INTO search_index (id, kind, title, body) VALUES (?1, ?2, ?3, ?4)",
            params![id, kind, title, body],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Searches `search_index` using SQLite FTS5 `MATCH` ordered by BM25 relevance.
    pub fn search_fts5(&self, query: &str, limit: usize) -> DbResult<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }

        let mut stmt = self.conn.prepare(
            "SELECT id, kind, title,
                    snippet(search_index, 3, '[', ']', '...', 16),
                    bm25(search_index)
             FROM search_index
             WHERE search_index MATCH ?1
             ORDER BY bm25(search_index)
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![trimmed, limit as i64], |row| {
            Ok(SearchHit {
                id: row.get(0)?,
                kind: row.get(1)?,
                title: row.get(2)?,
                snippet: row.get(3)?,
                rank: row.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    // -------------------------------------------------------------------------
    // Export (CSV & Full JSON)
    // -------------------------------------------------------------------------

    /// Exports all `activity_log` rows as RFC 4180 CSV ordered chronologically.
    pub fn export_activity_csv(&self) -> DbResult<String> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, raw_process, title, duration_seconds,
                    active_seconds, afk_seconds, start_time, date, is_afk, idle_seconds
             FROM activity_log
             ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ActivityLogRecord {
                id: row.get(0)?,
                app_name: row.get(1)?,
                raw_process: row.get(2)?,
                title: row.get(3)?,
                duration_seconds: row.get::<_, i64>(4)? as u64,
                active_seconds: row.get::<_, i64>(5)? as u64,
                afk_seconds: row.get::<_, i64>(6)? as u64,
                start_time: row.get(7)?,
                date: row.get(8)?,
                is_afk: row.get::<_, i32>(9)? != 0,
                idle_seconds: row.get::<_, i64>(10)? as u64,
            })
        })?;

        let mut out = String::from(
            "id,app_name,raw_process,title,duration_seconds,active_seconds,afk_seconds,start_time,date,is_afk,idle_seconds\n",
        );
        for row_res in rows {
            let r = row_res?;
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{},{},{}\n",
                csv_escape(&r.id),
                csv_escape(&r.app_name),
                csv_escape(&r.raw_process),
                csv_escape(&r.title),
                r.duration_seconds,
                r.active_seconds,
                r.afk_seconds,
                csv_escape(&r.start_time),
                csv_escape(&r.date),
                r.is_afk,
                r.idle_seconds,
            ));
        }
        Ok(out)
    }

    /// Exports all core user tables as a pretty-printed JSON backup payload.
    pub fn export_full_json(&self) -> DbResult<String> {
        let payload = serde_json::json!({
            "exportedAt": Utc::now().to_rfc3339(),
            "subjects": self.list_subjects()?,
            "sessions": self.list_sessions()?,
            "tasks": self.list_tasks()?,
            "flashcards": self.list_flashcards()?,
            "notes": self.list_notes()?,
            "whiteboards": self.list_whiteboards()?,
            "mindmaps": self.list_mindmaps()?,
            "exams": self.list_exams()?,
            "activityLog": self.list_activity_log(ACTIVITY_LOG_CAP)?,
            "appAnalytics": self.list_app_analytics(ACTIVITY_LOG_CAP)?,
            "tombstones": self.list_tombstones(None)?,
        });
        Ok(serde_json::to_string_pretty(&payload)?)
    }
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::collections::HashSet;

    #[test]
    fn migrations_create_all_required_tables_and_enable_fk() {
        let db = AppDatabase::open_in_memory().expect("open_in_memory failed");
        assert!(db.foreign_keys_enabled().expect("pragma fk failed"));

        let mut stmt = db
            .connection()
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
            .expect("prepare failed");
        let tables: HashSet<String> = stmt
            .query_map([], |row| row.get(0))
            .expect("query_map failed")
            .collect::<Result<_, _>>()
            .expect("collect failed");

        for expected in [
            "kv_store",
            "app_analytics",
            "subjects",
            "tasks",
            "sessions",
            "flashcards",
            "notes",
            "whiteboards",
            "mindmaps",
            "exams",
            "activity_log",
            "tombstones",
            "search_index",
            "schema_migrations",
        ] {
            assert!(
                tables.contains(expected),
                "missing expected table: {expected}"
            );
        }
    }

    #[test]
    fn file_backed_database_uses_wal_mode() {
        let dir = std::env::temp_dir().join(format!("pulseforge-db-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let db_path = dir.join("pulseforge.sqlite");

        {
            let db = AppDatabase::open(&db_path).expect("open file db");
            let mode = db.journal_mode().expect("journal_mode");
            assert_eq!(mode.to_lowercase(), "wal");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kv_store_roundtrip_update_and_delete() {
        let mut db = AppDatabase::open_in_memory().expect("open_in_memory");

        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Settings {
            theme: String,
            daily_goal_hours: u32,
        }

        let initial = Settings {
            theme: "ocean".to_string(),
            daily_goal_hours: 4,
        };
        db.set_kv("app_settings", &initial).expect("set_kv");
        let loaded: Option<Settings> = db.get_kv("app_settings").expect("get_kv");
        assert_eq!(loaded, Some(initial));

        let updated = Settings {
            theme: "midnight".to_string(),
            daily_goal_hours: 6,
        };
        db.set_kv("app_settings", &updated).expect("set_kv update");
        let loaded_updated: Option<Settings> = db.get_kv("app_settings").expect("get_kv");
        assert_eq!(loaded_updated, Some(updated));

        assert!(db.delete_kv("app_settings").expect("delete_kv"));
        assert_eq!(
            db.get_kv::<Settings>("app_settings")
                .expect("get_kv after delete"),
            None
        );
    }

    #[test]
    fn activity_log_enforces_2000_entry_cap() {
        let mut db = AppDatabase::open_in_memory().expect("open_in_memory");

        for i in 0..2050 {
            let entry = ActivityLogRecord {
                id: format!("act-{i:04}"),
                app_name: "VS Code".to_string(),
                raw_process: "Code.exe".to_string(),
                title: format!("Window {i}"),
                duration_seconds: 3,
                active_seconds: 3,
                afk_seconds: 0,
                start_time: format!("2026-12-10T10:00:{:02}Z", i % 60),
                date: "2026-12-10".to_string(),
                is_afk: false,
                idle_seconds: 0,
            };
            db.insert_activity(&entry).expect("insert_activity");
        }

        assert_eq!(db.count_activity_log().expect("count"), ACTIVITY_LOG_CAP);
        let newest = db.list_activity_log(5).expect("list_activity_log");
        assert_eq!(newest[0].id, "act-2049");

        let all = db.list_activity_log(2500).expect("list all");
        assert_eq!(all.len(), ACTIVITY_LOG_CAP);
        assert_eq!(all.last().expect("last").id, "act-0050");
    }

    #[test]
    fn tombstones_record_list_filter_and_remove() {
        let db = AppDatabase::open_in_memory().expect("open_in_memory");

        db.record_tombstone("sub-1", "subjects", "2026-12-10T10:00:00Z")
            .expect("record 1");
        db.record_tombstone("ses-1", "sessions", "2026-12-10T10:01:00Z")
            .expect("record 2");
        db.record_tombstone("sub-1", "subjects", "2026-12-10T10:02:00Z")
            .expect("upsert tombstone");

        let all = db.list_tombstones(None).expect("list all");
        assert_eq!(all.len(), 2);

        let subjects = db.list_tombstones(Some("subjects")).expect("list subjects");
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].deleted_at, "2026-12-10T10:02:00Z");

        assert!(db.remove_tombstone("sub-1", "subjects").expect("remove"));
        assert_eq!(db.list_tombstones(Some("subjects")).expect("list").len(), 0);
    }

    #[test]
    fn subjects_sessions_cascade_and_tombstone_creation() {
        let mut db = AppDatabase::open_in_memory().expect("open_in_memory");

        let subject = SubjectRecord {
            id: "sub-math".to_string(),
            name: "Linear Algebra".to_string(),
            color: "#6366f1".to_string(),
            target_hours: Some(20.0),
            weekly_goal_minutes: Some(300),
            emoji: Some("📐".to_string()),
            url: None,
            created_at: Some("2026-12-10T09:00:00Z".to_string()),
            updated_at: Some("2026-12-10T09:00:00Z".to_string()),
        };
        db.upsert_subject(&subject).expect("upsert_subject");
        assert_eq!(db.get_subject("sub-math").expect("get"), Some(subject));

        let session = SessionRecord {
            id: "ses-1".to_string(),
            subject_id: "sub-math".to_string(),
            start_time: "2026-12-10T09:10:00Z".to_string(),
            end_time: Some("2026-12-10T10:00:00Z".to_string()),
            planned_minutes: 50,
            actual_seconds: 3000,
            notes: Some("Eigenvalues".to_string()),
            tags_json: Some("[\"math\"]".to_string()),
            status: "completed".to_string(),
            recurrence_json: None,
            created_at: Some("2026-12-10T09:10:00Z".to_string()),
            updated_at: Some("2026-12-10T10:00:00Z".to_string()),
        };
        db.upsert_session(&session).expect("upsert_session");
        assert_eq!(db.list_sessions().expect("list_sessions").len(), 1);

        assert!(db
            .delete_subject("sub-math", "2026-12-10T10:05:00Z")
            .expect("delete_subject"));
        // Foreign key ON DELETE CASCADE removes child sessions
        assert_eq!(db.list_sessions().expect("list_sessions").len(), 0);
        // Tombstone recorded automatically
        let tombstones = db.list_tombstones(Some("subjects")).expect("tombstones");
        assert_eq!(tombstones.len(), 1);
        assert_eq!(tombstones[0].id, "sub-math");
    }

    #[test]
    fn tasks_flashcards_notes_whiteboards_mindmaps_exams_analytics_crud() {
        let db = AppDatabase::open_in_memory().expect("open_in_memory");

        db.upsert_task(&TaskRecord {
            id: "task-1".to_string(),
            title: "Solve problem set".to_string(),
            description: Some("Chapter 3".to_string()),
            subject_id: None,
            estimated_minutes: Some(45),
            actual_minutes: None,
            status: "todo".to_string(),
            priority: Some("high".to_string()),
            due_date: None,
            created_at: "2026-12-10T08:00:00Z".to_string(),
            updated_at: Some("2026-12-10T08:00:00Z".to_string()),
            completed_at: None,
        })
        .expect("upsert_task");
        assert_eq!(db.list_tasks().expect("list_tasks").len(), 1);
        assert!(db.delete_task("task-1").expect("delete_task"));

        db.upsert_flashcard(&FlashcardRecord {
            id: "fc-1".to_string(),
            subject_id: None,
            front: "What is WAL?".to_string(),
            back: "Write-Ahead Logging".to_string(),
            ease_factor: 2.5,
            interval_days: 1,
            repetitions: 1,
            next_review: "2026-12-11T00:00:00Z".to_string(),
            last_reviewed: Some("2026-12-10T09:00:00Z".to_string()),
            created_at: "2026-12-10T09:00:00Z".to_string(),
            updated_at: "2026-12-10T09:00:00Z".to_string(),
        })
        .expect("upsert_flashcard");
        assert_eq!(db.list_flashcards().expect("list_flashcards").len(), 1);

        db.upsert_note(&NoteRecord {
            id: "note-1".to_string(),
            title: "Rust Notes".to_string(),
            content: "Ownership & borrowing".to_string(),
            category: "cs".to_string(),
            pinned: true,
            created_at: "2026-12-10T09:00:00Z".to_string(),
            updated_at: "2026-12-10T09:00:00Z".to_string(),
        })
        .expect("upsert_note");
        assert_eq!(db.list_notes().expect("list_notes").len(), 1);

        db.upsert_whiteboard(&WhiteboardRecord {
            id: "wb-1".to_string(),
            title: "Architecture".to_string(),
            notes_json: "[]".to_string(),
            frames_json: None,
            connectors_json: None,
            created_at: "2026-12-10T09:00:00Z".to_string(),
            updated_at: "2026-12-10T09:00:00Z".to_string(),
        })
        .expect("upsert_whiteboard");
        assert_eq!(db.list_whiteboards().expect("list_whiteboards").len(), 1);

        db.upsert_mindmap(&MindMapRecord {
            id: "mm-1".to_string(),
            title: "Graph".to_string(),
            nodes_json: "[]".to_string(),
            relationships_json: None,
            layout_mode: Some("radial".to_string()),
            created_at: "2026-12-10T09:00:00Z".to_string(),
            updated_at: "2026-12-10T09:00:00Z".to_string(),
        })
        .expect("upsert_mindmap");
        assert_eq!(db.list_mindmaps().expect("list_mindmaps").len(), 1);

        db.upsert_exam(&ExamRecord {
            id: "exam-1".to_string(),
            title: "Finals".to_string(),
            subject_id: None,
            exam_date: "2026-12-20T09:00:00Z".to_string(),
            target_score: Some(95.0),
            notes: None,
            created_at: "2026-12-10T09:00:00Z".to_string(),
            updated_at: "2026-12-10T09:00:00Z".to_string(),
        })
        .expect("upsert_exam");
        assert_eq!(db.list_exams().expect("list_exams").len(), 1);

        let row_id = db
            .insert_app_analytics(&AppAnalyticsRecord {
                id: None,
                app_name: "VS Code".to_string(),
                process_name: Some("Code.exe".to_string()),
                session_start: "2026-12-10T09:00:00Z".to_string(),
                session_end: Some("2026-12-10T09:30:00Z".to_string()),
                duration_sec: 1800.0,
                browser_url: None,
                category: "productive".to_string(),
                created_at: "2026-12-10T09:30:00Z".to_string(),
            })
            .expect("insert_app_analytics");
        assert!(row_id > 0);
        assert_eq!(db.list_app_analytics(10).expect("list_app_analytics").len(), 1);
    }

    #[test]
    fn fts5_upsert_and_search_returns_ranked_hits() {
        let mut db = AppDatabase::open_in_memory().expect("open_in_memory");

        db.upsert_search_doc(
            "note-1",
            "note",
            "Rust Ownership",
            "Borrow checker ensures memory safety without garbage collection.",
        )
        .expect("upsert 1");
        db.upsert_search_doc(
            "task-1",
            "task",
            "Database Migration",
            "Add SQLite FTS5 virtual table for search.",
        )
        .expect("upsert 2");

        // Update existing doc and verify no duplicate rows
        db.upsert_search_doc(
            "note-1",
            "note",
            "Rust Ownership & Lifetimes",
            "Borrow checker ensures memory safety and prevents data races.",
        )
        .expect("upsert update");

        let hits = db.search_fts5("memory", 10).expect("search memory");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "note-1");
        assert_eq!(hits[0].kind, "note");
        assert_eq!(hits[0].title, "Rust Ownership & Lifetimes");

        let fts_hits = db.search_fts5("FTS5", 10).expect("search FTS5");
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].id, "task-1");

        assert!(db.search_fts5("   ", 10).expect("empty query").is_empty());
    }

    #[test]
    fn export_activity_csv_and_full_json_produce_valid_outputs() {
        let mut db = AppDatabase::open_in_memory().expect("open_in_memory");

        db.upsert_subject(&SubjectRecord {
            id: "sub-1".to_string(),
            name: "Systems Programming".to_string(),
            color: "#3b82f6".to_string(),
            target_hours: Some(10.0),
            weekly_goal_minutes: Some(180),
            emoji: None,
            url: None,
            created_at: Some("2026-12-10T08:00:00Z".to_string()),
            updated_at: Some("2026-12-10T08:00:00Z".to_string()),
        })
        .expect("upsert_subject");

        db.insert_activity(&ActivityLogRecord {
            id: "act-csv-1".to_string(),
            app_name: "VS Code".to_string(),
            raw_process: "Code.exe".to_string(),
            title: "main.rs, \"PulseForge\" — Edit".to_string(),
            duration_seconds: 120,
            active_seconds: 110,
            afk_seconds: 10,
            start_time: "2026-12-10T09:00:00Z".to_string(),
            date: "2026-12-10".to_string(),
            is_afk: false,
            idle_seconds: 0,
        })
        .expect("insert_activity");

        let csv = db.export_activity_csv().expect("export_activity_csv");
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("id,app_name,raw_process,title,"));
        assert!(lines[1].contains("\"main.rs, \"\"PulseForge\"\" — Edit\""));

        let json_str = db.export_full_json().expect("export_full_json");
        let parsed: serde_json::Value =
            serde_json::from_str(&json_str).expect("valid json");
        assert_eq!(parsed["subjects"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["activityLog"].as_array().unwrap().len(), 1);
        assert!(parsed["exportedAt"].as_str().is_some());
    }
}
