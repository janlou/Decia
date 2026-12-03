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
            "read_file",
            "Read a file's contents with line numbers. Use start_line and end_line for large files.",
            serde_json::json!({
                "path": { "type": "string", "description": "File path (relative to project or absolute)" },
                "start_line": { "type": "integer", "description": "Optional 1-based start line" },
                "end_line": { "type": "integer", "description": "Optional 1-based end line" }
            }),
            &["path"],
        ),
        fn_schema(
            "edit_file",
            "Edit an existing file by replacing target text with replacement text (creates diff & snapshot).",
            serde_json::json!({
                "path": { "type": "string", "description": "Target file path" },
                "target": { "type": "string", "description": "Exact existing text to replace (leave empty to rewrite whole file)" },
                "replacement": { "type": "string", "description": "New text to insert in place of target" }
            }),
            &["path", "replacement"],
        ),
        fn_schema(
            "write_file",
            "Create a new file or overwrite an existing file with full content.",
            serde_json::json!({
                "path": { "type": "string", "description": "File path to write" },
                "content": { "type": "string", "description": "Full text content to write" }
            }),
            &["path", "content"],
        ),
        fn_schema(
            "grep_search",
            "Search for a text pattern across files in a directory, returning file paths, line numbers, and matching lines.",
            serde_json::json!({
                "pattern": { "type": "string", "description": "Text pattern to search for (case-insensitive)" },
                "path": { "type": "string", "description": "Directory to search in (defaults to project root)" }
            }),
            &["pattern"],
        ),
        fn_schema(
            "find_files",
            "Find files by name or substring recursively in a directory.",
            serde_json::json!({
                "pattern": { "type": "string", "description": "Filename or path substring to match (e.g. '.rs' or 'config')" },
                "path": { "type": "string", "description": "Root directory (defaults to project root)" }
            }),
            &["pattern"],
        ),
        fn_schema(
            "list_dir",
            "List files and subdirectories in a directory.",
            serde_json::json!({
                "path": { "type": "string", "description": "Directory path (defaults to project root)" }
            }),
            &[],
        ),
        fn_schema(
            "delete_file",
            "Delete a file or non-protected directory.",
            serde_json::json!({
                "path": { "type": "string", "description": "Path to delete" }
            }),
            &["path"],
        ),
        fn_schema(
            "rename_file",
            "Rename or move an existing file or directory.",
            serde_json::json!({
                "source": { "type": "string", "description": "Existing path" },
                "destination": { "type": "string", "description": "New name or path" }
            }),
            &["source", "destination"],
        ),
        fn_schema(
            "copy_file",
            "Copy an existing file to a new destination.",
            serde_json::json!({
                "source": { "type": "string", "description": "Source file path" },
                "destination": { "type": "string", "description": "Destination path" }
            }),
            &["source", "destination"],
        ),
        fn_schema(
            "run_command",
            "Execute a shell/terminal command in the workspace.",
            serde_json::json!({
                "command": { "type": "string", "description": "Shell command to execute" },
                "cwd": { "type": "string", "description": "Optional working directory" }
            }),
            &["command"],
        ),
        fn_schema(
            "code_search",
            "Semantic & structural symbol search across the indexed project codebase.",
            serde_json::json!({
                "query": { "type": "string", "description": "Function, struct, symbol, or concept to search" }
            }),
            &["query"],
        ),
        fn_schema(
            "git_status",
            "Show git working tree status for the project.",
            serde_json::json!({}),
            &[],
        ),
        fn_schema(
            "git_diff",
            "Show git diff for the project or a specific file.",
            serde_json::json!({
                "path": { "type": "string", "description": "Optional file path" }
            }),
            &[],
        ),
        fn_schema(
            "git_commit",
            "Commit staged/working changes in git with a commit message.",
            serde_json::json!({
                "message": { "type": "string", "description": "Commit message" }
            }),
            &["message"],
        ),
    ];

    if settings.is_web_search_enabled() {
        tools.push(fn_schema(
            "web_search",
            "Search the live internet for documentation, answers, or websites.",
            serde_json::json!({
                "query": { "type": "string", "description": "Search query" }
            }),
            &["query"],
        ));
    }
    if settings.is_web_fetch_enabled() {
        tools.push(fn_schema(
            "web_fetch",
            "Fetch and read readable text content from a URL.",
            serde_json::json!({
                "url": { "type": "string", "description": "HTTP/HTTPS URL to fetch" }
            }),
            &["url"],
        ));
    }
    if settings.is_browser_automation_enabled() {
        tools.push(fn_schema(
            "browser_navigate",
            "Open a URL or localhost address in the interactive in-app browser.",
            serde_json::json!({
                "url": { "type": "string", "description": "URL to open" }
            }),
            &["url"],
        ));
        tools.push(fn_schema(
            "browser_click",
            "Click a numbered interactive element [N] in the in-app browser.",
            serde_json::json!({
                "index": { "type": "string", "description": "Element number [N] to click" }
            }),
            &["index"],
        ));
        tools.push(fn_schema(
            "browser_type",
            "Type text into a numbered form input [N] in the in-app browser.",
            serde_json::json!({
                "index": { "type": "string", "description": "Element number [N]" },
                "text": { "type": "string", "description": "Text to type" },
                "press_enter": { "type": "string", "description": "'true' or 'false' (default 'true')" }
            }),
            &["index", "text"],
        ));
        tools.push(fn_schema(
            "browser_scroll",
            "Scroll the in-app browser window 'down' or 'up'.",
            serde_json::json!({
                "direction": { "type": "string", "description": "'down' or 'up'" }
            }),
            &[],
        ));
        tools.push(fn_schema(
            "browser_get_logs",
            "Inspect network logs, HTTP errors, and current state of the in-app browser.",
            serde_json::json!({}),
            &[],
        ));
        tools.push(fn_schema(
            "browser_vision_debug",
            "Take a screenshot of the current in-app browser page and inspect it visually with a Vision LLM for layout, contrast, or UI issues.",
            serde_json::json!({
                "question": { "type": "string", "description": "Optional specific visual question or focus area" }
            }),
            &[],
        ));
    }
    if include_advisor {
        tools.push(fn_schema(
            "advisor",
            "Consult the stronger Advisor model for difficult architectural, debugging, or verification decisions.",
            serde_json::json!({
                "question": { "type": "string", "description": "Specific technical question for the Advisor" }
            }),
            &["question"],
        ));
    }
    if settings.is_subagents_enabled() {
        tools.push(fn_schema(
            "subagent",
            "Launch an isolated Sub-Agent with its own context window. Use mode='read' (default, max 8 steps) for research/audits, or mode='write' (max 10 steps, isolated git worktree when available) to implement/test independent subtasks in parallel. Returns a concise summary.",
            serde_json::json!({
                "role": { "type": "string", "description": "Short role title, e.g. 'Codebase Researcher', 'Backend Implementer', or 'Test Verifier'" },
                "task": { "type": "string", "description": "Specific research/implementation instructions and what findings or changes to return" },
                "mode": { "type": "string", "enum": ["read", "write"], "description": "Execution mode: 'read' (read-only research, default) or 'write' (file edits + sandboxed commands in isolated worktree)" }
            }),
            &["role", "task"],
        ));
    }
    tools
}

/// Read-only tool schemas for isolated Sub-Agents (no writes, no shell, no nested subagent recursion).
pub fn read_only_tool_schemas() -> Vec<serde_json::Value> {
    vec![
        fn_schema(
            "read_file",
            "Read file contents with optional line range (start_line, end_line).",
            serde_json::json!({
                "path": { "type": "string", "description": "File path" },
                "start_line": { "type": "integer", "description": "Optional 1-based start line" },
                "end_line": { "type": "integer", "description": "Optional 1-based end line" }
            }),
            &["path"],
        ),
        fn_schema(
            "grep_search",
            "Search for a text or regex pattern across files in a directory.",
            serde_json::json!({
                "pattern": { "type": "string", "description": "Search pattern" },
                "path": { "type": "string", "description": "Directory or file path to search (default '.')" }
            }),
            &["pattern"],
        ),
        fn_schema(
            "find_files",
            "Find files matching a glob or filename pattern in a directory.",
            serde_json::json!({
                "pattern": { "type": "string", "description": "Filename/glob pattern" },
                "path": { "type": "string", "description": "Root directory (default '.')" }
            }),
            &["pattern"],
        ),
        fn_schema(
            "list_dir",
            "List files and subdirectories in a folder.",
            serde_json::json!({
                "path": { "type": "string", "description": "Directory path (default '.')" }
            }),
            &[],
        ),
        fn_schema(
            "code_search",
            "Smart complexity-aware symbol & BM25/FTS5 code search across the codebase.",
            serde_json::json!({
                "query": { "type": "string", "description": "Function, struct, symbol, or concept" }
            }),
            &["query"],
        ),
        fn_schema(
            "git_status",
            "Show git working tree status for the project.",
            serde_json::json!({}),
            &[],
        ),
        fn_schema(
            "git_diff",
            "Show git diff for the project or a specific file.",
            serde_json::json!({
                "target": { "type": "string", "description": "Optional file path or git ref" }
            }),
            &[],
        ),
    ]
}

/// Read/Write + sandboxed shell tool schemas for isolated worker Sub-Agents (no nested subagent recursion).
pub fn worker_tool_schemas() -> Vec<serde_json::Value> {
    let mut tools = read_only_tool_schemas();
    tools.push(fn_schema(
        "edit_file",
        "Edit an existing file by replacing target text with replacement text.",
        serde_json::json!({
            "path": { "type": "string", "description": "Target file path" },
            "target": { "type": "string", "description": "Exact existing text to replace" },
            "replacement": { "type": "string", "description": "New text to insert in place of target" }
        }),
        &["path", "replacement"],
    ));
    tools.push(fn_schema(
        "write_file",
        "Create a new file or overwrite an existing file with full content.",
        serde_json::json!({
            "path": { "type": "string", "description": "File path to write" },
            "content": { "type": "string", "description": "Full text content to write" }
        }),
        &["path", "content"],
    ));
    tools.push(fn_schema(
        "delete_file",
        "Delete a file inside the isolated workspace.",
        serde_json::json!({
            "path": { "type": "string", "description": "Path to delete" }
        }),
        &["path"],
    ));
    tools.push(fn_schema(
        "run_command",
        "Execute a sandboxed shell/terminal command in the workspace.",
        serde_json::json!({
            "command": { "type": "string", "description": "Shell command to execute" },
            "cwd": { "type": "string", "description": "Optional working directory" }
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
            let safe_name = t.replace(':', "__");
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
        "read_file"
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
        let mcp_name = format!("mcp:{}", mcp_rest);
        return (mcp_name, vec![args.to_string()]);
    }
    let get_str = |k: &str| args.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    match name {
        "read_file" => {
            let p = resolve_proj_path(&get_str("path"), session_proj);
            let mut out = vec![p];
            if let Some(sl) = args.get("start_line").and_then(|v| v.as_i64()) {
                out.push(sl.to_string());
                if let Some(el) = args.get("end_line").and_then(|v| v.as_i64()) {
                    out.push(el.to_string());
                }
            }
            ("read_file".to_string(), out)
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
        "run_command" | "run_terminal_command" => {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_schemas_are_deterministic_and_include_grep_find() {
        let s = Settings::default();
        let t1 = core_tool_schemas(false, &s);
        let t2 = core_tool_schemas(false, &s);
        assert_eq!(t1, t2);
        let names: Vec<&str> = t1
            .iter()
            .filter_map(|v| v.pointer("/function/name").and_then(|n| n.as_str()))
            .collect();
        assert!(names.contains(&"read_file"));
        assert!(names.contains(&"grep_search"));
        assert!(names.contains(&"find_files"));
        assert!(estimate_tool_schemas_tokens(&t1) > 100);
    }
}
