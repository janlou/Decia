use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use axum::Json;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

#[derive(Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub id: String,
    pub pid: Option<u32>,
    pub command: String,
    pub project: String,
    pub session_id: String,
    pub start_time: u64,
    pub status: String, // "running", "completed", "failed", "killed", "blocked"
    pub exit_code: Option<i32>,
}

pub struct ActiveProcess {
    pub info: ProcessInfo,
    pub child: Option<Arc<Mutex<Child>>>,
    pub stdin: Option<Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>>,
    pub sandbox_job: Option<Arc<crate::sandbox::SandboxJob>>,
    pub is_running: Arc<AtomicBool>,
    pub logs: Arc<Mutex<Vec<String>>>,
}

pub struct ProcessManager {
    processes: HashMap<String, ActiveProcess>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self {
            processes: HashMap::new(),
        }
    }
}

pub fn process_manager() -> &'static Mutex<ProcessManager> {
    static PM: OnceLock<Mutex<ProcessManager>> = OnceLock::new();
    PM.get_or_init(|| Mutex::new(ProcessManager::new()))
}

/// Kill a process by ID cleanly
pub async fn kill_process(id: &str) -> bool {
    let mut pm = process_manager().lock().unwrap();
    if let Some(proc) = pm.processes.get_mut(id) {
        proc.is_running.store(false, Ordering::Relaxed);
        proc.info.status = "killed".to_string();
        if let Some(job) = &proc.sandbox_job {
            job.terminate();
        }
        if let Some(child_arc) = &proc.child {
            let mut child_guard = child_arc.lock().unwrap();
            let _ = child_guard.start_kill();
        }
        return true;
    }
    false
}

/// Kill all active processes (called on server exit / shutdown)
pub fn kill_all_processes() {
    let mut pm = process_manager().lock().unwrap();
    for (_, proc) in pm.processes.iter_mut() {
        proc.is_running.store(false, Ordering::Relaxed);
        proc.info.status = "killed".to_string();
        if let Some(job) = &proc.sandbox_job {
            job.terminate();
        }
        if let Some(child_arc) = &proc.child {
            let mut child_guard = child_arc.lock().unwrap();
            let _ = child_guard.start_kill();
        }
    }
}

/// Remove a single process from manager if it has finished
pub fn remove_process(id: &str) -> bool {
    let mut pm = process_manager().lock().unwrap();
    if let Some(proc) = pm.processes.get(id) {
        if proc.is_running.load(Ordering::Relaxed) {
            return false;
        }
    }
    pm.processes.remove(id).is_some()
}

/// Remove all finished/killed processes to clean up the manager
pub fn clear_finished_processes() -> usize {
    let mut pm = process_manager().lock().unwrap();
    let to_remove: Vec<String> = pm.processes.iter()
        .filter(|(_, p)| !p.is_running.load(Ordering::Relaxed))
        .map(|(k, _)| k.clone())
        .collect();
    let count = to_remove.len();
    for id in to_remove {
        pm.processes.remove(&id);
    }
    count
}

#[derive(Deserialize)]
pub struct KillReq {
    pub id: String,
}

pub async fn terminal_kill_handler(Json(q): Json<KillReq>) -> Json<serde_json::Value> {
    let ok = kill_process(&q.id).await;
    Json(serde_json::json!({ "ok": ok }))
}

#[derive(Deserialize)]
pub struct RemoveReq {
    pub id: String,
}

pub async fn terminal_remove_handler(Json(q): Json<RemoveReq>) -> Json<serde_json::Value> {
    let ok = remove_process(&q.id);
    Json(serde_json::json!({ "ok": ok }))
}

pub async fn terminal_clear_finished_handler() -> Json<serde_json::Value> {
    let count = clear_finished_processes();
    Json(serde_json::json!({ "ok": true, "cleared": count }))
}

pub async fn terminal_processes_handler() -> Json<serde_json::Value> {
    let pm = process_manager().lock().unwrap();
    let list: Vec<ProcessInfo> = pm.processes.values().map(|p| p.info.clone()).collect();
    Json(serde_json::json!({ "ok": true, "processes": list }))
}

#[derive(Deserialize)]
pub struct LogsReq {
    pub id: String,
}

pub async fn terminal_logs_handler(Json(q): Json<LogsReq>) -> Json<serde_json::Value> {
    let pm = process_manager().lock().unwrap();
    if let Some(proc) = pm.processes.get(&q.id) {
        let logs = proc.logs.lock().unwrap().clone();
        Json(serde_json::json!({ "ok": true, "info": proc.info, "logs": logs }))
    } else {
        Json(serde_json::json!({ "ok": false, "error": "process not found" }))
    }
}

#[derive(Deserialize)]
pub struct TerminalExecReq {
    pub command: String,
    #[serde(default)]
    pub session_id: Option<String>,
}

pub async fn terminal_exec_handler(Json(q): Json<TerminalExecReq>) -> Json<serde_json::Value> {
    let cmd = q.command.trim().to_string();
    if cmd.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Empty command" }));
    }
    let sid = q.session_id.unwrap_or_default();
    let proc_id = format!("proc_{}", crate::sessions::now_ms());
    let proc_id_clone = proc_id.clone();
    let cmd_clone = cmd.clone();
    let sid_clone = sid.clone();

    // Register active process in process_manager immediately so UI sees it
    let now = crate::sessions::now_ms();
    let session_proj_name = crate::projects::session_project(&sid_clone);
    let proc_info = ProcessInfo {
        id: proc_id.clone(),
        pid: None,
        command: cmd.clone(),
        project: session_proj_name,
        session_id: sid.clone(),
        start_time: now,
        status: "running".to_string(),
        exit_code: None,
    };
    {
        let mut pm = process_manager().lock().unwrap();
        pm.processes.insert(proc_id.clone(), ActiveProcess {
            info: proc_info,
            child: None,
            stdin: None,
            sandbox_job: None,
            is_running: Arc::new(AtomicBool::new(true)),
            logs: Arc::new(Mutex::new(Vec::new())),
        });
    }

    tokio::spawn(async move {
        let cancel = || false;
        let emit = move |_ev: serde_json::Value| {};
        let _ = run_monitored_command_internal(Some(&proc_id_clone), &cmd_clone, None, &sid_clone, emit, &cancel).await;
    });

    Json(serde_json::json!({ "ok": true, "proc_id": proc_id }))
}

pub async fn write_process_stdin(id: &str, input: &str) -> bool {
    let stdin_opt = {
        let pm = process_manager().lock().unwrap();
        pm.processes.get(id).and_then(|p| p.stdin.clone())
    };
    if let Some(stdin_arc) = stdin_opt {
        use tokio::io::AsyncWriteExt;
        let mut guard = stdin_arc.lock().await;
        let mut data = input.to_string();
        if !data.ends_with('\n') {
            data.push('\n');
        }
        return guard.write_all(data.as_bytes()).await.is_ok() && guard.flush().await.is_ok();
    }
    false
}

#[derive(Deserialize)]
pub struct StdinReq {
    pub id: String,
    pub input: String,
}

pub async fn terminal_stdin_handler(Json(q): Json<StdinReq>) -> Json<serde_json::Value> {
    let ok = write_process_stdin(&q.id, &q.input).await;
    Json(serde_json::json!({ "ok": ok }))
}

/// Pre-execution safety and containment inspection:
/// Detects indirect path traversal, escape attempts, and forbidden commands.
pub fn validate_command_safety(
    cmd: &str,
    project_dir: &Path,
    access_mode: &str,
) -> Result<(), String> {
    crate::sandbox::validate_sandbox_command(cmd, project_dir, access_mode)?;
    let lower = cmd.trim().to_lowercase();

    // In restricted mode: strict containment
    if access_mode == "restricted" {
        // Direct parent path traversal
        if lower.contains("..") {
            return Err("Access Restricted: Parent directory traversal ('..') is prohibited in Restricted mode.".to_string());
        }

        // Symlink / shortcut creation to escape project
        for sym_cmd in ["ln -s", "ln --symbolic", "mklink", "junction"] {
            if lower.contains(sym_cmd) {
                return Err(format!("Access Restricted: Symlink/link creation ('{}') is prohibited in Restricted mode to prevent jailbreak.", sym_cmd));
            }
        }

        // Destructive system root commands
        for bad in ["rm -rf /", "rm -rf /*", "rmdir /s /q c:", "format ", "mkfs"] {
            if lower.contains(bad) {
                return Err("Access Restricted: Destructive system operation blocked.".to_string());
            }
        }

        // Pre-execution Script Inspection:
        // If running an interpreter on a local file (e.g. python script.py, bash run.sh, node app.js),
        // inspect the target script to ensure it does not access forbidden paths outside project.
        for token in cmd.split_whitespace() {
            let clean = token.trim_matches(|c: char| c == '\'' || c == '"' || c == '`');
            if clean.ends_with(".py") || clean.ends_with(".sh") || clean.ends_with(".js") || clean.ends_with(".ts") || clean.ends_with(".rb") {
                let script_path = if Path::new(clean).is_absolute() {
                    PathBuf::from(clean)
                } else {
                    project_dir.join(clean)
                };

                if script_path.exists() && script_path.is_file() {
                    if let Ok(content) = fs::read_to_string(&script_path) {
                        let clow = content.to_lowercase();
                        // Check if the script contains suspicious traversal or root references
                        if clow.contains("../..") || clow.contains("/etc/") || clow.contains("/root/") || clow.contains("c:\\windows") || clow.contains("c:/windows") {
                            return Err(format!(
                                "Access Restricted (Indirect Escape Guard): Script '{}' contains references to directories outside the project workspace. Execution blocked.",
                                clean
                            ));
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellType {
    Wsl,
    PowerShell,
    Cmd,
    Bash,
}

impl ShellType {
    pub fn label(&self) -> &'static str {
        match self {
            ShellType::Wsl => "WSL",
            ShellType::PowerShell => "POWERSHELL",
            ShellType::Cmd => "CMD",
            ShellType::Bash => "BASH",
        }
    }
}

fn is_windows_native_cmd(cmd: &str) -> bool {
    let lower = cmd.trim().to_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "dir" | "cls" | "ipconfig" | "winget" | "netstat" | "tasklist" | "taskkill"
            | "powershell" | "cmd" | "reg" | "wmic" | "chcp" | "attrib" | "del"
            | "erase" | "rd" | "rmdir" | "md" | "where"
            | "new-item" | "get-childitem" | "set-location" | "test-path"
            | "remove-item" | "copy-item" | "move-item" | "invoke-webrequest"
            | "invoke-restmethod" | "expand-archive" | "compress-archive"
    )
        || lower.ends_with(".bat")
        || lower.ends_with(".cmd")
        || lower.ends_with(".ps1")
        || lower.starts_with("powershell ")
        || lower.starts_with("cmd /c")
}

pub fn get_shell_priorities(cmd_trimmed: &str) -> Vec<ShellType> {
    if !cfg!(windows) {
        return vec![ShellType::Bash];
    }

    if cmd_trimmed.starts_with("__DECIA_PS__:") {
        return vec![ShellType::PowerShell];
    }
    if cmd_trimmed.starts_with("__DECIA_CMD__:") {
        return vec![ShellType::Cmd];
    }
    if cmd_trimmed.starts_with("__DECIA_WSL__:") {
        return vec![ShellType::Wsl];
    }

    let lower = cmd_trimmed.to_lowercase();
    let first = lower.split_whitespace().next().unwrap_or("");

    // If command explicitly invokes cmd (e.g. "cmd /c wsl ..." or "cmd.exe ...")
    if first == "cmd" || first == "cmd.exe" || lower.starts_with("cmd /c") || lower.starts_with("cmd.exe /c") {
        return vec![ShellType::Cmd];
    }

    // If command explicitly invokes powershell
    if first == "powershell" || first == "powershell.exe" || lower.ends_with(".ps1") {
        return vec![ShellType::PowerShell];
    }

    // If command explicitly invokes wsl directly
    if first == "wsl" || first == "wsl.exe" {
        return vec![ShellType::Wsl];
    }

    let (wsl_installed, wsl_distro) = crate::platform::wsl_status();
    let has_wsl = wsl_installed && wsl_distro.is_some();

    if !has_wsl {
        // When WSL is not installed, Priority 1 is CMD, fallback is PowerShell
        return vec![ShellType::Cmd, ShellType::PowerShell];
    }

    if is_windows_native_cmd(cmd_trimmed) {
        // Native Windows command: Priority 1 is CMD, Priority 2 is PowerShell, fallback is WSL
        vec![ShellType::Cmd, ShellType::PowerShell, ShellType::Wsl]
    } else {
        // Standard developer/environment command: Priority 1 is WSL, fallback is PowerShell
        vec![ShellType::Wsl, ShellType::PowerShell]
    }
}

/// Strips extraneous WSL/bash wrappers so the command can execute cleanly inside WSL's bash subshell
/// without invoking `wsl` recursively inside Linux itself.
pub fn unwrap_wsl_command(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    let after_wsl = if lower.starts_with("wsl.exe ") {
        trimmed[8..].trim()
    } else if lower.starts_with("wsl ") {
        trimmed[4..].trim()
    } else if lower == "wsl" || lower == "wsl.exe" {
        ""
    } else {
        trimmed
    };

    let after_lower = after_wsl.to_lowercase();
    let payload = if after_lower.starts_with("bash -c ") {
        after_wsl[8..].trim()
    } else if after_lower.starts_with("bash -lc ") {
        after_wsl[9..].trim()
    } else if after_lower.starts_with("sh -c ") {
        after_wsl[6..].trim()
    } else if after_lower.starts_with("-e bash -c ") {
        after_wsl[11..].trim()
    } else if after_lower.starts_with("-e bash -lc ") {
        after_wsl[12..].trim()
    } else if after_lower.starts_with("-e ") {
        after_wsl[3..].trim()
    } else {
        after_wsl
    };

    let unquoted = if (payload.starts_with('"') && payload.ends_with('"') && payload.len() >= 2)
        || (payload.starts_with('\'') && payload.ends_with('\'') && payload.len() >= 2)
    {
        &payload[1..payload.len() - 1]
    } else {
        payload
    };

    unquoted.to_string()
}

/// Ensures `pkill` commands running full pattern matches (`-f` or `--full`) include `-A` (`--ignore-ancestors`)
/// so that the executing parent shell (WSL/bash) is not killed by its own child `pkill` command.
pub fn sanitize_pkill_command(cmd: &str) -> String {
    let lower = cmd.to_lowercase();
    if !lower.contains("pkill") {
        return cmd.to_string();
    }

    let mut result = String::with_capacity(cmd.len() + 16);
    let mut remainder = cmd;

    while let Some(idx) = remainder.to_lowercase().find("pkill") {
        let is_word_boundary = idx == 0 || remainder[..idx].chars().last().map(|c| c.is_whitespace() || c == ';' || c == '&' || c == '|' || c == '`' || c == '(').unwrap_or(false);
        let end_idx = idx + 5;
        let is_cmd_end = end_idx == remainder.len() || remainder[end_idx..].chars().next().map(|c| c.is_whitespace() || c == ';' || c == '&' || c == '|' || c == '`' || c == ')').unwrap_or(false);

        if is_word_boundary && is_cmd_end {
            result.push_str(&remainder[..end_idx]);
            remainder = &remainder[end_idx..];

            let seg_end = remainder.find(|c: char| c == ';' || c == '&' || c == '|' || c == '\n').unwrap_or(remainder.len());
            let seg = &remainder[..seg_end];
            remainder = &remainder[seg_end..];

            let mut seg_str = seg.to_string();
            if seg_str.contains("0.0.0.0: ") {
                seg_str = seg_str.replace("0.0.0.0: ", "0.0.0.0:");
            }

            let has_full = seg_str.split_whitespace().any(|tok| tok == "-f" || tok == "--full" || tok.starts_with("-f"));
            let has_ancestors = seg_str.split_whitespace().any(|tok| tok == "-A" || tok == "--ignore-ancestors" || tok.starts_with("-A"));

            if has_full && !has_ancestors {
                seg_str = format!(" -A{}", seg_str);
            }

            if has_full {
                seg_str = bracket_pkill_arg(&seg_str);
            }

            result.push_str(&seg_str);
        } else {
            result.push_str(&remainder[..end_idx]);
            remainder = &remainder[end_idx..];
        }
    }
    result.push_str(remainder);
    result
}

fn bracket_pkill_arg(seg: &str) -> String {
    let full_idx = if let Some(i) = seg.find("--full") {
        Some((i, 6))
    } else if let Some(i) = seg.find("-f") {
        Some((i, 2))
    } else {
        None
    };

    let (flag_start, flag_len) = match full_idx {
        Some(pos) => pos,
        None => return seg.to_string(),
    };

    let after_flag = &seg[flag_start + flag_len..];
    let arg_offset = match after_flag.find(|c: char| !c.is_whitespace()) {
        Some(pos) => pos,
        None => return seg.to_string(),
    };

    let arg_slice = &after_flag[arg_offset..];
    let (arg_len, bracketed_arg) = parse_and_bracket_arg(arg_slice);

    let mut res = String::with_capacity(seg.len() + 4);
    res.push_str(&seg[..flag_start + flag_len + arg_offset]);
    res.push_str(&bracketed_arg);
    res.push_str(&arg_slice[arg_len..]);
    res
}

fn parse_and_bracket_arg(s: &str) -> (usize, String) {
    if s.starts_with('\'') {
        if let Some(end) = s[1..].find('\'') {
            let total_len = end + 2;
            let inner = &s[1..end + 1];
            return (total_len, format!("'{}'", bracket_first_letter(inner)));
        }
    } else if s.starts_with('"') {
        if let Some(end) = s[1..].find('"') {
            let total_len = end + 2;
            let inner = &s[1..end + 1];
            return (total_len, format!("\"{}\"", bracket_first_letter(inner)));
        }
    }

    let end = s.find(|c: char| c.is_whitespace() || c == ';' || c == '&' || c == '|' || c == ')' || c == '`' || c == '\n').unwrap_or(s.len());
    let bare = &s[..end];
    (end, bracket_first_letter(bare))
}

fn bracket_first_letter(s: &str) -> String {
    if s.contains('[') {
        return s.to_string();
    }
    let mut res = String::with_capacity(s.len() + 2);
    let mut bracketed = false;
    for c in s.chars() {
        if !bracketed && c.is_ascii_alphabetic() {
            res.push('[');
            res.push(c);
            res.push(']');
            bracketed = true;
        } else {
            res.push(c);
        }
    }
    res
}

/// When starting a local dev server inside WSL (e.g. `php -S` or `--bind 127.0.0.1`),
/// binding to 127.0.0.1 restricts the listener to the Linux VM's loopback interface,
/// making it completely unreachable from the Windows host browser (Tauri WebView2).
/// Rewriting 127.0.0.1 or localhost to 0.0.0.0 enables Windows host and in-app browser access.
pub fn sanitize_wsl_server_bind(cmd: &str) -> String {
    let mut res = cmd.to_string();
    if res.contains("0.0.0.0: ") {
        res = res.replace("0.0.0.0: ", "0.0.0.0:");
    }
    if res.contains("php -S 127.0.0.1:") {
        res = res.replace("php -S 127.0.0.1:", "php -S 0.0.0.0:");
    }
    if res.contains("php -S localhost:") {
        res = res.replace("php -S localhost:", "php -S 0.0.0.0:");
    }
    if res.contains("--bind 127.0.0.1") {
        res = res.replace("--bind 127.0.0.1", "--bind 0.0.0.0");
    }
    if res.contains("-b 127.0.0.1") {
        res = res.replace("-b 127.0.0.1", "-b 0.0.0.0");
    }
    res
}

fn build_shell_command(
    shell: ShellType,
    cmd_trimmed: &str,
    project_dir: &std::path::Path,
    access_mode: &str,
) -> Command {
    let mut cmd = match shell {
        ShellType::Wsl => {
            let mut c = Command::new("wsl.exe");
            let wsl_cwd = crate::platform::rewrite_windows_path_to_wsl(&project_dir.display().to_string());
            let unwrapped = unwrap_wsl_command(cmd_trimmed);
            let wsl_cmd = crate::platform::rewrite_windows_paths_to_wsl(&unwrapped);
            let bound_cmd = sanitize_wsl_server_bind(&wsl_cmd);
            let safe_cmd = sanitize_pkill_command(&bound_cmd);
            let sandboxed_cmd = crate::sandbox::wrap_wsl_sandbox_cmd(&safe_cmd, &wsl_cwd, access_mode);
            let final_cmd = if sandboxed_cmd.contains("php -S") && !sandboxed_cmd.contains("PHP_CLI_SERVER_WORKERS") {
                format!("export PHP_CLI_SERVER_WORKERS=4; {}", sandboxed_cmd)
            } else {
                sandboxed_cmd
            };
            c.args(["--cd", &wsl_cwd, "-e", "bash", "-lc", &final_cmd]);
            #[cfg(windows)]
            c.creation_flags(0x08000000); // CREATE_NO_WINDOW
            c
        }
        ShellType::PowerShell => {
            let mut c = Command::new("powershell.exe");
            let clean_cmd_owned: String;
            let clean_cmd: &str = if let Some(stripped) = cmd_trimmed.strip_prefix("powershell.exe -Command ") {
                clean_cmd_owned = crate::decision::strip_quote_pair(stripped.trim()).unwrap_or_else(|| stripped.to_string());
                &clean_cmd_owned
            } else if let Some(stripped) = cmd_trimmed.strip_prefix("powershell -Command ") {
                clean_cmd_owned = crate::decision::strip_quote_pair(stripped.trim()).unwrap_or_else(|| stripped.to_string());
                &clean_cmd_owned
            } else if let Some(stripped) = cmd_trimmed.strip_prefix("powershell.exe -c ") {
                clean_cmd_owned = crate::decision::strip_quote_pair(stripped.trim()).unwrap_or_else(|| stripped.to_string());
                &clean_cmd_owned
            } else if let Some(stripped) = cmd_trimmed.strip_prefix("powershell -c ") {
                clean_cmd_owned = crate::decision::strip_quote_pair(stripped.trim()).unwrap_or_else(|| stripped.to_string());
                &clean_cmd_owned
            } else {
                cmd_trimmed
            };
            let effective_cmd = if clean_cmd.starts_with("python ") {
                format!("if (Get-Command py -ErrorAction SilentlyContinue) {{ py {} }} else {{ {} }}", &clean_cmd[7..], clean_cmd)
            } else if clean_cmd == "python" {
                "if (Get-Command py -ErrorAction SilentlyContinue) { py } else { python }".to_string()
            } else {
                clean_cmd.to_string()
            };
            c.args(["-NoProfile", "-NonInteractive", "-Command", &effective_cmd]);
            c.current_dir(project_dir);
            #[cfg(windows)]
            c.creation_flags(0x08000000); // CREATE_NO_WINDOW
            c
        }
        ShellType::Cmd => {
            let mut c = Command::new("cmd.exe");
            let clean_cmd = if cmd_trimmed.to_lowercase().starts_with("cmd /c ") {
                &cmd_trimmed[7..]
            } else if cmd_trimmed.to_lowercase().starts_with("cmd.exe /c ") {
                &cmd_trimmed[11..]
            } else {
                cmd_trimmed
            };
            let trimmed = clean_cmd.trim();
            let unquoted = if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
                &trimmed[1..trimmed.len() - 1]
            } else {
                trimmed
            };
            c.args(["/d", "/s", "/c", unquoted]);
            c.current_dir(project_dir);
            #[cfg(windows)]
            c.creation_flags(0x08000000); // CREATE_NO_WINDOW
            c
        }
        ShellType::Bash => {
            let mut c = Command::new("/bin/bash");
            let safe_cmd = sanitize_pkill_command(cmd_trimmed);
            c.args(["-lc", &safe_cmd]);
            c.current_dir(project_dir);
            c
        }
    };
    crate::sandbox::apply_sandbox_env(&mut cmd, project_dir, access_mode);
    cmd
}

fn extract_paths_from_cmd(cmd: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let chars: Vec<char> = cmd.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        let quote_delim = if i > 0 && (chars[i - 1] == '"' || chars[i - 1] == '\'') {
            Some(chars[i - 1])
        } else {
            None
        };

        // Match Windows drive letter path: C:\ or C:/
        if (i + 2 < len)
            && chars[i].is_ascii_alphabetic()
            && chars[i + 1] == ':'
            && (chars[i + 2] == '\\' || chars[i + 2] == '/')
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric())
        {
            let start = i;
            let mut end = i + 3;
            while end < len {
                let c = chars[end];
                if let Some(q) = quote_delim {
                    if c == q {
                        break;
                    }
                } else if c == '"' || c == '\'' || c == '`' || c == ';' || c == ')' || c == '(' || c == '>' || c == '<' || c == '|' || c == '&' || c == ',' || c.is_whitespace() {
                    break;
                }
                end += 1;
            }
            let p: String = chars[start..end].iter().collect();
            let clean = p.trim_end_matches(['.', ';', ',', ')', ']', '\'', '"']).to_string();
            if !clean.is_empty() {
                paths.push(clean);
            }
            i = end;
            continue;
        }

        // Match Unix / WSL absolute path: /mnt/... or /home/... etc.
        if chars[i] == '/' && (i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == '"' || chars[i - 1] == '\'' || chars[i - 1] == '=' || chars[i - 1] == '>') {
            let start = i;
            let mut end = i + 1;
            while end < len {
                let c = chars[end];
                if let Some(q) = quote_delim {
                    if c == q {
                        break;
                    }
                } else if c == '"' || c == '\'' || c == '`' || c == ';' || c == ')' || c == '(' || c == '>' || c == '<' || c == '|' || c == '&' || c == ',' || c.is_whitespace() {
                    break;
                }
                end += 1;
            }
            let p: String = chars[start..end].iter().collect();
            let clean = p.trim_end_matches(['.', ';', ',', ')', ']', '\'', '"']).to_string();
            if clean.len() > 3 && clean.contains('/') {
                paths.push(clean);
            }
            i = end;
            continue;
        }

        i += 1;
    }

    paths
}

#[allow(dead_code)]
fn is_path_inside_project(target_path: &str, project_dir: &std::path::Path) -> bool {
    let lower = target_path.to_lowercase();
    // 1. Linux virtual filesystems, devices, and null sinks are always exempt
    if lower == "/dev/null"
        || lower.starts_with("/dev/")
        || lower.starts_with("/proc/")
        || lower.starts_with("/sys/")
        || lower == "/tmp"
        || lower.starts_with("/tmp/")
    {
        return true;
    }

    // 2. Active project directory (both Windows and WSL representations)
    let proj_str = project_dir.to_string_lossy().to_string();
    if crate::access::path_inside(target_path, &proj_str) {
        return true;
    }
    let wsl_proj = crate::platform::rewrite_windows_path_to_wsl(&proj_str);
    if crate::access::path_inside(target_path, &wsl_proj) {
        return true;
    }

    // 3. Projects root directory (contains all user projects)
    let projects_root = crate::projects::projects_dir().to_string_lossy().to_string();
    if crate::access::path_inside(target_path, &projects_root) {
        return true;
    }
    let wsl_projects_root = crate::platform::rewrite_windows_path_to_wsl(&projects_root);
    if crate::access::path_inside(target_path, &wsl_projects_root) {
        return true;
    }

    // 4. Decia app data directory (never implicitly allow protected DB/settings files)
    if crate::sandbox::is_protected_decia_path(target_path) {
        return false;
    }
    let data_dir = crate::storage::data_dir().to_string_lossy().to_string();
    if crate::access::path_inside(target_path, &data_dir) {
        return true;
    }
    let wsl_data_dir = crate::platform::rewrite_windows_path_to_wsl(&data_dir);
    if crate::access::path_inside(target_path, &wsl_data_dir) {
        return true;
    }

    // 5. System temp directory
    let tmp = std::env::temp_dir().to_string_lossy().to_string();
    if crate::access::path_inside(target_path, &tmp) {
        return true;
    }

    false
}

/// Execute a command in a monitored, cross-platform environment with real-time output streaming.
pub async fn run_monitored_command<E, C>(
    cmd_str: &str,
    working_dir: Option<&str>,
    session_id: &str,
    emit: E,
    cancel: &C,
) -> Result<String, String>
where
    E: FnMut(serde_json::Value),
    C: Fn() -> bool,
{
    run_monitored_command_internal(None, cmd_str, working_dir, session_id, emit, cancel).await
}

pub async fn run_monitored_command_internal<E, C>(
    custom_proc_id: Option<&str>,
    cmd_str: &str,
    working_dir: Option<&str>,
    session_id: &str,
    mut emit: E,
    cancel: &C,
) -> Result<String, String>
where
    E: FnMut(serde_json::Value),
    C: Fn() -> bool,
{
    let cmd_trimmed = cmd_str.trim();
    if cmd_trimmed.is_empty() {
        return Err("No command specified to execute.".to_string());
    }

    let access_mode = crate::access::access_mode_now();
    let session_proj_path = crate::projects::session_project_path(session_id);
    let session_proj_name = crate::projects::session_project(session_id);

    // Determine target working directory: default to active project path
    let project_dir = if let Some(w) = working_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(w);
        if p.is_absolute() { p } else { session_proj_path.join(p) }
    } else {
        session_proj_path.clone()
    };

    if !project_dir.exists() {
        let _ = fs::create_dir_all(&project_dir);
    }

    // 1. Security & containment validation
    validate_command_safety(cmd_trimmed, &project_dir, &access_mode)?;

    // 2. AccessLevel gate check (if not in full mode)
    if access_mode == "ask" {
        let allow_key = if session_id.trim().is_empty() { "*".to_string() } else { session_id.trim().to_string() };
        let session_allowed: std::collections::HashSet<String> =
            crate::access::access_allow().lock().unwrap_or_else(|e| e.into_inner())
                .get(&allow_key).cloned().unwrap_or_default();
        let global_allowed: std::collections::HashSet<String> =
            crate::access::access_allow().lock().unwrap_or_else(|e| e.into_inner())
                .get("*").cloned().unwrap_or_default();

        let detected_paths = extract_paths_from_cmd(cmd_trimmed);
        for path in detected_paths {
            if crate::sandbox::is_protected_decia_path(&path) {
                return Err(format!("Sandbox Blocked: Access to protected Decia storage '{}' is prohibited.", path));
            }
            let p_key = crate::sandbox::canonical_cmp_string(&path, Some(&project_dir));
            let p_norm = p_key.replace('\\', "/").to_lowercase();
            let p_tail = if p_norm.len() >= 3 && p_norm.as_bytes()[1] == b':' { &p_norm[2..] } else { p_norm.as_str() };
            if matches!(p_tail, "/dev/null" | "/dev/stdout" | "/dev/stderr" | "nul" | "/nul")
                || p_tail == "/tmp"
                || p_tail.starts_with("/tmp/")
                || p_tail == "/var/tmp"
                || p_tail.starts_with("/var/tmp/")
            {
                continue;
            }
            if crate::sandbox::canonical_path_inside_with_base(&path, Some(&project_dir), &project_dir)
                || session_allowed.contains(&p_key)
                || crate::access::is_session_allowed_dir(&path, &p_key, &session_allowed)
                || crate::access::is_session_allowed_dir(&path, &p_key, &global_allowed)
            {
                continue;
            }
            let ask_id = format!("ask-{}-term-{}", session_id, crate::sessions::now_ms());
            // Insert BEFORE emit so an instant click on Once/Allow/Deny can never race!
            let (tx, rx) = tokio::sync::oneshot::channel::<String>();
            {
                let mut asks = crate::access::access_asks().lock().unwrap_or_else(|e| e.into_inner());
                asks.insert(ask_id.clone(), tx);
            }
            emit(serde_json::json!({
                "ev": "access_ask",
                "ask_id": ask_id,
                "dir": p_key,
                "kind": "write",
                "tool": "run_terminal_command",
                "is_write": true,
                "timeout_sec": 30
            }));
            // Security OS banner: ALWAYS send if Decia is not focused
            if !crate::platform::is_app_window_focused() {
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
            let mut timed_out = false;
            let answer = tokio::select! {
                ans = rx => ans.ok(),
                _ = tokio::time::sleep(tokio::time::Duration::from_secs(30)) => {
                    timed_out = true;
                    let mut asks = crate::access::access_asks().lock().unwrap_or_else(|e| e.into_inner());
                    asks.remove(&ask_id);
                    None
                }
                _ = async {
                    loop {
                        if cancel() { break; }
                        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
                    }
                } => {
                    let mut asks = crate::access::access_asks().lock().unwrap_or_else(|e| e.into_inner());
                    asks.remove(&ask_id);
                    emit(serde_json::json!({"ev": "access_reply", "ask_id": ask_id, "answer": "deny", "dir": p_key, "timed_out": false}));
                    return Err("Command execution cancelled by user.".to_string());
                }
            };
            let ans_str = answer.as_deref().unwrap_or("deny");
            emit(serde_json::json!({"ev": "access_reply", "ask_id": ask_id, "answer": ans_str, "dir": p_key, "timed_out": timed_out}));
            // Fail-closed: None (timeout or closed channel) is treated as deny.
            match answer.as_deref() {
                Some("allow") => {
                    crate::access::access_allow().lock().unwrap_or_else(|e| e.into_inner())
                        .entry(allow_key.clone())
                        .or_insert_with(std::collections::HashSet::new)
                        .insert(p_key.clone());
                }
                Some("once") => {}
                _ => {
                    if timed_out {
                        return Err(format!("Access denied due to timeout (no response within 30s) for path: {}", path));
                    }
                    return Err(format!("Command execution denied for path: {}", path));
                }
            }
        }
    }

    let proc_id = custom_proc_id.map(str::to_string).unwrap_or_else(|| format!("proc_{}", crate::sessions::now_ms()));
    let now = crate::sessions::now_ms();

    // 3. Platform shell selection with WSL priority and PowerShell fallback
    let shell_targets = get_shell_priorities(cmd_trimmed);
    let cmd_trimmed = cmd_trimmed
        .strip_prefix("__DECIA_PS__:")
        .or_else(|| cmd_trimmed.strip_prefix("__DECIA_CMD__:"))
        .or_else(|| cmd_trimmed.strip_prefix("__DECIA_WSL__:"))
        .unwrap_or(cmd_trimmed)
        .trim();
    let mut primary_err: Option<(ShellType, i32, String)> = None;

    for (attempt_idx, &shell) in shell_targets.iter().enumerate() {
        if cancel() {
            return Err("Command execution cancelled by user.".to_string());
        }

        let is_fallback = attempt_idx > 0;
        if is_fallback {
            let prev_shell = shell_targets[attempt_idx - 1];
            emit(serde_json::json!({
                "ev": "cmd_stdout",
                "proc_id": proc_id,
                "stream": "stderr",
                "text": format!("[Decia: Execution via {} did not succeed. Trying fallback via {}...]", prev_shell.label(), shell.label()),
                "ts": crate::sessions::now_ms()
            }));
        }

        let mut tokio_cmd = build_shell_command(shell, cmd_trimmed, &project_dir, &access_mode);
        tokio_cmd.stdout(Stdio::piped());
        tokio_cmd.stderr(Stdio::piped());
        tokio_cmd.stdin(Stdio::piped());

        if attempt_idx == 0 {
            emit(serde_json::json!({
                "ev": "cmd_start",
                "proc_id": proc_id,
                "command": cmd_trimmed,
                "cwd": project_dir.display().to_string(),
                "project": session_proj_name,
                "shell": shell.label(),
                "ts": now
            }));
        }

        let mut child = match tokio_cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                if attempt_idx + 1 < shell_targets.len() {
                    primary_err = Some((shell, -1, format!("Failed to spawn {}: {}", shell.label(), e)));
                    continue;
                } else {
                    return Err(format!("Failed to spawn process with {}: {}", shell.label(), e));
                }
            }
        };

        let pid = child.id();
        let sandbox_job = pid.and_then(|p| crate::sandbox::SandboxJob::attach_pid(p, &access_mode)).map(Arc::new);
        let is_running = Arc::new(AtomicBool::new(true));
        let logs = Arc::new(Mutex::new(Vec::new()));

        let proc_info = ProcessInfo {
            id: proc_id.clone(),
            pid,
            command: cmd_trimmed.to_string(),
            project: session_proj_name.clone(),
            session_id: session_id.to_string(),
            start_time: now,
            status: "running".to_string(),
            exit_code: None,
        };

        {
            let mut pm = process_manager().lock().unwrap();
            pm.processes.insert(proc_id.clone(), ActiveProcess {
                info: proc_info,
                child: None,
                stdin: None,
                sandbox_job,
                is_running: is_running.clone(),
                logs: logs.clone(),
            });
        }

        let stdout = child.stdout.take().ok_or("Failed to open stdout")?;
        let stderr = child.stderr.take().ok_or("Failed to open stderr")?;
        let child_stdin = child.stdin.take().map(|s| Arc::new(tokio::sync::Mutex::new(s)));

        let child_arc = Arc::new(Mutex::new(child));
        {
            let mut pm = process_manager().lock().unwrap();
            if let Some(p) = pm.processes.get_mut(&proc_id) {
                p.child = Some(child_arc.clone());
                p.stdin = child_stdin;
            }
        }

        // Stream stdout lines
        let (tx_out, mut rx_out) = tokio::sync::mpsc::channel::<(String, String)>(128);

        let tx_stdout = tx_out.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_stdout.send(("stdout".to_string(), line)).await;
            }
        });

        let tx_stderr = tx_out.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_stderr.send(("stderr".to_string(), line)).await;
            }
        });
        drop(tx_out);

        let mut full_output = Vec::new();
        let mut check_interval = tokio::time::interval(Duration::from_millis(100));

        let timeout_duration = Duration::from_secs(35);
        let start_instant = tokio::time::Instant::now();
        let exit_code_res: Option<i32>;

        loop {
            if cancel() {
                kill_process(&proc_id).await;
                emit(serde_json::json!({
                    "ev": "cmd_end",
                    "proc_id": proc_id,
                    "status": "cancelled",
                    "exit_code": -1
                }));
                return Err("Command execution cancelled by user.".to_string());
            }

            tokio::select! {
                Some((stream_type, line)) = rx_out.recv() => {
                    logs.lock().unwrap().push(line.clone());
                    full_output.push(line.clone());
                    emit(serde_json::json!({
                        "ev": "cmd_stdout",
                        "proc_id": proc_id,
                        "stream": stream_type,
                        "text": line,
                        "ts": crate::sessions::now_ms()
                    }));
                }
                _ = check_interval.tick() => {
                    let mut child_guard = child_arc.lock().unwrap();
                    match child_guard.try_wait() {
                        Ok(Some(status)) => {
                            let code = status.code().unwrap_or(0);
                            exit_code_res = Some(code);
                            break;
                        }
                        Ok(None) => {
                            if start_instant.elapsed() > timeout_duration {
                                let mut pm = process_manager().lock().unwrap();
                                if let Some(p) = pm.processes.get_mut(&proc_id) {
                                    p.info.status = "background_running".to_string();
                                }
                                emit(serde_json::json!({
                                    "ev": "cmd_backgrounded",
                                    "proc_id": proc_id,
                                    "pid": pid,
                                    "shell": shell.label(),
                                    "message": "Command is running in background. You can monitor or stop it from the Terminal panel.",
                                    "ts": crate::sessions::now_ms()
                                }));

                                let out_str = full_output.join("\n");
                                return Ok(format!(
                                    "[Background Process Started ({})]\nPID: {:?}\nCommand: {}\nInitial Output:\n{}",
                                    shell.label(), pid, cmd_trimmed, if out_str.is_empty() { "(waiting for output)" } else { &out_str }
                                ));
                            }
                        }
                        Err(e) => {
                            return Err(format!("Error checking process status: {}", e));
                        }
                    }
                }
            }
        }

        // Drain remaining output
        while let Ok((stream_type, line)) = rx_out.try_recv() {
            logs.lock().unwrap().push(line.clone());
            full_output.push(line.clone());
            emit(serde_json::json!({
                "ev": "cmd_stdout",
                "proc_id": proc_id,
                "stream": stream_type,
                "text": line,
                "ts": crate::sessions::now_ms()
            }));
        }

        is_running.store(false, Ordering::Relaxed);
        let final_code = exit_code_res.unwrap_or(0);
        let out_str = full_output.join("\n");
        let clean_out = out_str.trim();

        let is_benign_pkill_term = (final_code == 15 || final_code == 143)
            && cmd_trimmed.contains("pkill")
            && !clean_out.is_empty();

        if final_code == 0 || is_benign_pkill_term {
            let eff_code = 0;
            {
                let mut pm = process_manager().lock().unwrap();
                if let Some(p) = pm.processes.get_mut(&proc_id) {
                    p.info.status = "completed".to_string();
                    p.info.exit_code = Some(eff_code);
                }
            }

            let first_line = clean_out.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            let preview_snippet = crate::sessions::truncated(first_line, 100);

            emit(serde_json::json!({
                "ev": "cmd_end",
                "proc_id": proc_id,
                "status": "completed",
                "exit_code": eff_code,
                "snippet": preview_snippet,
                "ts": crate::sessions::now_ms()
            }));

            if clean_out.is_empty() {
                return Ok(format!("Command executed successfully (exit code 0 via {}): '{}'", shell.label(), cmd_trimmed));
            } else {
                return Ok(compact_terminal_output_for_llm(clean_out));
            }
        } else {
            // Check if fallback shell should be attempted:
            // Only fall back if the primary shell indicated that the command/binary was NOT found or could not be launched.
            // If the command actually started and ran (e.g. Python traceback, runtime exception, compiler error, exit code != 0),
            // do NOT fall back to a different shell/OS environment as it causes cross-OS environment mismatch and spurious errors.
            let is_missing_cmd = final_code == 127
                || final_code == 126
                || out_str.contains("command not found")
                || out_str.contains("is not recognized as an internal or external command")
                || out_str.contains("not recognized as the name of a cmdlet")
                || (out_str.contains("No such file or directory") && !out_str.contains("Traceback"));

            if attempt_idx + 1 < shell_targets.len() && is_missing_cmd {
                primary_err = Some((shell, final_code, out_str));
                continue;
            } else {
                {
                    let mut pm = process_manager().lock().unwrap();
                    if let Some(p) = pm.processes.get_mut(&proc_id) {
                        p.info.status = "failed".to_string();
                        p.info.exit_code = Some(final_code);
                    }
                }

                let first_err_line = clean_out.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
                let err_snippet = crate::sessions::truncated(first_err_line, 100);

                emit(serde_json::json!({
                    "ev": "cmd_end",
                    "proc_id": proc_id,
                    "status": "failed",
                    "exit_code": final_code,
                    "snippet": err_snippet,
                    "ts": crate::sessions::now_ms()
                }));

                if let Some((p_shell, p_code, p_out)) = primary_err {
                    let is_store_stub = out_str.contains("install from the Microsoft Store") || out_str.contains("App execution aliases");
                    if is_store_stub && !p_out.trim().is_empty() {
                        return Err(format!(
                            "Command failed via {} with exit code {}:\n{}",
                            p_shell.label(), p_code, compact_terminal_output_for_llm(p_out.trim())
                        ));
                    }
                    return Err(format!(
                        "Command failed via {} with exit code {}:\n{}\n[Fallback via {} error (exit code {})]:\n{}",
                        p_shell.label(), p_code, compact_terminal_output_for_llm(p_out.trim()), shell.label(), final_code, compact_terminal_output_for_llm(out_str.trim())
                    ));
                } else {
                    return Err(format!("Command failed via {} with exit code {}:\n{}", shell.label(), final_code, compact_terminal_output_for_llm(&out_str)));
                }
            }
        }
    }

    Err("Command execution did not produce an exit status.".to_string())
}

/// Strip ANSI CSI escape sequences (e.g. colors) without regex dependencies.
fn strip_ansi_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            i += 2;
            while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// Clean terminal output returned to the LLM: strip ANSI escape codes and collapse
/// runs of 3+ consecutive identical non-empty lines without dropping unique information.
pub fn compact_terminal_output_for_llm(raw: &str) -> String {
    let clean = strip_ansi_codes(raw);
    let mut out: Vec<String> = Vec::new();
    let mut prev: Option<&str> = None;
    let mut run_len: usize = 0;

    let flush_run = |out: &mut Vec<String>, line: &str, count: usize| {
        if count >= 3 && !line.trim().is_empty() {
            out.push(line.to_string());
            out.push(format!("[... repeated {} more times]", count - 1));
        } else {
            for _ in 0..count {
                out.push(line.to_string());
            }
        }
    };

    for line in clean.lines() {
        if prev == Some(line) {
            run_len += 1;
        } else {
            if let Some(p) = prev {
                flush_run(&mut out, p, run_len);
            }
            prev = Some(line);
            run_len = 1;
        }
    }
    if let Some(p) = prev {
        flush_run(&mut out, p, run_len);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ansi_escape_sequences() {
        let input = "\x1b[1m\x1b[31merror[E0308]\x1b[0m: mismatched types";
        assert_eq!(compact_terminal_output_for_llm(input), "error[E0308]: mismatched types");
    }

    #[test]
    fn collapses_consecutive_duplicate_lines() {
        let input = "ok\nwarn line\nwarn line\nwarn line\nwarn line\ndone";
        let expected = "ok\nwarn line\n[... repeated 3 more times]\ndone";
        assert_eq!(compact_terminal_output_for_llm(input), expected);
    }
}
