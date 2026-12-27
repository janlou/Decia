use std::fs;
use serde::Deserialize;
use crate::storage::read_settings;
use crate::decision::normalize_path;

#[derive(Deserialize)]
pub struct AccessLevelQuery {
    pub level: String,
}

#[derive(Deserialize)]
pub struct AccessAnswerQuery {
    pub ask_id: String,
    pub answer: String,
}

/* ---- user interruption: every run registers an Arc<AtomicBool> under its
   run_id; POST /api/agent/cancel flips the flag and the flow stops at the
   next checkpoint (stage gate, before/after each exec, verify, chat) ---- */
pub fn cancels() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn register_cancel(run_id: &Option<String>) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    let id = run_id.as_deref()?.trim();
    if id.is_empty() { return None; }
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut m = cancels().lock().unwrap();
    // bounded map: drop stale entries so long sessions cannot grow it forever
    while m.len() >= 64 {
        if let Some(k) = m.keys().next().cloned() { m.remove(&k); } else { break; }
    }
    m.insert(id.to_string(), flag.clone());
    Some(flag)
}

pub fn unregister_cancel(run_id: &Option<String>) {
    if let Some(id) = run_id.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        cancels().lock().unwrap().remove(id);
    }
}

/* session-indexed cancel registry so both manual runs and automation runs can be
   reliably cancelled by session_id (e.g. from agent_cancel or DAP global hotkey) */
pub fn session_cancels() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicBool>>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn register_session_cancel(session_id: &str, flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let sid = session_id.trim();
    if sid.is_empty() { return; }
    if let Ok(mut m) = session_cancels().lock() {
        m.insert(sid.to_string(), flag);
    }
}

pub fn unregister_session_cancel(session_id: &str) {
    let sid = session_id.trim();
    if sid.is_empty() { return; }
    if let Ok(mut m) = session_cancels().lock() {
        m.remove(sid);
    }
}

pub fn cancel_session(session_id: &str) -> bool {
    let sid = session_id.trim();
    if sid.is_empty() { return false; }
    let mut hit = false;
    if let Ok(m) = session_cancels().lock() {
        if let Some(flag) = m.get(sid) {
            flag.store(true, std::sync::atomic::Ordering::Relaxed);
            hit = true;
        }
    }
    // Also cancel any active DAP action for that session immediately.
    crate::dap::cancel_session_dap_action(sid);
    hit
}

/* the preclear-skip flag uses its own registry key ('<run_id>:preclear') so a
   run carries two independent signals: interrupt (stop everything) and
   skip-verify (execute the previewed decision right away, no LLM wait) */
pub fn register_skip(run_id: &Option<String>) -> Option<std::sync::Arc<std::sync::atomic::AtomicBool>> {
    let id = run_id.as_deref()?.trim();
    if id.is_empty() { return None; }
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut m = cancels().lock().unwrap();
    m.insert(format!("{}:preclear", id), flag.clone());
    Some(flag)
}

pub fn unregister_skip(run_id: &Option<String>) {
    if let Some(id) = run_id.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
        cancels().lock().unwrap().remove(&format!("{}:preclear", id));
    }
}

/* ==== AccessLevel — ONE central access gate ==============================
   Every tool call's path-bearing arguments are classified into the
   DIRECTORY they touch; the configured level is then applied mechanically:
     ask (default)  a directory NEVER seen before outside the agent's own
                    folder triggers ONE consent round (top-center banner):
                      Once  → granted for THIS run only
                      Allow → granted for the WHOLE session (in-process)
                      Deny  → the run proceeds WITHOUT write to that dir
                              (reads are unaffected)
     full           no gating at all
     restricted     ANY access outside the agent's own folder (read AND
                    write) is refused.
   Consent state is IN-PROCESS ONLY: session keys die with the agent
   restart — re-asking after a restart is a feature, not a bug. */
pub fn access_allow() -> &'static std::sync::Mutex<std::collections::HashMap<String, std::collections::HashSet<String>>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, std::collections::HashSet<String>>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/* pending consent asks: ask_id → oneshot answer channel ('once'|'allow'|'deny') */
pub fn access_asks() -> &'static std::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/* In-memory capability decision cache: (session_id, capability) -> bool (true = enabled, false = dismissed) */
pub fn capability_cache() -> &'static std::sync::Mutex<std::collections::HashMap<(String, String), bool>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<(String, String), bool>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/* pending capability asks: ask_id -> oneshot answer channel ('enable'|'dismiss') */
pub fn capability_asks() -> &'static std::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[derive(serde::Deserialize)]
pub struct CapabilityAnswerQuery {
    pub ask_id: String,
    pub answer: String, // "enable" | "dismiss"
    #[serde(default)]
    pub capability: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum CapabilityVerdict {
    Enabled,
    Dismissed,
}

pub async fn check_capability_gate(
    session_id: &str,
    capability: &str,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: &impl Fn() -> bool,
) -> CapabilityVerdict {
    let settings = read_settings();
    let is_enabled = match capability {
        "web_search" => settings.is_web_search_enabled(),
        "browser_automation" => settings.is_browser_automation_enabled(),
        _ => true,
    };
    if is_enabled {
        return CapabilityVerdict::Enabled;
    }

    // Check in-memory session cache for this turn/session
    {
        let cache = capability_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&ans) = cache.get(&(session_id.to_string(), capability.to_string())) {
            return if ans {
                CapabilityVerdict::Enabled
            } else {
                CapabilityVerdict::Dismissed
            };
        }
    }

    // Prompt user with 30s countdown notification
    let ask_id = format!("cap_ask_{}_{}", session_id, crate::sessions::now_ms());
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    capability_asks().lock().unwrap_or_else(|e| e.into_inner()).insert(ask_id.clone(), tx);

    let (name_en, name_fa) = match capability {
        "web_search" => ("Web Search", "جستجوی وب"),
        "browser_automation" => ("Browser Automation", "اتوماسیون مرورگر"),
        _ => (capability, capability),
    };

    emit(serde_json::json!({
        "ev": "capability_ask",
        "ask_id": ask_id,
        "capability": capability,
        "name_en": name_en,
        "name_fa": name_fa,
        "timeout_sec": 30
    }));

    let start = tokio::time::Instant::now();
    let timeout_dur = tokio::time::Duration::from_secs(30);

    let mut rx = rx;
    let answer = loop {
        if cancel() {
            break "dismiss".to_string();
        }
        if start.elapsed() >= timeout_dur {
            break "dismiss".to_string();
        }
        match rx.try_recv() {
            Ok(ans) => break ans,
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
            }
            Err(_) => break "dismiss".to_string(),
        }
    };

    capability_asks().lock().unwrap_or_else(|e| e.into_inner()).remove(&ask_id);

    if answer == "enable" {
        let mut s = read_settings();
        match capability {
            "web_search" => s.web_search_enabled = Some(true),
            "browser_automation" => s.browser_automation_enabled = Some(true),
            _ => {}
        }
        crate::storage::write_settings(&s);
        capability_cache().lock().unwrap_or_else(|e| e.into_inner()).insert((session_id.to_string(), capability.to_string()), true);
        emit(serde_json::json!({
            "ev": "capability_reply",
            "ask_id": ask_id,
            "status": "enabled"
        }));
        CapabilityVerdict::Enabled
    } else {
        capability_cache().lock().unwrap_or_else(|e| e.into_inner()).insert((session_id.to_string(), capability.to_string()), false);
        emit(serde_json::json!({
            "ev": "capability_reply",
            "ask_id": ask_id,
            "status": "dismissed"
        }));
        CapabilityVerdict::Dismissed
    }
}

pub fn access_mode_now() -> String {
    read_settings()
        .access_level
        .map(|x| x.trim().to_lowercase())
        .filter(|x| ["ask", "full", "restricted"].contains(&x.as_str()))
        .unwrap_or_else(|| "ask".to_string())
}

pub fn env_cwd() -> String {
    std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default()
}

/* path comparison: canonicalized through unified sandbox engine (defeats symlinks,
   Windows junctions, 8.3 short names, WSL /mnt/<drive>, and '..' traversal) */
pub fn norm_path_cmp(s: &str) -> String {
    let cleaned = crate::tools::clean_path_input(s);
    crate::sandbox::canonical_cmp_string(&cleaned, None)
}

pub fn path_inside(path: &str, dir: &str) -> bool {
    let c_path = crate::tools::clean_path_input(path);
    let c_dir = crate::tools::clean_path_input(dir);
    crate::sandbox::canonical_path_inside(&c_path, &c_dir)
}

pub fn join_abs(base: &str, sub: &str) -> String {
    format!(
        "{}{}",
        base.trim_end_matches(['/', '\\']),
        if sub.starts_with('/') { sub.to_string() } else { format!("/{}", sub) }
    )
}

/// absolute-ize a path candidate against the resolved base dir or the cwd
pub fn access_abs(p: &str, base: &Option<String>) -> String {
    let t = crate::tools::clean_path_input(p).replace('\\', "/");
    if t.starts_with('/') || t.chars().count() >= 2 && t.as_bytes()[1] == b':' {
        return t;
    }
    if let Some(b) = base {
        if !b.trim().is_empty() {
            return join_abs(b.trim(), &t);
        }
    }
    let cwd = env_cwd();
    if cwd.is_empty() {
        t
    } else {
        join_abs(&cwd, &t)
    }
}

/// map ONE argument onto the directory it actually touches: an existing file
/// collapses to its parent, an existing dir is itself, a non-existent path
/// climbs to the nearest existing ancestor, a bare leaf name anchors to the
/// resolved base dir (or cwd) — ONE generic rule for EVERY tool
pub fn access_scope_dir(arg: &str, base: &Option<String>) -> Option<String> {
    let cleaned = crate::tools::clean_path_input(arg);
    let raw = cleaned.as_str();
    if raw.is_empty() {
        return None;
    }
    let mut cand = normalize_path(raw);
    if cand.is_empty() {
        return None;
    }
    let os_cand = crate::tools::resolve_target_path(&cand).to_string_lossy().into_owned();
    if fs::metadata(&os_cand).is_err() {
        cand = access_abs(&cand, base);
    }
    let mut cur = cand;
    for _ in 0..8 {
        let os_cur = crate::tools::resolve_target_path(&cur).to_string_lossy().into_owned();
        match fs::metadata(&os_cur) {
            Ok(m) => {
                if m.is_dir() {
                    return Some(cur);
                }
                return std::path::Path::new(&cur)
                    .parent()
                    .map(|p| p.display().to_string())
                    .filter(|x| !x.is_empty());
            }
            Err(_) => {
                let par = std::path::Path::new(&cur)
                    .parent()
                    .map(|p| p.display().to_string())
                    .filter(|x| !x.is_empty());
                match par {
                    Some(next) => cur = next,
                    None => return None,
                }
            }
        }
    }
    None
}

/* (dir, write-side?) pairs for a tool call — args[0] is the target of every
   tool; dest args of rename/copy are the SECOND write-side scope; content-
   shaped value args (text, query, find, replace) are never paths */
pub fn access_scopes(tool: &str, args: &[String], base: &Option<String>) -> Vec<(String, bool)> {
    if tool == "run_terminal_command" || tool == "exec_command" || tool == "run_command" {
        // exec_command takes a shell command line in args[0], NOT a file path.
        // Treating flags like /PID or /F as paths was causing false access asks.
        // Its target scope is its working directory:
        let mut out: Vec<(String, bool)> = Vec::new();
        let wd = base.clone().unwrap_or_else(env_cwd);
        if !wd.trim().is_empty() {
            if let Some(d) = access_scope_dir(&wd, &None) {
                out.push((d, true));
            }
        }
        return out;
    }

    if tool == "writer_read" {
        let mut out: Vec<(String, bool)> = Vec::new();
        let raw_json = args.first().map(String::as_str).unwrap_or("{}");
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_json) {
            if let Some(raw_p) = v.get("path").and_then(|x| x.as_str()).filter(|s| !s.trim().is_empty()) {
                let base_path = base.as_deref().map(std::path::Path::new);
                let resolved = crate::builtins::decia_writer::docx::resolve_writer_path_for_base(raw_p, base_path);
                if let Some(d) = access_scope_dir(&resolved.to_string_lossy(), base) {
                    out.push((d, false));
                }
            }
        }
        return out;
    }

    if tool == "writer_edit" {
        let mut out: Vec<(String, bool)> = Vec::new();
        let raw_json = args.first().map(String::as_str).unwrap_or("{}");
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_json) {
            if let Some(pipe) = v.get("pipeline").and_then(|x| x.as_str()) {
                let write_op = pipe.to_ascii_lowercase().contains("save(")
                    || pipe.to_ascii_lowercase().contains("export_html(");
                if let Some(start) = pipe.find("open(").or_else(|| pipe.find("new(")) {
                    let after = &pipe[start..];
                    if let Some(q1) = after.find('"').or_else(|| after.find('\'')) {
                        let qchar = after.as_bytes()[q1] as char;
                        if let Some(q2_rel) = after[q1 + 1..].find(qchar) {
                            let raw_p = &after[q1 + 1..q1 + 1 + q2_rel];
                            let base_path = base.as_deref().map(std::path::Path::new);
                            let resolved = crate::builtins::decia_writer::docx::resolve_writer_path_for_base(raw_p, base_path);
                            if let Some(d) = access_scope_dir(&resolved.to_string_lossy(), base) {
                                out.push((d, write_op));
                            }
                        }
                    }
                }
            }
        }
        return out;
    }

    if tool == "dap_fs" {
        let mut out: Vec<(String, bool)> = Vec::new();
        let raw_json = args.first().map(String::as_str).unwrap_or("{}");
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw_json) {
            let act = v.get("action").and_then(|x| x.as_str()).unwrap_or("").trim().to_ascii_lowercase();
            let write_op = matches!(act.as_str(), "mkdir" | "write_file" | "rename" | "move" | "copy" | "trash" | "delete" | "zip" | "unzip");
            let base_opt = v.get("base").and_then(|x| x.as_str());
            if let Some(raw_p) = v.get("path").and_then(|x| x.as_str()) {
                if let Some(resolved) = crate::dap::resolve_dap_fs_path_public(raw_p, base_opt) {
                    if let Some(d) = access_scope_dir(&resolved, &None) {
                        out.push((d, write_op && !matches!(act.as_str(), "copy" | "zip" | "unzip")));
                    }
                }
            }
            if matches!(act.as_str(), "rename" | "move" | "copy" | "zip" | "unzip") {
                if let Some(raw_to) = v.get("to").and_then(|x| x.as_str()) {
                    if let Some(resolved_to) = crate::dap::resolve_dap_fs_path_public(raw_to, base_opt) {
                        if let Some(d) = access_scope_dir(&resolved_to, &None) {
                            out.push((d, true));
                        }
                    }
                }
            }
        }
        return out;
    }

    let is_path_tool = matches!(
        tool,
        "create_file" | "write_file" | "edit_file" | "append_file" | "delete_file"
        | "read_file" | "list_files" | "file_info" | "search_files" | "mkdir"
        | "rename_file" | "copy_file"
    );
    if !is_path_tool {
        return Vec::new();
    }

    let mut out: Vec<(String, bool)> = Vec::new();
    let write_tool = matches!(
        tool,
        "create_file" | "write_file" | "edit_file" | "append_file" | "delete_file" | "mkdir" | "rename_file"
    );
    if let Some(a0) = args.first() {
        if !write_tool && crate::builtin_skills::is_builtin_path(a0) {
            return Vec::new();
        }
        if let Some(d) = access_scope_dir(a0, base) {
            let skills_root = crate::skills::skills_dir().to_string_lossy().into_owned();
            if write_tool || !path_inside(&d, &skills_root) {
                out.push((d, write_tool));
            }
        }
    }
    if matches!(tool, "rename_file" | "copy_file") {
        if let Some(a1) = args.get(1) {
            let t = a1.trim();
            if t.is_empty() {
                if let Some((d0, _)) = out.first() {
                    out.push((d0.clone(), true));
                }
            } else if fs::metadata(t).is_ok()
                || t.contains('/')
                || t.contains('\\')
                || t.contains(':')
            {
                if let Some(d) = access_scope_dir(t, base) {
                    out.push((d, true));
                }
            } else if let Some((d0, _)) = out.first() {
                out.push((d0.clone(), true));
            }
        }
    }
    /* dedupe same dir (keep the write-side flag if any entry wants it) */
    let mut dd: Vec<(String, bool)> = Vec::new();
    for (d, w) in out {
        match dd.iter_mut().find(|(x, _)| path_inside(x, &d) && path_inside(&d, x)) {
            Some(e) => e.1 = e.1 || w,
            None => dd.push((d, w)),
        }
    }
    dd
}

/// Returns true for drive roots (e.g. `C:\`, `D:\`, `/`) and critical OS system directories
/// where a session-wide `Allow` must NOT recursively unlock all subdirectories.
pub fn is_broad_or_os_protected_dir(raw: &str) -> bool {
    let norm = raw.trim().replace('\\', "/").to_ascii_lowercase();
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() {
        return true;
    }
    // Windows drive roots: "c:", "d:", etc.
    if trimmed.len() == 2 && trimmed.as_bytes()[1] == b':' && trimmed.as_bytes()[0].is_ascii_alphabetic() {
        return true;
    }
    // Windows critical system folders (match on any drive letter, e.g. c:/windows)
    if trimmed.len() >= 3 && trimmed.as_bytes()[1] == b':' && trimmed.as_bytes()[2] == b'/' {
        let rel = &trimmed[3..];
        if matches!(
            rel,
            "windows"
                | "windows/system32"
                | "windows/syswow64"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "users"
                | "recovery"
                | "boot"
                | "perflogs"
                | "$recycle.bin"
                | "system volume information"
        ) {
            return true;
        }
    }
    // macOS / Linux critical system roots
    matches!(
        trimmed,
        "/system"
            | "/library"
            | "/applications"
            | "/usr"
            | "/bin"
            | "/sbin"
            | "/lib"
            | "/lib64"
            | "/etc"
            | "/var"
            | "/opt"
            | "/boot"
            | "/sys"
            | "/proc"
            | "/dev"
            | "/root"
            | "/home"
            | "/users"
    )
}

pub fn is_session_allowed_dir(
    d: &str,
    d_key: &str,
    session_allowed: &std::collections::HashSet<String>,
) -> bool {
    if session_allowed.contains(d_key) || session_allowed.contains(d) {
        return true;
    }
    for allowed in session_allowed {
        if !is_broad_or_os_protected_dir(allowed) && path_inside(d, allowed) {
            return true;
        }
    }
    false
}

pub enum AccessVerdict {
    Proceed,
    Blocked(String),
}

pub async fn access_gate(
    tool: &str,
    args: &[String],
    var_base: &Option<String>,
    session_id: &str,
    ui_watch: bool,
    run_allow: &mut std::collections::HashSet<String>,
    run_noask: &mut std::collections::HashSet<String>,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    emit: &mut impl FnMut(serde_json::Value),
) -> AccessVerdict {
    let mode = access_mode_now();
    if mode == "full" {
        return AccessVerdict::Proceed;
    }

    // Check protected paths ONLY on path-bearing arguments (not raw file content or search queries)
    let is_path_tool = matches!(
        tool,
        "create_file" | "write_file" | "edit_file" | "append_file" | "delete_file"
        | "read_file" | "list_files" | "file_info" | "search_files" | "mkdir"
        | "rename_file" | "copy_file"
    );
    if is_path_tool {
        let mut path_args: Vec<&String> = Vec::new();
        if let Some(a0) = args.first() {
            path_args.push(a0);
        }
        if matches!(tool, "rename_file" | "copy_file") {
            if let Some(a1) = args.get(1) {
                path_args.push(a1);
            }
        }
        for a in path_args {
            if crate::sandbox::is_protected_decia_path(a) {
                notes.insert("access_blocked".to_string(), serde_json::json!(format!("sandbox: protected Decia storage path '{}'", a)));
                emit(serde_json::json!({"ev": "access_blocked", "dir": a}));
                return AccessVerdict::Blocked(format!(
                    "Sandbox Blocked — '{}' is a protected Decia storage file and cannot be accessed or modified in '{}' mode.",
                    a, mode
                ));
            }
            if mode == "restricted" && crate::sandbox::is_sensitive_os_path(a) {
                notes.insert("access_blocked".to_string(), serde_json::json!(format!("sandbox: sensitive OS path '{}'", a)));
                emit(serde_json::json!({"ev": "access_blocked", "dir": a}));
                return AccessVerdict::Blocked(format!(
                    "Sandbox Restricted — '{}' is a sensitive OS/credential path and cannot be accessed.",
                    a
                ));
            }
        }
    }

    let scopes: Vec<(String, bool)> = access_scopes(tool, args, var_base)
        .into_iter()
        .filter(|(d, _)| {
            let n = norm_path_cmp(d);
            let tail = if n.len() >= 3 && n.as_bytes()[1] == b':' { &n[2..] } else { n.as_str() };
            !matches!(tail, "/dev/null" | "/dev/stdout" | "/dev/stderr" | "nul" | "/nul")
        })
        .collect();
    if scopes.is_empty() {
        return AccessVerdict::Proceed;
    }
    let proj_dir = crate::projects::session_project_path(session_id).to_string_lossy().into_owned();
    let agent_dir = env_cwd();

    if mode == "restricted" {
        for (d, is_write) in scopes.iter() {
            let inside_proj = path_inside(d, &proj_dir);
            // In restricted mode, strictly confine to the ACTIVE session's project directory.
            // (Never leak access to OTHER projects in projects_root!)
            let allowed_agent_read = !*is_write && !agent_dir.is_empty() && path_inside(d, &agent_dir);
            if !inside_proj && !allowed_agent_read {
                notes.insert("access_blocked".to_string(), serde_json::json!(format!(
                    "restricted: '{}' is outside the active session project directory '{}'", d, proj_dir
                )));
                emit(serde_json::json!({"ev": "access_blocked", "dir": d}));
                return AccessVerdict::Blocked(format!(
                    "Access blocked — Restricted mode permits access only inside the active session project directory '{}'; '{}' is outside it. The operation was not executed.",
                    proj_dir, d
                ));
            }
        }
        return AccessVerdict::Proceed;
    }

    /* ---- Ask: consent per unseen canonical directory ---- */
    let allow_key = if session_id.trim().is_empty() { "*".to_string() } else { session_id.trim().to_string() };
    let session_allowed: std::collections::HashSet<String> =
        access_allow().lock().unwrap_or_else(|e| e.into_inner())
            .get(&allow_key).cloned().unwrap_or_default();
    let mut denied_dirs: Vec<String> = Vec::new();
    for (d, is_write) in scopes.iter() {
        if path_inside(d, &proj_dir) {
            continue;
        }
        let d_key = norm_path_cmp(d);
        let perm_key = if *is_write { format!("w:{}", d_key) } else { format!("r:{}", d_key) };
        let w_key = format!("w:{}", d_key);
        let has_run = run_allow.contains(&perm_key) || run_allow.contains(&w_key);
        let has_sess = session_allowed.contains(&perm_key)
            || session_allowed.contains(&w_key)
            || is_session_allowed_dir(d, &perm_key, &session_allowed)
            || is_session_allowed_dir(d, &w_key, &session_allowed);
        if has_run || has_sess {
            continue;
        }
        if run_noask.contains(&d_key) || run_noask.contains(d) {
            // Least privilege: once user clicks Deny, block BOTH read and write for that dir in this run.
            denied_dirs.push(d.clone());
            continue;
        }
        const ACCESS_ASK_TIMEOUT_SECS: u64 = 30;
        let kind = if *is_write { "write" } else { "read" };
        static ASK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let ask_id = format!(
            "ask-{}-{}",
            session_id,
            ASK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        access_asks().lock().unwrap_or_else(|e| e.into_inner()).insert(ask_id.clone(), tx);
        emit(serde_json::json!({"ev": "access_ask", "ask_id": ask_id, "dir": d, "kind": kind, "tool": tool, "timeout_sec": ACCESS_ASK_TIMEOUT_SECS}));
        // Security OS banner: ALWAYS send if Decia is not focused, regardless of Notifications Banner setting.
        if ui_watch && !crate::platform::is_app_window_focused() {
            let sess_name = crate::dap::resolve_session_display_name(session_id);
            let lang = crate::storage::read_settings().lang.unwrap_or_else(|| "en".to_string());
            let (ntitle, nbody) = if lang.eq_ignore_ascii_case("fa") {
                (
                    "دسیا — درخواست دسترسی".to_string(),
                    format!("سشن \"{}\" نیازمند اجازه شما دارد (برای بررسی کلیک کنید)", sess_name),
                )
            } else {
                (
                    "Decia — Permission required".to_string(),
                    format!("Session \"{}\" needs your permission (click to review)", sess_name),
                )
            };
            crate::platform::set_pending_focus_session(Some(session_id.to_string()));
            crate::platform::show_native_notification(&ntitle, &nbody, true);
        }
        notes.insert(format!("access_ask_{}", ask_id), serde_json::json!({"dir": d, "kind": kind}));
        let mut ans: Option<String> = None;
        let mut timed_out = false;
        if !ui_watch {
            ans = Some("deny".to_string());
        } else {
            match tokio::time::timeout(
                tokio::time::Duration::from_secs(ACCESS_ASK_TIMEOUT_SECS),
                rx,
            )
            .await
            {
                Ok(a) => {
                    ans = a.ok();
                }
                Err(_) => {
                    timed_out = true;
                    access_asks().lock().unwrap_or_else(|e| e.into_inner()).remove(&ask_id);
                }
            }
        }
        let ans = ans.unwrap_or_else(|| "deny".to_string());
        let timeout_streak = update_access_timeout_streak(&allow_key, timed_out);
        emit(serde_json::json!({"ev": "access_reply", "ask_id": ask_id, "answer": ans, "dir": d, "timed_out": timed_out}));
        notes.insert(format!("access_ans_{}", ask_id), serde_json::json!(if timed_out { "timeout" } else { ans.as_str() }));
        match ans.as_str() {
            "once" => {
                run_allow.insert(perm_key);
            }
            "allow" => {
                access_allow().lock().unwrap_or_else(|e| e.into_inner())
                    .entry(allow_key.clone())
                    .or_insert_with(std::collections::HashSet::new)
                    .insert(perm_key.clone());
                run_allow.insert(perm_key);
            }
            _ => {
                run_noask.insert(d_key);
                denied_dirs.push(d.clone());
                if timed_out {
                    notes.insert("access_timeout_streak".to_string(), serde_json::json!(timeout_streak));
                }
            }
        }
    }
    if denied_dirs.is_empty() {
        AccessVerdict::Proceed
    } else {
        let timeout_streak = notes
            .get("access_timeout_streak")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        notes.insert("access_denied".to_string(), serde_json::json!(denied_dirs.clone()));
        if timeout_streak >= 2 {
            AccessVerdict::Blocked(format!(
                "Access denied due to timeout (no response within 30s) for {}. This timed out {} times in a row — instead of retrying the same access request, try a different approach.",
                denied_dirs.join(", "),
                timeout_streak
            ))
        } else if timeout_streak == 1 {
            AccessVerdict::Blocked(format!(
                "Access denied due to timeout (no response within 30s) for {}.",
                denied_dirs.join(", ")
            ))
        } else {
            AccessVerdict::Blocked(format!(
                "Access denied — permission for this run was not granted to {}. Access (read and write) was refused.",
                denied_dirs.join(", ")
            ))
        }
    }
}

fn access_timeout_streaks() -> &'static std::sync::Mutex<std::collections::HashMap<String, u32>> {
    static S: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u32>>> = std::sync::OnceLock::new();
    S.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn update_access_timeout_streak(session_key: &str, timed_out: bool) -> u32 {
    let mut map = access_timeout_streaks().lock().unwrap_or_else(|e| e.into_inner());
    if timed_out {
        let entry = map.entry(session_key.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);
        *entry
    } else {
        map.remove(session_key);
        0
    }
}

/// Unified access gate for MCP tool calls: recursively extracts path/URL targets
/// from arbitrary JSON arguments and enforces the exact same `restricted`/`ask`
/// rules, canonical boundary checks, and interactive user consent flow.
pub async fn access_gate_mcp(
    tool_name: &str,
    args_json: &serde_json::Value,
    session_id: &str,
    ui_watch: bool,
    run_allow: &mut std::collections::HashSet<String>,
    run_noask: &mut std::collections::HashSet<String>,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    emit: &mut impl FnMut(serde_json::Value),
) -> AccessVerdict {
    let mode = access_mode_now();
    if mode == "full" {
        return AccessVerdict::Proceed;
    }

    let proj_path = crate::projects::session_project_path(session_id);
    // Hard sandbox barrier first (blocks protected Decia DB, cloud metadata, and out-of-workspace in restricted mode)
    if let Err(err) = crate::sandbox::validate_mcp_tool_call(tool_name, args_json, &proj_path, &mode) {
        notes.insert("access_blocked".to_string(), serde_json::json!(err.clone()));
        emit(serde_json::json!({"ev": "access_blocked", "dir": tool_name}));
        return AccessVerdict::Blocked(err);
    }

    if mode != "ask" {
        return AccessVerdict::Proceed;
    }

    // In `ask` mode, prompt the user for any unseen out-of-workspace path/file:// target
    let targets = crate::sandbox::extract_mcp_targets(tool_name, args_json);
    let allow_key = if session_id.trim().is_empty() { "*".to_string() } else { session_id.trim().to_string() };
    let session_allowed: std::collections::HashSet<String> =
        access_allow().lock().unwrap_or_else(|e| e.into_inner())
            .get(&allow_key).cloned().unwrap_or_default();

    // Deduplicate targets by gate_key, keeping is_write=true if any target in this call writes to that dir.
    // Prevents prompting twice back-to-back (first read, then write) for the same folder (e.g. Kroma open+save).
    let mut deduped: Vec<(String, bool)> = Vec::new();
    for t in targets {
        if t.is_url && !t.value.to_ascii_lowercase().starts_with("file://") {
            continue;
        }
        if crate::sandbox::canonical_path_inside_with_base(&t.value, Some(&proj_path), &proj_path) {
            continue;
        }
        let d_key = crate::sandbox::canonical_cmp_string(&t.value, Some(&proj_path));
        if d_key.is_empty() {
            continue;
        }
        let display_dir = std::path::Path::new(&d_key)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| d_key.clone());
        let gate_key = if std::path::Path::new(&d_key).is_dir() { d_key } else { display_dir };
        if let Some(existing) = deduped.iter_mut().find(|(k, _)| k == &gate_key) {
            if t.is_write {
                existing.1 = true;
            }
        } else {
            deduped.push((gate_key, t.is_write));
        }
    }

    let mut denied_dirs: Vec<String> = Vec::new();
    for (gate_key, is_write) in deduped {
        let perm_key = if is_write { format!("w:{}", gate_key) } else { format!("r:{}", gate_key) };
        let w_key = format!("w:{}", gate_key);
        let has_run = run_allow.contains(&perm_key) || run_allow.contains(&w_key);
        let has_sess = session_allowed.contains(&perm_key)
            || session_allowed.contains(&w_key)
            || is_session_allowed_dir(&gate_key, &perm_key, &session_allowed)
            || is_session_allowed_dir(&gate_key, &w_key, &session_allowed);
        if has_run || has_sess {
            continue;
        }
        if run_noask.contains(&gate_key) {
            denied_dirs.push(gate_key);
            continue;
        }
        const MCP_ASK_TIMEOUT_SECS: u64 = 30;
        let kind = if is_write { "write" } else { "read" };
        static MCP_ASK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let ask_id = format!("ask-{}-mcp-{}", session_id, MCP_ASK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        access_asks().lock().unwrap_or_else(|e| e.into_inner()).insert(ask_id.clone(), tx);
        emit(serde_json::json!({"ev": "access_ask", "ask_id": ask_id, "dir": gate_key, "kind": kind, "tool": tool_name, "timeout_sec": MCP_ASK_TIMEOUT_SECS}));
        notes.insert(format!("access_ask_{}", ask_id), serde_json::json!({"dir": gate_key, "kind": kind}));
        let mut timed_out = false;
        let ans = if !ui_watch {
            "deny".to_string()
        } else {
            match tokio::time::timeout(tokio::time::Duration::from_secs(MCP_ASK_TIMEOUT_SECS), rx).await {
                Ok(r) => r.ok().unwrap_or_else(|| "deny".to_string()),
                Err(_) => {
                    timed_out = true;
                    access_asks().lock().unwrap_or_else(|e| e.into_inner()).remove(&ask_id);
                    "deny".to_string()
                }
            }
        };
        let timeout_streak = update_access_timeout_streak(&allow_key, timed_out);
        emit(serde_json::json!({"ev": "access_reply", "ask_id": ask_id, "answer": ans, "dir": gate_key, "timed_out": timed_out}));
        match ans.as_str() {
            "once" => {
                run_allow.insert(perm_key);
            }
            "allow" => {
                access_allow().lock().unwrap_or_else(|e| e.into_inner())
                    .entry(allow_key.clone())
                    .or_insert_with(std::collections::HashSet::new)
                    .insert(perm_key.clone());
                run_allow.insert(perm_key);
            }
            _ => {
                run_noask.insert(gate_key.clone());
                denied_dirs.push(gate_key);
                if timed_out {
                    notes.insert("access_timeout_streak".to_string(), serde_json::json!(timeout_streak));
                }
            }
        }
    }

    if denied_dirs.is_empty() {
        AccessVerdict::Proceed
    } else {
        let timeout_streak = notes
            .get("access_timeout_streak")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if timeout_streak >= 2 {
            AccessVerdict::Blocked(format!(
                "Access denied (MCP) due to timeout (no response within 30s) for {}. This timed out {} times in a row — instead of retrying the same access request, try a different approach.",
                denied_dirs.join(", "),
                timeout_streak
            ))
        } else if timeout_streak == 1 {
            AccessVerdict::Blocked(format!(
                "Access denied (MCP) due to timeout (no response within 30s) for {}.",
                denied_dirs.join(", ")
            ))
        } else {
            AccessVerdict::Blocked(format!(
                "Access denied (MCP) — permission was not granted to {}. Access was refused.",
                denied_dirs.join(", ")
            ))
        }
    }
}
