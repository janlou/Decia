use futures_util::StreamExt;
use std::fs;
use std::path::Path;
use reqwest::Client;
use serde_json::json;

/// Call the active LLM with a list of messages (isolated substep conversation) with auto-retry
async fn call_expert_llm<E, C>(
    client: &Client,
    url: &str,
    auth: &str,
    model: &str,
    messages: &[serde_json::Value],
    _max_tokens: u32,
    emit: &mut E,
    max_retries: usize,
    cancel: &C,
) -> Result<String, String>
where
    E: FnMut(serde_json::Value),
    C: Fn() -> bool + Send + Sync,
{
    if cancel() {
        return Err("Operation cancelled by user".to_string());
    }
    let settings = crate::storage::read_settings();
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
    let mut body = json!({
        "model": model,
        "messages": messages,
        "temperature": 0.1,
        "stream": true,
        "stream_options": {"include_usage": true}
    });
    if effort == "low" {
        body["reasoning_effort"] = json!("low");
        if url.contains("openrouter.ai") {
            body["thinking"] = json!({"type": "disabled"});
            body["reasoning"] = json!({"effort": "low"});
        } else if url.contains("dashscope") || url.contains("aliyuncs") {
            body["enable_thinking"] = json!(false);
        }
    } else if effort == "medium" {
        if url.contains("dashscope") || url.contains("aliyuncs") {
            body["enable_thinking"] = json!(true);
            body["thinking_budget"] = json!(512);
        } else if url.contains("openrouter.ai") {
            body["reasoning"] = json!({"effort": "low"});
        }
    } else if effort == "high" {
        body["reasoning_effort"] = json!("high");
        if url.contains("openrouter.ai") {
            body["thinking"] = json!({"type": "enabled"});
            body["reasoning"] = json!({"effort": "high"});
        }
    }
    crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut body);

    let retries = max_retries.clamp(1, 3);
    let delay_secs = settings.model_provider_delay_secs();
    let mut last_err = String::new();
    let mut attempt = 0;

    while attempt < retries {
        if cancel() {
            return Err("Operation cancelled by user".to_string());
        }
        let req = client
            .post(url)
            .header("Authorization", auth)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream, application/json")
            .header("HTTP-Referer", "https://github.com/janlou/Decia")
            .header("X-OpenRouter-Title", "Decia Expert")
            .header("X-Title", "Decia Expert")
            .json(&body);

        let mut fut = Box::pin(req.send());
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(3));
        let start_time = std::time::Instant::now();
        let timeout_secs = 40;

        let resp_res = loop {
            if cancel() {
                return Err("Operation cancelled by user".to_string());
            }
            tokio::select! {
                r = &mut fut => {
                    break r.map_err(|e| format!("Network connection error: {}", e));
                }
                _ = interval.tick() => {
                    emit(json!({"ev": "ping"}));
                    if cancel() {
                        return Err("Operation cancelled by user".to_string());
                    }
                    if start_time.elapsed().as_secs() > timeout_secs {
                        break Err(format!("Attempt {} timed out after {}s", attempt + 1, timeout_secs));
                    }
                }
            }
        };

        match resp_res {
            Ok(resp) => {
                if !resp.status().is_success() {
                    let status = resp.status();
                    let err_text = resp.text().await.unwrap_or_default();

                    if status.as_u16() == 400 {
                        crate::model_caps::learn_from_error_response(provider_id, model, &err_text);
                        let err_lower = err_text.to_lowercase();
                        let mut modified = false;

                        // 0. Strip temperature if rejected
                        if err_lower.contains("temperature") || err_lower.contains("invalidparameter") {
                            if let Some(obj) = body.as_object_mut() {
                                if obj.remove("temperature").is_some() {
                                    modified = true;
                                }
                            }
                        }

                        // 1. Strip reasoning parameters if present
                        if err_lower.contains("reasoning") || err_lower.contains("thinking")
                            || body.get("reasoning_effort").is_some() || body.get("reasoning").is_some() || body.get("thinking").is_some()
                        {
                            if let Some(obj) = body.as_object_mut() {
                                if obj.remove("reasoning_effort").is_some()
                                    || obj.remove("reasoning").is_some()
                                    || obj.remove("thinking").is_some()
                                {
                                    modified = true;
                                }
                            }
                        }

                        // 2. Adjust max_tokens / max_completion_tokens
                        if err_lower.contains("max_completion_tokens") && body.get("max_tokens").is_some() {
                            if let Some(obj) = body.as_object_mut() {
                                if let Some(toks) = obj.remove("max_tokens") {
                                    obj.insert("max_completion_tokens".to_string(), toks);
                                    modified = true;
                                }
                            }
                        } else if err_lower.contains("max_tokens") || err_lower.contains("maximum context length") || err_lower.contains("context_length_exceeded") {
                            if let Some(obj) = body.as_object_mut() {
                                if let Some(cur_toks) = obj.get("max_tokens").and_then(|v| v.as_u64()) {
                                    if cur_toks > 4096 {
                                        obj.insert("max_tokens".to_string(), json!(4096));
                                        modified = true;
                                    } else {
                                        obj.remove("max_tokens");
                                        modified = true;
                                    }
                                }
                            }
                        }

                        if modified {
                            attempt += 1;
                            emit(json!({"ev": "ping"}));
                            continue;
                        }
                    }

                    if status.as_u16() == 429 || status.is_server_error() {
                        attempt += 1;
                        last_err = format!("HTTP {}: {}", status, err_text);
                        if attempt < retries {
                            let delay_chunks = (delay_secs * 2).max(1);
                            for _ in 0..delay_chunks {
                                if cancel() {
                                    return Err("Operation cancelled by user".to_string());
                                }
                                emit(json!({"ev": "ping"}));
                                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                            }
                            continue;
                        }
                    }
                    return Err(format!("LLM returned HTTP {}: {}", status, err_text));
                }

                let mut accumulated = String::new();
                let mut buffer = String::new();
                let mut last_progress_ms = 0u64;
                let mut last_usage: Option<serde_json::Value> = None;
                let mut pending_utf8: Vec<u8> = Vec::new();
                let mut stream = resp.bytes_stream();

                while let Some(chunk_res) = stream.next().await {
                    if cancel() {
                        return Err("Operation cancelled by user".to_string());
                    }
                    let chunk = chunk_res.map_err(|e| format!("Stream read error: {}", e))?;
                    pending_utf8.extend_from_slice(&chunk);
                    crate::decision::llm::drain_valid_utf8(&mut pending_utf8, &mut buffer);

                    while let Some(idx) = buffer.find('\n') {
                        let line = buffer[..idx].trim().to_string();
                        buffer = buffer[idx + 1..].to_string();

                        if line.is_empty() { continue; }
                        if line.starts_with("data:") {
                            let data_str = line.trim_start_matches("data:").trim();
                            if data_str == "[DONE]" {
                                break;
                            }
                            if let Ok(val) = serde_json::from_str::<serde_json::Value>(data_str) {
                                if let Some(u) = val.get("usage") {
                                    last_usage = Some(u.clone());
                                }
                                // Detect reasoning tokens if content hasn't started yet
                                if accumulated.is_empty() {
                                    let has_reasoning = val.pointer("/choices/0/delta/reasoning_content")
                                        .or_else(|| val.pointer("/choices/0/delta/reasoning"))
                                        .or_else(|| val.pointer("/choices/0/delta/thinking"))
                                        .and_then(|v| v.as_str())
                                        .map(|s| !s.is_empty())
                                        .unwrap_or(false);
                                    if has_reasoning {
                                        let now = crate::sessions::now_ms();
                                        if now.saturating_sub(last_progress_ms) >= 300 {
                                            last_progress_ms = now;
                                            emit(json!({"ev": "expert_thinking"}));
                                        }
                                    }
                                }

                                if let Some(delta) = val.pointer("/choices/0/delta/content").and_then(|v| v.as_str()) {
                                    accumulated.push_str(delta);
                                    let now = crate::sessions::now_ms();
                                    if now.saturating_sub(last_progress_ms) >= 40 || delta.contains('\n') {
                                        last_progress_ms = now;
                                        emit(json!({"ev": "ping"}));
                                        let total_lines = accumulated.lines().count();
                                        let preview = accumulated.lines().last().unwrap_or("").trim();
                                        emit(json!({
                                            "ev": "expert_chunk",
                                            "lines": total_lines,
                                            "chars": accumulated.len(),
                                            "preview": preview
                                        }));
                                    }
                                }
                            }
                        }
                    }
                }

                // Fallback: if server returned complete JSON without SSE streaming
                if accumulated.trim().is_empty() && !buffer.trim().is_empty() {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&buffer) {
                        if let Some(u) = val.get("usage") {
                            last_usage = Some(u.clone());
                        }
                        if let Some(content) = val.pointer("/choices/0/message/content").and_then(|v| v.as_str()) {
                            accumulated = content.to_string();
                        }
                    }
                }

                crate::storage::log_cache_debug("expert_edit", model, url, messages, last_usage.as_ref(), start_time.elapsed().as_millis() as u64);

                if accumulated.trim().is_empty() {
                    return Err("LLM returned empty reply".to_string());
                }

                let total_lines = accumulated.lines().count();
                emit(json!({
                    "ev": "expert_done",
                    "lines": total_lines,
                    "chars": accumulated.len()
                }));

                return Ok(accumulated);
            }
            Err(e) => {
                if !crate::providers::is_local_endpoint(url) && !crate::providers::check_internet_online().await {
                    while !crate::providers::check_internet_online().await {
                        emit(json!({"ev": "ping"}));
                        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                    }
                    continue;
                }

                attempt += 1;
                last_err = e;
                if attempt < retries {
                    let delay_chunks = (delay_secs * 2).max(1);
                    for _ in 0..delay_chunks {
                        if cancel() {
                            return Err("Operation cancelled by user".to_string());
                        }
                        emit(json!({"ev": "ping"}));
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                    continue;
                }
            }
        }
    }

    Err(format!("LLM failed after {} retries. Last error: {}", retries, last_err))
}

/// Collect diff_ids that are still referenced in the session JSONL (not orphaned by revert).
/// Returns None if the session file cannot be read (fall back to include-all).
fn get_active_diff_ids_in_session(session_id: &str) -> Option<std::collections::HashSet<String>> {
    let session_path = crate::sessions::sessions_dir().join(format!("{}.jsonl", session_id));
    let content = fs::read_to_string(&session_path).ok()?;
    let mut ids = std::collections::HashSet::new();
    for line in content.lines() {
        // Pattern 1: JSON field  "diff_id":"diff_XXX_yyy"
        let mut rest = line;
        while let Some(pos) = rest.find("\"diff_id\"") {
            let after = rest[pos + 9..].trim_start_matches(|c: char| c == ':' || c == ' ');
            let val = after.trim_start_matches('"');
            let end = val.find(|c: char| c == '"' || c == '}' || c == ',' || c == ' ').unwrap_or(val.len());
            let id = &val[..end];
            if id.starts_with("diff_") { ids.insert(id.to_string()); }
            rest = &rest[pos + 9..];
        }
        // Pattern 2: inline text  diff_id:diff_XXX_yyy  (inside "out" strings)
        let mut rest2 = line;
        while let Some(pos) = rest2.find("diff_id:diff_") {
            let after = &rest2[pos + 8..]; // keep "diff_"
            let end = after.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '-').unwrap_or(after.len());
            let id = &after[..end];
            if !id.is_empty() { ids.insert(id.to_string()); }
            rest2 = &rest2[pos + 13..];
        }
    }
    Some(ids)
}

/// Retrieve a brief summary of lines recently touched on this file in this session.
/// Only includes diffs that are still live in the session (not orphaned by a revert).
fn get_recent_diff_summary(session_id: &str, resolved_path: &Path) -> Option<String> {
    let diffs_dir = crate::sessions::diffs_dir();
    let entries = fs::read_dir(diffs_dir).ok()?;
    let path_str = resolved_path.to_string_lossy().to_string();
    // None → couldn't read session → include all diffs (safe fallback)
    let active_ids = get_active_diff_ids_in_session(session_id);

    let mut touched_lines = Vec::new();
    for entry in entries.flatten() {
        if !entry.path().extension().map_or(false, |e| e == "json") {
            continue;
        }
        if let Ok(content) = fs::read_to_string(entry.path()) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                let diff_id = val.get("diff_id").and_then(|s| s.as_str()).unwrap_or("");
                // Skip diffs that are no longer referenced in the (possibly truncated) session
                if let Some(ref ids) = active_ids {
                    if !diff_id.is_empty() && !ids.contains(diff_id) {
                        continue;
                    }
                }
                if val.get("session_id").and_then(|s| s.as_str()) == Some(session_id)
                    && val.get("file_path").and_then(|s| s.as_str()) == Some(&path_str)
                {
                    if let Some(lines) = val.get("lines").and_then(|l| l.as_array()) {
                        for l in lines {
                            if let Some(num) = l.get("old_num").and_then(|n| n.as_u64()) {
                                touched_lines.push(num as usize);
                            }
                            if let Some(num) = l.get("new_num").and_then(|n| n.as_u64()) {
                                touched_lines.push(num as usize);
                            }
                        }
                    }
                }
            }
        }
    }

    if touched_lines.is_empty() {
        None
    } else {
        touched_lines.sort_unstable();
        touched_lines.dedup();
        let min = touched_lines.first().unwrap();
        let max = touched_lines.last().unwrap();
        Some(format!("Lines {}-{} were modified earlier in this session", min, max))
    }
}

/// Format lines with 1-based line numbers: `14 | def foo():`
pub fn format_numbered_lines(lines: &[String], start_1based: usize, end_1based: usize) -> String {
    let mut out = String::new();
    let s = start_1based.max(1);
    let e = end_1based.min(lines.len());
    let width = format!("{}", e).len().max(2);
    for idx in s..=e {
        let line_text = &lines[idx - 1];
        out.push_str(&format!("{:>width$} | {}\n", idx, line_text, width = width));
    }
    out
}

/// Search for a snippet in file lines: exact match first, then fuzzy token overlap
fn search_in_lines(lines: &[String], query: &str) -> Option<(usize, bool)> {
    let q_trimmed = query.trim();
    if q_trimmed.is_empty() {
        return None;
    }

    // 1. Exact substring match in any line
    for (i, line) in lines.iter().enumerate() {
        if line.contains(q_trimmed) {
            return Some((i + 1, true));
        }
    }

    // 2. Case-insensitive substring match
    let q_lower = q_trimmed.to_lowercase();
    for (i, line) in lines.iter().enumerate() {
        if line.to_lowercase().contains(&q_lower) {
            return Some((i + 1, true));
        }
    }

    // 3. Fuzzy search by token overlap
    let q_tokens: Vec<&str> = q_trimmed.split_whitespace().collect();
    if q_tokens.is_empty() {
        return None;
    }

    let mut best_idx = None;
    let mut best_score = 0;

    for (i, line) in lines.iter().enumerate() {
        let line_lower = line.to_lowercase();
        let mut score = 0;
        for token in &q_tokens {
            if line_lower.contains(&token.to_lowercase()) {
                score += 1;
            }
        }
        if score > best_score {
            best_score = score;
            best_idx = Some(i + 1);
        }
    }

    if best_score > 0 {
        best_idx.map(|idx| (idx, false))
    } else {
        None
    }
}

/// Extract clean code block from LLM reply (between ``` or after marker)
fn extract_code_block(text: &str) -> String {
    let t = text.trim();
    if let Some(start_idx) = t.find("```") {
        let after_fence = &t[start_idx + 3..];
        let content_start = if let Some(newline_idx) = after_fence.find('\n') {
            newline_idx + 1
        } else {
            0
        };
        let code_portion = &after_fence[content_start..];
        if let Some(end_fence) = code_portion.find("```") {
            let mut s = code_portion[..end_fence].trim_end().to_string();
            if s.ends_with("DONE") {
                s = s[..s.len() - 4].trim_end().to_string();
            }
            return s;
        } else {
            let mut s = code_portion.trim_end().to_string();
            if s.ends_with("DONE") {
                s = s[..s.len() - 4].trim_end().to_string();
            }
            return s;
        }
    }

    let mut body = if let Some(pos) = t.find("FULL_CONTENT:") {
        t[pos + 13..].trim()
    } else if let Some(pos) = t.find("CONTENT:") {
        t[pos + 8..].trim()
    } else {
        t
    };

    if let Some(b) = body.strip_suffix("DONE") {
        body = b.trim();
    }
    body.to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditBlock {
    pub start: usize,
    pub end: usize,
    pub code: String,
}

/// Parse one or more `EDIT_RANGE: <start>-<end>` blocks from LLM output.
/// Enables comprehensive One-Shot multi-location edits in a single turn.
pub fn parse_all_edit_blocks(text: &str) -> Vec<EditBlock> {
    let mut blocks = Vec::new();
    let markers = ["EDIT_RANGE:", "RANGE:", "LINES:"];
    let up = text.to_uppercase();

    let mut marker_matches = Vec::new();
    let mut search_idx = 0;
    while search_idx < text.len() {
        let mut earliest: Option<(usize, &'static str)> = None;
        for marker in &markers {
            if let Some(rel_pos) = up[search_idx..].find(marker) {
                let abs_pos = search_idx + rel_pos;
                // Guard: ensure "RANGE:" was NOT preceded by "REQUEST_" (inspection command, not edit!)
                if *marker == "RANGE:" && abs_pos >= 8 && up[abs_pos - 8..abs_pos].ends_with("REQUEST_") {
                    continue;
                }
                match earliest {
                    Some((min_pos, _)) if abs_pos < min_pos => {
                        earliest = Some((abs_pos, marker));
                    }
                    None => {
                        earliest = Some((abs_pos, marker));
                    }
                    _ => {}
                }
            }
        }
        if let Some((pos, m)) = earliest {
            marker_matches.push((pos, m));
            search_idx = pos + m.len();
        } else {
            break;
        }
    }

    if marker_matches.is_empty() {
        return Vec::new();
    }

    for i in 0..marker_matches.len() {
        let (pos, marker) = marker_matches[i];
        let next_pos = if i + 1 < marker_matches.len() {
            marker_matches[i + 1].0
        } else {
            text.len()
        };
        let region = &text[pos + marker.len()..next_pos];
        let first_line = region.lines().next().unwrap_or("").trim();
        let normalized = first_line.replace("to", "-").replace("..", "-");
        let mut parts = normalized.split('-');
        let range_opt = if let (Some(s), Some(e)) = (parts.next(), parts.next()) {
            let start_parsed = s.trim().trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>();
            let end_clean = e.trim().split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_ascii_digit());
            let end_parsed = end_clean.parse::<usize>();
            match (start_parsed, end_parsed) {
                (Ok(st), Ok(en)) if st <= en => Some((st, en)),
                _ => None,
            }
        } else if let Ok(single) = first_line.trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>() {
            Some((single, single))
        } else {
            None
        };

        if let Some((start, end)) = range_opt {
            let code = extract_code_block(region);
            let code_trim = code.trim();
            if !code_trim.is_empty() && !code_trim.starts_with("REQUEST_RANGE:") && !code_trim.starts_with("SEARCH:") {
                blocks.push(EditBlock {
                    start,
                    end,
                    code,
                });
            }
        }
    }

    blocks
}

/// Parse `EDIT_RANGE: 12-45` or `RANGE: 12-45` from LLM output
#[allow(dead_code)]
fn parse_range(text: &str) -> Option<(usize, usize)> {
    let up = text.to_uppercase();
    for marker in &["EDIT_RANGE:", "RANGE:", "LINES:"] {
        if let Some(pos) = up.find(marker) {
            // Guard: ensure "RANGE:" was NOT preceded by "REQUEST_" (inspection command, not edit!)
            if *marker == "RANGE:" && pos >= 8 && up[pos - 8..pos].ends_with("REQUEST_") {
                continue;
            }
            let after = text[pos + marker.len()..].trim();
            let first_line = after.lines().next().unwrap_or("").trim();
            let normalized = first_line.replace("to", "-").replace("..", "-");
            let mut parts = normalized.split('-');
            if let (Some(s), Some(e)) = (parts.next(), parts.next()) {
                let start_parsed = s.trim().trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>();
                let end_clean = e.trim().split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_ascii_digit());
                let end_parsed = end_clean.parse::<usize>();
                if let (Ok(start), Ok(end)) = (start_parsed, end_parsed) {
                    if start <= end {
                        return Some((start, end));
                    }
                }
            } else if let Ok(single) = first_line.trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>() {
                return Some((single, single));
            }
        }
    }
    None
}

/// Determines if a code block contains actual executable code (not purely comments or docstrings).
pub fn contains_executable_code(code: &str) -> bool {
    let mut in_triple_double = false;
    let mut in_triple_single = false;
    let mut executable_lines = 0;

    for line in code.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        let mut quote_check = trimmed;
        while let Some(idx) = quote_check.find("\"\"\"") {
            in_triple_double = !in_triple_double;
            quote_check = &quote_check[idx + 3..];
        }
        quote_check = trimmed;
        while let Some(idx) = quote_check.find("'''") {
            in_triple_single = !in_triple_single;
            quote_check = &quote_check[idx + 3..];
        }

        if in_triple_double || in_triple_single {
            continue;
        }
        if trimmed.starts_with("\"\"\"") || trimmed.ends_with("\"\"\"") || trimmed.starts_with("'''") || trimmed.ends_with("'''") {
            continue;
        }

        if !trimmed.is_empty() {
            executable_lines += 1;
        }
    }

    executable_lines > 0
}

pub fn is_docstring_only_request(req: &str) -> bool {
    let lower = req.to_lowercase();
    lower.contains("docstring")
        || lower.contains("comment")
        || lower.contains("کامنت")
        || lower.contains("توضیحات")
        || lower.contains("مستندات")
}

/// Auto-verify code changes after file edit (0 tokens - fast local check).
/// Checks compilation or syntax without burning tokens. Returns Err(concise_error) if failed.
pub async fn verify_code_integrity(file_path: &Path, project_dir: Option<&Path>) -> Result<(), String> {
    let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let parent = file_path.parent().unwrap_or(Path::new("."));

    // Rust check
    let has_cargo = parent.join("Cargo.toml").is_file() 
        || project_dir.map_or(false, |d| d.join("Cargo.toml").is_file());
    if has_cargo && ext == "rs" {
        let work_dir = if parent.join("Cargo.toml").is_file() {
            parent
        } else {
            project_dir.unwrap()
        };
        let mut cmd = tokio::process::Command::new("cargo");
        cmd.arg("check")
            .arg("--message-format=short")
            .current_dir(work_dir);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let output = cmd.output().await;
        if let Ok(out) = output {
            if !out.status.success() {
                let err_str = String::from_utf8_lossy(&out.stderr);
                let first_err: String = err_str.lines()
                    .filter(|l| l.contains("error:") || l.contains("error["))
                    .take(3)
                    .collect::<Vec<&str>>()
                    .join("\n");
                let concise = if !first_err.is_empty() { first_err } else { err_str.chars().take(250).collect() };
                return Err(format!("cargo check failed:\n{}", concise));
            }
        }
    } else if ext == "py" {
        let mut cmd = tokio::process::Command::new("python3");
        cmd.args(&["-m", "py_compile"]).arg(file_path);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let output = cmd.output().await;
        if let Ok(out) = output {
            let err_str = String::from_utf8_lossy(&out.stderr);
            let out_str = String::from_utf8_lossy(&out.stdout);
            let combined = format!("{}\n{}", err_str, out_str);
            // Ignore environment missing python / Microsoft store stub / not recognized
            if combined.contains("Python was not found")
                || combined.contains("Microsoft Store")
                || combined.contains("App execution aliases")
                || combined.contains("is not recognized")
                || out.status.code() == Some(9009)
            {
                return Ok(());
            }
            if !out.status.success() {
                let concise: String = err_str.lines().take(4).collect::<Vec<&str>>().join("\n");
                return Err(format!("Python syntax error:\n{}", concise));
            }
        }
    } else if ext == "sh" {
        let mut cmd = tokio::process::Command::new("bash");
        cmd.arg("-n").arg(file_path);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        let output = cmd.output().await;
        if let Ok(out) = output {
            if !out.status.success() {
                let err_str = String::from_utf8_lossy(&out.stderr);
                let concise: String = err_str.lines().take(3).collect::<Vec<&str>>().join("\n");
                return Err(format!("Shell syntax error:\n{}", concise));
            }
        }
    } else if ext == "json" {
        if let Ok(content) = fs::read_to_string(file_path) {
            if let Err(e) = serde_json::from_str::<serde_json::Value>(&content) {
                return Err(format!("JSON syntax error: {}", e));
            }
        }
    }

    Ok(())
}

/// Extract specific literal values (IP addresses, ports, bare numbers ≥4 digits)
/// from the user's request so we can verify they were actually written to the file.
fn extract_literal_values(user_request: &str) -> Vec<String> {
    let mut vals: Vec<String> = Vec::new();
    let chars: Vec<char> = user_request.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < n && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ':') {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            // IP-like (e.g. "127.0.0.1" or "127.0.0.1:12334")
            if token.contains('.') && token.len() >= 7 {
                vals.push(token);
                continue;
            }
            // Standalone port-like number (4-5 digits)
            if token.len() >= 4 && token.len() <= 5 && token.chars().all(|c| c.is_ascii_digit()) {
                if !vals.iter().any(|v| v.contains(&token)) {
                    vals.push(token);
                }
            }
            continue;
        }
        i += 1;
    }
    vals
}

/// Run the Expert Code Editor.
///
/// Features:
/// 1. Windowing: For files > 200 lines, provides search & range requests (max 200 lines per window).
/// 2. Isolated History: The substeps interaction is kept in a local Vec and discarded upon completion.
/// 3. Format-Agnostic: Works on any text/code file format.
/// 4. Direct Execution: Calls `perform_professional_edit` directly in Rust, producing valid diffs and snapshots.
/// 5. Multi-Block One-Shot: Supports applying multiple EDIT_RANGE blocks simultaneously in one turn.
/// 6. Smart Loop/Stall Detection: Proactively halts repetitive loops and stalled states without arbitrary step cutoffs.
pub async fn run_expert_edit<F, C>(
    client: &Client,
    file_path: &str,
    user_request: &str,
    session_id: &str,
    llm_cfg: (String, String, String, String),
    network_retries: usize,
    active_project: Option<(&str, &str)>,
    mut emit: F,
    cancel: &C,
) -> Result<String, String>
where
    F: FnMut(serde_json::Value),
    C: Fn() -> bool + Send + Sync,
{
    if cancel() {
        return Err("Operation cancelled by user".to_string());
    }
    let (_pid, url, auth, model) = llm_cfg.clone();
    let mut target_file_path = file_path.to_string();
    if let Some((_, proj_path)) = active_project {
        let p = std::path::Path::new(&target_file_path);
        if !p.is_absolute() && !target_file_path.contains(':') {
            target_file_path = format!("{}/{}", proj_path.trim_end_matches(['/', '\\']), target_file_path.trim_start_matches(['/', '\\']));
        }
    }
    let mut resolved = crate::tools::resolve_target_path(&target_file_path);
    if resolved.is_dir() || target_file_path.ends_with('/') || target_file_path.ends_with('\\') {
        let mut resolved_file = crate::projects::infer_explicit_filename_in_dir(&target_file_path, user_request);
        if resolved_file.is_none() {
            if let Some(llm_name) = crate::decision::ask_llm_filename(&client, user_request, &target_file_path, llm_cfg.clone()).await {
                resolved_file = Some(if target_file_path == "." || target_file_path.is_empty() { llm_name } else { format!("{}/{}", target_file_path.trim_end_matches(['/', '\\']), llm_name) });
            }
        }
        target_file_path = resolved_file.unwrap_or_else(|| crate::projects::infer_target_file_in_dir(&target_file_path, user_request));
        resolved = crate::tools::resolve_target_path(&target_file_path);
    }
    let net_retries = network_retries.clamp(1, 3);

    // Tamper protection: DECIA.md is a protected project memory file
    if crate::projects::is_rules_file(&resolved) {
        let lower_req = user_request.to_lowercase();
        if !lower_req.contains("rule") && !user_request.contains("قوانین") && !lower_req.contains("decia.md") {
            return Err("Protected configuration: DECIA.md is a protected project memory file and cannot be modified automatically by general coding tasks. Please explicitly specify modifying project memory or use Project's Mind to update it.".to_string());
        }
    }


    if !resolved.exists() {
        // File does not exist yet -> Ask LLM to generate initial content in 1 step
        let sys_prompt = crate::sessions::chat_system_text();
        let mut user_prompt = crate::projects::build_project_context_prefix(active_project);
        if !user_prompt.is_empty() {
            user_prompt.push_str("\n\n");
        }
        if let Some((_, proj_path)) = active_project {
            if let Some(syms) = crate::indexer::get_relevant_symbols_snippet(Path::new(proj_path), user_request, 4) {
                user_prompt.push_str(&format!("[Relevant Codebase Symbols (Symbol Map)]:\n{}\n\n", syms));
            }
        }
        user_prompt.push_str(&format!("Create file: '{}'\nRequest: {}\n\nOutput ONLY the complete code inside a markdown code block (```). Do not include any explanations.", target_file_path, user_request));
        let messages = vec![
            json!({"role": "system", "content": sys_prompt}),
            json!({"role": "user", "content": user_prompt}),
        ];
        let exp_toks = crate::storage::read_settings().response_max_tokens();
        let reply = call_expert_llm(client, &url, &auth, &model, &messages, exp_toks, &mut emit, net_retries, cancel).await?;
        let code = extract_code_block(&reply);
        let (out, _diff) = crate::tools::perform_professional_edit(&target_file_path, "", &code, session_id)?;
        return Ok(out);
    }

    let file_content = fs::read_to_string(&resolved)
        .map_err(|e| format!("cannot read file '{}': {}", resolved.display(), e))?;
    let initial_file_content = file_content.clone();
    let mut file_lines: Vec<String> = file_content.lines().map(|s| s.to_string()).collect();
    let mut total_lines = file_lines.len();

    let sys_prompt = crate::sessions::chat_system_text();
    let mut initial_user_msg = crate::projects::build_project_context_prefix(active_project);
    if !initial_user_msg.is_empty() {
        initial_user_msg.push_str("\n\n");
    }
    if let Some((_, proj_path)) = active_project {
        if let Some(syms) = crate::indexer::get_relevant_symbols_snippet(Path::new(proj_path), user_request, 4) {
            initial_user_msg.push_str(&format!("[Relevant Codebase Symbols (Symbol Map)]:\n{}\n\n", syms));
        }
    }

    // Build initial prompt
    let recent_diff_note = get_recent_diff_summary(session_id, &resolved)
        .unwrap_or_else(|| "None yet in this session".to_string());

    if total_lines <= 1000 {
        let numbered = format_numbered_lines(&file_lines, 1, total_lines.max(1));
        initial_user_msg.push_str(&format!(
            "FILE: '{}' (Total lines: {})\nUSER REQUEST: {}\n\nCURRENT FILE CONTENT:\n{}\n\nApply the change surgically using one or more EDIT_RANGE: <start_line>-<end_line> blocks with replacement code in ```.\nCRITICAL RULES:\n1. COMPLETE ONE-SHOT: If multiple places in the file need to change (e.g. config/imports at the top AND usage logic in main()), provide ALL required EDIT_RANGE blocks in this single response so the file is completely updated and functional immediately.\n2. FUNCTIONAL LOGIC: Wire all variables and logic directly into executable functions.\n3. Conclude with DONE.",
            file_path, total_lines, user_request, numbered
        ));
    } else {
        initial_user_msg.push_str(&format!(
            "FILE: '{}' (Total lines: {})\nRECENT MODIFICATIONS IN THIS SESSION: {}\nUSER REQUEST: {}\n\nThis is a very large file (>1000 lines). To inspect code, reply with:\nSEARCH: <code snippet or keyword>\nor\nREQUEST_RANGE: <start_line>-<end_line> (max 200 lines)\n\nWhen ready to edit, reply surgically with EDIT_RANGE: <start>-<end> modifying executable logic and DONE.",
            file_path, total_lines, recent_diff_note, user_request
        ));
    };

    // Isolated substep history (discarded upon return)
    let mut substep_history: Vec<serde_json::Value> = vec![
        json!({"role": "system", "content": sys_prompt}),
        json!({"role": "user", "content": initial_user_msg}),
    ];

    // Values the user explicitly mentioned that must end up in the file
    let required_values = extract_literal_values(user_request);

    let mut substep_count = 0;
    let mut seen_fingerprints: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut consecutive_no_ops = 0usize;
    let mut last_syntax_err: Option<String> = None;
    let mut err_repeat_count = 0usize;
    let mut missing_val_retries = 0usize;
    let mut consecutive_empty_edits = 0usize;

    // Safety ceiling: prevent any theoretical infinite hang, but loop detector halts stalled loops early
    let safety_ceiling = 100;

    while substep_count < safety_ceiling {
        if cancel() {
            return Err("Operation cancelled by user".to_string());
        }
        substep_count += 1;
        emit(json!({
            "ev": "expert_step",
            "step": substep_count
        }));

        let exp_toks = crate::storage::read_settings().response_max_tokens();
        let reply = call_expert_llm(client, &url, &auth, &model, &substep_history, exp_toks, &mut emit, net_retries, cancel).await?;
        substep_history.push(json!({"role": "assistant", "content": reply.clone()}));

        let reply_trim = reply.trim();
        if reply_trim.is_empty() {
            consecutive_empty_edits += 1;
            if consecutive_empty_edits >= 2 {
                emit(json!({
                    "ev": "expert_loop_detected",
                    "reason": "empty_responses",
                    "step": substep_count,
                    "note": "Loop detector: Consecutive empty replies received. Halting."
                }));
                break;
            }
            continue;
        } else {
            consecutive_empty_edits = 0;
        }

        // Loop Detector: Detect identical repeat replies from LLM
        let norm_reply: String = reply.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<&str>>()
            .join("\n");
        let reply_hash = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            norm_reply.hash(&mut h);
            h.finish()
        };
        if !norm_reply.is_empty() && !seen_fingerprints.insert(reply_hash) {
            emit(json!({
                "ev": "expert_loop_detected",
                "reason": "identical_reply",
                "step": substep_count,
                "note": "Loop detector: Identical response repeated by LLM. Halting to preserve token budget."
            }));
            break;
        }

        let up = reply.to_uppercase();

        // 1. Check if LLM requested REQUEST_RANGE (inspection)
        if let Some(pos) = up.find("REQUEST_RANGE:") {
            let rest = reply[pos + 14..].lines().next().unwrap_or("").trim();
            let mut parts = rest.split('-');
            let s_opt = parts.next().and_then(|s| s.trim().trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok());
            let e_opt = parts.next().and_then(|e| e.trim().trim_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok());

            if let (Some(s_raw), Some(e_raw)) = (s_opt, e_opt) {
                let s = s_raw.clamp(1, total_lines.max(1));
                let e = e_raw.clamp(s, (s + 200).min(total_lines.max(1)));
                let numbered = format_numbered_lines(&file_lines, s, e);
                let response_msg = format!(
                    "[Showing lines {} to {}]:\n{}\nNow provide EDIT_RANGE: <start>-<end> with code in ```, or another REQUEST_RANGE / SEARCH.",
                    s, e, numbered
                );
                substep_history.push(json!({"role": "user", "content": response_msg}));
                continue;
            }
        }

        // 2. Check if LLM requested SEARCH (inspection)
        if let Some(pos) = up.find("SEARCH:") {
            let query = reply[pos + 7..].lines().next().unwrap_or("").trim();
            let search_res = search_in_lines(&file_lines, query);
            let response_msg = match search_res {
                Some((line_idx, exact)) => {
                    let s = line_idx.saturating_sub(60).max(1);
                    let e = (line_idx + 60).min(total_lines);
                    let numbered = format_numbered_lines(&file_lines, s, e);
                    format!(
                        "[{} at line {}. Showing lines {} to {}]:\n{}\nNow provide EDIT_RANGE: <start>-<end> with code in ```, or another SEARCH / REQUEST_RANGE.",
                        if exact { "Match found" } else { "Exact text not found. Nearest match found" },
                        line_idx, s, e, numbered
                    )
                }
                None => {
                    format!(
                        "[Query '{}' not found in file (Total lines: {})]. Please try another SEARCH query or use REQUEST_RANGE: <start>-<end>.",
                        query, total_lines
                    )
                }
            };
            substep_history.push(json!({"role": "user", "content": response_msg}));
            continue;
        }

        // 3. Check if LLM specified one or more EDIT_RANGE blocks
        let blocks = parse_all_edit_blocks(&reply);
        if !blocks.is_empty() {
            let mut sorted_blocks = blocks.clone();
            // Sort descending by start line so modifying higher line numbers first doesn't shift lower line indices
            sorted_blocks.sort_by(|a, b| b.start.cmp(&a.start));

            let pre_edit_content = file_lines.join("\n");
            for block in &sorted_blocks {
                let s_idx = block.start.clamp(1, file_lines.len().max(1));
                let e_idx = block.end.clamp(s_idx, file_lines.len().max(1));
                let repl_lines: Vec<String> = if block.code.trim().is_empty() {
                    Vec::new()
                } else {
                    block.code.lines().map(|s| s.to_string()).collect()
                };
                let replace_end = if file_lines.is_empty() { 0 } else { e_idx.min(file_lines.len()) };
                let replace_start = if file_lines.is_empty() { 0 } else { (s_idx - 1).min(replace_end) };
                file_lines.splice(replace_start..replace_end, repl_lines);
            }
            total_lines = file_lines.len();
            let new_full_content = file_lines.join("\n");

            // Check if file content actually changed
            let content_changed = pre_edit_content != new_full_content;
            if !content_changed {
                consecutive_no_ops += 1;
                if consecutive_no_ops >= 2 {
                    emit(json!({
                        "ev": "expert_loop_detected",
                        "reason": "no_op_stall",
                        "step": substep_count,
                        "note": "Loop detector: edits produced zero file difference across consecutive turns. Halting."
                    }));
                    break;
                }
            } else {
                consecutive_no_ops = 0;
            }

            let (out, _diff) = crate::tools::perform_professional_edit(file_path, "", &new_full_content, session_id)?;

            if let Err(verr) = verify_code_integrity(&resolved, active_project.map(|(_, p)| Path::new(p))).await {
                emit(json!({"ev": "expert_substep", "status": "healing", "note": format!("Compiler verification: {}", verr)}));
                if let Some(prev_err) = &last_syntax_err {
                    if prev_err == &verr {
                        err_repeat_count += 1;
                        if err_repeat_count >= 2 {
                            emit(json!({
                                "ev": "expert_loop_detected",
                                "reason": "unresolved_syntax_error",
                                "step": substep_count,
                                "note": "Loop detector: Identical compiler error repeated. Halting loop to protect token budget."
                            }));
                            break;
                        }
                    } else {
                        err_repeat_count = 0;
                        last_syntax_err = Some(verr.clone());
                    }
                } else {
                    last_syntax_err = Some(verr.clone());
                }
                substep_history.push(json!({
                    "role": "user",
                    "content": format!("Code was edited, but compiler/syntax verification failed with:\n{}\nPlease fix this error specifically in your next EDIT_RANGE.", verr)
                }));
                continue;
            }

            // Syntax check passed! Reset error counter
            last_syntax_err = None;
            err_repeat_count = 0;

            let has_done = reply.to_uppercase().contains("DONE") || !blocks.is_empty();

            if has_done && !required_values.is_empty() {
                let file_content_now = file_lines.join("\n");
                let missing: Vec<&String> = required_values.iter()
                    .filter(|v| !file_content_now.contains(v.as_str()))
                    .collect();
                if !missing.is_empty() {
                    if missing_val_retries == 0 {
                        missing_val_retries += 1;
                        emit(json!({"ev": "expert_substep", "status": "goal_check", "note": format!("Value(s) {:?} from user request not found in file. Prompting.", missing)}));
                        substep_history.push(json!({
                            "role": "user",
                            "content": format!("Goal check: Value(s) {:?} specified in request were not written to the file. Please provide EDIT_RANGE to add them, then reply with DONE.", missing)
                        }));
                        continue;
                    }
                }
            }

            if substep_count > 1 {
                if let Ok(final_content) = fs::read_to_string(&resolved) {
                    if let Some(cum_summary) = crate::tools::record_expert_cumulative_diff(file_path, &initial_file_content, &final_content, session_id) {
                        return Ok(cum_summary);
                    }
                }
            }
            return Ok(out);
        }

        // 4. Check if LLM requested full file content replacement
        if up.contains("FULL_CONTENT:") || (total_lines <= 1000 && !up.contains("SEARCH:") && !up.contains("REQUEST_RANGE:") && (reply.contains("```") || reply.contains("print(") || reply.contains("input(") || reply.contains("def ") || reply.contains("import "))) {
            let code = extract_code_block(&reply);
            if !code.is_empty() {
                let (out, _diff) = crate::tools::perform_professional_edit(file_path, "", &code, session_id)?;
                if let Err(verr) = verify_code_integrity(&resolved, active_project.map(|(_, p)| Path::new(p))).await {
                    emit(json!({"ev": "expert_substep", "status": "healing", "note": format!("Compiler verification: {}", verr)}));
                    if let Some(prev_err) = &last_syntax_err {
                        if prev_err == &verr {
                            err_repeat_count += 1;
                            if err_repeat_count >= 2 {
                                emit(json!({
                                    "ev": "expert_loop_detected",
                                    "reason": "unresolved_syntax_error",
                                    "step": substep_count,
                                    "note": "Loop detector: Identical compiler error repeated. Halting loop."
                                }));
                                break;
                            }
                        } else {
                            err_repeat_count = 0;
                            last_syntax_err = Some(verr.clone());
                        }
                    } else {
                        last_syntax_err = Some(verr.clone());
                    }
                    substep_history.push(json!({"role": "user", "content": format!("Code was edited, but compiler/syntax verification failed with:\n{}\nPlease fix this error specifically.", verr)}));
                    continue;
                }
                if substep_count > 1 {
                    if let Ok(final_content) = fs::read_to_string(&resolved) {
                        if let Some(cum_summary) = crate::tools::record_expert_cumulative_diff(file_path, &initial_file_content, &final_content, session_id) {
                            return Ok(cum_summary);
                        }
                    }
                }
                return Ok(out);
            }
        }

        // Prompt LLM to specify clear edit or search command
        let reminder = format!(
            "[Step {}] Please provide your edits using EDIT_RANGE: <start>-<end> with code in ``` (you can provide multiple EDIT_RANGE blocks in one reply), or search using SEARCH: <snippet> or REQUEST_RANGE: <start>-<end>.",
            substep_count
        );
        substep_history.push(json!({"role": "user", "content": reminder}));
    }

    // If loop halted, check if file was modified from initial
    if let Ok(final_content) = fs::read_to_string(&resolved) {
        if initial_file_content != final_content {
            if let Some(cum_summary) = crate::tools::record_expert_cumulative_diff(file_path, &initial_file_content, &final_content, session_id) {
                return Ok(cum_summary);
            }
        }
    }

    // Try last assistant code block if available
    for msg in substep_history.iter().rev() {
        if msg.get("role").and_then(|r| r.as_str()) == Some("assistant") {
            if let Some(text) = msg.get("content").and_then(|c| c.as_str()) {
                let code = extract_code_block(text);
                if !code.is_empty() && code != text {
                    let (out, _diff) = crate::tools::perform_professional_edit(file_path, "", &code, session_id)?;
                    return Ok(out);
                }
            }
        }
    }

    Err(format!("Expert Editor halted at step {} without finalizing the edit", substep_count))
}
