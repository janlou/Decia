pub mod rewire;
pub mod llm;
pub mod planning;
pub use rewire::*;
pub use llm::*;
pub use planning::*;

use std::fs;
use reqwest::Client;
use crate::tools::{ToolSpec, strip_articles};
use crate::storage::home_dir;
use crate::preclear::{parse_llm_fix, sought_name, name_similarity, strip_container_words};
use crate::providers::OR_REF;
pub async fn decide_once(
    client: &Client,
    eng: &DecisionEngine,
    state: &serde_json::Value,
    questions: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let settings = crate::storage::read_settings();
    let max_retries = settings.model_provider_retries();
    let delay_secs = settings.model_provider_delay_secs();
    let is_chat = eng.url.contains("chat/completions");
    let is_respan = eng.model.contains("respan") || eng.model.contains("span-");
    let is_openrouter_dec = eng.url.contains("openrouter.ai");

    let state_val = if is_openrouter_dec && !is_chat {
        if let Some(content) = state.get("content").and_then(|c| c.as_str()) {
            serde_json::Value::String(content.to_string())
        } else if state.is_object() {
            serde_json::Value::String(serde_json::to_string(state).unwrap_or_default())
        } else {
            state.clone()
        }
    } else {
        state.clone()
    };

    let (actual_questions, respan_mapping) = if is_respan && !is_chat {
        let mut noul_q = serde_json::Map::new();
        let mut map: Vec<(String, Vec<String>)> = Vec::new();
        if let Some(q_obj) = questions.as_object() {
            for (q_name, q_val) in q_obj {
                let q_type = q_val.get("type").and_then(|t| t.as_str()).unwrap_or("");
                if q_type == "choice" {
                    let instr = q_val.get("instructions").and_then(|i| i.as_str()).unwrap_or("");
                    let mut cand_keys = Vec::new();
                    if let Some(criteria) = q_val.get("criteria").and_then(|c| c.as_object()) {
                        for (c_key, c_val) in criteria {
                            let c_desc = c_val.as_str().unwrap_or("");
                            let sub_name = format!("{}__{}", q_name, c_key);
                            noul_q.insert(sub_name, serde_json::json!({
                                "type": "noul",
                                "instructions": format!("{}. Is the answer '{}' ({})?", instr, c_key, c_desc)
                            }));
                            cand_keys.push(c_key.clone());
                        }
                    }
                    map.push((q_name.clone(), cand_keys));
                } else {
                    noul_q.insert(q_name.clone(), q_val.clone());
                }
            }
        }
        (serde_json::Value::Object(noul_q), map)
    } else {
        (questions.clone(), Vec::new())
    };

    let body = if is_chat {
        let prompt = format!(
            "Classification task: Based on this state:\n{}\n\nAnswer these questions:\n{}\n\nRespond strictly with a JSON object in this format:\n{{\"answers\": {{\"<question_name>\": {{\"choice\": \"<chosen_key>\"}}}}}}\nDo NOT include markdown formatting or extra text.",
            state, questions
        );
        let classifier_sys = "You are a precise JSON classifier. Answer the given questions using ONLY the criteria provided. Output strictly valid JSON matching {\"answers\": {\"<question_name>\": {\"choice\": \"<chosen_key>\"}}} with no markdown or extra prose.";
        serde_json::json!({
            "model": eng.model,
            "messages": [
                {"role": "system", "content": classifier_sys},
                {"role": "user", "content": prompt}
            ],
            "temperature": 0.0
        })
    } else {
        serde_json::json!({"model": eng.model, "state": state_val, "questions": actual_questions})
    };
    let mut attempt = 0;
    let mut last_err = String::new();

    while attempt < max_retries {
        let fut = client
            .post(&eng.url)
            .header("Authorization", eng.auth.clone())
            .header("Content-Type", "application/json")
            .header("HTTP-Referer", "https://decia-agent.app")
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia")
            .header("X-OpenRouter-Categories", "personal-agent")
            .json(&body)
            .send();

        match tokio::time::timeout(std::time::Duration::from_secs(20), fut).await {
            Ok(Ok(r)) if r.status().is_success() => {
                let mut parsed: serde_json::Value = r.json().await.map_err(|e| format!("parse: {}", e))?;
                if is_chat {
                    if let Some(content) = parsed.get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|m| m.get("message"))
                        .and_then(|msg| msg.get("content"))
                        .and_then(|cnt| cnt.as_str())
                    {
                        let cleaned = content.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
                        if let Ok(nested) = serde_json::from_str::<serde_json::Value>(cleaned) {
                            return Ok(nested);
                        }
                        if let Some(s) = cleaned.find('{') {
                            if let Some(e) = cleaned.rfind('}') {
                                if e > s {
                                    if let Ok(nested) = serde_json::from_str::<serde_json::Value>(&cleaned[s..=e]) {
                                        return Ok(nested);
                                    }
                                }
                            }
                        }
                    }
                }
                if !respan_mapping.is_empty() {
                    if let Some(answers) = parsed.get_mut("answers").and_then(|a| a.as_object_mut()) {
                        for (q_name, cand_keys) in respan_mapping {
                            let mut best_cand = String::new();
                            let mut best_score = -1.0f64;
                            for c_key in cand_keys {
                                let sub_name = format!("{}__{}", q_name, c_key);
                                if let Some(ans_obj) = answers.get(&sub_name) {
                                    let score = ans_obj.get("noul").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                    if score > best_score {
                                        best_score = score;
                                        best_cand = c_key;
                                    }
                                }
                            }
                            if !best_cand.is_empty() {
                                answers.insert(q_name, serde_json::json!({"choice": best_cand}));
                            }
                        }
                    }
                }
                return Ok(parsed);
            }
            Ok(Ok(r)) => {
                let status = r.status();
                let st = status.as_u16();
                let err_text = r.text().await.unwrap_or_default();
                if st == 429 || status.is_server_error() {
                    attempt += 1;
                    last_err = format!("HTTP {}: {}", st, err_text);
                    if attempt < max_retries {
                        tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                        continue;
                    }
                }
                return Err(format!("HTTP {}: {}", st, err_text));
            }
            Ok(Err(e)) => {
                attempt += 1;
                last_err = format!("network: {}", e);
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
            }
            Err(_) => {
                attempt += 1;
                last_err = "timeout after 20s".to_string();
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(delay_secs)).await;
                    continue;
                }
            }
        }
    }

    Err(format!("Decision failed after {} attempts: {}", max_retries, last_err))
}

/// Format any verbose HTTP/JSON/network Decision Engine error into a brief user-friendly summary.
pub fn format_decision_error_summary(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "connection error".to_string();
    }
    let clean = if trimmed.contains("HTTP 429") {
        "HTTP 429 Rate Limit"
    } else if let Some(code_pos) = trimmed.find("HTTP ") {
        let rest = &trimmed[code_pos..];
        let code_end = rest.find(|c: char| c == ':' || c == '\n' || c == '{').unwrap_or(rest.len().min(12));
        return rest[..code_end].trim().to_string();
    } else if trimmed.to_lowercase().contains("timeout") || trimmed.contains("timed out") {
        "Request timeout"
    } else if trimmed.to_lowercase().contains("network:") || trimmed.to_lowercase().contains("error sending request") {
        "Network error"
    } else {
        trimmed
    };
    clean.chars().take(80).collect()
}

/// Query active Decision Engine to match high-level tasks to exact tools from catalog.
/// Returns `(matched_tools, engine_error_if_all_failed)`.
async fn match_tools_from_engines_with_error(
    client: &Client,
    engines: &[DecisionEngine],
    sys_prompt: String,
    task_prompt: String,
) -> (Vec<String>, Option<String>) {
    let mut last_err: Option<String> = None;
    for eng in engines {
        let is_chat = eng.url.contains("chat/completions");
        let is_openrouter_dec = (eng.url.contains("alpha/decisions") || eng.url.contains("openrouter.ai")) && !is_chat;
        let body = if is_openrouter_dec {
            serde_json::json!({
                "model": eng.model,
                "state": format!("Task to accomplish: {}", task_prompt.trim()),
                "questions": {
                    "tool__browser_navigate": {
                        "type": "noul",
                        "instructions": "Does this task require opening a website, URL, or localhost in browser automation, web browsing, or browser inspection/testing?"
                    },
                    "tool__run_command": {
                        "type": "noul",
                        "instructions": "Does this task require running shell/terminal commands, CLI tools, starting/stopping servers, or executing scripts?"
                    },
                    "tool__write_file": {
                        "type": "noul",
                        "instructions": "Does this task require creating, generating, or writing a new file?"
                    },
                    "tool__edit_file": {
                        "type": "noul",
                        "instructions": "Does this task require editing or modifying an existing file or code?"
                    },
                    "tool__read_file": {
                        "type": "noul",
                        "instructions": "Does this task require reading, viewing, or inspecting existing file contents?"
                    },
                    "tool__rename_file": {
                        "type": "noul",
                        "instructions": "Does this task require renaming or moving an existing file or directory?"
                    },
                    "tool__copy_file": {
                        "type": "noul",
                        "instructions": "Does this task require copying or duplicating an existing file?"
                    },
                    "tool__list_dir": {
                        "type": "noul",
                        "instructions": "Does this task require listing files or inspecting directory structure?"
                    },
                    "tool__delete_file": {
                        "type": "noul",
                        "instructions": "Does this task require deleting or removing files or directories?"
                    },
                    "tool__web_search": {
                        "type": "noul",
                        "instructions": "Does this task require searching the live internet or web search engine?"
                    }
                }
            })
        } else if is_chat {
            serde_json::json!({
                "model": eng.model,
                "messages": [
                    {"role": "system", "content": &sys_prompt},
                    {"role": "user", "content": &task_prompt}
                ],
                "temperature": 0.0,
                "max_tokens": 1024
            })
        } else {
            serde_json::json!({
                "model": eng.model,
                "prompt": format!("{}\n\n{}", sys_prompt, task_prompt),
                "max_tokens": 1024
            })
        };

        let fut = client.post(&eng.url)
            .header("Authorization", eng.auth.clone())
            .header("Content-Type", "application/json")
            .header("HTTP-Referer", "https://decia-agent.app")
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia")
            .json(&body)
            .send();

        match tokio::time::timeout(std::time::Duration::from_secs(12), fut).await {
            Ok(Ok(resp)) => {
                let status = resp.status();
                if status.is_success() {
                    let body_txt = resp.text().await.unwrap_or_default();
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body_txt) {
                        if is_openrouter_dec {
                            if let Some(answers) = val.get("answers").and_then(|a| a.as_object()) {
                                let mut found = Vec::new();
                                for (k, v) in answers {
                                    if k.starts_with("tool__") {
                                        let tool_name = &k[6..];
                                        let score = v.get("noul").and_then(|n| n.as_f64()).unwrap_or(0.0);
                                        if score >= 0.5 {
                                            found.push(tool_name.to_string());
                                        }
                                    }
                                }
                                if !found.is_empty() {
                                    return (found, None);
                                }
                            }
                        }
                        let text = val.get("choices")
                            .and_then(|c| c.get(0))
                            .and_then(|c0| c0.get("message"))
                            .and_then(|m| m.get("content"))
                            .and_then(|cnt| cnt.as_str())
                            .unwrap_or("");
                        let cleaned = text.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
                        if let Ok(arr) = serde_json::from_str::<Vec<String>>(cleaned) {
                            if !arr.is_empty() {
                                return (arr.into_iter().map(|t| {
                                    let tl = t.trim().to_lowercase();
                                    if tl == "no_matching_tool" || tl == "no_tool_matched" || tl == "run_command_fallback" {
                                        "no_matching_tool".to_string()
                                    } else if tl == "exec_command" || tl == "run_command" {
                                        "run_terminal_command".to_string()
                                    } else {
                                        t
                                    }
                                }).collect(), None);
                            }
                        }
                        let mut found = Vec::new();
                        for tool in ["no_matching_tool", "run_terminal_command", "run_command_fallback", "run_command", "exec_command", "web_search", "web_fetch", "edit_file", "write_file", "read_file", "rename_file", "copy_file", "list_dir", "delete_file", "browser_navigate"] {
                            if cleaned.to_lowercase().contains(tool) {
                                let normalized = if tool == "no_matching_tool" || tool == "run_command_fallback" {
                                    "no_matching_tool".to_string()
                                } else if tool == "run_command" || tool == "exec_command" {
                                    "run_terminal_command".to_string()
                                } else {
                                    tool.to_string()
                                };
                                if !found.contains(&normalized) {
                                    found.push(normalized);
                                }
                            }
                        }
                        if !found.is_empty() {
                            return (found, None);
                        }
                    }
                    // HTTP 2xx parsed cleanly even if empty
                    last_err = None;
                } else {
                    let st = status.as_u16();
                    let err_txt = resp.text().await.unwrap_or_default();
                    last_err = Some(format!("{}: HTTP {}: {}", eng.name, st, err_txt));
                }
            }
            Ok(Err(e)) => {
                last_err = Some(format!("{}: network: {}", eng.name, e));
            }
            Err(_) => {
                last_err = Some(format!("{}: timeout after 12s", eng.name));
            }
        }
    }
    (Vec::new(), last_err)
}

/// Query active Decision Engine to match high-level tasks to exact tools from catalog,
/// also returning an error string if all Decision Engines failed cleanly.
pub async fn identify_tools_for_tasks_with_error(
    client: &Client,
    engines: &[DecisionEngine],
    tasks: &[String],
) -> (Vec<String>, Option<String>) {
    if tasks.is_empty() {
        return (Vec::new(), None);
    }
    let sys_prompt = crate::sessions::decision_system_text();
    let valid_tasks: Vec<String> = tasks.iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    if valid_tasks.is_empty() {
        return (Vec::new(), None);
    }

    // 1. Concurrently query Decision Maker for EACH individual task
    let step_futures = valid_tasks.iter().map(|task| {
        let task_msg = format!("Task to match:\n- {}", task);
        let sys_clone = sys_prompt.clone();
        match_tools_from_engines_with_error(client, engines, sys_clone, task_msg)
    });
    let step_results = futures_util::future::join_all(step_futures).await;

    let mut collected_tools = Vec::new();
    let mut first_err: Option<String> = None;
    for (task_tools, err_opt) in step_results {
        if first_err.is_none() {
            first_err = err_opt;
        }
        for tool in task_tools {
            let normalized = if tool == "exec_command" || tool == "run_command" {
                "run_terminal_command".to_string()
            } else if tool == "run_command_fallback" || tool == "no_tool_matched" {
                "no_matching_tool".to_string()
            } else {
                tool
            };
            if !collected_tools.contains(&normalized) {
                collected_tools.push(normalized);
            }
        }
    }

    // 2. Also query full task list if multiple tasks exist and per-step match had gaps
    if valid_tasks.len() > 1 && collected_tools.len() < valid_tasks.len() {
        let tasks_str = valid_tasks.iter().map(|t| format!("- {}", t)).collect::<Vec<_>>().join("\n");
        let combined_msg = format!("Tasks to match:\n{}", tasks_str);
        let (combined_tools, comb_err) = match_tools_from_engines_with_error(client, engines, sys_prompt.clone(), combined_msg).await;
        if first_err.is_none() {
            first_err = comb_err;
        }
        for tool in combined_tools {
            let normalized = if tool == "exec_command" || tool == "run_command" {
                "run_terminal_command".to_string()
            } else if tool == "run_command_fallback" || tool == "no_tool_matched" {
                "no_matching_tool".to_string()
            } else {
                tool
            };
            if !collected_tools.contains(&normalized) {
                collected_tools.push(normalized);
            }
        }
    }

    // If no tools were matched and Decision Maker errored, surface the error without masking it as no_matching_tool
    let reported_err = if collected_tools.is_empty() { first_err } else { None };

    // 3. Complementary Tool Expansion based purely on model selections (zero keyword matching):
    let mut expanded_tools = collected_tools;

    // a. web_search or browser navigation naturally needs web_fetch to inspect page contents
    if expanded_tools.iter().any(|t| t == "web_search" || t.starts_with("browser_")) && !expanded_tools.contains(&"web_fetch".to_string()) {
        expanded_tools.push("web_fetch".to_string());
    }

    // b. Directory listing (list_dir) naturally pairs with file inspection (read_file)
    if expanded_tools.iter().any(|t| t == "list_dir") && !expanded_tools.contains(&"read_file".to_string()) {
        expanded_tools.push("read_file".to_string());
    }

    // c. File modifications pair with directory listing (to inspect state) and terminal execution companion
    if expanded_tools.iter().any(|t| matches!(t.as_str(), "rename_file" | "copy_file" | "write_file" | "edit_file" | "delete_file")) {
        if !expanded_tools.contains(&"list_dir".to_string()) {
            expanded_tools.push("list_dir".to_string());
        }
        if !expanded_tools.contains(&"run_terminal_command".to_string()) && !expanded_tools.contains(&"no_matching_tool".to_string()) {
            expanded_tools.push("run_terminal_command".to_string());
        }
    }

    // d. Fallback when Decision Maker selected no tools: universal terminal fallback with guidance
    if expanded_tools.is_empty() {
        expanded_tools.push("no_matching_tool".to_string());
    }

    // Deduplicate once more preserving order
    let mut final_tools = Vec::new();
    for t in expanded_tools {
        if !final_tools.contains(&t) {
            final_tools.push(t);
        }
    }

    (final_tools, reported_err)
}

/// Evaluates each individual task step concurrently so each step receives its optimal tool
/// without the decision engine being overwhelmed or selecting only a single tool for the entire workflow.
pub async fn identify_tools_for_tasks(
    client: &Client,
    engines: &[DecisionEngine],
    tasks: &[String],
) -> Vec<String> {
    identify_tools_for_tasks_with_error(client, engines, tasks).await.0
}

pub fn extract_choice(v: &serde_json::Value, key: &str) -> Option<String> {
    let a = v.get("answers").and_then(|x| x.get(key))?;
    if let Some(c) = a.get("choice").and_then(serde_json::Value::as_str) {
        return Some(c.trim().to_lowercase());
    }
    if let Some(obj) = a.as_object() {
        for (k, val) in obj {
            if k == "type" || k == "probabilities" || k == "confidence" || k == "legend" {
                continue;
            }
            if let Some(s) = val.as_str() {
                return Some(s.trim().to_lowercase());
            }
        }
    }
    None
}

pub async fn decide_and_resolve(
    client: &Client,
    eng: Option<&DecisionEngine>,
    state: &serde_json::Value,
    spec: &ToolSpec,
    message: &str,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    attempt: u32,
    fix: &Option<String>,
    base_out: &mut Option<String>,
    ctx_items: &[String],
    focus: &str,
    project_dir: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let nudge = state
        .get("tool_result")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|s| {
            " IMPORTANT: the previous attempt (state.tool_result) was judged INVALID. Re-examine the request and choose the CORRECT target/value this time — including semantic variables such as CURRENT_DIR when the user says 'پوشه فعلی'/'current folder'."
                .to_string()
                    + " Previous attempt: "
                    + s
        })
        .unwrap_or_default();
    let with_nudge = |base: &str, extra: &str| -> String {
        if extra.is_empty() { base.to_string() } else { format!("{} {}", base, extra) }
    };
    let mut questions = serde_json::Map::new();
    let has_target = spec.args.iter().any(|a| a.kind == "target");
    if has_target {
        questions.insert(
            "target_var".to_string(),
            serde_json::json!({
                "type": "choice",
                "instructions": with_nudge("Look at the user's message in state.content and decide which semantic variable represents the TARGET of the requested operation (a location such as a directory or file). state.recent holds the last conversation turns — use it when the message refers to previous results. Choose NONE only when no variable fits — the exact literal text from the message is checked in a separate question.", &nudge),
                "criteria": target_var_criteria(),
            }),
        );
        questions.insert(
            "target_lit".to_string(),
            serde_json::json!({
                "type": "choice",
                "instructions": with_nudge("Look at the user's message in state.content. Choose the fragment that IS the target itself (the file or folder name/path written by the user). If the user refers to previous results with words like 'these', 'those', 'from these', 'from those', 'that same one', 'the listed ones', pick the matching CTX: candidate from the previous listing in state.recent. Politeness words, greetings (like 'hello'), feelings, and ordinary conversational words are NEVER targets — they merely happen to be words. Choose NONE when no fragment and no CTX: candidate is clearly the target.", &nudge),
                "criteria": target_lit_criteria(message, ctx_items),
            }),
        );
    }
    for a in spec.args.iter().filter(|a| a.kind == "value" && !a.empty_key.is_empty()) {
        questions.insert(
            a.name.to_string(),
            serde_json::json!({
                "type": "choice",
                "instructions": with_nudge(a.instructions, &nudge),
                "criteria": value_lit_criteria(message, a.empty_key, a.empty_desc),
            }),
        );
    }

    let mut picks: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if questions.is_empty() {
        notes.insert(format!("stage2_skipped_r{}", attempt), serde_json::json!("no target/value questions for this tool — nothing to re-decide"));
    } else {
        let q_val = serde_json::Value::Object(questions.clone());
        let mut need_llm_fallback = eng.is_none();
        if let Some(eng) = eng {
            match decide_once(client, eng, state, &q_val).await {
                Ok(d) => {
                    notes.insert(format!("stage2_raw_r{}", attempt), d.clone());
                    for key in questions.keys() {
                        if let Some(ans) = extract_choice(&d, key) {
                            if let Some(k) = match_criteria(&questions[key]["criteria"], &ans) {
                                picks.insert(key.to_string(), serde_json::json!(k));
                            }
                        }
                    }
                }
                Err(e) => {
                    notes.insert(format!("stage2_{}_r{}", eng.name, attempt), serde_json::json!(e));
                    notes.insert("_decision_fallback_err".to_string(), serde_json::json!(format!("{}: {}", eng.name, e)));
                    need_llm_fallback = true;
                }
            }
        }
        if need_llm_fallback {
            let s = crate::storage::read_settings();
            if let Some(llm_eng) = crate::providers::llm_as_decision_engine(&s) {
                if let Ok(d) = decide_once(client, &llm_eng, state, &q_val).await {
                    notes.insert(format!("stage2_llm_fallback_r{}", attempt), d.clone());
                    for key in questions.keys() {
                        if let Some(ans) = extract_choice(&d, key) {
                            if let Some(k) = match_criteria(&questions[key]["criteria"], &ans) {
                                picks.insert(key.to_string(), serde_json::json!(k));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut resolved: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    if has_target {
        let target_lit = picks.get("target_lit").and_then(serde_json::Value::as_str).unwrap_or("NONE");
        let target_var = picks.get("target_var").and_then(serde_json::Value::as_str).unwrap_or("NONE");
        let mut path_val = String::new();
        let mut lit_ok = false;
        let creation_tool = matches!(spec.name, "create_file" | "mkdir" | "write_file");
        if let Some(lit) = target_lit.strip_prefix("LIT:") {
            let mut cand = strip_articles(lit);
            if !cand.is_empty() && fs::metadata(&cand).is_err() {
                let np = normalize_path(&cand);
                if !np.is_empty() && fs::metadata(&np).is_ok() { cand = np; }
            }
            if !cand.is_empty() && (fs::metadata(&cand).is_ok() || creation_tool) {
                path_val = cand;
                lit_ok = true;
            }
        }
        if lit_ok && !path_val.is_empty() {
            let is_rel = !path_val.starts_with('/') && !path_val.starts_with('\\') && !path_val.contains(':');
            if is_rel {
                let explicit_base = find_explicit_dir_in_message(message, &path_val);
                let base = if let Some(eb) = explicit_base {
                    eb
                } else if let Some(proj) = project_dir.filter(|x| !x.trim().is_empty()) {
                    proj.to_string()
                } else if target_var != "NONE" {
                    resolve_var(target_var, focus, project_dir)
                } else {
                    String::new()
                };
                if !base.is_empty() {
                    *base_out = Some(base.clone());
                    path_val = format!("{}/{}", base.trim_end_matches(['/', '\\']), path_val.trim_start_matches(['/', '\\']));
                }
            }
        }
        if spec.name == "create_file" {
            let leaf = std::path::Path::new(&path_val).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !leaf.contains('.') {
                let ml = message.to_lowercase();
                if ml.contains("تکست") || ml.contains("text") || ml.contains(".txt") || ml.contains("txt") {
                    path_val.push_str(".txt");
                }
            }
        }
        if !lit_ok {
            if let Some(ctxp) = target_lit.strip_prefix("CTX:") {
                if fs::metadata(ctxp).is_ok() {
                    path_val = ctxp.to_string();
                    lit_ok = true;
                    notes.insert("hist_ctx_target".to_string(), serde_json::json!(ctxp));
                }
            }
        }
        if !lit_ok {
            if let Some(lit) = target_lit.strip_prefix("LIT:") {
                let cand = strip_articles(lit.trim());
                let cands: Vec<String> = {
                    let bare = strip_container_words(&cand);
                    if !bare.is_empty() && bare != cand { vec![cand, bare] } else { vec![cand] }
                };
                let msg_lower = message.to_lowercase();
                let lit_lower = lit.to_lowercase();
                let wants_folder = msg_lower.contains("پوشه")
                    || msg_lower.contains("فولدر")
                    || msg_lower.contains("دایرکتوری")
                    || msg_lower.contains("folder")
                    || msg_lower.contains("dir")
                    || lit_lower.contains("پوشه")
                    || lit_lower.contains("فولدر")
                    || matches!(spec.name, "list_files" | "read_folder_text");
                let wants_file = !wants_folder && (
                    msg_lower.contains("فایل")
                    || msg_lower.contains("file")
                    || lit_lower.contains("فایل")
                    || matches!(spec.name, "read_file" | "read_file_text")
                );

                for cand in cands.iter().filter(|c| !c.trim().is_empty()) {
                    let mut best: Option<(f64, &String)> = None;
                    for p in ctx_items.iter() {
                        let is_dir = fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false);
                        if wants_folder && !is_dir {
                            continue;
                        }
                        if wants_file && is_dir {
                            continue;
                        }
                        let nm = std::path::Path::new(p)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if nm.is_empty() { continue; }
                        let sc = name_similarity(cand.trim(), &nm);
                        if best.map(|(b, _)| sc > b).unwrap_or(true) {
                            best = Some((sc, p));
                        }
                    }
                    if let Some((sc, p)) = best {
                        let min_thresh = if cand.chars().count() <= 4 { 0.65 } else { 0.50 };
                        if sc >= min_thresh && fs::metadata(p).is_ok() {
                            path_val = p.clone();
                            lit_ok = true;
                            notes.insert("ctx_repair".to_string(), serde_json::json!(format!(
                                "LIT '{}' failed disk-exists; repaired to previous-listing item '{}' (sound similarity {:.0}%)",
                                cand.trim(), p, sc * 100.0
                            )));
                            break;
                        }
                    }
                }
            }
        }
        if !lit_ok && target_var != "NONE" {
            if target_var == "HOME_SUBDIR" {
                if eng.is_some() {
                    if let Some(h) = home_dir() {
                        let lit_plain = target_lit.strip_prefix("LIT:").unwrap_or(target_lit);
                        let mut scored: Vec<(f64, String)> = fs::read_dir(&h)
                            .map(|entries| {
                                entries.flatten()
                                    .filter(|e| e.path().is_dir())
                                    .map(|e| e.file_name().to_string_lossy().into_owned())
                                    .map(|n| (name_similarity(lit_plain, &n), n))
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
                        let mut subs = serde_json::Map::new();
                        subs.insert("NONE".to_string(), serde_json::json!("No subfolder matches — abort"));
                        for (sc, n) in scored.iter().take(12) {
                            subs.insert(n.clone(), serde_json::json!(format!(
                                "A real subfolder of the home directory{}: {}{}",
                                if n.starts_with('.') { " (HIDDEN, dot-prefixed)" } else { "" },
                                n,
                                if *sc >= 0.45 { format!(" — its name sounds {:.0}% like the user's phrase '{}'", sc * 100.0, lit_plain) } else { String::new() }
                            )));
                        }
                        let q3 = serde_json::json!({
                            "subdir": {
                                "type": "choice",
                                "instructions": "The user's target is a subfolder inside the home directory. These are its ACTUAL subfolders — HIDDEN ones are included when the user indicated the folder is hidden or dot-prefixed. A candidate whose SOUND-similarity score is high (the user may have garbled or romanized the name, e.g. 'openclaw' ≈ '.openclaw') IS the one the user means — pick it decisively. Choose NONE only when nothing plausible fits.",
                                "criteria": subs
                            }
                        });
                        match decide_once(client, eng.unwrap(), state, &q3).await {
                            Ok(d) => {
                                notes.insert("stage3".to_string(), serde_json::json!(d));
                                if let Some(ans) = extract_choice(&d, "subdir") {
                                    if ans != "none" {
                                        path_val = format!("{}/{}", h.trim_end_matches(['/', '\\']), ans);
                                    }
                                }
                            }
                            Err(e) => {
                                notes.insert("stage3".to_string(), serde_json::json!(e));
                            }
                        }
                    }
                }
            } else if target_var == "PROJECT_DIR" {
                if let Some(proj) = project_dir.filter(|x| !x.trim().is_empty()) {
                    path_val = proj.to_string();
                } else {
                    path_val = resolve_var(target_var, focus, project_dir);
                }
            } else {
                let v = resolve_var(target_var, focus, project_dir);
                if !v.is_empty() { path_val = v; }
            }
        }
        if path_val.is_empty() && !focus.is_empty() {
            let ml = message.to_lowercase().replace('\u{200c}', "");
            let pronoun_in = ["داخلش", "داخلشو", "توش", "توشو", "درونش", "درونشو", "same one", "inside it", "in it", "that item", "همون", "همونو", "اون", "اونو", "اینو", "محتویاتش", "محتویاتشو"]
                .iter().any(|w| ml.contains(w));
            let fname = std::path::Path::new(focus)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let named = sought_name(message)
                .map(|s| name_similarity(&strip_container_words(&s), &fname) >= 0.45)
                .unwrap_or(false);
            if pronoun_in || named {
                path_val = focus.to_string();
                notes.insert("focus_fallback".to_string(), serde_json::json!(format!(
                    "all layers failed; the message {} the session focus → target = '{}'",
                    if named { "names" } else { "denotes" }, focus
                )));
            }
        }
        if let Some(dir_tool) = ["list_files", "read_folder_text", "search_files"]
            .iter().find(|t| **t == spec.name)
        {
            if fs::metadata(&path_val).map(|m| m.is_file()).unwrap_or(false) {
                let parent = std::path::Path::new(&path_val)
                    .parent()
                    .map(|p| p.display().to_string())
                    .filter(|p| !p.is_empty() && fs::metadata(p).is_ok());
                if let Some(pr) = parent {
                    notes.insert("focus_file_parent".to_string(), serde_json::json!(format!(
                        "{} needs a directory; the focus '{}' is a file — container '{}' used",
                        dir_tool, path_val, pr
                    )));
                    if path_val == focus || target_var == "SESSION_FOCUS" {
                        path_val = pr;
                    }
                }
            }
        }
        *base_out = std::path::Path::new(&path_val)
            .parent()
            .map(|p| p.display().to_string())
            .filter(|p| !p.is_empty() && fs::metadata(p).is_ok());
        let path_already_resolved = path_val.starts_with('/')
            || path_val.starts_with('\\')
            || path_val.contains(':')
            || ((path_val.contains('/') || path_val.contains('\\')) && fs::metadata(&path_val).is_ok());
        if spec.dir_pick && !path_val.is_empty() && !path_already_resolved {
            if let Some(eng) = eng {
                let mut dirs = serde_json::Map::new();
                dirs.insert("NO_DIR".to_string(), serde_json::json!("The target fragment alone is the complete path — no folder prefix"));
                for l in literal_menu(message) {
                    let lc = l.to_lowercase();
                    let tc = path_val.to_lowercase();
                    if lc == tc || (lc.contains(&tc) && tc.chars().count() > 2) {
                        continue;
                    }
                    if target_var == "PROJECT_DIR" {
                        let forbidden = ["پروژه", "پروژه گلوبال", "project", "global", "global project", "پوشه پروژه", "پوشه", "active project"];
                        if forbidden.iter().any(|&f| lc == f) {
                            continue;
                        }
                    }
                    dirs.insert(format!("DIRP:{}", l), serde_json::json!(format!("Prefix the target with this folder fragment: {}", l)));
                }
                let q3 = serde_json::json!({
                    "dir_pick": {
                        "type": "choice",
                        "instructions": "In state.content the user names a target file (already identified) and possibly a FOLDER where that target lives (e.g. 'in folder X create f.txt' means X/f.txt). Which fragment is that folder? Choose NO_DIR if none applies.",
                        "criteria": dirs
                    }
                });
                match decide_once(client, eng, state, &q3).await {
                    Ok(d) => {
                        notes.insert("stage3_raw".to_string(), d.clone());
                        if let Some(ans) = extract_choice(&d, "dir_pick") {
                            if let Some(dir) = ans.strip_prefix("dirp:") {
                                let dirv = strip_articles(dir.trim());
                                if !dirv.is_empty() {
                                    let pv = path_val.clone();
                                    let pv_is_file = fs::metadata(&pv).map(|m| m.is_file()).unwrap_or(false);
                                    let pv_bare = !pv.contains('/') && !pv.contains('\\') && !pv.contains(':');
                                    let mut base_dir = if pv_bare && !pv_is_file {
                                        if target_var != "NONE" {
                                            let v = resolve_var(target_var, focus, project_dir);
                                            if v.is_empty() { home_dir().unwrap_or_default() } else { v.trim_end_matches(['/', '\\']).to_string() }
                                        } else {
                                            home_dir().unwrap_or_default()
                                        }
                                    } else if pv_is_file {
                                        std::path::Path::new(&pv).parent().map(|x| x.display().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| ".".to_string())
                                    } else {
                                        pv.trim_end_matches(['/', '\\']).to_string()
                                    };
                                    if base_dir == "." && target_var != "NONE" && target_var != "HOME_SUBDIR" {
                                        let v = resolve_var(target_var, focus, project_dir);
                                        if !v.is_empty() { base_dir = v.trim_end_matches(['/', '\\']).to_string(); }
                                    }
                                    let leaf = if pv_bare && !pv_is_file {
                                        pv.clone()
                                    } else if pv_is_file {
                                        std::path::Path::new(&pv).file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
                                    } else {
                                        target_lit.strip_prefix("LIT:").map(strip_articles).filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case(&dirv)).unwrap_or_default()
                                    };
                                    let dir_full = if fs::metadata(&dirv).is_ok() {
                                        dirv.clone()
                                    } else if !base_dir.is_empty() && base_dir != "." {
                                        let actual = std::fs::read_dir(&base_dir)
                                            .ok()
                                            .and_then(|rd| {
                                                rd.flatten()
                                                    .filter(|e| e.path().is_dir())
                                                    .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(&dirv))
                                                    .map(|e| e.file_name().to_string_lossy().into_owned())
                                            })
                                            .unwrap_or_else(|| dirv.clone());
                                        format!("{}/{}", base_dir.trim_end_matches(['/','\\']), actual)
                                    } else {
                                        dirv.clone()
                                    };
                                    path_val = if !leaf.is_empty() {
                                        format!("{}/{}", dir_full.trim_end_matches(['/', '\\']), leaf)
                                    } else {
                                        dir_full
                                    };
                                    notes.insert("dir_composed".to_string(), serde_json::json!(path_val.clone()));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        notes.insert("stage3_dir".to_string(), serde_json::json!(e));
                    }
                }
            }
        }
        let mut p = normalize_path(&path_val);
        if let Some(f) = fix {
            notes.insert("located".to_string(), serde_json::json!(format!(
                "target overridden by recovery pick: '{}'", f)));
            p = f.clone();
        }
        let creation = matches!(spec.name, "create_file" | "mkdir" | "write_file");
        if creation && !p.is_empty() && !p.contains('/') && !p.contains('\\') && !p.contains(':') {
            if let Some(proj) = project_dir.filter(|x| !x.trim().is_empty()) {
                let anchored = format!("{}/{}", proj.trim_end_matches(['/', '\\']), p);
                notes.insert("project_anchor".to_string(), serde_json::json!(format!(
                    "bare creation target '{}' anchored to session project folder '{}'", p, anchored)));
                p = anchored;
            } else if let Some(h) = home_dir() {
                let anchored = format!("{}/{}", h.trim_end_matches(['/', '\\']), p);
                notes.insert("home_anchor".to_string(), serde_json::json!(format!(
                    "no location phrase — bare creation target '{}' anchored to the user's home", anchored)));
                p = anchored;
            }
        }
        if fix.is_none() && !creation && !p.is_empty() && !p.contains('/') && !p.contains('\\') && !std::path::Path::new(&p).exists() {
            let hits = locate_file_candidates(&p);
            if hits.len() == 1 {
                notes.insert("located".to_string(), serde_json::json!(format!(
                    "target '{}' resolved mechanically to candidate '{}'", p, hits[0])));
                p = hits[0].clone();
            }
        }
        // Fallback to project directory if not found or empty, or explicitly asked for project
        if let Some(proj) = project_dir.filter(|x| !x.trim().is_empty()) {
            let p_is_file = fs::metadata(&p).map(|m| m.is_file()).unwrap_or(false);
            let msg_wants_proj = message.contains("پروژه") || message.to_lowercase().contains("project");
            if !p_is_file && (p.is_empty() || (msg_wants_proj && (p == "." || p == focus))) {
                // If user did not provide a path or asked for project files
                notes.insert("project_default".to_string(), serde_json::json!(format!(
                    "project target requested/defaulted to session project '{}'", proj)));
                p = proj.to_string();
            } else if !creation && !std::path::Path::new(&p).exists() {
                // User provided a path/name that does not exist: first check if it exists in the project dir
                let leaf = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
                let in_proj = format!("{}/{}", proj.trim_end_matches(['/', '\\']), leaf);
                if std::path::Path::new(&in_proj).exists() {
                    notes.insert("project_fallback".to_string(), serde_json::json!(format!(
                        "target '{}' not found; resolved to candidate in session project '{}'", p, in_proj)));
                    p = in_proj;
                } else if matches!(spec.name, "list_files" | "read_folder_text" | "search_files") {
                    // For folder operations where target was not found, fallback to project dir
                    notes.insert("project_folder_fallback".to_string(), serde_json::json!(format!(
                        "folder target '{}' not found; fallback to session project '{}'", p, proj)));
                    p = proj.to_string();
                }
            }
        }
        if spec.args.iter().any(|a| a.kind == "target" && !a.required) && p.is_empty() {
            p = ".".to_string();
        }
        if matches!(spec.name, "create_file" | "write_file") {
            let p_meta = fs::metadata(&p).ok();
            let is_dir = p_meta.as_ref().map(|m| m.is_dir()).unwrap_or(false)
                || p.ends_with('/') || p.ends_with('\\')
                || p.is_empty()
                || p == "."
                || (project_dir.map_or(false, |pr| p == pr));
            if is_dir {
                let mut resolved_file = crate::projects::infer_explicit_filename_in_dir(&p, message);
                if resolved_file.is_none() {
                    let settings = crate::storage::read_settings();
                    if let Some(llm_cfg) = crate::providers::find_active_llm(&settings) {
                        if let Some(llm_name) = ask_llm_filename(client, message, &p, llm_cfg).await {
                            resolved_file = Some(if p == "." || p.is_empty() {
                                llm_name
                            } else {
                                format!("{}/{}", p.trim_end_matches(['/', '\\']), llm_name)
                            });
                        }
                    }
                }
                let resolved = resolved_file.unwrap_or_else(|| {
                    crate::projects::infer_target_file_in_dir(&p, message)
                });
                notes.insert("file_target_inferred".to_string(), serde_json::json!(format!(
                    "target was container/dir '{}' for {}; resolved file '{}'", p, spec.name, resolved
                )));
                p = resolved;
            } else {
                let leaf = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !leaf.contains('.') {
                    let settings = crate::storage::read_settings();
                    if let Some(llm_cfg) = crate::providers::find_active_llm(&settings) {
                        if let Some(llm_name) = ask_llm_filename(client, message, &p, llm_cfg).await {
                            if let Some(ext) = llm_name.rsplit('.').next() {
                                p = format!("{}.{}", p, ext);
                            }
                        }
                    }
                }
            }
        }
        resolved.insert("path".to_string(), serde_json::json!(p));
    }
    for a in spec.args.iter().filter(|a| a.kind == "value") {
        let ans = picks.get(a.name).and_then(serde_json::Value::as_str).unwrap_or("");
        let val = if ans.is_empty() || ans == a.empty_key || ans == "NONE" {
            String::new()
        } else if let Some(lit) = ans.strip_prefix("LIT:") {
            lit.to_string()
        } else {
            String::new()
        };
        let mut clean_val = val.trim().to_string();
        for pfx in [
            "content=", "text=", "find=", "replace=", "with=",
            "with content ", "with text ", "content: ", "text: ",
            "با متن ", "با محتوای ", "با کد ",
        ] {
            if clean_val.to_lowercase().starts_with(pfx) {
                clean_val = clean_val[pfx.len()..].trim().to_string();
                break;
            }
        }
        if (clean_val.starts_with('"') && clean_val.ends_with('"') && clean_val.len() >= 2)
            || (clean_val.starts_with('\'') && clean_val.ends_with('\'') && clean_val.len() >= 2)
            || (clean_val.starts_with('`') && clean_val.ends_with('`') && clean_val.len() >= 2)
        {
            clean_val = clean_val[1..clean_val.len() - 1].to_string();
        }
        resolved.insert(a.name.to_string(), serde_json::json!(normalize_text(&clean_val)));
    }

    let args: Vec<String> = spec
        .args
        .iter()
        .map(|a| resolved.get(a.name).and_then(serde_json::Value::as_str).unwrap_or("").to_string())
        .collect();
    let missing: Vec<String> = spec
        .args
        .iter()
        .enumerate()
        .filter(|(i, a)| a.required && args[*i].is_empty())
        .map(|(_, a)| a.name.to_string())
        .collect();
    (args, missing)
}

pub async fn ask_llm_filename(
    client: &Client,
    msg: &str,
    base_dir: &str,
    cfg: (String, String, String, String),
) -> Option<String> {
    let (_id, url, auth, model) = cfg;
    let base_sys = crate::sessions::chat_system_text();
    let filename_prompt = format!(
        "File-naming task: The user wants to create/write a code or text file in directory '{}'.\nUser request: {}\n\nDetermine the single best filename with extension for this request (e.g. index.php, main.py, server.js, index.html). Reply with ONLY the filename and its extension, without quotes, markdown, or additional text.",
        base_dir,
        msg.trim()
    );
    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": base_sys},
            {"role": "user", "content": filename_prompt}
        ],
        "temperature": 0.1,
    });
    crate::model_caps::sanitize_payload_for_model(&_id, &model, &mut body);
    let resp = client.post(&url)
        .header("Authorization", auth)
        .header("Content-Type", "application/json")
        .json(&body)
        .send().await.ok()?;
    let val: serde_json::Value = resp.json().await.ok()?;
    let text = val.pointer("/choices/0/message/content").and_then(|v| v.as_str())?;
    let candidate = text.trim().lines().next().unwrap_or("").trim().trim_matches(|c| c == '`' || c == '"' || c == '\'' || c == '*');
    let first_token = candidate.split_whitespace().next().unwrap_or("").trim();
    if first_token.contains('.') && !first_token.ends_with('.') && !first_token.starts_with('.') {
        Some(first_token.to_string())
    } else {
        None
    }
}

pub async fn ask_llm_recovery(
    client: &Client,
    msg: &str,
    action: &str,
    args: &[String],
    observation: &str,
    cfg: (String, String, String, String),
    tool_hint: Option<&str>,
    disk_facts: Option<&str>,
) -> Option<Vec<String>> {
    let (_id, url, auth, model) = cfg;
    let th = tool_hint.unwrap_or(action);
    let is_cmd = th == "exec_command";
    let (sys_content, prompt) = if is_cmd {
        (
            "Brief recovery parameter verifier for terminal commands (<50 words). A command failed during execution. Analyze the error and original user request. If a concrete alternative command exists (e.g. 'python3' or 'py' instead of 'python', 'pip3', missing flag, or alternative syntax), reply DIRECT_FIXED_ARGS: [\"corrected command line\"]. If the command cannot be fixed or clarification is needed, reply WRONG: <concise reason>.",
            format!(
                "Agent attempted tool 'exec_command'.\nUSER REQUEST: {}\nFAILED COMMAND: {:?}\nOUTPUT/ERROR:\n{}\nReply ONLY one of: CORRECT | WRONG: <reason> | DIRECT_FIXED_ARGS: [\"exact corrected command\"]",
                msg.trim(),
                args,
                observation.chars().take(280).collect::<String>()
            )
        )
    } else {
        let disk_line = match disk_facts {
            Some(f) if !f.trim().is_empty() => format!("\nREAL names found on disk near the target: {}", f),
            _ => "\nDisk search found NOTHING matching the user's words near the target.".to_string(),
        };
        (
            "Brief recovery parameter verifier (<50 words). The user may refer to files/folders in any language (Persian, romanized, misspelled). Real names on disk are authoritative: a wrong spelling may only be corrected INTO a real disk name (including its hidden '.'-prefixed form). If nothing on disk matches, reply 'WRONG: no candidate on disk'. When fixing, return DIRECT_FIXED_ARGS as a JSON array for the SAME tool.",
            format!(
                "Agent uses tool '{th}'.\nUSER said: {msg}\nDECISION: TOOL={action} ARGS={args:?} → RESULT: {snap}{disk}\nReply ONLY one of: CORRECT | WRONG: <reason> | WRONG: no candidate on disk | DIRECT_FIXED_ARGS: [\"exact real name\"]\nRule: fixed value MUST be an EXISTING name from the disk list. The user's words may be a garbled/romanized rendering of a real name — compare by SOUND, not letters (e.g. a Persian phrase for 'open claw' ≈ '.openclaw'); leading-dot hidden forms count. NEVER invent a name that is not on disk.",
                th = th, msg = msg.trim(), action = action, args = args,
                snap = observation.chars().take(180).collect::<String>(),
                disk = disk_line
            )
        )
    };
    let base_sys = crate::sessions::chat_system_text();
    let recovery_prompt = format!("Smart recovery check:\n{}\n\n{}", sys_content, prompt);
    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role":"system","content": base_sys},
            {"role":"user","content": recovery_prompt}
        ],
        "max_tokens": 4096,
        "temperature": 0.15,
    });
    crate::model_caps::sanitize_payload_for_model(&_id, &model, &mut body);
    match client.post(&url)
        .header("Content-Type","application/json")
        .header("Authorization", auth)
        .header("HTTP-Referer", OR_REF)
        .header("X-OpenRouter-Title", "Decia")
        .header("X-Title", "Decia")
        .json(&body)
        .timeout(std::time::Duration::from_secs(60))
        .send().await {
        Ok(r) => {
            if !r.status().is_success() { return None; }
            let t = r.text().await.unwrap_or_default();
            if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&t) {
                let content = obj.get("choices").and_then(|c| c.as_array()).and_then(|arr| arr.first()).and_then(|ch| ch.get("message")).and_then(|m| m.get("content")).and_then(|c| c.as_str()).unwrap_or("");
                let cleaned = clean_llm_response(content);
                return parse_llm_fix(cleaned.trim());
            }
            None
        }
        Err(_) => None,
    }
}

pub fn is_plausible_action(act: &str) -> bool {
    let lower = act.trim().to_lowercase();
    if lower.is_empty() { return false; }
    lower.starts_with("run_terminal_command")
        || lower.starts_with("run_command")
        || lower.starts_with("run_command_fallback")
        || lower.starts_with("exec_command")
        || lower.starts_with("suggest_rule")
        || lower.starts_with("suggest rule")
        || lower.starts_with("create file")
        || lower.starts_with("create_file")
        || lower.starts_with("write file")
        || lower.starts_with("write_file")
        || lower.starts_with("edit file")
        || lower.starts_with("edit_file")
        || lower.starts_with("read file")
        || lower.starts_with("read_file")
        || lower.starts_with("delete file")
        || lower.starts_with("delete_file")
        || lower.starts_with("list files")
        || lower.starts_with("list_files")
        || lower.starts_with("list directory")
        || lower.starts_with("list_directory")
        || lower.starts_with("list folder")
        || lower.starts_with("list_folder")
        || lower.starts_with("read folder")
        || lower.starts_with("read_folder")
        || lower.starts_with("inspect")
        || lower.starts_with("check")
        || lower.starts_with("scan")
        || lower.starts_with("open file")
        || lower.starts_with("open_file")
        || lower.starts_with("copy file")
        || lower.starts_with("copy_file")
        || lower.starts_with("rename file")
        || lower.starts_with("rename_file")
        || lower.starts_with("mcp:")
        || lower.starts_with("manage_automation")
        || lower.starts_with("browser_navigate")
        || lower.starts_with("browser_click")
        || lower.starts_with("browser_type")
        || lower.starts_with("browser_scroll")
        || lower.starts_with("browser_get_logs")
        || lower.starts_with("browser_")
        || lower.starts_with("web_search")
        || lower.starts_with("web_fetch")
        || lower.starts_with("git_status")
        || lower.starts_with("git_commit")
        || lower.starts_with("run ")
        || lower.starts_with("execute ")
        || lower.starts_with("python ")
        || lower.starts_with("python3 ")
        || lower.starts_with("node ")
        || lower.starts_with("bash ")
        || lower.starts_with("cargo ")
        || lower.starts_with("npm ")
        || lower.starts_with("git ")
        || lower.starts_with("wsl ")
        || lower.starts_with("cmd ")
        || lower.starts_with("powershell ")
}

pub fn extract_actions(reply: &str) -> Vec<String> {
    let mut actions = Vec::new();
    let mut in_actions = false;
    for line in reply.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() { continue; }
        let clean = trimmed.trim_matches(|c: char| c == ':' || c == '*' || c == '#' || c == '`' || c == ' ' || c == '\t');
        let up = clean.to_ascii_uppercase();
        let up_raw = trimmed.to_ascii_uppercase();
        if up.starts_with("ACTIONS:") || up == "ACTIONS" || up.starts_with("STEPS:") || up == "STEPS" || up_raw.starts_with("ACTIONS:") || up_raw.starts_with("STEPS:") {
            in_actions = true;
            if let Some(idx) = up_raw.find("ACTIONS:") {
                let rest = trimmed[idx + 8..].trim();
                let clean_rest = rest.trim_start_matches(|c| c == '-' || c == '*' || c == '•' || c == '`' || c == ' ' || c == '\t').trim();
                let clean_rest = clean_rest.trim_matches('`').trim();
                if is_plausible_action(clean_rest) {
                    actions.push(clean_rest.to_string());
                }
            }
            continue;
        }
        if in_actions {
            let is_bullet = trimmed.starts_with('-') || trimmed.starts_with('*') || trimmed.starts_with('•') || trimmed.starts_with('+') || trimmed.starts_with('–');
            if is_bullet {
                let act = trimmed.trim_start_matches(|c| c == '-' || c == '*' || c == '•' || c == '+' || c == '–' || c == ' ' || c == '\t').trim();
                let clean_act = if let Some((prefix, rest)) = act.split_once(':') {
                    let trimmed_prefix = prefix.trim();
                    let trimmed_rest = rest.trim();
                    let clean_rest = strip_all_quotes(trimmed_rest);
                    if trimmed_prefix.is_empty() {
                        clean_rest
                    } else if !clean_rest.is_empty() {
                        format!("{}: {}", trimmed_prefix, clean_rest)
                    } else {
                        trimmed_prefix.to_string()
                    }
                } else {
                    strip_all_quotes(act)
                };
                if is_plausible_action(&clean_act) {
                    actions.push(clean_act);
                } else if !clean_act.is_empty() && !clean_act.ends_with(':') && !clean_act.to_lowercase().starts_with("note") && !clean_act.to_lowercase().starts_with("message:") {
                    actions.push(clean_act);
                }
            } else if let Some(first_dot) = trimmed.find('.') {
                if trimmed[..first_dot].chars().all(|c| c.is_ascii_digit()) {
                    let act = trimmed[first_dot + 1..].trim();
                    let clean_act = if let Some((prefix, rest)) = act.split_once(':') {
                        let trimmed_prefix = prefix.trim();
                        let trimmed_rest = rest.trim();
                        let clean_rest = strip_all_quotes(trimmed_rest);
                        if trimmed_prefix.is_empty() {
                            clean_rest
                        } else if !clean_rest.is_empty() {
                            format!("{}: {}", trimmed_prefix, clean_rest)
                        } else {
                            trimmed_prefix.to_string()
                        }
                    } else {
                        strip_all_quotes(act)
                    };
                    if is_plausible_action(&clean_act) || (!clean_act.is_empty() && !clean_act.ends_with(':') && !clean_act.to_lowercase().starts_with("note") && !clean_act.to_lowercase().starts_with("message:")) {
                        actions.push(clean_act);
                    }
                }
            }
        }
    }
    if actions.is_empty() {
        for line in reply.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('-') || trimmed.starts_with('*') || trimmed.starts_with('•') {
                let act = trimmed.trim_start_matches(|c| c == '-' || c == '*' || c == '•' || c == '`' || c == ' ' || c == '\t').trim();
                let act = act.trim_matches('`').trim();
                if is_plausible_action(act) {
                    actions.push(act.to_string());
                }
            }
        }
    }
    actions
}

/// Universally extracts executable actions and any pre-actions user message from an LLM response.
/// If `ACTIONS:` (or `STEPS:`) is present:
/// 1. Actions below `ACTIONS:` are parsed preserving strict top-to-bottom order.
/// Shared helper to parse MESSAGE:, SUBTASK:, and visible pre-execution prose from lines preceding ACTIONS:,
/// skipping TASKS:/SUBTASKS:/tools_search: planning headers and their bullets.
fn parse_pre_action_metadata(before_lines: &[&str]) -> (Option<String>, Option<String>) {
    let mut clean_msg_lines = Vec::new();
    let mut explicit_message_lines = Vec::new();
    let mut explicit_subtask: Option<String> = None;
    let mut in_tasks_block = false;

    for l in before_lines {
        let tr = l.trim();
        let cl = tr.trim_start_matches(|c| c == '*' || c == '#' || c == '`' || c == '-' || c == '•' || c == '[' || c == ']').trim();
        let up_cl = cl.to_ascii_uppercase();
        if up_cl.starts_with("TASKS:") || up_cl == "TASKS" || up_cl.starts_with("SUBTASKS:") || up_cl == "SUBTASKS" || tr.to_lowercase().starts_with("tools_search:") {
            in_tasks_block = true;
            continue;
        }
        if up_cl.starts_with("MESSAGE:") {
            in_tasks_block = false;
            let stripped = cl[8..].trim().trim_matches(|c| c == '*' || c == '`' || c == '"' || c == '\'').trim();
            if !stripped.is_empty() {
                explicit_message_lines.push(stripped);
            }
        } else if up_cl.starts_with("SUBTASK:") {
            in_tasks_block = false;
            let stripped_subtask = cl[8..].trim().trim_matches(|c| c == '*' || c == '`' || c == '"' || c == '\'').trim();
            if !stripped_subtask.is_empty() && explicit_subtask.is_none() {
                explicit_subtask = Some(stripped_subtask.to_string());
            }
        } else if up_cl.starts_with("FINISH:") || up_cl == "FINISH" || up_cl.starts_with("FINISH ") {
            in_tasks_block = false;
            continue;
        } else if in_tasks_block {
            let is_bullet = tr.starts_with('-') || tr.starts_with('*') || tr.starts_with('•')
                || tr.chars().next().map_or(false, |c| c.is_ascii_digit());
            if is_bullet || tr.is_empty() {
                continue;
            }
            in_tasks_block = false;
            if !tr.starts_with("```") {
                clean_msg_lines.push(tr);
            }
        } else if !tr.is_empty() && !tr.starts_with("```") && !tr.starts_with("tools_search:") {
            clean_msg_lines.push(tr);
        }
    }

    let final_msg = if !explicit_message_lines.is_empty() {
        explicit_message_lines.join("\n").trim().to_string()
    } else {
        clean_msg_lines.join("\n").trim().to_string()
    };
    let clean_final_msg = crate::sessions::strip_finish_tag(&final_msg);
    let pre_message = if clean_final_msg.is_empty() { None } else { Some(clean_final_msg) };
    (pre_message, explicit_subtask)
}

/// 2. Any conversational message preceding `ACTIONS:` is extracted as the pre-execution user message.
pub fn extract_actions_subtask_and_message(reply: &str) -> (Vec<String>, Option<String>, Option<String>) {
    let mut actions = Vec::new();
    let mut pre_message: Option<String> = None;
    let mut explicit_subtask: Option<String> = None;
    let lines: Vec<&str> = reply.lines().collect();
    let mut actions_line_idx: Option<usize> = None;

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let clean = trimmed.trim_matches(|c: char| c == ':' || c == '*' || c == '#' || c == '`' || c == ' ' || c == '\t');
        let up = clean.to_ascii_uppercase();
        let up_raw = trimmed.to_ascii_uppercase();
        if up.starts_with("ACTIONS:") || up == "ACTIONS" || up.starts_with("STEPS:") || up == "STEPS" || up_raw.starts_with("ACTIONS:") || up_raw.starts_with("STEPS:") {
            actions_line_idx = Some(i);
            break;
        }
    }

    if let Some(act_idx) = actions_line_idx {
        let (pm, es) = parse_pre_action_metadata(&lines[..act_idx]);
        pre_message = pm;
        explicit_subtask = es;
        let after_text = lines[act_idx..].join("\n");
        actions = extract_actions(&after_text);
    } else {
        let candidate_actions = extract_actions(reply);
        if !candidate_actions.is_empty() {
            for (i, line) in lines.iter().enumerate() {
                let trimmed = line.trim();
                let is_bullet = trimmed.starts_with('-') || trimmed.starts_with('*') || trimmed.starts_with('•');
                if is_bullet {
                    let act = trimmed.trim_start_matches(|c| c == '-' || c == '*' || c == '•' || c == '`' || c == ' ' || c == '\t').trim().trim_matches('`').trim();
                    if is_plausible_action(act) {
                        actions_line_idx = Some(i);
                        break;
                    }
                }
            }
            if let Some(act_idx) = actions_line_idx {
                let (pm, es) = parse_pre_action_metadata(&lines[..act_idx]);
                pre_message = pm;
                explicit_subtask = es;
            }
            actions = candidate_actions;
        }
    }

    (actions, pre_message, explicit_subtask)
}

pub fn extract_actions_and_message(reply: &str) -> (Vec<String>, Option<String>) {
    let (actions, msg, _) = extract_actions_subtask_and_message(reply);
    (actions, msg)
}

pub fn keywords_extract_rewire(chat_reply: &str) -> (Option<String>, Option<String>) {
    const KWS: [&str; 8] = ["TOOLS_SEARCH:", "COMMAND:", "COMMANDS:", "ACTION:", "ACTIONS:", "TOOL:", "TOOLS:", "MCP:"];
    let lines: Vec<&str> = chat_reply.lines().collect();
    for idx in 0..lines.len() {
        let mut t = lines[idx].trim();
        t = t.trim_start_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        let up = t.to_ascii_uppercase();
        for kw in KWS {
            if !up.starts_with(kw) {
                continue;
            }
            let rest = t[kw.len()..]
                .trim()
                .trim_start_matches(|c| c == '`' || c == '"' || c == '\'' || c == '•' || c == '-' || c == '*' || c == '+')
                .trim();
            if !rest.is_empty() {
                return (Some(rest.to_string()), Some(kw.to_string()));
            }
            let next = if idx + 1 < lines.len() {
                lines[idx + 1..]
                    .iter()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| {
                        l.trim()
                            .trim_start_matches(|c| c == '•' || c == '-' || c == '*' || c == '+' || c == '`' || c == '"' || c == '\'')
                            .trim()
                            .to_string()
                    })
            } else {
                None
            };
            return (next, Some(kw.to_string()));
        }
    }
    (None, None)
}


#[cfg(test)]
mod fallback_tests {
    use super::*;

    #[test]
    fn formats_concise_decision_error_summary() {
        assert_eq!(
            format_decision_error_summary("OpenRouter: HTTP 429: {\"error\":{\"message\":\"Rate limit exceeded\"}}"),
            "HTTP 429 Rate Limit"
        );
        assert_eq!(format_decision_error_summary("timeout after 20s"), "Request timeout");
    }

    #[test]
    fn skips_tasks_bullets_before_actions() {
        let reply = "TASKS:\n- Read index.php\n- Analyze quality\nACTIONS:\n- read_file index.php";
        let (actions, pre_msg, _) = extract_actions_subtask_and_message(reply);
        assert_eq!(actions, vec!["read_file index.php"]);
        assert!(pre_msg.is_none());
    }
}
