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
            "Read file(s) or list dir(s); supports batch via paths.",
            serde_json::json!({
                "path": { "type": "string" },
                "paths": { "type": "array", "items": { "type": "string" } },
                "start_line": { "type": "integer" },
                "end_line": { "type": "integer" }
            }),
            &[],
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
            "Delete, move, or copy file/dir; supports batch delete via paths.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["delete", "move", "copy"] },
                "path": { "type": "string" },
                "paths": { "type": "array", "items": { "type": "string" } },
                "destination": { "type": "string" }
            }),
            &["action"],
        ),
        fn_schema(
            "find",
            "Grep text ('text') or match filenames ('files'); supports batch via patterns.",
            serde_json::json!({
                "pattern": { "type": "string" },
                "patterns": { "type": "array", "items": { "type": "string" } },
                "path": { "type": "string" },
                "mode": { "type": "string", "enum": ["text", "files"] }
            }),
            &[],
        ),
        {
            let (shell_desc, shell_props) = if !cfg!(windows) {
                (
                    "Run shell command (builds/tests/scripts; use read/find for files; default: bash).",
                    serde_json::json!({
                        "command": { "type": "string" },
                        "cwd": { "type": "string" }
                    }),
                )
            } else {
                let (wsl_installed, wsl_distro) = crate::platform::wsl_status();
                if wsl_installed && wsl_distro.is_some() {
                    (
                        "Run shell command (builds/tests/scripts; use read/find for files; default: WSL bash, /mnt/<drive>/... paths).",
                        serde_json::json!({
                            "command": { "type": "string" },
                            "cwd": { "type": "string" },
                            "shell": { "type": "string", "enum": ["wsl", "powershell", "cmd"] }
                        }),
                    )
                } else {
                    (
                        "Run shell command (builds/tests/scripts; use read/find for files; default: cmd).",
                        serde_json::json!({
                            "command": { "type": "string" },
                            "cwd": { "type": "string" },
                            "shell": { "type": "string", "enum": ["cmd", "powershell"] }
                        }),
                    )
                }
            };
            fn_schema("shell", shell_desc, shell_props, &["command"])
        },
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
            "Search symbols/concepts before reading full files; supports batch via queries.",
            serde_json::json!({
                "query": { "type": "string" },
                "queries": { "type": "array", "items": { "type": "string" } }
            }),
            &[],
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
            "Control in-app browser. Use returned Text/Elements directly, click [index] instead of guessing URLs, and answer/finish once the question is covered.",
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
    if settings.is_dap_enabled() {
        tools.push(fn_schema(
            "dap_fs",
            "Headless OS file ops (open auto-snaps; trash->Recycle Bin; bases: Desktop|Documents|Downloads|Pictures|Music|Videos|Home).",
            serde_json::json!({
                "action": { "type": "string", "enum": ["open", "mkdir", "write_file", "read_text", "exists", "list", "search", "info", "copy", "rename", "move", "zip", "unzip", "trash"] },
                "path": { "type": "string" },
                "to": { "type": "string" },
                "query": { "type": "string" },
                "content": { "type": "string" },
                "base": { "type": "string", "enum": ["desktop", "documents", "downloads", "pictures", "music", "videos", "home"] }
            }),
            &["action", "path"],
        ));
        tools.push(fn_schema(
            "dap_clip",
            "Clipboard: get/set (headless), paste (overlay+Ctrl+V).",
            serde_json::json!({
                "action": { "type": "string", "enum": ["get", "set", "paste"] },
                "text": { "type": "string" }
            }),
            &["action"],
        ));
        tools.push(fn_schema(
            "dap_app",
            "Launch/control OS apps or URLs.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["launch", "open_url", "focus", "minimize", "maximize", "close"] },
                "target": { "type": "string" },
                "browser": { "type": "string" }
            }),
            &["action"],
        ));
        tools.push(fn_schema(
            "dap_sys",
            "OS settings, volume (up|down|mute), notify.",
            serde_json::json!({
                "action": { "type": "string", "enum": ["open_settings", "volume", "notify"] },
                "target": { "type": "string" },
                "title": { "type": "string" },
                "text": { "type": "string" }
            }),
            &["action"],
        ));
        tools.push(fn_schema(
            "dap_overview",
            "Open apps/taskbar/desktop names (no titles).",
            serde_json::json!({
                "scope": { "type": "string", "enum": ["windows", "taskbar", "desktop", "all"] }
            }),
            &[],
        ));
        tools.push(fn_schema(
            "dap_observe",
            "Focused window UI elements (diff by default).",
            serde_json::json!({
                "scope": { "type": "string", "enum": ["active", "desktop", "taskbar", "all"] },
                "full": { "type": "boolean" }
            }),
            &[],
        ));
        tools.push(fn_schema(
            "dap_act",
            "Single mouse/keyboard action (prefer direction for scroll; dy<0 down).",
            serde_json::json!({
                "action": { "type": "string", "enum": ["move", "click", "double_click", "drag", "scroll", "type", "key", "hotkey", "wait"] },
                "id": { "type": "string" },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "button": { "type": "string", "enum": ["left", "right", "middle"] },
                "from_x": { "type": "integer" },
                "from_y": { "type": "integer" },
                "to_x": { "type": "integer" },
                "to_y": { "type": "integer" },
                "dx": { "type": "integer" },
                "dy": { "type": "integer" },
                "direction": { "type": "string", "enum": ["down", "up", "left", "right"] },
                "text": { "type": "string" },
                "press_enter": { "type": "boolean" },
                "key": { "type": "string" },
                "keys": { "type": "string" },
                "ms": { "type": "integer" }
            }),
            &["action"],
        ));
    }
    if settings.is_writer_enabled() {
        tools.push(fn_schema(
            "writer_read",
            "Low-token .docx inspector (info|outline|range|search|header|footer). Omit path to reuse active doc.",
            serde_json::json!({
                "path": { "type": "string" },
                "mode": { "type": "string", "enum": ["info", "outline", "range", "search", "header", "footer"] },
                "start": { "type": "integer" },
                "count": { "type": "integer" },
                "max_chars": { "type": "integer" },
                "query": { "type": "string" },
                "max_hits": { "type": "integer" }
            }),
            &[],
        ));
        tools.push(fn_schema(
            "writer_edit",
            "Pipe-separated .docx edits. Ops: open,new,append,insert,insert_after,set_para,style,delete,delete_range,replace_text,import_html,append_html,table,page_break,set_header,set_footer,export_html,export_pdf,save(p?,pdf=true?),close. Kwargs: bold,italic,underline,strike,font,size,color,align=auto|left|center|right,justify=default|low|medium|high,dir=auto|rtl|ltr,heading=1..6,list=bullet|number.",
            serde_json::json!({
                "pipeline": { "type": "string" }
            }),
            &["pipeline"],
        ));
    }
    // Temporarily disabled in favor of `run_flow` (kept intact for quick re-enable if needed).
    const ENABLE_BATCH_TOOL: bool = false;
    if ENABLE_BATCH_TOOL {
        tools.push(fn_schema(
            "batch",
            "PREFERRED for 2+ ordered steps (write/edit/run). Sequential, stops on first error, blocks finish/batch. Returns compact ok per step + last/error output.",
            serde_json::json!({
                "steps": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "tool": { "type": "string" },
                            "args": { "type": "object" }
                        },
                        "required": ["tool", "args"]
                    }
                }
            }),
            &["steps"],
        ));
    }
    let has_decision = !crate::providers::find_active_decision_engines(&crate::storage::read_settings()).is_empty();
    let run_flow_desc = if has_decision {
        "STRONGLY PREFERRED for 2+ steps, loops, branching, filtering, or multi-file tasks (saves round-trips & tokens). Runs Python 3 via stdin; only print() enters context. Helpers: decia.read(path,start_line,end_line), decia.outline(path,max_items), decia.glob_read(glob,pattern,ctx), decia.checkpoint(name,data), decia.get_checkpoint(name), decia.clear_checkpoint(name), decia.ask(question,options,context) [choice-only decision engine], decia.write(path,content), decia.edit(path,target,replacement), decia.find(pattern,path), decia.search(pattern,path,mode), decia.shell(command,cwd), decia.web_fetch(url), decia.web_search(query), decia.mcp(name,**args), decia.call(tool,**args). Blocks finish/run_flow/batch."
    } else {
        "PREFERRED for 2+ steps, loops, filtering, or multi-file tasks (saves round-trips & tokens). Runs Python 3 via stdin; only print() enters context. Helpers: decia.read(path,start_line,end_line), decia.outline(path,max_items), decia.glob_read(glob,pattern,ctx), decia.checkpoint(name,data), decia.get_checkpoint(name), decia.clear_checkpoint(name), decia.write(path,content), decia.edit(path,target,replacement), decia.find(pattern,path), decia.search(pattern,path,mode), decia.shell(command,cwd), decia.web_fetch(url), decia.web_search(query), decia.mcp(name,**args), decia.call(tool,**args). Blocks finish/run_flow/batch."
    };
    tools.push(fn_schema(
        "run_flow",
        run_flow_desc,
        serde_json::json!({
            "script": { "type": "string", "description": "Python 3 script using `decia.*`; print() only the compact summary needed." }
        }),
        &["script"],
    ));
    tools.push(fn_schema(
        "remember",
        "Save a lasting user preference, correction, or project rule to DECIA.md.",
        serde_json::json!({
            "rule": { "type": "string", "description": "Short, clear rule (5-140 chars)." }
        }),
        &["rule"],
    ));
    if include_advisor {
        tools.push(fn_schema(
            "advisor",
            "Consult stronger Advisor mid-task when stuck or facing a complex decision.",
            serde_json::json!({
                "question": {
                    "type": "string",
                    "description": "Context, errors, and specific question."
                }
            }),
            &["question"],
        ));
    }
    if !crate::providers::find_active_decision_engines(settings).is_empty() {
        tools.push(fn_schema(
            "ask",
            "Zero-output-token choice/decision engine (same as decia.ask in run_flow).",
            serde_json::json!({
                "question": { "type": "string", "description": "Question to decide." },
                "options": { "type": "object", "description": "Option {key:desc} map for choice; omit for yes/no." },
                "context": { "type": "string", "description": "Context to evaluate." }
            }),
            &["question", "context"],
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
        "manage_automation",
        "Create, update, list, toggle, or delete scheduled automation loops for the current session (interval >= 5m or daily 24h local time HH:MM).",
        serde_json::json!({
            "action": { "type": "string", "enum": ["create", "update", "list", "toggle", "delete"] },
            "name": { "type": "string", "description": "Loop name (or ID for update/toggle/delete)." },
            "schedule_type": { "type": "string", "enum": ["interval", "daily"] },
            "interval_mins": { "type": "integer", "description": "Interval in minutes (>= 5) when schedule_type is 'interval'." },
            "daily_time": { "type": "string", "description": "Local 24-hour time 'HH:MM' (e.g. '09:30' or '21:00') when schedule_type is 'daily'." },
            "prompt": { "type": "string", "description": "Optional prompt to run; omit for silent sync." },
            "max_runs": { "type": "integer", "description": "Optional max executions before auto-delete." }
        }),
        &["action"],
    ));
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
    let mode = if crate::providers::find_active_advisor(settings).is_some() {
        if crate::providers::find_active_decision_engines(settings).is_empty() {
            Some(crate::sessions::AdvisorPromptMode::ExecutorManualFirst)
        } else {
            Some(crate::sessions::AdvisorPromptMode::ExecutorMidTaskOnly)
        }
    } else {
        None
    };
    session_native_tools_with_mode(session_id, settings, mode)
}

/// Build the active native tool schema list with explicit Advisor tool framing mode.
/// Passing `None` omits the `advisor` tool completely (e.g. when quota is 0).
pub fn session_native_tools_with_mode(
    session_id: &str,
    settings: &Settings,
    advisor_mode: Option<crate::sessions::AdvisorPromptMode>,
) -> Vec<serde_json::Value> {
    let mut tools = core_tool_schemas(advisor_mode.is_some(), settings);
    if let Some(mode) = advisor_mode {
        let desc = match mode {
            crate::sessions::AdvisorPromptMode::ExecutorManualFirst => {
                "Ask stronger Advisor for an initial roadmap before non-trivial tasks, or mid-task guidance."
            }
            crate::sessions::AdvisorPromptMode::ExecutorMidTaskOnly => {
                "Consult stronger Advisor mid-task when stuck or facing a complex decision."
            }
            crate::sessions::AdvisorPromptMode::AdvisorSelfView => {
                "Through this tool, the Executor model asks you for follow-up guidance mid-task just like this message."
            }
        };
        for t in &mut tools {
            if t.pointer("/function/name").and_then(|v| v.as_str()) == Some("advisor") {
                if let Some(fn_obj) = t.get_mut("function").and_then(|v| v.as_object_mut()) {
                    fn_obj.insert("description".to_string(), serde_json::json!(desc));
                }
            }
        }
    }
    if !session_id.is_empty() {
        if let Some(sess_tools) = crate::sessions::get_valid_session_tools(session_id, 86_400) {
            let mut mcp_only: Vec<String> = sess_tools.into_iter().filter(|t| t.starts_with("mcp:")).collect();
            mcp_only.sort();
            mcp_only.dedup();
            tools.extend(mcp_tool_schemas(&mcp_only));
        }
    }
    // Keep tool schema ordering strictly deterministic for maximum provider prompt-cache hit rate.
    tools.sort_by(|a, b| {
        let na = a.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        let nb = b.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
        na.cmp(nb)
    });
    tools
}

/// Build the tool schema list as presented to the Advisor model during initial planning.
pub fn advisor_view_native_tools(session_id: &str, settings: &Settings) -> Vec<serde_json::Value> {
    session_native_tools_with_mode(
        session_id,
        settings,
        Some(crate::sessions::AdvisorPromptMode::AdvisorSelfView),
    )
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
            | "writer_read"
    )
}

pub fn resolve_proj_path(raw: &str, session_proj: &str) -> String {
    let cleaned = clean_path_input(raw);
    if cleaned.is_empty() {
        return if session_proj.is_empty() { ".".to_string() } else { session_proj.to_string() };
    }
    // Convert WSL `/mnt/<drive>/...` paths to Windows `<DRIVE>:\...` on Windows so
    // `Path::is_absolute()` doesn't misclassify them as relative and glue them onto `session_proj`.
    if cfg!(windows) {
        let lower = cleaned.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("/mnt/") {
            let mut chars = rest.chars();
            if let Some(drive) = chars.next() {
                if drive.is_ascii_alphabetic() && matches!(chars.next(), Some('/' | '\\') | None) {
                    let tail = cleaned.get(7..).unwrap_or("").replace('/', "\\");
                    return format!("{}:\\{}", drive.to_ascii_uppercase(), tail);
                }
            }
        }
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

#[cfg(test)]
mod path_tests {
    use super::resolve_proj_path;

    #[test]
    fn test_resolve_proj_path_relative_and_dot() {
        assert_eq!(resolve_proj_path(".", "/example/project"), "/example/project");
        assert_eq!(resolve_proj_path("notes/todo.txt", "/example/project"), "/example/project/notes/todo.txt");
    }
}

/// Convert a native tool_call `(name, arguments_json)` into one or more `(exec_tool_name, Vec<String>)` items (supporting batch `paths`/`patterns`/`queries`).
pub fn tool_call_to_exec_args_list(
    name: &str,
    args: &serde_json::Value,
    session_proj: &str,
) -> Vec<(String, Vec<String>)> {
    let get_str_arr = |k: &str| -> Vec<String> {
        args.get(k)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    if matches!(name, "read" | "read_file") {
        let mut paths = get_str_arr("paths");
        if paths.is_empty() {
            if let Some(p) = args.get("path").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
                paths.push(p.to_string());
            }
        }
        if paths.len() > 1 {
            return paths
                .into_iter()
                .take(25)
                .map(|raw_p| {
                    let p = resolve_proj_path(&raw_p, session_proj);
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
                })
                .collect();
        } else if paths.len() == 1 && args.get("path").is_none() {
            let mut single_args = args.clone();
            if let Some(obj) = single_args.as_object_mut() {
                obj.insert("path".to_string(), serde_json::json!(paths[0]));
            }
            return vec![tool_call_to_exec_args(name, &single_args, session_proj)];
        }
    } else if name == "file" {
        let act = args.get("action").and_then(|v| v.as_str()).unwrap_or("");
        if act.is_empty() || act == "delete" {
            let paths = get_str_arr("paths");
            if paths.len() > 1 {
                return paths
                    .into_iter()
                    .take(25)
                    .map(|raw_p| ("delete_file".to_string(), vec![resolve_proj_path(&raw_p, session_proj)]))
                    .collect();
            }
        }
    } else if name == "find" {
        let patterns = get_str_arr("patterns");
        if patterns.len() > 1 {
            let p = resolve_proj_path(args.get("path").and_then(|v| v.as_str()).unwrap_or(""), session_proj);
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            let exec_nm = if mode == "files" { "find_files" } else { "search_files" };
            return patterns
                .into_iter()
                .take(15)
                .map(|pat| (exec_nm.to_string(), vec![p.clone(), pat]))
                .collect();
        }
    } else if name == "code_search" {
        let queries = get_str_arr("queries");
        if queries.len() > 1 {
            return queries
                .into_iter()
                .take(10)
                .map(|q| ("code_search".to_string(), vec![q]))
                .collect();
        }
    }
    vec![tool_call_to_exec_args(name, args, session_proj)]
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
            let raw_cmd = get_str("command");
            let sh = get_str("shell").trim().to_lowercase();
            let cmd = match sh.as_str() {
                "powershell" => format!("__DECIA_PS__:{}", raw_cmd),
                "cmd" => format!("__DECIA_CMD__:{}", raw_cmd),
                "wsl" => format!("__DECIA_WSL__:{}", raw_cmd),
                _ => raw_cmd,
            };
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
        "dap_fs" => ("dap_fs".to_string(), vec![args.to_string()]),
        "dap_clip" => ("dap_clip".to_string(), vec![args.to_string()]),
        "dap_app" => ("dap_app".to_string(), vec![args.to_string()]),
        "dap_sys" => ("dap_sys".to_string(), vec![args.to_string()]),
        "dap_overview" => {
            let scope = get_str("scope");
            (
                "dap_overview".to_string(),
                vec![if scope.is_empty() { "windows".to_string() } else { scope }],
            )
        }
        "dap_observe" => {
            let scope = get_str("scope");
            let full = get_str("full");
            let full_flag = full.eq_ignore_ascii_case("true") || full == "1";
            (
                "dap_observe".to_string(),
                vec![
                    if scope.is_empty() { "active".to_string() } else { scope },
                    if full_flag { "true".to_string() } else { "false".to_string() },
                ],
            )
        }
        "dap_act" => ("dap_act".to_string(), vec![args.to_string()]),
        "writer_read" => ("writer_read".to_string(), vec![args.to_string()]),
        "writer_edit" => ("writer_edit".to_string(), vec![args.to_string()]),
        "remember" => ("remember".to_string(), vec![get_str("rule")]),
        "batch" => ("batch".to_string(), vec![args.to_string()]),
        "run_flow" => ("run_flow".to_string(), vec![args.to_string()]),
        "manage_automation" => {
            let action = get_str("action");
            let name = get_str("name");
            let interval_mins = args
                .get("interval_mins")
                .map(|v| {
                    if let Some(n) = v.as_u64() {
                        n.to_string()
                    } else {
                        v.as_str().unwrap_or("").to_string()
                    }
                })
                .unwrap_or_default();
            let prompt = get_str("prompt");
            let max_runs = args
                .get("max_runs")
                .map(|v| {
                    if let Some(n) = v.as_u64() {
                        n.to_string()
                    } else {
                        v.as_str().unwrap_or("").to_string()
                    }
                })
                .unwrap_or_default();
            let schedule_type = get_str("schedule_type");
            let daily_time = get_str("daily_time");
            (
                "manage_automation".to_string(),
                vec![
                    if action.is_empty() { "create".to_string() } else { action },
                    name,
                    interval_mins,
                    prompt,
                    max_runs,
                    schedule_type,
                    daily_time,
                ],
            )
        }
        "advisor" => ("advisor".to_string(), vec![get_str("question")]),
        "ask" | "decision" => {
            let state = args
                .get("context")
                .or_else(|| args.get("state"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let instructions = args
                .get("question")
                .or_else(|| args.get("instructions"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let criteria = args
                .get("options")
                .or_else(|| args.get("criteria"))
                .filter(|v| v.is_object())
                .map(|v| v.to_string())
                .unwrap_or_default();
            ("ask".to_string(), vec![state, instructions, criteria])
        }
        other => (other.to_string(), vec![args.to_string()]),
    }
}
