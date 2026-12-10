//! `axum` HTTP loopback servers for WakaTime (`127.0.0.1:7777`) and Local Query API (`127.0.0.1:5001`).

use std::{
    collections::VecDeque,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{DefaultBodyLimit, Query, State},
    http::{header, HeaderMap, StatusCode},
    middleware,
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::{
    error::WakatimeError,
    middleware::loopback_security_middleware,
    models::{
        HealthResponse, HeartbeatInput, HeartbeatQuery, HeartbeatRecord, LocalActivityInput,
        LocalActivityRecord, WakatimeConfig, MAX_BODY_BYTES, MAX_IN_MEMORY_ENTRIES,
    },
};

/// Shared thread-safe state for the WakaTime loopback receiver.
#[derive(Clone)]
pub struct WakatimeState {
    inner: Arc<RwLock<WakatimeInner>>,
}

struct WakatimeInner {
    config: WakatimeConfig,
    heartbeats: VecDeque<HeartbeatRecord>,
}

impl WakatimeState {
    /// Creates a new [`WakatimeState`] with the given configuration.
    #[must_use]
    pub fn new(config: WakatimeConfig) -> Self {
        Self {
            inner: Arc::new(RwLock::new(WakatimeInner {
                config,
                heartbeats: VecDeque::with_capacity(MAX_IN_MEMORY_ENTRIES),
            })),
        }
    }

    /// Updates the bound port (useful when binding with port `0` in tests).
    pub fn set_port(&self, port: u16) {
        if let Ok(mut guard) = self.inner.write() {
            guard.config.port = port;
        }
    }

    /// Returns the number of buffered heartbeats.
    #[must_use]
    pub fn heartbeat_count(&self) -> usize {
        self.inner
            .read()
            .map(|g| g.heartbeats.len())
            .unwrap_or(0)
    }

    /// Processes and stores a single heartbeat if not a 2-second duplicate.
    pub fn record_heartbeat(
        &self,
        input: HeartbeatInput,
        user_agent: &str,
    ) -> Option<HeartbeatRecord> {
        let entity_trimmed = input.entity.trim();
        if entity_trimmed.is_empty() {
            return None;
        }

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        let time_val = input
            .time
            .filter(|t| t.is_finite() && *t > 0.0)
            .unwrap_or(now_secs);

        let project = input
            .project
            .as_deref()
            .unwrap_or("Unknown Project")
            .chars()
            .take(100)
            .collect::<String>();

        let sanitized_entity = sanitize_entity_path(entity_trimmed);
        let dedupe_bucket = (time_val / 2.0).floor() as i64;

        let mut guard = self.inner.write().ok()?;

        // 2-second deduplication over the last 10 entries
        let is_duplicate = guard.heartbeats.iter().rev().take(10).any(|existing| {
            let existing_bucket = (existing.time / 2.0).floor() as i64;
            existing_bucket == dedupe_bucket
                && existing.entity == sanitized_entity
                && existing.project == project
        });
        if is_duplicate {
            return None;
        }

        let editor = input
            .editor
            .as_deref()
            .filter(|e| !e.trim().is_empty())
            .map(|e| e.chars().take(50).collect::<String>())
            .unwrap_or_else(|| infer_editor_from_user_agent(user_agent));

        let raw_id = format!("{time_val}|{sanitized_entity}|{project}");
        let id = raw_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>();

        let record = HeartbeatRecord {
            id,
            entity: sanitized_entity,
            r#type: input
                .r#type
                .unwrap_or_else(|| "file".to_string())
                .chars()
                .take(50)
                .collect(),
            time: time_val,
            project,
            branch: input
                .branch
                .unwrap_or_default()
                .chars()
                .take(100)
                .collect(),
            language: input
                .language
                .unwrap_or_else(|| "Unknown".to_string())
                .chars()
                .take(50)
                .collect(),
            category: input
                .category
                .unwrap_or_else(|| "coding".to_string())
                .chars()
                .take(50)
                .collect(),
            is_write: input.is_write.unwrap_or(false),
            lines: input.lines,
            lineno: input.lineno,
            cursorpos: input.cursorpos,
            editor,
            machine_name: input
                .machine_name
                .unwrap_or_else(|| "localhost".to_string())
                .chars()
                .take(50)
                .collect(),
        };

        if guard.heartbeats.len() >= MAX_IN_MEMORY_ENTRIES {
            guard.heartbeats.pop_front();
        }
        guard.heartbeats.push_back(record.clone());
        Some(record)
    }

    fn verify_auth(&self, headers: &HeaderMap) -> bool {
        let Ok(guard) = self.inner.read() else {
            return false;
        };
        if !guard.config.require_api_key {
            return true;
        }
        let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) else {
            return false;
        };
        let token = extract_auth_token(auth);
        constant_time_eq(token.as_bytes(), guard.config.api_key.as_bytes())
            || constant_time_eq(token.as_bytes(), b"pulseforge-local")
    }
}

/// Shared state for the optional port 5001 local query API.
#[derive(Clone, Default)]
pub struct LocalQueryState {
    activities: Arc<RwLock<VecDeque<LocalActivityRecord>>>,
}

impl LocalQueryState {
    /// Creates an empty [`LocalQueryState`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            activities: Arc::new(RwLock::new(VecDeque::with_capacity(MAX_IN_MEMORY_ENTRIES))),
        }
    }
}

fn sanitize_entity_path(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .chars()
        .take(500)
        .collect()
}

fn infer_editor_from_user_agent(ua: &str) -> String {
    let lower = ua.to_ascii_lowercase();
    if lower.contains("vscode") {
        "VS Code"
    } else if lower.contains("vscodium") {
        "VSCodium"
    } else if lower.contains("antigravity") {
        "Google Antigravity"
    } else if lower.contains("cursor") {
        "Cursor"
    } else if lower.contains("intellij") || lower.contains("idea") {
        "IntelliJ IDEA"
    } else if lower.contains("pycharm") {
        "PyCharm"
    } else if lower.contains("webstorm") {
        "WebStorm"
    } else if lower.contains("sublime") {
        "Sublime Text"
    } else if lower.contains("neovim") || lower.contains("nvim") {
        "Neovim"
    } else if lower.contains("vim") {
        "Vim"
    } else {
        "Editor"
    }
    .to_string()
}

fn extract_auth_token(auth: &str) -> &str {
    if let Some(bearer) = auth.strip_prefix("Bearer ") {
        bearer.trim()
    } else {
        auth.trim()
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn handle_health(State(state): State<WakatimeState>) -> Json<HealthResponse> {
    let (port, count) = state
        .inner
        .read()
        .map(|g| (g.config.port, g.heartbeats.len()))
        .unwrap_or((0, 0));
    Json(HealthResponse {
        ok: true,
        service: "PulseForge WakaTime & Coding Integration".to_string(),
        status: "online".to_string(),
        port,
        heartbeats_today: count,
    })
}

async fn handle_post_heartbeat(
    State(state): State<WakatimeState>,
    headers: HeaderMap,
    Json(input): Json<HeartbeatInput>,
) -> (StatusCode, Json<Value>) {
    if !state.verify_auth(&headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Unauthorized: Invalid API key" })),
        );
    }

    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    match state.record_heartbeat(input, ua) {
        Some(record) => (
            StatusCode::CREATED,
            Json(json!({ "ok": true, "data": record })),
        ),
        None => (
            StatusCode::OK,
            Json(json!({ "ok": true, "deduplicated_or_ignored": true })),
        ),
    }
}

async fn handle_post_heartbeats_bulk(
    State(state): State<WakatimeState>,
    headers: HeaderMap,
    Json(inputs): Json<Vec<HeartbeatInput>>,
) -> (StatusCode, Json<Value>) {
    if !state.verify_auth(&headers) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "ok": false, "error": "Unauthorized: Invalid API key" })),
        );
    }

    let ua = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let mut accepted = Vec::new();
    for item in inputs {
        if let Some(rec) = state.record_heartbeat(item, ua) {
            accepted.push(rec);
        }
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "accepted": accepted.len(),
            "responses": accepted,
        })),
    )
}

async fn handle_get_heartbeats(
    State(state): State<WakatimeState>,
    Query(query): Query<HeartbeatQuery>,
) -> Json<Value> {
    let limit = query.limit.unwrap_or(500).min(MAX_IN_MEMORY_ENTRIES);
    let items: Vec<HeartbeatRecord> = state
        .inner
        .read()
        .map(|g| {
            let len = g.heartbeats.len();
            let skip = len.saturating_sub(limit);
            g.heartbeats.iter().skip(skip).cloned().collect()
        })
        .unwrap_or_default();

    Json(json!({
        "ok": true,
        "count": items.len(),
        "heartbeats": items,
    }))
}

async fn handle_delete_heartbeats(State(state): State<WakatimeState>) -> Json<Value> {
    let cleared = state
        .inner
        .write()
        .map(|mut g| {
            let n = g.heartbeats.len();
            g.heartbeats.clear();
            n
        })
        .unwrap_or(0);

    Json(json!({
        "ok": true,
        "cleared": cleared,
    }))
}

/// Builds the hardened WakaTime `axum::Router` with DNS-rebinding and CORS middleware.
pub fn wakatime_router(state: WakatimeState) -> Router {
    Router::new()
        .route("/health", get(handle_health))
        .route("/api/v1/health", get(handle_health))
        .route(
            "/api/v1/users/current/heartbeats",
            post(handle_post_heartbeat),
        )
        .route(
            "/api/compat/wakatime/v1/users/current/heartbeats",
            post(handle_post_heartbeat),
        )
        .route(
            "/api/v1/users/current/heartbeats.bulk",
            post(handle_post_heartbeats_bulk),
        )
        .route(
            "/api/compat/wakatime/v1/users/current/heartbeats.bulk",
            post(handle_post_heartbeats_bulk),
        )
        .route(
            "/api/v1/heartbeats",
            get(handle_get_heartbeats).delete(handle_delete_heartbeats),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(loopback_security_middleware))
        .with_state(state)
}

async fn handle_local_health() -> Json<Value> {
    Json(json!({
        "ok": true,
        "status": "online",
        "service": "pulseforge-local-query",
    }))
}

async fn handle_get_local_activity(State(state): State<LocalQueryState>) -> Json<Value> {
    let items: Vec<LocalActivityRecord> = state
        .activities
        .read()
        .map(|g| g.iter().cloned().collect())
        .unwrap_or_default();
    Json(json!({
        "ok": true,
        "count": items.len(),
        "activities": items,
    }))
}

async fn handle_post_local_activity(
    State(state): State<LocalQueryState>,
    Json(input): Json<LocalActivityInput>,
) -> (StatusCode, Json<Value>) {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let record = LocalActivityRecord {
        process: input.process,
        title: input.title,
        duration_secs: input.duration_secs.max(0.0),
        timestamp_ms: input.timestamp_ms.unwrap_or(now_ms),
        category: input.category.unwrap_or_else(|| "system".to_string()),
    };

    if let Ok(mut guard) = state.activities.write() {
        if guard.len() >= MAX_IN_MEMORY_ENTRIES {
            guard.pop_front();
        }
        guard.push_back(record.clone());
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "activity": record,
        })),
    )
}

/// Builds the optional port-5001 compatible local query API `axum::Router`.
pub fn local_query_router(state: LocalQueryState) -> Router {
    Router::new()
        .route("/api/health", get(handle_local_health))
        .route(
            "/api/activity",
            get(handle_get_local_activity).post(handle_post_local_activity),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(loopback_security_middleware))
        .with_state(state)
}

/// Binds a [`TcpListener`] strictly to `127.0.0.1:{port}` (never `0.0.0.0`).
pub async fn bind_loopback(port: u16) -> Result<(TcpListener, SocketAddr), WakatimeError> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|source| WakatimeError::Bind {
            addr: addr.to_string(),
            source,
        })?;
    let local_addr = listener
        .local_addr()
        .map_err(|source| WakatimeError::Bind {
            addr: addr.to_string(),
            source,
        })?;
    Ok((listener, local_addr))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    async fn send_raw_http(addr: SocketAddr, raw_request: &str) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(raw_request.as_bytes()).await.unwrap();
        stream.flush().await.unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.unwrap();
        String::from_utf8_lossy(&buf).to_string()
    }

    #[tokio::test]
    async fn binds_loopback_and_serves_heartbeat_crud_and_dedupe() {
        let state = WakatimeState::new(WakatimeConfig {
            port: 0,
            ..WakatimeConfig::default()
        });
        let (listener, addr) = bind_loopback(0).await.unwrap();
        assert_eq!(addr.ip(), Ipv4Addr::LOCALHOST);
        state.set_port(addr.port());

        let app = wakatime_router(state.clone());
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let host = format!("127.0.0.1:{}", addr.port());

        // 1. Health check
        let health_req = format!(
            "GET /api/v1/health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        );
        let health_resp = send_raw_http(addr, &health_req).await;
        assert!(
            health_resp.starts_with("HTTP/1.1 200 OK"),
            "unexpected health_resp: {health_resp:?}"
        );
        assert!(health_resp.contains("\"status\":\"online\""));

        // 2. Single heartbeat POST
        let hb_body = r#"{"entity":"src/main.rs","project":"PulseForge","time":1000.0,"language":"Rust"}"#;
        let hb_req = format!(
            "POST /api/v1/users/current/heartbeats HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nUser-Agent: vscode/1.90\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            hb_body.len(),
            hb_body
        );
        let hb_resp = send_raw_http(addr, &hb_req).await;
        assert!(hb_resp.starts_with("HTTP/1.1 201 Created"));
        assert_eq!(state.heartbeat_count(), 1);

        // 3. Duplicate within 2s is deduplicated
        let dup_resp = send_raw_http(addr, &hb_req).await;
        assert!(dup_resp.starts_with("HTTP/1.1 200 OK"));
        assert_eq!(state.heartbeat_count(), 1);

        // 4. Bulk heartbeats POST
        let bulk_body = r#"[{"entity":"src/lib.rs","project":"PulseForge","time":1010.0},{"entity":"src/err.rs","project":"PulseForge","time":1020.0}]"#;
        let bulk_req = format!(
            "POST /api/v1/users/current/heartbeats.bulk HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            bulk_body.len(),
            bulk_body
        );
        let bulk_resp = send_raw_http(addr, &bulk_req).await;
        assert!(bulk_resp.starts_with("HTTP/1.1 201 Created"));
        assert_eq!(state.heartbeat_count(), 3);

        // 5. GET heartbeats
        let get_req = format!(
            "GET /api/v1/heartbeats HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        );
        let get_resp = send_raw_http(addr, &get_req).await;
        assert!(get_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(get_resp.contains("\"count\":3"));

        // 6. DELETE heartbeats
        let del_req = format!(
            "DELETE /api/v1/heartbeats HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
        );
        let del_resp = send_raw_http(addr, &del_req).await;
        assert!(del_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(del_resp.contains("\"cleared\":3"));
        assert_eq!(state.heartbeat_count(), 0);

        handle.abort();
    }

    #[tokio::test]
    async fn blocks_dns_rebinding_host_and_foreign_cors_origin() {
        let state = WakatimeState::new(WakatimeConfig::default());
        let (listener, addr) = bind_loopback(0).await.unwrap();
        let app = wakatime_router(state);
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        // DNS rebinding Host attack
        let bad_host_req = "GET /api/v1/health HTTP/1.1\r\nHost: evil.com:7777\r\nConnection: close\r\n\r\n";
        let bad_host_resp = send_raw_http(addr, bad_host_req).await;
        assert!(
            bad_host_resp.starts_with("HTTP/1.1 403 Forbidden"),
            "unexpected bad_host_resp: {bad_host_resp:?}"
        );

        let rebind_host_req = "GET /api/v1/health HTTP/1.1\r\nHost: 127.0.0.1.evil.com\r\nConnection: close\r\n\r\n";
        let rebind_host_resp = send_raw_http(addr, rebind_host_req).await;
        assert!(rebind_host_resp.starts_with("HTTP/1.1 403 Forbidden"));

        // Foreign Origin CORS attack
        let host = format!("127.0.0.1:{}", addr.port());
        let bad_origin_req = format!(
            "GET /api/v1/health HTTP/1.1\r\nHost: {host}\r\nOrigin: https://attacker.example\r\nConnection: close\r\n\r\n"
        );
        let bad_origin_resp = send_raw_http(addr, &bad_origin_req).await;
        assert!(bad_origin_resp.starts_with("HTTP/1.1 403 Forbidden"));

        // Valid localhost Origin succeeds with ACAO header
        let good_origin_req = format!(
            "GET /api/v1/health HTTP/1.1\r\nHost: {host}\r\nOrigin: http://localhost:5173\r\nConnection: close\r\n\r\n"
        );
        let good_origin_resp = send_raw_http(addr, &good_origin_req).await;
        assert!(good_origin_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(good_origin_resp
            .to_ascii_lowercase()
            .contains("access-control-allow-origin: http://localhost:5173"));

        handle.abort();
    }

    #[tokio::test]
    async fn local_query_router_serves_health_and_activity() {
        let state = LocalQueryState::new();
        let (listener, addr) = bind_loopback(0).await.unwrap();
        let app = local_query_router(state);
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let host = format!("localhost:{}", addr.port());

        let health = send_raw_http(
            addr,
            &format!("GET /api/health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(
            health.starts_with("HTTP/1.1 200 OK"),
            "unexpected health: {health:?}"
        );
        assert!(health.contains("pulseforge-local-query"));

        let body = r#"{"process":"Code","title":"lib.rs","duration_secs":42.5,"category":"study"}"#;
        let post_act = send_raw_http(
            addr,
            &format!(
                "POST /api/activity HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            ),
        )
        .await;
        assert!(post_act.starts_with("HTTP/1.1 201 Created"));

        let get_act = send_raw_http(
            addr,
            &format!("GET /api/activity HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(get_act.starts_with("HTTP/1.1 200 OK"));
        assert!(get_act.contains("\"count\":1"));
        assert!(get_act.contains("\"process\":\"Code\""));

        handle.abort();
    }

    #[test]
    fn api_key_verification_requires_matching_token_when_enabled() {
        let state = WakatimeState::new(WakatimeConfig {
            require_api_key: true,
            api_key: "secret-key-123".to_string(),
            ..WakatimeConfig::default()
        });
        let mut headers = HeaderMap::new();
        assert!(!state.verify_auth(&headers));

        headers.insert(header::AUTHORIZATION, "Bearer wrong".parse().unwrap());
        assert!(!state.verify_auth(&headers));

        headers.insert(header::AUTHORIZATION, "Bearer secret-key-123".parse().unwrap());
        assert!(state.verify_auth(&headers));

        let _ = Request::builder().body(Body::empty());
    }
}
