# PulseForge — Data Model & Storage Specification

This document reverse-engineers all persistence layers, schemas, migration rules, conflict resolution, and encrypted backup formats in **PulseForge** (`d:\coding project\PulseForge`), providing exact Rust `rusqlite` / `sqlx` DDL and `serde` struct definitions for a 1:1 rebuild.

---

## 1. Storage Topology Overview

PulseForge currently persists data across four distinct local stores plus optional cloud replication:

1. **Dexie (IndexedDB) — `PulseForgeDB`** (`desktop-app/src/lib/db.ts`): Primary frontend store for subjects, study sessions, settings, tasks, timeboxes, OCR entries, mind maps, sticky boards, notepad docs, and sync tombstones.
2. **SQLite WAL — `Store` & `AppAnalytics`** (`web-app/backend.py`): Optional Python backend store on port `5001` (`PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;`).
3. **Atomic Daily JSON Logs** (`desktop-app/electron.js` + `electron-main/wakatime-receiver.js`):
   - Window activity logs: `<userData>/YYYY-MM-DD.json` (max **50,000** entries/day on disk; **2,000**-entry in-memory UI cache).
   - WakaTime heartbeats: `<userData>/heartbeats/YYYY-MM-DD.json` (**2,000**-entry in-memory buffer; **180-day** retention purge).
   - Desktop settings: `<userData>/desktop-settings.json`.
4. **Supabase PostgREST Cloud Sync** (`desktop-app/src/lib/supabaseSync.ts`): Offline-first Last-Write-Wins (LWW) + Tombstone replication for `subjects` and `study_sessions`.

In the **Rust rebuild (`pulseforge-db`)**, Dexie IndexedDB and `backend.py` SQLite unify into a single **SQLite WAL** database (preserving JSON/encrypted backup import/export compatibility with existing Dexie backups).

---

## 2. Dexie `PulseForgeDB` Schema Evolution (v1 -> v2 -> v3)

Defined in `desktop-app/src/lib/db.ts` (lines 11–62):

| Version | Table Name | Indexed Key Path & Secondary Indexes | TypeScript Model |
| :--- | :--- | :--- | :--- |
| **v1** | `subjects` | `id, name, createdAt` | `Subject` (`models.ts:14`) |
| **v1** | `sessions` | `id, subjectId, startTime, endTime, status, updatedAt` | `StudySession` (`models.ts:28`) |
| **v1** | `settings` | `key` | `AppSettings` (`models.ts:218`) |
| **v2** | `tasks` | `id, subjectId, status, dueDate, createdAt` | `Task` (`models.ts:321`) |
| **v2** | `timeboxes` | `id, taskId, startTime, endTime, date` | `Timebox` (`models.ts:335`) |
| **v2** | `ocrEntries` | `id, subjectId, timestamp` | `OcrEntry` (`models.ts:346`) |
| **v2** | `mindMaps` | `id, title, updatedAt` | `MindMapDoc` (`models.ts:382`) |
| **v2** | `boards` | `id, title, updatedAt` | `StickyBoardDoc` (`models.ts:392`) |
| **v2** | `notepadDocs` | `id, category, updatedAt` | `NotepadDoc` (`notes.ts:44`) |
| **v3** | `tombstones` | `id, tableName, deletedAt` | `SyncTombstone` (`db.ts:5`) |

### 2.1 `localStorage` -> Dexie v2 Migration (`storageMigration.ts`)
`desktop-app/src/utils/storageMigration.ts` (`initStorageMigration`) idempotently migrates legacy `localStorage` keys into Dexie v2 tables under flag `pulseforge_storage_migration_v2 = "v2-done"`:
- `pulseforge_pro_mindmap_nodes_v2` -> `db.mindMaps` (`id: "default_mindmap"`)
- `workspace_sticky_notes` -> `db.boards` (`id: "default_board"`)
- `pulseforge_notepad_docs_v2` -> `db.notepadDocs`

---

## 3. SQLite WAL Schema (`web-app/backend.py`)

Defined in `Store.SCHEMA` (`web-app/backend.py:300-364`) and `AppAnalytics.SCHEMA` (`web-app/backend.py:598-624`), initialized with:
```sql
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
```

### 3.1 `Store` Tables
- **`subjects`**: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `name TEXT NOT NULL UNIQUE`, `color TEXT DEFAULT '#6366f1'`, `icon TEXT DEFAULT 'book'`, `goal_hours REAL DEFAULT 1.0`, `created_at REAL`
- **`sessions`**: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `client_id TEXT`, `subject_id INTEGER REFERENCES subjects(id) ON DELETE SET NULL`, `title TEXT`, `start_ts REAL NOT NULL`, `end_ts REAL`, `duration_seconds REAL DEFAULT 0`, `planned_duration_seconds INTEGER DEFAULT 0`, `completed INTEGER DEFAULT 1`, `notes TEXT`, `type TEXT DEFAULT 'timer'`, `created_at REAL`, `updated_at REAL` (Indexes: `idx_sessions_start`, `idx_sessions_subject`)
- **`activities`**: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `start_ts REAL NOT NULL`, `end_ts REAL NOT NULL`, `duration REAL NOT NULL`, `process TEXT`, `title TEXT`, `category TEXT`, `is_idle INTEGER DEFAULT 0` (Indexes: `idx_activities_start`, `idx_activities_cat`)
- **`heartbeats`**: `id TEXT PRIMARY KEY`, `entity TEXT NOT NULL`, `time REAL NOT NULL`, `project TEXT`, `branch TEXT`, `language TEXT`, `editor TEXT`, `is_write INTEGER DEFAULT 0`, `lines INTEGER DEFAULT 0`, `lineno INTEGER DEFAULT 0`, `created_at TEXT` (Indexes: `idx_heartbeats_time`, `idx_heartbeats_project`)
- **`settings`**: `key TEXT PRIMARY KEY`, `value TEXT NOT NULL` (Seeded defaults: `daily_goal_hours = "4"`, `strict_mode = "false"`, `theme = "ocean"`)

### 3.2 `AppAnalytics` Tables
- **`app_usage`**: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `app_name TEXT NOT NULL`, `process_name TEXT`, `session_start REAL NOT NULL`, `session_end REAL`, `duration_sec REAL DEFAULT 0`, `browser_url TEXT`, `category TEXT DEFAULT 'neutral'`, `created_at REAL` (Indexes: `idx_app_usage_date`, `idx_app_usage_app`)
- **`tab_activity`**: `id INTEGER PRIMARY KEY AUTOINCREMENT`, `browser TEXT`, `url TEXT`, `title TEXT`, `time_spent_sec REAL DEFAULT 0`, `visited_at REAL NOT NULL`, `created_at REAL` (Index: `idx_tab_activity_date`)

---

## 4. Supabase LWW & Tombstone Sync Protocol

Implemented in `desktop-app/src/lib/supabaseSync.ts` (`SupabaseSyncEngine.sync()`):
- **Headers**: `apikey`, `Authorization: Bearer <anonKey>`, `Content-Type: application/json`, `Prefer: resolution=merge-duplicates,return=representation`.
- **Execution Order**:
  1. **Push Tombstones (`DELETE`)**: Reads `db.tombstones`. For each `{ id, tableName, deletedAt }`, sends `DELETE /rest/v1/{subjects|study_sessions}?id=eq.{id}`.
  2. **Push Local Subjects (`POST`)**: Upserts all `db.subjects` to `/rest/v1/subjects` with `updated_at`.
  3. **Push Local Sessions (`POST`)**: Upserts all `db.sessions` to `/rest/v1/study_sessions` with `updated_at`.
  4. **Pull Remote Subjects (`GET /rest/v1/subjects?select=*`)**: Skips any `rs.id` present in `localTombstones` (`tableName === "subjects"`). Inserts if missing locally.
  5. **Pull Remote Sessions (`GET /rest/v1/study_sessions?select=*`)**: Skips any `rs.id` present in `localTombstones` (`tableName === "sessions"`). Applies **Last-Write-Wins (LWW)**: overwrites local record only if `!local || new Date(rs.updated_at).getTime() > new Date(local.updatedAt).getTime()`.

---

## 5. Backup & Encrypted Export Formats (`backupEngine.ts`)

Implemented in `desktop-app/src/utils/backupEngine.ts`:
- **Plaintext Export (`pulseforge-backup-<timestamp>.json`)**: Produced by `dexie-export-import` (`exportDB(db, { prettyJson: true })`). Validated by `validateBackupSchema` checking `data.data.tables` is an array.
- **Encrypted Export (`pulseforge-backup-<timestamp>.enc.json`)**: Wraps the plaintext JSON inside `EncryptedBackupEnvelope`:
  ```json
  {
    "pulseforge_encrypted": true,
    "version": 1,
    "algorithm": "AES-256-GCM",
    "kdf": "PBKDF2-SHA256",
    "iterations": 100000,
    "salt": "<16-byte random salt as 32-char hex>",
    "iv": "<12-byte random IV as 24-char hex>",
    "ciphertext": "<AES-256-GCM ciphertext + 16-byte auth tag as Base64>"
  }
  ```

---

## 6. Rust `serde` Structs & SQLite DDL (`pulseforge-core` / `pulseforge-db`)

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subject {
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Planned,
    InProgress,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudySession {
    pub id: String,
    pub subject_id: String,
    pub start_time: String,
    pub end_time: Option<String>,
    pub planned_minutes: u32,
    pub actual_seconds: u64,
    pub notes: Option<String>,
    pub tags: Option<Vec<String>>,
    pub status: SessionStatus,
    pub is_overdue: Option<bool>,
    pub streak_contribution: Option<bool>,
    pub color_tag: Option<String>,
    pub manual_entry: Option<bool>,
    pub series_id: Option<String>,
    pub parent_session_id: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub subject_id: Option<String>,
    pub estimated_minutes: Option<u32>,
    pub actual_minutes: Option<u32>,
    pub status: String, // "todo" | "in_progress" | "completed"
    pub priority: Option<String>, // "low" | "medium" | "high"
    pub due_date: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timebox {
    pub id: String,
    pub task_id: String,
    pub start_time: String,
    pub end_time: String,
    pub planned_minutes: u32,
    pub actual_minutes: Option<u32>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrEntry {
    pub id: String,
    pub timestamp: String,
    pub app_name: String,
    pub extracted_text: String,
    pub confidence: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncTombstone {
    pub id: String,
    pub table_name: String,
    pub deleted_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub app_name: String,
    pub raw_process: String,
    pub title: String,
    pub duration_seconds: u64,
    pub active_seconds: u64,
    pub afk_seconds: u64,
    pub start_time: String,
    pub date: String,
    pub hour: u8,
    pub minute: u8,
    pub is_afk: bool,
    pub idle_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedBackupEnvelope {
    pub pulseforge_encrypted: bool,
    pub version: u32,
    pub algorithm: String, // "AES-256-GCM"
    pub kdf: String,       // "PBKDF2-SHA256"
    pub iterations: u32,   // 100_000
    pub salt: String,      // hex(16 bytes)
    pub iv: String,        // hex(12 bytes)
    pub ciphertext: String // base64(ciphertext + tag)
}
```

### 6.1 Unified Rust SQLite WAL DDL (`pulseforge-db`)
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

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

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL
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
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS timeboxes (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    planned_minutes INTEGER NOT NULL,
    actual_minutes INTEGER,
    notes TEXT
);

CREATE TABLE IF NOT EXISTS ocr_entries (
    id TEXT PRIMARY KEY,
    subject_id TEXT,
    timestamp TEXT NOT NULL,
    app_name TEXT NOT NULL,
    extracted_text TEXT NOT NULL,
    confidence REAL
);

CREATE TABLE IF NOT EXISTS mind_maps (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    nodes_json TEXT NOT NULL,
    relationships_json TEXT,
    layout_mode TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS boards (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    notes_json TEXT NOT NULL,
    frames_json TEXT,
    connectors_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS notepad_docs (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    category TEXT NOT NULL,
    pinned INTEGER DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tombstones (
    id TEXT NOT NULL,
    table_name TEXT NOT NULL,
    deleted_at TEXT NOT NULL,
    PRIMARY KEY (id, table_name)
);

CREATE TABLE IF NOT EXISTS heartbeats (
    id TEXT PRIMARY KEY,
    entity TEXT NOT NULL,
    time REAL NOT NULL,
    project TEXT,
    branch TEXT,
    language TEXT,
    editor TEXT,
    is_write INTEGER DEFAULT 0,
    lines INTEGER DEFAULT 0,
    lineno INTEGER DEFAULT 0,
    created_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_heartbeats_time ON heartbeats(time);
CREATE INDEX IF NOT EXISTS idx_heartbeats_project ON heartbeats(project);
```
