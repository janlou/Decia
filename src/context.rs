use axum::Json;
use reqwest::Client;
use crate::storage::{read_settings, provider_list, ProviderCfg};
use crate::sessions::{now_ms, session_usage_est};

/// In-memory, process-lifetime limit cache — NO file (the user explicitly
/// rejected file persistence; hand-edit risk). Lives inside the agent
/// process so it survives every page reload and session switch, cleared on
/// agent restart, and browser-independent (ready for the desktop app).
/// Key = (provider, configured model); value = (limit_tokens, fetched_ms).
pub fn ctx_mem() -> &'static std::sync::Mutex<std::collections::HashMap<(String, String), (i64, u64)>> {
    static M: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, String), (i64, u64)>>,
    > = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/* a known limit is reused FOREVER (process lifetime). A failed/unknown
   lookup is retried only after this window — never hammer the provider. */
pub const CTX_MISS_RETRY_MS: u64 = 30 * 60 * 1000;

/// Extract a positive context window token limit from a provider model JSON entry.
fn extract_context_limit(e: &serde_json::Value) -> Option<i64> {
    e.get("context_window")
        .or_else(|| e.get("context_length"))
        .or_else(|| e.get("max_context_length"))
        .or_else(|| e.get("input_token_limit"))
        .or_else(|| e.get("inputTokenLimit"))
        .or_else(|| e.get("max_input_tokens"))
        .or_else(|| e.get("n_ctx"))
        .or_else(|| e.pointer("/top_provider/context_length"))
        .and_then(serde_json::Value::as_i64)
        .filter(|&v| v > 0)
}

/// Authoritative fallback context window limits for providers/models whose
/// `/models` endpoint omits context length (e.g. OpenAI, DeepSeek, Cerebras, xAI)
/// or when a live metadata lookup fails.
pub fn known_model_context_limit(provider: &str, model: &str) -> Option<i64> {
    let m = model.trim().to_ascii_lowercase();
    if m.is_empty() {
        return None;
    }
    let short = m.rsplit('/').next().unwrap_or(&m);
    if provider == "alibaba-qwen" {
        if short.starts_with("kimi") {
            return Some(131_072);
        }
        return Some(1_000_000);
    }
    if short.starts_with("gemini-2.5")
        || short.starts_with("gemini-2.0")
        || short.starts_with("gemini-1.5")
    {
        return Some(1_048_576);
    }
    if short.starts_with("gemini-1.0") || short.starts_with("gemini-pro") {
        return Some(32_768);
    }
    if short.starts_with("gpt-4.1") {
        return Some(1_047_576);
    }
    if short.starts_with("o1") || short.starts_with("o3") || short.starts_with("o4-mini") {
        return Some(200_000);
    }
    if short.starts_with("gpt-4o") || short.starts_with("gpt-4-turbo") {
        return Some(128_000);
    }
    if short.starts_with("gpt-4-32k") {
        return Some(32_768);
    }
    if short.starts_with("gpt-4") {
        return Some(8_192);
    }
    if short.starts_with("gpt-3.5") {
        return Some(16_385);
    }
    if short.starts_with("claude-") {
        return Some(200_000);
    }
    if short.starts_with("codestral") || short.starts_with("devstral") {
        return Some(256_000);
    }
    if short.starts_with("mistral-") || short.starts_with("ministral") {
        return Some(128_000);
    }
    if short.starts_with("mixtral-8x7b") {
        return Some(32_768);
    }
    if short.starts_with("gemma2") {
        return Some(8_192);
    }
    if short.starts_with("grok-") {
        return Some(131_072);
    }
    if short.starts_with("deepseek-") {
        return Some(131_072);
    }
    if short.starts_with("qwen3")
        || short.starts_with("qwen-3")
        || short.starts_with("qwen2.5")
        || short.starts_with("qwen-2.5")
        || short.starts_with("llama-4")
        || short.starts_with("llama-3.3")
        || short.starts_with("llama-3.1")
        || short.starts_with("llama3.1")
        || short.starts_with("llama3.3")
        || short.starts_with("gpt-oss")
        || short.starts_with("glm-4")
        || short == "big-pickle"
    {
        return Some(131_072);
    }
    None
}

/// Find matching model entry in `/models` JSON (`data` or `models` array) and extract its context limit.
fn find_model_limit_in_list(v: &serde_json::Value, model: &str) -> Option<i64> {
    let arr = v
        .get("data")
        .or_else(|| v.get("models"))
        .and_then(serde_json::Value::as_array)?;
    let needle = model.trim();
    let needle_lower = needle.to_ascii_lowercase();
    let find_match = |exact_only: bool| {
        arr.iter().find(|e| {
            let id = e
                .get("id")
                .or_else(|| e.get("model"))
                .or_else(|| e.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim();
            if id.eq_ignore_ascii_case(needle) {
                return true;
            }
            if exact_only {
                return false;
            }
            let id_lower = id.to_ascii_lowercase();
            id_lower.ends_with(&format!("/{}", needle_lower))
                || id_lower.ends_with(&format!(":{}", needle_lower))
                || id_lower.ends_with(&format!("-{}", needle_lower))
        })
    };
    let entry = find_match(true).or_else(|| find_match(false))?;
    extract_context_limit(entry)
}

async fn fetch_openai_compat_context_limit(
    client: &Client,
    p: &ProviderCfg,
    model: &str,
) -> Option<(String, i64)> {
    if let Some((url, auth)) = crate::providers::resolve_provider_models_url(p, None) {
        let mut req = client.get(&url);
        if let Some(a) = auth {
            req = req.header(axum::http::header::AUTHORIZATION, a);
        }
        if let Ok(resp) = req.send().await {
            if let Ok(txt) = resp.text().await {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                    if let Some(lim) = find_model_limit_in_list(&v, model) {
                        return Some((model.to_string(), lim));
                    }
                }
            }
        }
    }
    /* Gemini native endpoint exposes `inputTokenLimit` even when OpenAI-compat `/models` omits it */
    if p.id == "gemini" {
        let key = p.key.as_deref().unwrap_or("").trim();
        if !key.is_empty() {
            let clean_model = model.trim().trim_start_matches("models/");
            let native_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}?key={}",
                clean_model, key
            );
            if let Ok(resp) = client.get(&native_url).send().await {
                if let Ok(txt) = resp.text().await {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                        if let Some(lim) = extract_context_limit(&v) {
                            return Some((model.to_string(), lim));
                        }
                    }
                }
            }
        }
    }
    known_model_context_limit(&p.id, model).map(|lim| (model.to_string(), lim))
}

/// Fetch the REAL context window from the provider's API for one
/// (provider, active-model) pair. Returns (model, limit) — None when the
/// provider exposes nothing usable.
pub async fn ctx_fetch_limit(
    client: &Client,
    p: &ProviderCfg,
) -> Option<(String, i64)> {
    match p.id.as_str() {
        "openrouter" => {
            let model = p
                .llm_model
                .clone()
                .filter(|x| !x.trim().is_empty())
                .map(|x| x.trim().to_string())
                .unwrap_or_else(|| "cohere/north-mini-code:free".to_string());
            let txt = client
                .get("https://openrouter.ai/api/v1/models")
                .send()
                .await
                .ok()?
                .text()
                .await
                .ok()?;
            let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
            let arr = v.get("data")?.as_array()?;
            let m = arr.iter().find(|e| {
                e.get("id").and_then(serde_json::Value::as_str) == Some(model.as_str())
            })?;
            let lim = m
                .get("context_length")
                .and_then(serde_json::Value::as_i64)
                .or_else(|| {
                    m.get("top_provider")
                        .and_then(|t| t.get("context_length"))
                        .and_then(serde_json::Value::as_i64)
                })?;
            Some((model, lim))
        }
        "lmstudio" => {
            let host = p
                .host
                .clone()
                .unwrap_or_default()
                .trim()
                .trim_end_matches('/')
                .to_string();
            if host.is_empty() {
                return None;
            }
            /* v0 first: LOADED context wins over the model maximum */
            if let Ok(txt) = client.get(format!("{}/api/v0/models", host)).send().await {
                if let Some(v) = txt.text().await.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
                    if let Some(arr) = v.get("data").and_then(serde_json::Value::as_array) {
                        let is_llm = |e: &serde_json::Value| {
                            e.get("type").and_then(serde_json::Value::as_str).unwrap_or("llm") == "llm"
                        };
                        /* the loaded LLM instance mirrors what the chat uses */
                        let loaded = arr.iter().find(|e| {
                            is_llm(e)
                                && e.get("state").and_then(serde_json::Value::as_str) == Some("loaded")
                        });
                        let pick = loaded.or_else(|| arr.iter().find(|e| is_llm(e)));
                        if let Some(e) = pick {
                            let model = e.get("id").and_then(serde_json::Value::as_str).unwrap_or("local-model").to_string();
                            let lim = e
                                .get("loaded_context_length")
                                .or_else(|| e.get("max_context_length"))
                                .and_then(serde_json::Value::as_i64);
                            if let Some(val) = lim.filter(|&v| v > 0) {
                                return Some((model, val));
                            }
                        }
                    }
                }
            }
            /* v1 fallback: models[] with key/max_context_length */
            if let Ok(txt) = client.get(format!("{}/api/v1/models", host)).send().await {
                if let Some(v) = txt.text().await.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
                    if let Some(arr) = v.get("models").and_then(serde_json::Value::as_array) {
                        /* the loaded instance config carries the ACTIVE window */
                        for e in arr.iter() {
                            if e.get("type").and_then(serde_json::Value::as_str) != Some("llm") {
                                continue;
                            }
                            let ctx = e
                                .pointer("/loaded_instances/0/config/context_length")
                                .or_else(|| e.get("max_context_length"))
                                .and_then(serde_json::Value::as_i64);
                            if let Some(c) = ctx {
                                let model = e.get("key").and_then(serde_json::Value::as_str).unwrap_or("local-model");
                                return Some((model.to_string(), c));
                            }
                        }
                    }
                }
            }
            None
        }
        "alibaba-qwen" => {
            let model = match p
                .llm_model
                .clone()
                .filter(|x| !x.trim().is_empty())
                .map(|x| x.trim().to_string())
            {
                Some(m) => m,
                None => return None,
            };
            let host = p
                .host
                .clone()
                .unwrap_or_default()
                .trim()
                .trim_end_matches('/')
                .to_string();
            let url = if host.is_empty() {
                "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/models".to_string()
            } else {
                format!("{}/compatible-mode/v1/models", host)
            };
            let key = p.key.clone().unwrap_or_default().trim().to_string();
            let mut req = client.get(&url);
            if !key.is_empty() {
                req = req.bearer_auth(&key);
            }
            if let Ok(txt) = req.send().await {
                if let Some(v) = txt.text().await.ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
                    if let Some(arr) = v.get("data").and_then(serde_json::Value::as_array) {
                        let m = arr.iter().find(|e| {
                            let id = e.get("id").or_else(|| e.get("model"))
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("");
                            id == model || id.ends_with(&format!("-{}", model))
                        });
                        if let Some(e) = m {
                            let live_lim = e.get("context_length")
                                .or_else(|| e.get("max_context_length"))
                                .or_else(|| e.pointer("/top_provider/context_length"))
                                .and_then(serde_json::Value::as_i64)
                                .unwrap_or(0);
                            let live_model = model.clone();
                            let fallback = known_model_context_limit("alibaba-qwen", &model).unwrap_or(1_000_000);
                            return Some((
                                live_model,
                                if live_lim > 0 { live_lim } else { fallback },
                            ));
                        }
                        /* model entry found but window field absent */
                        let fallback = known_model_context_limit("alibaba-qwen", &model).unwrap_or(1_000_000);
                        return Some((model, fallback));
                    }
                }
            }
            /* No usable response: use model-specific authoritative fallback */
            let fallback = known_model_context_limit("alibaba-qwen", &model).unwrap_or(1_000_000);
            Some((model, fallback))
        }
        "ollama" => {
            let model = p
                .llm_model
                .as_deref()
                .or(p.decision_model.as_deref())
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())?;
            let host = p
                .host
                .as_deref()
                .unwrap_or("http://127.0.0.1:11434")
                .trim()
                .trim_end_matches('/')
                .trim_end_matches("/v1")
                .trim_end_matches('/')
                .to_string();
            let base = if host.is_empty() {
                "http://127.0.0.1:11434".to_string()
            } else {
                host
            };
            if let Ok(resp) = client
                .post(format!("{}/api/show", base))
                .json(&serde_json::json!({ "name": model }))
                .send()
                .await
            {
                if let Ok(txt) = resp.text().await {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                        if let Some(params) = v.get("parameters").and_then(serde_json::Value::as_str) {
                            for line in params.lines() {
                                let parts: Vec<&str> = line.split_whitespace().collect();
                                if parts.len() >= 2 && parts[0] == "num_ctx" {
                                    if let Ok(n) = parts[1].parse::<i64>() {
                                        if n > 0 {
                                            return Some((model, n));
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(info) = v.get("model_info").and_then(serde_json::Value::as_object) {
                            for (k, val) in info {
                                if k.ends_with(".context_length") {
                                    if let Some(n) = val.as_i64().filter(|&x| x > 0) {
                                        return Some((model, n));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            fetch_openai_compat_context_limit(client, p, &model).await
        }
        _ => {
            let model = p
                .llm_model
                .as_deref()
                .or(p.decision_model.as_deref())
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| x.to_string())?;
            fetch_openai_compat_context_limit(client, p, &model).await
        }
    }
}

/// GET /api/context?session=<id> — runs the session context meter:
/// resolves the ACTIVE model (LLM first, decision fallback), makes sure a
/// (provider, model) limit entry exists on disk (fetching via the provider
/// API when fresh is needed) and measures the session's estimated usage.
pub async fn context_get(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> ([(axum::http::HeaderName, &'static str); 3], Json<serde_json::Value>) {
    let session = q.get("session").cloned().unwrap_or_default();
    let user_msg = q.get("msg").cloned().unwrap_or_default();
    let ctx_str = q.get("ctx").cloned().unwrap_or_default();
    let ctx_lines: Vec<String> = if ctx_str.is_empty() { Vec::new() } else { ctx_str.split('\n').map(|s| s.to_string()).filter(|s| !s.trim().is_empty()).collect() };
    let settings = read_settings();
    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .unwrap_or_else(|_| Client::new());

    /* per-session LLM override wins if set & still exists; else global active LLM, then active decision */
    let plist = provider_list(&settings);
    let mut target: Option<(String, String, ProviderCfg)> = None; /* (provider, model, cfg) */
    if !session.trim().is_empty() {
        if let Some(raw_ov) = crate::sessions::get_session_llm_model(&session) {
            let trimmed = raw_ov.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("primary") {
                if let Some((pid, mdl)) = trimmed.split_once("::") {
                    let mclean = mdl.trim();
                    if let Some(p) = plist.iter().find(|p| p.id == pid) {
                        let exists = p.llm_model.as_deref().map(str::trim) == Some(mclean)
                            || p.advisor_model.as_deref().map(str::trim) == Some(mclean)
                            || p.backup_llm_models.iter().any(|x| x.trim() == mclean);
                        if exists {
                            target = Some((p.id.clone(), mclean.to_string(), p.clone()));
                        } else {
                            crate::sessions::set_session_llm_model(&session, Some("primary".to_string()));
                        }
                    } else {
                        crate::sessions::set_session_llm_model(&session, Some("primary".to_string()));
                    }
                }
            }
        }
    }
    if target.is_none() {
        for role in ["active_llm", "active_decision"] {
            for p in plist.iter() {
                let on = match role {
                    "active_llm" => p.active_llm == Some(true),
                    _ => p.active_decision == Some(true) && p.active_llm != Some(true),
                };
                if !on {
                    continue;
                }
                let model = (if role == "active_llm" { &p.llm_model } else { &p.decision_model })
                    .clone()
                    .filter(|x| !x.trim().is_empty())
                    .map(|x| x.trim().to_string())
                    .unwrap_or_else(|| {
                        if role == "active_llm" && p.id == "lmstudio" {
                            "local-model".to_string() /* resolved from the LMStudio API below */
                        } else {
                            String::new()
                        }
                    });
                target = Some((p.id.clone(), model, p.clone()));
                break;
            }
            if target.is_some() {
                break;
            }
        }
    }

    /* Limit resolution: process-memory FIRST (known limit → ZERO network
       calls, safe for providers with daily request quotas). Network fetch
       only on first use after agent start, or after a miss older than
       CTX_MISS_RETRY_MS. NO file persistence. */
    let mut provider = String::new();
    let mut model = String::new();
    let mut limit: i64 = 0;
    if let Some((pid, mname, cfg)) = &target {
        provider = pid.clone();
        model = mname.clone();
        let key = (pid.clone(), mname.clone());
        let now = now_ms();
        let cached = ctx_mem()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied();
        let usable = match cached {
            Some((lim, ts)) => lim > 0 || now.saturating_sub(ts) < CTX_MISS_RETRY_MS,
            None => false,
        };
        if usable {
            if let Some((lim, _)) = cached {
                limit = lim.max(0);
            }
        } else {
            let got = ctx_fetch_limit(&client, cfg).await.or_else(|| {
                known_model_context_limit(pid, &model).map(|lim| (model.clone(), lim))
            });
            match got {
                Some((fmodel, llim)) => {
                    model = fmodel;
                    limit = llim;
                }
                None => {
                    limit = 0; /* remember the MISS so we don't re-fetch for 30 min */
                }
            }
            ctx_mem()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(key, (limit, now));
        }
    }

    /* The full measurement includes EVERYTHING that reaches the chat LLM:
       - static chat-system overhead (measured once, same bytes per call)
       - current user message (before it lands in the session file)
       - the compact recent-turns digest (`ctx_lines`) injected into user_msg
       - session transcript (`.jsonl`: user turns + agent replies)
       - a small conservative overhead for notes/state payloads */
    let (est_used, turns) = session_usage_est(&session, &user_msg, &ctx_lines);
    let next_turn_est = if turns > 0 {
        crate::sessions::next_turn_usage_est(&session, &user_msg, &ctx_lines)
    } else {
        0
    };
    let real_usage = crate::decision::get_session_usage(&session);
    let (used, cached_tokens, tools_tokens, is_exact) = match real_usage {
        Some(ru) if turns > 0 && ru.prompt_tokens > 0 && ru.recorded_turns >= turns => {
            (ru.prompt_tokens, ru.cached_tokens, ru.tools_tokens, true)
        }
        _ => {
            let tv = crate::native_tools::session_native_tools(&session, &settings);
            let tt = if turns > 0 { crate::native_tools::estimate_tool_schemas_tokens(&tv) } else { 0 };
            (est_used, 0, tt, false)
        }
    };
    let pct = if limit > 0 && used > 0 {
        // Ceiling division: round up so any active context usage immediately reflects >= 1%
        let raw = ((used as i64) * 100 + limit - 1) / limit;
        raw.clamp(1, 100)
    } else {
        0
    };
    let has_model = !model.is_empty();
    let supports_reasoning_effort = if has_model {
        crate::model_caps::get_model_profile(&provider, &model).supports_reasoning_effort
    } else {
        None
    };
    let effort = settings.thinking_effort();
    let resp_max_tokens = settings.response_max_tokens();
    (
        [
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        Json(serde_json::json!({
            "provider": provider,
            "model": model,
            "active_model_name": model,
            "has_model": has_model,
            "supports_reasoning_effort": supports_reasoning_effort,
            "thinking_effort": effort,
            "response_max_tokens": resp_max_tokens,
            "limit": limit,
            "used": used,
            "next_turn_est": next_turn_est,
            "cached_tokens": cached_tokens,
            "tools_tokens": tools_tokens,
            "pct": pct,
            "turns": turns,
            "est": !is_exact,
            "exact": is_exact,
            "known": limit > 0
        }))
    )
}
