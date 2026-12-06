use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use axum::{http::StatusCode, response::IntoResponse, Json};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config as BertConfig};
use futures_util::future::join_all;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokenizers::Tokenizer;
use tokio::sync::Notify;

const DEFAULT_MODEL_ID: &str = "all-MiniLM-L6-v2";

struct ModelSpec {
    id: &'static str,
    hf_repo: &'static str,
    label_en: &'static str,
    label_fa: &'static str,
    desc_en: &'static str,
    desc_fa: &'static str,
    fallback_weights_bytes: u64,
}

/// Ordered from strongest to lightest/fastest.
const MODEL_CATALOG: &[ModelSpec] = &[
    ModelSpec {
        id: "bge-base-en-v1.5",
        hf_repo: "BAAI/bge-base-en-v1.5",
        label_en: "BGE Base v1.5 (Strongest)",
        label_fa: "BGE Base v1.5 (قوی‌ترین)",
        desc_en: "768-dim · Highest conceptual accuracy",
        desc_fa: "۷۶۸ بعدی · بالاترین دقت مفهومی",
        fallback_weights_bytes: 437_955_512,
    },
    ModelSpec {
        id: "bge-small-en-v1.5",
        hf_repo: "BAAI/bge-small-en-v1.5",
        label_en: "BGE Small v1.5 (Balanced)",
        label_fa: "BGE Small v1.5 (متعادل)",
        desc_en: "384-dim · Great speed & accuracy balance",
        desc_fa: "۳۸۴ بعدی · تعادل عالی بین سرعت و دقت",
        fallback_weights_bytes: 133_466_304,
    },
    ModelSpec {
        id: "all-MiniLM-L6-v2",
        hf_repo: "sentence-transformers/all-MiniLM-L6-v2",
        label_en: "MiniLM L6 v2 (Lightest)",
        label_fa: "MiniLM L6 v2 (سبک‌ترین)",
        desc_en: "384-dim · Ultra-fast & minimal footprint",
        desc_fa: "۳۸۴ بعدی · بسیار سریع و کم‌حجم",
        fallback_weights_bytes: 90_868_376,
    },
];

const REQUIRED_FILES: &[&str] = &["config.json", "tokenizer.json", "model.safetensors"];

#[derive(Debug, Clone, Serialize)]
pub struct ModelCatalogItem {
    pub id: String,
    pub label_en: String,
    pub label_fa: String,
    pub desc_en: String,
    pub desc_fa: String,
    pub installed: bool,
    pub has_partial: bool,
    pub local_bytes: u64,
    pub remote_bytes: u64,
    pub available: bool,
    pub probed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SemanticStatus {
    pub model_id: String,
    pub model_dir: String,
    pub enabled: bool,
    pub installed: bool,
    pub has_partial: bool,
    pub downloading: bool,
    pub paused: bool,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_pct: f32,
    pub current_file: String,
    pub error: Option<String>,
    pub models: Vec<ModelCatalogItem>,
}

#[derive(Debug, Clone, Default)]
struct ProbeCacheEntry {
    total_bytes: u64,
    file_sizes: Vec<u64>,
    available: bool,
    probed: bool,
}

#[derive(Debug, Default)]
struct DownloadRuntime {
    active_download_model: Option<String>,
    downloading: bool,
    paused: bool,
    downloaded_bytes: u64,
    total_bytes: u64,
    current_file: String,
    error: Option<String>,
    probes: HashMap<String, ProbeCacheEntry>,
}

static RUNTIME: OnceLock<Arc<Mutex<DownloadRuntime>>> = OnceLock::new();
static PAUSE_FLAG: AtomicBool = AtomicBool::new(false);
static CANCEL_FLAG: AtomicBool = AtomicBool::new(false);
static CONTROL_NOTIFY: OnceLock<Notify> = OnceLock::new();

fn runtime() -> &'static Arc<Mutex<DownloadRuntime>> {
    RUNTIME.get_or_init(|| Arc::new(Mutex::new(DownloadRuntime::default())))
}

fn control_notify() -> &'static Notify {
    CONTROL_NOTIFY.get_or_init(Notify::new)
}

fn find_spec(id: &str) -> &'static ModelSpec {
    MODEL_CATALOG
        .iter()
        .find(|m| m.id == id)
        .unwrap_or(&MODEL_CATALOG[2])
}

pub fn active_model_id() -> String {
    let s = crate::storage::read_settings();
    if let Some(ref id) = s.semantic_model_id {
        if MODEL_CATALOG.iter().any(|m| m.id == id) {
            return id.clone();
        }
    }
    DEFAULT_MODEL_ID.to_string()
}

pub fn model_dir_for(id: &str) -> PathBuf {
    crate::storage::data_dir().join("models").join(id)
}

pub fn model_dir() -> PathBuf {
    model_dir_for(&active_model_id())
}

pub fn is_model_installed_for(id: &str) -> bool {
    let dir = model_dir_for(id);
    let cfg = dir.join("config.json");
    let tok = dir.join("tokenizer.json");
    let wts = dir.join("model.safetensors");
    let cfg_ok = fs::metadata(&cfg).map(|m| m.len() > 100).unwrap_or(false);
    let tok_ok = fs::metadata(&tok).map(|m| m.len() > 10_000).unwrap_or(false);
    let wts_ok = fs::metadata(&wts).map(|m| m.len() > 10_000_000).unwrap_or(false);
    cfg_ok && tok_ok && wts_ok
}

pub fn is_model_installed() -> bool {
    is_model_installed_for(&active_model_id())
}

pub fn has_partial_for(id: &str) -> bool {
    if is_model_installed_for(id) {
        return false;
    }
    let dir = model_dir_for(id);
    if !dir.exists() {
        return false;
    }
    REQUIRED_FILES.iter().any(|name| {
        dir.join(format!("{}.part", name)).exists() || dir.join(name).exists()
    })
}

fn disk_bytes_for(id: &str) -> u64 {
    let dir = model_dir_for(id);
    if !dir.exists() {
        return 0;
    }
    let mut sum = 0u64;
    for name in REQUIRED_FILES {
        let done = dir.join(name);
        if let Ok(m) = fs::metadata(&done) {
            sum = sum.saturating_add(m.len());
        } else {
            let part = dir.join(format!("{}.part", name));
            if let Ok(m) = fs::metadata(&part) {
                sum = sum.saturating_add(m.len());
            }
        }
    }
    sum
}

fn any_partial_model_id() -> Option<String> {
    MODEL_CATALOG
        .iter()
        .find(|m| has_partial_for(m.id))
        .map(|m| m.id.to_string())
}

fn fallback_total_for(spec: &ModelSpec) -> u64 {
    spec.fallback_weights_bytes + 467_000
}

fn build_http_client() -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::limited(10))
        .connect_timeout(Duration::from_secs(8))
        .user_agent("Decia/1.0");
    let settings = crate::storage::read_settings();
    let proxy_cfg = settings.get_proxy();
    if proxy_cfg.enabled && !proxy_cfg.host.trim().is_empty() {
        if let Some(port) = proxy_cfg.port {
            let scheme = if proxy_cfg.protocol.trim().is_empty() {
                "http"
            } else {
                proxy_cfg.protocol.trim()
            };
            let url = format!("{}://{}:{}", scheme, proxy_cfg.host.trim(), port);
            if let Ok(p) = reqwest::Proxy::all(&url) {
                builder = builder.proxy(p);
            }
        }
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

async fn probe_single_model(client: &reqwest::Client, spec: &'static ModelSpec) -> ProbeCacheEntry {
    let mut sizes = Vec::with_capacity(REQUIRED_FILES.len());
    for name in REQUIRED_FILES {
        let url = format!("https://huggingface.co/{}/resolve/main/{}", spec.hf_repo, name);
        let resp = match client.head(&url).timeout(Duration::from_secs(8)).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => {
                return ProbeCacheEntry {
                    total_bytes: 0,
                    file_sizes: Vec::new(),
                    available: false,
                    probed: true,
                };
            }
        };
        let len = resp
            .headers()
            .get(reqwest::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        sizes.push(len);
    }
    let total: u64 = sizes.iter().sum();
    ProbeCacheEntry {
        total_bytes: if total > 0 { total } else { fallback_total_for(spec) },
        file_sizes: sizes,
        available: true,
        probed: true,
    }
}

pub async fn probe_all_models() {
    // RAM cache: if all models were already probed in this app session, skip network calls
    let already_cached = {
        let rt = runtime().lock().unwrap();
        MODEL_CATALOG.iter().all(|spec| {
            is_model_installed_for(spec.id)
                || rt.probes.get(spec.id).map(|p| p.probed).unwrap_or(false)
        })
    };
    if already_cached {
        return;
    }

    let client = build_http_client();
    let futs = MODEL_CATALOG.iter().map(|spec| {
        let c = client.clone();
        async move {
            if is_model_installed_for(spec.id) {
                let sz = disk_bytes_for(spec.id);
                (
                    spec.id.to_string(),
                    ProbeCacheEntry {
                        total_bytes: sz,
                        file_sizes: Vec::new(),
                        available: true,
                        probed: true,
                    },
                )
            } else {
                let entry = probe_single_model(&c, spec).await;
                (spec.id.to_string(), entry)
            }
        }
    });
    let results = join_all(futs).await;
    if let Ok(mut rt) = runtime().lock() {
        for (id, entry) in results {
            rt.probes.insert(id, entry);
        }
    }
}

pub fn current_status() -> SemanticStatus {
    let mut settings = crate::storage::read_settings();
    let active_id = active_model_id();
    let installed = is_model_installed_for(&active_id);

    let mut enabled = settings.semantic_search_enabled.unwrap_or(false);
    if enabled && !installed {
        enabled = false;
        settings.semantic_search_enabled = Some(false);
        let _ = crate::storage::write_settings(&settings);
        crate::projects::clear_all_force_semantic_search();
    }

    let rt = runtime().lock().unwrap();
    let target_id = rt
        .active_download_model
        .clone()
        .or_else(any_partial_model_id)
        .unwrap_or_else(|| active_id.clone());
    let has_partial = has_partial_for(&target_id);
    let target_spec = find_spec(&target_id);

    let total_bytes = if rt.total_bytes > 0 {
        rt.total_bytes
    } else if let Some(p) = rt.probes.get(&target_id) {
        if p.total_bytes > 0 { p.total_bytes } else { fallback_total_for(target_spec) }
    } else {
        fallback_total_for(target_spec)
    };

    let downloaded_bytes = if is_model_installed_for(&target_id) {
        disk_bytes_for(&target_id)
    } else if rt.downloading {
        rt.downloaded_bytes.max(disk_bytes_for(&target_id))
    } else {
        disk_bytes_for(&target_id)
    };

    let progress_pct = if is_model_installed_for(&target_id) {
        100.0
    } else if total_bytes > 0 {
        ((downloaded_bytes as f64 / total_bytes as f64) * 100.0).clamp(0.0, 99.9) as f32
    } else {
        0.0
    };

    let models = MODEL_CATALOG
        .iter()
        .map(|spec| {
            let m_installed = is_model_installed_for(spec.id);
            let m_partial = has_partial_for(spec.id);
            let local_bytes = if m_installed || m_partial {
                disk_bytes_for(spec.id)
            } else {
                0
            };
            let probe = rt.probes.get(spec.id);
            ModelCatalogItem {
                id: spec.id.to_string(),
                label_en: spec.label_en.to_string(),
                label_fa: spec.label_fa.to_string(),
                desc_en: spec.desc_en.to_string(),
                desc_fa: spec.desc_fa.to_string(),
                installed: m_installed,
                has_partial: m_partial,
                local_bytes,
                remote_bytes: if m_installed {
                    local_bytes
                } else {
                    probe.map(|p| p.total_bytes).unwrap_or(0)
                },
                available: if m_installed {
                    true
                } else {
                    probe.map(|p| p.available).unwrap_or(false)
                },
                probed: m_installed || probe.map(|p| p.probed).unwrap_or(false),
            }
        })
        .collect();

    SemanticStatus {
        model_id: target_id.clone(),
        model_dir: model_dir_for(&target_id).to_string_lossy().to_string(),
        enabled,
        installed,
        has_partial,
        downloading: rt.downloading,
        paused: rt.paused || (!rt.downloading && has_partial),
        downloaded_bytes,
        total_bytes,
        progress_pct,
        current_file: rt.current_file.clone(),
        error: rt.error.clone(),
        models,
    }
}

pub fn startup_verify_semantic_setting() {
    if !is_model_installed() {
        let mut s = crate::storage::read_settings();
        if s.semantic_search_enabled == Some(true) {
            s.semantic_search_enabled = Some(false);
            let _ = crate::storage::write_settings(&s);
            crate::projects::clear_all_force_semantic_search();
        }
    }
}

fn cleanup_partial_files_for(id: &str) {
    let dir = model_dir_for(id);
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
}

fn spawn_download_task(model_id: String) {
    let spec = find_spec(&model_id);
    let target_id = spec.id.to_string();

    {
        let mut rt = runtime().lock().unwrap();
        if rt.downloading {
            return;
        }
        rt.active_download_model = Some(target_id.clone());
        rt.downloading = true;
        rt.paused = false;
        rt.error = None;
        rt.downloaded_bytes = disk_bytes_for(&target_id);
        rt.total_bytes = rt
            .probes
            .get(&target_id)
            .map(|p| p.total_bytes)
            .filter(|&n| n > 0)
            .unwrap_or_else(|| fallback_total_for(spec));
    }
    PAUSE_FLAG.store(false, Ordering::SeqCst);
    CANCEL_FLAG.store(false, Ordering::SeqCst);

    tokio::spawn(async move {
        let dir = model_dir_for(&target_id);
        if let Err(e) = fs::create_dir_all(&dir) {
            let mut rt = runtime().lock().unwrap();
            rt.downloading = false;
            rt.error = Some(format!("Failed to create models dir: {}", e));
            return;
        }

        let client = build_http_client();
        let file_sizes = {
            let existing = runtime()
                .lock()
                .unwrap()
                .probes
                .get(&target_id)
                .map(|p| p.file_sizes.clone())
                .unwrap_or_default();
            if existing.len() == REQUIRED_FILES.len() {
                existing
            } else {
                let probed = probe_single_model(&client, spec).await;
                let sizes = probed.file_sizes.clone();
                if let Ok(mut rt) = runtime().lock() {
                    if probed.total_bytes > 0 {
                        rt.total_bytes = probed.total_bytes;
                    }
                    rt.probes.insert(target_id.clone(), probed);
                }
                sizes
            }
        };

        for (idx, name) in REQUIRED_FILES.iter().enumerate() {
            if CANCEL_FLAG.load(Ordering::SeqCst) {
                cleanup_partial_files_for(&target_id);
                let mut rt = runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = false;
                rt.active_download_model = None;
                rt.downloaded_bytes = 0;
                rt.current_file.clear();
                rt.error = None;
                return;
            }
            if PAUSE_FLAG.load(Ordering::SeqCst) {
                let mut rt = runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = true;
                rt.downloaded_bytes = disk_bytes_for(&target_id);
                return;
            }

            let final_path = dir.join(name);
            let part_path = dir.join(format!("{}.part", name));
            if final_path.exists() && fs::metadata(&final_path).map(|m| m.len() > 0).unwrap_or(false) {
                continue;
            }

            {
                let mut rt = runtime().lock().unwrap();
                rt.current_file = (*name).to_string();
                rt.downloaded_bytes = disk_bytes_for(&target_id);
            }

            let existing_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
            let url = format!("https://huggingface.co/{}/resolve/main/{}", spec.hf_repo, name);
            let mut req = client.get(&url);
            if existing_len > 0 {
                req = req.header(reqwest::header::RANGE, format!("bytes={}-", existing_len));
            }

            let resp = tokio::select! {
                _ = control_notify().notified() => {
                    if CANCEL_FLAG.load(Ordering::SeqCst) {
                        cleanup_partial_files_for(&target_id);
                        let mut rt = runtime().lock().unwrap();
                        rt.downloading = false;
                        rt.paused = false;
                        rt.active_download_model = None;
                        rt.downloaded_bytes = 0;
                        rt.current_file.clear();
                        rt.error = None;
                        return;
                    }
                    let mut rt = runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.paused = true;
                    rt.downloaded_bytes = disk_bytes_for(&target_id);
                    return;
                }
                res = req.send() => match res {
                    Ok(r) => r,
                    Err(e) => {
                        let mut rt = runtime().lock().unwrap();
                        rt.downloading = false;
                        rt.paused = true;
                        rt.error = Some(format!("Network error ({}): {}", name, e));
                        return;
                    }
                }
            };

            let status = resp.status();
            if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                let expected = file_sizes.get(idx).copied().unwrap_or(0);
                if existing_len >= expected && expected > 0 {
                    let _ = fs::rename(&part_path, &final_path);
                    continue;
                } else {
                    let _ = fs::remove_file(&part_path);
                    let mut rt = runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.paused = false;
                    rt.error = Some(format!("Range mismatch on {}, please retry.", name));
                    return;
                }
            }

            if !status.is_success() {
                let mut rt = runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = true;
                rt.error = Some(format!("HTTP {} while downloading {}", status.as_u16(), name));
                return;
            }

            let append = status == reqwest::StatusCode::PARTIAL_CONTENT && existing_len > 0;
            let mut file = match OpenOptions::new()
                .create(true)
                .write(true)
                .append(append)
                .truncate(!append)
                .open(&part_path)
            {
                Ok(fh) => fh,
                Err(e) => {
                    let mut rt = runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.error = Some(format!("File open error ({}): {}", name, e));
                    return;
                }
            };

            let mut stream = resp.bytes_stream();
            loop {
                if CANCEL_FLAG.load(Ordering::SeqCst) {
                    drop(file);
                    cleanup_partial_files_for(&target_id);
                    let mut rt = runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.paused = false;
                    rt.active_download_model = None;
                    rt.downloaded_bytes = 0;
                    rt.current_file.clear();
                    rt.error = None;
                    return;
                }
                if PAUSE_FLAG.load(Ordering::SeqCst) {
                    let _ = file.flush();
                    drop(file);
                    let mut rt = runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.paused = true;
                    rt.downloaded_bytes = disk_bytes_for(&target_id);
                    return;
                }

                let next_item = tokio::select! {
                    _ = control_notify().notified() => {
                        continue;
                    }
                    item = stream.next() => item,
                };
                let Some(chunk_res) = next_item else {
                    break;
                };

                match chunk_res {
                    Ok(chunk) => {
                        if let Err(e) = file.write_all(&chunk) {
                            let mut rt = runtime().lock().unwrap();
                            rt.downloading = false;
                            rt.paused = true;
                            rt.error = Some(format!("Disk write error: {}", e));
                            return;
                        }
                        if let Ok(mut rt) = runtime().lock() {
                            rt.downloaded_bytes = rt.downloaded_bytes.saturating_add(chunk.len() as u64);
                        }
                    }
                    Err(e) => {
                        let _ = file.flush();
                        let mut rt = runtime().lock().unwrap();
                        rt.downloading = false;
                        rt.paused = true;
                        rt.downloaded_bytes = disk_bytes_for(&target_id);
                        rt.error = Some(format!("Stream interrupted: {}", e));
                        return;
                    }
                }
            }

            let _ = file.flush();
            drop(file);

            if let Err(e) = fs::rename(&part_path, &final_path) {
                let mut rt = runtime().lock().unwrap();
                rt.downloading = false;
                rt.error = Some(format!("Finalize file error ({}): {}", name, e));
                return;
            }
        }

        if is_model_installed_for(&target_id) {
            unload_embedder();
            let mut s = crate::storage::read_settings();
            s.semantic_model_id = Some(target_id.clone());
            s.semantic_search_enabled = Some(true);
            let _ = crate::storage::write_settings(&s);
            let mut rt = runtime().lock().unwrap();
            rt.downloading = false;
            rt.paused = false;
            rt.active_download_model = None;
            rt.current_file.clear();
            rt.downloaded_bytes = disk_bytes_for(&target_id);
            rt.error = None;
        } else {
            let mut rt = runtime().lock().unwrap();
            rt.downloading = false;
            rt.error = Some("Model verification failed after download.".to_string());
        }
    });
}

// ── HTTP Handlers ────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
pub struct ModelActionReq {
    #[serde(default)]
    pub model_id: Option<String>,
}

pub async fn semantic_status_handler() -> Json<SemanticStatus> {
    Json(current_status())
}

pub async fn semantic_probe_handler() -> impl IntoResponse {
    probe_all_models().await;
    (StatusCode::OK, Json(current_status())).into_response()
}

pub async fn semantic_download_start_handler(
    req: Option<Json<ModelActionReq>>,
) -> Json<SemanticStatus> {
    let chosen = req
        .and_then(|j| j.0.model_id)
        .filter(|id| MODEL_CATALOG.iter().any(|m| m.id == id))
        .unwrap_or_else(active_model_id);
    if !is_model_installed_for(&chosen) {
        spawn_download_task(chosen);
    } else {
        unload_embedder();
        let mut s = crate::storage::read_settings();
        s.semantic_model_id = Some(chosen);
        s.semantic_search_enabled = Some(true);
        let _ = crate::storage::write_settings(&s);
    }
    Json(current_status())
}

pub async fn semantic_download_pause_handler() -> Json<SemanticStatus> {
    PAUSE_FLAG.store(true, Ordering::SeqCst);
    if let Ok(mut rt) = runtime().lock() {
        rt.downloading = false;
        rt.paused = true;
        if let Some(ref id) = rt.active_download_model {
            rt.downloaded_bytes = rt.downloaded_bytes.max(disk_bytes_for(id));
        }
    }
    control_notify().notify_waiters();
    Json(current_status())
}

pub async fn semantic_download_resume_handler(
    req: Option<Json<ModelActionReq>>,
) -> Json<SemanticStatus> {
    let chosen = req
        .and_then(|j| j.0.model_id)
        .filter(|id| MODEL_CATALOG.iter().any(|m| m.id == id))
        .or_else(|| runtime().lock().ok().and_then(|r| r.active_download_model.clone()))
        .or_else(any_partial_model_id)
        .unwrap_or_else(active_model_id);
    if !is_model_installed_for(&chosen) {
        spawn_download_task(chosen);
    }
    Json(current_status())
}

pub async fn semantic_download_cancel_handler() -> Json<SemanticStatus> {
    CANCEL_FLAG.store(true, Ordering::SeqCst);
    let cancel_id = {
        let mut rt = runtime().lock().unwrap();
        let id = rt
            .active_download_model
            .take()
            .or_else(any_partial_model_id)
            .unwrap_or_else(active_model_id);
        rt.downloading = false;
        rt.paused = false;
        rt.downloaded_bytes = 0;
        rt.current_file.clear();
        rt.error = None;
        id
    };
    control_notify().notify_waiters();
    tokio::time::sleep(Duration::from_millis(30)).await;
    cleanup_partial_files_for(&cancel_id);
    let mut s = crate::storage::read_settings();
    s.semantic_search_enabled = Some(false);
    let _ = crate::storage::write_settings(&s);
    crate::projects::clear_all_force_semantic_search();
    Json(current_status())
}

#[derive(Deserialize)]
pub struct ToggleReq {
    pub enabled: bool,
    #[serde(default)]
    pub model_id: Option<String>,
}

pub async fn semantic_toggle_handler(Json(req): Json<ToggleReq>) -> Json<SemanticStatus> {
    let mut s = crate::storage::read_settings();
    let chosen = req
        .model_id
        .filter(|id| MODEL_CATALOG.iter().any(|m| m.id == id))
        .unwrap_or_else(active_model_id);
    if req.enabled && is_model_installed_for(&chosen) {
        if s.semantic_model_id.as_deref() != Some(&chosen) {
            unload_embedder();
        }
        s.semantic_model_id = Some(chosen);
        s.semantic_search_enabled = Some(true);
    } else {
        s.semantic_search_enabled = Some(false);
        crate::projects::clear_all_force_semantic_search();
    }
    let _ = crate::storage::write_settings(&s);
    Json(current_status())
}

// ── Candle BERT Embedder ─────────────────────────────────────────────────────

pub struct Embedder {
    model: BertModel,
    tokenizer: Tokenizer,
    device: Device,
}

static EMBEDDER: OnceLock<Mutex<Option<Embedder>>> = OnceLock::new();

impl Embedder {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let cfg_path = dir.join("config.json");
        let tok_path = dir.join("tokenizer.json");
        let wts_path = dir.join("model.safetensors");

        let cfg_str = fs::read_to_string(&cfg_path)
            .map_err(|e| format!("read config.json: {}", e))?;
        let config: BertConfig = serde_json::from_str(&cfg_str)
            .map_err(|e| format!("parse bert config: {}", e))?;

        let mut tokenizer = Tokenizer::from_file(&tok_path)
            .map_err(|e| format!("load tokenizer.json: {}", e))?;
        let _ = tokenizer.with_truncation(Some(tokenizers::TruncationParams {
            max_length: 256,
            ..Default::default()
        }));

        let device = Device::Cpu;
        let vb = unsafe {
            VarBuilder::from_mmaped_safetensors(&[wts_path], DType::F32, &device)
                .map_err(|e| format!("load safetensors: {}", e))?
        };
        let model = BertModel::load(vb, &config)
            .map_err(|e| format!("load BertModel: {}", e))?;

        Ok(Self { model, tokenizer, device })
    }

    pub fn embed_one(&self, text: &str) -> Result<Vec<f32>, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("empty text".to_string());
        }
        let enc = self
            .tokenizer
            .encode(trimmed, true)
            .map_err(|e| format!("tokenize: {}", e))?;
        let ids: Vec<u32> = enc.get_ids().to_vec();
        let type_ids: Vec<u32> = enc.get_type_ids().to_vec();
        let mask: Vec<u32> = enc.get_attention_mask().to_vec();
        if ids.is_empty() {
            return Err("zero tokens".to_string());
        }
        let seq_len = ids.len();

        let input_ids = Tensor::from_vec(ids, (1, seq_len), &self.device)
            .map_err(|e| format!("input_ids tensor: {}", e))?;
        let token_type_ids = Tensor::from_vec(type_ids, (1, seq_len), &self.device)
            .map_err(|e| format!("token_type_ids tensor: {}", e))?;
        let attention_mask = Tensor::from_vec(mask, (1, seq_len), &self.device)
            .map_err(|e| format!("attention_mask tensor: {}", e))?;

        let hidden = self
            .model
            .forward(&input_ids, &token_type_ids, Some(&attention_mask))
            .map_err(|e| format!("bert forward: {}", e))?;

        let mask_f32 = attention_mask
            .to_dtype(DType::F32)
            .map_err(|e| format!("mask dtype: {}", e))?
            .unsqueeze(2)
            .map_err(|e| format!("mask unsqueeze: {}", e))?;
        let masked = hidden
            .broadcast_mul(&mask_f32)
            .map_err(|e| format!("broadcast_mul: {}", e))?;
        let summed = masked
            .sum(1)
            .map_err(|e| format!("sum: {}", e))?;
        let counts = mask_f32
            .sum(1)
            .map_err(|e| format!("mask sum: {}", e))?
            .clamp(1e-9, f64::MAX)
            .map_err(|e| format!("clamp: {}", e))?;
        let pooled = summed
            .broadcast_div(&counts)
            .map_err(|e| format!("broadcast_div: {}", e))?
            .squeeze(0)
            .map_err(|e| format!("squeeze: {}", e))?;

        let mut vec: Vec<f32> = pooled
            .to_vec1()
            .map_err(|e| format!("to_vec1: {}", e))?;
        l2_normalize(&mut vec);
        Ok(vec)
    }
}

pub fn l2_normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| (*x as f64) * (*x as f64)).sum::<f64>().sqrt();
    if norm > 1e-12 {
        let inv = (1.0 / norm) as f32;
        for x in v.iter_mut() {
            *x *= inv;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn encode_f32_blob(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

pub fn decode_f32_blob(bytes: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        out.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    out
}

pub fn is_semantic_active() -> bool {
    let s = crate::storage::read_settings();
    s.semantic_search_enabled.unwrap_or(false) && is_model_installed()
}

pub fn embed_text(text: &str) -> Result<Vec<f32>, String> {
    let dir = model_dir();
    let lock = EMBEDDER.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "embedder mutex poisoned".to_string())?;
    if guard.is_none() {
        *guard = Some(Embedder::load(&dir)?);
    }
    guard.as_ref().unwrap().embed_one(text)
}

pub fn unload_embedder() {
    if let Some(lock) = EMBEDDER.get() {
        if let Ok(mut guard) = lock.lock() {
            *guard = None;
        }
    }
}
