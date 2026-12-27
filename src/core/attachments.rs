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

fn b64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push(((b & 0x0f) << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push(((c & 0x03) << 6) | d);
            }
        }
    }
    Some(out)
}

fn b64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Compress attached images to keep vision token cost around <= 1000 tokens
/// while preserving crisp readability (max side 1024px, JPEG quality 82).
fn compress_image_data_url(data_url: &str) -> String {
    const MAX_DIM: u32 = 1024;
    const SKIP_SIZE_BYTES: usize = 220 * 1024;
    let Some((meta, b64)) = data_url.split_once(";base64,") else {
        return data_url.to_string();
    };
    if !meta.to_ascii_lowercase().starts_with("data:image/") || meta.to_ascii_lowercase().contains("svg") {
        return data_url.to_string();
    }
    let Some(raw) = b64_decode(b64) else {
        return data_url.to_string();
    };
    let Ok(img) = image::load_from_memory(&raw) else {
        return data_url.to_string();
    };
    let (w, h) = (img.width(), img.height());
    let needs_resize = w > MAX_DIM || h > MAX_DIM;
    if !needs_resize && raw.len() <= SKIP_SIZE_BYTES {
        return data_url.to_string();
    }
    let resized = if needs_resize {
        img.resize(MAX_DIM, MAX_DIM, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgb = resized.to_rgb8();
    let mut encoded = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, 82);
    if encoder.encode_image(&rgb).is_err() || encoded.is_empty() {
        return data_url.to_string();
    }
    if !needs_resize && encoded.len() >= raw.len() {
        return data_url.to_string();
    }
    format!("data:image/jpeg;base64,{}", b64_encode(&encoded))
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
                images.push(compress_image_data_url(durl));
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

