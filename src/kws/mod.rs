#![allow(dead_code)]
//! Always-on local wake-word ("Decia") background listener, Whisper GGML STT,
//! resumable model download manager, and 2-stage decision-model session router.

pub mod audio;
pub mod audio_models;
pub mod engine;
pub mod features;
pub mod intent;
pub mod model;
pub mod resample;
pub mod stt;

use axum::{
    extract::Json,
    response::sse::{Event as SseEvent, KeepAlive, Sse},
};
use futures_core::stream::Stream;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::convert::Infallible;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex, OnceLock,
};
use tokio::sync::broadcast;

static UTTERANCE_GEN: AtomicU64 = AtomicU64::new(0);
static UTTERANCE_CANCELLED: AtomicBool = AtomicBool::new(false);
/// Returns true when ANY keyboard key outside `vks` (and its modifier aliases) is currently pressed.
/// Mouse buttons (0x01..=0x07) are excluded so clicking while using PTT still works.
fn is_any_other_key_down(vks: &[i32]) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
        }
        let is_allowed = |vk: i32| -> bool {
            if vks.contains(&vk) {
                return true;
            }
            // Generic <-> Left/Right modifier aliases
            match vk {
                0x10 => vks.contains(&0xA0) || vks.contains(&0xA1),
                0xA0 | 0xA1 => vks.contains(&0x10),
                0x11 => vks.contains(&0xA2) || vks.contains(&0xA3),
                0xA2 | 0xA3 => vks.contains(&0x11),
                0x12 => vks.contains(&0xA4) || vks.contains(&0xA5),
                0xA4 | 0xA5 => vks.contains(&0x12),
                _ => false,
            }
        };
        for vk in 0x08..=0xFE {
            if is_allowed(vk) {
                continue;
            }
            if unsafe { GetAsyncKeyState(vk) } < 0 {
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = vks;
        false
    }
}

/// Rejects recordings that are pure silence or background-noise level across their duration.
fn has_meaningful_speech(pcm: &[f32], noise_db: f32) -> bool {
    const FRAME: usize = 640; // 40ms @ 16kHz
    if pcm.len() < FRAME {
        return false;
    }
    let eff_noise = noise_db.clamp(-65.0, -36.0);
    let frame_thr_db = (eff_noise + 4.5).max(-49.0);
    let mut active_frames = 0usize;
    let mut sum_sq = 0.0f64;
    let mut n = 0usize;
    for chunk in pcm.chunks_exact(FRAME) {
        let mut csq = 0.0f64;
        for &s in chunk {
            let v = s as f64;
            csq += v * v;
        }
        sum_sq += csq;
        n += chunk.len();
        let rms = (csq / chunk.len() as f64).sqrt() as f32;
        let db = 20.0 * (rms + 1e-9).log10();
        if db > frame_thr_db {
            active_frames += 1;
        }
    }
    if n == 0 || active_frames < 2 {
        return false;
    }
    let total_rms = (sum_sq / n as f64).sqrt() as f32;
    let total_db = 20.0 * (total_rms + 1e-9).log10();
    total_db > (eff_noise + 1.0).max(-53.0)
}

#[cfg(windows)]
fn is_cancel_key_held(allow_ctrl: bool) -> bool {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }
    const VK_CONTROL: i32 = 0x11;
    const VK_ESCAPE: i32 = 0x1B;
    unsafe { (allow_ctrl && GetAsyncKeyState(VK_CONTROL) < 0) || GetAsyncKeyState(VK_ESCAPE) < 0 }
}

#[cfg(not(windows))]
fn is_cancel_key_held(_allow_ctrl: bool) -> bool {
    false
}

static PTT_CFG_DIRTY: AtomicBool = AtomicBool::new(false);
static PTT_SUSPENDED: AtomicBool = AtomicBool::new(false);
static PTT_REQUIRE_RELEASE: AtomicBool = AtomicBool::new(false);
static VOICE_OVERLAY_BUSY: AtomicBool = AtomicBool::new(false);
static VOICE_STREAM_IN_COMPOSE: AtomicBool = AtomicBool::new(false);
static UTTERANCE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn set_voice_overlay_busy(busy: bool) {
    VOICE_OVERLAY_BUSY.store(busy, Ordering::SeqCst);
}

pub fn is_voice_overlay_busy() -> bool {
    VOICE_OVERLAY_BUSY.load(Ordering::Relaxed)
}

fn is_forbidden_ptt_combo(combo: &str) -> bool {
    combo
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .any(|t| {
            matches!(
                t.as_str(),
                "ctrl"
                    | "control"
                    | "leftctrl"
                    | "rightctrl"
                    | "ctrlleft"
                    | "ctrlright"
                    | "lctrl"
                    | "rctrl"
                    | "esc"
                    | "escape"
            )
        })
}

#[cfg(windows)]
fn parse_vk_token(tok: &str) -> Option<i32> {
    let t = tok.trim().to_ascii_lowercase();
    match t.as_str() {
        "ctrl" | "control" => Some(0x11),
        "lctrl" | "leftctrl" | "controlleft" => Some(0xA2),
        "rctrl" | "rightctrl" | "controlright" => Some(0xA3),
        "alt" | "menu" => Some(0x12),
        "lalt" | "leftalt" | "altleft" => Some(0xA4),
        "ralt" | "rightalt" | "altright" => Some(0xA5),
        "shift" => Some(0x10),
        "lshift" | "leftshift" | "shiftleft" => Some(0xA0),
        "rshift" | "rightshift" | "shiftright" => Some(0xA1),
        "win" | "meta" | "super" | "metaleft" | "osleft" => Some(0x5B),
        "metaright" | "osright" => Some(0x5C),
        "space" => Some(0x20),
        "capslock" | "caps" => Some(0x14),
        "tab" => Some(0x09),
        "insert" | "ins" => Some(0x2D),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" | "pgup" => Some(0x21),
        "pagedown" | "pgdn" => Some(0x22),
        "pause" => Some(0x13),
        "scrolllock" => Some(0x91),
        "backquote" | "`" | "~" => Some(0xC0),
        "minus" | "-" => Some(0xBD),
        "equal" | "=" => Some(0xBB),
        "[" | "bracketleft" => Some(0xDB),
        "]" | "bracketright" => Some(0xDD),
        "\\" | "backslash" => Some(0xDC),
        ";" | "semicolon" => Some(0xBA),
        "'" | "quote" => Some(0xDE),
        "," | "comma" => Some(0xBC),
        "." | "period" => Some(0xBE),
        "/" | "slash" => Some(0xBF),
        _ => {
            if let Some(num) = t.strip_prefix('f') {
                if let Ok(n) = num.parse::<i32>() {
                    if (1..=24).contains(&n) {
                        return Some(0x70 + (n - 1));
                    }
                }
            }
            if let Some(ch) = t.strip_prefix("key") {
                let b = ch.as_bytes();
                if b.len() == 1 && b[0].is_ascii_lowercase() {
                    return Some((b[0] - b'a' + b'A') as i32);
                }
            }
            if let Some(dg) = t.strip_prefix("digit") {
                let b = dg.as_bytes();
                if b.len() == 1 && b[0].is_ascii_digit() {
                    return Some(b[0] as i32);
                }
            }
            if let Some(np) = t.strip_prefix("numpad") {
                if let Ok(n) = np.parse::<i32>() {
                    if (0..=9).contains(&n) {
                        return Some(0x60 + n);
                    }
                }
            }
            let bytes = t.as_bytes();
            if bytes.len() == 1 {
                let b = bytes[0];
                if b.is_ascii_lowercase() {
                    return Some((b - b'a' + b'A') as i32);
                }
                if b.is_ascii_digit() {
                    return Some(b as i32);
                }
            }
            None
        }
    }
}

#[cfg(windows)]
fn parse_ptt_combo(combo: &str) -> Vec<i32> {
    let mut keys = Vec::new();
    for part in combo.split('+') {
        if let Some(vk) = parse_vk_token(part) {
            if !keys.contains(&vk) {
                keys.push(vk);
            }
        }
    }
    keys
}

#[cfg(windows)]
fn is_ptt_combo_down(vks: &[i32]) -> bool {
    if vks.is_empty() {
        return false;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }
    for &vk in vks {
        if unsafe { GetAsyncKeyState(vk) } >= 0 {
            return false;
        }
    }
    true
}

#[cfg(not(windows))]
fn parse_ptt_combo(_combo: &str) -> Vec<i32> {
    Vec::new()
}

#[cfg(not(windows))]
fn is_ptt_combo_down(_vks: &[i32]) -> bool {
    false
}

/// Spawns a lightweight global cancel-key listener active only while the voice widget is listening/processing.
/// Holding `Ctrl` or `Esc` ramps a symmetric timer up over 0.35s; releasing ramps it down at the same rate.
/// When Push-to-Talk uses Ctrl itself as part of its hotkey combo, only `Esc` cancels PTT so talking never self-cancels.
fn start_cancel_hotkey_watcher(
    my_gen: u64,
    tx: broadcast::Sender<serde_json::Value>,
    is_ptt: bool,
    ptt_uses_ctrl: bool,
) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
        }
        const VK_CONTROL: i32 = 0x11;
        const VK_ESCAPE: i32 = 0x1B;
        const VK_MENU: i32 = 0x12; // Alt
        const VK_SHIFT: i32 = 0x10;
        const VK_LWIN: i32 = 0x5B;
        const VK_RWIN: i32 = 0x5C;
        const POLL_MS: u64 = 25;
        const HOLD_THRESHOLD_MS: u64 = 350;

        let mut held_ms: u64 = 0;
        let mut last_emitted_ms: u64 = 0;
        // Wait up to ~65s max per utterance so this thread can never leak.
        for _ in 0..2600 {
            if !UTTERANCE_ACTIVE.load(Ordering::Relaxed)
                || UTTERANCE_CANCELLED.load(Ordering::Relaxed)
                || UTTERANCE_GEN.load(Ordering::Relaxed) != my_gen
            {
                break;
            }
            let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL) } < 0;
            let esc = unsafe { GetAsyncKeyState(VK_ESCAPE) } < 0;
            let alt = unsafe { GetAsyncKeyState(VK_MENU) } < 0;
            let shift = unsafe { GetAsyncKeyState(VK_SHIFT) } < 0;
            let win = unsafe { GetAsyncKeyState(VK_LWIN) } < 0 || unsafe { GetAsyncKeyState(VK_RWIN) } < 0;
            // If PTT hotkey itself includes Ctrl, never let talking trigger cancel!
            let ctrl_cancel = if is_ptt {
                !ptt_uses_ctrl && ctrl
            } else {
                ctrl && !alt && !shift && !win
            };
            if ctrl_cancel || esc {
                held_ms = (held_ms + POLL_MS).min(HOLD_THRESHOLD_MS);
            } else if held_ms > 0 {
                // Decay at the exact same speed when released (no instant reset).
                held_ms = held_ms.saturating_sub(POLL_MS);
            }
            if held_ms != last_emitted_ms {
                last_emitted_ms = held_ms;
                let progress = (held_ms as f32 / HOLD_THRESHOLD_MS as f32).clamp(0.0, 1.0);
                let _ = tx.send(serde_json::json!({
                    "ev": "voice_cancel_progress",
                    "progress": progress,
                    "ts": crate::sessions::now_ms()
                }));
            }
            if held_ms >= HOLD_THRESHOLD_MS {
                if UTTERANCE_GEN.load(Ordering::SeqCst) == my_gen
                    && UTTERANCE_ACTIVE.swap(false, Ordering::SeqCst)
                {
                    UTTERANCE_CANCELLED.store(true, Ordering::SeqCst);
                    UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst);
                    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                    let _ = tx.send(serde_json::json!({
                        "ev": "voice_done",
                        "accepted": false,
                        "cancelled": true,
                        "hotkey_cancelled": true,
                        "ts": crate::sessions::now_ms()
                    }));
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(POLL_MS));
        }
        if last_emitted_ms > 0 {
            let _ = tx.send(serde_json::json!({
                "ev": "voice_cancel_progress",
                "progress": 0.0,
                "ts": crate::sessions::now_ms()
            }));
        }
    });
    #[cfg(not(windows))]
    {
        let _ = (my_gen, tx, is_ptt, ptt_uses_ctrl);
    }
}

static WAKE_MODEL_BYTES: &[u8] = include_bytes!("decia.bin");
static INTENT_MODEL_BYTES: &[u8] = include_bytes!("intent/intent_model.bin");
static INTENT_CLASSIFIER: OnceLock<intent::IntentClassifier> = OnceLock::new();

fn intent_classifier() -> &'static intent::IntentClassifier {
    INTENT_CLASSIFIER.get_or_init(|| {
        intent::IntentClassifier::from_bytes(INTENT_MODEL_BYTES)
            .expect("embedded intent_model.bin must be valid")
    })
}

#[derive(Clone)]
pub struct VoiceModelSpec {
    pub id: &'static str,
    pub lang: &'static str,
    pub whisper_lang: &'static str,
    pub langs: &'static [&'static str],
    pub name: &'static str,
    pub desc: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
    pub approx_bytes: u64,
    pub downloadable: bool,
}

const TINYASR_VAD_URL: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz";
const TINYASR_VAD_FILENAME: &str = "silero_vad.onnx";

pub fn voice_model_specs() -> Vec<VoiceModelSpec> {
    vec![
        VoiceModelSpec {
            id: "tinyasr-fa",
            lang: "fa",
            whisper_lang: "fa",
            langs: &["FA", "EN"],
            name: "TinyASR Persian",
            desc: "",
            filename: "fa.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/fa.tzf.gz",
            approx_bytes: 35_815_690,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-en-fa",
            lang: "en",
            whisper_lang: "en,fa",
            langs: &["EN", "FA"],
            name: "TinyASR EN-FA",
            desc: "",
            filename: "en-fa.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-fa.tzf.gz",
            approx_bytes: 30_111_631,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-en-es-it-pt",
            lang: "en",
            whisper_lang: "en,es,it,pt",
            langs: &["EN", "ES", "IT", "PT"],
            name: "TinyASR EN-ES-IT-PT",
            desc: "",
            filename: "en-es-it-pt.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-es-it-pt.tzf.gz",
            approx_bytes: 32_201_841,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-en-ru-uk",
            lang: "en",
            whisper_lang: "en,ru,uk",
            langs: &["EN", "RU", "UK"],
            name: "TinyASR EN-RU-UK",
            desc: "",
            filename: "en-ru-uk.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-ru-uk.tzf.gz",
            approx_bytes: 33_400_935,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-en-km",
            lang: "en",
            whisper_lang: "en,km",
            langs: &["EN", "KM"],
            name: "TinyASR EN-KM",
            desc: "",
            filename: "en-km.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-km.tzf.gz",
            approx_bytes: 30_127_841,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-zh",
            lang: "zh",
            whisper_lang: "zh",
            langs: &["ZH"],
            name: "TinyASR Chinese",
            desc: "",
            filename: "zh.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/zh.tzf.gz",
            approx_bytes: 37_248_428,
            downloadable: true,
        },
        VoiceModelSpec {
            id: "tinyasr-fr-de",
            lang: "fr",
            whisper_lang: "fr,de",
            langs: &["FR", "DE"],
            name: "TinyASR FR-DE",
            desc: "",
            filename: "fr-de.tzf",
            url: "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/fr-de.tzf.gz",
            approx_bytes: 32_274_593,
            downloadable: true,
        },
    ]
}

fn find_spec(model_id: &str) -> Option<VoiceModelSpec> {
    let id = model_id.trim();
    voice_model_specs().into_iter().find(|m| m.id == id)
}

fn voice_models_dir() -> PathBuf {
    crate::storage::data_dir().join("models").join("voice")
}

fn model_path_for(spec: &VoiceModelSpec) -> PathBuf {
    voice_models_dir().join(spec.filename)
}

fn part_path_for(spec: &VoiceModelSpec) -> PathBuf {
    voice_models_dir().join(format!("{}.part", spec.filename))
}

fn vad_path() -> PathBuf {
    voice_models_dir().join(TINYASR_VAD_FILENAME)
}

fn is_vad_installed() -> bool {
    fs::metadata(vad_path()).map(|m| m.len() > 100_000).unwrap_or(false)
}

fn is_installed(spec: &VoiceModelSpec) -> bool {
    if !spec.downloadable || spec.filename.is_empty() {
        return false;
    }
    let p = model_path_for(spec);
    fs::metadata(&p).map(|m| m.len() > 1_000_000).unwrap_or(false) && is_vad_installed()
}

fn local_bytes(spec: &VoiceModelSpec) -> u64 {
    if !spec.downloadable || spec.filename.is_empty() {
        return 0;
    }
    fs::metadata(model_path_for(spec))
        .map(|m| m.len())
        .or_else(|_| fs::metadata(part_path_for(spec)).map(|m| m.len()))
        .unwrap_or(0)
}

fn part_bytes(spec: &VoiceModelSpec) -> u64 {
    if !spec.downloadable || spec.filename.is_empty() {
        return 0;
    }
    fs::metadata(part_path_for(spec)).map(|m| m.len()).unwrap_or(0)
}

#[derive(Clone, Serialize)]
pub struct VoiceModelOption {
    pub id: String,
    pub lang: String,
    pub langs: Vec<String>,
    pub name: String,
    pub desc: String,
    pub size_mb: String,
    pub placeholder: bool,
    pub downloadable: bool,
    pub installed: bool,
    pub local_bytes: u64,
    pub remote_bytes: u64,
    pub probed: bool,
    pub available: bool,
}

#[derive(Clone, Serialize)]
pub struct VoiceStatusPayload {
    pub enabled: bool,
    pub listening: bool,
    pub device: Option<String>,
    pub error: Option<String>,
    pub model_id: String,
    pub activation_mode: String, // "wake" | "ptt"
    pub ptt_hotkey: String,
    pub active_download_model: Option<String>,
    pub installed: bool,
    pub downloading: bool,
    pub paused: bool,
    pub has_partial: bool,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub progress_pct: f32,
    pub online_available: bool,
    pub online_label: Option<String>,
    pub models: Vec<VoiceModelOption>,
}

#[derive(Deserialize)]
pub struct VoiceToggleReq {
    pub enabled: bool,
    pub model_id: Option<String>,
}

#[derive(Deserialize)]
pub struct VoiceActivationReq {
    pub mode: String,
    pub hotkey: Option<String>,
}

#[derive(Deserialize)]
pub struct VoiceDownloadStartReq {
    pub model_id: String,
}

#[derive(Deserialize)]
pub struct VoiceDownloadResumeReq {
    pub model_id: Option<String>,
}

#[derive(Default)]
struct VoiceDownloadRuntime {
    active_download_model: Option<String>,
    downloading: bool,
    paused: bool,
    downloaded_bytes: u64,
    total_bytes: u64,
    error: Option<String>,
    pause_flag: Option<Arc<AtomicBool>>,
    cancel_flag: Option<Arc<AtomicBool>>,
    probed_sizes: HashMap<String, Option<u64>>,
}

static DL_RUNTIME: OnceLock<Arc<Mutex<VoiceDownloadRuntime>>> = OnceLock::new();

fn dl_runtime() -> &'static Arc<Mutex<VoiceDownloadRuntime>> {
    DL_RUNTIME.get_or_init(|| Arc::new(Mutex::new(VoiceDownloadRuntime::default())))
}

struct KwsWorkerHandle {
    stop: Arc<AtomicBool>,
    device: Option<String>,
    error: Option<String>,
}

struct VoiceManager {
    worker: Option<KwsWorkerHandle>,
    tx: broadcast::Sender<serde_json::Value>,
}

static MANAGER: OnceLock<Mutex<VoiceManager>> = OnceLock::new();

fn manager() -> &'static Mutex<VoiceManager> {
    MANAGER.get_or_init(|| {
        let (tx, _) = broadcast::channel(32);
        Mutex::new(VoiceManager { worker: None, tx })
    })
}

pub fn voice_event_tx() -> broadcast::Sender<serde_json::Value> {
    manager().lock().unwrap().tx.clone()
}

fn char_bigrams(s: &str) -> Vec<(char, char)> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 {
        return vec![];
    }
    chars.windows(2).map(|w| (w[0], w[1])).collect()
}

fn fuzzy_sim(a: &str, b: &str) -> f32 {
    let a = a.trim().to_lowercase();
    let b = b.trim().to_lowercase();
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    if a.contains(&b) || b.contains(&a) {
        let min_l = a.chars().count().min(b.chars().count()) as f32;
        let max_l = a.chars().count().max(b.chars().count()).max(1) as f32;
        return (0.65 + 0.35 * (min_l / max_l)).min(0.98);
    }
    let ba = char_bigrams(&a);
    let bb = char_bigrams(&b);
    if ba.is_empty() || bb.is_empty() {
        return 0.0;
    }
    let mut hits = 0usize;
    let mut used = vec![false; bb.len()];
    for g in &ba {
        if let Some(pos) = bb.iter().enumerate().position(|(i, h)| !used[i] && h == g) {
            used[pos] = true;
            hits += 1;
        }
    }
    (2.0 * hits as f32) / ((ba.len() + bb.len()) as f32)
}

#[derive(Debug)]
enum VoiceRouteOutcome {
    Discard,
    Compose {
        text: String,
        target_session_id: Option<String>,
    },
    SwitchSession {
        target_session_id: String,
    },
    NewSession,
    StopWorking,
    OpenTab {
        tab: &'static str,
    },
}

fn is_pure_switch_verb(rem: &str) -> bool {
    let r = rem.trim().to_lowercase();
    if r.is_empty() {
        return true;
    }
    let verbs = [
        "open", "switch", "go", "show", "select", "load", "باز کن", "بازش کن", "برو", "برو به",
        "سوییچ کن", "سوئیچ کن", "نمایش بده", "بیار", "بیا", "انتخاب کن",
    ];
    verbs.iter().any(|v| r == *v || (r.split_whitespace().count() <= 2 && r.contains(v)))
}

fn heuristic_validate_and_route(
    transcript: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> VoiceRouteOutcome {
    let clean = transcript.trim();
    let letter_count = clean.chars().filter(|c| c.is_alphabetic()).count();
    if letter_count < 3 {
        return VoiceRouteOutcome::Discard;
    }
    let words: Vec<&str> = clean
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | '،' | '؛' | ':'))
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() || (words.len() == 1 && letter_count < 4) {
        return VoiceRouteOutcome::Discard;
    }

    let lower = clean.to_lowercase();

    // Stop working intent
    let stop_kws = [
        "stop working", "cancel working", "abort", "توقف", "متوقف کن", "استاپ", "قطع کن", "کنسل کن",
    ];
    if words.len() <= 6 && stop_kws.iter().any(|k| lower.contains(k)) {
        return VoiceRouteOutcome::StopWorking;
    }

    // New session intent
    let new_sess_kws = [
        "new session", "create session", "create a new session", "new chat",
        "سشن جدید", "گفتگوی جدید", "چت جدید", "یه سشن جدید", "یک سشن جدید",
    ];
    if words.len() <= 7 && new_sess_kws.iter().any(|k| lower.contains(k)) {
        return VoiceRouteOutcome::NewSession;
    }

    // Open tab / settings-tab intent
    let has_open_verb = [
        "open", "show", "go to", "باز کن", "نشون بده", "نشان بده", "برو به", "بیار",
    ]
    .iter()
    .any(|v| lower.contains(v));
    if words.len() <= 7 && has_open_verb {
        if lower.contains("appearance") || lower.contains("theme") || lower.contains("ظاهر") || lower.contains("تم") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:appearance" };
        }
        if lower.contains("notification") || lower.contains("اعلان") || lower.contains("نوتیف") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:notifications" };
        }
        if lower.contains("provider") || lower.contains("پروایدر") || lower.contains("مدل ها") || lower.contains("مدل‌ها") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:providers" };
        }
        if lower.contains("feature") || lower.contains("ویژگی") || lower.contains("فیچر") || lower.contains("قابلیت") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:features" };
        }
        if lower.contains("skill") || lower.contains("اسکیل") || lower.contains("مهارت") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:skills" };
        }
        if lower.contains("mcp") || lower.contains("ام سی پی") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:mcp" };
        }
        if lower.contains("network") || lower.contains("proxy") || lower.contains("شبکه") || lower.contains("پروکسی") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:network" };
        }
        if lower.contains("platform") || lower.contains("پلتفرم") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:platform" };
        }
        if lower.contains("update") || lower.contains("آپدیت") || lower.contains("بروزرسانی") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:updates" };
        }
        if lower.contains("general") || lower.contains("عمومی") || lower.contains("جنرال") {
            return VoiceRouteOutcome::OpenTab { tab: "settings:general" };
        }
        if lower.contains("setting") || lower.contains("تنظیمات") {
            return VoiceRouteOutcome::OpenTab { tab: "settings" };
        }
        if lower.contains("project") || lower.contains("مدیریت پروژه") || lower.contains("پروژه") {
            return VoiceRouteOutcome::OpenTab { tab: "projects" };
        }
        if lower.contains("automation") || lower.contains("loop") || lower.contains("اتوماسیون") || lower.contains("حلقه") {
            return VoiceRouteOutcome::OpenTab { tab: "automations" };
        }
        if lower.contains("terminal") || lower.contains("ترمینال") {
            return VoiceRouteOutcome::OpenTab { tab: "terminal" };
        }
        if lower.contains("browser") || lower.contains("مرورگر") || lower.contains("بروزر") {
            return VoiceRouteOutcome::OpenTab { tab: "browser" };
        }
        if lower.contains("context") || lower.contains("کانتکست") {
            return VoiceRouteOutcome::OpenTab { tab: "context" };
        }
    }

    let session_kw = [
        "session", "seshan", "sashan", "sechan", "seshun", "chat", "tab", "thread",
        "سشن", "سیشن", "چت", "گفتگو", "تب", "پنجره",
    ];
    let mut target_phrase = String::new();
    for kw in session_kw {
        if let Some(idx) = lower.find(kw) {
            let after = clean[idx + kw.len()..].trim();
            let take_words: String = after
                .split_whitespace()
                .take(4)
                .collect::<Vec<_>>()
                .join(" ");
            if !take_words.is_empty() {
                target_phrase = take_words;
                break;
            }
            let before = clean[..idx].trim();
            let prev_words: Vec<&str> = before.split_whitespace().collect();
            let start = prev_words.len().saturating_sub(3);
            target_phrase = prev_words[start..].join(" ");
            if !target_phrase.is_empty() {
                break;
            }
        }
    }
    if target_phrase.is_empty() {
        return VoiceRouteOutcome::Compose {
            text: clean.to_string(),
            target_session_id: None,
        };
    }

    let mut best_match: Option<(String, String)> = None;
    let mut best_score = 0.42f32;
    for s in sessions {
        let sc = fuzzy_sim(&target_phrase, &s.name);
        if sc > best_score {
            best_score = sc;
            best_match = Some((s.id.clone(), s.name.clone()));
        }
    }
    if let Some((sid, sname)) = best_match {
        let stripped = strip_session_prefix(clean, &sname);
        if is_pure_switch_verb(&stripped) {
            return VoiceRouteOutcome::SwitchSession { target_session_id: sid };
        }
        return VoiceRouteOutcome::Compose {
            text: stripped,
            target_session_id: Some(sid),
        };
    }

    VoiceRouteOutcome::Compose {
        text: clean.to_string(),
        target_session_id: None,
    }
}

fn trim_leading_connectors(s: &str) -> String {
    let mut cur = s.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, ':' | ',' | '،' | '؛' | '-' | '.' | '!' | '?')
    });
    for pfx in ["رو ", "را ", "که ", "please ", "to "] {
        if let Some(rest) = cur.strip_prefix(pfx) {
            cur = rest.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, ':' | ',' | '،' | '؛' | '-' | '.')
            });
        }
    }
    cur.trim().to_string()
}

fn strip_session_prefix(transcript: &str, session_name: &str) -> String {
    let t = transcript.trim();
    let sn = session_name.trim();
    if t.is_empty() || sn.is_empty() {
        return t.to_string();
    }
    let lower_t = t.to_lowercase();
    let lower_sn = sn.to_lowercase();
    if let Some(pos) = lower_t.find(&lower_sn) {
        let after = &t[pos + lower_sn.len()..];
        let cleaned = trim_leading_connectors(after);
        if !cleaned.is_empty() {
            return cleaned;
        }
    }
    let session_kw = [
        "session", "seshan", "sashan", "sechan", "seshun", "chat", "tab", "thread",
        "سشن", "سیشن", "چت", "گفتگو", "تب", "پنجره",
    ];
    let sn_words = sn.split_whitespace().count().clamp(1, 3);
    for kw in session_kw {
        if let Some(idx) = lower_t.find(kw) {
            let after_kw = t[idx + kw.len()..].trim();
            let mut rest_words = after_kw.split_whitespace();
            for _ in 0..sn_words {
                let _ = rest_words.next();
            }
            let remaining: Vec<&str> = rest_words.collect();
            let cleaned = trim_leading_connectors(&remaining.join(" "));
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    t.to_string()
}

fn normalize_for_match(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        // Strip ZWNJ and Arabic diacritics
        if matches!(ch, '\u{200c}' | '\u{200d}' | '\u{064B}'..='\u{065F}' | '\u{0670}') {
            continue;
        }
        let mapped = match ch {
            'ي' | 'ى' | 'ئ' | 'ے' => 'ی',
            'ك' => 'ک',
            'ة' | 'ۀ' => 'ه',
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ؤ' => 'و',
            c if c.is_ascii_alphabetic() => c.to_ascii_lowercase(),
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn phonetic_skeleton(s: &str) -> String {
    let norm = normalize_for_match(s);
    let mut raw = String::with_capacity(norm.len());
    let chars: Vec<char> = norm.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match (c, next) {
            ('c', Some('h')) => { raw.push_str("ch"); i += 2; continue; }
            ('s', Some('h')) => { raw.push_str("sh"); i += 2; continue; }
            ('p', Some('h')) => { raw.push('f'); i += 2; continue; }
            ('k', Some('h')) => { raw.push_str("kh"); i += 2; continue; }
            ('g', Some('h')) => { raw.push_str("gh"); i += 2; continue; }
            ('z', Some('h')) => { raw.push_str("zh"); i += 2; continue; }
            ('t', Some('h')) => { raw.push('t'); i += 2; continue; }
            _ => {}
        }
        match c {
            ' ' => {}
            // Persian -> Latin phonetic skeleton
            'ا' | 'ع' => if raw.is_empty() { raw.push('a'); },
            'ب' => raw.push('b'),
            'پ' => raw.push('p'),
            'ت' | 'ط' => raw.push('t'),
            'ث' | 'س' | 'ص' => raw.push('s'),
            'ج' => raw.push('j'),
            'چ' => raw.push_str("ch"),
            'ح' | 'ه' => raw.push('h'),
            'خ' => raw.push_str("kh"),
            'د' => raw.push('d'),
            'ذ' | 'ز' | 'ض' | 'ظ' => raw.push('z'),
            'ر' => raw.push('r'),
            'ژ' => raw.push_str("zh"),
            'ش' => raw.push_str("sh"),
            'غ' | 'ق' => raw.push_str("gh"),
            'ف' => raw.push('f'),
            'ک' => raw.push('k'),
            'گ' => raw.push('g'),
            'ل' => raw.push('l'),
            'م' => raw.push('m'),
            'ن' => raw.push('n'),
            'و' => raw.push('v'),
            'ی' => raw.push('y'),
            // Cyrillic (Russian) -> Latin phonetic skeleton
            'а' | 'о' | 'у' | 'ы' | 'э' | 'и' | 'е' => if raw.is_empty() { raw.push('a'); },
            'б' => raw.push('b'),
            'в' => raw.push('v'),
            'г' => raw.push('g'),
            'д' => raw.push('d'),
            'ж' => raw.push_str("zh"),
            'з' => raw.push('z'),
            'й' | 'я' | 'ю' | 'ё' => raw.push('y'),
            'к' => raw.push('k'),
            'л' => raw.push('l'),
            'м' => raw.push('m'),
            'н' => raw.push('n'),
            'п' => raw.push('p'),
            'р' => raw.push('r'),
            'с' => raw.push('s'),
            'т' => raw.push('t'),
            'ф' => raw.push('f'),
            'х' => raw.push_str("kh"),
            'ц' => raw.push_str("ts"),
            'ч' => raw.push_str("ch"),
            'ш' | 'щ' => raw.push_str("sh"),
            'ъ' | 'ь' => {}
            // Common accented Latin -> ASCII phonetic base
            'á' | 'à' | 'â' | 'ä' | 'ã' => if raw.is_empty() { raw.push('a'); },
            'é' | 'è' | 'ê' | 'ë' | 'í' | 'ì' | 'î' | 'ï' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ú' | 'ù' | 'û' | 'ü' => {}
            'ñ' => raw.push('n'),
            'ç' => raw.push('s'),
            'ß' => raw.push('s'),
            // English -> skeleton (drop interior vowels, normalize c/q/w)
            'a' => if raw.is_empty() { raw.push('a'); },
            'e' | 'i' | 'o' | 'u' => {}
            'c' => {
                if matches!(next, Some('e' | 'i' | 'y')) { raw.push('s'); } else { raw.push('k'); }
            }
            'q' => raw.push('k'),
            'w' => raw.push('v'),
            c if c.is_ascii_alphanumeric() => raw.push(c),
            _ => {}
        }
        i += 1;
    }
    raw
}

fn session_match_score(query: &str, session_name: &str) -> f32 {
    let nq = normalize_for_match(query);
    let ns = normalize_for_match(session_name);
    if nq.is_empty() || ns.is_empty() {
        return 0.0;
    }
    let direct = fuzzy_sim(&nq, &ns);
    let sq = phonetic_skeleton(&nq);
    let ss = phonetic_skeleton(&ns);
    let skel = if sq.len() >= 2 && ss.len() >= 2 {
        fuzzy_sim(&sq, &ss) * 0.95
    } else {
        0.0
    };
    direct.max(skel)
}

fn match_session_by_name(
    query: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> Option<(String, String, f32)> {
    let mut best_match: Option<(String, String, f32)> = None;
    let mut best_score = 0.42f32;
    for s in sessions {
        let sc = session_match_score(query, &s.name);
        if sc > best_score {
            best_score = sc;
            best_match = Some((s.id.clone(), s.name.clone(), sc));
        }
    }
    best_match
}

fn is_voice_stop_word(w: &str) -> bool {
    matches!(
        w,
        "session" | "sessions" | "chat" | "tab" | "thread" | "open" | "switch" | "go" | "to" | "tell"
            | "ask" | "send" | "in" | "on" | "the" | "a" | "an" | "please"
            | "سشن" | "سیشن" | "ساشن" | "سشنها" | "سیشنها" | "سشینها" | "چت" | "گفتگو" | "نشست" | "تب"
            | "به" | "برو" | "باز" | "کن" | "بگو" | "بفرست" | "بنویس" | "بیار"
            | "رو" | "را" | "توی" | "تو" | "در" | "لطفا" | "که" | "این" | "اون"
            | "ها" | "های" | "ک"
    )
}

/// True when a session-name slot extracted from a voice transcript looks like a real
/// name rather than a stray filler token (e.g. "ها" / "تب" from a garbled decode).
fn slot_name_plausible(name: &str) -> bool {
    let norm = normalize_for_match(name);
    if norm.is_empty() {
        return false;
    }
    let toks: Vec<&str> = norm.split_whitespace().collect();
    if toks.is_empty() || toks.iter().all(|t| is_voice_stop_word(t)) {
        return false;
    }
    let letters = norm.chars().filter(|c| !c.is_whitespace()).count();
    letters >= 3 || toks.len() >= 2
}

fn match_session_from_transcript(
    clean: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> Option<(String, String, f32)> {
    let norm_clean = normalize_for_match(clean);
    let skel_clean = phonetic_skeleton(&norm_clean);

    // 1. Direct normalized or phonetic substring match (prefer longest session name)
    let mut direct_best: Option<(String, String, f32, usize)> = None;
    for s in sessions {
        let ns = normalize_for_match(&s.name);
        if ns.chars().count() >= 2 && norm_clean.contains(&ns) {
            let len = ns.chars().count();
            if direct_best.as_ref().map_or(true, |b| len > b.3) {
                direct_best = Some((s.id.clone(), s.name.clone(), 0.96, len));
            }
            continue;
        }
        let ss = phonetic_skeleton(&ns);
        if ss.len() >= 3 && skel_clean.contains(&ss) {
            let len = ss.len();
            if direct_best.as_ref().map_or(true, |b| len > b.3) {
                direct_best = Some((s.id.clone(), s.name.clone(), 0.88, len));
            }
        }
    }
    if let Some((id, name, sc, _)) = direct_best {
        return Some((id, name, sc));
    }

    // 2. Sliding 1..=4 word n-gram fuzzy match over non-stopword spans
    let words: Vec<&str> = norm_clean.split_whitespace().collect();
    let mut best: Option<(String, String, f32)> = None;
    let mut best_sc = 0.58f32;
    for i in 0..words.len() {
        if is_voice_stop_word(words[i]) {
            continue;
        }
        for len in 1..=4.min(words.len() - i) {
            if is_voice_stop_word(words[i + len - 1]) {
                continue;
            }
            let ngram = words[i..i + len].join(" ");
            // Ignore tiny fragments ("ها", "ک"): they are filler tokens, not names.
            if normalize_for_match(&ngram).chars().filter(|c| !c.is_whitespace()).count() < 3 {
                continue;
            }
            if let Some((id, name, sc)) = match_session_by_name(&ngram, sessions) {
                if sc > best_sc {
                    best_sc = sc;
                    best = Some((id, name, sc));
                }
            }
        }
    }
    best
}

/// Uses the configured Decision engine(s) solely to resolve which active session
/// the user named in a `SwitchSession` or `SendToSession` utterance.
/// Returns `Err(())` when no decision engine is active/enabled or all engines failed,
/// signaling the caller to fall back to the local fuzzy/phonetic matcher.
async fn resolve_session_with_decision_engine(
    transcript: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> Result<Option<(String, String)>, ()> {
    if sessions.is_empty() {
        return Ok(None);
    }
    let settings = crate::storage::read_settings();
    let engines = crate::providers::find_active_decision_engines(&settings);
    if engines.is_empty() {
        return Err(());
    }

    let capped: Vec<&crate::sessions::SessionMeta> = sessions.iter().take(12).collect();
    let mut sess_list = String::new();
    let mut s_criteria = serde_json::Map::new();
    s_criteria.insert(
        "NONE".to_string(),
        serde_json::json!("No matching session in the list"),
    );
    for (idx, s) in capped.iter().enumerate() {
        let key = format!("S{}", idx + 1);
        sess_list.push_str(&format!("- {}: \"{}\"\n", key, s.name));
        s_criteria.insert(key, serde_json::json!(format!("Session named \"{}\"", s.name)));
    }

    let state = serde_json::json!({
        "content": format!(
            "Voice STT transcript (may contain phonetic or cross-script spelling of a session name):\n\"{}\"\n\nActive sessions:\n{}",
            transcript.trim(),
            sess_list
        )
    });
    let questions = serde_json::json!({
        "q_session": {
            "type": "choice",
            "instructions": "Pick the session key (S1..SN) that best matches the session name mentioned by the user, or NONE if none matches.",
            "criteria": serde_json::Value::Object(s_criteria)
        }
    });

    let client = crate::storage::create_http_client();
    for eng in &engines {
        if let Ok(resp) = crate::decision::decide_once_with_timeout(&client, eng, &state, &questions, 5, Some(1)).await {
            if let Some(choice) = resp
                .get("answers")
                .and_then(|a| a.get("q_session"))
                .and_then(|v| v.get("choice"))
                .and_then(|c| c.as_str())
            {
                if choice.eq_ignore_ascii_case("NONE") {
                    return Ok(None);
                }
                if let Some(s) = choice
                    .strip_prefix('S')
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|n| if n >= 1 && n <= capped.len() { Some(capped[n - 1]) } else { None })
                {
                    return Ok(Some((s.id.clone(), s.name.clone())));
                }
            }
        }
    }

    Err(())
}

/// Predicts the voice intent over the raw transcript and any repetition-collapsed
/// variants produced by `stt::repetition_candidates`, returning the text and prediction
/// of the highest-scoring candidate (preferring threshold-cleared intents over the
/// COMPOSE_CURRENT fallback, then
/// higher confidence). This makes STT repetition loops harmless and picks the correct
/// phrase rotation when the decode window started mid-utterance.
fn is_boundary_noise_word(w: &str) -> bool {
    matches!(
        w,
        "tell" | "ask" | "send" | "to" | "the" | "a" | "an" | "in" | "on" | "of" | "and" | "for"
            | "please" | "session" | "sessions" | "chat" | "tab" | "open" | "switch" | "go"
            | "به" | "برو" | "بگو" | "بفرست" | "بنویس" | "را" | "رو" | "که" | "سشن" | "سیشن"
            | "سشنها" | "تب" | "چت" | "لطفا" | "در" | "تو" | "توی"
    )
}

/// Words that should never appear inside a cleaned payload message: they signal that
/// the rotation cut through the session-name / directive part of the utterance.
fn is_payload_break_word(w: &str) -> bool {
    matches!(
        w,
        "tell" | "ask" | "send" | "session" | "sessions" | "chat" | "tab" | "open" | "switch"
            | "go" | "سشن" | "سیشن" | "سشنها" | "بگو" | "بفرست" | "بنویس" | "برو"
    )
}

/// Rates how clean a candidate's session routing extraction is (higher is better).
/// A cyclic rotation of a repeated SEND/SWITCH phrase can still classify with high
/// confidence but cut the session name or payload mid-way, so candidates that yield a
/// clean name and a complete payload win over the raw repeated text and other rotations.
fn voice_candidate_quality(
    lang: &str,
    text: &str,
    pred: &intent::IntentPrediction,
) -> (u8, u8, usize) {
    let _ = lang;
    let name_clean = |name: &str| -> u8 {
        if !slot_name_plausible(name) {
            return 0;
        }
        let toks: Vec<&str> = name.split_whitespace().collect();
        let edge_noise = toks
            .first()
            .map_or(false, |t| is_boundary_noise_word(t))
            || toks.last().map_or(false, |t| is_boundary_noise_word(t));
        if edge_noise { 0 } else { 1 }
    };
    match pred.intent {
        intent::Intent::SendToSession => {
            let name_ok = pred
                .session_name
                .as_ref()
                .map_or(0, |s| name_clean(&s.name));
            let (msg_ok, msg_len) = match pred.session_message.as_ref() {
                Some(m) if !m.text.trim().is_empty() => {
                    let reaches_end = text
                        .chars()
                        .skip(m.end)
                        .all(|c| !c.is_alphanumeric());
                    let toks: Vec<&str> = m.text.split_whitespace().collect();
                    let tail_noise = toks
                        .last()
                        .map_or(true, |t| is_boundary_noise_word(t));
                    let name_toks: Vec<String> = pred
                        .session_name
                        .as_ref()
                        .map(|s| {
                            s.name
                                .split_whitespace()
                                .map(|t| t.to_lowercase())
                                .collect()
                        })
                        .unwrap_or_default();
                    let polluted = toks.iter().any(|t| {
                        let lt = t.to_lowercase();
                        is_payload_break_word(&lt) || name_toks.iter().any(|n| n == &lt)
                    });
                    ((reaches_end && !tail_noise && !polluted) as u8, toks.len())
                }
                _ => (0, 0),
            };
            (name_ok, msg_ok, msg_len)
        }
        intent::Intent::SwitchSession => {
            let name_ok = pred
                .session_name
                .as_ref()
                .map_or(0, |s| name_clean(&s.name));
            (name_ok, 0, 0)
        }
        _ => (1, 0, 0),
    }
}

fn predict_best_voice_candidate(
    lang: &str,
    transcript: &str,
) -> (String, intent::IntentPrediction) {
    let clf = intent_classifier();
    let threshold = crate::storage::read_settings().voice_intent_threshold();
    let trimmed = transcript.trim().to_string();
    let candidates = stt::repetition_candidates(&trimmed);
    let orig_pred = clf.predict_with_threshold(lang, &trimmed, threshold);
    if candidates.len() <= 1 {
        return (trimmed, orig_pred);
    }
    // Collapsed rotations come first (in rotation order), the raw repeated text last:
    // exact ties therefore keep the collapsed phrase and prefer the earliest rotation.
    let mut evals: Vec<(String, intent::IntentPrediction)> = Vec::new();
    for cand in candidates.into_iter().skip(1) {
        let pred = clf.predict_with_threshold(lang, &cand, threshold);
        evals.push((cand, pred));
    }
    evals.push((trimmed.clone(), orig_pred));
    // Winning intent: the intent of the most confident candidate, preferring predictions
    // that cleared the confidence threshold over COMPOSE_CURRENT fallbacks.
    let mut win: Option<intent::Intent> = None;
    let mut win_key: Option<(bool, f32, f32)> = None;
    for (_, p) in &evals {
        let k = (
            !p.fallback_triggered,
            p.confidence,
            p.raw_confidence,
        );
        if win_key.map_or(true, |bk| {
            k.partial_cmp(&bk) == Some(std::cmp::Ordering::Greater)
        }) {
            win_key = Some(k);
            win = Some(p.intent);
        }
    }
    let win = match win {
        Some(w) => w,
        None => return (trimmed, evals.pop().unwrap().1),
    };
    // Among candidates for the winning intent prefer a clean extraction, then the highest
    // confidence; ties keep the earlier (collapsed / earliest rotation) candidate.
    let mut best_idx: Option<usize> = None;
    let mut best_key: Option<(u8, u8, usize, f32, f32)> = None;
    for (i, (text, pred)) in evals.iter().enumerate() {
        if pred.intent != win {
            continue;
        }
        let q = voice_candidate_quality(lang, text, pred);
        let key = (q.0, q.1, q.2, pred.confidence, pred.raw_confidence);
        if best_key.map_or(true, |bk| {
            key.partial_cmp(&bk) == Some(std::cmp::Ordering::Greater)
        }) {
            best_key = Some(key);
            best_idx = Some(i);
        }
    }
    match best_idx {
        Some(i) => (evals[i].0.clone(), evals[i].1.clone()),
        None => (trimmed, evals.pop().unwrap().1),
    }
}

/// Checks whether a transcribed voice message intended for a session (`SendToSession` or
/// `ComposeCurrent`) is a real, intentional user message rather than accidental recording,
/// background speech, or garbled noise.
///
/// 1) If a Decision engine is active, asks it with a strict 5s timeout (single attempt).
/// 2) If no Decision engine is active or it times out / fails, falls back to an ultra-light,
///    cache-independent call to the active LLM with exactly one yes/no tool.
///
/// Returns `(allowed_to_send, source)` where `source` is `"decision"`, `"llm"`, or `"none"`.
async fn verify_voice_compose_not_accidental(text: &str, target_session_id: Option<&str>) -> (bool, &'static str) {
    let clean = text.trim();
    if clean.is_empty() {
        return (false, "local");
    }

    let settings = crate::storage::read_settings();
    let client = reqwest::Client::new();
    let target_label = if target_session_id.is_some() {
        "named session"
    } else {
        "current session"
    };

    // Stage 1: Decision model (strict 5-second timeout, no slow retry loop).
    let engines = crate::providers::find_active_decision_engines(&settings);
    if !engines.is_empty() {
        let state = serde_json::json!({
            "content": clean,
            "destination": target_label
        });
        let questions = serde_json::json!({
            "is_intentional": {
                "type": "choice",
                "instructions": "Was this voice-transcribed message intentionally spoken by the user as a real message/command/question to send to an AI chat session, rather than accidental recording, background chatter, filler words, coughing, or meaningless STT noise?",
                "choices": {
                    "YES": "Intentional, coherent user request, question, instruction, or reply meant for the assistant",
                    "NO": "Accidental trigger, background speech, random fragment, mic test, or unrecognizable noise"
                }
            }
        });
        for eng in &engines {
            if let Ok(resp) = crate::decision::decide_once_with_timeout(&client, eng, &state, &questions, 5, Some(1)).await {
                let choice = resp
                    .pointer("/answers/is_intentional/choice")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_uppercase();
                if choice == "YES" {
                    return (true, "decision");
                }
                if choice == "NO" {
                    return (false, "decision");
                }
            }
        }
    }

    // Stage 2: Ultra-light, cache-independent single-tool LLM fallback.
    if let Some((_pid, url, auth, model)) = crate::providers::find_active_llm(&settings) {
        let tool = serde_json::json!({
            "type": "function",
            "function": {
                "name": "voice_send_decision",
                "description": "Report whether the transcribed voice message was intentionally spoken to be sent to the assistant session (true) or accidentally recorded / noise / unrelated fragment (false).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "should_send": {
                            "type": "boolean",
                            "description": "true if intentional message/command to send, false if accidental/noise/filler"
                        }
                    },
                    "required": ["should_send"]
                }
            }
        });
        let body = serde_json::json!({
            "model": model,
            "messages": [
                {
                    "role": "system",
                    "content": "You are a voice-activation filter. Call `voice_send_decision` with should_send=true ONLY if the user clearly intended to send a message/command/question to the AI assistant. Set should_send=false for accidental recordings, background chatter, filler words, or garbled STT noise."
                },
                {
                    "role": "user",
                    "content": format!("Destination: {}\nTranscript: {}", target_label, clean)
                }
            ],
            "tools": [tool],
            "tool_choice": "auto",
            "temperature": 0.0,
            "max_tokens": 64,
            "stream": false
        });
        let fut = client
            .post(&url)
            .header("Authorization", auth)
            .header("Content-Type", "application/json")
            .header("HTTP-Referer", "https://decia-agent.app")
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia")
            .json(&body)
            .send();

        if let Ok(Ok(resp)) = tokio::time::timeout(std::time::Duration::from_secs(12), fut).await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let msg = val.pointer("/choices/0/message");
                    if let Some(tcs) = msg.and_then(|m| m.get("tool_calls")).and_then(|v| v.as_array()) {
                        for tc in tcs {
                            let name = tc.pointer("/function/name").and_then(|v| v.as_str()).unwrap_or("");
                            if name == "voice_send_decision" {
                                let args_raw = tc.pointer("/function/arguments").and_then(|v| v.as_str()).unwrap_or("{}");
                                if let Ok(args_val) = serde_json::from_str::<serde_json::Value>(args_raw) {
                                    if let Some(b) = args_val.get("should_send").and_then(|v| v.as_bool()) {
                                        return (b, "llm");
                                    }
                                }
                            }
                        }
                    }
                    // Fallback if a model answered in plain text instead of invoking the single tool
                    if let Some(txt) = msg.and_then(|m| m.get("content")).and_then(|v| v.as_str()) {
                        let up = txt.trim().to_uppercase();
                        if up.contains("FALSE") || up == "NO" || up.starts_with("NO ") {
                            return (false, "llm");
                        }
                        if up.contains("TRUE") || up == "YES" || up.starts_with("YES ") {
                            return (true, "llm");
                        }
                    }
                }
            }
        }
    }

    // Fail-open when neither Decision nor LLM is available so legitimate voice usage is not blocked.
    (true, "none")
}

/// Classifies the STT transcript locally using the embedded `intent_model.bin` (AICL v1).
/// For `SwitchSession` and `SendToSession`, uses the Decision engine solely for session-name
/// resolution when available, falling back to local fuzzy/phonetic matching on unavailability or error.
fn is_instant_command_intent(pred: &intent::IntentPrediction) -> bool {
    !pred.fallback_triggered
        && pred.raw_confidence >= 0.85
        && !matches!(
            pred.intent,
            intent::Intent::ComposeCurrent
                | intent::Intent::SendToSession
                | intent::Intent::SwitchSession
        )
}

/// Lightweight cache of active `(session_id -> normalized_name, raw_name)` synchronized
/// against the live session index on every lookup so renames/deletes immediately invalidate old names.
fn sync_and_match_session_cache(
    query: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> Option<(String, String)> {
    static CACHE: OnceLock<std::sync::Mutex<std::collections::HashMap<String, (String, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut map = cache.lock().ok()?;

    // Prune deleted/archived sessions and overwrite renamed sessions immediately.
    let live_ids: std::collections::HashSet<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
    map.retain(|id, _| live_ids.contains(id.as_str()));
    for s in sessions {
        let norm = normalize_for_match(&s.name);
        match map.get(&s.id) {
            Some((old_norm, _)) if old_norm == &norm => {}
            _ => {
                map.insert(s.id.clone(), (norm, s.name.clone()));
            }
        }
    }

    let nq = normalize_for_match(query);
    if nq.chars().count() < 2 {
        return None;
    }
    let sq = phonetic_skeleton(&nq);
    // Exact normalized match wins immediately (<1ms, offline, zero Decision Engine call).
    for (id, (ns, raw_name)) in map.iter() {
        if !ns.is_empty() && nq == *ns {
            return Some((id.clone(), raw_name.clone()));
        }
    }
    // Strong phonetic skeleton match (e.g. Persian/Russian/Latin equivalent of the exact name).
    if sq.len() >= 3 {
        for (id, (ns, raw_name)) in map.iter() {
            let ss = phonetic_skeleton(ns);
            if ss.len() >= 3 && ss == sq {
                return Some((id.clone(), raw_name.clone()));
            }
        }
    }
    None
}

async fn classify_voice_intent(
    lang: &str,
    transcript: &str,
    _debug_tx: &broadcast::Sender<serde_json::Value>,
    precomputed: Option<(String, intent::IntentPrediction)>,
) -> VoiceRouteOutcome {
    let raw_clean = transcript.trim();
    if raw_clean.is_empty() {
        return VoiceRouteOutcome::Discard;
    }

    let mut sessions: Vec<_> = crate::sessions::sessions_read_index()
        .into_iter()
        .filter(|s| !s.archived)
        .collect();
    sessions.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));

    let (chosen_text, pred) = match precomputed {
        Some(cached) => cached,
        None => predict_best_voice_candidate(lang, raw_clean),
    };
    let clean = chosen_text.as_str();

    let raw_is_session = matches!(
        pred.raw_intent,
        intent::Intent::SwitchSession | intent::Intent::SendToSession
    );
    let is_session_intent = matches!(
        pred.intent,
        intent::Intent::SwitchSession | intent::Intent::SendToSession
    ) || (pred.fallback_triggered && pred.raw_confidence >= 0.20 && raw_is_session);

    if is_session_intent {
        let target_intent = if pred.fallback_triggered && raw_is_session {
            pred.raw_intent
        } else {
            pred.intent
        };
        // Never ask the decision engine to pick a session when the extracted slot is
        // obviously filler (garbled STT): that only produces confident wrong sends.
        let slot_allows_llm = pred
            .session_name
            .as_ref()
            .map_or(true, |s| slot_name_plausible(&s.name));
        if slot_allows_llm {
            // Fast offline path: check synchronized session-name cache (invalidated on any rename/delete) first.
            let cache_hit = pred
                .session_name
                .as_ref()
                .and_then(|slot| sync_and_match_session_cache(&slot.name, &sessions))
                .or_else(|| sync_and_match_session_cache(clean, &sessions));
            let resolved = if let Some(hit) = cache_hit {
                Ok(Some(hit))
            } else {
                resolve_session_with_decision_engine(clean, &sessions).await
            };
            if let Ok(Some((sid, sname))) = resolved {
                return match target_intent {
                    intent::Intent::SwitchSession => VoiceRouteOutcome::SwitchSession {
                        target_session_id: sid,
                    },
                    intent::Intent::SendToSession => {
                        let payload_txt = pred
                            .session_message
                            .as_ref()
                            .map(|m| m.text.trim())
                            .filter(|t| !t.is_empty())
                            .map(|t| t.to_string());
                        let text = payload_txt.unwrap_or_else(|| {
                            if let Some(slot) = &pred.session_name {
                                let after_slot: String = clean.chars().skip(slot.end).collect();
                                let trimmed = trim_leading_connectors(&after_slot);
                                if !trimmed.is_empty() {
                                    trimmed
                                } else {
                                    strip_session_prefix(clean, &sname)
                                }
                            } else {
                                strip_session_prefix(clean, &sname)
                            }
                        });
                        VoiceRouteOutcome::Compose {
                            text,
                            target_session_id: Some(sid),
                        }
                    }
                    _ => unreachable!(),
                };
            }
        }
    }

    classify_voice_intent_with_sessions(lang, clean, &sessions)
}

fn classify_voice_intent_with_sessions(
    lang: &str,
    transcript: &str,
    sessions: &[crate::sessions::SessionMeta],
) -> VoiceRouteOutcome {
    let raw = transcript.trim();
    if raw.is_empty() {
        return VoiceRouteOutcome::Discard;
    }

    let (chosen, pred) = predict_best_voice_candidate(lang, raw);
    let clean = chosen.as_str();
    let mut effective_intent = pred.intent;
    let mut fallback_slot: Option<intent::SessionName> = None;

    // If threshold fallback turned a session-routing intent into COMPOSE_CURRENT, recover it
    // only when we have a high-confidence match against an actual active session.
    let raw_is_session = matches!(
        pred.raw_intent,
        intent::Intent::SwitchSession | intent::Intent::SendToSession
    );
    if pred.fallback_triggered
        && pred.raw_confidence >= 0.20
        && raw_is_session
    {
        let extracted = intent::extract_session_name(lang, clean)
            .filter(|s| slot_name_plausible(&s.name));
        let matched = extracted
            .as_ref()
            .and_then(|s| match_session_by_name(&s.name, sessions))
            .or_else(|| match_session_from_transcript(clean, sessions));
        if let Some((_, _, sc)) = matched {
            if sc >= 0.72 {
                effective_intent = pred.raw_intent;
                fallback_slot = extracted;
            }
        }
    }

    let raw_slot = pred.session_name.as_ref().or(fallback_slot.as_ref());
    let slot_opt = raw_slot.filter(|s| slot_name_plausible(&s.name));

    match effective_intent {
        intent::Intent::NewSession => VoiceRouteOutcome::NewSession,
        intent::Intent::StopWorking => VoiceRouteOutcome::StopWorking,
        intent::Intent::OpenTabSettings => VoiceRouteOutcome::OpenTab { tab: "settings" },
        intent::Intent::OpenSettingsGeneral => VoiceRouteOutcome::OpenTab { tab: "settings:general" },
        intent::Intent::OpenSettingsAppearance => VoiceRouteOutcome::OpenTab { tab: "settings:appearance" },
        intent::Intent::OpenSettingsNotifications => VoiceRouteOutcome::OpenTab { tab: "settings:notifications" },
        intent::Intent::OpenSettingsProviders => VoiceRouteOutcome::OpenTab { tab: "settings:providers" },
        intent::Intent::OpenSettingsFeatures => VoiceRouteOutcome::OpenTab { tab: "settings:features" },
        intent::Intent::OpenSettingsSkills => VoiceRouteOutcome::OpenTab { tab: "settings:skills" },
        intent::Intent::OpenSettingsMcp => VoiceRouteOutcome::OpenTab { tab: "settings:mcp" },
        intent::Intent::OpenSettingsNetwork => VoiceRouteOutcome::OpenTab { tab: "settings:network" },
        intent::Intent::OpenSettingsPlatform => VoiceRouteOutcome::OpenTab { tab: "settings:platform" },
        intent::Intent::OpenSettingsUpdates => VoiceRouteOutcome::OpenTab { tab: "settings:updates" },
        intent::Intent::OpenTabProjects => VoiceRouteOutcome::OpenTab { tab: "projects" },
        intent::Intent::OpenTabAutomations => VoiceRouteOutcome::OpenTab { tab: "automations" },
        intent::Intent::OpenTabTerminal => VoiceRouteOutcome::OpenTab { tab: "terminal" },
        intent::Intent::OpenTabBrowser => VoiceRouteOutcome::OpenTab { tab: "browser" },
        intent::Intent::OpenTabContext => VoiceRouteOutcome::OpenTab { tab: "context" },
        intent::Intent::OpenTabSessions => VoiceRouteOutcome::OpenTab { tab: "sessions" },
        intent::Intent::SwitchSession => {
            let matched = slot_opt
                .and_then(|slot| match_session_by_name(&slot.name, sessions))
                .or_else(|| match_session_from_transcript(clean, sessions));
            if let Some((sid, _, _)) = matched {
                return VoiceRouteOutcome::SwitchSession { target_session_id: sid };
            }
            VoiceRouteOutcome::Discard
        }
        intent::Intent::SendToSession => {
            let slot_matched = slot_opt
                .and_then(|slot| match_session_by_name(&slot.name, sessions).map(|m| (Some(slot), m)));
            let matched = slot_matched.or_else(|| {
                match_session_from_transcript(clean, sessions).map(|m| (None, m))
            });
            if let Some((used_slot, (sid, sname, _))) = matched {
                let payload_txt = pred
                    .session_message
                    .as_ref()
                    .map(|m| m.text.trim())
                    .filter(|t| !t.is_empty())
                    .map(|t| t.to_string());
                let text = payload_txt.unwrap_or_else(|| {
                    if let Some(slot) = used_slot {
                        let after_slot: String = clean.chars().skip(slot.end).collect();
                        let trimmed = trim_leading_connectors(&after_slot);
                        if !trimmed.is_empty() {
                            trimmed
                        } else {
                            strip_session_prefix(clean, &sname)
                        }
                    } else {
                        strip_session_prefix(clean, &sname)
                    }
                });
                return VoiceRouteOutcome::Compose {
                    text,
                    target_session_id: Some(sid),
                };
            }
            // A SendToSession command names a target session. If the user named one
            // (even with an implausible/garbled slot) but no active session matches,
            // discard instead of dumping the command text into the current session.
            if raw_slot.is_some() {
                return VoiceRouteOutcome::Discard;
            }
            VoiceRouteOutcome::Compose {
                text: clean.to_string(),
                target_session_id: None,
            }
        }
        intent::Intent::ComposeCurrent => VoiceRouteOutcome::Compose {
            text: clean.to_string(),
            target_session_id: None,
        },
    }
}

/// Legacy 3-stage decision-engine voice router (disabled; kept for reference until removed).
async fn legacy_validate_and_route_voice(transcript: &str) -> VoiceRouteOutcome {
    let sessions: Vec<_> = crate::sessions::sessions_read_index()
        .into_iter()
        .filter(|s| !s.archived)
        .take(12)
        .collect();

    let settings = crate::storage::read_settings();
    let engines = crate::providers::find_active_decision_engines(&settings);
    if engines.is_empty() {
        return heuristic_validate_and_route(transcript, &sessions);
    }

    let mut sess_list = String::new();
    let mut s_criteria = serde_json::Map::new();
    s_criteria.insert(
        "NONE".to_string(),
        serde_json::json!("No matching session or user did not name one"),
    );
    for (idx, s) in sessions.iter().enumerate() {
        let key = format!("S{}", idx + 1);
        sess_list.push_str(&format!("- {}: \"{}\"\n", key, s.name));
        s_criteria.insert(key, serde_json::json!(format!("Session named \"{}\"", s.name)));
    }
    if sess_list.is_empty() {
        sess_list.push_str("(no active sessions)");
    }

    let state = serde_json::json!({
        "content": format!(
            "In Decia, a 'session' is a separate chat conversation tab with its own name and project.\n\
             A voice wake-word ('Decia') triggered and transcribed the user's speech:\n\"{}\"\n\n\
             Active sessions:\n{}",
            transcript.trim(),
            sess_list
        )
    });
    let questions = serde_json::json!({
        "q1_meaningful": {
            "type": "choice",
            "instructions": "Is the transcribed speech a meaningful, coherent user request/command/statement (not accidental background noise, garbled gibberish, or empty filler)?",
            "criteria": {
                "YES": "Coherent user speech or command with real intent",
                "NO": "Meaningless noise, random fragment, or accidental trigger"
            }
        },
        "q2_intent": {
            "type": "choice",
            "instructions": "Classify the user's voice command intent.",
            "criteria": {
                "COMPOSE_CURRENT": "Normal prompt/message/question for the current compose box",
                "NEW_SESSION": "Create a new blank chat session",
                "SWITCH_SESSION": "Only open or switch to a named session without sending a prompt",
                "SEND_TO_SESSION": "Switch to a named session AND pass a prompt/command to it",
                "STOP_WORKING": "Stop or cancel the currently running agent task",
                "OPEN_TAB_SETTINGS": "Open the Settings modal",
                "OPEN_SETTINGS_GENERAL": "Open General tab inside Settings",
                "OPEN_SETTINGS_APPEARANCE": "Open Appearance/Theme tab inside Settings",
                "OPEN_SETTINGS_NOTIFICATIONS": "Open Notifications tab inside Settings",
                "OPEN_SETTINGS_PROVIDERS": "Open Providers/Models tab inside Settings",
                "OPEN_SETTINGS_FEATURES": "Open Features tab inside Settings",
                "OPEN_SETTINGS_SKILLS": "Open Skills tab inside Settings",
                "OPEN_SETTINGS_MCP": "Open MCP servers tab inside Settings",
                "OPEN_SETTINGS_NETWORK": "Open Network/Proxy tab inside Settings",
                "OPEN_SETTINGS_PLATFORM": "Open Platform/System tab inside Settings",
                "OPEN_SETTINGS_UPDATES": "Open Updates tab inside Settings",
                "OPEN_TAB_PROJECTS": "Open Project Management drawer",
                "OPEN_TAB_AUTOMATIONS": "Open Automations & Loops drawer",
                "OPEN_TAB_TERMINAL": "Open Terminal & Processes drawer",
                "OPEN_TAB_BROWSER": "Open the Browser tab",
                "OPEN_TAB_CONTEXT": "Open the Context usage window",
                "OPEN_TAB_SESSIONS": "Open the Sessions list/tab"
            }
        },
        "q3_session": {
            "type": "choice",
            "instructions": "If q2_intent is SWITCH_SESSION or SEND_TO_SESSION, pick the session key (S1..SN) that best matches what the user said, or NONE if none matches.",
            "criteria": serde_json::Value::Object(s_criteria)
        }
    });

    let client = crate::storage::create_http_client();
    let clean = transcript.trim().to_string();
    for eng in &engines {
        if let Ok(resp) = crate::decision::decide_once_with_timeout(&client, eng, &state, &questions, 5, Some(1)).await {
            if let Some(answers) = resp.get("answers").and_then(|a| a.as_object()) {
                let q1 = answers
                    .get("q1_meaningful")
                    .and_then(|v| v.get("choice"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("YES");
                if q1.eq_ignore_ascii_case("NO") {
                    return VoiceRouteOutcome::Discard;
                }
                let q2 = answers
                    .get("q2_intent")
                    .and_then(|v| v.get("choice"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("COMPOSE_CURRENT")
                    .to_uppercase();

                let q3 = answers
                    .get("q3_session")
                    .and_then(|v| v.get("choice"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("NONE");
                let matched_session = q3
                    .strip_prefix('S')
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|n| if n >= 1 && n <= sessions.len() { Some(&sessions[n - 1]) } else { None });

                return match q2.as_str() {
                    "NEW_SESSION" => VoiceRouteOutcome::NewSession,
                    "STOP_WORKING" => VoiceRouteOutcome::StopWorking,
                    "OPEN_TAB_SETTINGS" => VoiceRouteOutcome::OpenTab { tab: "settings" },
                    "OPEN_SETTINGS_GENERAL" => VoiceRouteOutcome::OpenTab { tab: "settings:general" },
                    "OPEN_SETTINGS_APPEARANCE" => VoiceRouteOutcome::OpenTab { tab: "settings:appearance" },
                    "OPEN_SETTINGS_NOTIFICATIONS" => VoiceRouteOutcome::OpenTab { tab: "settings:notifications" },
                    "OPEN_SETTINGS_PROVIDERS" => VoiceRouteOutcome::OpenTab { tab: "settings:providers" },
                    "OPEN_SETTINGS_FEATURES" => VoiceRouteOutcome::OpenTab { tab: "settings:features" },
                    "OPEN_SETTINGS_SKILLS" => VoiceRouteOutcome::OpenTab { tab: "settings:skills" },
                    "OPEN_SETTINGS_MCP" => VoiceRouteOutcome::OpenTab { tab: "settings:mcp" },
                    "OPEN_SETTINGS_NETWORK" => VoiceRouteOutcome::OpenTab { tab: "settings:network" },
                    "OPEN_SETTINGS_PLATFORM" => VoiceRouteOutcome::OpenTab { tab: "settings:platform" },
                    "OPEN_SETTINGS_UPDATES" => VoiceRouteOutcome::OpenTab { tab: "settings:updates" },
                    "OPEN_TAB_PROJECTS" => VoiceRouteOutcome::OpenTab { tab: "projects" },
                    "OPEN_TAB_AUTOMATIONS" => VoiceRouteOutcome::OpenTab { tab: "automations" },
                    "OPEN_TAB_TERMINAL" => VoiceRouteOutcome::OpenTab { tab: "terminal" },
                    "OPEN_TAB_BROWSER" => VoiceRouteOutcome::OpenTab { tab: "browser" },
                    "OPEN_TAB_CONTEXT" => VoiceRouteOutcome::OpenTab { tab: "context" },
                    "OPEN_TAB_SESSIONS" => VoiceRouteOutcome::OpenTab { tab: "sessions" },
                    "SWITCH_SESSION" => {
                        if let Some(s) = matched_session {
                            VoiceRouteOutcome::SwitchSession { target_session_id: s.id.clone() }
                        } else {
                            VoiceRouteOutcome::Discard
                        }
                    }
                    "SEND_TO_SESSION" => {
                        if let Some(s) = matched_session {
                            let stripped = strip_session_prefix(&clean, &s.name);
                            VoiceRouteOutcome::Compose {
                                text: stripped,
                                target_session_id: Some(s.id.clone()),
                            }
                        } else {
                            VoiceRouteOutcome::Compose {
                                text: clean,
                                target_session_id: None,
                            }
                        }
                    }
                    _ => VoiceRouteOutcome::Compose {
                        text: clean,
                        target_session_id: None,
                    },
                };
            }
        }
    }

    heuristic_validate_and_route(&clean, &sessions)
}

fn block_rms_db(block: &[f32]) -> f32 {
    if block.is_empty() {
        return -100.0;
    }
    let sum: f32 = block.iter().map(|&x| x * x).sum();
    10.0 * (sum / block.len() as f32 + 1e-10).log10()
}

pub fn start_listening() {
    let Ok(mut guard) = manager().lock() else { return; };
    if let Some(ref w) = guard.worker {
        if !w.stop.load(Ordering::Relaxed) && w.error.is_none() {
            return;
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_bg = stop.clone();
    let tx = guard.tx.clone();
    let rt_handle = tokio::runtime::Handle::try_current().ok();

    let (init_tx, init_rx) = std::sync::mpsc::sync_channel::<Result<String, String>>(1);

    std::thread::Builder::new()
        .name("decia-kws".to_string())
        .spawn(move || {
            let mdl = match model::Model::load(WAKE_MODEL_BYTES) {
                Ok(m) => m,
                Err(e) => {
                    let _ = init_tx.send(Err(format!("Wake-word model load error: {}", e)));
                    return;
                }
            };
            let cfg = engine::Config {
                threshold: mdl.threshold.clamp(0.76, 0.90),
                min_hits: 2,
                cooldown: 1.8,
                infer_every: 3,
                on_db: 6.0,
                off_db: 3.8,
                abs_min_db: -56.0,
                keep_segments: false,
            };
            let mut eng = engine::Engine::new(mdl, cfg);

            let (s, mut rx, dev_info, mut dead) = match audio::start(None) {
                Ok(ok) => ok,
                Err(e) => {
                    let _ = init_tx.send(Err(e));
                    return;
                }
            };
            let mut stream = Some(s);
            let _ = init_tx.send(Ok(dev_info));

            // Utterance capture state after wake-word detection or Push-to-Talk hold
            let mut capturing = false;
            let mut capturing_ptt = false;
            let mut cap_samples: Vec<f32> = Vec::new();
            let mut cap_blocks: usize = 0;
            let mut live_stream: Option<stt::LiveStreamHandle> = None;
            let mut live_chunk_buf: Vec<f32> = Vec::new();
            let live_has_text = std::sync::Arc::new(AtomicBool::new(false));
            let live_extend_silence_until_ms = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let live_intent_cache: std::sync::Arc<
                std::sync::Mutex<Option<(String, String, intent::IntentPrediction)>>,
            > = std::sync::Arc::new(std::sync::Mutex::new(None));
            let last_switch_probe_ms = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let switch_probe_busy = std::sync::Arc::new(AtomicBool::new(false));
            let switch_probe_hit: std::sync::Arc<std::sync::Mutex<Option<(String, u64)>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            let mut speech_started = false;
            let mut silence_blocks: usize = 0;
            let mut noise_db: f32 = -52.0;
            let mut smooth_lvl: f32 = 0.0;
            let mut last_cfg_check = std::time::Instant::now() - std::time::Duration::from_secs(2);
            let mut act_mode = String::from("wake");
            let mut ptt_vks: Vec<i32> = Vec::new();
            let mut ptt_hold_since: Option<std::time::Instant> = None;
            let mut ptt_release_since: Option<std::time::Instant> = None;
            let mut ptt_last_trigger_at: Option<std::time::Instant> = None;
            const PTT_HOLD_DELAY: std::time::Duration = std::time::Duration::from_millis(280);
            const PTT_RELEASE_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(80);
            const PTT_RETRIGGER_COOLDOWN: std::time::Duration = std::time::Duration::from_millis(600);
            // Detect silent OS audio stalls (no callback & no error event) when multiple apps share/renegotiate the mic.
            let mut last_audio_at = std::time::Instant::now();

            while !stop_bg.load(Ordering::Relaxed) {
                if PTT_CFG_DIRTY.swap(false, Ordering::SeqCst)
                    || last_cfg_check.elapsed() >= std::time::Duration::from_millis(400)
                {
                    let s = crate::storage::read_settings();
                    act_mode = s.voice_activation_mode();
                    ptt_vks = parse_ptt_combo(&s.voice_ptt_hotkey());
                    last_cfg_check = std::time::Instant::now();
                }
                if dead.load(Ordering::Relaxed) {
                    stream.take();
                    capturing = false;
                    capturing_ptt = false;
                    cap_samples.clear();
                    cap_blocks = 0;
                    if let Some(ls) = live_stream.take() {
                        ls.cancel();
                    }
                    live_chunk_buf.clear();
                    live_has_text.store(false, Ordering::SeqCst);
                    live_extend_silence_until_ms.store(0, Ordering::SeqCst);
                    if let Ok(mut ic) = live_intent_cache.lock() {
                        *ic = None;
                    }
                    speech_started = false;
                    silence_blocks = 0;
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok((ns, nrx, _, ndead)) = audio::start(None) {
                        stream = Some(ns);
                        rx = nrx;
                        dead = ndead;
                        last_audio_at = std::time::Instant::now();
                    } else {
                        std::thread::sleep(std::time::Duration::from_secs(2));
                        continue;
                    }
                }
                match rx.recv_timeout(std::time::Duration::from_millis(20)) {
                    Ok(block) => {
                        last_audio_at = std::time::Instant::now();
                        let db = block_rms_db(&block);
                        if !capturing {
                            let clamped_db = db.min(-34.0);
                            noise_db = (noise_db * 0.96 + clamped_db * 0.04).clamp(-65.0, -36.0);
                            let mut trigger = false;
                            let mut trigger_ptt = false;
                            if act_mode == "ptt" {
                                let ptt_down = is_ptt_combo_down(&ptt_vks);
                                if !ptt_down {
                                    PTT_REQUIRE_RELEASE.store(false, Ordering::SeqCst);
                                    ptt_hold_since = None;
                                } else if is_any_other_key_down(&ptt_vks) {
                                    // Any chord with another keyboard key latches ignore until PTT key is released.
                                    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                                    ptt_hold_since = None;
                                } else if PTT_SUSPENDED.load(Ordering::Relaxed)
                                    || PTT_REQUIRE_RELEASE.load(Ordering::Relaxed)
                                    || VOICE_OVERLAY_BUSY.load(Ordering::Relaxed)
                                {
                                    ptt_hold_since = None;
                                } else {
                                    let since = *ptt_hold_since.get_or_insert_with(std::time::Instant::now);
                                    if since.elapsed() >= PTT_HOLD_DELAY
                                        && ptt_last_trigger_at
                                            .map(|t| t.elapsed() >= PTT_RETRIGGER_COOLDOWN)
                                            .unwrap_or(true)
                                    {
                                        ptt_hold_since = None;
                                        ptt_release_since = None;
                                        ptt_last_trigger_at = Some(std::time::Instant::now());
                                        trigger = true;
                                        trigger_ptt = true;
                                    }
                                }
                            } else if !PTT_SUSPENDED.load(Ordering::Relaxed) && !VOICE_OVERLAY_BUSY.load(Ordering::Relaxed) {
                                eng.push(&block, &mut |ev| {
                                    if let engine::Event::Detected { .. } = ev {
                                        trigger = true;
                                    }
                                });
                            }
                            if trigger {
                                // Show overlay, record & transcribe if either online transcription or a local STT model is ready.
                                let s = crate::storage::read_settings();
                                if is_voice_model_ready(&s) {
                                    if trigger_ptt {
                                        let _ = tx.send(serde_json::json!({
                                            "ev": "wake_detected",
                                            "p": 1.0,
                                            "ptt": true,
                                            "ts": crate::sessions::now_ms()
                                        }));
                                    } else {
                                        let _ = tx.send(serde_json::json!({
                                            "ev": "wake_detected",
                                            "p": 1.0,
                                            "ts": crate::sessions::now_ms()
                                        }));
                                    }
                                    UTTERANCE_CANCELLED.store(false, Ordering::SeqCst);
                                    VOICE_STREAM_IN_COMPOSE.store(false, Ordering::SeqCst);
                                    UTTERANCE_ACTIVE.store(true, Ordering::SeqCst);
                                    let watch_gen = UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                                    let ptt_uses_ctrl = trigger_ptt
                                        && ptt_vks.iter().any(|&vk| vk == 0x11 || vk == 0xA2 || vk == 0xA3);
                                    start_cancel_hotkey_watcher(watch_gen, tx.clone(), trigger_ptt, ptt_uses_ctrl);
                                    capturing = true;
                                    capturing_ptt = trigger_ptt;
                                    cap_samples.clear();
                                    cap_blocks = 0;
                                    if let Some(ls) = live_stream.take() {
                                        ls.cancel();
                                    }
                                    live_chunk_buf.clear();
                                    live_has_text.store(false, Ordering::SeqCst);
                                    live_extend_silence_until_ms.store(0, Ordering::SeqCst);
                                    if let Ok(mut ic) = live_intent_cache.lock() {
                                        *ic = None;
                                    }
                                    last_switch_probe_ms.store(0, Ordering::SeqCst);
                                    if let Ok(mut hit) = switch_probe_hit.lock() {
                                        *hit = None;
                                    }
                                    // Start incremental TinyASR streaming session immediately for local models.
                                    let mid_live = s
                                        .voice_assistant_model_id
                                        .clone()
                                        .unwrap_or_else(|| "tinyasr-fa".to_string());
                                    if mid_live != audio_models::ONLINE_VOICE_MODEL_ID {
                                        if let Some(spec_live) = find_spec(&mid_live) {
                                            let mpath_live = model_path_for(&spec_live);
                                            let wlang_live = spec_live.whisper_lang.to_string();
                                            let wlang_intent = wlang_live.clone();
                                            let tx_live = tx.clone();
                                            let gen_live = watch_gen;
                                            let has_txt_flag = live_has_text.clone();
                                            let extend_until = live_extend_silence_until_ms.clone();
                                            let intent_cache_ref = live_intent_cache.clone();
                                            live_stream = Some(stt::LiveStreamHandle::start(
                                                mpath_live,
                                                wlang_live,
                                                move |partial, bs_triggered| {
                                                    if UTTERANCE_CANCELLED.load(Ordering::Relaxed)
                                                        || UTTERANCE_GEN.load(Ordering::Relaxed) != gen_live
                                                    {
                                                        return;
                                                    }
                                                    if bs_triggered {
                                                        // Give the user 1.5s extra breathing room after a voice-backspace deletion.
                                                        extend_until.store(
                                                            crate::sessions::now_ms() + 1500,
                                                            Ordering::SeqCst,
                                                        );
                                                    }
                                                    let p_trim = partial.trim();
                                                    if !p_trim.is_empty() {
                                                        has_txt_flag.store(true, Ordering::SeqCst);
                                                        // Streaming local intent classification (<1ms): overwrite previous decision on every text change.
                                                        let (chosen, pred) = predict_best_voice_candidate(&wlang_intent, p_trim);
                                                        if let Ok(mut ic) = intent_cache_ref.lock() {
                                                            *ic = Some((p_trim.to_string(), chosen, pred));
                                                        }
                                                    } else if let Ok(mut ic) = intent_cache_ref.lock() {
                                                        *ic = None;
                                                    }
                                                    let _ = tx_live.send(serde_json::json!({
                                                        "ev": "voice_stream_partial",
                                                        "text": partial,
                                                        "ts": crate::sessions::now_ms()
                                                    }));
                                                },
                                            ));
                                        }
                                    }
                                    speech_started = trigger_ptt;
                                    silence_blocks = 0;
                                }
                            }
                        } else {
                            if UTTERANCE_CANCELLED.load(Ordering::Relaxed) {
                                if capturing_ptt {
                                    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                                }
                                capturing = false;
                                capturing_ptt = false;
                                cap_samples.clear();
                                if let Some(ls) = live_stream.take() {
                                    ls.cancel();
                                }
                                live_chunk_buf.clear();
                                live_has_text.store(false, Ordering::SeqCst);
                                live_extend_silence_until_ms.store(0, Ordering::SeqCst);
                                if let Ok(mut ic) = live_intent_cache.lock() {
                                    *ic = None;
                                }
                                smooth_lvl = 0.0;
                                continue;
                            }
                            cap_blocks += 1;
                            // For wake word, skip first ~240ms (6 blocks) so speaker chime doesn't pollute recording.
                            // For Push-to-Talk, record immediately from the first block.
                            if capturing_ptt || cap_blocks > 6 {
                                cap_samples.extend_from_slice(&block);
                                let rel_db = db - noise_db;
                                let raw_lvl = ((rel_db - 2.0) / 18.0).clamp(0.0, 1.0);
                                smooth_lvl = smooth_lvl * 0.50 + raw_lvl * 0.50;
                                if !capturing_ptt {
                                    if live_has_text.load(Ordering::Relaxed) {
                                        speech_started = true;
                                    }
                                    let eff_noise = noise_db.clamp(-65.0, -36.0);
                                    let is_speech = db > (eff_noise + 5.0).max(-52.0);
                                    if is_speech {
                                        speech_started = true;
                                        silence_blocks = 0;
                                    } else if speech_started {
                                        silence_blocks += 1;
                                    }
                                }
                                // Remaining time budget (1.0 -> 0.0) purely for visual equalizer feedback:
                                // full while speaking / holding PTT, smoothly drops to 0.0 as silence timeout approaches.
                                let in_bs_grace_vis = crate::sessions::now_ms()
                                    < live_extend_silence_until_ms.load(Ordering::Relaxed);
                                let time_budget: f32 = if capturing_ptt {
                                    (1.0 - (cap_blocks as f32 / 1500.0)).clamp(0.0, 1.0)
                                } else if in_bs_grace_vis {
                                    1.0
                                } else if !speech_started {
                                    (1.0 - (cap_blocks as f32 / 62.0)).clamp(0.0, 1.0)
                                } else {
                                    (1.0 - (silence_blocks as f32 / 55.0)).clamp(0.0, 1.0)
                                };
                                let _ = tx.send(serde_json::json!({
                                    "ev": "voice_level",
                                    "level": smooth_lvl,
                                    "budget": time_budget,
                                    "ts": crate::sessions::now_ms()
                                }));
                                // Push incremental 120ms PCM chunks directly to the live TinyASR session (real-time, zero re-decode).
                                if let Some(ref ls) = live_stream {
                                    live_chunk_buf.extend_from_slice(&block);
                                    if live_chunk_buf.len() >= 1920 {
                                        ls.push(std::mem::take(&mut live_chunk_buf));
                                    }
                                }
                            }
                            // End conditions:
                            // - Hard cap: 60s max (1500 blocks × 40ms) -> cancels recording
                            // - PTT: release of hotkey, or 60s max
                            // - Wake: 1.6s silence after speech (40 blocks), 5s wait with no speech (125 blocks), or 60s max
                            let hit_max_len = cap_blocks >= 1500;
                            let mut instant_cmd_shortcut = false;
                            let should_stop = if capturing_ptt {
                                if !is_ptt_combo_down(&ptt_vks) {
                                    let rel = *ptt_release_since.get_or_insert_with(std::time::Instant::now);
                                    let stop_now = rel.elapsed() >= PTT_RELEASE_DEBOUNCE || hit_max_len;
                                    if stop_now && !hit_max_len {
                                        // On PTT release, if the streaming intent classifier already has a confident
                                        // non-compose command, execute immediately without waiting for `tinyasr::Session::finish()`.
                                        let has_instant_cmd = live_intent_cache
                                            .lock()
                                            .ok()
                                            .and_then(|g| g.as_ref().map(|(_, _, p)| is_instant_command_intent(p)))
                                            .unwrap_or(false);
                                        if has_instant_cmd {
                                            instant_cmd_shortcut = true;
                                        }
                                    }
                                    stop_now
                                } else {
                                    ptt_release_since = None;
                                    hit_max_len
                                }
                            } else {
                                let cur_gen = UTTERANCE_GEN.load(Ordering::SeqCst);
                                // 1. If a speculative SwitchSession probe (cache or background Decision Engine) matched, switch immediately!
                                let ready_switch_sid = switch_probe_hit
                                    .lock()
                                    .ok()
                                    .and_then(|mut g| {
                                        if let Some((ref sid, g_id)) = *g {
                                            if g_id == cur_gen {
                                                let out = sid.clone();
                                                *g = None;
                                                return Some(out);
                                            }
                                            *g = None;
                                        }
                                        None
                                    });
                                if let Some(target_sid) = ready_switch_sid {
                                    capturing = false;
                                    capturing_ptt = false;
                                    smooth_lvl = 0.0;
                                    cap_samples.clear();
                                    live_chunk_buf.clear();
                                    if let Some(ls) = live_stream.take() {
                                        ls.cancel();
                                    }
                                    live_has_text.store(false, Ordering::SeqCst);
                                    live_extend_silence_until_ms.store(0, Ordering::SeqCst);
                                    last_switch_probe_ms.store(0, Ordering::SeqCst);
                                    if let Ok(mut ic) = live_intent_cache.lock() {
                                        *ic = None;
                                    }
                                    UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                    UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst);
                                    let _ = tx.send(serde_json::json!({
                                        "ev": "voice_done",
                                        "accepted": true,
                                        "ts": crate::sessions::now_ms()
                                    }));
                                    let _ = tx.send(serde_json::json!({
                                        "ev": "voice_action",
                                        "action": "switch_session",
                                        "target_session_id": target_sid,
                                        "ts": crate::sessions::now_ms()
                                    }));
                                    continue;
                                }
                                let in_bs_grace = crate::sessions::now_ms()
                                    < live_extend_silence_until_ms.load(Ordering::Relaxed);
                                if in_bs_grace {
                                    silence_blocks = 0;
                                }
                                let timed_out_no_speech = !speech_started && !in_bs_grace && cap_blocks >= 62;
                                let finished_speech = speech_started && !in_bs_grace && silence_blocks >= 55;
                                // 2. Speculative non-blocking SwitchSession probe on pause (silence_blocks >= 12):
                                //    Checks local cache first; otherwise asks Decision Engine at most once every 2s.
                                //    Never freezes the widget and never Discards on a miss!
                                if speech_started && !in_bs_grace && silence_blocks >= 12 && !finished_speech {
                                    let switch_candidate = live_intent_cache
                                        .lock()
                                        .ok()
                                        .and_then(|g| {
                                            let (raw, chosen, pred) = g.as_ref()?;
                                            if !pred.fallback_triggered
                                                && pred.raw_confidence >= 0.85
                                                && pred.intent == intent::Intent::SwitchSession
                                            {
                                                let slot_name = pred.session_name.as_ref().map(|s| s.name.clone());
                                                Some((raw.clone(), chosen.clone(), slot_name))
                                            } else {
                                                None
                                            }
                                        });
                                    if let Some((_raw_t, chosen_t, slot_name_opt)) = switch_candidate {
                                        let mut sessions: Vec<_> = crate::sessions::sessions_read_index()
                                            .into_iter()
                                            .filter(|s| !s.archived)
                                            .collect();
                                        sessions.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));
                                        let cache_hit = slot_name_opt
                                            .as_deref()
                                            .and_then(|sn| sync_and_match_session_cache(sn, &sessions))
                                            .or_else(|| sync_and_match_session_cache(&chosen_t, &sessions));
                                        if let Some((sid, _)) = cache_hit {
                                            if let Ok(mut g) = switch_probe_hit.lock() {
                                                *g = Some((sid, cur_gen));
                                            }
                                        } else {
                                            let now = crate::sessions::now_ms();
                                            let last = last_switch_probe_ms.load(Ordering::Relaxed);
                                            if now.saturating_sub(last) >= 2000
                                                && !switch_probe_busy.swap(true, Ordering::SeqCst)
                                            {
                                                last_switch_probe_ms.store(now, Ordering::SeqCst);
                                                if let Some(ref h) = rt_handle {
                                                    let busy_ref = switch_probe_busy.clone();
                                                    let hit_ref = switch_probe_hit.clone();
                                                    let probe_gen = cur_gen;
                                                    let probe_txt = chosen_t.clone();
                                                    h.spawn(async move {
                                                        let res = resolve_session_with_decision_engine(&probe_txt, &sessions).await;
                                                        busy_ref.store(false, Ordering::SeqCst);
                                                        if UTTERANCE_CANCELLED.load(Ordering::Relaxed)
                                                            || !UTTERANCE_ACTIVE.load(Ordering::Relaxed)
                                                            || UTTERANCE_GEN.load(Ordering::Relaxed) != probe_gen
                                                        {
                                                            return;
                                                        }
                                                        if let Ok(Some((sid, _))) = res {
                                                            if let Ok(mut g) = hit_ref.lock() {
                                                                *g = Some((sid, probe_gen));
                                                            }
                                                        }
                                                    });
                                                } else {
                                                    switch_probe_busy.store(false, Ordering::SeqCst);
                                                }
                                            }
                                        }
                                    }
                                }
                                // 3. Instant execution for deterministic local non-compose commands (NewSession, StopWorking, OpenTab*, OpenSettings*).
                                let instant_ready = speech_started
                                    && !in_bs_grace
                                    && silence_blocks >= 12
                                    && live_intent_cache
                                        .lock()
                                        .ok()
                                        .and_then(|g| g.as_ref().map(|(_, _, p)| is_instant_command_intent(p)))
                                        .unwrap_or(false);
                                if instant_ready {
                                    instant_cmd_shortcut = true;
                                }
                                timed_out_no_speech || finished_speech || instant_ready || hit_max_len
                            };
                            if should_stop {
                                let was_ptt = capturing_ptt;
                                capturing = false;
                                capturing_ptt = false;
                                ptt_hold_since = None;
                                ptt_release_since = None;
                                if was_ptt {
                                    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                                }
                                smooth_lvl = 0.0;
                                let pcm = std::mem::take(&mut cap_samples);
                                let mut finished_live = live_stream.take();
                                if let Some(ref ls) = finished_live {
                                    if !live_chunk_buf.is_empty() {
                                        ls.push(std::mem::take(&mut live_chunk_buf));
                                    }
                                } else {
                                    live_chunk_buf.clear();
                                }
                                let saw_live_text = live_has_text.swap(false, Ordering::SeqCst);
                                last_switch_probe_ms.store(0, Ordering::SeqCst);
                                if let Ok(mut hit) = switch_probe_hit.lock() {
                                    *hit = None;
                                }
                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst) {
                                    if let Some(ls) = finished_live.take() {
                                        ls.cancel();
                                    }
                                    continue;
                                }
                                if hit_max_len {
                                    if let Some(ls) = finished_live.take() {
                                        ls.cancel();
                                    }
                                    if was_ptt {
                                        PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                                    }
                                    UTTERANCE_CANCELLED.store(true, Ordering::SeqCst);
                                    UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                    UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst);
                                    let _ = tx.send(serde_json::json!({
                                        "ev": "voice_done",
                                        "accepted": false,
                                        "cancelled": true,
                                        "reason": "max_duration",
                                        "ts": crate::sessions::now_ms()
                                    }));
                                    continue;
                                }
                                let min_samples = 4800; // 0.3s min for both Wake and PTT so short commands are never dropped.
                                let qualified = (was_ptt || speech_started || saw_live_text)
                                    && pcm.len() >= min_samples
                                    && (saw_live_text || has_meaningful_speech(&pcm, noise_db));
                                if qualified {
                                    let tx_out = tx.clone();
                                    let handle = rt_handle.clone();
                                    let my_gen = UTTERANCE_GEN.load(Ordering::SeqCst);
                                    let allow_ctrl_cancel = !(was_ptt
                                        && ptt_vks.iter().any(|&vk| vk == 0x11 || vk == 0xA2 || vk == 0xA3));
                                    let cached_intent_for_task = live_intent_cache.clone();
                                    let settings_snap = crate::storage::read_settings();
                                    let mid = settings_snap
                                        .voice_assistant_model_id
                                        .unwrap_or_else(|| "tinyasr-fa".to_string());
                                    let is_online = mid == audio_models::ONLINE_VOICE_MODEL_ID;
                                    let wlang_owned: String = if is_online {
                                        settings_snap.lang.clone().unwrap_or_else(|| "fa".to_string())
                                    } else {
                                        find_spec(&mid).map(|s| s.whisper_lang.to_string()).unwrap_or_else(|| "fa".to_string())
                                    };
                                    let spec_opt = if is_online { None } else { find_spec(&mid) };
                                    if is_online || spec_opt.is_some() {
                                        let mpath_opt = spec_opt.as_ref().map(model_path_for);
                                        if let Some(h) = handle {
                                            h.spawn(async move {
                                                // RAII safeguard: guarantee `voice_done` is ALWAYS emitted on exit/early-return/panic
                                                // so the voice overlay widget can never stay frozen in listening/processing state.
                                                struct VoiceDoneGuard {
                                                    tx: broadcast::Sender<serde_json::Value>,
                                                    my_gen: u64,
                                                    sent: bool,
                                                }
                                                impl Drop for VoiceDoneGuard {
                                                    fn drop(&mut self) {
                                                        if !self.sent && UTTERANCE_GEN.load(Ordering::SeqCst) == self.my_gen {
                                                            UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                            let _ = self.tx.send(serde_json::json!({
                                                                "ev": "voice_done",
                                                                "accepted": false,
                                                                "cancelled": true,
                                                                "ts": crate::sessions::now_ms()
                                                            }));
                                                        }
                                                    }
                                                }
                                                let mut done_guard = VoiceDoneGuard {
                                                    tx: tx_out.clone(),
                                                    my_gen,
                                                    sent: false,
                                                };
                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                {
                                                    return;
                                                }
                                                let wlang = wlang_owned.clone();
                                                // Fast path: when triggered early by a confident streaming non-compose command,
                                                // skip `tinyasr::Session::finish()` entirely (zero finalization delay!) and cancel the worker.
                                                let instant_cached_text = if instant_cmd_shortcut {
                                                    cached_intent_for_task
                                                        .lock()
                                                        .ok()
                                                        .and_then(|g| g.as_ref().map(|(raw, _, p)| (raw.clone(), is_instant_command_intent(p))))
                                                        .and_then(|(raw, ok)| if ok { Some(raw) } else { None })
                                                } else {
                                                    None
                                                };
                                                // Finish live streaming completely BEFORE switching to processing phase,
                                                // so partial typing/backspace deletion never overlaps with processing!
                                                let stt_res = if let Some(fast_text) = instant_cached_text {
                                                    if let Some(ls) = finished_live.take() {
                                                        ls.cancel();
                                                    }
                                                    Ok(Ok(fast_text))
                                                } else if is_online {
                                                    if let Some(ls) = finished_live.take() {
                                                        ls.cancel();
                                                    }
                                                    let _ = tx_out.send(serde_json::json!({
                                                        "ev": "voice_transcribing",
                                                        "ts": crate::sessions::now_ms()
                                                    }));
                                                    Ok(audio_models::transcribe_online_pcm16k(&pcm).await)
                                                } else if let Some(ls) = finished_live.take() {
                                                    tokio::task::spawn_blocking(move || ls.finish()).await
                                                } else if let Some(mpath) = mpath_opt {
                                                    let _ = tx_out.send(serde_json::json!({
                                                        "ev": "voice_transcribing",
                                                        "ts": crate::sessions::now_ms()
                                                    }));
                                                    tokio::task::spawn_blocking(move || {
                                                        stt::transcribe_pcm16k(&mpath, &wlang, &pcm)
                                                    })
                                                    .await
                                                } else {
                                                    Ok(Err("No voice model configured".to_string()))
                                                };
                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                {
                                                    return;
                                                }
                                                if let Ok(Ok(text)) = stt_res {
                                                    let clean = text.trim().to_string();
                                                    if !clean.is_empty() {
                                                        let _ = tx_out.send(serde_json::json!({
                                                            "ev": "voice_stream_partial",
                                                            "text": clean,
                                                            "final": true,
                                                            "ts": crate::sessions::now_ms()
                                                        }));
                                                        // Now that all streaming & backspace updates are complete, enter processing mode.
                                                        let _ = tx_out.send(serde_json::json!({
                                                            "ev": "voice_transcribing",
                                                            "ts": crate::sessions::now_ms()
                                                        }));
                                                        // No artificial 1.5s delay — only wait if the user is actively holding Ctrl/Esc right now.
                                                        while is_cancel_key_held(allow_ctrl_cancel) {
                                                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                                            if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                            {
                                                                return;
                                                            }
                                                        }
                                                        if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                            || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                        {
                                                            return;
                                                        }
                                                        let precomputed_intent = cached_intent_for_task
                                                            .lock()
                                                            .ok()
                                                            .and_then(|mut g| g.take())
                                                            .and_then(|(raw, chosen, pred)| {
                                                                if raw == clean {
                                                                    Some((chosen, pred))
                                                                } else {
                                                                    None
                                                                }
                                                            });
                                                        let outcome = classify_voice_intent(
                                                            &wlang_owned,
                                                            &clean,
                                                            &tx_out,
                                                            precomputed_intent,
                                                        )
                                                        .await;
                                                        if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                            || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                        {
                                                            return;
                                                        }
                                                        match outcome {
                                                            VoiceRouteOutcome::Discard => {
                                                                done_guard.sent = true;
                                                                UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_done",
                                                                    "accepted": false,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                            }
                                                            VoiceRouteOutcome::Compose { text, target_session_id } => {
                                                                let dap_active = match target_session_id.as_deref() {
                                                                    Some(sid) => crate::dap::is_session_dap_active(sid),
                                                                    None => crate::dap::is_any_session_dap_active(),
                                                                };
                                                                // Push-to-Talk is explicitly user-initiated, and Path 1 (Compose draft) never auto-sends,
                                                                // so never run the Decision/LLM accidental-trigger gate for either.
                                                                let (allowed, gate_src) = if was_ptt {
                                                                    (true, "ptt_bypass")
                                                                } else if VOICE_STREAM_IN_COMPOSE.load(Ordering::Relaxed) {
                                                                    (true, "compose_draft_bypass")
                                                                } else if dap_active {
                                                                    (true, "dap_tip_bypass")
                                                                } else {
                                                                    verify_voice_compose_not_accidental(&text, target_session_id.as_deref()).await
                                                                };
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_debug_gate",
                                                                    "allowed": allowed,
                                                                    "source": gate_src,
                                                                    "text": text,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                {
                                                                    return;
                                                                }
                                                                if !allowed {
                                                                    done_guard.sent = true;
                                                                    let _ = tx_out.send(serde_json::json!({
                                                                        "ev": "voice_done",
                                                                        "accepted": false,
                                                                        "ts": crate::sessions::now_ms()
                                                                    }));
                                                                } else {
                                                                    let mut sent_as_tip = false;
                                                                    let mut tip_id_opt: Option<String> = None;
                                                                    if let Some(ref sid) = target_session_id {
                                                                        if crate::dap::is_session_dap_active(sid) {
                                                                            if let Some((tid, _)) = crate::core::add_pending_tip(sid, &text) {
                                                                                sent_as_tip = true;
                                                                                tip_id_opt = Some(tid);
                                                                            }
                                                                        }
                                                                    }
                                                                    done_guard.sent = true;
                                                                    UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                    if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                        || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                    {
                                                                        return;
                                                                    }
                                                                    let _ = tx_out.send(serde_json::json!({
                                                                        "ev": "voice_done",
                                                                        "accepted": true,
                                                                        "ts": crate::sessions::now_ms()
                                                                    }));
                                                                    let _ = tx_out.send(serde_json::json!({
                                                                        "ev": "voice_transcript",
                                                                        "text": text,
                                                                        "target_session_id": target_session_id,
                                                                        "sent_as_tip": sent_as_tip,
                                                                        "tip_id": tip_id_opt,
                                                                        "check_dap_tip": true,
                                                                        "ts": crate::sessions::now_ms()
                                                                    }));
                                                                }
                                                            }
                                                            VoiceRouteOutcome::SwitchSession { target_session_id } => {
                                                                done_guard.sent = true;
                                                                UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                {
                                                                    return;
                                                                }
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_done",
                                                                    "accepted": true,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_action",
                                                                    "action": "switch_session",
                                                                    "target_session_id": target_session_id,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                            }
                                                            VoiceRouteOutcome::NewSession => {
                                                                done_guard.sent = true;
                                                                UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                {
                                                                    return;
                                                                }
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_done",
                                                                    "accepted": true,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_action",
                                                                    "action": "new_session",
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                            }
                                                            VoiceRouteOutcome::StopWorking => {
                                                                done_guard.sent = true;
                                                                UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                {
                                                                    return;
                                                                }
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_done",
                                                                    "accepted": true,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_action",
                                                                    "action": "stop_working",
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                            }
                                                            VoiceRouteOutcome::OpenTab { tab } => {
                                                                done_guard.sent = true;
                                                                UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                                                if UTTERANCE_CANCELLED.load(Ordering::SeqCst)
                                                                    || UTTERANCE_GEN.load(Ordering::SeqCst) != my_gen
                                                                {
                                                                    return;
                                                                }
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_done",
                                                                    "accepted": true,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                                let _ = tx_out.send(serde_json::json!({
                                                                    "ev": "voice_action",
                                                                    "action": "open_tab",
                                                                    "tab": tab,
                                                                    "ts": crate::sessions::now_ms()
                                                                }));
                                                            }
                                                        }
                                                        return;
                                                    }
                                                }
                                                done_guard.sent = true;
                                                let _ = tx_out.send(serde_json::json!({
                                                    "ev": "voice_done",
                                                    "accepted": false,
                                                    "ts": crate::sessions::now_ms()
                                                }));
                                            });
                                        } else {
                                            if let Some(ls) = finished_live.take() {
                                                ls.cancel();
                                            }
                                            let _ = tx.send(serde_json::json!({
                                                "ev": "voice_done",
                                                "accepted": false,
                                                "ts": crate::sessions::now_ms()
                                            }));
                                        }
                                    } else {
                                        if let Some(ls) = finished_live.take() {
                                            ls.cancel();
                                        }
                                        let _ = tx.send(serde_json::json!({
                                            "ev": "voice_done",
                                            "accepted": false,
                                            "ts": crate::sessions::now_ms()
                                        }));
                                    }
                                } else {
                                    if let Some(ls) = finished_live.take() {
                                        ls.cancel();
                                    }
                                    UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
                                    let _ = tx.send(serde_json::json!({
                                        "ev": "voice_done",
                                        "accepted": false,
                                        "ts": crate::sessions::now_ms()
                                    }));
                                }
                            }
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        // Also check Push-to-Talk on timeout ticks so pressing/releasing works instantaneously
                        // even between audio callbacks or when minimized to the Windows tray.
                        if act_mode == "ptt" && !capturing {
                            let ptt_down = is_ptt_combo_down(&ptt_vks);
                            if !ptt_down {
                                PTT_REQUIRE_RELEASE.store(false, Ordering::SeqCst);
                                ptt_hold_since = None;
                            } else if is_any_other_key_down(&ptt_vks) {
                                // Any chord with another keyboard key latches ignore until PTT key is released.
                                PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
                                ptt_hold_since = None;
                            } else if PTT_SUSPENDED.load(Ordering::Relaxed)
                                || PTT_REQUIRE_RELEASE.load(Ordering::Relaxed)
                                || VOICE_OVERLAY_BUSY.load(Ordering::Relaxed)
                            {
                                ptt_hold_since = None;
                            } else {
                                let since = *ptt_hold_since.get_or_insert_with(std::time::Instant::now);
                                if since.elapsed() >= PTT_HOLD_DELAY
                                    && ptt_last_trigger_at
                                        .map(|t| t.elapsed() >= PTT_RETRIGGER_COOLDOWN)
                                        .unwrap_or(true)
                                {
                                    ptt_hold_since = None;
                                    ptt_release_since = None;
                                    ptt_last_trigger_at = Some(std::time::Instant::now());
                                    let s = crate::storage::read_settings();
                                    if is_voice_model_ready(&s) {
                                        let _ = tx.send(serde_json::json!({
                                            "ev": "wake_detected",
                                            "p": 1.0,
                                            "ptt": true,
                                            "ts": crate::sessions::now_ms()
                                        }));
                                        UTTERANCE_CANCELLED.store(false, Ordering::SeqCst);
                                        VOICE_STREAM_IN_COMPOSE.store(false, Ordering::SeqCst);
                                        UTTERANCE_ACTIVE.store(true, Ordering::SeqCst);
                                        let watch_gen = UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                                        let ptt_uses_ctrl = ptt_vks.iter().any(|&vk| vk == 0x11 || vk == 0xA2 || vk == 0xA3);
                                        start_cancel_hotkey_watcher(watch_gen, tx.clone(), true, ptt_uses_ctrl);
                                        capturing = true;
                                        capturing_ptt = true;
                                        cap_samples.clear();
                                        cap_blocks = 0;
                                        if let Some(ls) = live_stream.take() {
                                            ls.cancel();
                                        }
                                        live_chunk_buf.clear();
                                        live_has_text.store(false, Ordering::SeqCst);
                                        live_extend_silence_until_ms.store(0, Ordering::SeqCst);
                                        if let Ok(mut ic) = live_intent_cache.lock() {
                                            *ic = None;
                                        }
                                        // Start incremental TinyASR streaming session in the PTT timeout fallback path too!
                                        let mid_live = s
                                            .voice_assistant_model_id
                                            .clone()
                                            .unwrap_or_else(|| "tinyasr-fa".to_string());
                                        if mid_live != audio_models::ONLINE_VOICE_MODEL_ID {
                                            if let Some(spec_live) = find_spec(&mid_live) {
                                                let mpath_live = model_path_for(&spec_live);
                                                let wlang_live = spec_live.whisper_lang.to_string();
                                                let wlang_intent = wlang_live.clone();
                                                let tx_live = tx.clone();
                                                let gen_live = watch_gen;
                                                let has_txt_flag = live_has_text.clone();
                                                let extend_until = live_extend_silence_until_ms.clone();
                                                let intent_cache_ref = live_intent_cache.clone();
                                                live_stream = Some(stt::LiveStreamHandle::start(
                                                    mpath_live,
                                                    wlang_live,
                                                    move |partial, bs_triggered| {
                                                        if UTTERANCE_CANCELLED.load(Ordering::Relaxed)
                                                            || UTTERANCE_GEN.load(Ordering::Relaxed) != gen_live
                                                        {
                                                            return;
                                                        }
                                                        if bs_triggered {
                                                            extend_until.store(
                                                                crate::sessions::now_ms() + 1500,
                                                                Ordering::SeqCst,
                                                            );
                                                        }
                                                        let p_trim = partial.trim();
                                                        if !p_trim.is_empty() {
                                                            has_txt_flag.store(true, Ordering::SeqCst);
                                                            let (chosen, pred) = predict_best_voice_candidate(&wlang_intent, p_trim);
                                                            if let Ok(mut ic) = intent_cache_ref.lock() {
                                                                *ic = Some((p_trim.to_string(), chosen, pred));
                                                            }
                                                        } else if let Ok(mut ic) = intent_cache_ref.lock() {
                                                            *ic = None;
                                                        }
                                                        let _ = tx_live.send(serde_json::json!({
                                                            "ev": "voice_stream_partial",
                                                            "text": partial,
                                                            "ts": crate::sessions::now_ms()
                                                        }));
                                                    },
                                                ));
                                            }
                                        }
                                        speech_started = true;
                                        silence_blocks = 0;
                                    }
                                }
                            }
                        }
                        if last_audio_at.elapsed() >= std::time::Duration::from_secs(3) {
                            dead.store(true, Ordering::Relaxed);
                        }
                        continue;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        dead.store(true, Ordering::Relaxed);
                    }
                }
            }
            stream.take();
        })
        .ok();

    match init_rx.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(Ok(dev)) => {
            guard.worker = Some(KwsWorkerHandle {
                stop,
                device: Some(dev),
                error: None,
            });
        }
        Ok(Err(err)) => {
            stop.store(true, Ordering::Relaxed);
            guard.worker = Some(KwsWorkerHandle {
                stop,
                device: None,
                error: Some(err),
            });
        }
        Err(_) => {
            guard.worker = Some(KwsWorkerHandle {
                stop,
                device: None,
                error: None,
            });
        }
    }
}

fn is_voice_model_ready(s: &crate::storage::Settings) -> bool {
    let mid = s.voice_assistant_model_id.as_deref().unwrap_or("tinyasr-fa");
    if mid == audio_models::ONLINE_VOICE_MODEL_ID {
        s.is_transcription_model_active()
    } else {
        find_spec(mid).map(|sp| is_installed(&sp)).unwrap_or(false)
    }
}

pub fn stop_listening() {
    let Ok(mut guard) = manager().lock() else { return; };
    if let Some(w) = guard.worker.take() {
        w.stop.store(true, Ordering::Relaxed);
    }
}

fn warmup_local_stt_if_enabled(s: &crate::storage::Settings) {
    if !s.is_voice_assistant_enabled() {
        return;
    }
    let mid = s.voice_assistant_model_id.as_deref().unwrap_or("tinyasr-fa");
    if mid == audio_models::ONLINE_VOICE_MODEL_ID {
        return;
    }
    if let Some(spec) = find_spec(mid) {
        if is_installed(&spec) {
            stt::warmup_model_bg(model_path_for(&spec));
        }
    }
}

pub fn sync_with_settings(s: &crate::storage::Settings) {
    if s.is_voice_assistant_enabled() {
        start_listening();
        warmup_local_stt_if_enabled(s);
    } else {
        stop_listening();
    }
}

pub fn current_status(s: &crate::storage::Settings) -> VoiceStatusPayload {
    let enabled = s.is_voice_assistant_enabled();
    let default_id = if s.lang.as_deref() == Some("en") { "tinyasr-en-fa" } else { "tinyasr-fa" };
    let online_available = s.is_transcription_model_active();
    let online_label = s.parsed_transcription_model().map(|(pid, m)| {
        let pname = crate::storage::provider_list(s)
            .into_iter()
            .find(|p| p.id == pid)
            .and_then(|p| p.name.filter(|n| !n.trim().is_empty()))
            .unwrap_or_else(|| crate::providers::provider_display_name(&pid).to_string());
        format!("{} · {}", pname, m)
    });
    let model_id = s
        .voice_assistant_model_id
        .clone()
        .filter(|x| x == audio_models::ONLINE_VOICE_MODEL_ID || find_spec(x).is_some())
        .unwrap_or_else(|| default_id.to_string());

    let rt = dl_runtime().lock().unwrap();
    let target_dl_id = rt.active_download_model.clone().unwrap_or_else(|| model_id.clone());
    let target_spec = find_spec(&target_dl_id).unwrap_or_else(|| voice_model_specs().remove(0));

    let cur_installed = if model_id == audio_models::ONLINE_VOICE_MODEL_ID {
        online_available
    } else {
        find_spec(&model_id).map(|sp| is_installed(&sp)).unwrap_or(false)
    };
    let partial_spec = voice_model_specs()
        .into_iter()
        .find(|sp| !is_installed(sp) && part_bytes(sp) > 0);
    let active_spec = if rt.downloading {
        target_spec
    } else if let Some(ps) = partial_spec.as_ref() {
        ps.clone()
    } else {
        target_spec
    };

    let has_partial = !is_installed(&active_spec) && part_bytes(&active_spec) > 0;
    let downloaded_bytes = if is_installed(&active_spec) {
        local_bytes(&active_spec)
    } else if rt.downloading {
        rt.downloaded_bytes.max(part_bytes(&active_spec))
    } else {
        part_bytes(&active_spec)
    };
    let probed_total = rt.probed_sizes.get(active_spec.id).and_then(|x| *x);
    let total_bytes = if rt.total_bytes > 0 && rt.downloading {
        rt.total_bytes
    } else {
        probed_total.unwrap_or(active_spec.approx_bytes)
    };
    let progress_pct = if is_installed(&active_spec) {
        100.0
    } else if total_bytes > 0 {
        ((downloaded_bytes as f64 / total_bytes as f64) * 100.0).clamp(0.0, 99.9) as f32
    } else {
        0.0
    };

    let models = voice_model_specs()
        .into_iter()
        .map(|sp| {
            let inst = is_installed(&sp);
            let lb = local_bytes(&sp);
            let probed_opt = rt.probed_sizes.get(sp.id).cloned();
            let (probed, available, remote_bytes) = if !sp.downloadable {
                (true, false, 0)
            } else if let Some(sz_opt) = probed_opt {
                let rbytes = sz_opt.filter(|&n| n > 1_000_000).unwrap_or(sp.approx_bytes);
                (true, sz_opt.is_some(), rbytes)
            } else {
                (false, true, sp.approx_bytes)
            };
            let size_mb = if !sp.downloadable {
                "Soon".to_string()
            } else {
                format!("{:.0} MB", (remote_bytes as f64) / (1024.0 * 1024.0))
            };
            VoiceModelOption {
                id: sp.id.to_string(),
                lang: sp.lang.to_string(),
                langs: sp.langs.iter().map(|s| s.to_string()).collect(),
                name: sp.name.to_string(),
                desc: sp.desc.to_string(),
                size_mb,
                placeholder: !sp.downloadable,
                downloadable: sp.downloadable,
                installed: inst,
                local_bytes: lb,
                remote_bytes,
                probed,
                available,
            }
        })
        .collect();

    let (listening, device, kws_err) = if let Ok(guard) = manager().lock() {
        if let Some(ref w) = guard.worker {
            (w.error.is_none() && !w.stop.load(Ordering::Relaxed), w.device.clone(), w.error.clone())
        } else {
            (false, None, None)
        }
    } else {
        (false, None, None)
    };

    VoiceStatusPayload {
        enabled,
        listening,
        device,
        error: rt.error.clone().or(kws_err),
        model_id,
        activation_mode: s.voice_activation_mode(),
        ptt_hotkey: s.voice_ptt_hotkey(),
        active_download_model: Some(active_spec.id.to_string()),
        installed: cur_installed,
        downloading: rt.downloading,
        paused: rt.paused || (!rt.downloading && has_partial),
        has_partial,
        downloaded_bytes,
        total_bytes,
        progress_pct,
        online_available,
        online_label,
        models,
    }
}

fn spawn_download_task(model_id: String) {
    let Some(spec) = find_spec(&model_id) else { return; };
    if !spec.downloadable {
        return;
    }
    let pause_flag = Arc::new(AtomicBool::new(false));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut rt = dl_runtime().lock().unwrap();
        if rt.downloading {
            return;
        }
        rt.active_download_model = Some(spec.id.to_string());
        rt.downloading = true;
        rt.paused = false;
        rt.error = None;
        rt.downloaded_bytes = part_bytes(&spec);
        rt.total_bytes = rt.probed_sizes.get(spec.id).and_then(|x| *x).unwrap_or(spec.approx_bytes);
        rt.pause_flag = Some(pause_flag.clone());
        rt.cancel_flag = Some(cancel_flag.clone());
    }

    tokio::spawn(async move {
        let dir = voice_models_dir();
        if let Err(e) = fs::create_dir_all(&dir) {
            let mut rt = dl_runtime().lock().unwrap();
            rt.downloading = false;
            rt.error = Some(format!("Failed to create voice models dir: {e}"));
            return;
        }
        let part_p = part_path_for(&spec);
        let final_p = model_path_for(&spec);
        let existing = fs::metadata(&part_p).map(|m| m.len()).unwrap_or(0);

        let client = crate::storage::create_http_client();
        let mut req = client.get(spec.url);
        if existing > 0 {
            req = req.header("Range", format!("bytes={existing}-"));
        }
        let resp = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                let mut rt = dl_runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = true;
                rt.error = Some(format!("Download request failed: {e}"));
                return;
            }
        };

        let status = resp.status();
        let mut offset = 0u64;
        if status == reqwest::StatusCode::PARTIAL_CONTENT {
            offset = existing;
        } else if status.as_u16() == 416 && existing > 0 {
            let _ = fs::rename(&part_p, &final_p);
            let mut s = crate::storage::read_settings();
            s.voice_assistant_model_id = Some(spec.id.to_string());
            s.voice_assistant_enabled = Some(true);
            crate::storage::write_settings(&s);
            sync_with_settings(&s);
            let mut rt = dl_runtime().lock().unwrap();
            rt.downloading = false;
            rt.paused = false;
            return;
        } else if !status.is_success() {
            let mut rt = dl_runtime().lock().unwrap();
            rt.downloading = false;
            rt.paused = true;
            rt.error = Some(format!("Download HTTP {status}"));
            return;
        }

        let content_len = resp.content_length().unwrap_or(0);
        let total = if offset > 0 && content_len > 0 {
            offset + content_len
        } else if content_len > 0 {
            content_len
        } else {
            spec.approx_bytes
        };
        {
            let mut rt = dl_runtime().lock().unwrap();
            rt.downloaded_bytes = offset;
            rt.total_bytes = total;
        }

        let mut file = match if offset > 0 {
            OpenOptions::new().create(true).append(true).open(&part_p)
        } else {
            OpenOptions::new().create(true).write(true).truncate(true).open(&part_p)
        } {
            Ok(f) => f,
            Err(e) => {
                let mut rt = dl_runtime().lock().unwrap();
                rt.downloading = false;
                rt.error = Some(format!("File open error: {e}"));
                return;
            }
        };

        let mut stream = resp.bytes_stream();
        let mut cur_bytes = offset;
        while let Some(chunk_res) = stream.next().await {
            if cancel_flag.load(Ordering::Relaxed) {
                drop(file);
                let _ = fs::remove_file(&part_p);
                let mut rt = dl_runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = false;
                rt.downloaded_bytes = 0;
                return;
            }
            if pause_flag.load(Ordering::Relaxed) {
                let _ = file.flush();
                let mut rt = dl_runtime().lock().unwrap();
                rt.downloading = false;
                rt.paused = true;
                return;
            }
            match chunk_res {
                Ok(bytes) => {
                    if let Err(e) = file.write_all(&bytes) {
                        let mut rt = dl_runtime().lock().unwrap();
                        rt.downloading = false;
                        rt.paused = true;
                        rt.error = Some(format!("Disk write error: {e}"));
                        return;
                    }
                    cur_bytes += bytes.len() as u64;
                    let mut rt = dl_runtime().lock().unwrap();
                    rt.downloaded_bytes = cur_bytes;
                }
                Err(e) => {
                    let _ = file.flush();
                    let mut rt = dl_runtime().lock().unwrap();
                    rt.downloading = false;
                    rt.paused = true;
                    rt.error = Some(format!("Stream error: {e}"));
                    return;
                }
            }
        }

        let _ = file.flush();
        drop(file);
        // Decompress .tzf.gz stream into final .tzf file for tinyasr.
        let decomp_res = (|| -> Result<u64, String> {
            let gz_file = fs::File::open(&part_p).map_err(|e| format!("open gz: {e}"))?;
            let mut decoder = flate2::read::GzDecoder::new(gz_file);
            let mut out_file = fs::File::create(&final_p).map_err(|e| format!("create model: {e}"))?;
            let n = std::io::copy(&mut decoder, &mut out_file).map_err(|e| format!("decompress: {e}"))?;
            let _ = out_file.flush();
            let _ = fs::remove_file(&part_p);
            Ok(n)
        })();
        let final_size = match decomp_res {
            Ok(n) => n,
            Err(e) => {
                let mut rt = dl_runtime().lock().unwrap();
                rt.downloading = false;
                rt.error = Some(format!("Finalize error: {e}"));
                return;
            }
        };
        // Ensure Silero VAD (silero_vad.onnx) is present for tinyasr.
        if !is_vad_installed() {
            match client.get(TINYASR_VAD_URL).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(gz_bytes) = resp.bytes().await {
                        let mut decoder = flate2::read::GzDecoder::new(&gz_bytes[..]);
                        if let Ok(mut vf) = fs::File::create(vad_path()) {
                            let _ = std::io::copy(&mut decoder, &mut vf);
                            let _ = vf.flush();
                        }
                    }
                }
                _ => {}
            }
        }
        cur_bytes = final_size;

        let mut s = crate::storage::read_settings();
        s.voice_assistant_model_id = Some(spec.id.to_string());
        s.voice_assistant_enabled = Some(true);
        crate::storage::write_settings(&s);
        sync_with_settings(&s);

        let mut rt = dl_runtime().lock().unwrap();
        rt.downloading = false;
        rt.paused = false;
        rt.downloaded_bytes = cur_bytes;
        rt.total_bytes = cur_bytes;
    });
}

pub async fn get_voice_status() -> Json<VoiceStatusPayload> {
    let s = crate::storage::read_settings();
    Json(current_status(&s))
}

pub async fn probe_voice_models() -> Json<VoiceStatusPayload> {
    let client = crate::storage::create_http_client();
    for sp in voice_model_specs() {
        if !sp.downloadable {
            continue;
        }
        let already = dl_runtime().lock().unwrap().probed_sizes.contains_key(sp.id);
        if already {
            continue;
        }
        let sz_opt = match client.head(sp.url).send().await {
            Ok(r) if r.status().is_success() || r.status().is_redirection() => {
                r.content_length().filter(|&n| n > 1_000_000).or(Some(sp.approx_bytes))
            }
            _ => Some(sp.approx_bytes),
        };
        dl_runtime().lock().unwrap().probed_sizes.insert(sp.id.to_string(), sz_opt);
    }
    let s = crate::storage::read_settings();
    Json(current_status(&s))
}

pub async fn start_voice_download(Json(req): Json<VoiceDownloadStartReq>) -> Json<VoiceStatusPayload> {
    let mut s = crate::storage::read_settings();
    if req.model_id == audio_models::ONLINE_VOICE_MODEL_ID {
        if s.is_transcription_model_active() {
            s.voice_assistant_model_id = Some(audio_models::ONLINE_VOICE_MODEL_ID.to_string());
            s.voice_assistant_enabled = Some(true);
            s.voice_auto_disabled_by_transcription = Some(false);
            crate::storage::write_settings(&s);
            sync_with_settings(&s);
        }
        return Json(current_status(&s));
    }
    if let Some(sp) = find_spec(&req.model_id) {
        if !sp.downloadable {
            // Disabled (Coming soon) language model
            return Json(current_status(&s));
        }
        s.voice_assistant_model_id = Some(sp.id.to_string());
        s.voice_auto_disabled_by_transcription = Some(false);
        if is_installed(&sp) {
            s.voice_assistant_enabled = Some(true);
            crate::storage::write_settings(&s);
            sync_with_settings(&s);
            return Json(current_status(&s));
        }
        crate::storage::write_settings(&s);
        spawn_download_task(sp.id.to_string());
    }
    Json(current_status(&s))
}

pub async fn pause_voice_download() -> Json<VoiceStatusPayload> {
    {
        let mut rt = dl_runtime().lock().unwrap();
        if let Some(ref f) = rt.pause_flag {
            f.store(true, Ordering::Relaxed);
        }
        rt.paused = true;
    }
    let s = crate::storage::read_settings();
    Json(current_status(&s))
}

pub async fn resume_voice_download(body: Option<Json<VoiceDownloadResumeReq>>) -> Json<VoiceStatusPayload> {
    let s = crate::storage::read_settings();
    let req_mid = body.and_then(|b| b.0.model_id);
    let partial_id = voice_model_specs()
        .into_iter()
        .find(|sp| !is_installed(sp) && part_bytes(sp) > 0)
        .map(|sp| sp.id.to_string());
    let mid = req_mid
        .or_else(|| dl_runtime().lock().unwrap().active_download_model.clone())
        .or(partial_id)
        .or(s.voice_assistant_model_id.clone())
        .unwrap_or_else(|| "voice-fa-base".to_string());
    spawn_download_task(mid);
    Json(current_status(&s))
}

pub async fn cancel_voice_download() -> Json<VoiceStatusPayload> {
    {
        let mut rt = dl_runtime().lock().unwrap();
        if let Some(ref f) = rt.cancel_flag {
            f.store(true, Ordering::Relaxed);
        }
        rt.downloading = false;
        rt.paused = false;
        rt.downloaded_bytes = 0;
        rt.error = None;
    }
    for sp in voice_model_specs() {
        if sp.downloadable {
            let _ = fs::remove_file(part_path_for(&sp));
        }
    }
    let s = crate::storage::read_settings();
    Json(current_status(&s))
}

pub async fn toggle_voice_assistant(Json(req): Json<VoiceToggleReq>) -> Json<VoiceStatusPayload> {
    let mut s = crate::storage::read_settings();
    if let Some(mid) = req.model_id.map(|m| m.trim().to_string()).filter(|m| find_spec(m).is_some()) {
        s.voice_assistant_model_id = Some(mid);
    }
    s.voice_assistant_enabled = Some(req.enabled);
    s.voice_auto_disabled_by_transcription = Some(false);
    crate::storage::write_settings(&s);
    sync_with_settings(&s);
    Json(current_status(&s))
}

pub async fn set_voice_activation(Json(req): Json<VoiceActivationReq>) -> Json<VoiceStatusPayload> {
    let mut s = crate::storage::read_settings();
    let mode = if req.mode.trim().eq_ignore_ascii_case("ptt") {
        "ptt"
    } else {
        "wake"
    };
    s.voice_activation_mode = Some(mode.to_string());
    if let Some(hk) = req.hotkey {
        let trimmed = hk.trim().to_string();
        let part_count = trimmed.split('+').filter(|p| !p.trim().is_empty()).count();
        if !trimmed.is_empty() && part_count <= 2 && !is_forbidden_ptt_combo(&trimmed) {
            s.voice_ptt_hotkey = Some(trimmed);
        }
    }
    crate::storage::write_settings(&s);
    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
    PTT_CFG_DIRTY.store(true, Ordering::SeqCst);
    Json(current_status(&s))
}

#[derive(Deserialize)]
pub struct VoicePttSuspendReq {
    pub suspended: bool,
}

pub async fn set_voice_ptt_suspended(Json(req): Json<VoicePttSuspendReq>) -> Json<serde_json::Value> {
    if !req.suspended {
        PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
    }
    PTT_SUSPENDED.store(req.suspended, Ordering::SeqCst);
    Json(serde_json::json!({ "ok": true, "suspended": req.suspended }))
}

pub fn subscribe_events() -> broadcast::Receiver<serde_json::Value> {
    manager().lock().unwrap().tx.subscribe()
}

#[derive(serde::Deserialize)]
pub struct VoiceStreamTargetReq {
    pub in_compose: bool,
}

pub async fn set_voice_stream_target(Json(req): Json<VoiceStreamTargetReq>) -> Json<serde_json::Value> {
    VOICE_STREAM_IN_COMPOSE.store(req.in_compose, Ordering::SeqCst);
    Json(serde_json::json!({ "ok": true, "in_compose": req.in_compose }))
}

pub async fn cancel_voice_utterance() -> Json<serde_json::Value> {
    UTTERANCE_CANCELLED.store(true, Ordering::SeqCst);
    UTTERANCE_ACTIVE.store(false, Ordering::SeqCst);
    VOICE_STREAM_IN_COMPOSE.store(false, Ordering::SeqCst);
    UTTERANCE_GEN.fetch_add(1, Ordering::SeqCst);
    PTT_REQUIRE_RELEASE.store(true, Ordering::SeqCst);
    if let Ok(guard) = manager().lock() {
        let _ = guard.tx.send(serde_json::json!({
            "ev": "voice_done",
            "accepted": false,
            "cancelled": true,
            "ts": crate::sessions::now_ms()
        }));
    }
    Json(serde_json::json!({ "ok": true }))
}

pub async fn voice_overlay_html() -> axum::response::Html<&'static str> {
    axum::response::Html(include_str!("overlay.html"))
}

pub async fn voice_events_sse() -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = {
        let guard = manager().lock().unwrap();
        guard.tx.subscribe()
    };
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(val) => {
                    return Some((Ok::<SseEvent, Infallible>(SseEvent::default().data(val.to_string())), rx));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_sess(id: &str, name: &str) -> crate::sessions::SessionMeta {
        crate::sessions::SessionMeta {
            id: id.to_string(),
            name: name.to_string(),
            created_ms: 0,
            updated_ms: 0,
            archived: false,
            folder: None,
            archived_ms: None,
            project: None,
            pinned: None,
            pinned_ms: None,
            auto_named: None,
        }
    }

    #[test]
    fn voice_intent_session_routing_persian_and_english() {
        let sessions = vec![
            mk_sess("s1", "Test"),
            mk_sess("s2", "طراحی رابط"),
            mk_sess("s3", "Backend"),
            mk_sess("s4", "Midnight Oil"),
        ];

        match classify_voice_intent_with_sessions("fa", "برو به سشن تست", &sessions) {
            VoiceRouteOutcome::SwitchSession { target_session_id } => {
                assert_eq!(target_session_id, "s1");
            }
            other => panic!("expected SwitchSession s1, got {other:?}"),
        }

        match classify_voice_intent_with_sessions("fa", "سشن بک اند رو باز کن", &sessions) {
            VoiceRouteOutcome::SwitchSession { target_session_id } => {
                assert_eq!(target_session_id, "s3");
            }
            other => panic!("expected SwitchSession s3, got {other:?}"),
        }

        match classify_voice_intent_with_sessions(
            "fa",
            "برو به سشن طراحی رابط و بگو دکمه ذخیره رو بزرگتر کنه",
            &sessions,
        ) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id.as_deref(), Some("s2"));
                assert!(!text.is_empty() && !text.contains("طراحی رابط"), "text={text:?}");
            }
            other => panic!("expected Compose s2, got {other:?}"),
        }

        match classify_voice_intent_with_sessions(
            "en",
            "switch to session midnight oil and tell it to fix the failing tests",
            &sessions,
        ) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id.as_deref(), Some("s4"));
                assert!(text.contains("fix the failing tests"), "text={text:?}");
            }
            other => panic!("expected Compose s4, got {other:?}"),
        }

        // Non-command / noise text falls back to COMPOSE_CURRENT (current session).
        match classify_voice_intent_with_sessions("en", "uh huh testing mic", &sessions) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id, None);
                assert_eq!(text, "uh huh testing mic");
            }
            other => panic!("expected Compose fallback for noise, got {other:?}"),
        }
    }

    #[test]
    fn voice_repeated_transcript_opens_sessions_tab_instead_of_sending() {
        let sessions = vec![
            mk_sess("s1", "Test"),
            mk_sess("s2", "طراحی رابط"),
            mk_sess("s3", "Backend"),
            mk_sess("s4", "Midnight Oil"),
            mk_sess("s5", "حذف دست آبی"),
        ];

        // Real failing STT output: a repetition loop with the first repetition cut mid-phrase.
        let rep = "ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز کن تب سیشن ها رو باز ک";
        match classify_voice_intent_with_sessions("fa", rep, &sessions) {
            VoiceRouteOutcome::OpenTab { tab } => assert_eq!(tab, "sessions"),
            other => panic!("expected OpenTab sessions for repeated loop, got {other:?}"),
        }

        match classify_voice_intent_with_sessions(
            "fa",
            "تب سیشن ها رو باز کن تب سیشن ها رو باز کن",
            &sessions,
        ) {
            VoiceRouteOutcome::OpenTab { tab } => assert_eq!(tab, "sessions"),
            other => panic!("expected OpenTab sessions for doubled phrase, got {other:?}"),
        }

        // Filler tokens must never be accepted as a target session name.
        assert!(!slot_name_plausible("ها"));
        assert!(!slot_name_plausible("تب"));
        assert!(!slot_name_plausible("سشن"));
        assert!(slot_name_plausible("طراحی رابط"));
        assert!(slot_name_plausible("Backend"));

        // Repeated routing utterances collapse to the canonical phrase with a clean payload.
        let send = "برو به سشن طراحی رابط و بگو دکمه ذخیره رو بزرگتر کنه";
        match classify_voice_intent_with_sessions(
            "fa",
            &format!("{send} {send}"),
            &sessions,
        ) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id.as_deref(), Some("s2"));
                assert_eq!(text, "دکمه ذخیره رو بزرگتر کنه");
            }
            other => panic!("expected Compose s2 for repeated send, got {other:?}"),
        }
        match classify_voice_intent_with_sessions(
            "fa",
            "برو به سشن طراحی رابط برو به سشن طراحی رابط",
            &sessions,
        ) {
            VoiceRouteOutcome::SwitchSession { target_session_id } => {
                assert_eq!(target_session_id, "s2");
            }
            other => panic!("expected SwitchSession s2 for repeated switch, got {other:?}"),
        }
        let en_send = "switch to session midnight oil and tell it to fix the failing tests";
        match classify_voice_intent_with_sessions(
            "en",
            &format!("{en_send} {en_send}"),
            &sessions,
        ) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id.as_deref(), Some("s4"));
                assert_eq!(text, "fix the failing tests");
            }
            other => panic!("expected Compose s4 for repeated en send, got {other:?}"),
        }
    }

    #[test]
    fn voice_commands_with_free_text_and_learned_hard_negatives() {
        let sessions = vec![
            mk_sess("s1", "Test"),
            mk_sess("s2", "طراحی رابط"),
            mk_sess("s3", "Backend"),
            mk_sess("s4", "Midnight Oil"),
        ];

        // Commands with a free-form tail stay commands.
        match classify_voice_intent_with_sessions(
            "fa",
            "تب ترمینال رو باز کن و لیست فایل های موجود رو بگیر",
            &sessions,
        ) {
            VoiceRouteOutcome::OpenTab { tab } => assert_eq!(tab, "terminal"),
            other => panic!("expected OpenTab terminal, got {other:?}"),
        }
        match classify_voice_intent_with_sessions(
            "en",
            "open the terminal tab and list all files",
            &sessions,
        ) {
            VoiceRouteOutcome::OpenTab { tab } => assert_eq!(tab, "terminal"),
            other => panic!("expected OpenTab terminal, got {other:?}"),
        }

        // Session commands.
        match classify_voice_intent_with_sessions("fa", "به سشن طراحی رابط سوییچ کن", &sessions) {
            VoiceRouteOutcome::SwitchSession { target_session_id } => {
                assert_eq!(target_session_id, "s2");
            }
            other => panic!("expected SwitchSession s2, got {other:?}"),
        }
        match classify_voice_intent_with_sessions("fa", "سشن جدید بساز", &sessions) {
            VoiceRouteOutcome::NewSession => {}
            other => panic!("expected NewSession, got {other:?}"),
        }
        match classify_voice_intent_with_sessions(
            "en",
            "switch to session midnight oil and tell it to fix the failing tests",
            &sessions,
        ) {
            VoiceRouteOutcome::Compose { text, target_session_id } => {
                assert_eq!(target_session_id.as_deref(), Some("s4"));
                assert_eq!(text, "fix the failing tests");
            }
            other => panic!("expected Compose s4, got {other:?}"),
        }

        // Hard negatives learned as COMPOSE_CURRENT must stay in the current session.
        for text in [
            "سشن کاربر توی ردیس چطور ذخیره میشه؟",
            "یه تابع بنویس که پیام رو به صف ارسال کنه",
            "پروژه من چرا بیلد نمیشه",
            "چطور تب تنظیمات رو باز کنم؟",
            "چطور یه سرور ام‌سی‌پی بسازم و به ایجنت وصل کنم؟",
        ] {
            match classify_voice_intent_with_sessions("fa", text, &sessions) {
                VoiceRouteOutcome::Compose { text: got, target_session_id } => {
                    assert_eq!(target_session_id, None, "text={text:?}");
                    assert_eq!(got, text);
                }
                other => panic!("expected Compose current for {text:?}, got {other:?}"),
            }
        }
        for text in [
            "Write a terminal command to find large log files",
            "How do I create a new session token securely in JWT?",
        ] {
            match classify_voice_intent_with_sessions("en", text, &sessions) {
                VoiceRouteOutcome::Compose { text: got, target_session_id } => {
                    assert_eq!(target_session_id, None, "text={text:?}");
                    assert_eq!(got, text);
                }
                other => panic!("expected Compose current for {text:?}, got {other:?}"),
            }
        }
    }
}
