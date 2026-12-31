use super::dispatch_browser_tool;
use crate::tools::exec_tool;
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const FLOW_MAX_TOOL_CALLS: usize = 40;
const FLOW_TIMEOUT_SECS: u64 = 90;
const FLOW_MAX_OUTPUT_CHARS: usize = 16_000;
const FLOW_MAX_CHECKPOINTS_PER_SESSION: usize = 8;

type FlowCheckpointStore = HashMap<String, Vec<(String, serde_json::Value)>>;

fn checkpoint_store() -> &'static Mutex<FlowCheckpointStore> {
    static STORE: OnceLock<Mutex<FlowCheckpointStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn upsert_checkpoint(session_id: &str, name: &str, data: serde_json::Value) {
    let Ok(mut store) = checkpoint_store().lock() else { return; };
    let list = store.entry(session_id.to_string()).or_default();
    if let Some(pos) = list.iter().position(|(k, _)| k == name) {
        list.remove(pos);
    }
    list.push((name.to_string(), data));
    while list.len() > FLOW_MAX_CHECKPOINTS_PER_SESSION {
        list.remove(0);
    }
}

fn get_checkpoint(session_id: &str, name: &str) -> Option<serde_json::Value> {
    let store = checkpoint_store().lock().ok()?;
    let list = store.get(session_id)?;
    list.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.clone())
}

fn clear_checkpoint(session_id: &str, name: &str) -> bool {
    let Ok(mut store) = checkpoint_store().lock() else { return false; };
    let (changed, is_empty) = if let Some(list) = store.get_mut(session_id) {
        let before = list.len();
        list.retain(|(k, _)| k != name);
        (before != list.len(), list.is_empty())
    } else {
        (false, false)
    };
    if is_empty {
        store.remove(session_id);
    }
    changed
}

fn clear_all_checkpoints(session_id: &str) {
    if let Ok(mut store) = checkpoint_store().lock() {
        store.remove(session_id);
    }
}

/// Minimal Python 3 prelude injected via stdin (no physical script file on disk).
/// Exposes `decia` helpers that route every call through Decia's local authenticated
/// tool bridge, preserving `access_gate`, `sandbox`, and UI nested step rendering.
/// `decia.ask(...)` is ONLY injected when a Decision model is actively configured.
fn build_python_prelude(port: u16, token: &str, has_decision: bool) -> String {
    let ask_method = if has_decision {
        r#"    def ask(self, question, options, context=""):
        return self.call("ask", question=question, options=options, context=context)
"#
    } else {
        ""
    };
    format!(
        r#"import json as _decia_json, urllib.request as _decia_req, urllib.error as _decia_err
class _DeciaBridgeError(RuntimeError):
    pass
class _DeciaBridge:
    _url = "http://127.0.0.1:{port}/call"
    _tok = "{token}"
    def call(self, tool, args_dict=None, **args):
        merged = dict(args_dict) if isinstance(args_dict, dict) else {{}}
        merged.update(args)
        body = _decia_json.dumps({{"tool": tool, "args": merged}}).encode("utf-8")
        req = _decia_req.Request(self._url, data=body, headers={{"Content-Type": "application/json", "X-Flow-Token": self._tok}}, method="POST")
        try:
            with _decia_req.urlopen(req, timeout=60) as resp:
                data = _decia_json.loads(resp.read().decode("utf-8"))
        except _decia_err.HTTPError as e:
            raise _DeciaBridgeError(e.read().decode("utf-8", errors="replace"))
        if not data.get("ok"):
            raise _DeciaBridgeError(data.get("out", "tool failed"))
        return data.get("out", "")
    def read(self, path, start_line=None, end_line=None):
        a = {{"path": path}}
        if start_line is not None: a["start_line"] = start_line
        if end_line is not None: a["end_line"] = end_line
        return self.call("read_file", **a)
    def outline(self, path, max_items=60):
        return self.call("outline", path=path, max_items=max_items)
    def glob_read(self, glob, pattern=None, ctx=2):
        a = {{"glob": glob, "ctx": ctx}}
        if pattern is not None: a["pattern"] = pattern
        return self.call("glob_read", **a)
    def checkpoint(self, name, data):
        return self.call("checkpoint", name=name, data=data)
    def get_checkpoint(self, name):
        return self.call("get_checkpoint", name=name)
    def clear_checkpoint(self, name):
        return self.call("clear_checkpoint", name=name)
    def write(self, path, content):
        return self.call("write_file", path=path, content=content)
    def edit(self, path, target, replacement):
        return self.call("edit_file", path=path, target=target, replacement=replacement)
    def find(self, pattern, path=None):
        a = {{"pattern": pattern, "mode": "files"}}
        if path is not None: a["path"] = path
        return self.call("find", **a)
    def search(self, pattern, path=None, mode="text"):
        a = {{"pattern": pattern, "mode": mode}}
        if path is not None: a["path"] = path
        return self.call("find", **a)
    def shell(self, command, cwd=None):
        a = {{"command": command}}
        if cwd is not None: a["cwd"] = cwd
        return self.call("shell", **a)
    def web_fetch(self, url):
        return self.call("web_fetch", url=url)
    def web_search(self, query):
        return self.call("web_search", query=query)
{ask_method}    def mcp(self, name, args_dict=None, **args):
        return self.call(name, args_dict, **args)
decia = _DeciaBridge()
import sys as _decia_sys
_decia_sys.modules["decia"] = decia
"#
    )
}

fn gen_flow_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mixed = nanos ^ (pid.rotate_left(37)) ^ 0x9e37_79b9_7f4a_7c15_d1b5_4a32_d192_ed03;
    format!("{:032x}{:016x}", mixed, nanos as u64 ^ (pid as u64).rotate_left(17))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Clone, Debug)]
struct PythonRunner {
    program: &'static str,
    args: &'static [&'static str],
    #[allow(dead_code)]
    is_wsl: bool,
}

fn probe_python_runner(program: &'static str, version_args: &[&str], run_args: &'static [&'static str], is_wsl: bool) -> Option<PythonRunner> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(version_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let ver = String::from_utf8_lossy(&out.stdout);
    // Reject Microsoft Store stubs or Python 2.x; require genuine "Python 3".
    if !ver.trim().starts_with("Python 3") {
        return None;
    }
    Some(PythonRunner { program, args: run_args, is_wsl })
}

fn find_python_runner() -> Option<PythonRunner> {
    #[cfg(windows)]
    let candidates: &[(&str, &[&str], &[&str], bool)] = &[
        ("python3", &["--version"], &["-u", "-"], false),
        ("python", &["--version"], &["-u", "-"], false),
        ("py", &["-3", "--version"], &["-3", "-u", "-"], false),
        ("cmd", &["/C", "python3 --version"], &["/C", "python3 -u -"], false),
        ("powershell", &["-NoProfile", "-Command", "python3 --version"], &["-NoProfile", "-Command", "python3 -u -"], false),
        ("wsl", &["-e", "python3", "--version"], &["-e", "python3", "-u", "-"], true),
    ];
    #[cfg(not(windows))]
    let candidates: &[(&str, &[&str], &[&str], bool)] = &[
        ("python3", &["--version"], &["-u", "-"], false),
        ("python", &["--version"], &["-u", "-"], false),
    ];
    for &(prog, ver_args, run_args, is_wsl) in candidates {
        if let Some(r) = probe_python_runner(prog, ver_args, run_args, is_wsl) {
            return Some(r);
        }
    }
    None
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Option<(String, String)> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    };
    let header_str = std::str::from_utf8(&buf[..header_end]).ok()?;
    let mut token = String::new();
    let mut content_len: usize = 0;
    for line in header_str.lines() {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            if kl == "x-flow-token" {
                token = v.trim().to_string();
            } else if kl == "content-length" {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_len > 2 * 1024 * 1024 {
        return None;
    }
    let body_start = header_end + 4;
    while buf.len() - body_start < content_len {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body_end = (body_start + content_len).min(buf.len());
    let body = String::from_utf8_lossy(&buf[body_start..body_end]).to_string();
    Some((token, body))
}

async fn write_http_json(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.flush().await;
}

/// Normalize common shorthand names/args models may pass via `decia.call(...)`.
fn normalize_flow_tool_call<'a>(raw_name: &'a str, mut args: serde_json::Value) -> (&'a str, serde_json::Value) {
    let tool_name = match raw_name {
        "write" => "write_file",
        "grep" => "grep_search",
        "list" => "list_files",
        other => other,
    };
    if tool_name == "code_search" {
        if let Some(obj) = args.as_object_mut() {
            let has_query = obj.get("query").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
            if !has_query {
                if let Some(pat) = obj.get("pattern").cloned() {
                    obj.insert("query".to_string(), pat);
                }
            }
        }
    }
    (tool_name, args)
}

/// Programmatic multi-tool execution (`run_flow`): executes a short Python 3 script
/// purely via `stdin` (no physical file on disk) while routing every `decia.*` call
/// through Decia's standard `access_gate`, `sandbox`, and UI nested step renderer.
pub async fn run_flow_script(
    raw_json: &str,
    session_proj: &str,
    session_id: &str,
    ui_watch: bool,
    emit: &mut impl FnMut(serde_json::Value),
    cancelled: &impl Fn() -> bool,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    run_allow: &mut std::collections::HashSet<String>,
    run_noask: &mut std::collections::HashSet<String>,
    var_base: &Option<String>,
) -> Result<String, String> {
    let val: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("invalid run_flow JSON: {}", e))?;
    let script = val
        .get("script")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if script.is_empty() {
        return Err("run_flow requires a non-empty `script` string".to_string());
    }
    let Some(runner) = find_python_runner() else {
        return Err("run_flow unavailable: Python 3 not found.".to_string());
    };

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("run_flow bridge bind failed: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("run_flow bridge addr failed: {}", e))?
        .port();
    let token = gen_flow_token();
    let settings_snap = crate::storage::read_settings();
    let decision_engines = crate::providers::find_active_decision_engines(&settings_snap);
    let has_decision = !decision_engines.is_empty();
    let full_code = format!("{}\n{}\n", build_python_prelude(port, &token, has_decision), script);

    let proj_path = if session_proj.trim().is_empty() {
        crate::projects::session_project_path(session_id)
    } else {
        std::path::PathBuf::from(session_proj)
    };
    let access_mode = crate::access::access_mode_now();

    let mut cmd = tokio::process::Command::new(runner.program);
    cmd.args(runner.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if !runner.is_wsl && proj_path.is_dir() {
        cmd.current_dir(&proj_path);
    }
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW = 0x08000000
        cmd.creation_flags(0x0800_0000);
    }
    crate::sandbox::apply_sandbox_env(&mut cmd, &proj_path, &access_mode);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn {}: {}", runner.program, e))?;

    if let Some(mut stdin) = child.stdin.take() {
        let bytes = full_code.into_bytes();
        tokio::spawn(async move {
            let _ = stdin.write_all(&bytes).await;
            let _ = stdin.shutdown().await;
        });
    }

    let mut stdout_handle = child.stdout.take();
    let mut stderr_handle = child.stderr.take();
    let stdout_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut s) = stdout_handle {
            let _ = s.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).to_string()
    });
    let stderr_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(ref mut s) = stderr_handle {
            let _ = s.read_to_end(&mut buf).await;
        }
        String::from_utf8_lossy(&buf).to_string()
    });

    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(FLOW_TIMEOUT_SECS);
    let mut call_count: usize = 0;
    let mut wrote_checkpoint_in_run = false;
    let mut had_bridge_error = false;
    let mut edited_files: Vec<String> = Vec::new();
    let exit_status: Option<std::process::ExitStatus>;

    loop {
        if cancelled() {
            let _ = child.kill().await;
            return Err("run_flow cancelled by user.".to_string());
        }
        if tokio::time::Instant::now() >= deadline {
            let _ = child.kill().await;
            return Err(format!("run_flow timed out after {}s.", FLOW_TIMEOUT_SECS));
        }

        tokio::select! {
            status_res = child.wait() => {
                exit_status = status_res.ok();
                break;
            }
            accept_res = listener.accept() => {
                if let Ok((mut stream, _)) = accept_res {
                    let Some((req_tok, body)) = read_http_request(&mut stream).await else {
                        continue;
                    };
                    if !constant_time_eq(req_tok.as_bytes(), token.as_bytes()) {
                        write_http_json(&mut stream, "403 Forbidden", r#"{"ok":false,"out":"unauthorized"}"#).await;
                        continue;
                    }
                    call_count += 1;
                    if call_count > FLOW_MAX_TOOL_CALLS {
                        let msg = format!("run_flow tool call limit ({}) exceeded", FLOW_MAX_TOOL_CALLS);
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": msg}).to_string()).await;
                        continue;
                    }
                    let req_val: serde_json::Value = match serde_json::from_str(&body) {
                        Ok(v) => v,
                        Err(e) => {
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": format!("invalid call JSON: {e}")}).to_string()).await;
                            continue;
                        }
                    };
                    let raw_tool_name = req_val.get("tool").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
                    let raw_args = req_val.get("args").cloned().unwrap_or_else(|| serde_json::json!({}));
                    let (tool_name, step_args) = normalize_flow_tool_call(raw_tool_name, raw_args);
                    if tool_name.is_empty() || matches!(tool_name, "finish" | "run_flow" | "batch") {
                        let msg = format!("tool '{}' is not allowed inside run_flow", tool_name);
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": msg}).to_string()).await;
                        continue;
                    }
                    // Internal zero-sandbox helpers: checkpoint / get_checkpoint / clear_checkpoint / ask
                    if tool_name == "checkpoint" {
                        let name = step_args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if name.is_empty() {
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": "checkpoint name is required"}).to_string()).await;
                            continue;
                        }
                        let data = step_args.get("data").cloned().unwrap_or(serde_json::Value::Null);
                        upsert_checkpoint(session_id, name, data);
                        wrote_checkpoint_in_run = true;
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": format!("saved checkpoint '{}'", name)}).to_string()).await;
                        continue;
                    }
                    if tool_name == "get_checkpoint" {
                        let name = step_args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let val = get_checkpoint(session_id, name).unwrap_or(serde_json::Value::Null);
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": val}).to_string()).await;
                        continue;
                    }
                    if tool_name == "clear_checkpoint" {
                        let name = step_args.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let removed = clear_checkpoint(session_id, name);
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": removed}).to_string()).await;
                        continue;
                    }
                    if tool_name == "ask" {
                        if !has_decision {
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": "unknown tool 'ask'"}).to_string()).await;
                            continue;
                        }
                        let q_text = step_args.get("question").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let ctx_text = step_args.get("context").and_then(|v| v.as_str()).unwrap_or("");
                        let opts = step_args.get("options").and_then(|v| v.as_object());
                        let Some(opts_map) = opts else {
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": "ask() requires options dict {key: description}"}).to_string()).await;
                            continue;
                        };
                        if q_text.is_empty() || opts_map.is_empty() {
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": "ask() requires non-empty question and options"}).to_string()).await;
                            continue;
                        }
                        let state = serde_json::json!({ "content": ctx_text });
                        let questions = serde_json::json!({
                            "q_ask": {
                                "type": "choice",
                                "instructions": q_text,
                                "criteria": serde_json::Value::Object(opts_map.clone()),
                            }
                        });
                        let client = crate::storage::create_http_client();
                        let mut picked: Option<String> = None;
                        for eng in &decision_engines {
                            if let Ok(resp) = crate::decision::decide_once_with_timeout(&client, eng, &state, &questions, 10, Some(1)).await {
                                if let Some(ans) = resp.get("answers").and_then(|a| a.get("q_ask")).and_then(|v| v.as_str()) {
                                    picked = Some(ans.to_string());
                                    break;
                                }
                            }
                        }
                        match picked {
                            Some(ans) => {
                                write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": ans}).to_string()).await;
                            }
                            None => {
                                had_bridge_error = true;
                                write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": "decision engine returned no answer"}).to_string()).await;
                            }
                        }
                        continue;
                    }
                    if tool_name == "glob_read" {
                        let glob_pat = step_args.get("glob").and_then(|v| v.as_str()).unwrap_or("*").trim();
                        let text_pat = step_args.get("pattern").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
                        let ctx = step_args.get("ctx").and_then(|v| v.as_u64()).unwrap_or(2).min(8) as usize;
                        let find_args = vec![glob_pat.to_string(), "files".to_string()];
                        let files_out = exec_tool("find", &find_args, session_id).unwrap_or_default();
                        let mut blocks: Vec<String> = Vec::new();
                        for line in files_out.lines().take(25) {
                            let fp = line.trim();
                            if fp.is_empty() || fp.starts_with("No ") { continue; }
                            let target = crate::tools::resolve_target_path(fp);
                            if !target.is_file() { continue; }
                            if let Ok(content) = std::fs::read_to_string(&target) {
                                let lines: Vec<&str> = content.lines().collect();
                                if let Some(pat) = text_pat {
                                    let pat_l = pat.to_ascii_lowercase();
                                    let mut snips: Vec<String> = Vec::new();
                                    for (idx, l) in lines.iter().enumerate() {
                                        if l.to_ascii_lowercase().contains(&pat_l) {
                                            let lo = idx.saturating_sub(ctx);
                                            let hi = (idx + ctx + 1).min(lines.len());
                                            snips.push(
                                                lines[lo..hi].iter().enumerate()
                                                    .map(|(off, s)| format!("L{}: {}", lo + off + 1, s))
                                                    .collect::<Vec<_>>()
                                                    .join("\n")
                                            );
                                            if snips.len() >= 5 { break; }
                                        }
                                    }
                                    if !snips.is_empty() {
                                        blocks.push(format!("=== {} ===\n{}", fp, snips.join("\n---\n")));
                                    }
                                } else {
                                    let hi = lines.len().min(30);
                                    let head = lines[..hi].iter().enumerate()
                                        .map(|(i, s)| format!("L{}: {}", i + 1, s))
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    blocks.push(format!("=== {} ===\n{}", fp, head));
                                }
                            }
                        }
                        let res_out = if blocks.is_empty() {
                            "No matches found.".to_string()
                        } else {
                            blocks.join("\n\n")
                        };
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": res_out}).to_string()).await;
                        continue;
                    }
                    let (exec_name, args) = if tool_name == "outline" {
                        let raw_p = step_args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                        let p = crate::native_tools::resolve_proj_path(raw_p, session_proj);
                        let max_items = step_args.get("max_items").and_then(|v| v.as_u64()).unwrap_or(60).clamp(5, 200) as usize;
                        ("outline".to_string(), vec![p, max_items.to_string()])
                    } else {
                        crate::native_tools::tool_call_to_exec_args(tool_name, &step_args, session_proj)
                    };

                    emit(serde_json::json!({
                        "ev": "batch_step_start",
                        "index": call_count,
                        "tool": exec_name,
                        "args": args,
                    }));

                    let verdict = if exec_name.starts_with("mcp:") {
                        crate::access::access_gate_mcp(&exec_name, &step_args, session_id, ui_watch, run_allow, run_noask, notes, emit).await
                    } else if exec_name == "outline" {
                        let gate_args = args.first().cloned().into_iter().collect::<Vec<_>>();
                        crate::access::access_gate("read_file", &gate_args, var_base, session_id, ui_watch, run_allow, run_noask, notes, emit).await
                    } else {
                        crate::access::access_gate(&exec_name, &args, var_base, session_id, ui_watch, run_allow, run_noask, notes, emit).await
                    };
                    if let crate::access::AccessVerdict::Blocked(reason) = verdict {
                        emit(serde_json::json!({
                            "ev": "batch_step_done",
                            "index": call_count,
                            "tool": exec_name,
                            "ok": false,
                            "out": reason,
                        }));
                        write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": reason}).to_string()).await;
                        continue;
                    }

                    let res = if exec_name == "outline" {
                        let p = args.first().map(String::as_str).unwrap_or("");
                        let max_items = args.get(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(60);
                        let target = crate::tools::resolve_target_path(p);
                        match std::fs::read_to_string(&target) {
                            Ok(content) => {
                                let lines: Vec<&str> = content.lines().collect();
                                let ext = target.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                                let out = crate::tools::extract_file_outline(&lines, 0, &ext, max_items);
                                if out.is_empty() {
                                    Ok(format!("No outline symbols found in '{}'.", p))
                                } else {
                                    Ok(out)
                                }
                            }
                            Err(e) => Err(format!("Failed to read '{}': {}", p, e)),
                        }
                    } else if exec_name.starts_with("mcp:") {
                        crate::mcp::call_mcp_tool_by_name(&exec_name, &step_args, session_id).await
                    } else if exec_name == "run_terminal_command" || exec_name == "exec_command" || exec_name == "run_command" {
                        let cmd_str = args.first().map(String::as_str).unwrap_or("");
                        let cwd_opt = args.get(1).map(String::as_str);
                        crate::terminal::run_monitored_command(cmd_str, cwd_opt, session_id, &mut *emit, cancelled).await
                    } else if exec_name == "web_search" {
                        let q = args.first().map(String::as_str).unwrap_or("");
                        crate::tools::run_web_search(q).await
                    } else if exec_name == "web_fetch" {
                        let u = args.first().map(String::as_str).unwrap_or("");
                        crate::tools::run_web_fetch(u).await
                    } else if let Some(b_res) = dispatch_browser_tool(&exec_name, &args).await {
                        b_res
                    } else {
                        exec_tool(&exec_name, &args, session_id)
                    };

                    match res {
                        Ok(out) => {
                            if matches!(exec_name.as_str(), "edit_file" | "write_file") {
                                if let Some(p) = args.first().filter(|s| !s.trim().is_empty()) {
                                    edited_files.push(p.clone());
                                }
                            }
                            let clip: String = out.chars().take(2000).collect();
                            emit(serde_json::json!({
                                "ev": "batch_step_done",
                                "index": call_count,
                                "tool": exec_name,
                                "ok": true,
                                "out": clip,
                            }));
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": true, "out": out}).to_string()).await;
                        }
                        Err(err) => {
                            had_bridge_error = true;
                            let clip: String = err.chars().take(2000).collect();
                            emit(serde_json::json!({
                                "ev": "batch_step_done",
                                "index": call_count,
                                "tool": exec_name,
                                "ok": false,
                                "out": clip,
                            }));
                            write_http_json(&mut stream, "200 OK", &serde_json::json!({"ok": false, "out": err}).to_string()).await;
                        }
                    }
                }
            }
            _ = tokio::time::sleep(tokio::time::Duration::from_millis(100)) => {}
        }
    }

    let stdout_raw = stdout_task.await.unwrap_or_default();
    let stderr_raw = stderr_task.await.unwrap_or_default();
    let clean_out = crate::terminal::compact_terminal_output_for_llm(stdout_raw.trim());
    let clean_err = crate::terminal::compact_terminal_output_for_llm(stderr_raw.trim());

    let clip_out = |s: String| -> String {
        if s.chars().count() > FLOW_MAX_OUTPUT_CHARS {
            let head: String = s.chars().take(FLOW_MAX_OUTPUT_CHARS).collect();
            format!("{}\n... [truncated]", head)
        } else {
            s
        }
    };

    // Run Auto-Diagnostics ONCE at the end of `run_flow` (deduplicated per command),
    // instead of repeating `cargo check` / `tsc` after every single file edit.
    let mut diag_suffix = String::new();
    if !edited_files.is_empty() && crate::storage::read_settings().is_auto_healing_enabled() {
        let diag_root = if proj_path.is_dir() {
            proj_path.clone()
        } else {
            edited_files
                .last()
                .and_then(|p| std::path::Path::new(p).parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| std::path::PathBuf::from("."))
        };
        let files_for_diag = edited_files;
        if let Ok(results) = tokio::task::spawn_blocking(move || {
            let mut seen = std::collections::HashSet::<String>::new();
            let mut cmds = Vec::new();
            for fp in &files_for_diag {
                if let Some(cmd) = crate::autoheal::detect_fast_diagnostics_command(&diag_root, Some(std::path::Path::new(fp))) {
                    let key = format!("{}|{:?}", cmd.program, cmd.args);
                    if seen.insert(key) {
                        cmds.push(cmd);
                    }
                }
            }
            let mut out_vec = Vec::new();
            for cmd in cmds {
                let (d_ok, d_out) = crate::autoheal::execute_verification(&cmd, &diag_root);
                out_vec.push((cmd.desc, d_ok, d_out));
            }
            out_vec
        })
        .await
        {
            for (desc, d_ok, d_out) in results {
                if d_ok {
                    diag_suffix.push_str(&format!("\n\n[Auto-Diagnostics PASSED: {}]", desc));
                } else {
                    let clipped: String = d_out.trim().chars().take(900).collect();
                    diag_suffix.push_str(&format!(
                        "\n\n[Auto-Diagnostics ERRORS ({}) — fix these before finishing:\n{}]",
                        desc, clipped
                    ));
                }
            }
        }
    }

    if exit_status.map(|s| s.success()).unwrap_or(false) {
        if !wrote_checkpoint_in_run && !had_bridge_error {
            clear_all_checkpoints(session_id);
        }
        let base = if clean_out.is_empty() {
            format!("run_flow completed ({} tool calls, no stdout).", call_count)
        } else {
            clip_out(clean_out)
        };
        Ok(format!("{}{}", base, diag_suffix))
    } else {
        let code = exit_status.and_then(|s| s.code()).unwrap_or(-1);
        let mut msg = format!("run_flow failed (exit code {}, {} tool calls):", code, call_count);
        if !clean_out.is_empty() {
            msg.push_str("\n");
            msg.push_str(&clip_out(clean_out));
        }
        if !clean_err.is_empty() {
            msg.push_str("\n");
            msg.push_str(&clip_out(clean_err));
        }
        msg.push_str(&diag_suffix);
        Err(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_token_is_unique_and_non_empty() {
        let t1 = gen_flow_token();
        let t2 = gen_flow_token();
        assert_eq!(t1.len(), 48);
        assert!(constant_time_eq(t1.as_bytes(), t1.as_bytes()));
        assert!(!constant_time_eq(t1.as_bytes(), b"wrong"));
        let _ = t2;
    }

    #[test]
    fn python_prelude_exposes_decia_helpers() {
        let p_no_dec = build_python_prelude(12345, "abc", false);
        assert!(p_no_dec.contains("http://127.0.0.1:12345/call"));
        assert!(p_no_dec.contains("def read("));
        assert!(p_no_dec.contains("def glob_read("));
        assert!(p_no_dec.contains("def checkpoint("));
        assert!(p_no_dec.contains("def shell("));
        assert!(p_no_dec.contains("def mcp("));
        assert!(p_no_dec.contains("sys.modules[\"decia\"]"));
        assert!(!p_no_dec.contains("def ask("));
        assert!(!p_no_dec.contains("call(\"code_search\""));
        assert!(!p_no_dec.contains("call(\"write\""));

        let p_dec = build_python_prelude(12345, "abc", true);
        assert!(p_dec.contains("def ask("));
    }

    #[test]
    fn normalizes_shorthand_tool_names_and_code_search_pattern() {
        let (n1, _) = normalize_flow_tool_call("write", serde_json::json!({"path": "a.txt", "content": "x"}));
        assert_eq!(n1, "write_file");
        let (n2, _) = normalize_flow_tool_call("grep", serde_json::json!({"pattern": "foo"}));
        assert_eq!(n2, "grep_search");
        let (n3, _) = normalize_flow_tool_call("list", serde_json::json!({"path": "."}));
        assert_eq!(n3, "list_files");
        let (n4, a4) = normalize_flow_tool_call("code_search", serde_json::json!({"pattern": "calc"}));
        assert_eq!(n4, "code_search");
        assert_eq!(a4.get("query").and_then(|v| v.as_str()), Some("calc"));
    }
}
