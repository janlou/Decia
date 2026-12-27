use axum::Json;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::Notify;

const GITHUB_LATEST_RELEASE_API: &str = "https://api.github.com/repos/janlou/Decia/releases/latest";
const AUTO_UPDATE_COOLDOWN_MS: u64 = 15 * 60 * 1000;

#[derive(Clone, Serialize, Default)]
pub struct WhatsNewPayload {
    pub version: String,
    pub notes: String,
}

#[derive(Clone, Serialize)]
pub struct UpdateStatus {
    pub current_version: String,
    pub auto_update_enabled: bool,
    pub checking: bool,
    pub downloading: bool,
    pub paused: bool,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_pct: f64,
    pub ready_to_restart: bool,
    pub update_install_incomplete: bool,
    pub available_version: Option<String>,
    pub available_size_bytes: u64,
    pub error: Option<String>,
    pub whats_new: Option<WhatsNewPayload>,
}

#[derive(Default)]
struct UpdaterRuntime {
    checking: bool,
    downloading: bool,
    paused: bool,
    cancel_requested: bool,
    downloaded_bytes: u64,
    total_bytes: u64,
    available_version: Option<String>,
    available_asset_name: Option<String>,
    available_download_url: Option<String>,
    available_sha256_url: Option<String>,
    available_sha256_hex: Option<String>,
    available_size_bytes: u64,
    available_notes: Option<String>,
    install_incomplete: bool,
    error: Option<String>,
    pending_whats_new: Option<WhatsNewPayload>,
}

static RUNTIME: OnceLock<Mutex<UpdaterRuntime>> = OnceLock::new();
static CONTROL_NOTIFY: OnceLock<Arc<Notify>> = OnceLock::new();
static ENGINE_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn runtime() -> &'static Mutex<UpdaterRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(UpdaterRuntime::default()))
}

fn lock_runtime() -> std::sync::MutexGuard<'static, UpdaterRuntime> {
    runtime().lock().unwrap_or_else(|e| e.into_inner())
}

fn control_notify() -> &'static Arc<Notify> {
    CONTROL_NOTIFY.get_or_init(|| Arc::new(Notify::new()))
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn updates_dir() -> PathBuf {
    let dir = crate::storage::data_dir().join("updates");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("0.0.0");
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    parse_semver(remote) > parse_semver(current)
}

fn select_platform_asset(assets: &[serde_json::Value]) -> Option<(String, String, u64)> {
    let items: Vec<(String, String, u64)> = assets
        .iter()
        .filter_map(|a| {
            let name = a.get("name")?.as_str()?.to_string();
            let url = a.get("browser_download_url")?.as_str()?.to_string();
            let size = a.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            Some((name, url, size))
        })
        .collect();

    if cfg!(target_os = "windows") {
        items
            .iter()
            .find(|(n, _, _)| {
                let l = n.to_lowercase();
                l.ends_with(".exe") && (l.contains("setup") || l.contains("x64"))
            })
            .or_else(|| items.iter().find(|(n, _, _)| n.to_lowercase().ends_with(".exe")))
            .or_else(|| items.iter().find(|(n, _, _)| n.to_lowercase().ends_with(".msi")))
            .cloned()
    } else if cfg!(target_os = "macos") {
        let is_arm = std::env::consts::ARCH == "aarch64";
        items
            .iter()
            .find(|(n, _, _)| {
                let l = n.to_lowercase();
                if !l.ends_with(".dmg") {
                    return false;
                }
                if is_arm {
                    l.contains("aarch64") || l.contains("arm64")
                } else {
                    l.contains("x64") || l.contains("x86_64") || l.contains("intel")
                }
            })
            .or_else(|| items.iter().find(|(n, _, _)| n.to_lowercase().ends_with(".dmg")))
            .cloned()
    } else {
        items
            .iter()
            .find(|(n, _, _)| n.to_lowercase().ends_with(".appimage"))
            .or_else(|| items.iter().find(|(n, _, _)| n.to_lowercase().ends_with(".deb")))
            .cloned()
    }
}

fn pending_installer_ready() -> Option<(String, PathBuf)> {
    let ver = crate::db::get_meta("update_pending_version")?;
    let path_str = crate::db::get_meta("update_pending_path")?;
    let path = PathBuf::from(path_str);
    if path.exists() && is_newer_version(&ver, current_version()) {
        Some((ver, path))
    } else {
        None
    }
}

pub fn current_status() -> UpdateStatus {
    let settings = crate::storage::read_settings();
    let auto_update_enabled = settings.auto_update_enabled.unwrap_or(false);
    let ready = pending_installer_ready();
    let rt = lock_runtime();
    let pct = if rt.total_bytes > 0 {
        ((rt.downloaded_bytes as f64 / rt.total_bytes as f64) * 100.0).min(100.0)
    } else {
        0.0
    };
    UpdateStatus {
        current_version: current_version().to_string(),
        auto_update_enabled,
        checking: rt.checking,
        downloading: rt.downloading,
        paused: rt.paused,
        downloaded_bytes: rt.downloaded_bytes,
        total_bytes: rt.total_bytes,
        progress_pct: pct,
        ready_to_restart: ready.is_some(),
        update_install_incomplete: ready.is_some() && rt.install_incomplete,
        available_version: rt.available_version.clone().or_else(|| ready.as_ref().map(|(v, _)| v.clone())),
        available_size_bytes: rt.available_size_bytes,
        error: rt.error.clone(),
        whats_new: rt.pending_whats_new.clone(),
    }
}

pub fn startup_verify_and_schedule() {
    if ENGINE_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }

    // 1. Verify if a pending update just completed
    if let Some(pending_ver) = crate::db::get_meta("update_pending_version") {
        if !is_newer_version(&pending_ver, current_version()) {
            // Update succeeded (current_version >= pending_ver)
            if let Some(p) = crate::db::get_meta("update_pending_path") {
                let path = PathBuf::from(&p);
                if path.exists() {
                    let _ = fs::remove_file(&path);
                }
            }
            // Clean up any leftover files in updates/
            let udir = crate::storage::data_dir().join("updates");
            if udir.is_dir() {
                if let Ok(entries) = fs::read_dir(&udir) {
                    for e in entries.flatten() {
                        let _ = fs::remove_file(e.path());
                    }
                }
            }
            let shown_ver = crate::db::get_meta("update_shown_whats_new_version").unwrap_or_default();
            if shown_ver != current_version() {
                let notes = crate::db::get_meta("update_pending_notes").unwrap_or_default();
                {
                    let mut rt = lock_runtime();
                    rt.pending_whats_new = Some(WhatsNewPayload {
                        version: current_version().to_string(),
                        notes: notes.trim().to_string(),
                    });
                }
                crate::db::set_meta("update_shown_whats_new_version", current_version());
            }
            crate::db::delete_meta("update_pending_version");
            crate::db::delete_meta("update_pending_path");
            crate::db::delete_meta("update_pending_notes");
            crate::db::delete_meta("update_install_attempted");
        } else if crate::db::get_meta("update_install_attempted").as_deref() == Some("1")
            && pending_installer_ready().is_some()
        {
            let mut rt = lock_runtime();
            rt.install_incomplete = true;
        }
    }

    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }

    // 2. Auto-update check on startup + silent 15m cooldown loop
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        loop {
            let s = crate::storage::read_settings();
            if s.auto_update_enabled.unwrap_or(false) {
                let now = crate::sessions::now_ms();
                let last_check = crate::db::get_meta("update_last_check_ms")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                let busy = {
                    let rt = lock_runtime();
                    rt.checking || rt.downloading || rt.paused
                };
                if !busy && pending_installer_ready().is_none() && now.saturating_sub(last_check) >= AUTO_UPDATE_COOLDOWN_MS {
                    if let Ok(Some(_ver)) = fetch_latest_release_info().await {
                        start_download_task();
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });
}

fn find_checksum_url(assets: &[serde_json::Value], asset_name: &str) -> Option<String> {
    let want_exact = format!("{}.sha256", asset_name).to_ascii_lowercase();
    for a in assets {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let url = a.get("browser_download_url").and_then(|u| u.as_str()).unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let low = name.to_ascii_lowercase();
        if low == want_exact {
            return Some(url.to_string());
        }
    }
    for a in assets {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let url = a.get("browser_download_url").and_then(|u| u.as_str()).unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let low = name.to_ascii_lowercase();
        if low == "sha256sums.txt" || low == "sha256sums" {
            return Some(url.to_string());
        }
    }
    None
}

fn find_asset_digest_hex(assets: &[serde_json::Value], asset_name: &str) -> Option<String> {
    for a in assets {
        if a.get("name").and_then(|n| n.as_str()) == Some(asset_name) {
            if let Some(d) = a.get("digest").and_then(|v| v.as_str()) {
                let low = d.trim().to_ascii_lowercase();
                if let Some(hex) = low.strip_prefix("sha256:") {
                    if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        return Some(hex.to_string());
                    }
                }
            }
        }
    }
    None
}

fn parse_sha256_for_asset(text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let hash = parts[0].to_ascii_lowercase();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        if parts.len() == 1 {
            return Some(hash);
        }
        let file = parts[1].trim_start_matches('*').to_ascii_lowercase();
        if file == target || file.ends_with(&format!("/{}", target)) || file.ends_with(&format!("\\{}", target)) {
            return Some(hash);
        }
    }
    None
}

fn compute_file_sha256_hex(path: &Path) -> Result<String, String> {
    use std::io::Read;
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    let digest = ctx.finish();
    let mut out = String::with_capacity(64);
    for b in digest.as_ref() {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:02x}", b);
    }
    Ok(out)
}

async fn fetch_latest_release_info() -> Result<Option<String>, String> {
    {
        let mut rt = lock_runtime();
        rt.checking = true;
        rt.error = None;
    }

    let client = crate::storage::create_http_client_builder()
        .timeout(std::time::Duration::from_secs(5))
        .user_agent(format!("Decia/{}", current_version()))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(GITHUB_LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await;

    crate::db::set_meta("update_last_check_ms", &crate::sessions::now_ms().to_string());

    let res = match resp {
        Ok(r) if r.status().is_success() => r.json::<serde_json::Value>().await.map_err(|e| e.to_string()),
        Ok(r) => Err(format!("HTTP {}", r.status().as_u16())),
        Err(e) => Err(e.to_string()),
    };

    match res {
        Ok(json) => {
            let tag = json.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
            let clean_ver = tag.trim_start_matches(['v', 'V']).to_string();
            let notes = json.get("body").and_then(|b| b.as_str()).unwrap_or("").trim().to_string();
            let assets = json.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();

            if !clean_ver.is_empty() && is_newer_version(&clean_ver, current_version()) {
                if let Some((asset_name, dl_url, size)) = select_platform_asset(&assets) {
                    let sha_url = find_checksum_url(&assets, &asset_name);
                    let sha_hex = find_asset_digest_hex(&assets, &asset_name);
                    let mut rt = lock_runtime();
                    rt.checking = false;
                    rt.available_version = Some(clean_ver.clone());
                    rt.available_asset_name = Some(asset_name);
                    rt.available_download_url = Some(dl_url);
                    rt.available_sha256_url = sha_url;
                    rt.available_sha256_hex = sha_hex;
                    rt.available_size_bytes = size;
                    rt.available_notes = Some(notes);
                    rt.error = None;
                    return Ok(Some(clean_ver));
                } else {
                    let mut rt = lock_runtime();
                    rt.checking = false;
                    rt.error = Some("No compatible installer found for this platform.".to_string());
                    return Err("No compatible installer found".to_string());
                }
            } else {
                let mut rt = lock_runtime();
                rt.checking = false;
                rt.available_version = None;
                rt.available_asset_name = None;
                rt.available_download_url = None;
                rt.available_sha256_url = None;
                rt.available_sha256_hex = None;
                rt.available_size_bytes = 0;
                rt.available_notes = None;
                rt.error = None;
                return Ok(None);
            }
        }
        Err(e) => {
            let mut rt = lock_runtime();
            rt.checking = false;
            rt.error = Some(e.clone());
            Err(e)
        }
    }
}

fn start_download_task() {
    let (ver, asset_name, dl_url, sha_url, sha_hex, expected_size, notes) = {
        let mut rt = lock_runtime();
        if rt.downloading {
            return;
        }
        let Some(ver) = rt.available_version.clone() else { return; };
        let Some(name) = rt.available_asset_name.clone() else { return; };
        let Some(url) = rt.available_download_url.clone() else { return; };
        let sha_url = rt.available_sha256_url.clone();
        let sha_hex = rt.available_sha256_hex.clone();
        let size = rt.available_size_bytes;
        let notes = rt.available_notes.clone().unwrap_or_default();
        rt.downloading = true;
        rt.paused = false;
        rt.cancel_requested = false;
        rt.total_bytes = size;
        rt.error = None;
        (ver, name, url, sha_url, sha_hex, size, notes)
    };

    tokio::spawn(async move {
        let dest = updates_dir().join(&asset_name);
        let part = updates_dir().join(format!("{}.part", asset_name));

        let client = crate::storage::create_http_client_builder()
            .timeout(std::time::Duration::from_secs(300))
            .user_agent(format!("Decia/{}", current_version()))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        loop {
            let (cancelled, paused) = {
                let rt = lock_runtime();
                (rt.cancel_requested, rt.paused)
            };
            if cancelled {
                let _ = fs::remove_file(&part);
                break;
            }
            if paused {
                control_notify().notified().await;
                continue;
            }

            let existing = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            {
                let mut rt = lock_runtime();
                rt.downloaded_bytes = existing;
            }

            let mut req = client.get(&dl_url);
            if existing > 0 {
                req = req.header("Range", format!("bytes={}-", existing));
            }

            let resp = match req.send().await {
                Ok(r) if r.status().is_success() || r.status().as_u16() == 206 => r,
                Ok(r) => {
                    let mut rt = lock_runtime();
                    rt.downloading = false;
                    rt.error = Some(format!("HTTP {}", r.status().as_u16()));
                    return;
                }
                Err(e) => {
                    let mut rt = lock_runtime();
                    rt.downloading = false;
                    rt.error = Some(e.to_string());
                    return;
                }
            };

            let is_partial = resp.status().as_u16() == 206;
            let content_len = resp.content_length().unwrap_or(0);
            let total = if is_partial {
                existing + content_len
            } else if content_len > 0 {
                content_len
            } else {
                expected_size
            };
            {
                let mut rt = lock_runtime();
                if total > 0 {
                    rt.total_bytes = total;
                }
            }

            let mut file = match OpenOptions::new()
                .create(true)
                .write(true)
                .append(is_partial)
                .truncate(!is_partial)
                .open(&part)
            {
                Ok(f) => f,
                Err(e) => {
                    let mut rt = lock_runtime();
                    rt.downloading = false;
                    rt.error = Some(e.to_string());
                    return;
                }
            };

            let mut downloaded = if is_partial { existing } else { 0 };
            let mut stream = resp;
            let mut interrupted = false;

            loop {
                {
                    let rt = lock_runtime();
                    if rt.cancel_requested || rt.paused {
                        interrupted = true;
                        break;
                    }
                }
                match stream.chunk().await {
                    Ok(Some(chunk)) => {
                        if let Err(e) = file.write_all(&chunk) {
                            let mut rt = lock_runtime();
                            rt.downloading = false;
                            rt.error = Some(e.to_string());
                            return;
                        }
                        downloaded += chunk.len() as u64;
                        let mut rt = lock_runtime();
                        rt.downloaded_bytes = downloaded;
                    }
                    Ok(None) => break,
                    Err(e) => {
                        let mut rt = lock_runtime();
                        rt.downloading = false;
                        rt.error = Some(e.to_string());
                        return;
                    }
                }
            }

            if interrupted {
                continue;
            }

            drop(file);

            // Verify SHA-256 checksum before accepting the downloaded installer.
            let mut expected_sha = sha_hex.clone();
            if expected_sha.is_none() {
                if let Some(ref s_url) = sha_url {
                    if let Ok(r) = client.get(s_url).send().await {
                        if r.status().is_success() {
                            if let Ok(txt) = r.text().await {
                                expected_sha = parse_sha256_for_asset(&txt, &asset_name);
                            }
                        }
                    }
                }
            }
            if let Some(ref expected) = expected_sha {
                match compute_file_sha256_hex(&part) {
                    Ok(actual) if actual.eq_ignore_ascii_case(expected) => {}
                    Ok(actual) => {
                        let _ = fs::remove_file(&part);
                        let mut rt = lock_runtime();
                        rt.downloading = false;
                        rt.downloaded_bytes = 0;
                        rt.error = Some(format!(
                            "Update integrity check failed (SHA-256 mismatch: expected {}, got {}).",
                            &expected[..8.min(expected.len())],
                            &actual[..8.min(actual.len())]
                        ));
                        return;
                    }
                    Err(e) => {
                        let _ = fs::remove_file(&part);
                        let mut rt = lock_runtime();
                        rt.downloading = false;
                        rt.downloaded_bytes = 0;
                        rt.error = Some(format!("Failed to verify update checksum: {}", e));
                        return;
                    }
                }
            }

            if dest.exists() {
                let _ = fs::remove_file(&dest);
            }
            if let Err(e) = fs::rename(&part, &dest) {
                let mut rt = lock_runtime();
                rt.downloading = false;
                rt.error = Some(e.to_string());
                return;
            }

            crate::db::set_meta("update_pending_version", &ver);
            crate::db::set_meta("update_pending_path", &dest.to_string_lossy());
            crate::db::set_meta("update_pending_notes", &notes);
            if let Some(ref expected) = expected_sha {
                crate::db::set_meta("update_pending_sha256", expected);
            } else {
                crate::db::delete_meta("update_pending_sha256");
            }
            crate::db::delete_meta("update_install_attempted");

            let mut rt = lock_runtime();
            rt.downloading = false;
            rt.paused = false;
            rt.install_incomplete = false;
            rt.downloaded_bytes = rt.total_bytes.max(downloaded);
            return;
        }

        let mut rt = lock_runtime();
        rt.downloading = false;
        rt.paused = false;
        rt.cancel_requested = false;
        rt.downloaded_bytes = 0;
    });
}

pub async fn update_status_handler() -> Json<UpdateStatus> {
    Json(current_status())
}

pub async fn update_check_handler() -> Json<serde_json::Value> {
    match fetch_latest_release_info().await {
        Ok(Some(_ver)) => Json(serde_json::json!({
            "ok": true,
            "update_available": true,
            "status": current_status()
        })),
        Ok(None) => Json(serde_json::json!({
            "ok": true,
            "update_available": false,
            "status": current_status()
        })),
        Err(e) => Json(serde_json::json!({
            "ok": false,
            "error": e,
            "status": current_status()
        })),
    }
}

pub async fn update_download_start_handler() -> Json<UpdateStatus> {
    start_download_task();
    Json(current_status())
}

pub async fn update_download_pause_handler() -> Json<UpdateStatus> {
    {
        let mut rt = lock_runtime();
        if rt.downloading {
            rt.paused = true;
        }
    }
    control_notify().notify_waiters();
    crate::db::delete_meta("update_install_attempted");
    Json(current_status())
}

pub async fn update_download_resume_handler() -> Json<UpdateStatus> {
    let need_restart = {
        let mut rt = lock_runtime();
        if rt.downloading {
            rt.paused = false;
            false
        } else {
            rt.available_download_url.is_some()
        }
    };
    control_notify().notify_waiters();
    crate::db::delete_meta("update_install_attempted");
    if need_restart {
        start_download_task();
    }
    Json(current_status())
}

pub async fn update_download_cancel_handler() -> Json<UpdateStatus> {
    let asset = {
        let mut rt = lock_runtime();
        rt.cancel_requested = true;
        rt.paused = false;
        rt.downloading = false;
        rt.downloaded_bytes = 0;
        rt.available_asset_name.clone()
    };
    control_notify().notify_waiters();
    crate::db::delete_meta("update_install_attempted");
    if let Some(name) = asset {
        let part = updates_dir().join(format!("{}.part", name));
        if part.exists() {
            let _ = fs::remove_file(part);
        }
    }
    Json(current_status())
}

pub async fn update_whats_new_ack_handler() -> Json<serde_json::Value> {
    {
        let mut rt = lock_runtime();
        rt.pending_whats_new = None;
    }
    Json(serde_json::json!({ "ok": true }))
}

fn launch_installer_detached(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x00000008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
        std::process::Command::new(path)
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
}

pub async fn update_restart_handler() -> Json<serde_json::Value> {
    let Some((_ver, path)) = pending_installer_ready() else {
        return Json(serde_json::json!({
            "ok": false,
            "error": "No downloaded installer found."
        }));
    };
    if let Some(expected) = crate::db::get_meta("update_pending_sha256").filter(|s| !s.trim().is_empty()) {
        match compute_file_sha256_hex(&path) {
            Ok(actual) if actual.eq_ignore_ascii_case(expected.trim()) => {}
            _ => {
                let _ = fs::remove_file(&path);
                crate::db::delete_meta("update_pending_path");
                crate::db::delete_meta("update_pending_sha256");
                return Json(serde_json::json!({
                    "ok": false,
                    "error": "Installer checksum verification failed. Please re-download the update."
                }));
            }
        }
    }
    crate::db::set_meta("update_install_attempted", "1");
    if let Err(e) = launch_installer_detached(&path) {
        crate::db::delete_meta("update_install_attempted");
        return Json(serde_json::json!({
            "ok": false,
            "error": e
        }));
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        std::process::exit(0);
    });
    Json(serde_json::json!({ "ok": true }))
}
