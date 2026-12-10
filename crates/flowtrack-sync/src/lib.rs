//! Supabase PostgREST LWW + tombstone offline-first sync engine.

pub mod client;
pub mod error;
pub mod lww;

pub use client::{remote_table_name, SupabaseClient, SupabaseConfig};
pub use error::{SyncError, SyncResult};
pub use lww::{
    filter_deleted_by_tombstones, is_remote_newer, parse_timestamp_ms, reconcile_records,
    ReconcileResult, SyncRecord, TombstoneEntry,
};

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
