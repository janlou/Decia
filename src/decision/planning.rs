use reqwest::Client;
use super::*;
#[allow(dead_code)]
pub fn extract_sibling_creation_targets(msg: &str, primary_path: &str) -> Vec<String> {
    let p = std::path::Path::new(primary_path);
    let parent = p.parent().unwrap_or(std::path::Path::new("."));
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| format!(".{}", e)).unwrap_or_default();
    let primary_leaf = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let primary_stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    let mut out: Vec<String> = Vec::new();
    let tokens: Vec<&str> = msg.split_whitespace().collect();

    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i].trim_matches(|c: char| "،.؛:!؟()[]{}«»\"'`".contains(c));
        let is_and_marker = (t == "و" || t == "and") && i + 1 < tokens.len()
            && matches!(tokens[i+1].trim_matches(|c: char| "،.؛:!؟()[]{}«»\"'`".contains(c)), "بعد" | "سپس" | "then" | "after" | "next");
        let is_marker = matches!(t, "بعد" | "سپس" | "همچنین" | "then" | "next" | "after");

        let target_idx = if is_and_marker {
            i += 2;
            i - 1
        } else if is_marker {
            i += 1;
            i
        } else {
            i += 1;
            continue;
        };

        if target_idx < tokens.len() {
            let cand = tokens[target_idx].trim_matches(|c: char| "،.؛:!؟()[]{}«»\"'`".contains(c));
            if !cand.is_empty()
                && cand != primary_leaf
                && cand != primary_stem
                && !["یکسان", "یک", "رو", "را", "با", "همان", "فرمت", "same", "with", "formats"].contains(&cand)
                && (cand.chars().any(|c| c.is_ascii_alphanumeric()) || cand.contains('.'))
            {
                let with_ext = if !ext.is_empty() && !cand.contains('.') {
                    format!("{}{}", cand, ext)
                } else {
                    cand.to_string()
                };
                let full = parent.join(&with_ext).to_string_lossy().replace('\\', "/");
                if !out.contains(&full) && full != primary_path {
                    out.push(full);
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlanStep {
    pub text: String,
    pub inspect: bool,
}

/// Parse sequential steps from decision model JSON/text answer.
pub fn parse_steps_from_decision(val: &serde_json::Value) -> Option<Vec<PlanStep>> {
    let ans = val.get("answers").and_then(|a| a.get("steps")).or_else(|| val.get("steps"))?;
    if let Some(arr) = ans.as_array() {
        let mut steps = Vec::new();
        for item in arr {
            if let Some(s) = item.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    steps.push(PlanStep { text: trimmed.to_string(), inspect: false });
                }
            } else if let Some(obj) = item.as_object() {
                let text = obj.get("step")
                    .or_else(|| obj.get("action"))
                    .or_else(|| obj.get("text"))
                    .or_else(|| obj.get("cmd"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim();
                let inspect = obj.get("inspect")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if !text.is_empty() {
                    steps.push(PlanStep { text: text.to_string(), inspect });
                }
            }
        }
        if steps.len() > 1 {
            return Some(steps);
        }
    }
    if let Some(s) = ans.as_str().or_else(|| ans.get("choice").and_then(serde_json::Value::as_str)) {
        let s = s.trim();
        if s.starts_with('[') && s.ends_with(']') {
            if let Ok(raw_arr) = serde_json::from_str::<Vec<serde_json::Value>>(s) {
                let mut steps = Vec::new();
                for item in raw_arr {
                    if let Some(st) = item.as_str() {
                        let t = st.trim();
                        if !t.is_empty() {
                            steps.push(PlanStep { text: t.to_string(), inspect: false });
                        }
                    } else if let Some(obj) = item.as_object() {
                        let text = obj.get("step")
                            .or_else(|| obj.get("action"))
                            .or_else(|| obj.get("text"))
                            .or_else(|| obj.get("cmd"))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("")
                            .trim();
                        let inspect = obj.get("inspect")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        if !text.is_empty() {
                            steps.push(PlanStep { text: text.to_string(), inspect });
                        }
                    }
                }
                if steps.len() > 1 {
                    return Some(steps);
                }
            }
        }
        let lines: Vec<PlanStep> = s.lines()
            .map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '*' || c == ')' || c == '،').trim().to_string())
            .filter(|l| !l.is_empty())
            .map(|text| PlanStep { text, inspect: false })
            .collect();
        if lines.len() > 1 {
            return Some(lines);
        }
    }
    None
}

/// Ask the decision model whether the message contains multiple sequential operations.
/// Only runs when the message contains plausible sequencing conjunctions to save calls,
/// and delegates the exact semantic understanding to the AI model instead of brittle regex.
pub async fn decide_steps(
    client: &Client,
    engines: &[DecisionEngine],
    message: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> Vec<PlanStep> {
    let raw = message.trim();
    if raw.is_empty() {
        return Vec::new();
    }

    // Fast-path guard: only ask the AI if there is a realistic likelihood of multiple steps
    let has_conjunction = raw.contains(" و ")
        || raw.contains("بعد")
        || raw.contains("سپس")
        || raw.contains("همچنین")
        || raw.contains("then")
        || raw.contains("after")
        || raw.contains("next")
        || raw.contains('\n');

    if !has_conjunction {
        return vec![PlanStep { text: raw.to_string(), inspect: false }];
    }

    let q = serde_json::json!({
        "steps": {
            "type": "choice",
            "instructions": "Determine if the user's message in state.content requests MULTIPLE SEPARATE SEQUENTIAL ACTIONS. If yes, output an ordered JSON array of step objects: [{\"step\": \"<action>\"}]. Preserve exact commands, filenames, paths verbatim. If only ONE action, choose SINGLE.",
            "criteria": {
                "SINGLE": "Only one action is requested, or not a sequence of operations"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-0001",
        "content": raw
    });

    for eng in engines {
        if cancel() { break; }
        if let Ok(resp) = decide_once(client, eng, &state, &q).await {
            if let Some(steps) = parse_steps_from_decision(&resp) {
                if steps.len() > 1 {
                    return steps;
                }
            }
            break;
        }
    }

    vec![PlanStep { text: raw.to_string(), inspect: false }]
}

/// Shared choice evaluator across Decision Engines with optional Chat LLM fallback.
/// Returns `(chosen_key_if_any, decision_engine_error_if_failed)`.
pub(crate) async fn eval_choice_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    state: &serde_json::Value,
    q: &serde_json::Value,
    key: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (Option<String>, Option<String>) {
    let mut last_dec_err: Option<String> = None;
    let mut succeeded = false;

    for eng in engines {
        if cancel() {
            return (None, last_dec_err);
        }
        match decide_once(client, eng, state, q).await {
            Ok(resp) => {
                succeeded = true;
                let choice = resp
                    .get("answers")
                    .and_then(|a| a.get(key))
                    .and_then(|s| s.get("choice").or(Some(s)))
                    .and_then(serde_json::Value::as_str)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if !choice.is_empty() {
                    return (Some(choice), None);
                }
                break;
            }
            Err(e) => {
                last_dec_err = Some(format!("{}: {}", eng.name, e));
            }
        }
    }

    if !succeeded {
        if let Some(llm_eng) = llm_fallback {
            if !cancel() {
                if let Ok(resp) = decide_once(client, llm_eng, state, q).await {
                    let choice = resp
                        .get("answers")
                        .and_then(|a| a.get(key))
                        .and_then(|s| s.get("choice").or(Some(s)))
                        .and_then(serde_json::Value::as_str)
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default();
                    return (if choice.is_empty() { None } else { Some(choice) }, last_dec_err);
                }
            }
        }
    }

    (None, last_dec_err)
}

/// Fast, lightweight evaluation of step output to decide if remaining steps are redundant.
pub async fn should_skip_remaining_steps_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    goal: &str,
    step_action: &str,
    step_output: &str,
    remaining_steps: &[String],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if remaining_steps.is_empty() || cancel() {
        return (false, None);
    }
    let truncated_out: String = step_output.chars().take(300).collect();
    let q = serde_json::json!({
        "status": {
            "type": "choice",
            "instructions": "Given the user's goal, the completed step and its output, decide if the goal is ALREADY satisfied such that remaining steps are redundant and should be stopped, or if execution must CONTINUE with remaining steps.",
            "criteria": {
                "DONE": "The goal is satisfied or subsequent steps are redundant/not needed",
                "CONTINUE": "Remaining steps are still necessary to achieve the goal"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-EVAL",
        "content": format!("Goal: {}\nCompleted step: {}\nOutput: {}\nRemaining steps: {:?}", goal, step_action, truncated_out, remaining_steps)
    });

    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "status", cancel).await;
    let skip = choice_opt
        .map(|c| c.eq_ignore_ascii_case("DONE") || c.to_lowercase().contains("done"))
        .unwrap_or(false);
    (skip, err_opt)
}

pub async fn should_skip_remaining_steps(
    client: &Client,
    engines: &[DecisionEngine],
    goal: &str,
    step_action: &str,
    step_output: &str,
    remaining_steps: &[String],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> bool {
    should_skip_remaining_steps_with_fallback(client, engines, None, goal, step_action, step_output, remaining_steps, cancel).await.0
}

/// Fast evaluation of whether remaining steps in a multi-step plan should still be executed
/// after an earlier step encounters an error.
pub async fn should_continue_after_failed_step_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    goal: &str,
    failed_step: &str,
    step_error: &str,
    remaining_steps: &[String],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if remaining_steps.is_empty() || cancel() {
        return (false, None);
    }
    let truncated_err: String = step_error.chars().take(300).collect();
    let q = serde_json::json!({
        "status": {
            "type": "choice",
            "instructions": "A step in the plan failed with an error. Given the overall user goal, the failed step, its error, and the remaining planned steps, decide if execution should CONTINUE to execute the remaining steps (for example, starting a service even if stopping an inactive one failed, or independent cleanup/actions), or if execution must STOP because subsequent steps strictly depend on this failed step's success.",
            "criteria": {
                "CONTINUE": "The remaining steps should still be attempted despite this failure",
                "STOP": "Remaining steps cannot or should not run because they strictly depend on this failed step"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-RECOVER-EVAL",
        "content": format!("User Goal: {}\nFailed Step: {}\nError / Output: {}\nRemaining Steps: {:?}", goal, failed_step, truncated_err, remaining_steps)
    });

    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "status", cancel).await;
    let cont = choice_opt
        .map(|c| c.eq_ignore_ascii_case("CONTINUE") || c.to_lowercase().contains("continue"))
        .unwrap_or(false);
    (cont, err_opt)
}

pub async fn should_continue_after_failed_step(
    client: &Client,
    engines: &[DecisionEngine],
    goal: &str,
    failed_step: &str,
    step_error: &str,
    remaining_steps: &[String],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> bool {
    should_continue_after_failed_step_with_fallback(client, engines, None, goal, failed_step, step_error, remaining_steps, cancel).await.0
}

pub async fn is_subtask_completed_by_step_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    subtask_title: &str,
    step_action: &str,
    tool_name: &str,
    args: &[String],
    output: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || cancel() {
        return (false, None);
    }
    let truncated_out: String = output.chars().take(600).collect();
    let truncated_args = if args.len() > 6 {
        &args[..6]
    } else {
        args
    };
    let q = serde_json::json!({
        "status": {
            "type": "choice",
            "instructions": "A step in an agent workflow was executed successfully. Given the current subtask title and the tool execution details (tool name, arguments, output), decide whether this subtask's objective has now been fulfilled / completed, or if further steps are still required to finish this subtask.",
            "criteria": {
                "COMPLETED": "The objective of this subtask has been satisfied / achieved by this step",
                "INCOMPLETE": "The subtask still requires more work or additional steps before it can be considered finished"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-SUBTASK-EVAL",
        "content": format!(
            "Current Subtask: {}\nExecuted Action: {}\nTool: {}\nArguments: {:?}\nOutput: {}",
            subtask_title, step_action, tool_name, truncated_args, truncated_out
        )
    });

    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "status", cancel).await;
    let done = choice_opt
        .map(|c| c.eq_ignore_ascii_case("COMPLETED") || c.to_lowercase().contains("completed"))
        .unwrap_or(false);
    (done, err_opt)
}

pub async fn is_subtask_completed_by_step(
    client: &Client,
    engines: &[DecisionEngine],
    subtask_title: &str,
    step_action: &str,
    tool_name: &str,
    args: &[String],
    output: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> bool {
    is_subtask_completed_by_step_with_fallback(client, engines, None, subtask_title, step_action, tool_name, args, output, cancel).await.0
}

/// Decision Maker Role 1: On a fresh session (before a tool prefix cache exists), quickly classify
/// whether the message needs tools or is pure chat; and when MCP tools are connected, select
/// any relevant `mcp:<name>` tools to append (append-only, never shrinking active session tools).
pub async fn classify_session_start_and_mcp(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    message: &str,
    is_fresh_session: bool,
    mcp_tool_entries: &[(String, String)],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Vec<String>, Option<String>) {
    if engines.is_empty() && llm_fallback.is_none() {
        let all_names: Vec<String> = mcp_tool_entries.iter().map(|(n, _)| n.clone()).collect();
        return (true, all_names, None);
    }

    let mut needs_tools = true;
    let mut err_out: Option<String> = None;

    if is_fresh_session {
        let q = serde_json::json!({
            "route": {
                "type": "choice",
                "instructions": "Classify whether this user message can be answered purely via conversation/knowledge (PURE_CHAT: greetings, general knowledge, conceptual questions) or requires local/web/project tools (NEEDS_TOOLS: reading/editing/creating files, running commands, searching codebase, web search, browsing, git, MCP).",
                "criteria": {
                    "PURE_CHAT": "Pure conversation or question requiring no tools",
                    "NEEDS_TOOLS": "Requires filesystem, terminal, code search, web, browser, git, or MCP tools"
                }
            }
        });
        let state = serde_json::json!({
            "ticket_id": "NX-ROLE1",
            "content": message
        });
        let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "route", cancel).await;
        if err_opt.is_some() {
            err_out = err_opt;
        }
        if let Some(c) = choice_opt {
            if c.eq_ignore_ascii_case("PURE_CHAT") {
                needs_tools = false;
            }
        }
    }

    let mut matched_mcp = Vec::new();
    if needs_tools && !mcp_tool_entries.is_empty() && !cancel() {
        let active_engs = if err_out.is_some() { &[][..] } else { engines };
        let list_str = mcp_tool_entries
            .iter()
            .take(40)
            .map(|(_, desc)| desc.as_str())
            .collect::<Vec<_>>()
            .join("; ");
        let q = serde_json::json!({
            "use_mcp": {
                "type": "choice",
                "instructions": format!("Available MCP tools: [{}]. Does the user's request require calling any of these MCP tools?", list_str),
                "criteria": {
                    "YES": "One or more listed MCP tools are relevant to the user's request",
                    "NO": "Built-in file/terminal/web tools suffice; no MCP tool needed"
                }
            }
        });
        let state = serde_json::json!({
            "ticket_id": "NX-ROLE1-MCP",
            "content": message
        });
        let (choice_opt, e2) = eval_choice_with_fallback(client, active_engs, llm_fallback, &state, &q, "use_mcp", cancel).await;
        if err_out.is_none() {
            err_out = e2.clone();
        }
        if e2.is_some() && choice_opt.is_none() {
            matched_mcp.extend(mcp_tool_entries.iter().take(24).map(|(n, _)| n.clone()));
        } else if choice_opt.map_or(false, |c| c.eq_ignore_ascii_case("YES")) {
            let ml = message.to_lowercase();
            for (name, desc) in mcp_tool_entries {
                let parts: Vec<&str> = name.split(':').collect();
                let srv_hit = parts.get(1).map_or(false, |s| ml.contains(&s.to_lowercase()));
                let tool_hit = parts.last().map_or(false, |t| ml.contains(&t.to_lowercase()));
                if srv_hit || tool_hit || mcp_tool_entries.len() <= 12 || desc.to_lowercase().split_whitespace().any(|w| w.len() > 4 && ml.contains(w)) {
                    matched_mcp.push(name.clone());
                }
            }
            if matched_mcp.is_empty() {
                matched_mcp.extend(mcp_tool_entries.iter().take(16).map(|(n, _)| n.clone()));
            }
        }
    }

    (needs_tools, matched_mcp, err_out)
}

/// Decision Maker Role 2: Lightweight independent risk check for shell/destructive operations.
/// Returns `(is_risky, decision_error_opt)`.
pub async fn assess_command_risk_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    tool_name: &str,
    target_or_cmd: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || cancel() {
        return (false, None);
    }
    let q = serde_json::json!({
        "risk": {
            "type": "choice",
            "instructions": "Assess whether this operation is routine/safe development work (SAFE: reading, building, testing, linting, starting local dev server, normal file edits) or potentially destructive/irreversible (RISKY: recursive deletion outside temp, formatting disks, dropping databases, force-pushing main, killing system processes).",
            "criteria": {
                "SAFE": "Routine development or non-destructive command",
                "RISKY": "Potentially destructive or irreversible system/data operation"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-ROLE2-RISK",
        "content": format!("Tool: {}\nInput: {}", tool_name, target_or_cmd)
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "risk", cancel).await;
    let risky = choice_opt.map_or(false, |c| c.eq_ignore_ascii_case("RISKY"));
    (risky, err_opt)
}

/// Decision Maker Role 3 (Token Saver): Context Budget Router.
/// Decides whether the user's message is standalone/light (`MINIMAL`) or needs multi-turn history (`FULL`).
pub async fn classify_context_budget_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    message: &str,
    history_lines: usize,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || history_lines == 0 || cancel() {
        return (false, None);
    }
    let msg_clip: String = message.chars().take(500).collect();
    let q = serde_json::json!({
        "budget": {
            "type": "choice",
            "instructions": "Decide if the user's current request can be answered standalone (MINIMAL: fresh topic, self-contained question, or explicit file path with no reference to prior messages) or requires prior conversation history (FULL: follow-up, pronouns like 'it'/'that'/'اون', continuation of previous debugging/edits).",
            "criteria": {
                "MINIMAL": "Standalone request; prior conversation history is not needed",
                "FULL": "Follow-up or depends on prior conversation turns"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-CTX-BUDGET",
        "content": format!("History items: {}\nCurrent message: {}", history_lines, msg_clip)
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "budget", cancel).await;
    let minimal = choice_opt.map_or(false, |c| c.eq_ignore_ascii_case("MINIMAL"));
    (minimal, err_opt)
}

/// Decision Maker Role 4 (Token Saver): Output Trim Gate.
/// For large non-image tool outputs (> 3,500 chars), decides whether full output is needed (`KEEP`)
/// or head+tail summary suffices (`TRIM_HEAD_TAIL`).
pub async fn classify_output_trim_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    tool_name: &str,
    output: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || output.chars().count() <= 3500 || cancel() {
        return (false, None);
    }
    let head: String = output.chars().take(450).collect();
    let q = serde_json::json!({
        "trim": {
            "type": "choice",
            "instructions": "A tool produced a large output (>3500 chars). Decide whether keeping head+tail (~1200 chars) is sufficient (TRIM_HEAD_TAIL: verbose build logs, repetitive directory/search listings, passing test noise) or if the full detailed output is essential (KEEP: specific code/error traces needed verbatim).",
            "criteria": {
                "TRIM_HEAD_TAIL": "Head and tail snippets are enough; save tokens",
                "KEEP": "Full output detail is necessary"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-OUT-TRIM",
        "content": format!("Tool: {}\nOutput len: {} chars\nHead preview:\n{}", tool_name, output.chars().count(), head)
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "trim", cancel).await;
    let trim = choice_opt.map_or(false, |c| c.eq_ignore_ascii_case("TRIM_HEAD_TAIL"));
    (trim, err_opt)
}

/// Uses the dedicated Decision model ONLY (never falls back to the main LLM, avoiding
/// extra latency or local KV-cache eviction) to decide whether the user's request is
/// non-trivial (`Some(true)`) or simple/direct (`Some(false)`).
/// Returns `(None, err)` if Decision is unavailable or fails so the caller can switch
/// to `AdvisorPromptMode::ExecutorManualFirst`.
/// Passes the FULL previous assistant reply whenever it fits within `max_prev_chars`
/// (otherwise keeps the tail, where follow-up offers/questions live).
pub async fn classify_needs_advisor_plan_decision_only(
    client: &Client,
    engines: &[DecisionEngine],
    message: &str,
    prev_assistant_reply: Option<&str>,
    max_prev_chars: usize,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (Option<bool>, Option<String>) {
    if engines.is_empty() || message.trim().is_empty() || cancel() {
        return (None, None);
    }
    let content = if let Some(prev) = prev_assistant_reply.map(str::trim).filter(|s| !s.is_empty()) {
        let total = prev.chars().count();
        let prev_fitted: String = if total > max_prev_chars && max_prev_chars > 32 {
            let skip = total.saturating_sub(max_prev_chars);
            format!("...{}", prev.chars().skip(skip).collect::<String>())
        } else {
            prev.to_string()
        };
        format!(
            "[Previous Assistant Reply]:\n{}\n\n[Current User Message]:\n{}",
            prev_fitted, message.trim()
        )
    } else {
        format!("[Current User Message]:\n{}", message.trim())
    };
    let q = serde_json::json!({
        "needs_advisor": {
            "type": "choice",
            "instructions": "Using the current user message (and the previous assistant reply if present, to resolve short confirmations like 'do it' / 'انجامش بده'), decide if this turn requires multi-step planning, tool execution, coding/file edits, debugging, or system/browser automation (COMPLEX_PLAN) vs a simple greeting, brief Q&A, translation, or one-line explanation needing no tools (SIMPLE_DIRECT).",
            "criteria": {
                "COMPLEX_PLAN": "Non-trivial task needing tools, edits, research, or multi-step planning (including short confirmations of a proposed action)",
                "SIMPLE_DIRECT": "Simple greeting, short factual answer, or one-line chat needing no tools"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-ADVISOR-GATE",
        "content": content
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, None, &state, &q, "needs_advisor", cancel).await;
    let verdict = choice_opt.map(|c| c.eq_ignore_ascii_case("COMPLEX_PLAN"));
    (verdict, err_opt)
}

/// Decision Maker Role 5 (Token Saver): Compaction Trigger.
/// When a session exceeds ~22k estimated tokens, decides whether to auto-compact old history (`COMPACT_NOW`) or `KEEP`.
pub async fn should_trigger_compaction_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    message: &str,
    est_tokens: usize,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (bool, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || est_tokens < 22_000 || cancel() {
        return (false, None);
    }
    let msg_clip: String = message.chars().take(400).collect();
    let q = serde_json::json!({
        "compact": {
            "type": "choice",
            "instructions": "The session history is large (>22k tokens). Decide whether to compact older turns into a dense summary before starting this turn (COMPACT_NOW: new task, topic shift, or long completed history) or keep raw history (KEEP: tightly coupled ongoing step-by-step edit).",
            "criteria": {
                "COMPACT_NOW": "Compact old turns now to save tokens",
                "KEEP": "Keep full recent raw history for now"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-COMPACT-GATE",
        "content": format!("Estimated session tokens: {}\nNew message: {}", est_tokens, msg_clip)
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "compact", cancel).await;
    let compact_now = choice_opt.map_or(false, |c| c.eq_ignore_ascii_case("COMPACT_NOW"));
    (compact_now, err_opt)
}

/// Outcome of event-driven re-planning after a step failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplanOutcome {
    ContinueAsIs,
    ReplaceRemaining(Vec<PlanStep>),
    Stop,
}

/// Parse a Decision Model re-plan choice into `ReplanOutcome`.
pub fn parse_replan_choice(raw: &str) -> ReplanOutcome {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ReplanOutcome::Stop;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper == "STOP" || upper.starts_with("STOP:") || upper.starts_with("STOP ") {
        return ReplanOutcome::Stop;
    }
    if upper == "CONTINUE" || upper.starts_with("CONTINUE:") || upper.starts_with("CONTINUE ") {
        return ReplanOutcome::ContinueAsIs;
    }

    // Try JSON array of replacement steps: [{"step": "..."}] or ["..."]
    let json_slice = if let (Some(s), Some(e)) = (trimmed.find('['), trimmed.rfind(']')) {
        if e > s { Some(&trimmed[s..=e]) } else { None }
    } else {
        None
    };
    if let Some(js) = json_slice {
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(js) {
            let mut steps = Vec::new();
            for item in arr.into_iter().take(6) {
                if let Some(st) = item.as_str() {
                    let t = st.trim();
                    if !t.is_empty() {
                        steps.push(PlanStep { text: t.to_string(), inspect: false });
                    }
                } else if let Some(obj) = item.as_object() {
                    let text = obj.get("step")
                        .or_else(|| obj.get("action"))
                        .or_else(|| obj.get("text"))
                        .or_else(|| obj.get("cmd"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let inspect = obj.get("inspect").and_then(serde_json::Value::as_bool).unwrap_or(false);
                    if !text.is_empty() {
                        steps.push(PlanStep { text: text.to_string(), inspect });
                    }
                }
            }
            if !steps.is_empty() {
                return ReplanOutcome::ReplaceRemaining(steps);
            }
        }
    }

    if upper.contains("CONTINUE") && !upper.contains("STOP") {
        ReplanOutcome::ContinueAsIs
    } else {
        ReplanOutcome::Stop
    }
}

/// Event-driven Re-plan: called ONLY when a step fails in a multi-step plan.
/// Uses the Decision Model first (zero main LLM cost on happy path), falling back to LLM only if needed.
pub async fn replan_after_failure_with_fallback(
    client: &Client,
    engines: &[DecisionEngine],
    llm_fallback: Option<&DecisionEngine>,
    goal: &str,
    completed_steps: &[String],
    failed_step: &str,
    step_error: &str,
    remaining_steps: &[String],
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (ReplanOutcome, Option<String>) {
    if (engines.is_empty() && llm_fallback.is_none()) || cancel() {
        return (ReplanOutcome::Stop, None);
    }
    let goal_clip: String = goal.chars().take(350).collect();
    let err_clip: String = step_error.chars().take(400).collect();
    let done_clip: Vec<String> = completed_steps.iter().rev().take(4).rev().map(|s| s.chars().take(100).collect()).collect();
    let q = serde_json::json!({
        "replan": {
            "type": "choice",
            "instructions": "A plan step failed. Given User Goal, Completed Steps, Failed Step, Error, and Remaining Steps, choose ONE:\n- Output a JSON array of 1-5 revised recovery/remaining steps [{\"step\":\"...\"}] if a different approach or prerequisite step can recover and still achieve the goal.\n- Output CONTINUE if the existing remaining steps can run as-is.\n- Output STOP if the failure blocks the goal and cannot be recovered.",
            "criteria": {
                "CONTINUE": "Keep remaining steps unchanged and continue",
                "STOP": "Abort remaining steps because failure is unrecoverable"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-REPLAN",
        "content": format!(
            "User Goal: {}\nCompleted: {:?}\nFailed Step: {}\nError: {}\nRemaining Steps: {:?}",
            goal_clip, done_clip, failed_step, err_clip, remaining_steps
        )
    });

    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, llm_fallback, &state, &q, "replan", cancel).await;
    let outcome = choice_opt
        .as_deref()
        .map(parse_replan_choice)
        .unwrap_or(ReplanOutcome::Stop);
    (outcome, err_opt)
}

/// Verdict from Decision-Model semantic verification at the end of a coding/action task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyVerdict {
    Pass,
    NeedsFix(String),
}

/// Parse a Decision Model semantic verification response into `VerifyVerdict`.
pub fn parse_verify_verdict(raw: &str) -> VerifyVerdict {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return VerifyVerdict::Pass;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper == "PASS" || upper.starts_with("PASS:") || upper.starts_with("PASS ") {
        return VerifyVerdict::Pass;
    }
    if let Some(rest) = trimmed.strip_prefix("NEEDS_FIX:")
        .or_else(|| trimmed.strip_prefix("NEEDS_FIX "))
        .or_else(|| trimmed.strip_prefix("needs_fix:"))
    {
        let reason = rest.trim();
        if !reason.is_empty() {
            return VerifyVerdict::NeedsFix(reason.chars().take(300).collect());
        }
    }
    if upper.contains("NEEDS_FIX") {
        let cleaned = trimmed.replace("NEEDS_FIX", "").trim_matches(|c: char| c == ':' || c.is_whitespace()).to_string();
        if !cleaned.is_empty() {
            return VerifyVerdict::NeedsFix(cleaned.chars().take(300).collect());
        }
        return VerifyVerdict::NeedsFix("Verification found an unmet requirement or failing check.".to_string());
    }
    VerifyVerdict::Pass
}

/// Semantic Verifier using ONLY the active Decision Model (never the heavy main LLM).
/// Checks whether the user's goal appears satisfied given git diff stat, local test result, and agent reply.
pub async fn verify_goal_with_decision_model(
    client: &Client,
    engines: &[DecisionEngine],
    goal: &str,
    diff_stat: Option<&str>,
    local_verify_summary: Option<&str>,
    agent_reply: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (VerifyVerdict, Option<String>) {
    if engines.is_empty() || cancel() {
        return (VerifyVerdict::Pass, None);
    }
    let goal_clip: String = goal.chars().take(450).collect();
    let diff_clip: String = diff_stat.unwrap_or("(no git diff)").chars().take(450).collect();
    let test_clip: String = local_verify_summary.unwrap_or("(no local test runner detected)").chars().take(450).collect();
    let reply_clip: String = agent_reply.chars().take(450).collect();

    let q = serde_json::json!({
        "verdict": {
            "type": "choice",
            "instructions": "Evaluate whether the coding/workspace task fulfilled the User Goal based on Changed Files, Local Verify Result, and Agent Summary. Choose PASS if the goal is satisfied and local checks passed (or no check failed). Choose NEEDS_FIX: <1 concise sentence describing what is still missing or broken> ONLY if there is a clear unmet requirement or failing test/build.",
            "criteria": {
                "PASS": "User goal is fulfilled and no unresolved failure remains",
                "NEEDS_FIX: <reason>": "Clear missing requirement or failing check that needs 1 targeted fix"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-SEM-VERIFY",
        "content": format!(
            "User Goal: {}\nChanged Files: {}\nLocal Verify: {}\nAgent Summary: {}",
            goal_clip, diff_clip, test_clip, reply_clip
        )
    });

    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, None, &state, &q, "verdict", cancel).await;
    let verdict = choice_opt
        .as_deref()
        .map(parse_verify_verdict)
        .unwrap_or(VerifyVerdict::Pass);
    (verdict, err_opt)
}

/// Classifies the user goal into a 2-3 step workflow checklist using ONLY predefined criteria keys
/// (works with non-generative classification Decision Models that cannot emit free-form tokens).
pub async fn decide_subtasks_for_goal(
    client: &Client,
    engines: &[DecisionEngine],
    goal: &str,
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> (Vec<String>, Option<String>) {
    if engines.is_empty() || goal.trim().is_empty() || cancel() {
        return (Vec::new(), None);
    }
    let goal_clip: String = goal.chars().take(450).collect();
    let q = serde_json::json!({
        "workflow": {
            "type": "choice",
            "instructions": "Classify the User Goal into the matching workflow template.",
            "criteria": {
                "SINGLE": "Simple one-step question or quick single lookup",
                "CODE_ENHANCE": "Review existing code, apply improvements/features, and verify",
                "BUG_FIX": "Investigate issue or error, apply fix, and verify",
                "CREATE_OR_BUILD": "Inspect workspace, create/build requested files or project, and verify",
                "RESEARCH_SUMMARY": "Inspect multiple files or codebase and summarize findings"
            }
        }
    });
    let state = serde_json::json!({
        "ticket_id": "NX-PLAN-TASKS",
        "content": goal_clip
    });
    let (choice_opt, err_opt) = eval_choice_with_fallback(client, engines, None, &state, &q, "workflow", cancel).await;
    let tasks = match choice_opt.as_deref().map(|s| s.trim().to_ascii_uppercase()).as_deref() {
        Some("CODE_ENHANCE") => vec![
            "Inspect existing code".to_string(),
            "Apply improvements & edits".to_string(),
            "Verify changes".to_string(),
        ],
        Some("BUG_FIX") => vec![
            "Investigate error & root cause".to_string(),
            "Apply targeted fix".to_string(),
            "Verify fix".to_string(),
        ],
        Some("CREATE_OR_BUILD") => vec![
            "Inspect workspace & setup".to_string(),
            "Implement requested files".to_string(),
            "Verify & test output".to_string(),
        ],
        Some("RESEARCH_SUMMARY") => vec![
            "Inspect relevant files".to_string(),
            "Summarize findings".to_string(),
        ],
        _ => Vec::new(),
    };
    (tasks, err_opt)
}

/// Decision Maker Gate for Background Dreaming:
/// Uses ONLY configured local decision models (zero output tokens) to decide whether
/// recent sessions warrant updating DECIA.md's Architecture Summary or Working Notes.
pub async fn should_dream_update(
    client: &Client,
    engines: &[DecisionEngine],
    current_summary: &str,
    digest: &str,
) -> bool {
    if engines.is_empty() || digest.trim().is_empty() {
        return true;
    }
    let q = serde_json::json!({
        "dream_update": {
            "type": "choice",
            "instructions": "Decide whether recent coding sessions introduced meaningful architectural changes, new conventions/preferences, or new entry points that require updating the project memory (UPDATE_NEEDED), or if they were routine edits/queries that leave the existing summary accurate (NO_CHANGE).",
            "criteria": {
                "UPDATE_NEEDED": "Architecture, flow, entry points, or durable conventions changed",
                "NO_CHANGE": "Routine work; existing project memory remains accurate"
            }
        }
    });
    let sum_preview: String = current_summary.chars().take(450).collect();
    let dig_preview: String = digest.chars().take(900).collect();
    let state = serde_json::json!({
        "ticket_id": "NX-DREAM-GATE",
        "content": format!("Current Architecture Summary:\n{}\n\nRecent Sessions:\n{}", sum_preview, dig_preview)
    });
    let cancel_never = || false;
    let (choice_opt, _) = eval_choice_with_fallback(client, engines, None, &state, &q, "dream_update", &cancel_never).await;
    // Fail open on uncertain/empty so we don't silently block legitimate updates
    !matches!(choice_opt.as_deref().map(|s| s.trim().to_ascii_uppercase()).as_deref(), Some("NO_CHANGE"))
}
