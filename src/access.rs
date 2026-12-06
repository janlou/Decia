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
    let ask_id = format!("cap_ask_{}", crate::sessions::now_ms());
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

/* path comparison: separator-unified, trailing-slash-free, case-insensitive
   ONLY on windows (distinct-case namespaces belong to unix) */
pub fn norm_path_cmp(s: &str) -> String {
    let cleaned = crate::tools::clean_path_input(s);
    let trimmed = cleaned.trim_end_matches(['/', '\\']);
    let mut t = trimmed.replace('\\', "/");
    // Normalize WSL /mnt/<drive>/... to <drive>:/...
    if t.starts_with("/mnt/") && t.len() >= 6 {
        let drive = &t[5..6];
        if t.len() == 6 {
            t = format!("{}:", drive.to_ascii_lowercase());
        } else if t.as_bytes()[6] == b'/' {
            let rest = &t[6..];
            t = format!("{}:{}", drive.to_ascii_lowercase(), rest);
        }
    }
    // Windows drive paths or Windows host should always compare case-insensitively
    let chars: Vec<char> = t.chars().collect();
    if cfg!(windows) || (chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':') {
        t = t.to_lowercase();
    }
    t
}

pub fn path_inside(path: &str, dir: &str) -> bool {
    let d = norm_path_cmp(dir);
    if d.is_empty() { return false; }
    let p = norm_path_cmp(path);
    p == d || p.starts_with(&format!("{}/", d))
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
    for a in args {
        if crate::sandbox::is_protected_decia_path(a) {
            notes.insert("access_blocked".to_string(), serde_json::json!(format!("sandbox: protected Decia storage path '{}'", a)));
            emit(serde_json::json!({"ev": "access_blocked", "dir": a}));
            return AccessVerdict::Blocked(format!(
                "Sandbox Blocked — '{}' is a protected Decia storage file and cannot be accessed or modified in '{}' mode.",
                a, mode
            ));
        }
    }
    let scopes = access_scopes(tool, args, var_base);
    if scopes.is_empty() {
        return AccessVerdict::Proceed;
    }
    let agent_dir = env_cwd();
    let proj_dir = crate::projects::session_project_path(session_id).to_string_lossy().into_owned();
    let projects_root = crate::projects::projects_dir().to_string_lossy().into_owned();

    if mode == "restricted" {
        for (d, _) in scopes.iter() {
            if !path_inside(d, &agent_dir) && !path_inside(d, &proj_dir) && !path_inside(d, &projects_root) {
                notes.insert("access_blocked".to_string(), serde_json::json!(format!(
                    "restricted: '{}' is outside the agent directory '{}' and project directory '{}'", d, agent_dir, proj_dir
                )));
                emit(serde_json::json!({"ev": "access_blocked", "dir": d}));
                return AccessVerdict::Blocked(format!(
                    "Access blocked — Restricted mode permits access only inside the agent's own directory '{}' or the session project directory '{}'; '{}' is outside it. The operation was not executed.",
                    agent_dir, proj_dir, d
                ));
            }
        }
        return AccessVerdict::Proceed;
    }

    /* ---- Ask: consent per unseen directory ---- */
    let allow_key = if session_id.trim().is_empty() { "*".to_string() } else { session_id.trim().to_string() };
    let session_allowed: std::collections::HashSet<String> =
        access_allow().lock().unwrap_or_else(|e| e.into_inner())
            .get(&allow_key).cloned().unwrap_or_default();
    let mut write_denied: Vec<String> = Vec::new();
    for (d, is_write) in scopes.iter() {
        if path_inside(d, &agent_dir) || path_inside(d, &proj_dir) || path_inside(d, &projects_root) {
            continue;
        }
        if run_allow.contains(d) || session_allowed.contains(d) {
            continue;
        }
        if run_noask.contains(d) {
            /* denied earlier THIS run: reads ride on, writes are refused */
            if *is_write {
                write_denied.push(d.clone());
            }
            continue;
        }
        let kind = if *is_write { "write" } else { "read" };
        static ASK_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let ask_id = format!(
            "ask-{}",
            ASK_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        access_asks().lock().unwrap_or_else(|e| e.into_inner()).insert(ask_id.clone(), tx);
        emit(serde_json::json!({"ev": "access_ask", "ask_id": ask_id, "dir": d, "kind": kind, "tool": tool}));
        notes.insert(format!("access_ask_{}", ask_id), serde_json::json!({"dir": d, "kind": kind}));
        let mut ans: Option<String> = None;
        if !ui_watch {
            ans = Some("deny".to_string());
        } else if let Ok(a) = tokio::time::timeout(
            tokio::time::Duration::from_secs(600),
            rx,
        )
        .await
        {
            ans = a.ok();
        }
        let ans = ans.unwrap_or_else(|| "deny".to_string());
        emit(serde_json::json!({"ev": "access_reply", "ask_id": ask_id, "answer": ans, "dir": d}));
        notes.insert(format!("access_ans_{}", ask_id), serde_json::json!(ans));
        match ans.as_str() {
            "once" => {
                run_allow.insert(d.clone());
            }
            "allow" => {
                access_allow().lock().unwrap_or_else(|e| e.into_inner())
                    .entry(allow_key.clone())
                    .or_insert_with(std::collections::HashSet::new)
                    .insert(d.clone());
                run_allow.insert(d.clone());
            }
            _ => {
                run_noask.insert(d.clone());
                if *is_write {
                    write_denied.push(d.clone());
                }
            }
        }
    }
    if write_denied.is_empty() {
        AccessVerdict::Proceed
    } else {
        notes.insert("access_denied".to_string(), serde_json::json!(write_denied.clone()));
        AccessVerdict::Blocked(format!(
            "Access denied — permission for this run was not granted to {}. The write was refused; read access is unaffected.",
            write_denied.join(", ")
        ))
    }
}
