use axum::Json;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Metadata for a discovered skill folder under `<data_dir>/skills/<id>/SKILL.md`.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkillInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub path: String,
    pub enabled: bool,
    pub has_scripts: bool,
    pub has_references: bool,
    pub is_decia_created: bool,
    #[serde(default)]
    pub is_builtin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_mcp_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_mcp_name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkillAttachedFile {
    pub name: String,
    pub subdir: String,
    pub description: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Deserialize)]
pub struct SkillSaveReq {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub body: String,
    #[serde(default)]
    pub files: Vec<SkillAttachedFile>,
}

#[derive(Deserialize)]
pub struct SkillSchemaSyncReq {
    pub body: String,
    #[serde(default)]
    pub files: Vec<SkillAttachedFile>,
}

#[derive(Deserialize)]
pub struct SkillImportFolderFile {
    pub path: String,
    pub content_base64: String,
}

#[derive(Deserialize)]
pub struct SkillImportFolderReq {
    pub folder_name: String,
    pub files: Vec<SkillImportFolderFile>,
}

#[derive(Deserialize)]
pub struct SkillImportZipReq {
    pub filename: String,
    pub data_base64: String,
    #[serde(default)]
    pub password: Option<String>,
}

#[derive(Deserialize)]
pub struct SkillToggleReq {
    pub id: String,
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct SkillIdReq {
    pub id: String,
}

const RESOURCES_START: &str = "<!-- DECIA_RESOURCES_START -->";
const RESOURCES_END: &str = "<!-- DECIA_RESOURCES_END -->";

/// Returns `<data_dir>/skills`, creating the directory if it does not exist.
pub fn skills_dir() -> PathBuf {
    let dir = crate::storage::data_dir().join("skills");
    if !dir.exists() {
        let _ = fs::create_dir_all(&dir);
    }
    dir
}

/// Ensures the skills directory exists at server startup.
pub fn ensure_skills_dir() {
    let _ = skills_dir();
}

/// Sanitizes a skill folder name to safe single-segment characters (`[a-z0-9-_]`).
fn sanitize_skill_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            prev_dash = false;
        } else if (lower == '-' || lower == ' ' || lower == '.') && !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "custom-skill".to_string()
    } else {
        out
    }
}

fn is_valid_existing_id(id: &str) -> bool {
    !id.is_empty()
        && !id.contains('/')
        && !id.contains('\\')
        && !id.contains("..")
        && id != "."
        && !id.starts_with('.')
}

fn sanitize_rel_path(rel: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in rel.replace('\\', "/").split('/') {
        let p = part.trim();
        if p.is_empty() || p == "." {
            continue;
        }
        if p == ".." || p.contains(':') {
            return None;
        }
        out.push(p);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn sanitize_subdir(subdir: &str) -> &'static str {
    match subdir.trim() {
        "scripts" => "scripts",
        _ => "references",
    }
}

fn find_skill_md_in_dir(dir: &Path) -> Option<PathBuf> {
    let primary = dir.join("SKILL.md");
    if primary.is_file() {
        return Some(primary);
    }
    let lower = dir.join("skill.md");
    if lower.is_file() {
        return Some(lower);
    }
    None
}

/// Extracts `(name, description, body)` from a `SKILL.md` file with optional YAML frontmatter.
pub fn parse_skill_md(raw: &str, fallback_name: &str) -> (String, String, String) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut body = trimmed.to_string();

    if let Some(after_open) = trimmed.strip_prefix("---") {
        let after_open = after_open
            .strip_prefix("\r\n")
            .or_else(|| after_open.strip_prefix('\n'))
            .unwrap_or(after_open);
        if let Some(end_idx) = after_open.find("\n---") {
            let fm = &after_open[..end_idx];
            let rest = &after_open[end_idx + 4..];
            body = rest.trim_start_matches(['\r', '\n']).to_string();
            for line in fm.lines() {
                let l = line.trim();
                if let Some(val) = l.strip_prefix("name:") {
                    let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !v.is_empty() {
                        name = v.to_string();
                    }
                } else if let Some(val) = l.strip_prefix("description:") {
                    let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if !v.is_empty() {
                        description = v.to_string();
                    }
                }
            }
        }
    }

    if description.is_empty() {
        for line in body.lines() {
            let l = line.trim();
            if !l.is_empty() && !l.starts_with('#') && !l.starts_with("<!--") {
                description = l.chars().take(180).collect();
                break;
            }
        }
    }

    (name, description, body)
}

/// Builds or updates the `## Attached Resources` section inside the Markdown body.
pub fn sync_body_with_resources(body: &str, files: &[SkillAttachedFile]) -> String {
    let clean_base = if let (Some(s), Some(e)) = (body.find(RESOURCES_START), body.find(RESOURCES_END)) {
        if e >= s {
            let before = body[..s].trim_end();
            let after = body[e + RESOURCES_END.len()..].trim_start();
            if after.is_empty() {
                before.to_string()
            } else if before.is_empty() {
                after.to_string()
            } else {
                format!("{}\n\n{}", before, after)
            }
        } else {
            body.trim_end().to_string()
        }
    } else {
        body.trim_end().to_string()
    };

    if files.is_empty() {
        return clean_base;
    }

    let mut block = String::from(RESOURCES_START);
    block.push_str("\n## Attached Resources\n");
    block.push_str("Use `read_file` (or `run_command` for scripts) on these bundled files when needed:\n");
    for f in files {
        let sub = sanitize_subdir(&f.subdir);
        let desc = f.description.trim().replace('\n', " ");
        let desc_text = if desc.is_empty() { "(description pending)" } else { &desc };
        block.push_str(&format!("- `{}/{}`: {}\n", sub, f.name.trim(), desc_text));
    }
    block.push_str(RESOURCES_END);

    if clean_base.is_empty() {
        block
    } else {
        format!("{}\n\n{}", clean_base, block)
    }
}

fn parse_resource_descriptions(body: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in body.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("- `") {
            if let Some(end_tick) = rest.find("`:") {
                let rel = rest[..end_tick].trim().to_string();
                let desc = rest[end_tick + 2..].trim().to_string();
                map.insert(rel, desc);
            }
        }
    }
    map
}

fn collect_attached_files(skill_dir: &Path, body: &str) -> Vec<SkillAttachedFile> {
    let descs = parse_resource_descriptions(body);
    let mut out = Vec::new();
    for subdir in ["references", "scripts"] {
        let d = skill_dir.join(subdir);
        if let Ok(rd) = fs::read_dir(&d) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let rel = format!("{}/{}", subdir, name);
                    let description = descs.get(&rel).cloned().unwrap_or_default();
                    let content = fs::read_to_string(&p).unwrap_or_default();
                    out.push(SkillAttachedFile {
                        name,
                        subdir: subdir.to_string(),
                        description,
                        content,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn is_decia_skill_md(raw: &str) -> bool {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Some(after_open) = trimmed.strip_prefix("---") {
        let after_open = after_open
            .strip_prefix("\r\n")
            .or_else(|| after_open.strip_prefix('\n'))
            .unwrap_or(after_open);
        if let Some(end_idx) = after_open.find("\n---") {
            let fm = &after_open[..end_idx];
            for line in fm.lines() {
                if let Some(val) = line.trim().strip_prefix("created_by:") {
                    let v = val.trim().trim_matches('"').trim_matches('\'').trim();
                    if v.eq_ignore_ascii_case("decia") {
                        return true;
                    }
                }
            }
        }
    }
    raw.contains(RESOURCES_START)
}

/// Lists all valid skill folders under `skills_dir()`, sorted by name.
pub fn list_skills() -> Vec<SkillInfo> {
    let dir = skills_dir();
    let settings = crate::storage::read_settings();
    let disabled: HashSet<String> = settings
        .disabled_skills
        .unwrap_or_default()
        .into_iter()
        .collect();
    let enabled_builtin: HashSet<String> = settings
        .enabled_builtin_skills
        .unwrap_or_default()
        .into_iter()
        .collect();

    let mut out = Vec::new();
    for b in crate::builtin_skills::all_builtin_skills() {
        out.push(SkillInfo {
            id: b.id.to_string(),
            name: b.name.to_string(),
            description: b.description.to_string(),
            path: b.path.to_string(),
            enabled: enabled_builtin.contains(b.id),
            has_scripts: b.has_scripts,
            has_references: b.has_references,
            is_decia_created: false,
            is_builtin: true,
            linked_mcp_id: None,
            linked_mcp_name: None,
        });
    }

    let Ok(entries) = fs::read_dir(&dir) else {
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        return out;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        if folder_name.starts_with('.') {
            continue;
        }
        let Some(md_path) = find_skill_md_in_dir(&path) else {
            continue;
        };
        let Ok(raw) = fs::read_to_string(&md_path) else {
            continue;
        };
        let (name, description, _) = parse_skill_md(&raw, &folder_name);
        let is_decia_created = is_decia_skill_md(&raw);
        let enabled = !disabled.contains(&folder_name);
        let has_scripts = path.join("scripts").is_dir();
        let has_references = path.join("references").is_dir();
        let linked_mcp = settings.mcp_servers.as_ref().and_then(|list| {
            list.iter().find(|m| {
                m.linked_skill.as_deref() == Some(folder_name.as_str())
                    || (m.id == "forma" && folder_name == "forma")
            })
        });
        out.push(SkillInfo {
            id: folder_name,
            name,
            description,
            path: md_path.to_string_lossy().into_owned(),
            enabled,
            has_scripts,
            has_references,
            is_decia_created,
            is_builtin: false,
            linked_mcp_id: linked_mcp.map(|m| m.id.clone()),
            linked_mcp_name: linked_mcp.map(|m| m.name.clone()),
        });
    }

    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Builds the progressive-disclosure `<skills>` summary for the system prompt.
/// Returns empty string when no enabled skills exist (zero token overhead).
pub fn skills_context_summary() -> String {
    let enabled: Vec<SkillInfo> = list_skills().into_iter().filter(|s| s.enabled).collect();
    if enabled.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "[Available Skills (Progressive Disclosure)]:\n\
         This is the authoritative list of currently enabled skills (including built-in skills). Do not scan the skills folder on disk to list them. When a user's request matches a skill below, read its SKILL.md via `read_file` before proceeding.\n",
    );
    for s in enabled {
        let desc = if s.description.is_empty() {
            "No description provided.".to_string()
        } else {
            s.description.replace('\n', " ")
        };
        out.push_str(&format!("- {} ({}): {}\n", s.name, s.path, desc));
    }
    out.trim_end().to_string()
}

pub async fn skills_list_handler() -> Json<serde_json::Value> {
    let dir = skills_dir();
    let skills = list_skills();
    Json(serde_json::json!({
        "ok": true,
        "skills_dir": dir.to_string_lossy(),
        "skills": skills,
    }))
}

pub async fn skills_get_handler(Json(req): Json<SkillIdReq>) -> Json<serde_json::Value> {
    if !is_valid_existing_id(&req.id) {
        return Json(serde_json::json!({ "ok": false, "error": "Invalid skill id" }));
    }
    let dir = skills_dir().join(&req.id);
    let Some(md_path) = find_skill_md_in_dir(&dir) else {
        return Json(serde_json::json!({ "ok": false, "error": "Skill not found" }));
    };
    match fs::read_to_string(&md_path) {
        Ok(raw) => {
            let (name, description, body) = parse_skill_md(&raw, &req.id);
            let files = collect_attached_files(&dir, &body);
            Json(serde_json::json!({
                "ok": true,
                "id": req.id,
                "name": name,
                "description": description,
                "body": body,
                "files": files,
                "path": md_path.to_string_lossy(),
            }))
        }
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
    }
}

pub async fn skills_sync_schema_handler(Json(req): Json<SkillSchemaSyncReq>) -> Json<serde_json::Value> {
    let synced = sync_body_with_resources(&req.body, &req.files);
    Json(serde_json::json!({
        "ok": true,
        "body": synced,
    }))
}

pub async fn skills_save_handler(Json(req): Json<SkillSaveReq>) -> Json<serde_json::Value> {
    let name = req.name.trim();
    if name.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Skill name is required" }));
    }
    for f in &req.files {
        if f.description.trim().is_empty() {
            return Json(serde_json::json!({
                "ok": false,
                "error": format!("Description is required for attached file '{}'", f.name),
            }));
        }
    }
    let id = match req.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(existing) if is_valid_existing_id(existing) => existing.to_string(),
        _ => sanitize_skill_id(name),
    };
    let dir = skills_dir().join(&id);
    if let Err(e) = fs::create_dir_all(&dir) {
        return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
    }

    // Sync attached files into references/ and scripts/
    let mut keep_paths: HashSet<PathBuf> = HashSet::new();
    for f in &req.files {
        let Some(clean_name) = sanitize_rel_path(&f.name).and_then(|p| p.file_name().map(PathBuf::from)) else {
            continue;
        };
        let sub = sanitize_subdir(&f.subdir);
        let target_dir = dir.join(sub);
        let _ = fs::create_dir_all(&target_dir);
        let target = target_dir.join(&clean_name);
        if let Err(e) = fs::write(&target, &f.content) {
            return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
        }
        keep_paths.insert(target);
    }
    for sub in ["references", "scripts"] {
        let sub_dir = dir.join(sub);
        if let Ok(rd) = fs::read_dir(&sub_dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() && !keep_paths.contains(&p) {
                    let _ = fs::remove_file(p);
                }
            }
        }
    }

    let safe_name = name.replace('\n', " ");
    let safe_desc = req.description.trim().replace('\n', " ");
    let final_body = sync_body_with_resources(&req.body, &req.files);
    let content = format!(
        "---\nname: {}\ndescription: {}\ncreated_by: decia\nversion: 1\n---\n\n{}\n",
        safe_name,
        safe_desc,
        final_body.trim()
    );
    let md_path = dir.join("SKILL.md");
    if let Err(e) = fs::write(&md_path, content) {
        return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
    }
    Json(serde_json::json!({
        "ok": true,
        "id": id,
        "path": md_path.to_string_lossy(),
        "skills": list_skills(),
    }))
}

fn decode_base64_bytes(b64: &str) -> Result<Vec<u8>, String> {
    let clean: String = b64.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let table = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let bytes = clean.as_bytes();
    if bytes.len() % 4 != 0 {
        return Err("Invalid base64 payload".to_string());
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let a = table(chunk[0]).ok_or_else(|| "Invalid base64".to_string())?;
        let b = table(chunk[1]).ok_or_else(|| "Invalid base64".to_string())?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = table(chunk[2]).ok_or_else(|| "Invalid base64".to_string())?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = table(chunk[3]).ok_or_else(|| "Invalid base64".to_string())?;
                out.push((c << 6) | d);
            }
        }
    }
    Ok(out)
}

fn find_skill_root(base: &Path) -> Option<PathBuf> {
    if find_skill_md_in_dir(base).is_some() {
        return Some(base.to_path_buf());
    }
    if let Ok(rd) = fs::read_dir(base) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() && find_skill_md_in_dir(&p).is_some() {
                return Some(p);
            }
        }
    }
    None
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let target = dst.join(name);
        if p.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub async fn skills_import_folder_handler(Json(req): Json<SkillImportFolderReq>) -> Json<serde_json::Value> {
    let has_skill_md = req.files.iter().any(|f| {
        let low = f.path.replace('\\', "/").to_ascii_lowercase();
        low == "skill.md" || low.ends_with("/skill.md")
    });
    if !has_skill_md {
        return Json(serde_json::json!({
            "ok": false,
            "error": "No SKILL.md found in the dropped folder",
        }));
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_dir = skills_dir().join(format!(".tmp_import_{}", stamp));
    if let Err(e) = fs::create_dir_all(&tmp_dir) {
        return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
    }

    for f in &req.files {
        let Some(rel) = sanitize_rel_path(&f.path) else {
            continue;
        };
        let Ok(bytes) = decode_base64_bytes(&f.content_base64) else {
            continue;
        };
        let dest = tmp_dir.join(rel);
        if let Some(parent) = dest.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(dest, bytes);
    }

    let res = finalize_imported_dir(&tmp_dir, &req.folder_name);
    let _ = fs::remove_dir_all(&tmp_dir);
    res
}

fn finalize_imported_dir(tmp_dir: &Path, fallback_name: &str) -> Json<serde_json::Value> {
    let Some(root) = find_skill_root(tmp_dir) else {
        return Json(serde_json::json!({
            "ok": false,
            "error": "No SKILL.md found inside the imported archive or folder",
        }));
    };
    let Some(md_path) = find_skill_md_in_dir(&root) else {
        return Json(serde_json::json!({ "ok": false, "error": "SKILL.md missing" }));
    };
    let raw = fs::read_to_string(&md_path).unwrap_or_default();
    let stem = Path::new(fallback_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback_name);
    let (parsed_name, _, _) = parse_skill_md(&raw, stem);
    let skill_id = sanitize_skill_id(if !parsed_name.is_empty() { &parsed_name } else { stem });
    let final_dir = skills_dir().join(&skill_id);
    if final_dir.exists() {
        return Json(serde_json::json!({
            "ok": false,
            "duplicate": true,
            "error": "A skill with this name already exists",
        }));
    }
    if let Err(e) = copy_dir_recursive(&root, &final_dir) {
        return Json(serde_json::json!({ "ok": false, "error": e }));
    }
    Json(serde_json::json!({
        "ok": true,
        "id": skill_id,
        "skills": list_skills(),
    }))
}

fn hide_console_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn extract_zip_with_tools(zip_path: &Path, dest_dir: &Path, password: Option<&str>) -> Result<(), String> {
    let pw = password.unwrap_or("");
    let zip_s = zip_path.to_string_lossy().into_owned();
    let dst_s = dest_dir.to_string_lossy().into_owned();

    // 1. Try 7z / 7za (handles both ZipCrypto & AES-256 ZIPs cross-platform)
    let seven_z_bins: &[&str] = if cfg!(windows) {
        &[
            "7z",
            "7za",
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files (x86)\7-Zip\7z.exe",
        ]
    } else {
        &["7z", "7za"]
    };
    for bin in seven_z_bins {
        let mut cmd = Command::new(bin);
        hide_console_window(&mut cmd);
        cmd.arg("x").arg(&zip_s).arg(format!("-o{}", dst_s)).arg("-y");
        if pw.is_empty() {
            cmd.arg("-p");
        } else {
            cmd.arg(format!("-p{}", pw));
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Ok(());
            }
            let err = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .to_lowercase();
            if err.contains("wrong password") || err.contains("password") || err.contains("encrypted") {
                return Err(if pw.is_empty() { "NEEDS_PASSWORD" } else { "INVALID_PASSWORD" }.to_string());
            }
        }
    }

    // 2. Try unzip (macOS / Linux / Git for Windows)
    let unzip_bins: &[&str] = if cfg!(windows) {
        &[r"C:\Program Files\Git\usr\bin\unzip.exe"]
    } else {
        &["unzip"]
    };
    for bin in unzip_bins {
        let mut cmd = Command::new(bin);
        hide_console_window(&mut cmd);
        cmd.arg("-q").arg("-o");
        if !pw.is_empty() {
            cmd.arg("-P").arg(pw);
        } else {
            cmd.arg("-P").arg("");
        }
        cmd.arg(&zip_s).arg("-d").arg(&dst_s);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Ok(());
            }
            let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
            if err.contains("incorrect password") || err.contains("bad password") {
                return Err("INVALID_PASSWORD".to_string());
            }
            if err.contains("password") || err.contains("encrypted") {
                return Err(if pw.is_empty() { "NEEDS_PASSWORD" } else { "INVALID_PASSWORD" }.to_string());
            }
        }
    }

    // 3. Try Python zipfile (handles ZipCrypto password-protected & standard ZIPs)
    let py_bins: Vec<String> = if cfg!(windows) {
        let mut list = vec!["py".to_string()];
        if let Ok(la) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(la).join("Python").join("bin").join("python.exe");
            if p.is_file() {
                list.push(p.to_string_lossy().into_owned());
            }
        }
        list.push("python3".to_string());
        list
    } else {
        vec!["python3".to_string(), "python".to_string()]
    };
    let mut aes_unsupported = false;
    for py in &py_bins {
        let script = "import sys, zipfile; z=zipfile.ZipFile(sys.argv[1]); pwd=sys.argv[3].encode() if sys.argv[3] else None; z.extractall(sys.argv[2], pwd=pwd)";
        let mut cmd = Command::new(py);
        hide_console_window(&mut cmd);
        cmd.args(["-c", script, &zip_s, &dst_s, pw]);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                return Ok(());
            }
            let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
            if err.contains("password required") || err.contains("encrypted") {
                return Err("NEEDS_PASSWORD".to_string());
            }
            if err.contains("bad password") {
                return Err("INVALID_PASSWORD".to_string());
            }
            if err.contains("compression method is not supported") || err.contains("notimplementederror") {
                aes_unsupported = true;
            }
        }
    }
    if aes_unsupported {
        return Err("AES-encrypted ZIP requires 7-Zip installed on your system (or use standard ZipCrypto password)".to_string());
    }

    // 4. Fallback on Windows without password: tar.exe / PowerShell Expand-Archive
    if cfg!(windows) && pw.is_empty() {
        let mut tar_cmd = Command::new("tar");
        hide_console_window(&mut tar_cmd);
        tar_cmd.args(["-xf", &zip_s, "-C", &dst_s]);
        if let Ok(out) = tar_cmd.output() {
            if out.status.success() {
                return Ok(());
            }
        }
        let mut ps_cmd = Command::new("powershell");
        hide_console_window(&mut ps_cmd);
        ps_cmd.args([
            "-NoProfile",
            "-Command",
            "Expand-Archive -LiteralPath $args[0] -DestinationPath $args[1] -Force",
            &zip_s,
            &dst_s,
        ]);
        if let Ok(out) = ps_cmd.output() {
            if out.status.success() {
                return Ok(());
            }
        }
    }

    Err(if pw.is_empty() {
        "Could not extract ZIP archive (if it is password-protected, enter the password or install 7-Zip/Python)".to_string()
    } else {
        "Password-protected ZIP extraction requires 7-Zip or Python installed on your system".to_string()
    })
}

pub async fn skills_import_zip_handler(Json(req): Json<SkillImportZipReq>) -> Json<serde_json::Value> {
    let bytes = match decode_base64_bytes(&req.data_base64) {
        Ok(b) => b,
        Err(e) => return Json(serde_json::json!({ "ok": false, "error": e })),
    };

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp_dir = skills_dir().join(format!(".tmp_zip_{}", stamp));
    let zip_path = skills_dir().join(format!(".tmp_zip_{}.zip", stamp));
    let _ = fs::create_dir_all(&tmp_dir);
    if let Err(e) = fs::write(&zip_path, &bytes) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
    }

    let extract_res = extract_zip_with_tools(&zip_path, &tmp_dir, req.password.as_deref());
    let _ = fs::remove_file(&zip_path);

    let res = match extract_res {
        Ok(()) => finalize_imported_dir(&tmp_dir, &req.filename),
        Err(code) if code == "NEEDS_PASSWORD" => Json(serde_json::json!({
            "ok": false,
            "needs_password": true,
            "error": "This ZIP archive is password-protected",
        })),
        Err(code) if code == "INVALID_PASSWORD" => Json(serde_json::json!({
            "ok": false,
            "needs_password": true,
            "invalid_password": true,
            "error": "Incorrect ZIP password",
        })),
        Err(msg) => Json(serde_json::json!({ "ok": false, "error": msg })),
    };
    let _ = fs::remove_dir_all(&tmp_dir);
    res
}

pub async fn skills_toggle_handler(Json(req): Json<SkillToggleReq>) -> Json<serde_json::Value> {
    if !is_valid_existing_id(&req.id) {
        return Json(serde_json::json!({ "ok": false, "error": "Invalid skill id" }));
    }
    let mut settings = crate::storage::read_settings();
    if crate::builtin_skills::is_builtin_skill(&req.id) {
        let mut enabled_builtin = settings.enabled_builtin_skills.unwrap_or_default();
        if req.enabled {
            if !enabled_builtin.iter().any(|x| x == &req.id) {
                enabled_builtin.push(req.id.clone());
            }
        } else {
            enabled_builtin.retain(|x| x != &req.id);
        }
        settings.enabled_builtin_skills = if enabled_builtin.is_empty() { None } else { Some(enabled_builtin) };
        crate::storage::write_settings(&settings);
        return Json(serde_json::json!({
            "ok": true,
            "skills": list_skills(),
        }));
    }
    let mut disabled = settings.disabled_skills.unwrap_or_default();
    if req.enabled {
        disabled.retain(|x| x != &req.id);
    } else if !disabled.iter().any(|x| x == &req.id) {
        disabled.push(req.id.clone());
    }
    settings.disabled_skills = if disabled.is_empty() { None } else { Some(disabled) };
    crate::storage::write_settings(&settings);
    Json(serde_json::json!({
        "ok": true,
        "skills": list_skills(),
    }))
}

pub async fn skills_delete_handler(Json(req): Json<SkillIdReq>) -> Json<serde_json::Value> {
    if !is_valid_existing_id(&req.id) {
        return Json(serde_json::json!({ "ok": false, "error": "Invalid skill id" }));
    }
    if crate::builtin_skills::is_builtin_skill(&req.id) {
        return Json(serde_json::json!({ "ok": false, "error": "Built-in skills cannot be deleted" }));
    }
    let dir = skills_dir().join(&req.id);
    if dir.is_dir() {
        if let Err(e) = fs::remove_dir_all(&dir) {
            return Json(serde_json::json!({ "ok": false, "error": e.to_string() }));
        }
    }
    let mut settings = crate::storage::read_settings();
    let mut settings_dirty = false;
    if let Some(mut disabled) = settings.disabled_skills.take() {
        let before = disabled.len();
        disabled.retain(|x| x != &req.id);
        let after = disabled.len();
        settings.disabled_skills = if disabled.is_empty() { None } else { Some(disabled) };
        if after != before {
            settings_dirty = true;
        }
    }
    let mut deleted_mcp_id: Option<String> = None;
    if let Some(mut servers) = settings.mcp_servers.take() {
        let mut remaining = Vec::with_capacity(servers.len());
        for m in servers.drain(..) {
            let is_linked = m.linked_skill.as_deref() == Some(req.id.as_str())
                || (m.id == "forma" && req.id == "forma");
            if is_linked {
                deleted_mcp_id = Some(m.id.clone());
                let ext_dir = crate::mcp_store::external_mcps_dir().join(&m.id);
                if ext_dir.exists() {
                    let _ = fs::remove_dir_all(&ext_dir);
                }
                settings_dirty = true;
            } else {
                remaining.push(m);
            }
        }
        settings.mcp_servers = Some(remaining);
    }
    if settings_dirty {
        crate::storage::write_settings(&settings);
    }
    let list = list_skills();
    Json(serde_json::json!({
        "ok": true,
        "skills": list,
        "deleted_mcp_id": deleted_mcp_id
    }))
}

pub async fn skills_open_dir_handler() -> Json<serde_json::Value> {
    let dir = skills_dir();
    let abs = if dir.is_relative() {
        std::env::current_dir().map(|c| c.join(&dir)).unwrap_or(dir)
    } else {
        dir
    };
    crate::platform::open_directory_in_explorer(&abs)
}
