use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDateTime};
use pulseforge_db::{SessionRecord, SubjectRecord, TaskRecord, TombstoneRecord};
use serde::{Deserialize, Serialize};

/// Trait implemented by any domain record that participates in LWW cloud sync.
pub trait SyncRecord {
    /// Unique record identifier.
    fn id(&self) -> &str;

    /// Optional ISO-8601 / RFC-3339 `updated_at` timestamp used for LWW resolution.
    fn updated_at(&self) -> Option<&str>;
}

impl SyncRecord for SubjectRecord {
    fn id(&self) -> &str {
        &self.id
    }

    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
}

impl SyncRecord for SessionRecord {
    fn id(&self) -> &str {
        &self.id
    }

    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
}

impl SyncRecord for TaskRecord {
    fn id(&self) -> &str {
        &self.id
    }

    fn updated_at(&self) -> Option<&str> {
        self.updated_at.as_deref()
    }
}

/// Tombstone entry representing a locally deleted record pending remote replication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TombstoneEntry {
    pub id: String,
    pub table_name: String,
    pub deleted_at: String,
}

impl From<TombstoneRecord> for TombstoneEntry {
    fn from(value: TombstoneRecord) -> Self {
        Self {
            id: value.id,
            table_name: value.table_name,
            deleted_at: value.deleted_at,
        }
    }
}

impl From<&TombstoneRecord> for TombstoneEntry {
    fn from(value: &TombstoneRecord) -> Self {
        Self {
            id: value.id.clone(),
            table_name: value.table_name.clone(),
            deleted_at: value.deleted_at.clone(),
        }
    }
}

/// Outcome of reconciling local and remote record sets using LWW + tombstones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileResult<T> {
    /// Final merged state to persist locally.
    pub merged: Vec<T>,
    /// Records that are newer locally (or local-only) and should be pushed to remote.
    pub to_push: Vec<T>,
    /// Records that are newer remotely (or remote-only) and were pulled into `merged`.
    pub to_pull: Vec<T>,
    /// Number of remote records ignored because a matching tombstone exists locally.
    pub skipped_tombstones: usize,
}

/// Parses an RFC-3339 (or naive ISO-8601 UTC) timestamp string into Unix milliseconds.
pub fn parse_timestamp_ms(ts: &str) -> Option<i64> {
    let trimmed = ts.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.timestamp_millis());
    }

    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S") {
        return Some(naive.and_utc().timestamp_millis());
    }

    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Some(naive.and_utc().timestamp_millis());
    }

    None
}

/// Returns `true` iff `remote_updated_at` is strictly newer than `local_updated_at`.
///
/// Mirrors `desktop-app/src/lib/supabaseSync.ts`:
/// - Missing `remote_updated_at` never overwrites a local record.
/// - Missing `local_updated_at` loses to a valid `remote_updated_at`.
/// - Ties (`remote_ms == local_ms`) keep local (`false`).
pub fn is_remote_newer(local_updated_at: Option<&str>, remote_updated_at: Option<&str>) -> bool {
    let Some(remote_ms) = remote_updated_at.and_then(parse_timestamp_ms) else {
        return false;
    };
    let Some(local_ms) = local_updated_at.and_then(parse_timestamp_ms) else {
        return true;
    };
    remote_ms > local_ms
}

/// Filters out any records whose `(id, table_name)` matches a tombstone.
pub fn filter_deleted_by_tombstones<T: SyncRecord>(
    records: Vec<T>,
    table_name: &str,
    tombstones: &[TombstoneEntry],
) -> Vec<T> {
    let deleted_ids: HashSet<&str> = tombstones
        .iter()
        .filter(|t| t.table_name == table_name)
        .map(|t| t.id.as_str())
        .collect();

    if deleted_ids.is_empty() {
        return records;
    }

    records
        .into_iter()
        .filter(|r| !deleted_ids.contains(r.id()))
        .collect()
}

/// Reconciles `local` and `remote` records for `table_name` using offline-first LWW
/// conflict resolution and tombstone deletion filtering.
pub fn reconcile_records<T: SyncRecord + Clone>(
    local: &[T],
    remote: &[T],
    table_name: &str,
    tombstones: &[TombstoneEntry],
) -> ReconcileResult<T> {
    let deleted_ids: HashSet<&str> = tombstones
        .iter()
        .filter(|t| t.table_name == table_name)
        .map(|t| t.id.as_str())
        .collect();

    let mut local_map: HashMap<&str, &T> = HashMap::new();
    for rec in local {
        if !deleted_ids.contains(rec.id()) {
            local_map.insert(rec.id(), rec);
        }
    }

    let mut remote_map: HashMap<&str, &T> = HashMap::new();
    let mut skipped_tombstones = 0usize;
    for rec in remote {
        if deleted_ids.contains(rec.id()) {
            skipped_tombstones += 1;
        } else {
            remote_map.insert(rec.id(), rec);
        }
    }

    let mut all_ids: Vec<&str> = local_map
        .keys()
        .chain(remote_map.keys())
        .copied()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    all_ids.sort_unstable();

    let mut merged = Vec::with_capacity(all_ids.len());
    let mut to_push = Vec::new();
    let mut to_pull = Vec::new();

    for id in all_ids {
        match (local_map.get(id), remote_map.get(id)) {
            (Some(&loc), None) => {
                merged.push(loc.clone());
                to_push.push(loc.clone());
            }
            (None, Some(&rem)) => {
                merged.push(rem.clone());
                to_pull.push(rem.clone());
            }
            (Some(&loc), Some(&rem)) => {
                if is_remote_newer(loc.updated_at(), rem.updated_at()) {
                    merged.push(rem.clone());
                    to_pull.push(rem.clone());
                } else {
                    merged.push(loc.clone());
                    if is_remote_newer(rem.updated_at(), loc.updated_at()) {
                        to_push.push(loc.clone());
                    }
                }
            }
            (None, None) => {}
        }
    }

    ReconcileResult {
        merged,
        to_push,
        to_pull,
        skipped_tombstones,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct TestItem {
        id: String,
        title: String,
        updated_at: Option<String>,
    }

    impl SyncRecord for TestItem {
        fn id(&self) -> &str {
            &self.id
        }

        fn updated_at(&self) -> Option<&str> {
            self.updated_at.as_deref()
        }
    }

    fn item(id: &str, title: &str, updated_at: Option<&str>) -> TestItem {
        TestItem {
            id: id.to_string(),
            title: title.to_string(),
            updated_at: updated_at.map(str::to_string),
        }
    }

    fn tombstone(id: &str, table_name: &str) -> TombstoneEntry {
        TombstoneEntry {
            id: id.to_string(),
            table_name: table_name.to_string(),
            deleted_at: "2026-12-10T12:00:00Z".to_string(),
        }
    }

    #[test]
    fn parse_timestamp_handles_rfc3339_and_naive_formats() {
        assert!(parse_timestamp_ms("2026-12-10T10:00:00Z").is_some());
        assert!(parse_timestamp_ms("2026-12-10T10:00:00+05:30").is_some());
        assert!(parse_timestamp_ms("2026-12-10 10:00:00").is_some());
        assert!(parse_timestamp_ms("").is_none());
        assert!(parse_timestamp_ms("not-a-timestamp").is_none());
    }

    #[test]
    fn is_remote_newer_follows_lww_semantics() {
        assert!(is_remote_newer(
            Some("2026-12-10T10:00:00Z"),
            Some("2026-12-10T10:05:00Z")
        ));
        assert!(!is_remote_newer(
            Some("2026-12-10T10:05:00Z"),
            Some("2026-12-10T10:00:00Z")
        ));
        // Tie keeps local
        assert!(!is_remote_newer(
            Some("2026-12-10T10:00:00Z"),
            Some("2026-12-10T10:00:00Z")
        ));
        // Missing local timestamp loses to valid remote
        assert!(is_remote_newer(None, Some("2026-12-10T10:00:00Z")));
        // Missing remote timestamp never overwrites local
        assert!(!is_remote_newer(Some("2026-12-10T10:00:00Z"), None));
    }

    #[test]
    fn filter_deleted_by_tombstones_scopes_by_table_name() {
        let records = vec![
            item("1", "Keep", Some("2026-12-10T10:00:00Z")),
            item("2", "Delete me", Some("2026-12-10T10:00:00Z")),
            item("3", "Other table deleted", Some("2026-12-10T10:00:00Z")),
        ];
        let tombstones = vec![tombstone("2", "subjects"), tombstone("3", "sessions")];

        let filtered = filter_deleted_by_tombstones(records, "subjects", &tombstones);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].id, "1");
        assert_eq!(filtered[1].id, "3");
    }

    #[test]
    fn reconcile_records_handles_local_only_remote_only_and_lww_conflicts() {
        let local = vec![
            item("a", "Local only", Some("2026-12-10T09:00:00Z")),
            item("b", "Local newer", Some("2026-12-10T11:00:00Z")),
            item("c", "Local older", Some("2026-12-10T08:00:00Z")),
            item("d", "Equal ts local", Some("2026-12-10T10:00:00Z")),
        ];
        let remote = vec![
            item("b", "Remote older", Some("2026-12-10T10:00:00Z")),
            item("c", "Remote newer", Some("2026-12-10T12:00:00Z")),
            item("d", "Equal ts remote", Some("2026-12-10T10:00:00Z")),
            item("e", "Remote only", Some("2026-12-10T10:30:00Z")),
        ];

        let res = reconcile_records(&local, &remote, "subjects", &[]);
        assert_eq!(res.skipped_tombstones, 0);
        assert_eq!(res.merged.len(), 5);
        assert_eq!(res.merged[0].title, "Local only");
        assert_eq!(res.merged[1].title, "Local newer");
        assert_eq!(res.merged[2].title, "Remote newer");
        assert_eq!(res.merged[3].title, "Equal ts local");
        assert_eq!(res.merged[4].title, "Remote only");

        // to_push: local-only ("a") + local-newer ("b")
        assert_eq!(res.to_push.len(), 2);
        assert_eq!(res.to_push[0].id, "a");
        assert_eq!(res.to_push[1].id, "b");

        // to_pull: remote-newer ("c") + remote-only ("e")
        assert_eq!(res.to_pull.len(), 2);
        assert_eq!(res.to_pull[0].id, "c");
        assert_eq!(res.to_pull[1].id, "e");
    }

    #[test]
    fn reconcile_records_prevents_tombstoned_remote_resurrection() {
        let local = vec![item("1", "Active", Some("2026-12-10T10:00:00Z"))];
        let remote = vec![
            item("1", "Active", Some("2026-12-10T10:00:00Z")),
            item("2", "Deleted locally", Some("2026-12-10T11:00:00Z")),
        ];
        let tombstones = vec![tombstone("2", "sessions")];

        let res = reconcile_records(&local, &remote, "sessions", &tombstones);
        assert_eq!(res.skipped_tombstones, 1);
        assert_eq!(res.merged.len(), 1);
        assert_eq!(res.merged[0].id, "1");
        assert!(res.to_pull.is_empty());
        assert!(res.to_push.is_empty());
    }
}
