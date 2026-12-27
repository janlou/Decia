
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;
    for &b in input.as_bytes() {
        if b == b'=' || b.is_ascii_whitespace() { continue; }
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}
use reqwest::Client;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: String, // "stdio" or "sse"
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub url: Option<String>,
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_skill: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct McpProbeResult {
    pub ok: bool,
    pub tools_count: usize,
    pub tools: Vec<String>,
    pub error: Option<String>,
}

// In-memory cache for discovered tools per server id: (timestamp, tools list)
static TOOLS_CACHE: Mutex<Option<HashMap<String, (Instant, Vec<McpToolInfo>)>>> = Mutex::new(None);

pub fn cache_tools(server_id: &str, tools: &[McpToolInfo]) {
    let mut lock = TOOLS_CACHE.lock().unwrap();
    if lock.is_none() {
        *lock = Some(HashMap::new());
    }
    if let Some(ref mut map) = *lock {
        map.insert(server_id.to_string(), (Instant::now(), tools.to_vec()));
    }
}

pub fn get_cached_tools_sync() -> Vec<(McpServerConfig, McpToolInfo)> {
    let settings = crate::storage::read_settings();
    let servers = settings.mcp_servers.unwrap_or_default();
    let lock = TOOLS_CACHE.lock().unwrap();
    let mut out = Vec::new();
    if let Some(ref map) = *lock {
        for srv in servers.into_iter().filter(|s| s.enabled == Some(true)) {
            if let Some((_, tools)) = map.get(&srv.id) {
                for t in tools {
                    out.push((srv.clone(), t.clone()));
                }
            }
        }
    }
    out
}

pub fn server_slug(srv: &McpServerConfig) -> String {
    let raw = if !srv.id.trim().is_empty() {
        srv.id.trim()
    } else {
        srv.name.trim()
    };
    let mut slug = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let out = if trimmed.is_empty() { "srv" } else { trimmed };
    out.chars().take(20).collect()
}

pub fn qualified_mcp_name(srv: &McpServerConfig, tool_name: &str) -> String {
    format!("mcp:{}:{}", server_slug(srv), tool_name)
}

fn server_matches_part(srv: &McpServerConfig, srv_part: &str) -> bool {
    server_slug(srv).eq_ignore_ascii_case(srv_part)
        || srv.id.eq_ignore_ascii_case(srv_part)
        || srv.name.eq_ignore_ascii_case(srv_part)
}

fn parse_mcp_target(action_name: &str) -> (Option<&str>, &str) {
    let rest = action_name
        .strip_prefix("mcp:")
        .or_else(|| action_name.strip_prefix("mcp__"))
        .unwrap_or(action_name);
    if let Some((srv, tool)) = rest.split_once(':') {
        (Some(srv), tool)
    } else if let Some((srv, tool)) = rest.split_once("__") {
        (Some(srv), tool)
    } else {
        (None, rest)
    }
}

pub fn find_tool_with_server(action_name: &str) -> Option<(McpServerConfig, McpToolInfo)> {
    let (srv_part_opt, tool_part) = parse_mcp_target(action_name);
    let settings = crate::storage::read_settings();
    let servers = settings.mcp_servers.unwrap_or_default();
    let lock = TOOLS_CACHE.lock().unwrap();
    let map = lock.as_ref()?;

    if let Some(srv_part) = srv_part_opt {
        for srv in servers.iter().filter(|s| s.enabled == Some(true) && server_matches_part(s, srv_part)) {
            if let Some((_, tools)) = map.get(&srv.id) {
                if let Some(found) = tools.iter().find(|t| t.name.eq_ignore_ascii_case(tool_part)) {
                    return Some((srv.clone(), found.clone()));
                }
                if let Some(found) = tools.iter().find(|t| {
                    let q = qualified_mcp_name(srv, &t.name).replace(':', "__");
                    q.len() >= 64 && q.starts_with(&action_name.replace(':', "__"))
                }) {
                    return Some((srv.clone(), found.clone()));
                }
            }
        }
    }

    let raw_tool = action_name
        .strip_prefix("mcp:")
        .or_else(|| action_name.strip_prefix("mcp__"))
        .unwrap_or(action_name);
    for srv in servers.iter().filter(|s| s.enabled == Some(true)) {
        if let Some((_, tools)) = map.get(&srv.id) {
            if let Some(found) = tools.iter().find(|t| t.name.eq_ignore_ascii_case(raw_tool) || t.name.eq_ignore_ascii_case(tool_part)) {
                return Some((srv.clone(), found.clone()));
            }
        }
    }
    None
}

pub fn find_tool_info(action_name: &str) -> Option<McpToolInfo> {
    find_tool_with_server(action_name).map(|(_, t)| t)
}

pub fn mcp_context_summary() -> String {
    let settings = crate::storage::read_settings();
    let servers = settings.mcp_servers.unwrap_or_default();
    let enabled_servers: Vec<_> = servers.into_iter().filter(|s| s.enabled == Some(true)).collect();
    if enabled_servers.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let lock = TOOLS_CACHE.lock().unwrap();
    let cache_map = lock.as_ref();
    for srv in enabled_servers {
        let endpoint_desc = srv.url.as_deref().or(srv.command.as_deref()).unwrap_or("configured");
        out.push_str(&format!("- Server '{}' (transport: {}, endpoint: {}, enabled: true)\n",
            srv.name,
            srv.transport,
            endpoint_desc
        ));
        if let Some((_, tools)) = cache_map.and_then(|m| m.get(&srv.id)) {
            if tools.is_empty() {
                out.push_str("    * No tools discovered\n");
            } else {
                for t in tools {
                    let qname = qualified_mcp_name(&srv, &t.name);
                    if t.description.is_empty() {
                        out.push_str(&format!("    * {} (tool)\n", qname));
                    } else {
                        out.push_str(&format!("    * {} - {}\n", qname, t.description));
                    }
                }
            }
        } else {
            out.push_str("    * (connected and ready)\n");
        }
    }
    out
}

/// Ensure all enabled MCP servers have their tools cached in memory
pub async fn ensure_mcp_tools_cached(settings: &crate::storage::Settings) {
    let servers = match &settings.mcp_servers {
        Some(s) => s.clone(),
        None => return,
    };
    for srv in servers.into_iter().filter(|s| s.enabled == Some(true)) {
        let is_cached = {
            let lock = TOOLS_CACHE.lock().unwrap();
            lock.as_ref().and_then(|m| m.get(&srv.id)).map(|(t, _)| t.elapsed() < Duration::from_secs(300)).unwrap_or(false)
        };
        if !is_cached {
            let _ = fetch_server_tools(&srv).await;
        }
    }
}

/// Fetch tool list with schema from an MCP server
pub async fn fetch_server_tools(cfg: &McpServerConfig) -> Result<Vec<McpToolInfo>, String> {
    let timeout = Duration::from_secs(8);
    let t = cfg.transport.to_lowercase();
    let res = if t.contains("http") || t.contains("sse") {
        tokio::time::timeout(timeout, fetch_sse_tools(cfg)).await
    } else {
        tokio::time::timeout(timeout, fetch_stdio_tools(cfg)).await
    };

    match res {
        Ok(Ok(tools)) => {
            cache_tools(&cfg.id, &tools);
            Ok(tools)
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err("Timeout connecting to MCP server".to_string()),
    }
}

/// Probe an MCP server over stdio or SSE/HTTP and discover its available tools
pub async fn probe_mcp(cfg: &McpServerConfig) -> McpProbeResult {
    match fetch_server_tools(cfg).await {
        Ok(tools) => {
            let names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
            McpProbeResult {
                ok: true,
                tools_count: names.len(),
                tools: names,
                error: None,
            }
        }
        Err(e) => McpProbeResult {
            ok: false,
            tools_count: 0,
            tools: Vec::new(),
            error: Some(e),
        },
    }
}

/// Helper to parse tool list from JSON-RPC result
fn parse_tools_from_json(val: &serde_json::Value) -> Vec<McpToolInfo> {
    let mut out = Vec::new();
    if let Some(tools) = val.get("result").and_then(|r| r.get("tools")).and_then(|t| t.as_array()) {
        for t in tools {
            if let Some(name) = t.get("name").and_then(|n| n.as_str()) {
                let description = t.get("description").and_then(|d| d.as_str()).unwrap_or("").to_string();
                let input_schema = t.get("inputSchema").cloned().unwrap_or(serde_json::json!({}));
                out.push(McpToolInfo {
                    name: name.to_string(),
                    description,
                    input_schema,
                });
            }
        }
    }
    out
}

fn win_str_to_wsl(s: &str) -> String {
    let norm = s.replace('\\', "/");
    if norm.len() >= 3 && norm.as_bytes()[0].is_ascii_alphabetic() && norm.as_bytes()[1] == b':' && norm.as_bytes()[2] == b'/' {
        let drive = (norm.as_bytes()[0] as char).to_ascii_lowercase();
        return format!("/mnt/{}/{}", drive, &norm[3..]);
    }
    s.to_string()
}

fn translate_json_paths_to_wsl(val: &serde_json::Value) -> serde_json::Value {
    match val {
        serde_json::Value::String(s) => serde_json::Value::String(win_str_to_wsl(s)),
        serde_json::Value::Array(arr) => serde_json::Value::Array(arr.iter().map(translate_json_paths_to_wsl).collect()),
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                out.insert(k.clone(), translate_json_paths_to_wsl(v));
            }
            serde_json::Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Fetch MCP tools over stdio; returns (Child, is_wsl).
fn spawn_stdio_mcp(cmd_name: &str, args: Option<&Vec<String>>, cwd_opt: Option<&std::path::Path>) -> Result<(tokio::process::Child, bool), String> {
    let access_mode = crate::access::access_mode_now();
    let fallback_cwd = std::env::current_dir().unwrap_or_default();
    let effective_cwd = cwd_opt.unwrap_or(fallback_cwd.as_path());
    let build_cmd = |program: &str, extra_prefix: &[&str], arg_list: &[String]| {
        let mut cmd = Command::new(program);
        #[cfg(windows)]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        if let Some(dir) = cwd_opt {
            if dir.is_dir() {
                cmd.current_dir(dir);
            }
        }
        if !extra_prefix.is_empty() {
            cmd.args(extra_prefix);
        }
        if !arg_list.is_empty() {
            cmd.args(arg_list);
        }
        // Scrub Decia secrets / API keys / credentials from MCP stdio child process env
        crate::sandbox::apply_sandbox_env(&mut cmd, effective_cwd, &access_mode);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd
    };

    let raw_args: Vec<String> = args.cloned().unwrap_or_default();
    let cmd_is_wsl = cmd_name.eq_ignore_ascii_case("wsl") || cmd_name.eq_ignore_ascii_case("wsl.exe");
    match build_cmd(cmd_name, &[], &raw_args).spawn() {
        Ok(child) => Ok((child, cmd_is_wsl)),
        Err(orig_err) => {
            #[cfg(windows)]
            if orig_err.kind() == std::io::ErrorKind::NotFound {
                let wsl_args: Vec<String> = raw_args.iter().map(|a| win_str_to_wsl(a)).collect();
                if let Ok(child) = build_cmd("wsl", &["-e", cmd_name], &wsl_args).spawn() {
                    return Ok((child, true));
                }
            }
            Err(format!("Failed to spawn '{}': {}", cmd_name, orig_err))
        }
    }
}

async fn fetch_stdio_tools(cfg: &McpServerConfig) -> Result<Vec<McpToolInfo>, String> {
    let cmd_name = cfg.command.as_deref().unwrap_or("").trim();
    if cmd_name.is_empty() {
        return Err("No command specified for stdio MCP server".to_string());
    }

    let (mut child, _) = spawn_stdio_mcp(cmd_name, cfg.args.as_ref(), None)?;
    let mut stdin = child.stdin.take().ok_or_else(|| "Failed to open child stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "Failed to open child stdout".to_string())?;
    let mut reader = BufReader::new(stdout).lines();

    // 1. Send initialize
    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "decia", "version": "1.0" }
        }
    });

    let mut line = init_req.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.map_err(|e| format!("Write initialize error: {}", e))?;
    stdin.flush().await.map_err(|e| format!("Flush error: {}", e))?;

    let _init_resp = reader.next_line().await
        .map_err(|e| format!("Read initialize error: {}", e))?
        .ok_or_else(|| "MCP process closed stdout prematurely".to_string())?;

    // 2. Send initialized notification
    let notified = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let mut nline = notified.to_string();
    nline.push('\n');
    let _ = stdin.write_all(nline.as_bytes()).await;
    let _ = stdin.flush().await;

    // 3. Send tools/list request
    let list_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });
    let mut lline = list_req.to_string();
    lline.push('\n');
    stdin.write_all(lline.as_bytes()).await.map_err(|e| format!("Write tools/list error: {}", e))?;
    stdin.flush().await.map_err(|e| format!("Flush error: {}", e))?;

    let list_resp = reader.next_line().await
        .map_err(|e| format!("Read tools/list error: {}", e))?
        .ok_or_else(|| "MCP process did not reply to tools/list".to_string())?;

    let val: serde_json::Value = serde_json::from_str(&list_resp)
        .map_err(|e| format!("Invalid JSON-RPC tools reply: {}", e))?;

    let _ = child.kill().await;
    Ok(parse_tools_from_json(&val))
}

/// Helper to extract JSON-RPC response from either direct JSON or SSE `data: {...}` lines
fn extract_json_rpc(body: &str) -> Option<serde_json::Value> {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("data:") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(rest.trim()) {
                if v.get("result").is_some() || v.get("error").is_some() {
                    return Some(v);
                }
            }
        }
    }
    serde_json::from_str::<serde_json::Value>(body).ok()
}

/// Fetch MCP tools over HTTP (Streamable HTTP / SSE)
async fn fetch_sse_tools(cfg: &McpServerConfig) -> Result<Vec<McpToolInfo>, String> {
    let url_str = cfg.url.as_deref().unwrap_or("").trim();
    if url_str.is_empty() {
        return Err("No URL specified for SSE/HTTP MCP server".to_string());
    }

    let client = crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Send initialize via POST
    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "decia", "version": "1.0" }
        }
    });

    let resp = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&init_req)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {}", e))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Server returned HTTP {}", status));
    }

    let session_id = resp.headers()
        .get("mcp-session-id")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    let _ = resp.text().await;

    // 2. Send notifications/initialized (best effort)
    let notif_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let mut notif_builder = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&notif_req);
    if let Some(ref sid) = session_id {
        notif_builder = notif_builder.header("mcp-session-id", sid);
    }
    let _ = notif_builder.send().await;

    // 3. Send tools/list request
    let list_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });

    let mut list_builder = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&list_req);
    if let Some(ref sid) = session_id {
        list_builder = list_builder.header("mcp-session-id", sid);
    }

    let list_resp = list_builder.send().await
        .map_err(|e| format!("tools/list request failed: {}", e))?;

    if !list_resp.status().is_success() {
        return Err(format!("tools/list returned HTTP {}", list_resp.status()));
    }

    let body_text = list_resp.text().await
        .map_err(|e| format!("Failed to read response body: {}", e))?;

    let val = extract_json_rpc(&body_text)
        .ok_or_else(|| format!("Invalid JSON response: {}", body_text.chars().take(120).collect::<String>()))?;

    if let Some(err_obj) = val.get("error") {
        let msg = err_obj.get("message").and_then(|m| m.as_str()).unwrap_or("Server returned JSON-RPC error");
        return Err(msg.to_string());
    }

    Ok(parse_tools_from_json(&val))
}

/// Execute a specific MCP tool on the appropriate enabled MCP server
pub async fn call_mcp_tool_by_name(full_name: &str, args: &serde_json::Value, session_id: &str) -> Result<String, String> {
    let (srv_part_opt, tool_part) = parse_mcp_target(full_name);
    let settings = crate::storage::read_settings();
    let servers = settings.mcp_servers.unwrap_or_default();
    let enabled_servers: Vec<_> = servers.into_iter().filter(|s| s.enabled == Some(true)).collect();

    if let Some(srv_part) = srv_part_opt {
        for srv in enabled_servers.iter().filter(|s| server_matches_part(s, srv_part)) {
            if let Ok(tools) = fetch_server_tools(srv).await {
                if let Some(matched_tool) = tools.iter().find(|t| t.name.eq_ignore_ascii_case(tool_part)) {
                    let res = call_mcp_tool(srv, &matched_tool.name, args, session_id).await;
                    if let Ok(ref out) = res {
                        crate::exported_files::record_mcp_export_candidates(session_id, srv, &matched_tool.name, args, out);
                    }
                    return res;
                }
            }
        }
    }

    let tool_name = full_name
        .strip_prefix("mcp:")
        .or_else(|| full_name.strip_prefix("mcp__"))
        .unwrap_or(full_name);
    for srv in &enabled_servers {
        if let Ok(tools) = fetch_server_tools(srv).await {
            if let Some(matched_tool) = tools.iter().find(|t| t.name.eq_ignore_ascii_case(tool_name) || t.name.eq_ignore_ascii_case(tool_part)) {
                let res = call_mcp_tool(srv, &matched_tool.name, args, session_id).await;
                if let Ok(ref out) = res {
                    crate::exported_files::record_mcp_export_candidates(session_id, srv, &matched_tool.name, args, out);
                }
                return res;
            }
        }
    }

    for srv in &enabled_servers {
        if srv.name.eq_ignore_ascii_case(tool_name) || srv.id == tool_name {
            if let Ok(tools) = fetch_server_tools(srv).await {
                if tools.is_empty() {
                    return Ok(format!("MCP server '{}' is connected and active, but reports no tools.", srv.name));
                }
                let mut out = format!("Connected to MCP server '{}'. Available tools on this server:\n", srv.name);
                for t in tools {
                    let qname = qualified_mcp_name(srv, &t.name);
                    if t.description.is_empty() {
                        out.push_str(&format!("• {}\n", qname));
                    } else {
                        out.push_str(&format!("• {} - {}\n", qname, t.description));
                    }
                }
                return Ok(out);
            }
        }
    }

    Err(format!("No enabled MCP server found that provides tool '{}'", tool_name))
}

/// Execute tool on a specific server config
pub async fn call_mcp_tool(cfg: &McpServerConfig, tool_name: &str, args: &serde_json::Value, session_id: &str) -> Result<String, String> {
    // Defense-in-depth: ALWAYS enforce the unified sandbox before executing ANY MCP tool
    // (stdio OR HTTP/SSE), regardless of caller path.
    let access_mode = crate::access::access_mode_now();
    let proj_dir = crate::projects::session_project_path(session_id);
    crate::sandbox::validate_mcp_tool_call(tool_name, args, &proj_dir, &access_mode)?;

    let timeout = Duration::from_secs(180);
    let t = cfg.transport.to_lowercase();
    let res = if t.contains("http") || t.contains("sse") {
        tokio::time::timeout(timeout, call_http_tool(cfg, tool_name, args, session_id)).await
    } else {
        tokio::time::timeout(timeout, call_stdio_tool(cfg, tool_name, args, session_id)).await
    };

    match res {
        Ok(res) => res,
        Err(_) => Err("MCP tool execution timed out after 180 seconds".to_string()),
    }
}

struct PersistentStdioSession {
    _child: tokio::process::Child,
    _sandbox_job: Option<crate::sandbox::SandboxJob>,
    stdin: tokio::process::ChildStdin,
    reader: tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    next_id: u64,
    sig: String,
    is_wsl: bool,
}

static STDIO_POOL: std::sync::OnceLock<std::sync::Mutex<HashMap<String, std::sync::Arc<tokio::sync::Mutex<PersistentStdioSession>>>>> = std::sync::OnceLock::new();

fn stdio_pool() -> &'static std::sync::Mutex<HashMap<String, std::sync::Arc<tokio::sync::Mutex<PersistentStdioSession>>>> {
    STDIO_POOL.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

fn cfg_signature(cfg: &McpServerConfig, cwd: &std::path::Path) -> String {
    let cmd = cfg.command.as_deref().unwrap_or("").trim();
    let args = cfg.args.as_ref().map(|a| a.join("\0")).unwrap_or_default();
    let access_mode = crate::access::access_mode_now();
    format!("{}\0{}\0{}\0{}", cmd, args, cwd.to_string_lossy(), access_mode)
}

async fn spawn_persistent_session(cfg: &McpServerConfig, cwd: &std::path::Path) -> Result<PersistentStdioSession, String> {
    let cmd_name = cfg.command.as_deref().unwrap_or("").trim();
    if cmd_name.is_empty() {
        return Err("No command specified for stdio MCP server".to_string());
    }

    let access_mode = crate::access::access_mode_now();
    let (mut child, is_wsl) = spawn_stdio_mcp(cmd_name, cfg.args.as_ref(), Some(cwd))?;
    // Contain the MCP server process tree inside a Windows Kernel Job Object
    let sandbox_job = child.id().and_then(|pid| crate::sandbox::SandboxJob::attach_pid(pid, &access_mode));
    let mut stdin = child.stdin.take().ok_or_else(|| "Failed to open child stdin".to_string())?;
    let stdout = child.stdout.take().ok_or_else(|| "Failed to open child stdout".to_string())?;
    let mut reader = BufReader::new(stdout).lines();

    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "decia", "version": "1.0" }
        }
    });
    let mut line = init_req.to_string();
    line.push('\n');
    stdin.write_all(line.as_bytes()).await.map_err(|e| format!("Write initialize error: {}", e))?;
    stdin.flush().await.map_err(|e| format!("Flush error: {}", e))?;

    let _init_resp = reader.next_line().await
        .map_err(|e| format!("Read initialize error: {}", e))?
        .ok_or_else(|| "MCP process closed stdout prematurely".to_string())?;

    let notified = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let mut nline = notified.to_string();
    nline.push('\n');
    let _ = stdin.write_all(nline.as_bytes()).await;
    let _ = stdin.flush().await;

    Ok(PersistentStdioSession {
        _child: child,
        _sandbox_job: sandbox_job,
        stdin,
        reader,
        next_id: 2,
        sig: cfg_signature(cfg, cwd),
        is_wsl,
    })
}

async fn call_stdio_tool(cfg: &McpServerConfig, tool_name: &str, args: &serde_json::Value, session_id: &str) -> Result<String, String> {
    let proj_dir = crate::projects::session_project_path(session_id);
    if !proj_dir.exists() {
        let _ = std::fs::create_dir_all(&proj_dir);
    }
    let sig = cfg_signature(cfg, &proj_dir);
    for attempt in 0..2 {
        let existing_arc = {
            let pool = stdio_pool().lock().unwrap_or_else(|e| e.into_inner());
            pool.get(&cfg.id).cloned()
        };

        let session_arc = if let Some(arc) = existing_arc {
            let sig_matches = {
                let guard = arc.lock().await;
                guard.sig == sig
            };
            if sig_matches {
                arc
            } else {
                let fresh = spawn_persistent_session(cfg, &proj_dir).await?;
                let new_arc = std::sync::Arc::new(tokio::sync::Mutex::new(fresh));
                let mut pool = stdio_pool().lock().unwrap_or_else(|e| e.into_inner());
                pool.insert(cfg.id.clone(), new_arc.clone());
                new_arc
            }
        } else {
            let fresh = spawn_persistent_session(cfg, &proj_dir).await?;
            let new_arc = std::sync::Arc::new(tokio::sync::Mutex::new(fresh));
            let mut pool = stdio_pool().lock().unwrap_or_else(|e| e.into_inner());
            pool.insert(cfg.id.clone(), new_arc.clone());
            new_arc
        };

        let call_res: Result<String, String> = {
            let mut sess = session_arc.lock().await;
            let req_id = sess.next_id;
            sess.next_id += 1;
            let effective_args = if sess.is_wsl {
                translate_json_paths_to_wsl(args)
            } else {
                args.clone()
            };
            let call_req = serde_json::json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "method": "tools/call",
                "params": {
                    "name": tool_name,
                    "arguments": effective_args
                }
            });
            let mut cline = call_req.to_string();
            cline.push('\n');
            if let Err(e) = sess.stdin.write_all(cline.as_bytes()).await {
                Err(format!("Write tools/call error: {}", e))
            } else if let Err(e) = sess.stdin.flush().await {
                Err(format!("Flush error: {}", e))
            } else {
                match sess.reader.next_line().await {
                    Ok(Some(call_resp)) => Ok(call_resp),
                    Ok(None) => Err("MCP process did not reply to tools/call".to_string()),
                    Err(e) => Err(format!("Read tools/call error: {}", e)),
                }
            }
        };

        match call_res {
            Ok(call_resp) => {
                let val: serde_json::Value = serde_json::from_str(&call_resp)
                    .map_err(|e| format!("Invalid JSON-RPC call reply: {}", e))?;
                return format_mcp_call_result(&val, tool_name, session_id);
            }
            Err(err) => {
                {
                    let mut pool = stdio_pool().lock().unwrap_or_else(|e| e.into_inner());
                    pool.remove(&cfg.id);
                }
                if attempt == 1 {
                    return Err(err);
                }
            }
        }
    }
    Err("MCP stdio call failed".to_string())
}

async fn call_http_tool(cfg: &McpServerConfig, tool_name: &str, args: &serde_json::Value, session_id: &str) -> Result<String, String> {
    let url_str = cfg.url.as_deref().unwrap_or("").trim();
    if url_str.is_empty() {
        return Err("No URL specified for SSE/HTTP MCP server".to_string());
    }

    let client = crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| e.to_string())?;

    let init_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "decia", "version": "1.0" }
        }
    });

    let resp = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&init_req)
        .send()
        .await
        .map_err(|e| format!("HTTP request failed: {}", e))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Server returned HTTP {}", status));
    }

    let http_session_id = resp.headers()
        .get("mcp-session-id")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    let _ = resp.text().await;

    let notif_req = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    });
    let mut notif_builder = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&notif_req);
    if let Some(ref sid) = http_session_id {
        notif_builder = notif_builder.header("mcp-session-id", sid);
    }
    let _ = notif_builder.send().await;

    let call_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": tool_name,
            "arguments": args
        }
    });

    let mut call_builder = client.post(url_str)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream")
        .json(&call_req);
    if let Some(ref sid) = http_session_id {
        call_builder = call_builder.header("mcp-session-id", sid);
    }

    let call_resp = call_builder.send().await
        .map_err(|e| format!("tools/call request failed: {}", e))?;

    if !call_resp.status().is_success() {
        return Err(format!("tools/call returned HTTP {}", call_resp.status()));
    }

    let body_text = call_resp.text().await
        .map_err(|e| format!("Failed to read response body: {}", e))?;

    let val = extract_json_rpc(&body_text)
        .ok_or_else(|| format!("Invalid JSON response: {}", body_text.chars().take(120).collect::<String>()))?;

    format_mcp_call_result(&val, tool_name, session_id)
}

fn format_mcp_call_result(val: &serde_json::Value, tool_name: &str, session_id: &str) -> Result<String, String> {
    if let Some(err_obj) = val.get("error") {
        let msg = err_obj.get("message").and_then(|m| m.as_str()).unwrap_or("Server returned JSON-RPC error");
        return Err(msg.to_string());
    }

    let result = val.get("result").ok_or_else(|| "No result field in MCP response".to_string())?;

    if let Some(true) = result.get("isError").and_then(|e| e.as_bool()) {
        let msg = result.get("content")
            .and_then(|c| c.as_array())
            .and_then(|arr| arr.iter().filter_map(|x| x.get("text").and_then(|t| t.as_str())).next())
            .unwrap_or("MCP tool reported execution error");
        return Err(msg.to_string());
    }

    let mut parts = Vec::new();
    if let Some(content_arr) = result.get("content").and_then(|c| c.as_array()) {
        for item in content_arr {
            let item_type = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
            if item_type == "text" {
                if let Some(text) = item.get("text").and_then(|t| t.as_str()) {
                    if !text.trim().is_empty() {
                        parts.push(text.trim().to_string());
                    }
                }
            } else if item_type == "image" {
                if let Some(b64_data) = item.get("data").and_then(|d| d.as_str()) {
                    let mime = item.get("mimeType").and_then(|m| m.as_str()).unwrap_or("image/png");
                    let ext = if mime.contains("jpeg") || mime.contains("jpg") { "jpg" } else { "png" };
                    let proj_dir = crate::projects::session_project_path(session_id);
                    let snapshots_dir = if proj_dir.is_dir() {
                        proj_dir.join(".shots")
                    } else {
                        std::env::temp_dir().join("decia_mcp_shots")
                    };
                    let _ = std::fs::create_dir_all(&snapshots_dir);
                    let filename = format!("snapshot_{}.{}", crate::sessions::now_ms(), ext);
                    let target_path = snapshots_dir.join(&filename);
                    if let Some(bytes) = decode_base64(b64_data.trim()) {
                        if std::fs::write(&target_path, &bytes).is_ok() {
                            parts.push(format!("📸 [Image captured and saved to: {} ({} KB)]", target_path.display(), bytes.len() / 1024));
                        } else {
                            parts.push(format!("📸 [Image captured: {}, {} bytes]", mime, bytes.len()));
                        }
                    } else {
                        parts.push(format!("📸 [Image captured ({})]", mime));
                    }
                }
            }
        }
    }

    if let Some(sc) = result.get("structuredContent") {
        if let Ok(pretty) = serde_json::to_string_pretty(sc) {
            parts.push(pretty);
        }
    }

    if parts.is_empty() {
        if let Ok(pretty) = serde_json::to_string_pretty(result) {
            parts.push(pretty);
        }
    }

    Ok(format!("[MCP Result: {}]\n{}", tool_name, parts.join("\n\n")))
}

/// Smart async argument extraction with LLM second-opinion when available, with heuristic fallback
pub async fn extract_mcp_arguments_smart(
    client: &Client,
    schema: &serde_json::Value,
    message: &str,
    tool_name: &str,
    tool_desc: &str,
    llm_cfg: Option<&(String, String, String, String)>,
) -> serde_json::Value {
    if let Some((_, url, auth, model)) = llm_cfg {
        let system_prompt = "You are a precise JSON-RPC parameter generator for MCP tools. \
Your task is to extract or determine arguments matching the input JSON Schema to fulfill the user's request. \
Output ONLY a valid JSON object. No explanation, no markdown fence, no commentary. \
For Windows keyboard shortcuts, map user actions to standard combinations (e.g. new tab -> \"ctrl+t\", close tab -> \"ctrl+w\", copy -> \"ctrl+c\", paste -> \"ctrl+v\", select all -> \"ctrl+a\", switch window -> \"alt+tab\", save -> \"ctrl+s\"). \
For Windows applications, extract the program name (e.g. \"Firefox\", \"Chrome\", \"notepad\").\n\nCRITICAL RULES:\n1. Strict length limit: Output ONLY the valid JSON arguments object.\n2. No comments, no explanations, no markdown.";

        let user_prompt = format!(
            "Tool Name: {}\nTool Description: {}\nInput Schema: {}\nUser Request: {}\n\nJSON arguments object:",
            tool_name, tool_desc, schema, message
        );

        let body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt}
            ],
            "temperature": 0.0,
            "max_tokens": 8192
        });

        let mut req = client.post(url).json(&body);
        if !auth.is_empty() {
            req = req.header("Authorization", auth);
        }
        if url.contains("openrouter") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF);
            req = req.header("X-OpenRouter-Title", "Decia");
            req = req.header("X-Title", "Decia");
        }

        if let Ok(Ok(resp)) = tokio::time::timeout(Duration::from_secs(12), req.send()).await {
            if let Ok(json_resp) = resp.json::<serde_json::Value>().await {
                if let Some(content) = json_resp.get("choices")
                    .and_then(|c| c.as_array())
                    .and_then(|a| a.first())
                    .and_then(|ch| ch.get("message"))
                    .and_then(|m| m.get("content"))
                    .and_then(|ct| ct.as_str())
                {
                    let cleaned = clean_json_codeblock(content);
                    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&cleaned) {
                        if parsed.is_object() {
                            return parsed;
                        }
                    }
                }
            }
        }
    }

    extract_mcp_arguments(schema, message)
}

fn clean_json_codeblock(s: &str) -> String {
    let t = s.trim();
    if t.starts_with("```") {
        let after = t.trim_start_matches('`');
        let after = if after.starts_with("json") { &after[4..] } else { after };
        if let Some(end) = after.rfind("```") {
            return after[..end].trim().to_string();
        }
    }
    t.to_string()
}

/// Extract arguments for an MCP tool based on its JSON Schema and the user's message
pub fn extract_mcp_arguments(schema: &serde_json::Value, message: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    let props = schema.get("properties").and_then(|p| p.as_object());

    if let Some(props_map) = props {
        let ml = message.to_lowercase();
        for (prop_name, prop_spec) in props_map {
            let prop_type = prop_spec.get("type").and_then(|t| t.as_str()).unwrap_or("string");

            // Heuristic A: Keyboard shortcut detection (e.g. for Shortcut tool)
            if prop_name == "shortcut" || prop_name.contains("shortcut") {
                if ml.contains("تب جدید") || ml.contains("new tab") || ml.contains("یک تب") || ml.contains("باز کردن تب") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+t"));
                    continue;
                } else if ml.contains("بستن تب") || ml.contains("close tab") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+w"));
                    continue;
                } else if ml.contains("کپی") || ml.contains("copy") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+c"));
                    continue;
                } else if ml.contains("پیست") || ml.contains("چسباندن") || ml.contains("paste") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+v"));
                    continue;
                } else if ml.contains("انتخاب همه") || ml.contains("select all") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+a"));
                    continue;
                } else if ml.contains("سوئیچ") || ml.contains("تغییر پنجره") || ml.contains("alt tab") {
                    map.insert(prop_name.clone(), serde_json::json!("alt+tab"));
                    continue;
                } else if ml.contains("رفرش") || ml.contains("بازخوانی") || ml.contains("refresh") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+r"));
                    continue;
                } else if ml.contains("تمام صفحه") || ml.contains("fullscreen") {
                    map.insert(prop_name.clone(), serde_json::json!("f11"));
                    continue;
                } else if ml.contains("تسکت منیجر") || ml.contains("مدیریت وظایف") || ml.contains("task manager") {
                    map.insert(prop_name.clone(), serde_json::json!("ctrl+shift+esc"));
                    continue;
                }
            }

            // Heuristic B: Application name detection (e.g. for App / Process tools)
            if prop_name == "name" || prop_name == "executable" || prop_name == "app" {
                if ml.contains("firefox") || ml.contains("فایرفاکس") {
                    map.insert(prop_name.clone(), serde_json::json!("firefox"));
                    continue;
                } else if ml.contains("chrome") || ml.contains("کروم") {
                    map.insert(prop_name.clone(), serde_json::json!("chrome"));
                    continue;
                } else if ml.contains("edge") || ml.contains("ایج") {
                    map.insert(prop_name.clone(), serde_json::json!("msedge"));
                    continue;
                } else if ml.contains("notepad") || ml.contains("نوت پد") || ml.contains("یادداشت") {
                    map.insert(prop_name.clone(), serde_json::json!("notepad"));
                    continue;
                } else if ml.contains("explorer") || ml.contains("اکسپلورر") {
                    map.insert(prop_name.clone(), serde_json::json!("explorer"));
                    continue;
                } else if ml.contains("calc") || ml.contains("ماشین حساب") {
                    map.insert(prop_name.clone(), serde_json::json!("calc"));
                    continue;
                }
            }

            // Heuristic C: Application mode (e.g. for App tool)
            if prop_name == "mode" {
                if let Some(enum_vals) = prop_spec.get("enum").and_then(|e| e.as_array()) {
                    let mut matched_mode = None;
                    if (ml.contains("باز") || ml.contains("اجرا") || ml.contains("launch") || ml.contains("open"))
                        && enum_vals.iter().any(|v| v.as_str() == Some("launch")) {
                        matched_mode = Some("launch");
                    } else if (ml.contains("سوئیچ") || ml.contains("برو روی") || ml.contains("برو توی") || ml.contains("توی") || ml.contains("switch") || ml.contains("focus"))
                        && enum_vals.iter().any(|v| v.as_str() == Some("switch")) {
                        matched_mode = Some("switch");
                    }
                    if let Some(m) = matched_mode {
                        map.insert(prop_name.clone(), serde_json::json!(m));
                        continue;
                    }
                }
            }

            // 1. Check for enum values in message
            if let Some(enum_vals) = prop_spec.get("enum").and_then(|e| e.as_array()) {
                let ml = message.to_lowercase();
                let mut matched_enum = None;
                for ev in enum_vals {
                    if let Some(ev_str) = ev.as_str() {
                        let ev_lower = ev_str.to_lowercase();
                        if ml.contains(&ev_lower) {
                            matched_enum = Some(ev_str.to_string());
                            break;
                        }
                        if (ev_lower.contains("elect") && (ml.contains("الکترون") || ml.contains("دیجیتال") || ml.contains("گوشی") || ml.contains("فروشگاه")))
                            || (ev_lower.contains("jewel") && (ml.contains("جواهر") || ml.contains("طلا") || ml.contains("نقره")))
                            || (ev_lower.contains("men") && (ml.contains("مردانه") || ml.contains("پسرانه")))
                            || (ev_lower.contains("women") && (ml.contains("زنانه") || ml.contains("دخترانه")))
                        {
                            matched_enum = Some(ev_str.to_string());
                            break;
                        }
                    }
                }
                // Fallback to first valid enum option if no specific enum was mentioned
                if matched_enum.is_none() {
                    if let Some(first_ev) = enum_vals.first().and_then(|v| v.as_str()) {
                        matched_enum = Some(first_ev.to_string());
                    }
                }
                if let Some(chosen) = matched_enum {
                    map.insert(prop_name.clone(), serde_json::json!(chosen));
                    continue;
                }
            }

            if map.contains_key(prop_name) {
                continue;
            }

            // 2. If it's a URL or link property
            if prop_name.contains("url") || prop_name.contains("link") {
                for word in message.split_whitespace() {
                    let w = word.trim_matches(|c: char| c == '"' || c == '\'' || c == '`' || c == '(' || c == ')' || c == '<' || c == '>');
                    if w.starts_with("http://") || w.starts_with("https://") || w.starts_with("www.") {
                        map.insert(prop_name.clone(), serde_json::json!(w));
                        break;
                    }
                }
            }

            if map.contains_key(prop_name) {
                continue;
            }

            // 3. String properties like question, text, query, prompt
            if prop_type == "string" {
                let quoted = crate::decision::quoted_args(message);
                if !quoted.is_empty() {
                    map.insert(prop_name.clone(), serde_json::json!(quoted[0]));
                }
            }
        }

        // 4. Ensure all required properties are satisfied
        if let Some(req_arr) = schema.get("required").and_then(|r| r.as_array()) {
            for req_key in req_arr.iter().filter_map(|k| k.as_str()) {
                if !map.contains_key(req_key) {
                    if let Some(spec) = props_map.get(req_key) {
                        if let Some(enum_vals) = spec.get("enum").and_then(|e| e.as_array()) {
                            if let Some(first_ev) = enum_vals.first().and_then(|v| v.as_str()) {
                                map.insert(req_key.to_string(), serde_json::json!(first_ev));
                            }
                        } else {
                            let p_type = spec.get("type").and_then(|t| t.as_str()).unwrap_or("string");
                            match p_type {
                                "number" | "integer" => { map.insert(req_key.to_string(), serde_json::json!(1)); }
                                "boolean" => { map.insert(req_key.to_string(), serde_json::json!(true)); }
                                _ => {
                                    let cleaned = clean_mcp_prompt(message);
                                    let val = if cleaned.is_empty() { "default".to_string() } else { cleaned };
                                    map.insert(req_key.to_string(), serde_json::json!(val));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Fallback: only apply text fallback if there is an explicit required string property
        if map.is_empty() && !props_map.is_empty() {
            let req_keys = schema.get("required").and_then(|r| r.as_array());
            let has_required = req_keys.map_or(false, |r| !r.is_empty());
            if has_required {
                let (single_key, single_spec) = props_map.iter().next().unwrap();
                if let Some(enum_vals) = single_spec.get("enum").and_then(|e| e.as_array()) {
                    if let Some(first_ev) = enum_vals.first().and_then(|v| v.as_str()) {
                        map.insert(single_key.clone(), serde_json::json!(first_ev));
                    }
                } else {
                    let p_type = single_spec.get("type").and_then(|t| t.as_str()).unwrap_or("string");
                    if p_type == "string" {
                        let cleaned = clean_mcp_prompt(message);
                        map.insert(single_key.clone(), serde_json::json!(cleaned));
                    }
                }
            }
        }
    }

    serde_json::Value::Object(map)
}

fn clean_mcp_prompt(msg: &str) -> String {
    let mut s = msg.trim().to_string();
    let prefixes = [
        "با ابزار mcp", "با ابزار", "با استفاده از", "لطفا", "بپرس", "بگو", "نمایش بده",
        "create with mcp", "using mcp", "with mcp", "ask", "tell me", "show me", "generate",
    ];
    for p in prefixes {
        if let Some(stripped) = s.strip_prefix(p) {
            s = stripped.trim().to_string();
        }
    }
    s
}
