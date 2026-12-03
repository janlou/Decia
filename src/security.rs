use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::Response,
};

fn is_safe_local_origin(val: &str) -> bool {
    let v = val.to_lowercase();
    v.contains("127.0.0.1") || v.contains("localhost") || v.contains("decia") || v.starts_with("tauri://")
}

pub async fn security_headers_and_origin_guard(
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let req_origin = headers.get("origin").and_then(|h| h.to_str().ok()).map(|s| s.to_string());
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
                h.insert("Vary", "Origin".parse().unwrap());
            }
        }
        h.insert("Access-Control-Allow-Methods", "GET, POST, OPTIONS".parse().unwrap());
        h.insert("Access-Control-Allow-Headers", "*".parse().unwrap());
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
    h.insert("X-Content-Type-Options", "nosniff".parse().unwrap());
    h.insert("X-Frame-Options", "DENY".parse().unwrap());
    if let Some(ref origin) = req_origin {
        if let Ok(val) = origin.parse() {
            h.insert("Access-Control-Allow-Origin", val);
            h.insert("Vary", "Origin".parse().unwrap());
        }
    }
    h.insert("Access-Control-Allow-Methods", "GET, POST, OPTIONS".parse().unwrap());
    h.insert("Access-Control-Allow-Headers", "*".parse().unwrap());
    Ok(resp)
}

pub fn path_sane(p: &str) -> bool {
    if p.trim().is_empty() { return false; }
    let segs: Vec<&str> = p.split(['/', '\\']).filter(|s| !s.trim().is_empty()).collect();
    if segs.is_empty() { return false; }
    for s in &segs {
        let low = s.trim().to_lowercase();
        for w in [
            "پوشه", "فایل", "دایرکتوری", "بساز", "بده", "بشو", "وارد", "داخلش", "از", "به اسم",
            "folder", "directory", "create",
        ] {
            if low == *w
                || low.starts_with(&format!("{} ", w))
                || low.ends_with(&format!(" {}", w))
                || low.contains(&format!(" {} ", w))
            {
                return false;
            }
        }
    }
    true
}
