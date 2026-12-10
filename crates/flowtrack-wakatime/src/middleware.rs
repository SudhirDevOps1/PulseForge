//! Security middleware: DNS-rebinding `Host` guard and strict loopback CORS.

use axum::{
    body::Body,
    http::{header, HeaderValue, Method, Request, Response, StatusCode},
    middleware::Next,
    Json,
};
use serde_json::json;

/// Validates that a `Host` header strictly targets `127.0.0.1` or `localhost`
/// (with an optional numeric port), blocking DNS-rebinding attacks such as
/// `127.0.0.1.evil.com` or `localhost.attacker.org`.
#[must_use]
pub fn is_valid_loopback_host(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return false;
    }

    let (hostname, port_opt) = match trimmed.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (trimmed, None),
    };

    if let Some(port) = port_opt {
        if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }

    hostname == "127.0.0.1" || hostname.eq_ignore_ascii_case("localhost")
}

/// Validates that an `Origin` header is strictly a local loopback origin
/// (`http(s)://127.0.0.1[:port]` or `http(s)://localhost[:port]`).
#[must_use]
pub fn is_allowed_loopback_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    let rest = if let Some(r) = trimmed.strip_prefix("http://") {
        r
    } else if let Some(r) = trimmed.strip_prefix("https://") {
        r
    } else {
        return false;
    };

    // Disallow paths, userinfo, or query strings in Origin.
    if rest.contains('/') || rest.contains('@') || rest.contains('?') {
        return false;
    }

    is_valid_loopback_host(rest)
}

fn forbidden_json(message: &str) -> Response<Body> {
    let body = Json(json!({ "ok": false, "error": message }));
    let mut resp = axum::response::IntoResponse::into_response((StatusCode::FORBIDDEN, body));
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

/// Axum middleware enforcing:
/// 1. Strict DNS-rebinding `Host` header validation (`127.0.0.1` / `localhost` only).
/// 2. Strict loopback `Origin` CORS validation (rejecting foreign origins with `403`).
/// 3. Security headers (`X-Content-Type-Options: nosniff`, `Cache-Control: no-store`).
pub async fn loopback_security_middleware(req: Request<Body>, next: Next) -> Response<Body> {
    let host_ok = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_valid_loopback_host);

    if !host_ok {
        return forbidden_json("Forbidden: Invalid Host header");
    }

    let origin_header = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    if let Some(ref origin) = origin_header {
        if !is_allowed_loopback_origin(origin) {
            return forbidden_json("Forbidden: Cross-origin request not allowed");
        }
    }

    let is_options = req.method() == Method::OPTIONS;
    let mut response = if is_options {
        Response::builder()
            .status(StatusCode::NO_CONTENT)
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()))
    } else {
        next.run(req).await
    };

    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    if let Some(origin) = origin_header {
        if let Ok(val) = HeaderValue::from_str(&origin) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_METHODS,
                HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
            );
            headers.insert(
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                HeaderValue::from_static("Content-Type, Authorization"),
            );
            headers.insert(header::VARY, HeaderValue::from_static("Origin"));
        }
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_guard_accepts_only_loopback_hosts() {
        assert!(is_valid_loopback_host("127.0.0.1"));
        assert!(is_valid_loopback_host("127.0.0.1:7777"));
        assert!(is_valid_loopback_host("localhost"));
        assert!(is_valid_loopback_host("localhost:5001"));
        assert!(is_valid_loopback_host("LOCALHOST:7777"));

        assert!(!is_valid_loopback_host(""));
        assert!(!is_valid_loopback_host("evil.com"));
        assert!(!is_valid_loopback_host("127.0.0.1.evil.com"));
        assert!(!is_valid_loopback_host("localhost.evil.com:7777"));
        assert!(!is_valid_loopback_host("192.168.1.10:7777"));
        assert!(!is_valid_loopback_host("localhost:abc"));
        assert!(!is_valid_loopback_host("localhost:"));
    }

    #[test]
    fn cors_origin_guard_rejects_foreign_origins() {
        assert!(is_allowed_loopback_origin("http://127.0.0.1:5173"));
        assert!(is_allowed_loopback_origin("https://localhost:5173"));
        assert!(is_allowed_loopback_origin("http://localhost"));

        assert!(!is_allowed_loopback_origin("https://evil.com"));
        assert!(!is_allowed_loopback_origin("http://localhost.evil.com"));
        assert!(!is_allowed_loopback_origin("http://127.0.0.1.evil.com:5173"));
        assert!(!is_allowed_loopback_origin("http://localhost/path"));
        assert!(!is_allowed_loopback_origin("ftp://localhost"));
    }
}
