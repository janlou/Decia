use reqwest::Client;
use futures_util::StreamExt;

pub fn drain_valid_utf8(pending: &mut Vec<u8>, out: &mut String) {
    loop {
        match std::str::from_utf8(pending) {
            Ok(s) => {
                out.push_str(s);
                pending.clear();
                break;
            }
            Err(e) => {
                let valid = e.valid_up_to();
                if valid > 0 {
                    if let Ok(s) = std::str::from_utf8(&pending[..valid]) {
                        out.push_str(s);
                    }
                    pending.drain(..valid);
                }
                match e.error_len() {
                    Some(bad_len) => {
                        out.push('\u{FFFD}');
                        pending.drain(..bad_len);
                    }
                    None => break,
                }
            }
        }
    }
}

#[cfg(test)]
mod utf8_tests {
    use super::drain_valid_utf8;

    #[test]
    fn test_drain_valid_utf8_across_split_chunks() {
        // Multi-byte UTF-8 sequence ("café €") split right in the middle of multi-byte characters
        let full = "caf\u{00E9} \u{20AC} ok".as_bytes();
        let mut pending = Vec::new();
        let mut out = String::new();
        for &b in full {
            pending.push(b);
            drain_valid_utf8(&mut pending, &mut out);
        }
        assert!(pending.is_empty());
        assert_eq!(out, "caf\u{00E9} \u{20AC} ok");
    }
}
pub fn chat_fail_last() -> &'static std::sync::Mutex<Option<String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(None))
}

pub fn clean_llm_response(text: &str) -> String {
    let mut s = text.to_string();
    for (open_tag, close_tag) in [
        ("<think>", "</think>"),
        ("<thought>", "</thought>"),
        ("<reasoning>", "</reasoning>"),
    ] {
        while let Some(start) = s.find(open_tag) {
            if let Some(end) = s[start..].find(close_tag) {
                s.replace_range(start..start + end + close_tag.len(), "");
            } else {
                s.truncate(start);
                break;
            }
        }
    }
    let trimmed = s.trim();
    if is_raw_thought_leak(trimmed) {
        if let Some(idx) = trimmed.find("\n\n") {
            let after = trimmed[idx + 2..].trim();
            if !after.is_empty() && !is_raw_thought_leak(after) {
                return after.to_string();
            }
        }
        return String::new();
    }
    s.trim().to_string()
}

fn is_raw_thought_leak(text: &str) -> bool {
    let t = text.trim();
    let lower = t.to_lowercase();
    lower.starts_with("we need answer in")
        || lower.starts_with("we need to answer in")
        || lower.starts_with("thought:")
        || lower.starts_with("thinking process:")
        || (lower.starts_with("user asks:") && lower.contains("instructions:"))
        || (lower.starts_with("the user is asking") && lower.contains("context"))
}

/// Strip any leaked planning directives (tools_search, ACTIONS) from conversational text shown to the user.
pub fn sanitize_user_facing_reply(text: &str) -> String {
    let cleaned = clean_llm_response(text);
    let mut s = cleaned;
    for kw in ["tools_search:", "TOOLS_SEARCH:", "tools_search :", "ACTIONS:"] {
        if let Some(pos) = s.find(kw) {
            let prefix = s[..pos].trim();
            if !prefix.is_empty() {
                s = prefix.to_string();
            } else {
                s = String::new();
            }
            break;
        }
    }
    s.trim().to_string()
}

pub async fn llm_chat(
    client: &Client,
    url: &str,
    auth: String,
    model: &str,
    message: &str,
    ctx: &[String],
    active_project: Option<(&str, &str)>,
    images: &[String],
) -> String {
    llm_chat_with_sys(client, url, auth, model, message, ctx, active_project, images, None).await
}

pub async fn llm_chat_with_sys(
    client: &Client,
    url: &str,
    auth: String,
    model: &str,
    message: &str,
    ctx: &[String],
    active_project: Option<(&str, &str)>,
    images: &[String],
    sys_override: Option<&str>,
) -> String {
    let settings = crate::storage::read_settings();
    let sys = match sys_override {
        Some(s) => s.to_string(),
        None => crate::sessions::chat_system_text_with_project(active_project),
    };
    let mut user_msg = String::new();

    // 1. Monotonic Conversation History / Recent turns (ordered by oldest to newest)
    if !ctx.is_empty() {
        user_msg.push_str("[Recent turns — what the user asked, then what the agent ran and whether it succeeded. Use it when the user refers to previous commands or results ('the previous command', 'the earlier list', 'that one'). This is a compact digest, not the full log]\n");
        for ln in ctx {
            user_msg.push_str("- ");
            user_msg.push_str(ln);
            user_msg.push('\n');
        }
    }

    // 2. In-App Browser State (if active)
    let browser_state = crate::browser::get_browser_state().await;
    if browser_state.is_active && !browser_state.url.is_empty() && browser_state.url != "about:blank" {
        let top_elements = browser_state.interactive.iter().take(25).cloned().collect::<Vec<_>>().join("\n");
        if !user_msg.is_empty() { user_msg.push_str("\n\n"); }
        user_msg.push_str(&format!(
            "[In-App Browser State]:\n- Active Tab URL: {}\n- Page Title: {}\n- Visible Interactive Elements & Links:\n{}\n",
            browser_state.url,
            browser_state.title,
            if top_elements.is_empty() { "(no interactive elements detected)" } else { &top_elements }
        ));
    }

    // 3. Relevant Codebase Symbols for the current request
    if let Some((_, ppath)) = active_project {
        if !ppath.is_empty() {
            if let Some(syms) = crate::indexer::get_relevant_symbols_snippet(std::path::Path::new(ppath), message, 4) {
                if !user_msg.is_empty() { user_msg.push_str("\n\n"); }
                user_msg.push_str(&format!("[Relevant Codebase Symbols (Symbol Map)]:\n{}\n", syms));
            }
        }
    }

    // 4. Current User Request (Dynamic suffix - always at the end!)
    if !user_msg.is_empty() {
        user_msg.push_str("\n\n[User Request]:\n");
    }
    user_msg.push_str(message);
    let max_retries = settings.model_provider_retries();
    let delay_secs = settings.model_provider_delay_secs();
    let effort = settings.thinking_effort();

    let user_content = if images.is_empty() {
        serde_json::json!(user_msg)
    } else {
        let mut parts = vec![
            serde_json::json!({
                "type": "text",
                "text": user_msg
            })
        ];
        for img in images {
            parts.push(serde_json::json!({
                "type": "image_url",
                "image_url": {
                    "url": img
                }
            }));
        }
        serde_json::json!(parts)
    };

    let provider_id = if url.contains("dashscope") || url.contains("aliyuncs") {
        "alibaba-qwen"
    } else if url.contains("openrouter") {
        "openrouter"
    } else if url.contains("127.0.0.1") || url.contains("localhost") {
        "lmstudio"
    } else {
        "llm"
    };

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": sys},
            {"role": "user", "content": user_content}
        ],
        "temperature": 0.2,
        "stream": true,
        "stream_options": {"include_usage": true}
    });

    let is_dashscope = provider_id == "alibaba-qwen" || url.contains("dashscope") || url.contains("aliyuncs");

    if effort == "low" {
        body["reasoning_effort"] = serde_json::json!("low");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "disabled"});
            body["reasoning"] = serde_json::json!({"effort": "low"});
        }
        if is_dashscope {
            let prof = crate::model_caps::get_model_profile(provider_id, model);
            if prof.supports_reasoning_effort != Some(false) {
                body["enable_thinking"] = serde_json::json!(false);
            }
        }
    } else if effort == "high" {
        body["reasoning_effort"] = serde_json::json!("high");
        if url.contains("openrouter.ai") {
            body["thinking"] = serde_json::json!({"type": "enabled"});
            body["reasoning"] = serde_json::json!({"effort": "high"});
        }
        if is_dashscope {
            body["enable_thinking"] = serde_json::json!(true);
            body["thinking_budget"] = serde_json::json!(8192);
        }
    }

    crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut body);
    let mut attempt = 0;

    while attempt < max_retries {
        let mut req = client
            .post(url)
            .header("Authorization", auth.clone())
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream, application/json");

        if url.contains("openrouter.ai") {
            req = req
                .header("HTTP-Referer", "https://decia-agent.app")
                .header("X-OpenRouter-Title", "Decia")
                .header("X-Title", "Decia")
                .header("X-OpenRouter-Categories", "personal-agent");
        }

        let req = req.json(&body);

        let fut = req.send();
        match tokio::time::timeout(std::time::Duration::from_secs(120), fut).await {
            Ok(Ok(r)) if r.status().is_success() => {
                let mut accumulated = String::new();
                let mut buffer = String::new();
                let mut pending_utf8: Vec<u8> = Vec::new();
                let mut reasoning_accumulated = String::new();
                let mut last_usage: Option<serde_json::Value> = None;
                let mut stream = r.bytes_stream();
                let stream_start = std::time::Instant::now();
                let mut stream_done = false;

                while let Ok(Some(chunk_res)) = tokio::time::timeout(std::time::Duration::from_secs(90), stream.next()).await {
                    if stream_start.elapsed().as_secs() > 300 {
                        break;
                    }
                    let chunk = match chunk_res {
                        Ok(c) => c,
                        Err(_) => break,
                    };
                    pending_utf8.extend_from_slice(&chunk);
                    drain_valid_utf8(&mut pending_utf8, &mut buffer);

                    while let Some(idx) = buffer.find('\n') {
                        let line = buffer[..idx].trim().to_string();
                        buffer = buffer[idx + 1..].to_string();

                        if line.is_empty() { continue; }
                        if line.starts_with("data:") {
                            let data_str = line.trim_start_matches("data:").trim();
                            if data_str == "[DONE]" {
                                stream_done = true;
                                break;
                            }
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(data_str) {
                                if let Some(u) = val.get("usage") {
                                    last_usage = Some(u.clone());
                                }
                                if let Some(delta) = val.pointer("/choices/0/delta/content").and_then(|v| v.as_str()) {
                                    accumulated.push_str(delta);
                                }
                                if let Some(r_delta) = val.pointer("/choices/0/delta/reasoning_content").and_then(|v| v.as_str()) {
                                    reasoning_accumulated.push_str(r_delta);
                                }
                            }
                        }
                    }
                    if stream_done { break; }
                }

                if accumulated.trim().is_empty() && !buffer.trim().is_empty() {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&buffer) {
                        if let Some(u) = val.get("usage") {
                            last_usage = Some(u.clone());
                        }
                        if let Some(content) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                            accumulated = content.to_string();
                        } else if let Some(content) = val.pointer("/choices/0/delta/content").and_then(|v| v.as_str()) {
                            accumulated = content.to_string();
                        }
                    }
                }

                let cleaned = clean_llm_response(&accumulated);
                if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
                    crate::storage::log_cache_debug("llm_chat", model, url, msgs, last_usage.as_ref(), stream_start.elapsed().as_millis() as u64);
                }
                if !cleaned.is_empty() {
                    return cleaned;
                }

                // If accumulated content is empty (e.g. model streamed only internal reasoning and then timed out/cut off):
                // NEVER return raw reasoning_accumulated to the user!
                eprintln!("[llm_chat] Empty content received from model (reasoning was {} chars). Retrying...", reasoning_accumulated.len());
                attempt += 1;
                if attempt < max_retries {
                    // On retry, disable deep thinking to force immediate direct answer
                    if let Some(obj) = body.as_object_mut() {
                        if is_dashscope {
                            let prof = crate::model_caps::get_model_profile(provider_id, model);
                            if prof.supports_reasoning_effort != Some(false) {
                                obj.insert("enable_thinking".to_string(), serde_json::json!(false));
                            }
                            obj.remove("thinking_budget");
                        }
                        obj.remove("reasoning_effort");
                        obj.remove("reasoning");
                        obj.remove("thinking");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(format!("{}: connection timed out during thinking without returning an answer", model));
                break;
            }
            Ok(Ok(r)) => {
                let status = r.status();
                let st = status.as_u16();
                let cause = format!("HTTP {}", st);

                if st == 400 {
                    let err_text = r.text().await.unwrap_or_default();
                    crate::model_caps::learn_from_error_response(provider_id, model, &err_text);
                    let err_lower = err_text.to_lowercase();
                    let mut modified = false;

                    if err_lower.contains("temperature") || err_lower.contains("invalidparameter") {
                        if let Some(obj) = body.as_object_mut() {
                            if obj.remove("temperature").is_some() {
                                modified = true;
                            }
                        }
                    }

                    if err_lower.contains("reasoning") || err_lower.contains("thinking")
                        || body.get("reasoning_effort").is_some() || body.get("reasoning").is_some() || body.get("thinking").is_some()
                        || body.get("enable_thinking").is_some() || body.get("thinking_budget").is_some()
                    {
                        if let Some(obj) = body.as_object_mut() {
                            if obj.remove("reasoning_effort").is_some()
                                || obj.remove("reasoning").is_some()
                                || obj.remove("thinking").is_some()
                                || obj.remove("enable_thinking").is_some()
                                || obj.remove("thinking_budget").is_some()
                            {
                                modified = true;
                            }
                        }
                    }

                    if err_lower.contains("max_completion_tokens") && body.get("max_tokens").is_some() {
                        if let Some(obj) = body.as_object_mut() {
                            if let Some(toks) = obj.remove("max_tokens") {
                                obj.insert("max_completion_tokens".to_string(), toks);
                                modified = true;
                            }
                        }
                    } else if err_lower.contains("max_tokens") || err_lower.contains("maximum context length") {
                        if let Some(obj) = body.as_object_mut() {
                            if let Some(cur_toks) = obj.get("max_tokens").and_then(|v| v.as_u64()) {
                                if cur_toks > 4096 {
                                    obj.insert("max_tokens".to_string(), serde_json::json!(4096));
                                    modified = true;
                                } else {
                                    obj.remove("max_tokens");
                                    modified = true;
                                }
                            }
                        }
                    }

                    if !images.is_empty() {
                        let is_arr = body.get("messages")
                            .and_then(|m| m.get(1))
                            .and_then(|u| u.get("content"))
                            .map_or(false, |c| c.is_array());
                        if is_arr {
                            if let Some(msg_arr) = body.get_mut("messages").and_then(|m| m.as_array_mut()) {
                                if let Some(u) = msg_arr.get_mut(1) {
                                    u["content"] = serde_json::json!(user_msg);
                                    modified = true;
                                }
                            }
                        }
                    }

                    if modified {
                        attempt += 1;
                        continue;
                    }
                }

                if st == 429 || status.is_server_error() {
                    attempt += 1;
                    if attempt < max_retries {
                        tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                        continue;
                    }
                }
                let line = format!("chat fail: model={} cause={} msg_chars={} ctx_lines={}", model, cause, message.chars().count(), ctx.len());
                crate::storage::append_log("decia_chat_err.log", &line);
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(format!("{}: {}", model, cause));
                break;
            }
            Ok(Err(e)) => {
                attempt += 1;
                let cause = format!("request error: {}", e);
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                let line = format!("chat fail: model={} cause={} msg_chars={} ctx_lines={}", model, cause, message.chars().count(), ctx.len());
                crate::storage::append_log("decia_chat_err.log", &line);
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(format!("{}: {}", model, cause));
                break;
            }
            Err(_) => {
                attempt += 1;
                let cause = format!("timeout after 120s (attempt {})", attempt);
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                let line = format!("chat fail: model={} cause={} msg_chars={} ctx_lines={}", model, cause, message.chars().count(), ctx.len());
                crate::storage::append_log("decia_chat_err.log", &line);
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(format!("{}: {}", model, cause));
                break;
            }
        }
    }
    String::new()
}


#[derive(Clone, Debug)]
pub struct NativeToolCall {
    pub id: String,
    pub name: String,
    pub arguments_raw: String,
    pub arguments: serde_json::Value,
}

#[derive(Clone, Debug, Default)]
pub struct NativeLlmTurn {
    pub content: String,
    pub tool_calls: Vec<NativeToolCall>,
    pub prompt_tokens: Option<usize>,
    pub cached_tokens: Option<usize>,
    pub completion_tokens: Option<usize>,
    pub total_tokens: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct SessionUsageRecord {
    pub prompt_tokens: usize,
    pub cached_tokens: usize,
    pub total_tokens: usize,
    pub tools_tokens: usize,
    pub recorded_turns: usize,
}

fn session_usage_map() -> &'static std::sync::Mutex<std::collections::HashMap<String, SessionUsageRecord>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, SessionUsageRecord>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn record_session_usage(session_id: &str, rec: SessionUsageRecord) {
    if session_id.trim().is_empty() {
        return;
    }
    if let Ok(mut m) = session_usage_map().lock() {
        m.insert(session_id.to_string(), rec);
    }
}

pub fn get_session_usage(session_id: &str) -> Option<SessionUsageRecord> {
    if session_id.trim().is_empty() {
        return None;
    }
    session_usage_map().lock().ok().and_then(|m| m.get(session_id).cloned())
}

pub fn clear_session_usage(session_id: &str) {
    if let Ok(mut m) = session_usage_map().lock() {
        m.remove(session_id);
    }
}

/// Native OpenAI-compatible chat completion supporting `tools` & streaming `tool_calls` + `usage`.
fn is_rate_limit_err(status: u16, msg_lower: &str) -> bool {
    status == 429
        || msg_lower.contains("rate limit")
        || msg_lower.contains("rate_limit")
        || msg_lower.contains("too many requests")
        || msg_lower.contains("tokens per minute")
        || msg_lower.contains("requests per minute")
        || msg_lower.contains("quota exceeded")
}

/// Automatically retries without `tools` if a provider/model rejects the `tools` parameter.
pub async fn llm_chat_native(
    client: &Client,
    url: &str,
    auth: String,
    model: &str,
    messages: &[serde_json::Value],
    tools: Option<&[serde_json::Value]>,
) -> Result<NativeLlmTurn, String> {
    llm_chat_native_with_phase::<fn(&str)>(client, url, auth, model, messages, tools, None).await
}

fn parse_sse_line_into_native(
    line: &str,
    accumulated: &mut String,
    tc_map: &mut std::collections::BTreeMap<usize, (String, String, String)>,
    last_usage: &mut Option<serde_json::Value>,
    stream_done: &mut bool,
    sse_error: &mut Option<String>,
    in_think_tag: &mut bool,
    set_phase: &mut impl FnMut(&'static str),
) {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.starts_with("data:") {
        return;
    }
    let data_str = trimmed.trim_start_matches("data:").trim();
    if data_str == "[DONE]" {
        *stream_done = true;
        return;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(data_str) {
        if let Some(err_obj) = val.get("error") {
            let msg = err_obj.get("message").and_then(|v| v.as_str()).unwrap_or("SSE stream error");
            *sse_error = Some(msg.chars().take(240).collect());
            return;
        }
        if let Some(u) = val.get("usage") {
            if !u.is_null() {
                *last_usage = Some(u.clone());
            }
        }
        let has_reasoning = val.pointer("/choices/0/delta/reasoning_content")
            .or_else(|| val.pointer("/choices/0/delta/reasoning"))
            .or_else(|| val.pointer("/choices/0/delta/thinking"))
            .and_then(|v| v.as_str())
            .map_or(false, |s| !s.is_empty());
        if has_reasoning {
            set_phase("thinking");
        }
        if let Some(delta) = val.pointer("/choices/0/delta/content").and_then(|v| v.as_str()) {
            accumulated.push_str(delta);
            if !delta.is_empty() {
                let low = delta.to_lowercase();
                if low.contains("<think>") || low.contains("<thought>") || low.contains("<reasoning>") {
                    *in_think_tag = true;
                }
                if *in_think_tag {
                    set_phase("thinking");
                    if low.contains("</think>") || low.contains("</thought>") || low.contains("</reasoning>") {
                        *in_think_tag = false;
                    }
                } else {
                    set_phase("typing");
                }
            }
        }
        if let Some(tc_arr) = val.pointer("/choices/0/delta/tool_calls").and_then(|v| v.as_array()) {
            if !tc_arr.is_empty() {
                set_phase("working");
            }
            for tc in tc_arr {
                let idx = tc.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let entry = tc_map.entry(idx).or_insert_with(|| (String::new(), String::new(), String::new()));
                if let Some(id) = tc.get("id").and_then(|v| v.as_str()) {
                    if !id.is_empty() { entry.0 = id.to_string(); }
                }
                if let Some(name) = tc.pointer("/function/name").and_then(|v| v.as_str()) {
                    entry.1.push_str(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(|v| v.as_str()) {
                    entry.2.push_str(args);
                }
            }
        }
    }
}

fn parse_json_body_into_native(
    body_str: &str,
    accumulated: &mut String,
    tc_map: &mut std::collections::BTreeMap<usize, (String, String, String)>,
    last_usage: &mut Option<serde_json::Value>,
    sse_error: &mut Option<String>,
) {
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(body_str.trim()) {
        if let Some(err_obj) = val.get("error") {
            let msg = err_obj.get("message").and_then(|v| v.as_str()).unwrap_or("Provider error");
            *sse_error = Some(msg.chars().take(240).collect());
            return;
        }
        if let Some(u) = val.get("usage") {
            if !u.is_null() {
                *last_usage = Some(u.clone());
            }
        }
        if let Some(content) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
            *accumulated = content.to_string();
        }
        if let Some(tc_arr) = val.pointer("/choices/0/message/tool_calls").and_then(|v| v.as_array()) {
            for (idx, tc) in tc_arr.iter().enumerate() {
                let id = tc.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let name = tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let args = tc.pointer("/function/arguments").and_then(|v| v.as_str()).unwrap_or("{}").to_string();
                tc_map.insert(idx, (id, name, args));
            }
        }
    }
}

/// Automatically retries without `tools` if a provider/model rejects the `tools` parameter,
/// streams SSE with real-time phase callbacks (`working` / `thinking` / `typing`), and
/// automatically falls back to non-streaming JSON if SSE is unsupported or fails before output.
pub async fn llm_chat_native_with_phase<F>(
    client: &Client,
    url: &str,
    auth: String,
    model: &str,
    messages: &[serde_json::Value],
    tools: Option<&[serde_json::Value]>,
    mut on_phase: Option<&mut F>,
) -> Result<NativeLlmTurn, String>
where
    F: FnMut(&str),
{
    let settings = crate::storage::read_settings();
    let max_retries = settings.model_provider_retries().min(3);
    let delay_secs = settings.model_provider_delay_secs();
    let effort = settings.thinking_effort();

    let provider_id = if url.contains("dashscope") || url.contains("aliyuncs") {
        "alibaba-qwen"
    } else if url.contains("openrouter") {
        "openrouter"
    } else if url.contains("127.0.0.1") || url.contains("localhost") {
        "lmstudio"
    } else {
        "llm"
    };

    let mut include_tools = tools.map_or(false, |t| !t.is_empty());
    let mut use_stream = true;
    let mut stream_fallback_used = false;
    let mut include_stream_options = true;
    let mut include_reasoning = true;
    let mut max_toks_opt: Option<u32> = Some(settings.response_max_tokens());
    let mut use_max_completion_tokens = false;
    let mut attempt = 0;

    if let Some(cb) = on_phase.as_deref_mut() {
        cb("working");
    }

    while attempt < max_retries {
        let mut body = serde_json::json!({
            "model": model,
            "messages": messages,
            "temperature": 0.2,
            "stream": use_stream
        });
        if let Some(mt) = max_toks_opt {
            if use_max_completion_tokens {
                body["max_completion_tokens"] = serde_json::json!(mt);
            } else {
                body["max_tokens"] = serde_json::json!(mt);
            }
        }
        if use_stream && include_stream_options {
            body["stream_options"] = serde_json::json!({"include_usage": true});
        }
        if include_tools {
            if let Some(t) = tools {
                body["tools"] = serde_json::Value::Array(t.to_vec());
                body["tool_choice"] = serde_json::json!("auto");
            }
        }

        // Explicit prompt caching breakpoint only for providers/models known to support Anthropic-style
        // `cache_control` (Anthropic direct or Claude via OpenRouter). Leaves all other providers untouched.
        let supports_explicit_cache_control = url.contains("anthropic.com")
            || (url.contains("openrouter.ai") && model.to_lowercase().contains("claude"));
        if supports_explicit_cache_control {
            if let Some(msgs_arr) = body.get_mut("messages").and_then(|v| v.as_array_mut()) {
                if let Some(sys_msg) = msgs_arr
                    .iter_mut()
                    .find(|m| m.get("role").and_then(|r| r.as_str()) == Some("system"))
                {
                    if let Some(sys_txt) = sys_msg.get("content").and_then(|c| c.as_str()).map(|s| s.to_string()) {
                        if !sys_txt.is_empty() {
                            sys_msg["content"] = serde_json::json!([{
                                "type": "text",
                                "text": sys_txt,
                                "cache_control": { "type": "ephemeral" }
                            }]);
                        }
                    }
                }
            }
            if let Some(tools_arr) = body.get_mut("tools").and_then(|v| v.as_array_mut()) {
                if let Some(last_tool) = tools_arr.last_mut().and_then(|t| t.as_object_mut()) {
                    last_tool.insert(
                        "cache_control".to_string(),
                        serde_json::json!({ "type": "ephemeral" }),
                    );
                }
            }
        }

        let is_dashscope = provider_id == "alibaba-qwen" || url.contains("dashscope") || url.contains("aliyuncs");
        if include_reasoning {
            if effort == "low" {
                body["reasoning_effort"] = serde_json::json!("low");
                if url.contains("openrouter.ai") {
                    body["thinking"] = serde_json::json!({"type": "disabled"});
                    body["reasoning"] = serde_json::json!({"effort": "low"});
                }
                if is_dashscope {
                    let prof = crate::model_caps::get_model_profile(provider_id, model);
                    if prof.supports_reasoning_effort != Some(false) {
                        body["enable_thinking"] = serde_json::json!(false);
                    }
                }
            } else if effort == "high" {
                body["reasoning_effort"] = serde_json::json!("high");
                if url.contains("openrouter.ai") {
                    body["thinking"] = serde_json::json!({"type": "enabled"});
                    body["reasoning"] = serde_json::json!({"effort": "high"});
                }
                if is_dashscope {
                    body["enable_thinking"] = serde_json::json!(true);
                    body["thinking_budget"] = serde_json::json!(8192);
                }
            }
        }

        crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut body);

        let accept_hdr = if use_stream {
            "text/event-stream, application/json"
        } else {
            "application/json"
        };
        let mut req = client
            .post(url)
            .header("Authorization", auth.clone())
            .header("Content-Type", "application/json")
            .header("Accept", accept_hdr);

        if url.contains("openrouter.ai") {
            req = req
                .header("HTTP-Referer", "https://decia-agent.app")
                .header("X-OpenRouter-Title", "Decia")
                .header("X-Title", "Decia")
                .header("X-OpenRouter-Categories", "personal-agent");
        }

        match tokio::time::timeout(std::time::Duration::from_secs(90), req.json(&body).send()).await {
            Ok(Ok(r)) if r.status().is_success() => {
                let content_type = r.headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_lowercase();
                let mut accumulated = String::new();
                let mut last_usage: Option<serde_json::Value> = None;
                let mut tc_map: std::collections::BTreeMap<usize, (String, String, String)> = std::collections::BTreeMap::new();
                let stream_start = std::time::Instant::now();
                let mut sse_error: Option<String> = None;

                if !use_stream || content_type.contains("application/json") {
                    match tokio::time::timeout(std::time::Duration::from_secs(90), r.text()).await {
                        Ok(Ok(txt)) => {
                            parse_json_body_into_native(&txt, &mut accumulated, &mut tc_map, &mut last_usage, &mut sse_error);
                        }
                        Ok(Err(e)) => {
                            sse_error = Some(format!("response read error: {}", e));
                        }
                        Err(_) => {
                            sse_error = Some("response read timeout".to_string());
                        }
                    }
                } else {
                    let mut buffer = String::new();
                    let mut pending_utf8: Vec<u8> = Vec::new();
                    let mut stream = r.bytes_stream();
                    let mut stream_done = false;
                    let mut in_think_tag = false;
                    let mut current_phase = "working";
                    let mut set_phase = |next: &'static str| {
                        if next != current_phase {
                            current_phase = next;
                            if let Some(cb) = on_phase.as_deref_mut() {
                                cb(next);
                            }
                        }
                    };

                    loop {
                        if stream_start.elapsed().as_secs() > 240 {
                            if !stream_done && (accumulated.is_empty() || !tc_map.is_empty()) {
                                sse_error = Some("stream overall timeout".to_string());
                            }
                            break;
                        }
                        match tokio::time::timeout(std::time::Duration::from_secs(60), stream.next()).await {
                            Ok(Some(Ok(chunk))) => {
                                pending_utf8.extend_from_slice(&chunk);
                                drain_valid_utf8(&mut pending_utf8, &mut buffer);
                                while let Some(idx) = buffer.find('\n') {
                                    let line = buffer[..idx].to_string();
                                    buffer = buffer[idx + 1..].to_string();
                                    parse_sse_line_into_native(
                                        &line,
                                        &mut accumulated,
                                        &mut tc_map,
                                        &mut last_usage,
                                        &mut stream_done,
                                        &mut sse_error,
                                        &mut in_think_tag,
                                        &mut set_phase,
                                    );
                                    if stream_done || sse_error.is_some() {
                                        break;
                                    }
                                }
                                if stream_done || sse_error.is_some() {
                                    break;
                                }
                            }
                            Ok(Some(Err(e))) => {
                                if accumulated.is_empty() && tc_map.is_empty() {
                                    sse_error = Some(format!("stream read error: {}", e));
                                }
                                break;
                            }
                            Ok(None) => break,
                            Err(_) => {
                                if !stream_done && (!tc_map.is_empty() || accumulated.is_empty()) {
                                    sse_error = Some("stream chunk timeout".to_string());
                                }
                                break;
                            }
                        }
                    }

                    // Flush trailing line if stream ended without a final newline
                    if !stream_done && sse_error.is_none() && buffer.trim().starts_with("data:") {
                        let tail = std::mem::take(&mut buffer);
                        parse_sse_line_into_native(
                            &tail,
                            &mut accumulated,
                            &mut tc_map,
                            &mut last_usage,
                            &mut stream_done,
                            &mut sse_error,
                            &mut in_think_tag,
                            &mut set_phase,
                        );
                    }

                    // Non-streaming JSON response fallback if server sent JSON without application/json header
                    if sse_error.is_none() && accumulated.trim().is_empty() && tc_map.is_empty() && !buffer.trim().is_empty() {
                        parse_json_body_into_native(&buffer, &mut accumulated, &mut tc_map, &mut last_usage, &mut sse_error);
                    }
                }

                let mut tool_calls = Vec::new();
                for (i, (id, name, raw_args)) in tc_map {
                    if name.trim().is_empty() { continue; }
                    let call_id = if id.is_empty() { format!("call_{}", i + 1) } else { id };
                    let parsed_args = serde_json::from_str::<serde_json::Value>(raw_args.trim())
                        .unwrap_or_else(|_| serde_json::json!({}));
                    tool_calls.push(NativeToolCall {
                        id: call_id,
                        name: name.trim().to_string(),
                        arguments_raw: raw_args,
                        arguments: parsed_args,
                    });
                }

                if sse_error.is_some() || (accumulated.trim().is_empty() && tool_calls.is_empty()) {
                    let raw_err = sse_error.unwrap_or_else(|| "empty response from provider".to_string());
                    let is_rl = is_rate_limit_err(0, &raw_err.to_lowercase());
                    if use_stream && !stream_fallback_used && !is_rl {
                        eprintln!("[llm_chat_native] SSE failed ({}); falling back to non-streaming JSON", raw_err);
                        use_stream = false;
                        stream_fallback_used = true;
                        include_stream_options = false;
                        continue;
                    }
                    attempt += 1;
                    let err_msg = if is_rl { format!("RATE_LIMIT: {}", raw_err) } else { raw_err };
                    *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) = Some(err_msg.clone());
                    if !is_rl && attempt < max_retries {
                        tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                        continue;
                    }
                    return Err(err_msg);
                }

                crate::storage::log_cache_debug("llm_chat_native", model, url, messages, last_usage.as_ref(), stream_start.elapsed().as_millis() as u64);

                let prompt_tokens = last_usage.as_ref().and_then(|u| u.get("prompt_tokens")).and_then(|v| v.as_u64()).map(|v| v as usize);
                let cached_tokens = last_usage.as_ref().and_then(|u| {
                    u.pointer("/prompt_tokens_details/cached_tokens")
                        .or_else(|| u.get("cache_read_input_tokens"))
                        .and_then(|v| v.as_u64())
                }).map(|v| v as usize);
                let completion_tokens = last_usage.as_ref().and_then(|u| u.get("completion_tokens")).and_then(|v| v.as_u64()).map(|v| v as usize);
                let total_tokens = last_usage.as_ref().and_then(|u| u.get("total_tokens")).and_then(|v| v.as_u64()).map(|v| v as usize);

                return Ok(NativeLlmTurn {
                    content: clean_llm_response(&accumulated),
                    tool_calls,
                    prompt_tokens,
                    cached_tokens,
                    completion_tokens,
                    total_tokens,
                });
            }
            Ok(Ok(r)) => {
                let st = r.status().as_u16();
                let retry_after_secs = r.headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .map(|n| n.clamp(1, 30));
                let err_txt = r.text().await.unwrap_or_default();
                let err_low = err_txt.to_lowercase();
                if use_stream && include_stream_options && st == 400 && err_low.contains("stream_options") {
                    include_stream_options = false;
                    continue;
                }
                if use_stream && !stream_fallback_used && st == 400 && err_low.contains("stream") {
                    use_stream = false;
                    stream_fallback_used = true;
                    include_stream_options = false;
                    continue;
                }
                if include_reasoning && st == 400 && (err_low.contains("reasoning") || err_low.contains("enable_thinking") || err_low.contains("thinking")) {
                    include_reasoning = false;
                    continue;
                }
                if include_tools && st == 400 && (err_low.contains("tool") || err_low.contains("function")) {
                    // Model does not support native tools; retry gracefully without `tools`
                    include_tools = false;
                    continue;
                }
                if st == 400 && max_toks_opt.is_some() && (err_low.contains("max_tokens") || err_low.contains("max_completion_tokens")) {
                    if err_low.contains("max_completion_tokens") && !use_max_completion_tokens {
                        use_max_completion_tokens = true;
                    } else if max_toks_opt.unwrap_or(0) > 8192 {
                        max_toks_opt = Some(8192);
                    } else {
                        max_toks_opt = None;
                    }
                    continue;
                }
                if is_rate_limit_err(st, &err_low) {
                    if err_low.contains("tokens per minute") && max_toks_opt.unwrap_or(0) > 4096 {
                        max_toks_opt = Some(if max_toks_opt.unwrap_or(0) > 8192 { 8192 } else { 4096 });
                        continue;
                    }
                    attempt += 1;
                    let can_quick_retry = retry_after_secs.map_or(attempt < 2, |s| s <= 5 && attempt < 2);
                    if can_quick_retry {
                        let wait_s = retry_after_secs.unwrap_or(delay_secs.min(3));
                        tokio::time::sleep(std::time::Duration::from_secs(wait_s)).await;
                        continue;
                    }
                    let err_msg = format!("RATE_LIMIT: HTTP {}: {}", st, err_txt.chars().take(240).collect::<String>());
                    *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) = Some(err_msg.clone());
                    return Err(err_msg);
                }
                if st == 408 || st >= 500 {
                    attempt += 1;
                    if attempt < max_retries {
                        let wait_s = retry_after_secs.unwrap_or(delay_secs);
                        tokio::time::sleep(std::time::Duration::from_secs(wait_s)).await;
                        continue;
                    }
                }
                let err_msg = format!("HTTP {}: {}", st, err_txt.chars().take(240).collect::<String>());
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) = Some(err_msg.clone());
                return Err(err_msg);
            }
            Ok(Err(e)) => {
                attempt += 1;
                let err_msg = format!("network: {}", e);
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) = Some(err_msg.clone());
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err_msg);
            }
            Err(_) => {
                attempt += 1;
                let err_msg = "timeout".to_string();
                *chat_fail_last().lock().unwrap_or_else(|e| e.into_inner()) = Some(err_msg.clone());
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
                return Err(err_msg);
            }
        }
    }
    Err("LLM request failed".to_string())
}
