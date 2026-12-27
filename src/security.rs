use axum::{
    extract::Request,
    http::{HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::Response,
};

const APP_CSP: &str = "default-src 'self' http://127.0.0.1:8787; script-src 'self' 'unsafe-inline' http://127.0.0.1:8787; style-src 'self' 'unsafe-inline' http://127.0.0.1:8787; img-src 'self' data: blob: http://127.0.0.1:8787 https:; media-src 'self' data: blob: http://127.0.0.1:8787; font-src 'self' data: http://127.0.0.1:8787; frame-src 'self' http://127.0.0.1:8787 blob:; connect-src 'self' http://127.0.0.1:8787 ws://127.0.0.1:8787 https: http://localhost:* http://127.0.0.1:*; frame-ancestors 'self'; object-src 'self' blob:; base-uri 'self'";

fn strip_port(authority: &str) -> &str {
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return &authority[..=end + 1];
        }
        return authority;
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => host,
        _ => authority,
    }
}

pub fn is_safe_local_host(host: &str) -> bool {
    let trimmed = host.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return false;
    }
    matches!(strip_port(&trimmed), "127.0.0.1" | "localhost" | "[::1]")
}

pub fn is_safe_local_origin(val: &str) -> bool {
    let trimmed = val.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed == "null" {
        return false;
    }
    // Extract scheme://authority
    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return false;
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = strip_port(authority);
    match scheme {
        "tauri" => host == "localhost",
        "http" | "https" => matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "tauri.localhost"),
        _ => false,
    }
}

pub async fn security_headers_and_origin_guard(
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    // Reject DNS rebinding attempts via unexpected Host headers.
    if let Some(host) = headers.get("host").and_then(|h| h.to_str().ok()) {
        if !is_safe_local_host(host) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    let req_origin = headers
        .get("origin")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());
    if let Some(ref origin) = req_origin {
        if !is_safe_local_origin(origin) {
            return Err(StatusCode::FORBIDDEN);
        }
    }

    if req.method() == axum::http::Method::OPTIONS {
        let mut resp = Response::default();
        let h = resp.headers_mut();
        if let Some(ref origin) = req_origin {
            if let Ok(val) = origin.parse() {
                h.insert("Access-Control-Allow-Origin", val);
                h.insert("Vary", HeaderValue::from_static("Origin"));
            }
        }
        h.insert(
            "Access-Control-Allow-Methods",
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        h.insert("Access-Control-Allow-Headers", HeaderValue::from_static("*"));
        return Ok(resp);
    }

    let path = req.uri().path();
    if path.starts_with("/api/") || path == "/test-connection" {
        if let Some(referer) = headers.get("referer").and_then(|h| h.to_str().ok()) {
            if !is_safe_local_origin(referer) {
                return Err(StatusCode::FORBIDDEN);
            }
        }
    }

    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(
        "X-Content-Type-Options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert("X-Frame-Options", HeaderValue::from_static("SAMEORIGIN"));
    let is_html = h
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.to_ascii_lowercase().starts_with("text/html"))
        .unwrap_or(false);
    if is_html {
        h.insert(
            "Content-Security-Policy",
            HeaderValue::from_static(APP_CSP),
        );
    }
    if let Some(ref origin) = req_origin {
        if let Ok(val) = origin.parse() {
            h.insert("Access-Control-Allow-Origin", val);
            h.insert("Vary", HeaderValue::from_static("Origin"));
        }
    }
    h.insert(
        "Access-Control-Allow-Methods",
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    h.insert("Access-Control-Allow-Headers", HeaderValue::from_static("*"));
    Ok(resp)
}

pub fn path_sane(p: &str) -> bool {
    let trimmed = p.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.chars().any(|c| c == '\0' || c.is_control()) {
        return false;
    }
    let segs: Vec<&str> = trimmed
        .split(['/', '\\'])
        .filter(|s| !s.trim().is_empty())
        .collect();
    if segs.is_empty() {
        return false;
    }
    for s in &segs {
        if s.trim() == ".." {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_guard_allows_only_local_origins() {
        assert!(is_safe_local_origin("http://127.0.0.1:8787"));
        assert!(is_safe_local_origin("http://localhost:8787"));
        assert!(is_safe_local_origin("http://[::1]:8787"));
        assert!(is_safe_local_origin("tauri://localhost"));
        assert!(is_safe_local_origin("https://tauri.localhost"));
        assert!(is_safe_local_origin("http://tauri.localhost"));

        assert!(!is_safe_local_origin("https://evil-decia.com"));
        assert!(!is_safe_local_origin("https://localhost.evil.com"));
        assert!(!is_safe_local_origin("https://127.0.0.1.nip.io"));
        assert!(!is_safe_local_origin("http://127.0.0.1@evil.com"));
        assert!(!is_safe_local_origin("null"));
        assert!(!is_safe_local_origin("javascript:alert(1)"));
    }

    #[test]
    fn host_guard_allows_only_loopback() {
        assert!(is_safe_local_host("127.0.0.1:8787"));
        assert!(is_safe_local_host("127.0.0.1"));
        assert!(is_safe_local_host("localhost:8787"));
        assert!(is_safe_local_host("[::1]:8787"));

        assert!(!is_safe_local_host("evil.com"));
        assert!(!is_safe_local_host("localhost.evil.com"));
        assert!(!is_safe_local_host("127.0.0.1.nip.io:8787"));
    }

    #[test]
    fn path_sane_blocks_traversal_and_control_chars() {
        assert!(path_sane("src/main.rs"));
        assert!(path_sane("C:\\Projects\\app\\index.js"));
        assert!(!path_sane(""));
        assert!(!path_sane("../secret"));
        assert!(!path_sane("foo\\..\\bar"));
        assert!(!path_sane("foo\0bar"));
    }
}
