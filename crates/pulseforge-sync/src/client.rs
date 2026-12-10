use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::{de::DeserializeOwned, Serialize};

use crate::error::{SyncError, SyncResult};
use crate::lww::{reconcile_records, ReconcileResult, SyncRecord, TombstoneEntry};

/// Connection configuration for a Supabase PostgREST endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupabaseConfig {
    pub base_url: String,
    pub anon_key: String,
}

impl SupabaseConfig {
    /// Creates a normalized configuration (stripping trailing slashes from `base_url`).
    pub fn new(base_url: impl Into<String>, anon_key: impl Into<String>) -> SyncResult<Self> {
        let base_url = base_url.into().trim().trim_end_matches('/').to_string();
        let anon_key = anon_key.into().trim().to_string();
        if base_url.is_empty() {
            return Err(SyncError::Config(
                "Supabase base_url must not be empty".to_string(),
            ));
        }
        if anon_key.is_empty() {
            return Err(SyncError::Config(
                "Supabase anon_key must not be empty".to_string(),
            ));
        }
        Ok(Self { base_url, anon_key })
    }
}

/// Maps local PulseForge table names to Supabase PostgREST table names.
pub fn remote_table_name(local_table: &str) -> &str {
    match local_table {
        "sessions" => "study_sessions",
        other => other,
    }
}

/// Async Supabase PostgREST client implementing LWW + tombstone offline-first sync.
#[derive(Debug, Clone)]
pub struct SupabaseClient {
    http: reqwest::Client,
    config: SupabaseConfig,
}

impl SupabaseClient {
    /// Creates a new [`SupabaseClient`] from [`SupabaseConfig`].
    pub fn new(config: SupabaseConfig) -> Self {
        Self {
            http: reqwest::Client::new(),
            config,
        }
    }

    /// Returns the PostgREST endpoint URL for `table`.
    pub fn rest_url(&self, table: &str) -> String {
        format!("{}/rest/v1/{}", self.config.base_url, table)
    }

    /// Builds standard Supabase PostgREST headers including `Prefer` upsert semantics.
    pub fn build_headers(&self) -> SyncResult<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            "apikey",
            HeaderValue::from_str(&self.config.anon_key)
                .map_err(|e| SyncError::Config(format!("invalid anon_key header: {e}")))?,
        );
        let bearer = format!("Bearer {}", self.config.anon_key);
        headers.insert(
            AUTHORIZATION,
            HeaderValue::from_str(&bearer)
                .map_err(|e| SyncError::Config(format!("invalid auth header: {e}")))?,
        );
        headers.insert(
            "Prefer",
            HeaderValue::from_static("resolution=merge-duplicates,return=representation"),
        );
        Ok(headers)
    }

    /// Replicates a single deletion tombstone via `DELETE /rest/v1/{table}?id=eq.{id}`.
    pub async fn delete_record(&self, remote_table: &str, id: &str) -> SyncResult<()> {
        let url = format!("{}?id=eq.{}", self.rest_url(remote_table), id);
        let resp = self
            .http
            .delete(&url)
            .headers(self.build_headers()?)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(SyncError::ApiStatus { status, body });
        }
        Ok(())
    }

    /// Pushes all pending tombstones to their mapped remote tables, returning the count pushed.
    pub async fn push_tombstones(&self, tombstones: &[TombstoneEntry]) -> SyncResult<usize> {
        let mut pushed = 0usize;
        for t in tombstones {
            let remote = remote_table_name(&t.table_name);
            self.delete_record(remote, &t.id).await?;
            pushed += 1;
        }
        Ok(pushed)
    }

    /// Upserts a batch of records to `POST /rest/v1/{remote_table}`.
    pub async fn upsert_records<T: Serialize>(
        &self,
        remote_table: &str,
        records: &[T],
    ) -> SyncResult<()> {
        if records.is_empty() {
            return Ok(());
        }
        let resp = self
            .http
            .post(self.rest_url(remote_table))
            .headers(self.build_headers()?)
            .json(records)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(SyncError::ApiStatus { status, body });
        }
        Ok(())
    }

    /// Fetches all remote records from `GET /rest/v1/{remote_table}?select=*`.
    pub async fn fetch_records<T: DeserializeOwned>(&self, remote_table: &str) -> SyncResult<Vec<T>> {
        let url = format!("{}?select=*", self.rest_url(remote_table));
        let resp = self
            .http
            .get(&url)
            .headers(self.build_headers()?)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(SyncError::ApiStatus { status, body });
        }
        let items = resp.json::<Vec<T>>().await?;
        Ok(items)
    }

    /// Performs a full LWW + tombstone sync cycle for one table:
    /// 1. Push matching tombstones as `DELETE`s
    /// 2. Fetch remote records
    /// 3. Reconcile local + remote using LWW and tombstones
    /// 4. Push `to_push` records back to remote
    pub async fn sync_table<T>(
        &self,
        local_records: &[T],
        local_table: &str,
        tombstones: &[TombstoneEntry],
    ) -> SyncResult<ReconcileResult<T>>
    where
        T: SyncRecord + Clone + Serialize + DeserializeOwned,
    {
        let remote_table = remote_table_name(local_table);

        let table_tombstones: Vec<TombstoneEntry> = tombstones
            .iter()
            .filter(|t| t.table_name == local_table)
            .cloned()
            .collect();
        self.push_tombstones(&table_tombstones).await?;

        let remote_records: Vec<T> = self.fetch_records(remote_table).await?;
        let reconciled = reconcile_records(local_records, &remote_records, local_table, tombstones);

        self.upsert_records(remote_table, &reconciled.to_push)
            .await?;

        Ok(reconciled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_normalizes_trailing_slash_and_rejects_empty() {
        let cfg = SupabaseConfig::new("https://example.supabase.co/", "anon-123").expect("valid");
        assert_eq!(cfg.base_url, "https://example.supabase.co");
        assert_eq!(cfg.anon_key, "anon-123");

        assert!(SupabaseConfig::new("", "anon-123").is_err());
        assert!(SupabaseConfig::new("https://example.supabase.co", "  ").is_err());
    }

    #[test]
    fn client_builds_postgrest_urls_and_headers() {
        let cfg = SupabaseConfig::new("https://proj.supabase.co/", "secret-key").expect("cfg");
        let client = SupabaseClient::new(cfg);

        assert_eq!(
            client.rest_url(remote_table_name("sessions")),
            "https://proj.supabase.co/rest/v1/study_sessions"
        );
        assert_eq!(
            client.rest_url(remote_table_name("subjects")),
            "https://proj.supabase.co/rest/v1/subjects"
        );

        let headers = client.build_headers().expect("headers");
        assert_eq!(headers.get("apikey").unwrap(), "secret-key");
        assert_eq!(headers.get(AUTHORIZATION).unwrap(), "Bearer secret-key");
        assert_eq!(
            headers.get("Prefer").unwrap(),
            "resolution=merge-duplicates,return=representation"
        );
    }
}
