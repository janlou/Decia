use std::fs;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct AttachmentItem {
    pub name: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub lines: Option<usize>,
    #[serde(default)]
    pub data_url: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
}

#[derive(Deserialize)]
pub struct AgentQuery {
    pub message: String,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub attachments: Option<Vec<AttachmentItem>>,
}

pub fn is_blacklisted_extension(name: &str) -> bool {
    let lower = name.to_lowercase();
    let ext = std::path::Path::new(&lower)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    matches!(
        ext,
        "lnk" | "ink" | "url" | "exe" | "dll" | "sys" | "msi" | "com" | "scr" | "bin" | "iso" | "img" | "vhd" | "vhdx" | "cab" | "tmp" | "swp" | "crdownload" | "part"
    )
}

fn clean_attachment_ref(r: Option<&str>) -> Option<String> {
    let trimmed = r?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(32).collect())
}

pub fn process_attachments_with_refs(
    message: &str,
    attachments: &[AttachmentItem],
    session_id: &str,
) -> (String, Vec<String>, Vec<Option<String>>) {
    if attachments.is_empty() {
        return (message.to_string(), Vec::new(), Vec::new());
    }

    let proj_path = crate::projects::session_project_path(session_id);
    let target_dir = if !proj_path.as_os_str().is_empty() && proj_path.exists() {
        proj_path
    } else {
        let dir = crate::storage::data_dir()
            .join("sessions")
            .join(if session_id.is_empty() { "default" } else { session_id })
            .join("attachments");
        let _ = fs::create_dir_all(&dir);
        dir
    };

    let mut augmented = message.trim().to_string();
    let mut images = Vec::new();
    let mut image_refs = Vec::new();

    for att in attachments {
        if is_blacklisted_extension(&att.name) {
            continue;
        }
        let is_image = att.mime_type.as_deref().map_or(false, |m| m.starts_with("image/"))
            || att.name.to_lowercase().ends_with(".png")
            || att.name.to_lowercase().ends_with(".jpg")
            || att.name.to_lowercase().ends_with(".jpeg")
            || att.name.to_lowercase().ends_with(".webp")
            || att.name.to_lowercase().ends_with(".gif")
            || att.name.to_lowercase().ends_with(".bmp")
            || att.name.to_lowercase().ends_with(".svg");

        let safe_name = std::path::Path::new(&att.name)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or("file.dat");
        let save_path = target_dir.join(safe_name);
        let ref_opt = clean_attachment_ref(att.reference.as_deref());
        let ref_tag = ref_opt
            .as_deref()
            .map(|r| format!(" | ref: \"{}\"", r))
            .unwrap_or_default();

        if is_image {
            if let Some(ref durl) = att.data_url {
                images.push(durl.clone());
                image_refs.push(ref_opt.clone());
            }
            augmented.push_str(&format!(
                "\n\n[Attached Image: '{}'{}]",
                safe_name,
                ref_tag
            ));
        } else {
            let content = att.content.clone().unwrap_or_default();
            let line_count = att.lines.unwrap_or_else(|| content.lines().count());
            let size_kb = att.size.unwrap_or(content.len() as u64) as f64 / 1024.0;
            let ext = std::path::Path::new(safe_name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");

            if line_count <= 800 {
                // Short or medium file: embed content directly into context
                augmented.push_str(&format!(
                    "\n\n[Attached File: '{}'{} ({} lines, {:.1} KB)]\n```{ext}\n{}\n```",
                    safe_name,
                    ref_tag,
                    line_count,
                    size_kb,
                    content.trim_end(),
                    ext = ext
                ));
            } else {
                // Large file (e.g. 10,000 lines!): save full file to disk & give first 50 lines outline preview
                let _ = fs::write(&save_path, &content);
                let first_50: Vec<&str> = content.lines().take(50).collect();

                augmented.push_str(&format!(
                    "\n\n[Large Attached File Saved to Workspace: '{}'{} (Total: {} lines, {:.1} KB)]\nFirst 50 lines preview:\n```{ext}\n{}\n...\n```\nNote: The full file is saved on disk at '{}'. Use tools (like 'search_files', 'read_file' with ranges, or terminal commands) to inspect further sections if required.",
                    safe_name,
                    ref_tag,
                    line_count,
                    size_kb,
                    first_50.join("\n"),
                    save_path.to_string_lossy(),
                    ext = ext
                ));
            }
        }
    }

    (augmented, images, image_refs)
}

pub fn process_attachments(
    message: &str,
    attachments: &[AttachmentItem],
    session_id: &str,
) -> (String, Vec<String>) {
    let (aug, imgs, _) = process_attachments_with_refs(message, attachments, session_id);
    (aug, imgs)
}

pub(super) static ACTIVE_SESSIONS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();

