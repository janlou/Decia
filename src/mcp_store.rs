use axum::Json;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RecommendedMcpItem {
    pub id: String,
    pub name: String,
    pub author: String,
    pub repo_url: String,
    pub license: String,
    pub description_en: String,
    pub description_fa: String,
    pub installed: bool,
    pub installed_version: Option<String>,
    pub install_dir: String,
    pub skill_installed: bool,
    pub requires_node: bool,
    pub node_available: bool,
}

#[derive(Deserialize)]
pub struct McpStoreActionReq {
    pub id: String,
}

#[derive(Serialize, Deserialize)]
struct InstalledMeta {
    version: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct McpDownloadState {
    pub downloading: bool,
    pub id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_pct: f64,
    pub done: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub version: Option<String>,
    pub mcp_server: Option<crate::mcp::McpServerConfig>,
    pub node_missing: bool,
}

static MCP_DL_STATE: OnceLock<Mutex<McpDownloadState>> = OnceLock::new();
static MCP_DL_CANCEL: AtomicBool = AtomicBool::new(false);

fn dl_state() -> &'static Mutex<McpDownloadState> {
    MCP_DL_STATE.get_or_init(|| Mutex::new(McpDownloadState::default()))
}

fn update_dl_state(f: impl FnOnce(&mut McpDownloadState)) {
    if let Ok(mut g) = dl_state().lock() {
        f(&mut g);
    }
}

/// Returns `<data_dir>/mcps` inside Decia's own data directory.
pub fn external_mcps_dir() -> PathBuf {
    crate::storage::data_dir().join("mcps")
}

fn forma_install_dir() -> PathBuf {
    external_mcps_dir().join("forma")
}

fn kroma_install_dir() -> PathBuf {
    external_mcps_dir().join("decia-kroma")
}

fn kroma_bin_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "decia-kroma.exe"
    } else {
        "decia-kroma"
    }
}

fn find_kroma_binary(dir: &Path) -> Option<PathBuf> {
    if !dir.exists() {
        return None;
    }
    let bin = kroma_bin_name();
    let direct = dir.join(bin);
    if direct.is_file() {
        return Some(direct);
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let sub = p.join(bin);
                if sub.is_file() {
                    return Some(sub);
                }
            }
        }
    }
    None
}

fn is_kroma_installed(dir: &Path) -> bool {
    find_kroma_binary(dir).is_some()
}

fn read_installed_version(dir: &Path) -> Option<String> {
    let meta_path = dir.join("version.json");
    let raw = fs::read_to_string(meta_path).ok()?;
    let meta: InstalledMeta = serde_json::from_str(&raw).ok()?;
    let v = meta.version.trim().trim_start_matches('v').to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn is_forma_installed(dir: &Path) -> bool {
    if !dir.exists() {
        return false;
    }
    if cfg!(target_os = "linux") {
        dir.join("forma").exists()
    } else {
        dir.join("package").join("bin").join("forma-mcp.mjs").exists()
    }
}

fn is_windows_node_available() -> bool {
    if cfg!(target_os = "linux") {
        return true;
    }
    let mut cmd = std::process::Command::new("node");
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

fn is_wsl_node_available() -> bool {
    if !cfg!(target_os = "windows") {
        return false;
    }
    let mut cmd = std::process::Command::new("wsl");
    cmd.args(["-e", "node", "--version"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

fn is_node_available() -> bool {
    is_windows_node_available() || is_wsl_node_available()
}

fn win_path_to_wsl(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.len() >= 2 && s.as_bytes()[1] == b':' {
        let drive = (s.as_bytes()[0] as char).to_ascii_lowercase();
        let rest = s[2..].trim_start_matches('/');
        return format!("/mnt/{}/{}", drive, rest);
    }
    s
}

fn build_client(timeout_secs: u64) -> reqwest::Client {
    crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(10))
        .user_agent("Decia-Desktop")
        .build()
        .unwrap_or_else(|_| crate::storage::create_http_client())
}

fn normalize_ver(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    let l = normalize_ver(latest);
    let c = normalize_ver(current);
    let len = l.len().max(c.len());
    for i in 0..len {
        let lv = *l.get(i).unwrap_or(&0);
        let cv = *c.get(i).unwrap_or(&0);
        if lv > cv {
            return true;
        }
        if lv < cv {
            return false;
        }
    }
    false
}

async fn fetch_latest_forma_info(client: &reqwest::Client) -> Result<(String, String), String> {
    if cfg!(target_os = "linux") {
        let resp = client
            .get("https://api.github.com/repos/wrong-nebula/sculta/releases/latest")
            .send()
            .await
            .map_err(|e| format!("GitHub request failed: {}", e))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub API HTTP {}", resp.status()));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| format!("Invalid GitHub JSON: {}", e))?;
        let tag = json.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim_start_matches('v').to_string();
        let target_asset = if cfg!(target_arch = "aarch64") {
            "forma-linux-aarch64-musl.tar.gz"
        } else {
            "forma-linux-x86_64-musl.tar.gz"
        };
        let url = json
            .get("assets")
            .and_then(|a| a.as_array())
            .and_then(|arr| {
                arr.iter().find(|item| {
                    item.get("name").and_then(|n| n.as_str()) == Some(target_asset)
                })
            })
            .and_then(|item| item.get("browser_download_url"))
            .and_then(|u| u.as_str())
            .ok_or_else(|| format!("Asset '{}' not found in release", target_asset))?
            .to_string();
        return Ok((tag, url));
    }

    let resp = client
        .get("https://registry.npmjs.org/forma-3d/latest")
        .send()
        .await
        .map_err(|e| format!("npm registry request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("npm registry HTTP {}", resp.status()));
    }
    let json: serde_json::Value = resp.json().await.map_err(|e| format!("Invalid npm JSON: {}", e))?;
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Missing version in npm metadata".to_string())?
        .trim_start_matches('v')
        .to_string();
    let tarball = json
        .get("dist")
        .and_then(|d| d.get("tarball"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| "Missing tarball URL in npm metadata".to_string())?
        .to_string();
    Ok((version, tarball))
}

const FALLBACK_FORMA_SKILL_MD: &str = r#"---
name: forma
description: Create, modify, inspect, render, and export watertight 3D polyhedral models using Forma (Forma-Pipe syntax, GLB/STL/3MF/OBJ/STEP export, 4-view PNG previews, SVG blueprints).
---

# Forma — Headless 3D Modeling Skill

Use the `forma` MCP tools (`eval`, `inspect`, `tx`, `export`) to build and export 3D models.

- **eval**: Evaluate `Forma-Pipe` expressions (e.g. `box 40 30 20 | bevel 2 top_rim | shell 2`) and create solids.
- **inspect**: Inspect mesh geometry, bounding boxes, manifold status, and face/edge selectors.
- **tx**: Create, rollback, or commit transactional modeling snapshots.
- **export**: Export models to `.glb`, `.stl`, `.3mf`, `.obj`, `.step`, or render `.png` / `.svg` previews.
"#;

async fn install_forma_skill(client: &reqwest::Client, install_dir: &Path) -> Result<(), String> {
    let skill_dir = crate::skills::skills_dir().join("forma");
    fs::create_dir_all(&skill_dir).map_err(|e| format!("Create skill dir failed: {}", e))?;
    let dest_md = skill_dir.join("SKILL.md");

    let pkg_skill = install_dir.join("package").join("SKILL.md");
    if pkg_skill.is_file() {
        if fs::rename(&pkg_skill, &dest_md).is_ok() {
            return Ok(());
        }
        if fs::copy(&pkg_skill, &dest_md).is_ok() {
            let _ = fs::remove_file(&pkg_skill);
            return Ok(());
        }
    }

    let content = match client
        .get("https://raw.githubusercontent.com/wrong-nebula/sculta/main/SKILL.md")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let txt = resp.text().await.unwrap_or_default();
            if txt.trim().is_empty() {
                FALLBACK_FORMA_SKILL_MD.to_string()
            } else {
                txt
            }
        }
        _ => FALLBACK_FORMA_SKILL_MD.to_string(),
    };

    fs::write(&dest_md, content)
        .map_err(|e| format!("Write SKILL.md failed: {}", e))?;
    Ok(())
}

const FALLBACK_KROMA_SKILL_MD: &str = r#"---
name: decia-kroma
description: Headless, token-optimized image analysis and layer/pipeline editing via the decia-kroma MCP server (no vision required).
---

# Decia Kroma MCP

Use `decia-kroma` to analyze and edit images in memory using short IDs (`img_0`, `mask_0`) and a compact pipe DSL.

## Tools

| Tool | Purpose | Key Args |
|---|---|---|
| `analyze_image` | Returns compact JSON: size, exposure/contrast, top 5 colors, `8x8` edge/luma grids, `quiet_zone`, and optional subject `bbox` + `mask_id`. | `path` or `image_id`, `detect_subject` (bool, default `false`) |
| `edit_pipeline` | Runs a `\|`-separated pipeline in memory and returns `image_id`, size, and `ms`. | `pipeline` (string) |
| `inspect_workspace` | Lists active in-memory `images` and `masks` with dimensions. | *(none)* |
| `export_image` | Saves an in-memory `image_id` to disk (`png`, `jpg`, `webp`, `bmp`). | `image_id`, `path` |
"#;

async fn fetch_latest_kroma_info(client: &reqwest::Client) -> Result<(String, String), String> {
    let resp = client
        .get("https://api.github.com/repos/janlou/decia-kroma/releases/latest")
        .send()
        .await
        .map_err(|e| format!("GitHub request failed: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API HTTP {}", resp.status()));
    }
    let json: serde_json::Value = resp.json().await.map_err(|e| format!("Invalid GitHub JSON: {}", e))?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches('v')
        .to_string();
    let arr = json
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| "No release assets found".to_string())?;

    let prefix = if cfg!(target_os = "windows") {
        "decia-kroma-windows-"
    } else if cfg!(target_os = "macos") {
        "decia-kroma-macos-"
    } else {
        "decia-kroma-linux-"
    };
    let ext = if cfg!(target_os = "windows") { ".zip" } else { ".tar.gz" };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x86_64" };

    let asset = arr
        .iter()
        .find(|item| {
            let n = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
            n.starts_with(prefix) && n.contains(arch) && n.ends_with(ext)
        })
        .or_else(|| {
            arr.iter().find(|item| {
                let n = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                n.starts_with(prefix) && n.ends_with(ext)
            })
        })
        .ok_or_else(|| format!("Matching release asset ({}*{}) not found", prefix, ext))?;

    let url = asset
        .get("browser_download_url")
        .and_then(|u| u.as_str())
        .ok_or_else(|| "Missing download URL in release asset".to_string())?
        .to_string();

    Ok((tag, url))
}

async fn install_kroma_skill(client: &reqwest::Client, install_dir: &Path, bin_path: &Path) -> Result<(), String> {
    let skill_dir = crate::skills::skills_dir().join("decia-kroma");
    fs::create_dir_all(&skill_dir).map_err(|e| format!("Create skill dir failed: {}", e))?;
    let dest_md = skill_dir.join("SKILL.md");

    let mut candidates = vec![install_dir.join("SKILL.md")];
    if let Some(parent) = bin_path.parent() {
        candidates.push(parent.join("SKILL.md"));
    }
    for local_skill in candidates {
        if local_skill.is_file() {
            if fs::rename(&local_skill, &dest_md).is_ok() {
                return Ok(());
            }
            if fs::copy(&local_skill, &dest_md).is_ok() {
                let _ = fs::remove_file(&local_skill);
                return Ok(());
            }
        }
    }

    let content = match client
        .get("https://raw.githubusercontent.com/janlou/decia-kroma/main/SKILL.md")
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let txt = resp.text().await.unwrap_or_default();
            if txt.trim().is_empty() {
                FALLBACK_KROMA_SKILL_MD.to_string()
            } else {
                txt
            }
        }
        _ => FALLBACK_KROMA_SKILL_MD.to_string(),
    };

    fs::write(&dest_md, content).map_err(|e| format!("Write SKILL.md failed: {}", e))?;
    Ok(())
}

pub async fn recommended_mcp_list_handler() -> Json<serde_json::Value> {
    let f_dir = forma_install_dir();
    let installed = is_forma_installed(&f_dir);
    let installed_version = if installed { read_installed_version(&f_dir) } else { None };
    let skill_installed = crate::skills::skills_dir().join("forma").join("SKILL.md").exists();

    let k_dir = kroma_install_dir();
    let kroma_installed = is_kroma_installed(&k_dir);
    let kroma_version = if kroma_installed { read_installed_version(&k_dir) } else { None };
    let kroma_skill_installed = crate::skills::skills_dir().join("decia-kroma").join("SKILL.md").exists();

    let items = vec![
        RecommendedMcpItem {
            id: "forma".to_string(),
            name: "Forma 3D".to_string(),
            author: "wrong-nebula".to_string(),
            repo_url: "https://github.com/wrong-nebula/sculta".to_string(),
            license: "GPL-3.0-or-later".to_string(),
            description_en: "Lightweight Rust headless 3D & CAD modeling engine (GLB, STL, 3MF, OBJ, STEP & previews).".to_string(),
            description_fa: "موتور سبک و تماماً Rust برای مدل‌سازی سه‌بعدی و CAD بدون نیاز به GPU (خروجی GLB، STL، 3MF، OBJ، STEP).".to_string(),
            installed,
            installed_version,
            install_dir: f_dir.to_string_lossy().into_owned(),
            skill_installed,
            requires_node: !cfg!(target_os = "linux"),
            node_available: true,
        },
        RecommendedMcpItem {
            id: "decia-kroma".to_string(),
            name: "Kroma by Decia".to_string(),
            author: "janlou".to_string(),
            repo_url: "https://github.com/janlou/decia-kroma".to_string(),
            license: "MIT".to_string(),
            description_en: "Headless, token-optimized image analysis and layer/pipeline editing engine (no vision model required).".to_string(),
            description_fa: "موتور سبک تحلیل و ویرایش لایه‌ای تصویر بدون نیاز به مدل بینایی و بهینه برای مصرف توکن.".to_string(),
            installed: kroma_installed,
            installed_version: kroma_version,
            install_dir: k_dir.to_string_lossy().into_owned(),
            skill_installed: kroma_skill_installed,
            requires_node: false,
            node_available: true,
        },
    ];

    Json(serde_json::json!({ "ok": true, "items": items }))
}

pub async fn recommended_mcp_check_updates_handler() -> Json<serde_json::Value> {
    let client = build_client(12);
    let mut updates = serde_json::Map::new();

    let f_dir = forma_install_dir();
    if is_forma_installed(&f_dir) {
        let current = read_installed_version(&f_dir).unwrap_or_default();
        if let Ok((latest, _)) = fetch_latest_forma_info(&client).await {
            let update_available = !current.is_empty() && is_newer(&latest, &current);
            updates.insert(
                "forma".to_string(),
                serde_json::json!({
                    "installed_version": current,
                    "latest_version": latest,
                    "update_available": update_available
                }),
            );
        }
    }

    let k_dir = kroma_install_dir();
    if is_kroma_installed(&k_dir) {
        let current = read_installed_version(&k_dir).unwrap_or_default();
        if let Ok((latest, _)) = fetch_latest_kroma_info(&client).await {
            let update_available = !current.is_empty() && is_newer(&latest, &current);
            updates.insert(
                "decia-kroma".to_string(),
                serde_json::json!({
                    "installed_version": current,
                    "latest_version": latest,
                    "update_available": update_available
                }),
            );
        }
    }

    Json(serde_json::json!({
        "ok": true,
        "updates": updates
    }))
}

async fn run_forma_install_task() {
    let client = build_client(120);
    let (version, download_url) = match fetch_latest_forma_info(&client).await {
        Ok(v) => v,
        Err(e) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(e);
            });
            return;
        }
    };

    if MCP_DL_CANCEL.load(Ordering::Relaxed) {
        update_dl_state(|s| {
            s.downloading = false;
            s.cancelled = true;
        });
        return;
    }

    let mut resp = match client.get(&download_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Download failed: HTTP {}", r.status()));
            });
            return;
        }
        Err(e) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Download request failed: {}", e));
            });
            return;
        }
    };

    let total_bytes = resp.content_length().unwrap_or(0);
    update_dl_state(|s| {
        s.total_bytes = total_bytes;
    });

    let install_dir = forma_install_dir();
    let staging_dir = external_mcps_dir().join("forma_tmp");
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    if let Err(e) = fs::create_dir_all(&staging_dir) {
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(format!("Failed to create staging dir: {}", e));
        });
        return;
    }

    let archive_name = if cfg!(target_os = "linux") { "forma.tar.gz" } else { "forma.tgz" };
    let archive_path = staging_dir.join(archive_name);
    let mut file = match fs::File::create(&archive_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Failed to create archive: {}", e));
            });
            return;
        }
    };

    let mut downloaded: u64 = 0;
    loop {
        if MCP_DL_CANCEL.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.cancelled = true;
            });
            return;
        }
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Err(e) = file.write_all(&chunk) {
                    drop(file);
                    let _ = fs::remove_dir_all(&staging_dir);
                    update_dl_state(|s| {
                        s.downloading = false;
                        s.error = Some(format!("Write error: {}", e));
                    });
                    return;
                }
                downloaded += chunk.len() as u64;
                let pct = if total_bytes > 0 {
                    ((downloaded as f64 / total_bytes as f64) * 100.0).min(99.0)
                } else {
                    0.0
                };
                update_dl_state(|s| {
                    s.downloaded_bytes = downloaded;
                    s.progress_pct = pct;
                });
            }
            Ok(None) => break,
            Err(e) => {
                drop(file);
                let _ = fs::remove_dir_all(&staging_dir);
                update_dl_state(|s| {
                    s.downloading = false;
                    s.error = Some(format!("Download stream error: {}", e));
                });
                return;
            }
        }
    }
    drop(file);

    if MCP_DL_CANCEL.load(Ordering::Relaxed) {
        let _ = fs::remove_dir_all(&staging_dir);
        update_dl_state(|s| {
            s.downloading = false;
            s.cancelled = true;
        });
        return;
    }

    if install_dir.exists() {
        let _ = fs::remove_dir_all(&install_dir);
    }
    if let Err(e) = fs::create_dir_all(&install_dir) {
        let _ = fs::remove_dir_all(&staging_dir);
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(format!("Failed to create MCP dir: {}", e));
        });
        return;
    }

    let mut tar_cmd = std::process::Command::new("tar");
    tar_cmd.arg("-xzf").arg(&archive_path).arg("-C").arg(&install_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        tar_cmd.creation_flags(0x08000000);
    }
    match tar_cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Archive extraction failed: {}", err));
            });
            return;
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Failed to run tar: {}", e));
            });
            return;
        }
    }
    let _ = fs::remove_dir_all(&staging_dir);

    let meta_json = serde_json::json!({ "version": version });
    let _ = fs::write(install_dir.join("version.json"), serde_json::to_string_pretty(&meta_json).unwrap_or_default());

    let (cmd, args) = if cfg!(target_os = "linux") {
        let bin_path = install_dir.join("forma");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = fs::metadata(&bin_path) {
                let mut p = m.permissions();
                p.set_mode(0o755);
                let _ = fs::set_permissions(&bin_path, p);
            }
        }
        (bin_path.to_string_lossy().into_owned(), vec!["mcp".to_string()])
    } else {
        let script_path = install_dir.join("package").join("bin").join("forma-mcp.mjs");
        if is_windows_node_available() {
            ("node".to_string(), vec![script_path.to_string_lossy().into_owned()])
        } else if is_wsl_node_available() {
            ("wsl".to_string(), vec!["-e".to_string(), "node".to_string(), win_path_to_wsl(&script_path)])
        } else {
            ("node".to_string(), vec![script_path.to_string_lossy().into_owned()])
        }
    };

    if let Err(e) = install_forma_skill(&client, &install_dir).await {
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(e);
        });
        return;
    }

    let mcp_cfg = crate::mcp::McpServerConfig {
        id: "forma".to_string(),
        name: "Forma 3D".to_string(),
        transport: "stdio".to_string(),
        command: Some(cmd),
        args: Some(args),
        url: None,
        enabled: Some(true),
        linked_skill: Some("forma".to_string()),
    };

    let mut settings = crate::storage::read_settings();
    let mut servers = settings.mcp_servers.take().unwrap_or_default();
    servers.retain(|s| s.id != "forma");
    servers.push(mcp_cfg.clone());
    settings.mcp_servers = Some(servers);
    crate::storage::write_settings(&settings);

    let node_missing = !is_node_available();
    if !node_missing {
        let fetched = crate::mcp::fetch_server_tools(&mcp_cfg).await.unwrap_or_default();
        if !fetched.is_empty() {
            crate::mcp::cache_tools("forma", &fetched);
        }
    }

    update_dl_state(|s| {
        s.downloading = false;
        s.progress_pct = 100.0;
        s.done = true;
        s.version = Some(version);
        s.mcp_server = Some(mcp_cfg);
        s.node_missing = node_missing;
    });
}

async fn run_kroma_install_task() {
    let client = build_client(120);
    let (version, download_url) = match fetch_latest_kroma_info(&client).await {
        Ok(v) => v,
        Err(e) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(e);
            });
            return;
        }
    };

    if MCP_DL_CANCEL.load(Ordering::Relaxed) {
        update_dl_state(|s| {
            s.downloading = false;
            s.cancelled = true;
        });
        return;
    }

    let mut resp = match client.get(&download_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Download failed: HTTP {}", r.status()));
            });
            return;
        }
        Err(e) => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Download request failed: {}", e));
            });
            return;
        }
    };

    let total_bytes = resp.content_length().unwrap_or(0);
    update_dl_state(|s| {
        s.total_bytes = total_bytes;
    });

    let install_dir = kroma_install_dir();
    let staging_dir = external_mcps_dir().join("decia-kroma_tmp");
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }
    if let Err(e) = fs::create_dir_all(&staging_dir) {
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(format!("Failed to create staging dir: {}", e));
        });
        return;
    }

    let is_zip = download_url.ends_with(".zip");
    let archive_name = if is_zip { "decia-kroma.zip" } else { "decia-kroma.tar.gz" };
    let archive_path = staging_dir.join(archive_name);
    let mut file = match fs::File::create(&archive_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Failed to create archive: {}", e));
            });
            return;
        }
    };

    let mut downloaded: u64 = 0;
    loop {
        if MCP_DL_CANCEL.load(Ordering::Relaxed) {
            drop(file);
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.cancelled = true;
            });
            return;
        }
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Err(e) = file.write_all(&chunk) {
                    drop(file);
                    let _ = fs::remove_dir_all(&staging_dir);
                    update_dl_state(|s| {
                        s.downloading = false;
                        s.error = Some(format!("Write error: {}", e));
                    });
                    return;
                }
                downloaded += chunk.len() as u64;
                let pct = if total_bytes > 0 {
                    ((downloaded as f64 / total_bytes as f64) * 100.0).min(99.0)
                } else {
                    0.0
                };
                update_dl_state(|s| {
                    s.downloaded_bytes = downloaded;
                    s.progress_pct = pct;
                });
            }
            Ok(None) => break,
            Err(e) => {
                drop(file);
                let _ = fs::remove_dir_all(&staging_dir);
                update_dl_state(|s| {
                    s.downloading = false;
                    s.error = Some(format!("Download stream error: {}", e));
                });
                return;
            }
        }
    }
    drop(file);

    if MCP_DL_CANCEL.load(Ordering::Relaxed) {
        let _ = fs::remove_dir_all(&staging_dir);
        update_dl_state(|s| {
            s.downloading = false;
            s.cancelled = true;
        });
        return;
    }

    if install_dir.exists() {
        let _ = fs::remove_dir_all(&install_dir);
    }
    if let Err(e) = fs::create_dir_all(&install_dir) {
        let _ = fs::remove_dir_all(&staging_dir);
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(format!("Failed to create MCP dir: {}", e));
        });
        return;
    }

    let mut tar_cmd = std::process::Command::new("tar");
    if is_zip {
        tar_cmd.arg("-xf");
    } else {
        tar_cmd.arg("-xzf");
    }
    tar_cmd.arg(&archive_path).arg("-C").arg(&install_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        tar_cmd.creation_flags(0x08000000);
    }
    match tar_cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Archive extraction failed: {}", err));
            });
            return;
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some(format!("Failed to run tar: {}", e));
            });
            return;
        }
    }
    let _ = fs::remove_dir_all(&staging_dir);

    let bin_path = match find_kroma_binary(&install_dir) {
        Some(b) => b,
        None => {
            update_dl_state(|s| {
                s.downloading = false;
                s.error = Some("Extracted archive is missing decia-kroma binary".to_string());
            });
            return;
        }
    };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = fs::metadata(&bin_path) {
            let mut p = m.permissions();
            p.set_mode(0o755);
            let _ = fs::set_permissions(&bin_path, p);
        }
    }

    let meta_json = serde_json::json!({ "version": version });
    let _ = fs::write(
        install_dir.join("version.json"),
        serde_json::to_string_pretty(&meta_json).unwrap_or_default(),
    );

    if let Err(e) = install_kroma_skill(&client, &install_dir, &bin_path).await {
        update_dl_state(|s| {
            s.downloading = false;
            s.error = Some(e);
        });
        return;
    }

    let mcp_cfg = crate::mcp::McpServerConfig {
        id: "decia-kroma".to_string(),
        name: "Kroma by Decia".to_string(),
        transport: "stdio".to_string(),
        command: Some(bin_path.to_string_lossy().into_owned()),
        args: Some(vec!["mcp".to_string()]),
        url: None,
        enabled: Some(true),
        linked_skill: Some("decia-kroma".to_string()),
    };

    let mut settings = crate::storage::read_settings();
    let mut servers = settings.mcp_servers.take().unwrap_or_default();
    servers.retain(|s| s.id != "decia-kroma");
    servers.push(mcp_cfg.clone());
    settings.mcp_servers = Some(servers);
    crate::storage::write_settings(&settings);

    let fetched = crate::mcp::fetch_server_tools(&mcp_cfg).await.unwrap_or_default();
    if !fetched.is_empty() {
        crate::mcp::cache_tools("decia-kroma", &fetched);
    }

    update_dl_state(|s| {
        s.downloading = false;
        s.progress_pct = 100.0;
        s.done = true;
        s.version = Some(version);
        s.mcp_server = Some(mcp_cfg);
        s.node_missing = false;
    });
}

pub async fn recommended_mcp_install_handler(
    Json(req): Json<McpStoreActionReq>,
) -> Json<serde_json::Value> {
    let id = req.id.trim().to_string();
    if id != "forma" && id != "decia-kroma" {
        return Json(serde_json::json!({ "ok": false, "error": "Unknown recommended MCP id" }));
    }
    if let Ok(g) = dl_state().lock() {
        if g.downloading {
            return Json(serde_json::json!({ "ok": true, "already_running": true }));
        }
    }
    MCP_DL_CANCEL.store(false, Ordering::Relaxed);
    update_dl_state(|s| {
        *s = McpDownloadState {
            downloading: true,
            id: id.clone(),
            ..Default::default()
        };
    });
    if id == "decia-kroma" {
        tokio::spawn(run_kroma_install_task());
    } else {
        tokio::spawn(run_forma_install_task());
    }
    Json(serde_json::json!({ "ok": true, "started": true }))
}

pub async fn recommended_mcp_status_handler() -> Json<serde_json::Value> {
    let st = dl_state().lock().map(|g| g.clone()).unwrap_or_default();
    Json(serde_json::json!({ "ok": true, "status": st }))
}

pub async fn recommended_mcp_cancel_handler() -> Json<serde_json::Value> {
    MCP_DL_CANCEL.store(true, Ordering::Relaxed);
    Json(serde_json::json!({ "ok": true }))
}

pub async fn recommended_mcp_uninstall_handler(
    Json(req): Json<McpStoreActionReq>,
) -> Json<serde_json::Value> {
    let id = req.id.trim().to_string();
    if id.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Missing MCP id" }));
    }

    let install_dir = external_mcps_dir().join(&id);
    if install_dir.exists() {
        let _ = fs::remove_dir_all(&install_dir);
    }

    let mut settings = crate::storage::read_settings();
    let mut linked_skill_id: Option<String> = if id == "forma" || id == "decia-kroma" {
        Some(id.clone())
    } else {
        None
    };
    let mut servers = settings.mcp_servers.take().unwrap_or_default();
    for s in &servers {
        if s.id == id {
            if let Some(ref ls) = s.linked_skill {
                linked_skill_id = Some(ls.clone());
            }
        }
    }
    servers.retain(|s| s.id != id);
    settings.mcp_servers = Some(servers);

    if let Some(ref skill_id) = linked_skill_id {
        let skill_dir = crate::skills::skills_dir().join(skill_id);
        if skill_dir.exists() {
            let _ = fs::remove_dir_all(&skill_dir);
        }
        if let Some(mut disabled) = settings.disabled_skills.take() {
            disabled.retain(|x| x != skill_id);
            settings.disabled_skills = if disabled.is_empty() { None } else { Some(disabled) };
        }
    }
    crate::storage::write_settings(&settings);

    Json(serde_json::json!({
        "ok": true,
        "id": id,
        "deleted_skill_id": linked_skill_id
    }))
}
