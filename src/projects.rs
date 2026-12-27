use std::fs;
use std::path::PathBuf;
use serde::Deserialize;
use crate::storage::data_dir;
use crate::sessions::{sessions_read_index, now_ms};

pub fn projects_dir() -> PathBuf {
    let s = crate::storage::read_settings();
    if let Some(custom) = s.custom_projects_dir.filter(|c| !c.trim().is_empty()) {
        let p = PathBuf::from(custom.trim());
        if !p.exists() {
            let _ = fs::create_dir_all(&p);
        }
        return p;
    }
    let p = data_dir().join("projects");
    if !p.exists() {
        let _ = fs::create_dir_all(&p);
    }
    p
}

pub fn sanitize_project_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "global project".to_string();
    }
    // Limit to 32 characters, strip illegal filesystem characters
    let safe: String = trimmed
        .chars()
        .filter(|c| !"/\\:*?\"<>|".contains(*c) && !c.is_control())
        .take(32)
        .collect();
    let safe = safe.trim().to_string();
    if safe.is_empty() || safe == "." || safe == ".." {
        "global project".to_string()
    } else {
        safe
    }
}

pub fn ensure_project_dir(name: &str) -> PathBuf {
    let safe = sanitize_project_name(name);
    if safe != "global project" {
        if let Some(cp) = crate::db::load_project_custom_path(&safe) {
            let dir = PathBuf::from(&cp);
            if !dir.exists() {
                let _ = fs::create_dir_all(&dir);
            }
            ensure_project_memory(&dir, &safe);
            return dir;
        }
    }
    let p_dir = projects_dir();
    let dir = p_dir.join(&safe);
    if !dir.exists() {
        let _ = fs::create_dir_all(&dir);
    }
    ensure_project_memory(&dir, &safe);
    dir
}

pub fn list_projects() -> Vec<String> {
    let root = projects_dir();
    let _ = ensure_project_dir("global project");
    let mut list = vec!["global project".to_string()];
    if let Ok(entries) = fs::read_dir(&root) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name != "global project" && !name.starts_with('.') && !list.contains(&name) {
                    ensure_project_memory(&e.path(), &name);
                    list.push(name);
                }
            }
        }
    }
    for (ext_name, ext_path) in crate::db::list_custom_project_paths() {
        if ext_name != "global project" && !list.contains(&ext_name) {
            let p = PathBuf::from(&ext_path);
            if p.exists() && p.is_dir() && p.join("DECIA.md").exists() {
                list.push(ext_name);
            } else {
                crate::db::save_project_custom_path(&ext_name, None);
            }
        }
    }
    list
}

fn normalize_cmp_path(p: &std::path::Path) -> PathBuf {
    let can = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = can.to_string_lossy().to_string();
    let clean = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if cfg!(windows) {
        PathBuf::from(clean.to_lowercase())
    } else {
        PathBuf::from(clean)
    }
}

pub fn validate_external_project_dir(raw_path: &str) -> Result<PathBuf, String> {
    let raw = raw_path.trim();
    if raw.is_empty() {
        return Err("Selected folder does not exist or is not a directory".to_string());
    }
    let p = PathBuf::from(raw);
    if !p.exists() || !p.is_dir() {
        return Err("Selected folder does not exist or is not a directory".to_string());
    }
    let norm = normalize_cmp_path(&p);
    if norm.parent().is_none() {
        return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
    }

    let mut protected_trees: Vec<PathBuf> = vec![
        normalize_cmp_path(&data_dir()),
        normalize_cmp_path(&projects_dir()),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            protected_trees.push(normalize_cmp_path(exe_dir));
        }
    }
    for prot in &protected_trees {
        if norm == *prot || norm.starts_with(prot) || prot.starts_with(&norm) {
            return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
        }
    }

    if cfg!(windows) {
        let mut sys_trees: Vec<PathBuf> = vec![];
        for env_key in ["SystemRoot", "WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"] {
            if let Ok(val) = std::env::var(env_key) {
                if !val.trim().is_empty() {
                    sys_trees.push(normalize_cmp_path(std::path::Path::new(val.trim())));
                }
            }
        }
        if let Ok(sys_drv) = std::env::var("SystemDrive") {
            let drv = sys_drv.trim().trim_end_matches('\\');
            for sub in ["Recovery", "System Volume Information", "$Recycle.Bin", "Boot", "PerfLogs", "Users"] {
                let sp = PathBuf::from(format!("{}\\{}", drv, sub));
                if sub == "Users" {
                    if norm == normalize_cmp_path(&sp) {
                        return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
                    }
                } else {
                    sys_trees.push(normalize_cmp_path(&sp));
                }
            }
        }
        if let Ok(prof) = std::env::var("USERPROFILE") {
            let prof_p = normalize_cmp_path(std::path::Path::new(prof.trim()));
            if norm == prof_p {
                return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
            }
            for sub in ["AppData", "AppData\\Local\\Microsoft", "AppData\\Roaming\\Microsoft"] {
                let ap = PathBuf::from(prof.trim()).join(sub);
                if sub == "AppData" {
                    if norm == normalize_cmp_path(&ap) {
                        return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
                    }
                } else {
                    sys_trees.push(normalize_cmp_path(&ap));
                }
            }
        }
        for st in &sys_trees {
            if norm == *st || norm.starts_with(st) {
                return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
            }
        }
    } else {
        for bad in ["/bin", "/sbin", "/usr", "/etc", "/var", "/sys", "/proc", "/dev", "/boot", "/lib", "/lib64", "/System", "/Library", "/Applications"] {
            let bp = PathBuf::from(bad);
            if norm == bp || norm.starts_with(&bp) {
                return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if norm == normalize_cmp_path(std::path::Path::new(home.trim())) {
                return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
            }
        }
    }

    if let Ok(meta) = fs::metadata(&p) {
        if meta.permissions().readonly() {
            return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
        }
    }
    let probe = p.join(format!(".decia_write_probe_{}", std::process::id()));
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
        }
        Err(_) => {
            return Err("This folder cannot be used as a project (system, read-only, or protected Decia directory).".to_string());
        }
    }

    Ok(p)
}

pub fn session_project(session_id: &str) -> String {
    if session_id.is_empty() {
        let _ = ensure_project_dir("global project");
        return "global project".to_string();
    }
    let list = sessions_read_index();
    if let Some(m) = list.iter().find(|s| s.id == session_id) {
        if let Some(p) = &m.project {
            let safe = sanitize_project_name(p);
            let _ = ensure_project_dir(&safe);
            return safe;
        }
    }
    let _ = ensure_project_dir("global project");
    "global project".to_string()
}

pub fn session_project_path(session_id: &str) -> PathBuf {
    let p = session_project(session_id);
    ensure_project_dir(&p)
}

#[derive(Deserialize)]
pub struct ProjectCreateReq {
    pub name: String,
    #[serde(default)]
    pub custom_path: Option<String>,
}

fn dir_created_at_ms(path: &std::path::Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else {
        return 0;
    };
    let time = meta.created().or_else(|_| meta.modified()).ok();
    match time.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
        Some(d) => d.as_millis() as u64,
        None => 0,
    }
}

pub async fn projects_list_handler() -> axum::Json<serde_json::Value> {
    let list = list_projects();
    let custom_map: std::collections::HashMap<String, String> = crate::db::list_custom_project_paths().into_iter().collect();
    let force_sem_set: std::collections::HashSet<String> = crate::db::list_force_semantic_projects().into_iter().collect();
    let root = projects_dir();
    let mut meta_map = serde_json::Map::new();
    for name in &list {
        let custom_p = custom_map.get(name);
        let is_ext = custom_p.is_some();
        let proj_path = if let Some(cp) = custom_p {
            PathBuf::from(cp)
        } else {
            root.join(name)
        };
        let force_sem = force_sem_set.contains(name) || is_force_semantic_for_dir(&proj_path);
        let created_at = dir_created_at_ms(&proj_path);
        meta_map.insert(
            name.clone(),
            serde_json::json!({
                "external": is_ext,
                "path": proj_path.to_string_lossy(),
                "force_semantic": force_sem,
                "created_at": created_at
            }),
        );
    }
    axum::Json(serde_json::json!({
        "ok": true,
        "projects": list,
        "default": "global project",
        "projects_dir": root.to_string_lossy(),
        "project_meta": meta_map
    }))
}

pub async fn projects_create_handler(
    axum::Json(q): axum::Json<ProjectCreateReq>,
) -> axum::Json<serde_json::Value> {
    let safe = sanitize_project_name(&q.name);
    if safe.is_empty() || safe == "global project" {
        return axum::Json(serde_json::json!({
            "ok": true,
            "project": "global project",
            "path": ensure_project_dir("global project").to_string_lossy(),
            "external": false
        }));
    }
    if let Some(cp) = q.custom_path.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if let Err(err_msg) = validate_external_project_dir(cp) {
            return axum::Json(serde_json::json!({
                "ok": false,
                "error": err_msg
            }));
        }
        crate::db::save_project_custom_path(&safe, Some(cp));
        let dir = ensure_project_dir(&safe);
        return axum::Json(serde_json::json!({
            "ok": true,
            "project": safe,
            "path": dir.to_string_lossy(),
            "external": true
        }));
    }
    let dir = ensure_project_dir(&safe);
    axum::Json(serde_json::json!({
        "ok": true,
        "project": safe,
        "path": dir.to_string_lossy(),
        "external": false
    }))
}

#[derive(Deserialize)]
pub struct ProjectRenameReq {
    pub old_name: String,
    pub new_name: String,
}

pub async fn projects_rename_handler(
    axum::Json(q): axum::Json<ProjectRenameReq>,
) -> axum::Json<serde_json::Value> {
    let old_name = q.old_name.trim().to_string();
    let new_name = sanitize_project_name(&q.new_name);
    if old_name.is_empty() || old_name == "global project" {
        return axum::Json(serde_json::json!({
            "ok": false,
            "error": "Cannot rename the default global project"
        }));
    }
    if new_name.is_empty() || new_name == "global project" {
        return axum::Json(serde_json::json!({
            "ok": false,
            "error": "Invalid project name"
        }));
    }
    if old_name == new_name {
        return axum::Json(serde_json::json!({
            "ok": true,
            "project": new_name
        }));
    }
    let existing = list_projects();
    if existing.iter().any(|p| p.eq_ignore_ascii_case(&new_name)) {
        return axum::Json(serde_json::json!({
            "ok": false,
            "error": "A project with this name already exists"
        }));
    }
    let is_ext = crate::db::load_project_custom_path(&old_name).is_some();
    if !is_ext {
        let root = projects_dir();
        let old_dir = root.join(&old_name);
        let new_dir = root.join(&new_name);
        if old_dir.exists() {
            if let Err(e) = fs::rename(&old_dir, &new_dir) {
                return axum::Json(serde_json::json!({
                    "ok": false,
                    "error": format!("Failed to rename project folder: {}", e)
                }));
            }
        }
    }
    crate::db::rename_project_records(&old_name, &new_name);
    axum::Json(serde_json::json!({
        "ok": true,
        "old_name": old_name,
        "project": new_name
    }))
}

#[derive(Deserialize)]
pub struct ResolveFolderReq {
    pub name: String,
    pub session_id: Option<String>,
}

pub fn resolve_folder_on_system(name: &str, session_id: &str) -> String {
    let raw = name.trim().trim_matches('"').trim_matches('\'').trim();
    if raw.is_empty() {
        return String::new();
    }

    // Direct check if it's already an absolute path (Windows drive like E:\ or POSIX /...)
    let p_target = crate::tools::resolve_target_path(raw);
    let is_absolute_win = raw.len() >= 2
        && raw.chars().next().unwrap_or(' ').is_ascii_alphabetic()
        && raw.chars().nth(1) == Some(':');
    let is_absolute_posix = raw.starts_with('/') || raw.starts_with('\\');
    if is_absolute_win || is_absolute_posix {
        return p_target.to_string_lossy().into_owned();
    }
    if p_target.is_dir() {
        return p_target.to_string_lossy().into_owned();
    }

    // 1. Check in session's active project directory
    let sess_proj = session_project_path(session_id);
    let p_proj = sess_proj.join(raw);
    if p_proj.is_dir() {
        return p_proj.to_string_lossy().into_owned();
    }

    // 2. Check in current working directory
    if let Ok(cwd) = std::env::current_dir() {
        let p_cwd = cwd.join(raw);
        if p_cwd.is_dir() {
            return p_cwd.to_string_lossy().into_owned();
        }
    }

    // 3. User standard directories (Desktop, Downloads, Documents, Home)
    let roots = [
        crate::tools::folder_dir("Desktop"),
        crate::tools::folder_dir("Downloads"),
        crate::tools::folder_dir("Documents"),
        crate::tools::folder_dir(""),
        projects_dir().to_string_lossy().into_owned(),
    ];

    for root_str in &roots {
        if root_str.is_empty() {
            continue;
        }
        let root = std::path::Path::new(root_str);
        let candidate = root.join(raw);
        if candidate.is_dir() {
            return candidate.to_string_lossy().into_owned();
        }
        // Shallow scan 1 level deep inside Desktop / Downloads / Projects
        if let Ok(entries) = std::fs::read_dir(root) {
            for e in entries.flatten() {
                if let Ok(ft) = e.file_type() {
                    if ft.is_dir() {
                        let sub = e.path().join(raw);
                        if sub.is_dir() {
                            return sub.to_string_lossy().into_owned();
                        }
                    }
                }
            }
        }
    }

    // 4. If running on Windows or inside WSL, dynamically query open Explorer windows
    // to match the exact folder the user just dragged or navigated to
    let ps_exe = if cfg!(target_os = "windows") {
        Some("powershell")
    } else if crate::platform::is_inside_wsl() {
        Some("powershell.exe")
    } else {
        None
    };

    if let Some(cmd) = ps_exe {
        let ps_script = format!(
            "$r = '{raw}'; $s = New-Object -ComObject Shell.Application; \
             foreach ($w in $s.Windows()) {{ \
                 try {{ \
                     $f = $w.Document.FocusedItem().Path; \
                     if ($f -and (Split-Path -Leaf $f) -ieq $r) {{ Write-Output $f; exit 0 }}; \
                     foreach ($sel in $w.Document.SelectedItems()) {{ \
                         if ((Split-Path -Leaf $sel.Path) -ieq $r) {{ Write-Output $sel.Path; exit 0 }} \
                     }}; \
                     $p = Join-Path $w.Document.Folder.Self.Path $r; \
                     if (Test-Path -PathType Container $p) {{ Write-Output $p; exit 0 }}; \
                 }} catch {{}} \
             }}",
            raw = raw.replace('\'', "''")
        );
        let mut command = crate::platform::create_hidden_command(cmd);
        command.args(["-NoProfile", "-Command", &ps_script]);
        if let Ok(out) = command.output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    let p = crate::tools::resolve_target_path(&s);
                    if p.is_dir() {
                        return p.to_string_lossy().into_owned();
                    }
                }
            }
        }
    }

    // Fallback: If not found, return the path under active project
    p_proj.to_string_lossy().into_owned()
}

pub async fn resolve_folder_path_handler(
    axum::Json(q): axum::Json<ResolveFolderReq>,
) -> axum::Json<serde_json::Value> {
    let mut resolved = resolve_folder_on_system(&q.name, q.session_id.as_deref().unwrap_or(""));
    if crate::platform::is_inside_wsl() {
        resolved = crate::platform::rewrite_windows_path_to_wsl(&resolved);
    }
    axum::Json(serde_json::json!({
        "ok": true,
        "name": q.name,
        "path": resolved
    }))
}

pub fn is_rules_file(path: &std::path::Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).map_or(false, |s| {
        s.eq_ignore_ascii_case("DECIA.md")
    })
}

pub fn project_memory_file(project_dir: &std::path::Path) -> PathBuf {
    project_dir.join("DECIA.md")
}

pub fn ensure_project_memory(project_dir: &std::path::Path, project_name: &str) {
    if !project_dir.exists() || !project_dir.is_dir() {
        return;
    }
    let mem_file = project_dir.join("DECIA.md");
    if !mem_file.exists() {
        let initial_template = format!(
            "# Project Memory: {}\n\n\
             ## Working Notes & Preferences\n\
             - Keep responses focused, practical, and clean\n",
            project_name
        );
        let _ = fs::write(&mem_file, initial_template);
    }
}

pub fn read_project_memory(project_dir: &std::path::Path) -> Option<String> {
    if !project_dir.exists() || !project_dir.is_dir() {
        return None;
    }
    let mem_file = project_dir.join("DECIA.md");
    let content = fs::read_to_string(&mem_file).ok()?;

    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut clean_lines: Vec<&str> = Vec::new();
    let mut line_count = 0;
    let mut char_count = 0;
    let max_chars = 2500;
    let max_lines = 60;

    for line in trimmed.lines() {
        if line_count >= max_lines || char_count + line.len() > max_chars {
            clean_lines.push("[... project memory truncated: 2,500 characters / 60 lines max ...]");
            break;
        }
        clean_lines.push(line);
        char_count += line.len() + 1;
        line_count += 1;
    }

    if clean_lines.is_empty() {
        None
    } else {
        Some(clean_lines.join("\n"))
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct PendingRule {
    pub id: String,
    pub rule: String,
    pub created_ms: u64,
}

pub fn read_pending_rules(project_dir: &std::path::Path) -> Vec<PendingRule> {
    let p = project_dir.join(".mind_pending.json");
    if let Ok(s) = fs::read_to_string(&p) {
        serde_json::from_str(&s).unwrap_or_default()
    } else {
        Vec::new()
    }
}

pub fn write_pending_rules(project_dir: &std::path::Path, rules: &[PendingRule]) {
    let p = project_dir.join(".mind_pending.json");
    if rules.is_empty() {
        let _ = fs::remove_file(&p);
    } else if let Ok(s) = serde_json::to_string_pretty(rules) {
        let _ = fs::write(&p, s);
    }
}

pub fn add_pending_rule(project_dir: &std::path::Path, rule_text: &str) -> PendingRule {
    let mut list = read_pending_rules(project_dir);
    let trimmed = rule_text.trim();
    if let Some(existing) = list.iter().find(|r| r.rule.eq_ignore_ascii_case(trimmed)) {
        return existing.clone();
    }
    let id = format!("rule-{}", now_ms());
    let item = PendingRule {
        id,
        rule: trimmed.to_string(),
        created_ms: now_ms(),
    };
    list.push(item.clone());
    write_pending_rules(project_dir, &list);
    item
}

/// Respects `mind_require_approval` (default true): either queues for user approval or commits directly.
pub fn propose_or_commit_rule(project_dir: &std::path::Path, rule_text: &str) -> (bool, Option<PendingRule>) {
    let s = crate::storage::read_settings();
    let require_approval = s.mind_require_approval.unwrap_or(true);
    if require_approval {
        let item = add_pending_rule(project_dir, rule_text);
        (false, Some(item))
    } else {
        append_rule_to_decia_md(project_dir, rule_text);
        (true, None)
    }
}

pub const MAX_ARCH_SUMMARY_CHARS: usize = 600;

/// Extracts the `## Architecture Summary` section from DECIA.md.
pub fn extract_architecture_summary(content: &str) -> String {
    let mut in_section = false;
    let mut lines = Vec::new();
    for line in content.lines() {
        let t = line.trim();
        if t.eq_ignore_ascii_case("## Architecture Summary") {
            in_section = true;
            continue;
        }
        if in_section && t.starts_with("## ") {
            break;
        }
        if in_section {
            lines.push(line.trim_end());
        }
    }
    lines.join("\n").trim().to_string()
}

/// Updates ONLY `## Architecture Summary` in DECIA.md (placed right after `# Project Memory`),
/// leaving `## Guidelines & Rules` and `## Working Notes & Preferences` intact.
pub fn update_architecture_summary_in_decia_md(project_dir: &std::path::Path, summary: &str) -> String {
    let mem_file = project_dir.join("DECIA.md");
    let content = fs::read_to_string(&mem_file).unwrap_or_default();
    let mut clean: String = summary.trim().chars().take(MAX_ARCH_SUMMARY_CHARS).collect();
    clean = clean.trim().to_string();
    if clean.is_empty() {
        return content;
    }

    let section_block = format!("## Architecture Summary\n{}", clean);

    let new_content = if content.contains("## Architecture Summary") {
        let parts: Vec<&str> = content.splitn(2, "## Architecture Summary").collect();
        let after = parts[1];
        if let Some(next_h_idx) = after.find("\n## ") {
            let remainder = &after[next_h_idx..];
            format!("{}{}\n{}", parts[0], section_block, remainder.trim_start_matches('\n'))
        } else {
            format!("{}{}\n", parts[0], section_block)
        }
    } else if content.trim().is_empty() {
        format!("# Project Memory\n\n{}\n\n## Working Notes & Preferences\n", section_block)
    } else if let Some(first_sub_idx) = content.find("\n## ") {
        let header = content[..first_sub_idx].trim_end();
        let rest = content[first_sub_idx..].trim_start_matches('\n');
        format!("{}\n\n{}\n\n{}\n", header, section_block, rest.trim_end())
    } else {
        format!("{}\n\n{}\n", content.trim_end(), section_block)
    };

    let _ = fs::write(&mem_file, &new_content);
    new_content
}

/// Extracts bullet lines from the `## Working Notes & Preferences` section of DECIA.md.
pub fn extract_working_notes(content: &str) -> Vec<String> {
    let mut in_section = false;
    let mut notes = Vec::new();
    for line in content.lines() {
        let t = line.trim();
        if t.eq_ignore_ascii_case("## Working Notes & Preferences") {
            in_section = true;
            continue;
        }
        if in_section && t.starts_with("## ") {
            break;
        }
        if in_section {
            if let Some(rest) = t.strip_prefix("- ") {
                let clean = rest.trim();
                if !clean.is_empty() {
                    notes.push(clean.to_string());
                }
            }
        }
    }
    notes
}

/// Updates ONLY `## Working Notes & Preferences` in DECIA.md, leaving all other sections intact.
pub fn update_working_notes_in_decia_md(project_dir: &std::path::Path, notes: &[String]) -> String {
    let mem_file = project_dir.join("DECIA.md");
    let content = fs::read_to_string(&mem_file).unwrap_or_default();
    let cleaned_bullets: Vec<String> = notes
        .iter()
        .map(|s| s.trim().trim_start_matches("- ").trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("- {}", s))
        .collect();
    let body = cleaned_bullets.join("\n");

    let new_content = if content.contains("## Working Notes & Preferences") {
        let parts: Vec<&str> = content.splitn(2, "## Working Notes & Preferences").collect();
        let after = parts[1];
        if let Some(next_h_idx) = after.find("\n## ") {
            let remainder = &after[next_h_idx..];
            if body.is_empty() {
                format!("{}## Working Notes & Preferences\n{}", parts[0], remainder)
            } else {
                format!("{}## Working Notes & Preferences\n{}\n{}", parts[0], body, remainder)
            }
        } else if body.is_empty() {
            format!("{}## Working Notes & Preferences\n", parts[0])
        } else {
            format!("{}## Working Notes & Preferences\n{}\n", parts[0], body)
        }
    } else if content.trim().is_empty() {
        format!("# Project Memory\n\n## Working Notes & Preferences\n{}\n", body)
    } else {
        format!("{}\n\n## Working Notes & Preferences\n{}\n", content.trim_end(), body)
    };

    let _ = fs::write(&mem_file, &new_content);
    new_content
}

pub fn append_rule_to_decia_md(project_dir: &std::path::Path, rule_text: &str) -> bool {
    let mem_file = project_dir.join("DECIA.md");
    let content = if mem_file.exists() {
        fs::read_to_string(&mem_file).unwrap_or_default()
    } else {
        String::new()
    };

    let trimmed = content.trim();
    let rule_line = format!("- {}", rule_text.trim());

    let new_content = if trimmed.contains("## Working Notes & Preferences") {
        let parts: Vec<&str> = content.split("## Working Notes & Preferences").collect();
        let after = parts[1];
        if let Some(next_h_idx) = after.find("\n## ") {
            let section_body = after[..next_h_idx].trim_end();
            let remainder = &after[next_h_idx..];
            let prefix_nl = if section_body.is_empty() { String::new() } else { format!("\n{}", section_body.trim_start_matches('\n')) };
            format!(
                "{}## Working Notes & Preferences{}\n{}\n{}",
                parts[0],
                prefix_nl,
                rule_line,
                remainder
            )
        } else {
            // Last section in file: append strictly to the very end to preserve prefix byte cache!
            format!("{}\n{}\n", content.trim_end(), rule_line)
        }
    } else if trimmed.contains("## Guidelines & Rules") {
        let parts: Vec<&str> = content.split("## Guidelines & Rules").collect();
        let after = parts[1];
        if let Some(next_h_idx) = after.find("\n## ") {
            let section_body = after[..next_h_idx].trim_end();
            let remainder = &after[next_h_idx..];
            let prefix_nl = if section_body.is_empty() { String::new() } else { format!("\n{}", section_body.trim_start_matches('\n')) };
            format!(
                "{}## Guidelines & Rules{}\n{}\n{}",
                parts[0],
                prefix_nl,
                rule_line,
                remainder
            )
        } else {
            format!("{}\n{}\n", content.trim_end(), rule_line)
        }
    } else if !trimmed.is_empty() {
        format!("{}\n\n## Guidelines & Rules\n{}\n", trimmed, rule_line)
    } else {
        format!(
            "# Project Memory\n\n## Guidelines & Rules\n{}\n\n## Working Notes & Preferences\n- Keep responses focused, practical, and clean\n",
            rule_line
        )
    };

    fs::write(&mem_file, new_content).is_ok()
}

/// Builds a deterministic, invariant prefix anchor containing project context,
/// DECIA.md guidelines, and project workspace file tree.
/// Sharing this exact string across Planner, Expert Editor, and Synthesis calls
/// guarantees maximum Prompt Cache Hit Rates across all LLM providers.
fn extract_compact_symbols(path: &std::path::Path) -> Vec<String> {
    let Ok(meta) = fs::metadata(path) else { return vec![]; };
    if meta.len() > 120_000 {
        return vec![];
    }
    let Ok(raw) = fs::read_to_string(path) else { return vec![]; };
    let mut syms = Vec::new();
    for line in raw.lines().take(250) {
        let t = line.trim_start();
        if t.starts_with("//") || t.starts_with('#') || t.starts_with("/*") || t.starts_with('*') {
            continue;
        }
        let cleaned = t
            .strip_prefix("pub async fn ").or_else(|| t.strip_prefix("pub fn "))
            .or_else(|| t.strip_prefix("async fn ")).or_else(|| t.strip_prefix("fn "))
            .or_else(|| t.strip_prefix("pub struct ")).or_else(|| t.strip_prefix("struct "))
            .or_else(|| t.strip_prefix("pub enum ")).or_else(|| t.strip_prefix("enum "))
            .or_else(|| t.strip_prefix("pub trait ")).or_else(|| t.strip_prefix("trait "))
            .or_else(|| t.strip_prefix("export async function ")).or_else(|| t.strip_prefix("export function "))
            .or_else(|| t.strip_prefix("async function ")).or_else(|| t.strip_prefix("function "))
            .or_else(|| t.strip_prefix("export class ")).or_else(|| t.strip_prefix("class "))
            .or_else(|| t.strip_prefix("def ")).or_else(|| t.strip_prefix("async def "));
        if let Some(rest) = cleaned {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name.len() >= 2 && !syms.contains(&name) {
                syms.push(name);
                if syms.len() >= 6 {
                    break;
                }
            }
        }
    }
    syms
}

fn collect_code_files_for_map(
    root: &std::path::Path,
    dir: &std::path::Path,
    depth: usize,
    out: &mut Vec<(String, Vec<String>)>,
) {
    if depth > 3 || out.len() >= 40 {
        return;
    }
    for entry in read_sorted_entries(dir) {
        if out.len() >= 40 {
            break;
        }
        let p = entry.path();
        if p.is_dir() {
            collect_code_files_for_map(root, &p, depth + 1, out);
        } else {
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            if matches!(ext.as_str(), "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "h" | "cs" | "rb" | "php" | "swift" | "kt") {
                let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                let syms = extract_compact_symbols(&p);
                out.push((rel, syms));
            }
        }
    }
}

pub fn build_repo_map(dir: &std::path::Path) -> String {
    if !dir.is_dir() {
        return String::new();
    }
    let mut stack_hints = Vec::new();
    if let Ok(cargo) = fs::read_to_string(dir.join("Cargo.toml")) {
        let name = cargo.lines().find(|l| l.trim_start().starts_with("name")).unwrap_or("").trim();
        stack_hints.push(format!("Rust ({})", if name.is_empty() { "Cargo.toml" } else { name }));
    }
    if let Ok(pkg) = fs::read_to_string(dir.join("package.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&pkg) {
            let nm = v.get("name").and_then(|x| x.as_str()).unwrap_or("node");
            let scripts: Vec<&str> = v.get("scripts").and_then(|s| s.as_object()).map(|o| o.keys().take(4).map(|k| k.as_str()).collect()).unwrap_or_default();
            stack_hints.push(if scripts.is_empty() {
                format!("JS/TS ({})", nm)
            } else {
                format!("JS/TS ({}; scripts: {})", nm, scripts.join(", "))
            });
        }
    }
    if dir.join("pyproject.toml").is_file() || dir.join("requirements.txt").is_file() {
        stack_hints.push("Python".to_string());
    }

    let mut files = Vec::new();
    collect_code_files_for_map(dir, dir, 0, &mut files);
    if files.len() < 2 && stack_hints.is_empty() {
        return String::new();
    }

    let mut out = String::new();
    if !stack_hints.is_empty() {
        out.push_str(&format!("Stack: {}\n", stack_hints.join(" | ")));
    }
    for (rel, syms) in files {
        let line = if syms.is_empty() {
            format!("  {}\n", rel)
        } else {
            format!("  {}: {}\n", rel, syms.join(", "))
        };
        if out.len() + line.len() > 2400 {
            out.push_str("  ...(more files; use code_search)\n");
            break;
        }
        out.push_str(&line);
    }
    out.trim_end().to_string()
}

pub fn build_project_context_prefix(active_project: Option<(&str, &str)>) -> String {
    let mut out = String::new();
    if let Some((pname, ppath)) = active_project {
        if !ppath.is_empty() {
            out.push_str(&format!("[Active Project: '{}' at '{}']\n", pname, ppath));
            if let Some(mem) = read_project_memory(std::path::Path::new(ppath)) {
                out.push_str(&format!("\n[Project Memory (DECIA.md) — Follow these project guidelines strictly]:\n{}\n", mem));
            }
            let tree = scan_workspace_tree(std::path::Path::new(ppath), 40);
            if !tree.is_empty() && tree != "(empty project directory)" {
                out.push_str(&format!("\n[Project Workspace Files:\n{}\n]", tree));
            }
            let repo_map = build_repo_map(std::path::Path::new(ppath));
            if !repo_map.is_empty() {
                out.push_str(&format!("\n[Repo Map (use code_search before reading whole files):\n{}\n]", repo_map));
            }
        }
    }
    out
}

#[derive(serde::Deserialize)]
pub struct MindGetQuery {
    pub project: Option<String>,
    pub session_id: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct MindActionReq {
    pub project: Option<String>,
    pub session_id: Option<String>,
    pub id: String,
    pub rule: Option<String>,
}

fn resolve_mind_project(project: Option<&str>, session_id: Option<&str>) -> (String, PathBuf) {
    let p_name = if let Some(p) = project.filter(|s| !s.trim().is_empty()) {
        p.to_string()
    } else if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
        session_project(sid)
    } else {
        "global project".to_string()
    };
    let proj_dir = ensure_project_dir(&p_name);
    (p_name, proj_dir)
}

#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
pub struct ProjectLocalSettings {
    #[serde(default)]
    pub force_semantic_search: bool,
}

fn project_local_settings_path(proj_dir: &std::path::Path) -> PathBuf {
    proj_dir.join(".project_settings.json")
}

pub fn read_project_local_settings(proj_dir: &std::path::Path) -> ProjectLocalSettings {
    let key = dream_project_key(proj_dir);
    let legacy_path = project_local_settings_path(proj_dir);
    if legacy_path.exists() {
        if let Ok(raw) = fs::read_to_string(&legacy_path) {
            if let Ok(parsed) = serde_json::from_str::<ProjectLocalSettings>(&raw) {
                crate::db::save_project_force_semantic(&key, parsed.force_semantic_search);
                let _ = fs::remove_file(&legacy_path);
                return parsed;
            }
        }
        let _ = fs::remove_file(&legacy_path);
    }
    ProjectLocalSettings {
        force_semantic_search: crate::db::load_project_force_semantic(&key),
    }
}

pub fn write_project_local_settings(proj_dir: &std::path::Path, s: &ProjectLocalSettings) {
    let key = dream_project_key(proj_dir);
    crate::db::save_project_force_semantic(&key, s.force_semantic_search);
    let legacy_path = project_local_settings_path(proj_dir);
    if legacy_path.exists() {
        let _ = fs::remove_file(legacy_path);
    }
}

pub fn is_force_semantic_for_dir(proj_dir: &std::path::Path) -> bool {
    if !crate::embeddings::is_semantic_active() {
        return false;
    }
    read_project_local_settings(proj_dir).force_semantic_search
}

pub fn clear_all_force_semantic_search() {
    crate::db::clear_all_project_force_semantic();
    let root = projects_dir();
    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let settings_path = project_local_settings_path(&p);
                if settings_path.exists() {
                    let _ = fs::remove_file(settings_path);
                }
            }
        }
    }
}

pub async fn project_mind_get_handler(
    axum::extract::Query(q): axum::extract::Query<MindGetQuery>,
) -> axum::Json<serde_json::Value> {
    let (p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    ensure_project_memory(&proj_dir, &p_name);
    let decia_content = fs::read_to_string(proj_dir.join("DECIA.md")).unwrap_or_default();
    let pending = read_pending_rules(&proj_dir);
    let s = crate::storage::read_settings();
    let dream_state = read_dream_state(&proj_dir);
    let semantic_active = crate::embeddings::is_semantic_active();
    let force_semantic = semantic_active && read_project_local_settings(&proj_dir).force_semantic_search;

    axum::Json(serde_json::json!({
        "ok": true,
        "project": p_name,
        "path": proj_dir.display().to_string(),
        "content": decia_content,
        "pending": pending,
        "dreaming_enabled": s.mind_dreaming_enabled.unwrap_or(false),
        "dreaming_running": DREAM_RUNNING.load(std::sync::atomic::Ordering::SeqCst),
        "require_approval": s.mind_require_approval.unwrap_or(true),
        "semantic_search_active": semantic_active,
        "force_semantic_search": force_semantic,
        "last_dream_ms": dream_state.last_dream_ms
    }))
}

pub async fn project_mind_approve_handler(
    axum::Json(q): axum::Json<MindActionReq>,
) -> axum::Json<serde_json::Value> {
    let (p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    let mut pending = read_pending_rules(&proj_dir);
    let mut rule_to_add = q.rule.clone();
    if let Some(pos) = pending.iter().position(|r| r.id == q.id) {
        let removed = pending.remove(pos);
        if rule_to_add.is_none() {
            rule_to_add = Some(removed.rule);
        }
        write_pending_rules(&proj_dir, &pending);
    }

    if let Some(r) = rule_to_add {
        append_rule_to_decia_md(&proj_dir, &r);
    }

    let decia_content = fs::read_to_string(proj_dir.join("DECIA.md")).unwrap_or_default();
    axum::Json(serde_json::json!({
        "ok": true,
        "project": p_name,
        "content": decia_content,
        "pending": pending
    }))
}

pub async fn project_mind_reject_handler(
    axum::Json(q): axum::Json<MindActionReq>,
) -> axum::Json<serde_json::Value> {
    let (p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    let mut pending = read_pending_rules(&proj_dir);
    pending.retain(|r| r.id != q.id);
    write_pending_rules(&proj_dir, &pending);

    let decia_content = fs::read_to_string(proj_dir.join("DECIA.md")).unwrap_or_default();
    axum::Json(serde_json::json!({
        "ok": true,
        "project": p_name,
        "content": decia_content,
        "pending": pending
    }))
}

pub async fn project_mind_edit_handler(
    axum::Json(q): axum::Json<MindActionReq>,
) -> axum::Json<serde_json::Value> {
    let (p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    let mut pending = read_pending_rules(&proj_dir);
    if let Some(new_text) = q.rule {
        if let Some(item) = pending.iter_mut().find(|r| r.id == q.id) {
            item.rule = new_text.trim().to_string();
            write_pending_rules(&proj_dir, &pending);
        }
    }

    let decia_content = fs::read_to_string(proj_dir.join("DECIA.md")).unwrap_or_default();
    axum::Json(serde_json::json!({
        "ok": true,
        "project": p_name,
        "content": decia_content,
        "pending": pending
    }))
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

// ── Project Memory Working Notes Editor & Idle Dreaming Engine ───────────────

#[derive(serde::Deserialize)]
pub struct MindNotesReq {
    pub project: Option<String>,
    pub session_id: Option<String>,
    pub notes: Vec<String>,
}

pub async fn project_mind_update_notes_handler(
    axum::Json(q): axum::Json<MindNotesReq>,
) -> axum::Json<serde_json::Value> {
    let (p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    ensure_project_memory(&proj_dir, &p_name);
    let updated = update_working_notes_in_decia_md(&proj_dir, &q.notes);
    axum::Json(serde_json::json!({
        "ok": true,
        "project": p_name,
        "content": updated
    }))
}

#[derive(serde::Deserialize)]
pub struct MindSettingsReq {
    pub project: Option<String>,
    pub session_id: Option<String>,
    pub dreaming_enabled: Option<bool>,
    pub require_approval: Option<bool>,
    pub force_semantic_search: Option<bool>,
    #[serde(default)]
    pub confirmed: bool,
}

pub async fn project_mind_settings_handler(
    axum::Json(q): axum::Json<MindSettingsReq>,
) -> axum::Json<serde_json::Value> {
    let mut s = crate::storage::read_settings();
    if let Some(d) = q.dreaming_enabled {
        s.mind_dreaming_enabled = Some(d);
    }
    if let Some(a) = q.require_approval {
        s.mind_require_approval = Some(a);
    }
    let _ = crate::storage::write_settings(&s);

    let (_p_name, proj_dir) = resolve_mind_project(q.project.as_deref(), q.session_id.as_deref());
    let semantic_active = crate::embeddings::is_semantic_active();
    let mut local = read_project_local_settings(&proj_dir);
    let mut needs_confirmation = false;

    if let Some(want_force) = q.force_semantic_search {
        if !want_force {
            local.force_semantic_search = false;
            write_project_local_settings(&proj_dir, &local);
        } else if !semantic_active {
            local.force_semantic_search = false;
            write_project_local_settings(&proj_dir, &local);
            return axum::Json(serde_json::json!({
                "ok": false,
                "semantic_search_active": false,
                "force_semantic_search": false,
                "dreaming_enabled": s.mind_dreaming_enabled.unwrap_or(false),
                "require_approval": s.mind_require_approval.unwrap_or(true)
            }));
        } else {
            let dir_for_scan = proj_dir.clone();
            let is_large = tokio::task::spawn_blocking(move || {
                let canonical = dir_for_scan.canonicalize().unwrap_or(dir_for_scan);
                let scan = crate::indexer::scan_project_stats(&canonical);
                crate::indexer::classify_project_scale(scan.file_count, scan.total_bytes)
                    == crate::indexer::ProjectComplexityTier::Level2Large
            })
            .await
            .unwrap_or(false);

            if !is_large && !q.confirmed {
                needs_confirmation = true;
            } else {
                local.force_semantic_search = true;
                write_project_local_settings(&proj_dir, &local);
            }
        }
    }

    let force_semantic = semantic_active && local.force_semantic_search;
    axum::Json(serde_json::json!({
        "ok": true,
        "needs_confirmation": needs_confirmation,
        "semantic_search_active": semantic_active,
        "force_semantic_search": force_semantic,
        "dreaming_enabled": s.mind_dreaming_enabled.unwrap_or(false),
        "require_approval": s.mind_require_approval.unwrap_or(true)
    }))
}

static LAST_USER_ACTIVITY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ACTIVE_AGENT_RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static DREAM_ENGINE_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static DREAM_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct DreamRunningGuard;
impl Drop for DreamRunningGuard {
    fn drop(&mut self) {
        DREAM_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

const DREAM_IDLE_MS: u64 = 45_000;          // Only dream after >= 45s of user idle
const DREAM_COOLDOWN_MS: u64 = 10 * 60_000; // Minimum 10m between dreams per project
const MAX_WORKING_NOTES: usize = 15;        // Prevent memory bloat

pub fn touch_user_activity() {
    LAST_USER_ACTIVITY_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
}

pub fn is_system_idle(min_idle_ms: u64) -> bool {
    if ACTIVE_AGENT_RUNS.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        return false;
    }
    let last_act = LAST_USER_ACTIVITY_MS.load(std::sync::atomic::Ordering::Relaxed);
    now_ms().saturating_sub(last_act) >= min_idle_ms
}

pub fn begin_agent_run() {
    touch_user_activity();
    ACTIVE_AGENT_RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

pub fn end_agent_run() {
    touch_user_activity();
    let _ = ACTIVE_AGENT_RUNS.try_update(
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
        |v| Some(v.saturating_sub(1)),
    );
}

#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
struct DreamState {
    last_dream_ms: u64,
    last_seen_session_ms: u64,
}

fn dream_project_key(proj_dir: &std::path::Path) -> String {
    proj_dir
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

fn read_dream_state(proj_dir: &std::path::Path) -> DreamState {
    let key = dream_project_key(proj_dir);
    let (last_dream_ms, last_seen_session_ms) = crate::db::load_project_dream_state(&key);
    if last_dream_ms > 0 || last_seen_session_ms > 0 {
        return DreamState { last_dream_ms, last_seen_session_ms };
    }
    let legacy_path = proj_dir.join(".mind_dream_state.json");
    if legacy_path.exists() {
        if let Ok(raw) = fs::read_to_string(&legacy_path) {
            if let Ok(parsed) = serde_json::from_str::<DreamState>(&raw) {
                crate::db::save_project_dream_state(&key, parsed.last_dream_ms, parsed.last_seen_session_ms);
                let _ = fs::remove_file(&legacy_path);
                return parsed;
            }
        }
        let _ = fs::remove_file(&legacy_path);
    }
    DreamState::default()
}

fn write_dream_state(proj_dir: &std::path::Path, st: &DreamState) {
    let key = dream_project_key(proj_dir);
    crate::db::save_project_dream_state(&key, st.last_dream_ms, st.last_seen_session_ms);
    let legacy_path = proj_dir.join(".mind_dream_state.json");
    if legacy_path.exists() {
        let _ = fs::remove_file(legacy_path);
    }
}

pub fn start_dreaming_engine() {
    if DREAM_ENGINE_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    touch_user_activity();
    tokio::spawn(async {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let s = crate::storage::read_settings();
            if !s.mind_dreaming_enabled.unwrap_or(false) {
                continue;
            }
            if !is_system_idle(DREAM_IDLE_MS) {
                continue;
            }
            if let Err(e) = run_dream_cycle_once().await {
                crate::storage::append_log("dreaming.log", &format!("cycle error: {}", e));
            }
        }
    });
}

async fn run_dream_cycle_once() -> Result<(), String> {
    let s = crate::storage::read_settings();
    let Some((_pid, url, auth, model)) = crate::providers::find_active_llm(&s) else {
        return Ok(());
    };
    let sessions = crate::sessions::sessions_read_index();
    let now = now_ms();

    // Find the first project that has new session activity & passed cooldown
    let mut target: Option<(String, PathBuf, u64, Vec<crate::sessions::SessionMeta>)> = None;
    let mut by_proj: std::collections::HashMap<String, Vec<crate::sessions::SessionMeta>> = std::collections::HashMap::new();
    for m in sessions.into_iter().filter(|m| !m.archived) {
        let pname = m
            .project
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("global project")
            .to_string();
        by_proj.entry(pname).or_default().push(m);
    }

    for (pname, mut plist) in by_proj {
        plist.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
        let newest_ms = plist.first().map(|m| m.updated_ms).unwrap_or(0);
        if newest_ms == 0 {
            continue;
        }
        let proj_dir = ensure_project_dir(&pname);
        ensure_project_memory(&proj_dir, &pname);
        let st = read_dream_state(&proj_dir);
        if now.saturating_sub(st.last_dream_ms) < DREAM_COOLDOWN_MS {
            continue;
        }
        if newest_ms <= st.last_seen_session_ms {
            continue;
        }
        target = Some((pname, proj_dir, newest_ms, plist));
        break;
    }

    let Some((pname, proj_dir, newest_ms, plist)) = target else {
        return Ok(());
    };
    crate::storage::append_log("dreaming.log", &format!("start project='{}' sessions={}", pname, plist.len()));

    DREAM_RUNNING.store(true, std::sync::atomic::Ordering::SeqCst);
    let _dream_guard = DreamRunningGuard;

    // Build ultra-compact transcript digest (<= 2,200 chars) to minimize token usage
    let mut digest = String::new();
    for m in plist.iter().take(3) {
        let lines = crate::db::read_session_lines(&m.id);
        let mut snippet = String::new();
        for raw in lines.iter().rev().take(12).rev() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
                if let Some(txt) = v.get("text").and_then(|t| t.as_str()) {
                    let role = v.get("ev").and_then(|e| e.as_str()).unwrap_or("msg");
                    if role == "user_msg" || role == "agent_message" {
                        let short: String = txt.trim().chars().take(180).collect();
                        snippet.push_str(&format!("[{}] {}\n", role, short));
                    }
                } else if let Some(rep) = v.get("reply").and_then(|r| r.as_str()) {
                    let short: String = rep.trim().chars().take(180).collect();
                    snippet.push_str(&format!("[reply] {}\n", short));
                }
            }
            if snippet.len() >= 700 {
                break;
            }
        }
        if !snippet.is_empty() {
            digest.push_str(&format!("--- Session: {} ---\n{}\n", m.name, snippet));
        }
        if digest.len() >= 2200 {
            break;
        }
    }

    if digest.trim().is_empty() {
        write_dream_state(&proj_dir, &DreamState { last_dream_ms: now, last_seen_session_ms: newest_ms });
        return Ok(());
    }

    let content = fs::read_to_string(proj_dir.join("DECIA.md")).unwrap_or_default();
    let current_summary = extract_architecture_summary(&content);
    let current_notes = extract_working_notes(&content);
    let notes_block = if current_notes.is_empty() {
        "(none)".to_string()
    } else {
        current_notes.iter().map(|n| format!("- {}", n)).collect::<Vec<_>>().join("\n")
    };
    let summary_block = if current_summary.is_empty() {
        "(empty)".to_string()
    } else {
        current_summary.clone()
    };

    let client = crate::storage::create_http_client_builder()
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    // Optional Decision Model gate (zero output tokens): skip Dreaming LLM when summary exists and no meaningful change occurred
    if !current_summary.is_empty() {
        let settings = crate::storage::read_settings();
        let engines = crate::providers::find_active_decision_engines(&settings);
        if !engines.is_empty() && !crate::decision::planning::should_dream_update(&client, &engines, &current_summary, &digest).await {
            write_dream_state(&proj_dir, &DreamState { last_dream_ms: now, last_seen_session_ms: newest_ms });
            return Ok(());
        }
    }

    let repo_map = build_repo_map(&proj_dir);
    let map_block = if repo_map.is_empty() {
        "(no source map)".to_string()
    } else {
        repo_map
    };

    let prompt = format!(
        "You maintain a project's DECIA.md memory.\n\
         1. Architecture Summary (max 550 chars, 4-6 ultra-short lines):\n\
            - Capture ONLY high-level purpose, data flow, entry points, and build/test conventions.\n\
            - DO NOT list file paths or symbol names (the live Repo Map already provides them).\n\
            - Return \"summary\": null if Current Architecture Summary is still accurate; otherwise return the updated string (<= 550 chars).\n\
         2. Working Notes & Preferences (max {} items total):\n\
            - `prune`: exact stale/duplicate strings from Current Working Notes.\n\
            - `add`: at most 1-2 durable conventions (<= 12 words each).\n\
         Respond ONLY with valid JSON: {{\"summary\":string|null,\"prune\":[...],\"add\":[...]}}\n\n\
         Current Architecture Summary:\n{}\n\n\
         Live Repo Map (already injected separately):\n{}\n\n\
         Current Working Notes:\n{}\n\n\
         Recent Sessions:\n{}",
        MAX_WORKING_NOTES, summary_block, map_block, notes_block, digest
    );

    // Abort if user became active while preparing
    if ACTIVE_AGENT_RUNS.load(std::sync::atomic::Ordering::SeqCst) > 0 {
        return Ok(());
    }

    let body = serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
        "max_tokens": 1024,
        "temperature": 0.1
    });
    let (ok, _st, resp_text) = if let Ok(r) = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Authorization", auth)
        .json(&body)
        .send()
        .await
    {
        let code = r.status().as_u16();
        let succ = r.status().is_success();
        let txt = r.text().await.unwrap_or_default();
        (succ, code, txt)
    } else {
        (false, 0, String::new())
    };

    // Always record dream timestamp/session watermark so we respect cooldown even on transient errors
    write_dream_state(&proj_dir, &DreamState { last_dream_ms: now, last_seen_session_ms: newest_ms });

    if !ok || resp_text.is_empty() {
        return Ok(());
    }
    let val: serde_json::Value = serde_json::from_str(&resp_text).unwrap_or(serde_json::Value::Null);
    let reply_str = val
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");
    let json_slice = if let (Some(a), Some(b)) = (reply_str.find('{'), reply_str.rfind('}')) {
        &reply_str[a..=b]
    } else {
        return Ok(());
    };
    #[derive(serde::Deserialize)]
    struct DreamPlan {
        #[serde(default)]
        summary: Option<String>,
        #[serde(default)]
        prune: Vec<String>,
        #[serde(default)]
        add: Vec<String>,
    }
    let Ok(plan) = serde_json::from_str::<DreamPlan>(json_slice) else {
        return Ok(());
    };

    // 0. Update Architecture Summary if provided and changed
    let mut added_count = 0usize;
    let mut pending_count = 0usize;
    let mut summary_updated = false;
    let mut pruned_count = 0usize;

    if let Some(raw_sum) = plan.summary {
        let clean_sum: String = raw_sum.trim().chars().take(MAX_ARCH_SUMMARY_CHARS).collect();
        let clean_sum = clean_sum.trim().to_string();
        if !clean_sum.is_empty() && clean_sum != current_summary {
            update_architecture_summary_in_decia_md(&proj_dir, &clean_sum);
            summary_updated = true;
        }
    }

    // 1. Prune stale/duplicate notes
    let mut updated_notes = current_notes.clone();
    if !plan.prune.is_empty() {
        updated_notes.retain(|n| {
            !plan.prune.iter().any(|p| p.trim().trim_start_matches("- ").eq_ignore_ascii_case(n.trim()))
        });
        pruned_count = current_notes.len().saturating_sub(updated_notes.len());
        if pruned_count > 0 {
            update_working_notes_in_decia_md(&proj_dir, &updated_notes);
        }
    }

    // 2. Propose or commit new short rules (respecting MAX_WORKING_NOTES & mind_require_approval)
    let room = MAX_WORKING_NOTES.saturating_sub(updated_notes.len());
    for raw_rule in plan.add.into_iter().take(room.min(2)) {
        let clean = raw_rule.trim().trim_start_matches("- ").trim().to_string();
        let char_len = clean.chars().count();
        if char_len < 5 || char_len > 140 {
            continue;
        }
        if updated_notes.iter().any(|n| n.eq_ignore_ascii_case(&clean)) {
            continue;
        }
        let (committed, _) = propose_or_commit_rule(&proj_dir, &clean);
        if committed {
            added_count += 1;
        } else {
            pending_count += 1;
        }
    }

    crate::storage::append_log(
        "dreaming.log",
        &format!(
            "done project='{}' summary_updated={} pruned={} added={} pending={}",
            pname, summary_updated, pruned_count, added_count, pending_count
        ),
    );

    Ok(())
}

fn is_ignored_tree_name(fname: &str) -> bool {
    fname.starts_with('.')
        || matches!(
            fname,
            "node_modules" | "target" | "__pycache__" | "dist" | "build" | "venv" | ".git" | "snapshots"
        )
}

fn is_binary_ext(path: &std::path::Path) -> bool {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    matches!(
        ext.as_str(),
        "exe" | "dll" | "so" | "dylib" | "bin" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "mp4" | "mp3" | "zip" | "tar" | "gz" | "pdf"
    )
}

fn read_sorted_entries(dir: &std::path::Path) -> Vec<fs::DirEntry> {
    let Ok(entries) = fs::read_dir(dir) else { return vec![]; };
    let mut list: Vec<fs::DirEntry> = entries
        .flatten()
        .filter(|e| !is_ignored_tree_name(&e.file_name().to_string_lossy()))
        .collect();
    list.sort_by_key(|e| (e.path().is_file(), e.file_name()));
    list
}

fn format_omitted_summary(more_dirs: usize, more_files: usize) -> Option<String> {
    match (more_dirs, more_files) {
        (0, 0) => None,
        (d, 0) => Some(format!("(+{} more folder{})", d, if d == 1 { "" } else { "s" })),
        (0, f) => Some(format!("(+{} more file{})", f, if f == 1 { "" } else { "s" })),
        (d, f) => Some(format!(
            "(+{} more folder{}, {} more file{})",
            d,
            if d == 1 { "" } else { "s" },
            f,
            if f == 1 { "" } else { "s" }
        )),
    }
}

pub fn scan_workspace_tree(dir: &std::path::Path, max_items: usize) -> String {
    if !dir.is_dir() {
        return String::new();
    }
    let root_entries = read_sorted_entries(dir);
    if root_entries.is_empty() {
        return "(empty project directory)".to_string();
    }

    let root_cap = max_items.min(25).max(8);
    let sub_cap = 10usize;
    let max_expanded_subs = 8usize;

    let mut out = Vec::new();
    let mut expanded_subs = 0usize;
    let mut omitted_root_dirs = 0usize;
    let mut omitted_root_files = 0usize;

    for (idx, entry) in root_entries.iter().enumerate() {
        let path = entry.path();
        let fname = entry.file_name().to_string_lossy().to_string();
        let is_dir = path.is_dir();

        if idx >= root_cap {
            if is_dir {
                omitted_root_dirs += 1;
            } else {
                omitted_root_files += 1;
            }
            continue;
        }

        if is_dir {
            let sub_entries = read_sorted_entries(&path);
            if sub_entries.is_empty() {
                out.push(format!("  {}/ (empty)", fname));
                continue;
            }
            out.push(format!("  {}/", fname));
            let mut sub_dir_names: Vec<String> = Vec::new();
            let mut sub_dirs_omitted = 0usize;
            let mut sub_files_omitted = 0usize;
            let mut sub_files_shown = 0usize;
            let allow_expand = expanded_subs < max_expanded_subs;
            if allow_expand {
                expanded_subs += 1;
            }
            for se in sub_entries {
                let sp = se.path();
                if sp.is_dir() {
                    if allow_expand && sub_dir_names.len() < 8 {
                        let dname = se.file_name().to_string_lossy().to_string();
                        let mut inner_names: Vec<String> = read_sorted_entries(&sp)
                            .into_iter()
                            .take(6)
                            .map(|ie| {
                                let nm = ie.file_name().to_string_lossy().to_string();
                                if ie.path().is_dir() { format!("{}/", nm) } else { nm }
                            })
                            .collect();
                        if inner_names.is_empty() {
                            sub_dir_names.push(format!("{}/", dname));
                        } else {
                            if read_sorted_entries(&sp).len() > 6 {
                                inner_names.push("…".to_string());
                            }
                            sub_dir_names.push(format!("{}/ [{}]", dname, inner_names.join(", ")));
                        }
                    } else {
                        sub_dirs_omitted += 1;
                    }
                } else if allow_expand && sub_files_shown < sub_cap {
                    let sname = se.file_name().to_string_lossy().to_string();
                    if is_binary_ext(&sp) {
                        out.push(format!("    {}", sname));
                    } else {
                        let sz = se.metadata().map(|m| m.len()).unwrap_or(0);
                        out.push(format!("    {} ({})", sname, format_file_size(sz)));
                    }
                    sub_files_shown += 1;
                } else {
                    sub_files_omitted += 1;
                }
            }
            if !sub_dir_names.is_empty() {
                out.push(format!("    subdirs: {}", sub_dir_names.join(", ")));
            }
            if let Some(sum) = format_omitted_summary(sub_dirs_omitted, sub_files_omitted) {
                out.push(format!("    {}", sum));
            }
        } else if is_binary_ext(&path) {
            out.push(format!("  {}", fname));
        } else {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(format!("  {} ({})", fname, format_file_size(size)));
        }
    }

    if let Some(sum) = format_omitted_summary(omitted_root_dirs, omitted_root_files) {
        out.push(format!("  {}", sum));
    }
    out.join("\n")
}

/// Checks if an explicit filename with an extension is mentioned in the user message or target path.
pub fn infer_explicit_filename_in_dir(raw_path: &str, message: &str) -> Option<String> {
    let trimmed = raw_path.trim();
    let base_dir = if trimmed.is_empty() || trimmed == "." {
        ".".to_string()
    } else {
        trimmed.trim_end_matches(['/', '\\']).to_string()
    };

    // 1. Check if an explicit filename with an extension is mentioned in the message
    let tokens: Vec<&str> = message.split_whitespace().collect();
    for token in &tokens {
        let clean = token.trim_matches(|c: char| {
            c == '\'' || c == '"' || c == '`' || c == '(' || c == ')' || c == '[' || c == ']' ||
            c == '{' || c == '}' || c == '«' || c == '»' || c == ',' || c == ':' || c == ';' ||
            c == '،' || c == '؛' || c == '؟' || c == '?' || c == '!'
        });
        if clean.contains('.') && !clean.ends_with('/') && !clean.ends_with('\\') && !clean.starts_with('.') {
            if let Some(ext) = clean.rsplit('.').next() {
                let e = ext.to_lowercase();
                if !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()) && !e.chars().all(|c| c.is_ascii_digit()) {
                    return Some(if base_dir == "." {
                        clean.to_string()
                    } else {
                        format!("{}/{}", base_dir, clean)
                    });
                }
            }
        }
    }

    // 2. Check for quoted tokens in message (e.g. "my_file.py" or 'script.py')
    for q in crate::decision::quoted_args(message) {
        let q_clean = q.trim();
        if !q_clean.is_empty() && !q_clean.contains(' ') && q_clean.len() <= 40 {
            if q_clean.contains('.') {
                return Some(if base_dir == "." {
                    q_clean.to_string()
                } else {
                    format!("{}/{}", base_dir, q_clean)
                });
            }
        }
    }

    // 3. Check for names following keywords like "به اسم", "به نام", "named", "called"
    let ml = message.to_lowercase();
    for prefix in ["به اسم ", "به نام ", "با اسم ", "با نام ", "با عنوان ", "named ", "called ", "name: "] {
        if let Some(idx) = ml.find(prefix) {
            let after = &message[idx + prefix.len()..];
            if let Some(first_word) = after.split_whitespace().next() {
                let clean = first_word.trim_matches(|c: char| {
                    c == '\'' || c == '"' || c == '`' || c == '(' || c == ')' || c == '«' || c == '»' ||
                    c == ',' || c == ':' || c == ';' || c == '،' || c == '؛' || c == '؟' || c == '?'
                });
                if !clean.is_empty() && clean.len() <= 40 && !clean.contains('/') && !clean.contains('\\') && clean.contains('.') {
                    return Some(if base_dir == "." {
                        clean.to_string()
                    } else {
                        format!("{}/{}", base_dir, clean)
                    });
                }
            }
        }
    }

    None
}

/// Fallback path resolution when LLM is offline or no name is determined
pub fn infer_target_file_in_dir(raw_path: &str, message: &str) -> String {
    if let Some(explicit) = infer_explicit_filename_in_dir(raw_path, message) {
        return explicit;
    }

    let trimmed = raw_path.trim();
    let base_dir = if trimmed.is_empty() || trimmed == "." {
        ".".to_string()
    } else {
        trimmed.trim_end_matches(['/', '\\']).to_string()
    };

    // If raw_path already has a recognized file extension, it is already a complete file path!
    let p_path = std::path::Path::new(&base_dir);
    if let Some(ext_os) = p_path.extension() {
        let e = ext_os.to_string_lossy().to_lowercase();
        if !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()) && !e.chars().all(|c| c.is_ascii_digit()) {
            return base_dir;
        }
    }

    let candidate = format!("{}/main.txt", base_dir);
    if !std::path::Path::new(&candidate).exists() {
        return candidate;
    }

    for i in 2..30 {
        let indexed = format!("{}/main_{}.txt", base_dir, i);
        if !std::path::Path::new(&indexed).exists() {
            return indexed;
        }
    }

    candidate
}
