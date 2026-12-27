//! Audio model discovery, real lightweight zero/minimal-token validation & classification
//! (`transcription` | `speech` | `realtime`), pool management,
//! and online OpenAI-compatible `/audio/transcriptions` execution.

use axum::Json;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::providers::{
    find_provider_spec, is_provider_configured, normalized_custom_base, resolve_provider_models_url,
    OR_REF,
};
use crate::storage::{provider_list, read_settings, write_settings, AudioModelEntry, ProviderCfg, Settings};

pub const ONLINE_VOICE_MODEL_ID: &str = "voice-online";

fn validation_tokens() -> &'static Mutex<HashMap<String, u64>> {
    static TOKENS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    TOKENS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_validation_token(key: &str) -> u64 {
    let mut map = validation_tokens().lock().unwrap();
    let next = map.get(key).copied().unwrap_or(0) + 1;
    map.insert(key.to_string(), next);
    next
}

fn cancel_validation_token(key: &str) {
    let mut map = validation_tokens().lock().unwrap();
    let next = map.get(key).copied().unwrap_or(0) + 1;
    map.insert(key.to_string(), next);
}

fn is_validation_current(key: &str, token: u64) -> bool {
    let map = validation_tokens().lock().unwrap();
    map.get(key).copied().unwrap_or(0) == token
}

pub fn make_audio_id(prov_id: &str, model: &str) -> String {
    format!("{}::{}", prov_id.trim(), model.trim())
}

pub fn provider_supports_audio_models(prov_id: &str) -> bool {
    matches!(prov_id, "openrouter" | "openai" | "groq" | "mistral")
        || crate::providers::is_custom_openai_id(prov_id)
}

fn resolve_provider_audio_base(p: &ProviderCfg) -> Option<(String, Option<String>, bool)> {
    let spec = find_provider_spec(&p.id);
    let is_or = spec.map(|s| s.is_openrouter).unwrap_or(false);
    let raw_host = p.host.as_deref().unwrap_or("").trim();
    let base = if is_or {
        "https://openrouter.ai/api/v1".to_string()
    } else if !raw_host.is_empty() {
        normalized_custom_base(&p.id, raw_host)
    } else if let Some(sp) = spec {
        if sp.default_base_url.is_empty() {
            return None;
        }
        sp.default_base_url.trim_end_matches('/').to_string()
    } else {
        return None;
    };
    let key = p.key.as_deref().unwrap_or("").trim();
    let auth = if key.is_empty() {
        None
    } else {
        Some(format!("Bearer {}", key))
    };
    Some((base, auth, is_or))
}

fn classify_by_name(model_id: &str) -> Option<&'static str> {
    let m = model_id.to_lowercase();
    if m.contains("realtime") || m.contains("live-stt") || m.contains("streaming-stt") {
        return Some("realtime");
    }
    if (m.contains("tts")
        || m.contains("speech")
        || m.contains("playai")
        || m.contains("orpheus")
        || m.contains("kokoro")
        || m.contains("voice-1")
        || m.contains("s3-pro")
        || m.contains("s2.1-pro"))
        && !m.contains("stt")
        && !m.contains("transcribe")
        && !m.contains("whisper")
    {
        return Some("speech");
    }
    if m.contains("whisper")
        || m.contains("transcribe")
        || m.contains("stt")
        || m.contains("voxtral")
        || m.contains("scribe")
        || m.contains("deepgram")
        || m.contains("parakeet")
        || m.contains("sensevoice")
        || m.contains("asr")
    {
        return Some("transcription");
    }
    None
}

/// Emit a voice/audio SSE event so both Nodes and Cards views refresh immediately.
pub fn emit_audio_event(payload: serde_json::Value) {
    let _ = crate::kws::voice_event_tx().send(payload);
}

/// Ensure Voice Assistant is disabled if it was using `voice-online` and the
/// transcription model is no longer active. Returns true if it disabled Voice Assistant.
pub fn sync_voice_with_transcription(settings: &mut Settings, emit_notify: bool) -> bool {
    let using_online = settings.voice_assistant_model_id.as_deref() == Some(ONLINE_VOICE_MODEL_ID);
    if settings.is_voice_assistant_enabled() && using_online && !settings.is_transcription_model_active() {
        settings.voice_assistant_enabled = Some(false);
        settings.voice_auto_disabled_by_transcription = Some(true);
        if emit_notify {
            emit_audio_event(serde_json::json!({
                "ev": "voice_disabled_by_transcription",
                "reason": "transcription_disabled",
                "message_en": "Voice Assistant was disabled because the Transcription model was disabled or removed.",
                "message_fa": "دستیار صوتی غیرفعال شد چون مدل Transcription غیرفعال یا حذف شد.",
                "ts": crate::sessions::now_ms()
            }));
        }
        return true;
    }
    false
}

/// If Voice Assistant was previously auto-disabled because Transcription went off
/// (and the user hasn't manually changed Voice settings since), re-enable it now.
pub fn maybe_reenable_voice_on_transcription(settings: &mut Settings) -> bool {
    let auto_off = settings.voice_auto_disabled_by_transcription == Some(true);
    let using_online = settings.voice_assistant_model_id.as_deref() == Some(ONLINE_VOICE_MODEL_ID);
    if auto_off && using_online && settings.is_transcription_model_active() {
        settings.voice_auto_disabled_by_transcription = Some(false);
        settings.voice_assistant_enabled = Some(true);
        emit_audio_event(serde_json::json!({
            "ev": "voice_reenabled_by_transcription",
            "message_en": "Voice Assistant was re-enabled automatically with the online Transcription model.",
            "message_fa": "دستیار صوتی به‌طور خودکار با مدل آنلاین Transcription دوباره فعال شد.",
            "ts": crate::sessions::now_ms()
        }));
        return true;
    }
    false
}

/// Encode 16 kHz mono f32 PCM samples into a standard 16-bit PCM WAV byte buffer.
pub fn encode_pcm16k_to_wav(pcm: &[f32]) -> Vec<u8> {
    let sample_rate: u32 = 16_000;
    let num_channels: u16 = 1;
    let bits_per_sample: u16 = 16;
    let byte_rate: u32 = sample_rate * (num_channels as u32) * (bits_per_sample as u32 / 8);
    let block_align: u16 = num_channels * (bits_per_sample / 8);
    let data_len: u32 = (pcm.len() * 2) as u32;
    let riff_len: u32 = 36 + data_len;

    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_len.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits_per_sample.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in pcm {
        let clamped = s.clamp(-1.0, 1.0);
        let v = (clamped * 32767.0) as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

/// Tiny valid 0.35s 16kHz mono WAV tone for lightweight live transcription probing.
fn probe_wav_bytes() -> Vec<u8> {
    let n = 5600usize; // 0.35s at 16kHz
    let mut pcm = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / 16000.0;
        let env = (t / 0.05).min(1.0) * ((0.35 - t) / 0.05).max(0.0).min(1.0);
        pcm.push(0.08 * env * (2.0 * std::f32::consts::PI * 440.0 * t).sin());
    }
    encode_pcm16k_to_wav(&pcm)
}

async fn send_transcription_request(
    prov: &ProviderCfg,
    model: &str,
    wav_bytes: Vec<u8>,
    lang_hint: Option<&str>,
    timeout_secs: u64,
) -> Result<String, String> {
    let (base, auth, is_or) = resolve_provider_audio_base(prov)
        .ok_or_else(|| format!("Provider '{}' does not have a valid audio endpoint", prov.id))?;
    let url = format!("{}/audio/transcriptions", base.trim_end_matches('/'));

    let boundary = format!("----DeciaAudioBoundary{}", crate::sessions::now_ms());
    let mut body: Vec<u8> = Vec::with_capacity(wav_bytes.len() + 512);
    let push_text = |buf: &mut Vec<u8>, name: &str, val: &str| {
        buf.extend_from_slice(
            format!(
                "--{b}\r\nContent-Disposition: form-data; name=\"{n}\"\r\n\r\n{v}\r\n",
                b = boundary,
                n = name,
                v = val
            )
            .as_bytes(),
        );
    };
    push_text(&mut body, "model", model);
    push_text(&mut body, "response_format", "json");
    if let Some(l) = lang_hint {
        let ll = l.trim().to_lowercase();
        if ll == "fa" || ll == "en" {
            push_text(&mut body, "language", &ll);
        }
    }
    body.extend_from_slice(
        format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
            b = boundary
        )
        .as_bytes(),
    );
    body.extend_from_slice(&wav_bytes);
    body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());

    let client = crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())?;

    let mut req = client
        .post(&url)
        .header("Content-Type", format!("multipart/form-data; boundary={}", boundary))
        .body(body);
    if let Some(a) = auth {
        req = req.header("Authorization", a);
    }
    if is_or {
        req = req
            .header("HTTP-Referer", OR_REF)
            .header("X-OpenRouter-Title", "Decia")
            .header("X-Title", "Decia");
    }

    let resp = req.send().await.map_err(|e| format!("Network error: {}", e))?;
    let status = resp.status();
    let body_txt = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(format!(
            "HTTP {}: {}",
            status.as_u16(),
            body_txt.chars().take(240).collect::<String>()
        ));
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body_txt) {
        if let Some(t) = v.get("text").and_then(|x| x.as_str()) {
            return Ok(t.trim().to_string());
        }
    }
    Ok(body_txt.trim().to_string())
}

fn speech_payload_candidates(prov_id: &str, model: &str, input: &str) -> Vec<serde_json::Value> {
    let m = model.to_lowercase();
    let mut out = Vec::new();
    if prov_id == "groq" || m.contains("orpheus") || m.contains("playai") {
        if m.contains("orpheus") && m.contains("arabic") {
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "fahad", "response_format": "wav" }));
        } else if m.contains("orpheus") {
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "autumn", "response_format": "wav" }));
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "troy", "response_format": "wav" }));
        } else if m.contains("playai") {
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "Fritz-PlayAI", "response_format": "wav" }));
        } else {
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "autumn", "response_format": "wav" }));
            out.push(serde_json::json!({ "model": model, "input": input, "voice": "Fritz-PlayAI", "response_format": "wav" }));
        }
    }
    out.push(serde_json::json!({ "model": model, "input": input, "voice": "alloy", "response_format": "mp3" }));
    out.push(serde_json::json!({ "model": model, "input": input, "voice": "alloy", "response_format": "wav" }));
    out.push(serde_json::json!({ "model": model, "input": input }));
    out
}

/// Real lightweight probe for a `speech` (TTS) model: sends `"Hello"` to `/audio/speech`.
async fn probe_speech_model(prov: &ProviderCfg, model: &str) -> Result<(), String> {
    let (base, auth, is_or) = resolve_provider_audio_base(prov)
        .ok_or_else(|| format!("Provider '{}' does not have a valid audio endpoint", prov.id))?;
    let url = format!("{}/audio/speech", base.trim_end_matches('/'));
    let client = crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(|e| e.to_string())?;

    let mut payloads = speech_payload_candidates(&prov.id, model, "Hello");
    let mut last_err = String::new();
    for payload in payloads.drain(..) {
        let mut req = client.post(&url).json(&payload);
        if let Some(ref a) = auth {
            req = req.header("Authorization", a);
        }
        if is_or {
            req = req
                .header("HTTP-Referer", OR_REF)
                .header("X-OpenRouter-Title", "Decia")
                .header("X-Title", "Decia");
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                let bytes = resp.bytes().await.unwrap_or_default();
                if status.is_success() && bytes.len() > 32 {
                    return Ok(());
                }
                let txt = String::from_utf8_lossy(&bytes).chars().take(220).collect::<String>();
                last_err = format!("HTTP {}: {}", status.as_u16(), txt);
                // Only retry without voice on 400/422 validation errors
                if status.as_u16() != 400 && status.as_u16() != 422 {
                    break;
                }
            }
            Err(e) => {
                last_err = format!("Network error: {}", e);
                break;
            }
        }
    }
    Err(last_err)
}

/// Call the configured online Transcription model (`POST {base_url}/audio/transcriptions`).
pub async fn transcribe_online_pcm16k(pcm: &[f32]) -> Result<String, String> {
    let settings = read_settings();
    let (prov_id, model) = settings
        .parsed_transcription_model()
        .ok_or_else(|| "No transcription model configured".to_string())?;
    let prov = provider_list(&settings)
        .into_iter()
        .find(|p| p.id == prov_id)
        .ok_or_else(|| format!("Provider '{}' not found", prov_id))?;
    if !is_provider_configured(&prov) {
        return Err(format!("Provider '{}' is not configured", prov_id));
    }
    let wav_bytes = encode_pcm16k_to_wav(pcm);
    send_transcription_request(&prov, &model, wav_bytes, settings.lang.as_deref(), 30).await
}

// ---------- OpenRouter complete audio catalog cache (60s) ----------

struct OrCatalogCache {
    fetched_at: Instant,
    transcription_ids: Vec<String>,
    speech_ids: Vec<String>,
    all_models: Vec<serde_json::Value>,
}

fn or_cache() -> &'static Mutex<Option<OrCatalogCache>> {
    static CACHE: OnceLock<Mutex<Option<OrCatalogCache>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

async fn fetch_openrouter_audio_catalog(
    auth: Option<&str>,
) -> Result<(Vec<String>, Vec<String>, Vec<serde_json::Value>), String> {
    {
        let g = or_cache().lock().unwrap();
        if let Some(ref c) = *g {
            if c.fetched_at.elapsed() < Duration::from_secs(60) {
                return Ok((
                    c.transcription_ids.clone(),
                    c.speech_ids.clone(),
                    c.all_models.clone(),
                ));
            }
        }
    }
    let client = crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(14))
        .build()
        .map_err(|e| e.to_string())?;

    let mut transcription_ids: Vec<String> = Vec::new();
    let mut speech_ids: Vec<String> = Vec::new();
    let mut all_models: Vec<serde_json::Value> = Vec::new();
    let mut seen_t = HashSet::new();
    let mut seen_s = HashSet::new();
    let mut seen_m = HashSet::new();

    let urls: [(&str, &str); 6] = [
        ("https://openrouter.ai/api/v1/audio/transcriptions/models", "t"),
        ("https://openrouter.ai/api/v1/models?output_modalities=transcription", "t"),
        ("https://openrouter.ai/api/v1/audio/speech/models", "s"),
        ("https://openrouter.ai/api/v1/models?output_modalities=speech", "s"),
        ("https://openrouter.ai/api/v1/models?input_modalities=audio", "a"),
        ("https://openrouter.ai/api/v1/models?output_modalities=audio", "a"),
    ];

    let mut any_ok = false;
    for (url, tag) in urls {
        let mut r = client
            .get(url)
            .header("HTTP-Referer", OR_REF)
            .header("X-OpenRouter-Title", "Decia");
        if let Some(a) = auth {
            r = r.header("Authorization", a);
        }
        if let Ok(resp) = r.send().await {
            if resp.status().is_success() {
                any_ok = true;
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = v.get("data").and_then(|x| x.as_array()) {
                        for item in arr {
                            let Some(id) = item.get("id").and_then(|x| x.as_str()) else {
                                continue;
                            };
                            let low = id.to_lowercase();
                            if tag == "t" && seen_t.insert(low.clone()) {
                                transcription_ids.push(id.to_string());
                            } else if tag == "s" && seen_s.insert(low.clone()) {
                                speech_ids.push(id.to_string());
                            }
                            if seen_m.insert(low) {
                                all_models.push(item.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    if !any_ok {
        return Err("Failed to reach OpenRouter audio model catalog".to_string());
    }

    {
        let mut g = or_cache().lock().unwrap();
        *g = Some(OrCatalogCache {
            fetched_at: Instant::now(),
            transcription_ids: transcription_ids.clone(),
            speech_ids: speech_ids.clone(),
            all_models: all_models.clone(),
        });
    }
    Ok((transcription_ids, speech_ids, all_models))
}

fn classify_openrouter_model(
    model_id: &str,
    transcription_ids: &[String],
    speech_ids: &[String],
    all_models: &[serde_json::Value],
) -> Option<&'static str> {
    let target = model_id.trim();
    if transcription_ids.iter().any(|x| x.eq_ignore_ascii_case(target)) {
        return Some("transcription");
    }
    if speech_ids.iter().any(|x| x.eq_ignore_ascii_case(target)) {
        return Some("speech");
    }
    if let Some(item) = all_models.iter().find(|it| {
        it.get("id")
            .and_then(|x| x.as_str())
            .map(|id| id.eq_ignore_ascii_case(target))
            .unwrap_or(false)
    }) {
        let arch = item.get("architecture");
        let in_mods: Vec<String> = arch
            .and_then(|a| a.get("input_modalities"))
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                    .collect()
            })
            .unwrap_or_default();
        let out_mods: Vec<String> = arch
            .and_then(|a| a.get("output_modalities"))
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                    .collect()
            })
            .unwrap_or_default();

        if out_mods.iter().any(|m| m == "transcription") {
            return Some("transcription");
        }
        if out_mods.iter().any(|m| m == "speech") {
            return Some("speech");
        }
        if target.to_lowercase().contains("realtime")
            || (in_mods.iter().any(|m| m == "audio") && target.to_lowercase().contains("stt"))
        {
            return Some("realtime");
        }
        if out_mods.iter().any(|m| m == "audio") {
            return Some("speech");
        }
    }
    classify_by_name(target)
}

/// Real lightweight validation & classification of an audio model for any provider.
/// - `transcription`: sends a tiny 0.35s WAV to `POST {base}/audio/transcriptions`
/// - `speech`: sends `"Hello"` to `POST {base}/audio/speech` and checks audio bytes come back
/// - `realtime`: verifies model exists & provider auth is reachable (WebSocket streaming models cannot be REST-probed)
pub async fn validate_audio_model(prov_id: &str, model_id: &str) -> Result<&'static str, String> {
    let settings = read_settings();
    let prov = provider_list(&settings)
        .into_iter()
        .find(|p| p.id == prov_id)
        .ok_or_else(|| format!("Provider '{}' not found", prov_id))?;
    if !is_provider_configured(&prov) {
        return Err(format!("Provider '{}' has no API key or host configured", prov_id));
    }
    if !provider_supports_audio_models(prov_id) {
        return Err(format!(
            "Provider '{}' does not support standard OpenAI-compatible audio endpoints",
            prov_id
        ));
    }
    let target = model_id.trim();
    if target.is_empty() {
        return Err("Model name is empty".to_string());
    }

    // 1. Infer likely kind from provider catalog / naming
    let mut detected_kind: Option<&'static str> = classify_by_name(target);
    if prov_id == "openrouter" {
        let auth = prov
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(|k| format!("Bearer {}", k));
        if let Ok((t_ids, s_ids, all_models)) = fetch_openrouter_audio_catalog(auth.as_deref()).await {
            if let Some(k) = classify_openrouter_model(target, &t_ids, &s_ids, &all_models) {
                detected_kind = Some(k);
            }
        }
    }

    // 2. Perform real lightweight probe based on detected kind!
    match detected_kind {
        Some("transcription") => {
            send_transcription_request(&prov, target, probe_wav_bytes(), None, 20).await?;
            Ok("transcription")
        }
        Some("speech") => {
            probe_speech_model(&prov, target).await?;
            Ok("speech")
        }
        Some("realtime") => {
            // Realtime STT/Voice models run over WebSockets, so validate connectivity + catalog existence.
            if prov_id == "openrouter" {
                let auth = prov
                    .key
                    .as_deref()
                    .map(str::trim)
                    .filter(|k| !k.is_empty())
                    .map(|k| format!("Bearer {}", k));
                let (t_ids, s_ids, all_models) = fetch_openrouter_audio_catalog(auth.as_deref()).await?;
                let exists = t_ids.iter().any(|x| x.eq_ignore_ascii_case(target))
                    || s_ids.iter().any(|x| x.eq_ignore_ascii_case(target))
                    || all_models.iter().any(|it| {
                        it.get("id")
                            .and_then(|x| x.as_str())
                            .map(|id| id.eq_ignore_ascii_case(target))
                            .unwrap_or(false)
                    });
                if !exists {
                    return Err(format!("Realtime model '{}' not found on OpenRouter.", target));
                }
            }
            Ok("realtime")
        }
        _ => {
            // Unknown name/type: try a real transcription probe first, then speech probe.
            if send_transcription_request(&prov, target, probe_wav_bytes(), None, 15).await.is_ok() {
                return Ok("transcription");
            }
            if probe_speech_model(&prov, target).await.is_ok() {
                return Ok("speech");
            }
            Err(format!(
                "Model '{}' failed live audio probe (not a valid transcription or speech model).",
                target
            ))
        }
    }
}

// ---------- HTTP Handlers ----------

#[derive(Serialize)]
pub struct AudioModelsStatusPayload {
    pub transcription_model: Option<String>,
    pub transcription_active: bool,
    pub speech_model: Option<String>,
    pub speech_active: bool,
    pub speech_speed: f32,
    pub audio_models: Vec<AudioModelEntry>,
}

pub async fn audio_models_status_handler() -> Json<AudioModelsStatusPayload> {
    let s = read_settings();
    Json(AudioModelsStatusPayload {
        transcription_model: s.transcription_model.clone(),
        transcription_active: s.is_transcription_model_active(),
        speech_model: s.speech_model.clone(),
        speech_active: s.is_speech_model_active(),
        speech_speed: s.speech_speed(),
        audio_models: s.audio_models.clone(),
    })
}

#[derive(Deserialize)]
pub struct SetSpeechSpeedReq {
    pub speed: f32,
}

pub async fn set_speech_speed_handler(Json(req): Json<SetSpeechSpeedReq>) -> Json<serde_json::Value> {
    let clamped = if req.speed.is_finite() { req.speed.clamp(1.0, 3.0) } else { 1.0 };
    let rounded = (clamped * 100.0).round() / 100.0;
    let mut s = read_settings();
    s.speech_speed = Some(rounded);
    let _ = write_settings(&s);
    Json(serde_json::json!({
        "ok": true,
        "speech_speed": rounded,
    }))
}

#[derive(Deserialize)]
pub struct AudioListReq {
    pub prov_id: String,
    #[serde(default)]
    pub only_transcription: bool,
}

#[derive(Serialize)]
pub struct DiscoveredAudioModel {
    pub id: String,
    pub kind: String, // "transcription" | "speech" | "realtime"
}

pub async fn audio_models_list_handler(Json(req): Json<AudioListReq>) -> Json<serde_json::Value> {
    let prov_id = req.prov_id.trim();
    if !provider_supports_audio_models(prov_id) {
        return Json(serde_json::json!({ "ok": true, "models": [], "supported": false }));
    }
    let settings = read_settings();
    let Some(prov) = provider_list(&settings).into_iter().find(|p| p.id == prov_id) else {
        return Json(serde_json::json!({ "ok": false, "error": "Provider not found", "models": [] }));
    };
    if !is_provider_configured(&prov) {
        return Json(serde_json::json!({ "ok": false, "error": "Provider not configured", "models": [] }));
    }

    let mut out: Vec<DiscoveredAudioModel> = Vec::new();
    let mut seen = HashSet::new();

    if prov_id == "openrouter" {
        let auth = prov
            .key
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(|k| format!("Bearer {}", k));
        match fetch_openrouter_audio_catalog(auth.as_deref()).await {
            Ok((t_ids, s_ids, all_models)) => {
                for id in &t_ids {
                    if seen.insert(id.to_lowercase()) {
                        out.push(DiscoveredAudioModel {
                            id: id.clone(),
                            kind: "transcription".to_string(),
                        });
                    }
                }
                if !req.only_transcription {
                    for id in &s_ids {
                        if seen.insert(id.to_lowercase()) {
                            out.push(DiscoveredAudioModel {
                                id: id.clone(),
                                kind: "speech".to_string(),
                            });
                        }
                    }
                    for it in &all_models {
                        let Some(id) = it.get("id").and_then(|x| x.as_str()) else {
                            continue;
                        };
                        if seen.contains(&id.to_lowercase()) {
                            continue;
                        }
                        if let Some(k) = classify_openrouter_model(id, &t_ids, &s_ids, &all_models) {
                            seen.insert(id.to_lowercase());
                            out.push(DiscoveredAudioModel {
                                id: id.to_string(),
                                kind: k.to_string(),
                            });
                        }
                    }
                }
            }
            Err(e) => return Json(serde_json::json!({ "ok": false, "error": e, "models": [] })),
        }
    } else if let Some((models_url, auth)) = resolve_provider_models_url(&prov, None) {
        let client = match crate::storage::create_http_client_builder()
            .timeout(Duration::from_secs(12))
            .build()
        {
            Ok(c) => c,
            Err(e) => return Json(serde_json::json!({ "ok": false, "error": e.to_string(), "models": [] })),
        };
        let mut r = client.get(&models_url);
        if let Some(a) = auth {
            r = r.header("Authorization", a);
        }
        match r.send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = v.get("data").and_then(|x| x.as_array()) {
                        for it in arr {
                            let Some(id) = it.get("id").and_then(|x| x.as_str()) else {
                                continue;
                            };
                            if let Some(k) = classify_by_name(id) {
                                if req.only_transcription && k != "transcription" {
                                    continue;
                                }
                                if seen.insert(id.to_lowercase()) {
                                    out.push(DiscoveredAudioModel {
                                        id: id.to_string(),
                                        kind: k.to_string(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            Ok(resp) => {
                return Json(serde_json::json!({
                    "ok": false,
                    "error": format!("HTTP {}", resp.status().as_u16()),
                    "models": []
                }));
            }
            Err(e) => {
                return Json(serde_json::json!({
                    "ok": false,
                    "error": e.to_string(),
                    "models": []
                }));
            }
        }
    }

    out.sort_by(|a, b| a.id.cmp(&b.id));
    Json(serde_json::json!({ "ok": true, "supported": true, "models": out }))
}

#[derive(Deserialize)]
pub struct AudioAddReq {
    pub prov_id: String,
    pub model: String,
    #[serde(default)]
    pub activate_if_transcription: bool,
}

pub async fn audio_models_add_handler(Json(req): Json<AudioAddReq>) -> Json<serde_json::Value> {
    let prov_id = req.prov_id.trim().to_string();
    let model = req.model.trim().to_string();
    if prov_id.is_empty() || model.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Provider and model are required" }));
    }
    let key = make_audio_id(&prov_id, &model);

    if req.activate_if_transcription {
        match validate_audio_model(&prov_id, &model).await {
            Ok(kind) => {
                if kind != "transcription" {
                    return Json(serde_json::json!({
                        "ok": false,
                        "kind": kind,
                        "error": format!("Model '{}' is type '{}', not 'transcription'. Only Transcription models can be activated.", model, kind)
                    }));
                }
                let mut s = read_settings();
                if let Some(e) = s.audio_models.iter_mut().find(|x| x.id == key) {
                    e.kind = kind.to_string();
                    e.validating = false;
                } else {
                    s.audio_models.push(AudioModelEntry {
                        id: key.clone(),
                        prov_id: prov_id.clone(),
                        model: model.clone(),
                        kind: kind.to_string(),
                        validating: false,
                    });
                }
                s.transcription_model = Some(format!("{}:{}", prov_id, model));
                let reenabled = maybe_reenable_voice_on_transcription(&mut s);
                write_settings(&s);
                if reenabled {
                    crate::kws::sync_with_settings(&s);
                }
                emit_audio_event(serde_json::json!({
                    "ev": "audio_models_updated",
                    "status": "ok",
                    "prov_id": prov_id,
                    "model": model,
                    "kind": kind,
                    "transcription_model": s.transcription_model,
                    "speech_model": s.speech_model,
                    "audio_models": s.audio_models,
                    "ts": crate::sessions::now_ms()
                }));
                return Json(serde_json::json!({
                    "ok": true,
                    "kind": kind,
                    "transcription_model": s.transcription_model,
                    "speech_model": s.speech_model,
                    "audio_models": s.audio_models,
                    "voice_reenabled": reenabled
                }));
            }
            Err(err) => {
                // Keep model in the pool even when validation fails (e.g. rate limit / transient error).
                let mut s = read_settings();
                if let Some(e) = s.audio_models.iter_mut().find(|x| x.id == key) {
                    e.validating = false;
                    if e.kind.trim().is_empty() || e.kind == "validating" || e.kind == "pending" {
                        e.kind = "transcription".to_string();
                    }
                } else {
                    s.audio_models.push(AudioModelEntry {
                        id: key.clone(),
                        prov_id: prov_id.clone(),
                        model: model.clone(),
                        kind: "transcription".to_string(),
                        validating: false,
                    });
                }
                write_settings(&s);
                emit_audio_event(serde_json::json!({
                    "ev": "audio_models_updated",
                    "status": "error",
                    "prov_id": prov_id,
                    "model": model,
                    "error": err,
                    "transcription_model": s.transcription_model,
                    "speech_model": s.speech_model,
                    "audio_models": s.audio_models,
                    "ts": crate::sessions::now_ms()
                }));
                return Json(serde_json::json!({
                    "ok": false,
                    "error": err,
                    "audio_models": s.audio_models
                }));
            }
        }
    }

    let token = next_validation_token(&key);
    let mut s = read_settings();
    if let Some(e) = s.audio_models.iter_mut().find(|x| x.id == key) {
        e.kind = "pending".to_string();
        e.validating = true;
    } else {
        s.audio_models.push(AudioModelEntry {
            id: key.clone(),
            prov_id: prov_id.clone(),
            model: model.clone(),
            kind: "pending".to_string(),
            validating: true,
        });
    }
    write_settings(&s);

    let key_bg = key.clone();
    let prov_bg = prov_id.clone();
    let model_bg = model.clone();
    tokio::spawn(async move {
        let res = validate_audio_model(&prov_bg, &model_bg).await;
        if !is_validation_current(&key_bg, token) {
            return;
        }
        let mut s2 = read_settings();
        if !s2.audio_models.iter().any(|x| x.id == key_bg) {
            return;
        }
        match res {
            Ok(kind) => {
                if let Some(e) = s2.audio_models.iter_mut().find(|x| x.id == key_bg) {
                    e.kind = kind.to_string();
                    e.validating = false;
                }
                write_settings(&s2);
                emit_audio_event(serde_json::json!({
                    "ev": "audio_models_updated",
                    "status": "ok",
                    "prov_id": prov_bg,
                    "model": model_bg,
                    "kind": kind,
                    "transcription_model": s2.transcription_model,
                    "audio_models": s2.audio_models,
                    "ts": crate::sessions::now_ms()
                }));
            }
            Err(err) => {
                // Keep the model in the list even on validation error (e.g. rate limit / timeout).
                if let Some(e) = s2.audio_models.iter_mut().find(|x| x.id == key_bg) {
                    e.validating = false;
                    if e.kind.trim().is_empty() || e.kind == "validating" || e.kind == "pending" {
                        let ml = model_bg.to_ascii_lowercase();
                        e.kind = if ml.contains("tts") || ml.contains("speech") || ml.contains("orpheus") || ml.contains("playai") {
                            "speech".to_string()
                        } else if ml.contains("realtime") {
                            "realtime".to_string()
                        } else {
                            "transcription".to_string()
                        };
                    }
                }
                write_settings(&s2);
                emit_audio_event(serde_json::json!({
                    "ev": "audio_models_updated",
                    "status": "error",
                    "prov_id": prov_bg,
                    "model": model_bg,
                    "error": err,
                    "transcription_model": s2.transcription_model,
                    "audio_models": s2.audio_models,
                    "ts": crate::sessions::now_ms()
                }));
            }
        }
    });

    Json(serde_json::json!({
        "ok": true,
        "pending": true,
        "audio_models": s.audio_models,
        "transcription_model": s.transcription_model
    }))
}

#[derive(Deserialize)]
pub struct AudioTestReq {
    pub prov_id: String,
    pub model: String,
}

pub async fn audio_models_test_handler(Json(req): Json<AudioTestReq>) -> Json<serde_json::Value> {
    match validate_audio_model(&req.prov_id, &req.model).await {
        Ok(kind) => Json(serde_json::json!({
            "ok": true,
            "kind": kind,
            "status": 200
        })),
        Err(err) => Json(serde_json::json!({
            "ok": false,
            "error": err,
            "status": 0
        })),
    }
}

#[derive(Deserialize)]
pub struct AudioDeleteReq {
    pub prov_id: String,
    pub model: String,
}

pub async fn audio_models_delete_handler(Json(req): Json<AudioDeleteReq>) -> Json<serde_json::Value> {
    let prov_id = req.prov_id.trim();
    let model = req.model.trim();
    let key = make_audio_id(prov_id, model);
    cancel_validation_token(&key);

    let mut s = read_settings();
    s.audio_models.retain(|x| x.id != key);
    let active_str = format!("{}:{}", prov_id, model);
    if s.transcription_model.as_deref() == Some(active_str.as_str()) {
        s.transcription_model = None;
    }
    if s.speech_model.as_deref() == Some(active_str.as_str()) {
        s.speech_model = None;
    }
    let disabled_voice = sync_voice_with_transcription(&mut s, true);
    write_settings(&s);
    if disabled_voice {
        crate::kws::sync_with_settings(&s);
    }
    emit_audio_event(serde_json::json!({
        "ev": "audio_models_updated",
        "status": "deleted",
        "prov_id": prov_id,
        "model": model,
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models,
        "ts": crate::sessions::now_ms()
    }));
    Json(serde_json::json!({
        "ok": true,
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models,
        "voice_disabled": disabled_voice
    }))
}

#[derive(Deserialize)]
pub struct SetTranscriptionReq {
    #[serde(default)]
    pub prov_id: String,
    #[serde(default)]
    pub model: String,
}

pub async fn set_transcription_model_handler(Json(req): Json<SetTranscriptionReq>) -> Json<serde_json::Value> {
    let prov_id = req.prov_id.trim();
    let model = req.model.trim();
    let mut s = read_settings();

    if prov_id.is_empty() || model.is_empty() {
        s.transcription_model = None;
        let disabled_voice = sync_voice_with_transcription(&mut s, true);
        write_settings(&s);
        if disabled_voice {
            crate::kws::sync_with_settings(&s);
        }
        emit_audio_event(serde_json::json!({
            "ev": "audio_models_updated",
            "status": "ok",
            "transcription_model": s.transcription_model,
            "audio_models": s.audio_models,
            "ts": crate::sessions::now_ms()
        }));
        return Json(serde_json::json!({
            "ok": true,
            "transcription_model": s.transcription_model,
            "audio_models": s.audio_models,
            "voice_disabled": disabled_voice
        }));
    }

    let key = make_audio_id(prov_id, model);
    if let Some(entry) = s.audio_models.iter().find(|x| x.id == key) {
        if entry.validating {
            return Json(serde_json::json!({
                "ok": false,
                "error": "Model is still validating. Please wait."
            }));
        }
        if entry.kind != "transcription" {
            return Json(serde_json::json!({
                "ok": false,
                "error": format!("Only 'transcription' models can be connected here (this model is '{}').", entry.kind)
            }));
        }
    } else {
        match validate_audio_model(prov_id, model).await {
            Ok("transcription") => {
                s.audio_models.push(AudioModelEntry {
                    id: key,
                    prov_id: prov_id.to_string(),
                    model: model.to_string(),
                    kind: "transcription".to_string(),
                    validating: false,
                });
            }
            Ok(other) => {
                return Json(serde_json::json!({
                    "ok": false,
                    "error": format!("Model is '{}', not 'transcription'.", other)
                }));
            }
            Err(e) => return Json(serde_json::json!({ "ok": false, "error": e })),
        }
    }

    s.transcription_model = Some(format!("{}:{}", prov_id, model));
    let reenabled = maybe_reenable_voice_on_transcription(&mut s);
    write_settings(&s);
    if reenabled {
        crate::kws::sync_with_settings(&s);
    }
    emit_audio_event(serde_json::json!({
        "ev": "audio_models_updated",
        "status": "ok",
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models,
        "ts": crate::sessions::now_ms()
    }));
    Json(serde_json::json!({
        "ok": true,
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models,
        "voice_reenabled": reenabled
    }))
}

#[derive(Deserialize)]
pub struct SetSpeechReq {
    #[serde(default)]
    pub prov_id: String,
    #[serde(default)]
    pub model: String,
}

pub async fn set_speech_model_handler(Json(req): Json<SetSpeechReq>) -> Json<serde_json::Value> {
    let prov_id = req.prov_id.trim();
    let model = req.model.trim();
    let mut s = read_settings();

    if prov_id.is_empty() || model.is_empty() {
        s.speech_model = None;
        write_settings(&s);
        emit_audio_event(serde_json::json!({
            "ev": "audio_models_updated",
            "status": "ok",
            "transcription_model": s.transcription_model,
            "speech_model": s.speech_model,
            "audio_models": s.audio_models,
            "ts": crate::sessions::now_ms()
        }));
        return Json(serde_json::json!({
            "ok": true,
            "transcription_model": s.transcription_model,
            "speech_model": s.speech_model,
            "audio_models": s.audio_models
        }));
    }

    let key = make_audio_id(prov_id, model);
    if let Some(entry) = s.audio_models.iter().find(|x| x.id == key) {
        if entry.validating {
            return Json(serde_json::json!({
                "ok": false,
                "error": "Model is still validating. Please wait."
            }));
        }
        if entry.kind != "speech" {
            return Json(serde_json::json!({
                "ok": false,
                "error": format!("Only 'speech' models can be connected here (this model is '{}').", entry.kind)
            }));
        }
    } else {
        match validate_audio_model(prov_id, model).await {
            Ok("speech") => {
                s.audio_models.push(AudioModelEntry {
                    id: key,
                    prov_id: prov_id.to_string(),
                    model: model.to_string(),
                    kind: "speech".to_string(),
                    validating: false,
                });
            }
            Ok(other) => {
                return Json(serde_json::json!({
                    "ok": false,
                    "error": format!("Model is '{}', not 'speech'.", other)
                }));
            }
            Err(e) => return Json(serde_json::json!({ "ok": false, "error": e })),
        }
    }

    s.speech_model = Some(format!("{}:{}", prov_id, model));
    write_settings(&s);
    emit_audio_event(serde_json::json!({
        "ev": "audio_models_updated",
        "status": "ok",
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models,
        "ts": crate::sessions::now_ms()
    }));
    Json(serde_json::json!({
        "ok": true,
        "transcription_model": s.transcription_model,
        "speech_model": s.speech_model,
        "audio_models": s.audio_models
    }))
}

#[derive(Deserialize)]
pub struct SpeechSynthesizeReq {
    pub text: String,
}

fn tts_cache_dir() -> std::path::PathBuf {
    std::env::temp_dir().join("decia_session").join("tts_cache")
}

fn tts_cache_key(prov_id: &str, model: &str, text: &str) -> String {
    // Deterministic 128-bit dual FNV-1a hash + length (zero external deps).
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    let mut len: usize = 0;
    for part in [prov_id.as_bytes(), b":", model.as_bytes(), b":", text.as_bytes()] {
        for &b in part {
            h1 ^= b as u64;
            h1 = h1.wrapping_mul(0x100000001b3);
            h2 ^= b as u64;
            h2 = h2.wrapping_mul(0x9e3779b97f4a7c15);
            len = len.wrapping_add(1);
        }
    }
    format!("{:016x}{:016x}_{:x}", h1, h2, len)
}

/// Synthesize speech audio via the configured Speech model, with OS-temp caching in
/// `<temp_dir>/decia_session/tts_cache/` so replays never hit the online API twice.
pub async fn speech_synthesize_handler(
    Json(req): Json<SpeechSynthesizeReq>,
) -> axum::response::Response {
    use axum::http::{header, StatusCode};
    use axum::response::IntoResponse;

    let clean_text = req.text.trim();
    if clean_text.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "No readable text in this message." })),
        )
            .into_response();
    }
    // Safety cap (~4000 chars) so TTS stays fast & economical.
    let truncated: String = clean_text.chars().take(4000).collect();

    let settings = read_settings();
    let Some((prov_id, model)) = settings.parsed_speech_model() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "No Speech model is configured." })),
        )
            .into_response();
    };
    let Some(prov) = provider_list(&settings).into_iter().find(|p| p.id == prov_id) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": format!("Provider '{}' not found.", prov_id) })),
        )
            .into_response();
    };
    if !is_provider_configured(&prov) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": format!("Provider '{}' is not configured.", prov_id) })),
        )
            .into_response();
    }

    let cache_dir = tts_cache_dir();
    let key = tts_cache_key(&prov_id, &model, &truncated);
    let cache_file = cache_dir.join(format!("{}.mp3", key));
    if let Ok(bytes) = std::fs::read(&cache_file) {
        if bytes.len() > 32 {
            return (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, "audio/mpeg"),
                    (header::CACHE_CONTROL, "private, max-age=86400"),
                ],
                bytes,
            )
                .into_response();
        }
    }

    let Some((base, auth, is_or)) = resolve_provider_audio_base(&prov) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": format!("Provider '{}' has no audio endpoint.", prov_id) })),
        )
            .into_response();
    };
    let url = format!("{}/audio/speech", base.trim_end_matches('/'));
    let client = match crate::storage::create_http_client_builder()
        .timeout(Duration::from_secs(45))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let payloads = speech_payload_candidates(&prov.id, &model, &truncated);
    let mut last_err = "Speech request failed".to_string();
    for payload in payloads {
        let mut r = client.post(&url).json(&payload);
        if let Some(ref a) = auth {
            r = r.header("Authorization", a);
        }
        if is_or {
            r = r
                .header("HTTP-Referer", OR_REF)
                .header("X-OpenRouter-Title", "Decia")
                .header("X-Title", "Decia");
        }
        match r.send().await {
            Ok(resp) => {
                let status = resp.status();
                let ct = resp
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("audio/mpeg")
                    .to_string();
                let bytes = resp.bytes().await.unwrap_or_default();
                if status.is_success() && bytes.len() > 32 {
                    let _ = std::fs::create_dir_all(&cache_dir);
                    let tmp_path = cache_dir.join(format!("{}.tmp", key));
                    if std::fs::write(&tmp_path, &bytes).is_ok() {
                        let _ = std::fs::rename(&tmp_path, &cache_file);
                    }
                    let mime = if ct.starts_with("audio/") { ct } else { "audio/mpeg".to_string() };
                    return (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, mime),
                            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
                        ],
                        bytes.to_vec(),
                    )
                        .into_response();
                }
                let txt = String::from_utf8_lossy(&bytes).chars().take(240).collect::<String>();
                last_err = format!("HTTP {}: {}", status.as_u16(), txt);
                if status.as_u16() != 400 && status.as_u16() != 422 {
                    break;
                }
            }
            Err(e) => {
                last_err = format!("Network error: {}", e);
                break;
            }
        }
    }

    (
        StatusCode::BAD_GATEWAY,
        Json(serde_json::json!({ "ok": false, "error": last_err })),
    )
        .into_response()
}

// ---------- Session Message Bookmarks (SQLite) ----------

#[derive(Deserialize)]
pub struct BookmarksQuery {
    pub session_id: String,
}

pub async fn get_session_bookmarks_handler(
    axum::extract::Query(q): axum::extract::Query<BookmarksQuery>,
) -> Json<serde_json::Value> {
    let sid = q.session_id.trim();
    let keys = if sid.is_empty() {
        Vec::new()
    } else {
        crate::db::list_session_bookmarks(sid)
    };
    Json(serde_json::json!({ "ok": true, "bookmarks": keys }))
}

#[derive(Deserialize)]
pub struct ToggleBookmarkReq {
    pub session_id: String,
    pub msg_key: String,
    pub bookmarked: bool,
}

pub async fn toggle_session_bookmark_handler(
    Json(req): Json<ToggleBookmarkReq>,
) -> Json<serde_json::Value> {
    let sid = req.session_id.trim();
    let mkey = req.msg_key.trim();
    if sid.is_empty() || mkey.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "session_id and msg_key required" }));
    }
    let now = crate::sessions::now_ms();
    match crate::db::set_session_bookmark(sid, mkey, req.bookmarked, now) {
        Ok(_) => Json(serde_json::json!({ "ok": true, "bookmarked": req.bookmarked })),
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e })),
    }
}
