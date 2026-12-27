use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedFileItem {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub ext: String,
    pub kind: String,   // "image" | "model3d" | "project"
    pub mcp_id: String, // "forma" | "decia-kroma"
}

#[derive(Debug, Clone)]
struct ExportCandidate {
    path: PathBuf,
    ext: String,
    kind: String,
    mcp_id: String,
}

static TEMP_TURN_EXPORTS: OnceLock<Mutex<HashMap<String, Vec<ExportCandidate>>>> = OnceLock::new();

fn temp_exports() -> &'static Mutex<HashMap<String, Vec<ExportCandidate>>> {
    TEMP_TURN_EXPORTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn is_recommended_mcp(srv: &crate::mcp::McpServerConfig) -> Option<&'static str> {
    let id_lc = srv.id.trim().to_ascii_lowercase();
    let skill_lc = srv
        .linked_skill
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    if id_lc == "forma" || skill_lc == "forma" {
        Some("forma")
    } else if id_lc == "decia-kroma" || skill_lc == "decia-kroma" {
        Some("decia-kroma")
    } else {
        None
    }
}

pub fn classify_extension(mcp_id: &str, ext: &str) -> Option<&'static str> {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match mcp_id {
        "forma" => match e.as_str() {
            "forma" => Some("project"),
            "glb" | "gltf" | "obj" | "stl" | "ply" | "3mf" | "step" | "stp" | "blend" => Some("model3d"),
            "png" | "jpg" | "jpeg" | "webp" | "svg" => Some("image"),
            _ => None,
        },
        "decia-kroma" => match e.as_str() {
            "dck" => Some("project"),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tiff" | "tif" | "tga" | "avif"
            | "ico" => Some("image"),
            _ => None,
        },
        "decia-writer" => match e.as_str() {
            "pdf" => Some("pdf"),
            "docx" | "doc" | "odt" | "rtf" => Some("document"),
            _ => None,
        },
        _ => None,
    }
}

pub fn is_allowed_preview_ext(ext: &str) -> bool {
    classify_extension("forma", ext).is_some()
        || classify_extension("decia-kroma", ext).is_some()
        || classify_extension("decia-writer", ext).is_some()
}

pub fn record_direct_export(session_id: &str, path: &Path, source_id: &str) {
    if session_id.trim().is_empty() {
        return;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let Some(kind) = classify_extension(source_id, &ext) else {
        return;
    };
    let mut guard = temp_exports().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(session_id.to_string())
        .or_default()
        .push(ExportCandidate {
            path: path.to_path_buf(),
            ext,
            kind: kind.to_string(),
            mcp_id: source_id.to_string(),
        });
}

pub fn clear_turn_candidates(session_id: &str) {
    if session_id.trim().is_empty() {
        return;
    }
    let mut guard = temp_exports().lock().unwrap_or_else(|e| e.into_inner());
    guard.remove(session_id);
}

fn collect_paths_from_json_val(val: &serde_json::Value, out: &mut Vec<String>) {
    match val {
        serde_json::Value::String(s) => {
            let t = s.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_paths_from_json_val(item, out);
            }
        }
        serde_json::Value::Object(map) => {
            for k in ["path", "file", "file_path", "exported", "exported_to", "output"] {
                if let Some(v) = map.get(k) {
                    collect_paths_from_json_val(v, out);
                }
            }
        }
        _ => {}
    }
}

fn extract_pipe_export_calls(text: &str, out: &mut Vec<String>) {
    let lower = text.to_ascii_lowercase();
    for fn_name in ["export(", "save("] {
        let mut search_from = 0usize;
        while let Some(rel_idx) = lower[search_from..].find(fn_name) {
            let abs_start = search_from + rel_idx + fn_name.len();
            if abs_start > text.len() {
                break;
            }
            let rest = text[abs_start..].trim_start();
            if let Some(first_ch) = rest.chars().next() {
                if first_ch == '"' || first_ch == '\'' {
                    let after_q = &rest[first_ch.len_utf8()..];
                    if let Some(end_q) = after_q.find(first_ch) {
                        let candidate = after_q[..end_q].trim();
                        if !candidate.is_empty() {
                            out.push(candidate.to_string());
                        }
                    }
                } else {
                    let end_tok = rest
                        .find(|c: char| c == ',' || c == ')' || c == '\n' || c == '\r')
                        .unwrap_or(rest.len());
                    let candidate = rest[..end_tok].trim();
                    if !candidate.is_empty() && !candidate.contains('=') {
                        out.push(candidate.to_string());
                    }
                }
            }
            search_from = abs_start;
        }
    }
}

fn normalize_candidate_path(raw: &str, session_id: &str) -> PathBuf {
    let mut s = raw.trim().trim_matches('"').trim_matches('\'').to_string();
    if cfg!(windows) && s.starts_with("/mnt/") && s.len() >= 7 {
        let bytes = s.as_bytes();
        if bytes[5].is_ascii_alphabetic() && bytes[6] == b'/' {
            let drive = (bytes[5] as char).to_ascii_uppercase();
            let rest = s[7..].replace('/', "\\");
            s = format!("{}:\\{}", drive, rest);
        }
    }
    let p = PathBuf::from(&s);
    if p.is_absolute() {
        p
    } else {
        crate::projects::session_project_path(session_id).join(p)
    }
}

pub fn record_mcp_export_candidates(
    session_id: &str,
    srv: &crate::mcp::McpServerConfig,
    tool_name: &str,
    args: &serde_json::Value,
    output: &str,
) {
    if session_id.trim().is_empty() {
        return;
    }
    let Some(mcp_id) = is_recommended_mcp(srv) else {
        return;
    };

    let mut raw_paths: Vec<String> = Vec::new();
    let tool_lc = tool_name.to_ascii_lowercase();
    let is_export_tool =
        tool_lc.contains("export") || tool_lc.contains("save") || tool_lc.contains("render");

    // 1. Extract from tool JSON output
    if let Ok(json_out) = serde_json::from_str::<serde_json::Value>(output.trim()) {
        if let Some(obj) = json_out.as_object() {
            for k in [
                "exported",
                "exported_to",
                "exported_files",
                "saved",
                "saved_to",
                "output",
                "output_path",
                "outputs",
                "files",
            ] {
                if let Some(v) = obj.get(k) {
                    collect_paths_from_json_val(v, &mut raw_paths);
                }
            }
            if is_export_tool {
                for k in ["path", "file", "file_path"] {
                    if let Some(v) = obj.get(k) {
                        collect_paths_from_json_val(v, &mut raw_paths);
                    }
                }
            }
        }
    } else {
        // Fallback: check pipe-like export("...") and quoted filenames on export/render/save lines in plain text output
        extract_pipe_export_calls(output, &mut raw_paths);
        for line in output.lines() {
            let line_lc = line.to_ascii_lowercase();
            if !(line_lc.contains("export")
                || line_lc.contains("render")
                || line_lc.contains("save")
                || line_lc.contains("wrote"))
            {
                continue;
            }
            for q in ['\'', '"'] {
                let mut rest = line;
                while let Some(start) = rest.find(q) {
                    let after = &rest[start + 1..];
                    if let Some(end) = after.find(q) {
                        let cand = after[..end].trim();
                        if !cand.is_empty() && cand.contains('.') {
                            raw_paths.push(cand.to_string());
                        }
                        rest = &after[end + 1..];
                    } else {
                        break;
                    }
                }
            }
        }
    }

    // 2. Extract from tool arguments
    if let Some(obj) = args.as_object() {
        for k in ["out", "output", "outputs", "export", "exports", "exported_to"] {
            if let Some(v) = obj.get(k) {
                collect_paths_from_json_val(v, &mut raw_paths);
            }
        }
        if is_export_tool {
            for k in ["path", "file", "file_path", "target"] {
                if let Some(v) = obj.get(k) {
                    collect_paths_from_json_val(v, &mut raw_paths);
                }
            }
        }
        for k in ["pipeline", "pipe", "expr", "code", "script"] {
            if let Some(s) = obj.get(k).and_then(|v| v.as_str()) {
                extract_pipe_export_calls(s, &mut raw_paths);
            }
        }
    }

    if raw_paths.is_empty() {
        return;
    }

    let mut candidates = Vec::new();
    for raw in raw_paths {
        let p = normalize_candidate_path(&raw, session_id);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(kind) = classify_extension(mcp_id, &ext) {
            candidates.push(ExportCandidate {
                path: p,
                ext,
                kind: kind.to_string(),
                mcp_id: mcp_id.to_string(),
            });
        }
    }

    if candidates.is_empty() {
        return;
    }

    let mut guard = temp_exports().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(session_id.to_string())
        .or_default()
        .extend(candidates);
}

fn path_dedup_key(p: &Path) -> String {
    let canon = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut s = canon.to_string_lossy().to_string();
    if s.starts_with(r"\\?\") {
        s = s[4..].to_string();
    }
    s = s.replace('\\', "/");
    if cfg!(windows) {
        s.to_ascii_lowercase()
    } else {
        s
    }
}

pub fn finalize_turn_exports(session_id: &str) -> Vec<ExportedFileItem> {
    if session_id.trim().is_empty() {
        return Vec::new();
    }
    let candidates = {
        let mut guard = temp_exports().lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(session_id).unwrap_or_default()
    };
    if candidates.is_empty() {
        return Vec::new();
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<ExportedFileItem> = Vec::new();
    let ts = crate::sessions::now_ms();

    for cand in candidates {
        // Verify file actually exists on disk (not deleted by user or model)
        if !cand.path.is_file() {
            continue;
        }
        let key = path_dedup_key(&cand.path);
        if !seen.insert(key) {
            continue;
        }
        let canon = std::fs::canonicalize(&cand.path).unwrap_or_else(|_| cand.path.clone());
        let mut fp = canon.to_string_lossy().to_string();
        if fp.starts_with(r"\\?\") {
            fp = fp[4..].to_string();
        }
        let file_name = canon
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        let id = format!("exp_{}_{}", ts, out.len());

        crate::db::save_session_exported_file(
            &id,
            session_id,
            ts,
            &fp,
            &file_name,
            &cand.ext,
            &cand.kind,
            &cand.mcp_id,
        );

        out.push(ExportedFileItem {
            id,
            file_path: fp,
            file_name,
            ext: cand.ext,
            kind: cand.kind,
            mcp_id: cand.mcp_id,
        });
    }

    out
}

pub fn filter_and_prune_session_events(
    _session_id: &str,
    rows: Vec<(i64, u64, String)>,
) -> Vec<serde_json::Value> {
    let mut events: Vec<serde_json::Value> = Vec::with_capacity(rows.len());

    for (_seq, ts, data_str) in rows {
        let Ok(mut data) = serde_json::from_str::<serde_json::Value>(&data_str) else {
            continue;
        };
        if let Some(arr) = data.get_mut("exported_files").and_then(|v| v.as_array_mut()) {
            for item in arr.iter_mut() {
                if let Some(obj) = item.as_object_mut() {
                    let fp = obj.get("file_path").and_then(|v| v.as_str()).unwrap_or("");
                    let exists = !fp.is_empty() && Path::new(fp).is_file();
                    obj.insert("missing".to_string(), serde_json::json!(!exists));
                }
            }
        }

        if let Some(obj) = data.as_object_mut() {
            obj.insert("ts".to_string(), serde_json::json!(ts));
        }
        events.push(data);
    }

    events
}
