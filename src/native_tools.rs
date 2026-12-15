//! Native OpenAI-compatible Tool Schemas (`tools` / `tool_calls`) and argument mapping for Decia.
//!
//! Design principles for high Prompt Cache Hit Rate:
//! 1. `core_tool_schemas` is deterministic and constant across turns in an active session.
//! 2. MCP tools are strictly appended at the END of the session's tool list (append-only, never removed).

use crate::tools::clean_path_input;
use crate::storage::Settings;

fn fn_schema(name: &str, description: &str, properties: serde_json::Value, required: &[&str]) -> serde_json::Value {
    serde_json::json!({
        "type": "function",
        "function": {
            "name": name,
            "description": description,
            "parameters": {
                "type": "object",
                "properties": properties,
                "required": required
            }
        }
    })
}

/// Fixed core tool schemas kept constant in the session prefix so provider prompt caching stays hot.
pub fn core_tool_schemas(include_advisor: bool, settings: &Settings) -> Vec<serde_json::Value> {
    let mut tools = vec![
        fn_schema(
            "read",
            "Read file lines or list dir.",
            serde_json::json!({
                "path": { "type": "string" },
                "start_line": { "type": "integer" },
                "end_line": { "type": "integer" }
            }),
            &["path"],
        ),
        fn_schema(
            "edit",
            "Create, overwrite, or replace text in file (omit target to write full file).",
            serde_json::json!({
                "path": { "type": "string" },
                "content": { "type": "string" },
                "target": { "type": "string" }
            }),
            &["path", "content"],
        ),
        fn_schema(
            "file",
            "Delete, move, or copy file/dir.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["delete", "move", "copy"] },
                "path": { "type": "string" },
                "destination": { "type": "string" }
            }),
            &["action", "path"],
        ),
        fn_schema(
            "find",
            "Grep text ('text') or match filenames ('files').",
            serde_json::json!({
                "pattern": { "type": "string" },
                "path": { "type": "string" },
                "mode": { "type": "string", "enum": ["text", "files"] }
            }),
            &["pattern"],
        ),
        fn_schema(
            "shell",
            "Run shell command.",
            serde_json::json!({
                "command": { "type": "string" },
                "cwd": { "type": "string" }
            }),
            &["command"],
        ),
        fn_schema(
            "git",
            "Run git op.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["status", "diff", "log", "branch", "checkout", "commit"] },
                "arg": { "type": "string" }
            }),
            &["action"],
        ),
    ];

    if settings.is_semantic_indexing_enabled() || settings.is_structural_symbol_search_enabled() {
        tools.push(fn_schema(
            "code_search",
            "Symbol & code search.",
            serde_json::json!({
                "query": { "type": "string" }
            }),
            &["query"],
        ));
    }
    if settings.is_web_search_enabled() {
        tools.push(fn_schema(
            "web_search",
            "Search web.",
            serde_json::json!({
                "query": { "type": "string" }
            }),
            &["query"],
        ));
    }
    if settings.is_web_fetch_enabled() {
        tools.push(fn_schema(
            "web_fetch",
            "Fetch URL text.",
            serde_json::json!({
                "url": { "type": "string" }
            }),
            &["url"],
        ));
    }
    if settings.is_browser_automation_enabled() {
        tools.push(fn_schema(
            "browser",
            "Control in-app browser.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["navigate", "click", "type", "scroll", "logs", "vision"] },
                "url": { "type": "string" },
                "index": { "type": "string" },
                "text": { "type": "string" },
                "direction": { "type": "string", "enum": ["down", "up"] },
                "press_enter": { "type": "string" },
                "question": { "type": "string" }
            }),
            &["action"],
        ));
    }
    if include_advisor {
        tools.push(fn_schema(
            "advisor",
            "Consult Advisor model.",
            serde_json::json!({
                "question": { "type": "string" }
            }),
            &["question"],
        ));
    }
    if settings.is_subagents_enabled() {
        tools.push(fn_schema(
            "subagent",
            "Launch Sub-Agent (read/write).",
            serde_json::json!({
                "role": { "type": "string" },
                "task": { "type": "string" },
                "mode": { "type": "string", "enum": ["read", "write"] }
            }),
            &["role", "task"],
        ));
    }
    tools.push(fn_schema(
        "set_plans",
        "Optional. Set 2-5 concise plan steps once per turn (omit for 1-step tasks).",
        serde_json::json!({
            "plans": {
                "type": "array",
                "items": { "type": "string" }
            }
        }),
        &["plans"],
    ));
    tools.push(fn_schema(
        "finish",
        "Done working; send final answer.",
        serde_json::json!({
            "message": { "type": "string", "description": "Reply in user's language." },
            "abstract": { "type": "string", "description": "Shortest summary of user's request in user's language, keeping key details." }
        }),
        &["message", "abstract"],
    ));
    tools
}

/// Read-only tool schemas for isolated Sub-Agents (no writes, no shell, no nested subagent recursion).
pub fn read_only_tool_schemas() -> Vec<serde_json::Value> {
    vec![
        fn_schema(
            "read",
            "Read file lines or list dir.",
            serde_json::json!({
                "path": { "type": "string" },
                "start_line": { "type": "integer" },
                "end_line": { "type": "integer" }
            }),
            &["path"],
        ),
        fn_schema(
            "find",
            "Grep text ('text') or match filenames ('files').",
            serde_json::json!({
                "pattern": { "type": "string" },
                "path": { "type": "string" },
                "mode": { "type": "string", "enum": ["text", "files"] }
            }),
            &["pattern"],
        ),
        fn_schema(
            "code_search",
            "Symbol & code search.",
            serde_json::json!({
                "query": { "type": "string" }
            }),
            &["query"],
        ),
        fn_schema(
            "git",
            "Show git status, diff, or log.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["status", "diff", "log"] },
                "arg": { "type": "string" }
            }),
            &["action"],
        ),
    ]
}

/// Read/Write + sandboxed shell tool schemas for isolated worker Sub-Agents (no nested subagent recursion).
pub fn worker_tool_schemas() -> Vec<serde_json::Value> {
    let mut tools = read_only_tool_schemas();
    tools.push(fn_schema(
        "edit",
        "Edit or overwrite file (omit target to write full file).",
        serde_json::json!({
            "path": { "type": "string" },
            "content": { "type": "string" },
            "target": { "type": "string" }
        }),
        &["path", "content"],
    ));
    tools.push(fn_schema(
        "file",
        "Delete, move, or copy file.",
        serde_json::json!({
            "action": { "type": "string", "enum": ["delete", "move", "copy"] },
            "path": { "type": "string" },
            "destination": { "type": "string" }
        }),
        &["action", "path"],
    ));
    tools.push(fn_schema(
        "shell",
        "Run shell command.",
        serde_json::json!({
            "command": { "type": "string" },
            "cwd": { "type": "string" }
        }),
        &["command"],
    ));
    tools
}

/// Append-only MCP tool schemas for tools recorded in the session.
pub fn mcp_tool_schemas(session_mcp_tools: &[String]) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for t in session_mcp_tools {
        if !t.starts_with("mcp:") {
            continue;
        }
        if let Some(info) = crate::mcp::find_tool_info(t) {
            let mut safe_name = t.replace(':', "__");
            if safe_name.len() > 64 {
                safe_name.truncate(64);
            }
            let params = if info.input_schema.is_object() {
                info.input_schema.clone()
            } else {
                serde_json::json!({"type": "object", "properties": {}})
            };
            out.push(serde_json::json!({
                "type": "function",
                "function": {
                    "name": safe_name,
                    "description": info.description,
                    "parameters": params
                }
            }));
        }
    }
    out
}

/// Build the full active native tool schema list for a session (core + append-only MCP).
pub fn session_native_tools(session_id: &str, settings: &Settings) -> Vec<serde_json::Value> {
    let include_advisor = crate::providers::find_active_advisor(settings).is_some();
    let mut tools = core_tool_schemas(include_advisor, settings);
    if !session_id.is_empty() {
        if let Some(sess_tools) = crate::sessions::get_valid_session_tools(session_id, 86_400) {
            let mcp_only: Vec<String> = sess_tools.into_iter().filter(|t| t.starts_with("mcp:")).collect();
            tools.extend(mcp_tool_schemas(&mcp_only));
        }
    }
    tools
}

/// Estimate tokens consumed by the native tool schemas JSON array.
pub fn estimate_tool_schemas_tokens(tools: &[serde_json::Value]) -> usize {
    if tools.is_empty() {
        return 0;
    }
    let serialized = serde_json::to_string(tools).unwrap_or_default();
    crate::sessions::estimate_tokens(&serialized)
}

/// Whether a tool is purely read-only and safe to execute concurrently in parallel batches.
pub fn is_read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "read"
            | "find"
            | "read_file"
            | "grep_search"
            | "find_files"
            | "list_dir"
            | "list_files"
            | "code_search"
            | "git_status"
            | "git_diff"
            | "web_search"
            | "web_fetch"
    )
}

fn resolve_proj_path(raw: &str, session_proj: &str) -> String {
    let cleaned = clean_path_input(raw);
    if cleaned.is_empty() {
        return if session_proj.is_empty() { ".".to_string() } else { session_proj.to_string() };
    }
    let p = std::path::Path::new(&cleaned);
    if !session_proj.is_empty() && !p.is_absolute() && !cleaned.contains(':') {
        if cleaned == "." || cleaned == "./" {
            return session_proj.to_string();
        }
        format!("{}/{}", session_proj.trim_end_matches(['/', '\\']), cleaned.trim_start_matches(['/', '\\']))
    } else {
        cleaned
    }
}

/// Convert a native tool_call `(name, arguments_json)` into `(exec_tool_name, Vec<String>)`.
pub fn tool_call_to_exec_args(
    name: &str,
    args: &serde_json::Value,
    session_proj: &str,
) -> (String, Vec<String>) {
    if let Some(mcp_rest) = name.strip_prefix("mcp__") {
        let mcp_name = if let Some((srv, tool)) = mcp_rest.split_once("__") {
            format!("mcp:{}:{}", srv, tool)
        } else {
            format!("mcp:{}", mcp_rest)
        };
        return (mcp_name, vec![args.to_string()]);
    }
    let get_str = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    match name {
        "read" | "read_file" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let resolved = crate::tools::resolve_target_path(&p);
            if resolved.is_dir() {
                ("list_files".to_string(), vec![p])
            } else {
                let mut out = vec![p];
                if let Some(sl) = args.get("start_line").and_then(|v| v.as_i64()) {
                    out.push(sl.to_string());
                    if let Some(el) = args.get("end_line").and_then(|v| v.as_i64()) {
                        out.push(el.to_string());
                    }
                }
                ("read_file".to_string(), out)
            }
        }
        "edit" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let target = get_str("target");
            let content = if args.get("content").and_then(|v| v.as_str()).is_some() {
                get_str("content")
            } else {
                get_str("replacement")
            };
            if target.is_empty() {
                ("write_file".to_string(), vec![p, content])
            } else {
                ("edit_file".to_string(), vec![p, target, content])
            }
        }
        "edit_file" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let target = get_str("target");
            let repl = get_str("replacement");
            ("edit_file".to_string(), vec![p, target, repl])
        }
        "write_file" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let content = get_str("content");
            ("write_file".to_string(), vec![p, content])
        }
        "file" => {
            let act = get_str("action");
            let src_raw = if args.get("path").and_then(|v| v.as_str()).is_some() {
                get_str("path")
            } else {
                get_str("source")
            };
            let s = resolve_proj_path(&src_raw, session_proj);
            match act.as_str() {
                "move" | "rename" => ("rename_file".to_string(), vec![s, get_str("destination")]),
                "copy" => ("copy_file".to_string(), vec![s, resolve_proj_path(&get_str("destination"), session_proj)]),
                _ => ("delete_file".to_string(), vec![s]),
            }
        }
        "find" => {
            let pat = get_str("pattern");
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let mode = get_str("mode");
            if mode == "files" {
                ("find_files".to_string(), vec![p, pat])
            } else {
                ("search_files".to_string(), vec![p, pat])
            }
        }
        "grep_search" => {
            let pat = get_str("pattern");
            let p = resolve_proj_path(&get_str("path"), session_proj);
            ("search_files".to_string(), vec![p, pat])
        }
        "find_files" => {
            let pat = get_str("pattern");
            let p = resolve_proj_path(&get_str("path"), session_proj);
            ("find_files".to_string(), vec![p, pat])
        }
        "list_dir" | "list_files" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            ("list_files".to_string(), vec![p])
        }
        "delete_file" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            ("delete_file".to_string(), vec![p])
        }
        "rename_file" => {
            let s = resolve_proj_path(&get_str("source"), session_proj);
            let d = get_str("destination");
            ("rename_file".to_string(), vec![s, d])
        }
        "copy_file" => {
            let s = resolve_proj_path(&get_str("source"), session_proj);
            let d = resolve_proj_path(&get_str("destination"), session_proj);
            ("copy_file".to_string(), vec![s, d])
        }
        "shell" | "run_command" | "run_terminal_command" => {
            let cmd = get_str("command");
            let cwd = get_str("cwd");
            let mut v = vec![cmd];
            if !cwd.trim().is_empty() {
                v.push(resolve_proj_path(&cwd, session_proj));
            }
            ("run_terminal_command".to_string(), v)
        }
        "web_search" => ("web_search".to_string(), vec![get_str("query")]),
        "web_fetch" => ("web_fetch".to_string(), vec![get_str("url")]),
        "browser" => {
            let act = get_str("action");
            match act.as_str() {
                "navigate" => ("browser_navigate".to_string(), vec![get_str("url")]),
                "click" => ("browser_click".to_string(), vec![get_str("index")]),
                "type" => {
                    let idx = get_str("index");
                    let txt = get_str("text");
                    let enter = get_str("press_enter");
                    if enter.is_empty() {
                        ("browser_type".to_string(), vec![idx, txt])
                    } else {
                        ("browser_type".to_string(), vec![idx, txt, enter])
                    }
                }
                "scroll" => {
                    let dir = get_str("direction");
                    ("browser_scroll".to_string(), vec![if dir.is_empty() { "down".to_string() } else { dir }])
                }
                "logs" => ("browser_get_logs".to_string(), vec![]),
                "vision" => {
                    let q = get_str("question");
                    if q.is_empty() { ("browser_vision_debug".to_string(), vec![]) } else { ("browser_vision_debug".to_string(), vec![q]) }
                }
                _ => ("browser_get_logs".to_string(), vec![]),
            }
        }
        "browser_navigate" => ("browser_navigate".to_string(), vec![get_str("url")]),
        "browser_click" => ("browser_click".to_string(), vec![get_str("index")]),
        "browser_type" => {
            let idx = get_str("index");
            let txt = get_str("text");
            let enter = get_str("press_enter");
            if enter.is_empty() {
                ("browser_type".to_string(), vec![idx, txt])
            } else {
                ("browser_type".to_string(), vec![idx, txt, enter])
            }
        }
        "browser_scroll" => {
            let dir = get_str("direction");
            if dir.is_empty() {
                ("browser_scroll".to_string(), vec!["down".to_string()])
            } else {
                ("browser_scroll".to_string(), vec![dir])
            }
        }
        "browser_get_logs" => ("browser_get_logs".to_string(), vec![]),
        "browser_vision_debug" => {
            let q = get_str("question");
            if q.is_empty() {
                ("browser_vision_debug".to_string(), vec![])
            } else {
                ("browser_vision_debug".to_string(), vec![q])
            }
        }
        "code_search" => ("code_search".to_string(), vec![get_str("query")]),
        "git" => {
            let act = get_str("action");
            let arg = get_str("arg");
            match act.as_str() {
                "status" => ("git_status".to_string(), vec![]),
                "diff" => {
                    if arg.is_empty() {
                        ("git_diff".to_string(), vec![])
                    } else {
                        ("git_diff".to_string(), vec![resolve_proj_path(&arg, session_proj)])
                    }
                }
                "log" => ("git_log".to_string(), if arg.is_empty() { vec![] } else { vec![arg] }),
                "branch" => ("git_branch".to_string(), if arg.is_empty() { vec![] } else { vec![arg] }),
                "checkout" => ("git_checkout".to_string(), vec![arg]),
                "commit" => ("git_commit".to_string(), vec![arg]),
                _ => ("git_status".to_string(), vec![]),
            }
        }
        "git_status" => ("git_status".to_string(), vec![]),
        "git_diff" => {
            let p = get_str("path");
            if p.is_empty() {
                ("git_diff".to_string(), vec![])
            } else {
                ("git_diff".to_string(), vec![resolve_proj_path(&p, session_proj)])
            }
        }
        "git_commit" => ("git_commit".to_string(), vec![get_str("message")]),
        "advisor" => ("advisor".to_string(), vec![get_str("question")]),
        other => (other.to_string(), vec![args.to_string()]),
    }
}
