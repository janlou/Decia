use std::fs;
use std::io::Write;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioModelEntry {
    pub id: String,      // "{prov_id}::{model}"
    pub prov_id: String,
    pub model: String,
    /// "pending" | "transcription" | "speech" | "realtime"
    #[serde(default = "default_audio_kind")]
    pub kind: String,
    #[serde(default)]
    pub validating: bool,
}

fn default_audio_kind() -> String {
    "pending".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_proxy_proto")]
    pub protocol: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: Option<u16>,
}

fn default_proxy_proto() -> String {
    "http".to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Settings {
    pub maximized: Option<bool>,
    #[serde(default, skip_serializing)]
    pub qwen_api_key: String,
    #[serde(default, skip_serializing)]
    pub qwen_host: Option<String>,
    #[serde(default, skip_serializing)]
    pub lmstudio_host: Option<String>,
    #[serde(default, skip_serializing)]
    pub openrouter_api_key: String,
    #[serde(default, skip_serializing)]
    pub openrouter_jev_model: Option<String>,
    #[serde(default, skip_serializing)]
    pub openrouter_llm_model: Option<String>,
    #[serde(alias = "rail_lines")]
    pub chat_minimap_lines: Option<i64>,
    pub agent_retries: Option<i64>,
    pub agent_gate: Option<i64>,
    pub agent_preclear_skip: Option<bool>,
    pub expert_substeps: Option<i64>,
    pub expert_network_retries: Option<i64>,
    pub expert_network_delay: Option<i64>,
    #[serde(default)]
    pub advisor_max_uses: Option<i64>,
    #[serde(default)]
    pub subagents_enabled: Option<bool>,
    #[serde(default)]
    pub access_level: Option<String>,
    pub touch_pan: Option<bool>,
    pub lang: Option<String>,
    pub accent: Option<String>,
    pub theme: Option<String>,
    #[serde(default)]
    pub ui_template: Option<String>,
    #[serde(default)]
    pub font_size: Option<String>,
    #[serde(default)]
    pub reduced_motion: Option<bool>,
    #[serde(default)]
    pub auto_collapse_details: Option<bool>,
    #[serde(default)]
    pub auto_retry_rate_limit: Option<bool>,
    pub diff_auto_apply: Option<bool>,
    pub thinking_effort: Option<String>,
    #[serde(default)]
    pub web_search_enabled: Option<bool>,
    #[serde(default)]
    pub web_fetch_enabled: Option<bool>,
    #[serde(default)]
    pub multi_provider_fallback: Option<bool>,
    #[serde(default)]
    pub semantic_indexing_enabled: Option<bool>,
    #[serde(default)]
    pub semantic_search_enabled: Option<bool>,
    #[serde(default)]
    pub semantic_model_id: Option<String>,
    #[serde(default)]
    pub voice_assistant_enabled: Option<bool>,
    #[serde(default)]
    pub voice_assistant_model_id: Option<String>,
    /// True only when Voice Assistant was auto-disabled because Transcription went off.
    /// Cleared immediately on any manual user toggle or switch to a local model.
    #[serde(default)]
    pub voice_auto_disabled_by_transcription: Option<bool>,
    /// Confidence threshold for the local voice intent classifier (0.0..1.0; default 0.50).
    #[serde(default)]
    pub voice_intent_threshold: Option<f32>,
    #[serde(default)]
    pub voice_activation_mode: Option<String>, // "wake" | "ptt"
    #[serde(default)]
    pub voice_ptt_hotkey: Option<String>, // e.g. "F9", "Ctrl+Space", "RightAlt"
    #[serde(default)]
    pub structural_symbol_search_enabled: Option<bool>,
    #[serde(default)]
    pub auto_healing_enabled: Option<bool>,
    #[serde(default)]
    pub mind_dreaming_enabled: Option<bool>,
    #[serde(default)]
    pub mind_require_approval: Option<bool>,
    #[serde(default)]
    pub browser_automation_enabled: Option<bool>,
    #[serde(default)]
    pub desktop_notifications: Option<bool>,
    #[serde(default)]
    pub notification_sound: Option<bool>,
    #[serde(default)]
    pub notification_volume: Option<u8>,
    #[serde(default)]
    pub voice_widget_enabled: Option<bool>,
    #[serde(default)]
    pub voice_sound_volume: Option<u8>,
    #[serde(default)]
    pub prevent_sleep: Option<bool>,
    #[serde(default)]
    pub keep_in_tray: Option<bool>,
    #[serde(default)]
    pub auto_update_enabled: Option<bool>,
    #[serde(default)]
    pub auto_naming_model: Option<String>,
    /// Configured online transcription model as `"<prov_id>:<model>"`.
    #[serde(default)]
    pub transcription_model: Option<String>,
    /// Configured online speech (TTS) model as `"<prov_id>:<model>"`.
    #[serde(default)]
    pub speech_model: Option<String>,
    /// Playback speed multiplier for Speech (TTS) playback (`1.0`..=`3.0`, default `1.0`).
    #[serde(default)]
    pub speech_speed: Option<f32>,
    /// Audio models pool (transcription / speech / realtime).
    #[serde(default)]
    pub audio_models: Vec<AudioModelEntry>,
    pub providers: Option<Vec<ProviderCfg>>,
    pub mcp_servers: Option<Vec<crate::mcp::McpServerConfig>>,
    #[serde(default)]
    pub disabled_skills: Option<Vec<String>>,
    #[serde(default)]
    pub enabled_builtin_skills: Option<Vec<String>>,
    #[serde(default)]
    pub custom_projects_dir: Option<String>,
    #[serde(default)]
    pub proxy: Option<ProxyConfig>,
    #[serde(default, skip_serializing)]
    pub proxy_enabled: Option<bool>,
    #[serde(default, skip_serializing)]
    pub proxy_protocol: Option<String>,
    #[serde(default, skip_serializing)]
    pub proxy_host: Option<String>,
    #[serde(default, skip_serializing)]
    pub proxy_port: Option<u16>,
}

impl Settings {
    pub fn get_proxy(&self) -> ProxyConfig {
        if let Some(ref p) = self.proxy {
            return p.clone();
        }
        ProxyConfig {
            enabled: self.proxy_enabled.unwrap_or(false),
            protocol: self.proxy_protocol.clone().unwrap_or_else(default_proxy_proto),
            host: self.proxy_host.clone().unwrap_or_default(),
            port: self.proxy_port,
        }
    }

    pub fn is_proxy_enabled(&self) -> bool {
        self.get_proxy().enabled
    }

    pub fn is_prevent_sleep(&self) -> bool {
        self.prevent_sleep.unwrap_or(false)
    }

    #[inline]
    pub fn resolve_lang(&self, msg: &str) -> crate::i18n::Lang {
        if let Some(ref l) = self.lang {
            let l_trimmed = l.trim().to_lowercase();
            if !l_trimmed.is_empty() {
                return crate::i18n::Lang::from_code(&l_trimmed);
            }
        }
        let has_fa_chars = crate::preclear::fold_fa(msg) != msg || msg.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
        if has_fa_chars {
            return crate::i18n::Lang::Fa;
        }
        if msg.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
            return crate::i18n::Lang::Zh;
        }
        if msg.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
            return crate::i18n::Lang::Ru;
        }
        crate::i18n::Lang::En
    }

    pub fn is_fa(&self, msg: &str) -> bool {
        self.resolve_lang(msg) == crate::i18n::Lang::Fa
    }

    pub fn proxy_url(&self) -> Option<String> {
        let p = self.get_proxy();
        if !p.enabled {
            return None;
        }
        let host = p.host.trim();
        if host.is_empty() {
            return None;
        }
        let port = p.port.unwrap_or(0);
        if port == 0 {
            return None;
        }
        let proto = match p.protocol.as_str() {
            "socks5" => "socks5h",
            _ => "http",
        };
        let clean_host = host.trim_start_matches("http://")
            .trim_start_matches("https://")
            .trim_start_matches("socks5://")
            .trim_start_matches("socks5h://");
        Some(format!("{}://{}:{}", proto, clean_host, port))
    }
    pub fn model_provider_retries(&self) -> usize {
        self.expert_network_retries.unwrap_or(10).clamp(1, 50) as usize
    }

    pub fn model_provider_delay_secs(&self) -> u64 {
        self.expert_network_delay.unwrap_or(2).clamp(1, 60) as u64
    }

    pub fn thinking_effort(&self) -> &str {
        match self.thinking_effort.as_deref() {
            Some("low") => "low",
            Some("high") => "high",
            _ => "medium",
        }
    }

    pub fn is_web_search_enabled(&self) -> bool {
        if self.is_browser_automation_enabled() {
            return false;
        }
        self.web_search_enabled.unwrap_or(true)
    }

    pub fn is_web_fetch_enabled(&self) -> bool {
        self.web_fetch_enabled.unwrap_or(true)
    }

    pub fn multi_provider_fallback(&self) -> bool {
        self.multi_provider_fallback.unwrap_or(false)
    }

    pub fn is_semantic_indexing_enabled(&self) -> bool {
        self.semantic_indexing_enabled.unwrap_or(true)
    }

    pub fn is_structural_symbol_search_enabled(&self) -> bool {
        self.structural_symbol_search_enabled.unwrap_or(true)
    }

    pub fn advisor_max_uses(&self) -> usize {
        self.advisor_max_uses.unwrap_or(3).clamp(1, 10) as usize
    }

    pub fn speech_speed(&self) -> f32 {
        let v = self.speech_speed.unwrap_or(1.0);
        if v.is_finite() { v.clamp(1.0, 3.0) } else { 1.0 }
    }

    pub fn is_auto_healing_enabled(&self) -> bool {
        true
    }
    pub fn is_voice_assistant_enabled(&self) -> bool {
        self.voice_assistant_enabled.unwrap_or(false)
    }
    pub fn parsed_transcription_model(&self) -> Option<(String, String)> {
        let raw = self.transcription_model.as_deref()?.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("disable") || raw.eq_ignore_ascii_case("disabled") {
            return None;
        }
        let idx = raw.find(':')?;
        let prov_id = raw[..idx].trim();
        let model = raw[idx + 1..].trim();
        if prov_id.is_empty() || model.is_empty() {
            return None;
        }
        Some((prov_id.to_string(), model.to_string()))
    }
    pub fn is_transcription_model_active(&self) -> bool {
        let Some((prov_id, model)) = self.parsed_transcription_model() else {
            return false;
        };
        let prov_ok = provider_list(self)
            .into_iter()
            .any(|p| p.id == prov_id && crate::providers::is_provider_configured(&p));
        if !prov_ok {
            return false;
        }
        // If present in audio_models pool, ensure it is validated as transcription
        if let Some(entry) = self.audio_models.iter().find(|e| e.prov_id == prov_id && e.model == model) {
            entry.kind == "transcription" && !entry.validating
        } else {
            true
        }
    }
    pub fn parsed_speech_model(&self) -> Option<(String, String)> {
        let raw = self.speech_model.as_deref()?.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("disable") || raw.eq_ignore_ascii_case("disabled") {
            return None;
        }
        let idx = raw.find(':')?;
        let prov_id = raw[..idx].trim();
        let model = raw[idx + 1..].trim();
        if prov_id.is_empty() || model.is_empty() {
            return None;
        }
        Some((prov_id.to_string(), model.to_string()))
    }
    pub fn is_speech_model_active(&self) -> bool {
        let Some((prov_id, model)) = self.parsed_speech_model() else {
            return false;
        };
        let prov_ok = provider_list(self)
            .into_iter()
            .any(|p| p.id == prov_id && crate::providers::is_provider_configured(&p));
        if !prov_ok {
            return false;
        }
        if let Some(entry) = self.audio_models.iter().find(|e| e.prov_id == prov_id && e.model == model) {
            entry.kind == "speech" && !entry.validating
        } else {
            true
        }
    }
    pub fn voice_intent_threshold(&self) -> f32 {
        self.voice_intent_threshold.unwrap_or(0.50).clamp(0.05, 0.99)
    }
    pub fn voice_activation_mode(&self) -> String {
        match self.voice_activation_mode.as_deref() {
            Some("ptt") => "ptt".to_string(),
            _ => "wake".to_string(),
        }
    }
    pub fn voice_ptt_hotkey(&self) -> String {
        self.voice_ptt_hotkey
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("F9")
            .to_string()
    }
    pub fn is_voice_widget_enabled(&self) -> bool {
        self.voice_widget_enabled.unwrap_or(true)
    }
    pub fn voice_sound_volume(&self) -> u8 {
        self.voice_sound_volume.unwrap_or(70).clamp(10, 100)
    }
    pub fn is_subagents_enabled(&self) -> bool {
        self.subagents_enabled.unwrap_or(false)
    }

    pub fn is_browser_automation_enabled(&self) -> bool {
        let ba = self.browser_automation_enabled.unwrap_or(false);
        if ba && self.web_search_enabled == Some(true) {
            return false;
        }
        ba
    }

    pub fn is_dap_enabled(&self) -> bool {
        self.enabled_builtin_skills
            .as_ref()
            .map(|list| list.iter().any(|s| s == "dap"))
            .unwrap_or(false)
    }

    pub fn is_writer_enabled(&self) -> bool {
        self.enabled_builtin_skills
            .as_ref()
            .map(|list| list.iter().any(|s| s == "decia-writer"))
            .unwrap_or(false)
    }

    pub fn keep_in_tray(&self) -> bool {
        self.keep_in_tray.unwrap_or(false)
    }

    /// Unified context & response token budget (strictly >= 8,000 tokens for all models):
    /// - Low: 8,192 tokens (fast, thinking disabled/minimal)
    /// - Medium: 16,384 tokens (balanced, dynamic thinking)
    /// - High: 32,768 tokens (powerful, thinking enabled)
    pub fn response_max_tokens(&self) -> u32 {
        match self.thinking_effort() {
            "low" => 8192,
            "high" => 32768,
            _ => 16384,
        }
    }

    pub fn is_dual_model(&self) -> bool {
        provider_list(self).iter().any(|p| p.active_decision == Some(true))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ProviderCfg {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub decision_model: Option<String>,
    #[serde(default)]
    pub llm_model: Option<String>,
    #[serde(default)]
    pub backup_llm_models: Vec<String>,
    #[serde(default)]
    pub advisor_model: Option<String>,
    #[serde(default)]
    pub active_decision: Option<bool>,
    #[serde(default)]
    pub active_llm: Option<bool>,
    #[serde(default)]
    pub active_advisor: Option<bool>,

    #[serde(default, skip_serializing)]
    pub decision_key: Option<String>,
    #[serde(default, skip_serializing)]
    pub llm_key: Option<String>,
    #[serde(default, skip_serializing)]
    pub decision_host: Option<String>,
    #[serde(default, skip_serializing)]
    pub llm_host: Option<String>,
}

impl ProviderCfg {
    pub fn normalize(&mut self) {
        if self.key.is_none() || self.key.as_deref().unwrap_or("").trim().is_empty() {
            if let Some(ref k) = self.decision_key {
                if !k.trim().is_empty() {
                    self.key = Some(k.clone());
                }
            }
            if self.key.is_none() || self.key.as_deref().unwrap_or("").trim().is_empty() {
                if let Some(ref k) = self.llm_key {
                    if !k.trim().is_empty() {
                        self.key = Some(k.clone());
                    }
                }
            }
        }
        if self.host.is_none() || self.host.as_deref().unwrap_or("").trim().is_empty() {
            if let Some(ref h) = self.decision_host {
                if !h.trim().is_empty() {
                    self.host = Some(h.clone());
                }
            }
            if self.host.is_none() || self.host.as_deref().unwrap_or("").trim().is_empty() {
                if let Some(ref h) = self.llm_host {
                    if !h.trim().is_empty() {
                        self.host = Some(h.clone());
                    }
                }
            }
        }
    }
}

pub fn provider_list(s: &Settings) -> Vec<ProviderCfg> {
    let mut list = if let Some(l) = s.providers.as_ref().filter(|l| !l.is_empty()) {
        l.clone()
    } else {
        let mut out: Vec<ProviderCfg> = Vec::new();
        if !s.qwen_api_key.trim().is_empty() {
            out.push(ProviderCfg {
                id: "alibaba-qwen".to_string(),
                key: Some(s.qwen_api_key.clone()),
                host: s.qwen_host.clone(),
                active_decision: Some(true),
                active_llm: Some(false),
                ..Default::default()
            });
        }
        if !s.openrouter_api_key.trim().is_empty() {
            out.push(ProviderCfg {
                id: "openrouter".to_string(),
                key: Some(s.openrouter_api_key.clone()),
                host: None,
                decision_model: s.openrouter_jev_model.clone(),
                llm_model: s.openrouter_llm_model.clone(),
                active_decision: Some(!out.iter().any(|p| p.active_decision == Some(true))),
                active_llm: Some(true),
                ..Default::default()
            });
        }
        out
    };
    if !list.iter().any(|p| p.id == "lmstudio") {
        list.push(ProviderCfg {
            id: "lmstudio".to_string(),
            host: s.lmstudio_host.clone().or_else(|| Some("http://127.0.0.1:1234".to_string())),
            active_decision: Some(false),
            active_llm: Some(false),
            ..Default::default()
        });
    }
    list
}

pub fn sync_legacy(_s: &mut Settings) {}

pub fn home_dir() -> Option<String> {
    if cfg!(windows) {
        std::env::var("USERPROFILE").ok().filter(|x| !x.trim().is_empty())
            .or_else(|| std::env::var("HOME").ok())
    } else {
        std::env::var("HOME").ok().filter(|x| !x.trim().is_empty())
            .or_else(|| std::env::var("USERPROFILE").ok())
    }
}

pub fn data_dir() -> std::path::PathBuf {
    if let Ok(d) = std::env::var("DECIA_DATA_DIR") {
        let p = std::path::PathBuf::from(d.trim());
        if !d.trim().is_empty() { return p; }
    }
    if cfg!(target_os = "windows") {
        static WIN_DATA_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
        return WIN_DATA_DIR
            .get_or_init(|| {
                if let Ok(cur) = std::env::current_dir() {
                    let s = cur.to_string_lossy();
                    let clean = if let Some(stripped) = s.strip_prefix(r"\\?\") {
                        std::path::PathBuf::from(stripped)
                    } else {
                        cur
                    };
                    return clean;
                }
                std::path::PathBuf::from(".")
            })
            .clone();
    }
    let home = home_dir()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let dir = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support").join("Decia")
    } else {
        home.join(".decia")
    };
    if fs::metadata(dir.join("decia-settings.json")).is_err()
        && fs::metadata("decia-settings.json").is_ok()
    {
        let _ = fs::create_dir_all(&dir);
        let _ = fs::copy("decia-settings.json", dir.join("decia-settings.json"));
        let _ = fs::create_dir_all(dir.join("sessions"));
        if let Ok(rd) = fs::read_dir("sessions") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".jsonl") || n == "index.json" {
                    let _ = fs::copy(
                        std::path::Path::new("sessions").join(&n),
                        dir.join("sessions").join(&n),
                    );
                }
            }
        }
    }
    dir
}

/// Central logs directory inside data_dir().
/// Automatically migrates any legacy `*.log` files sitting directly in data_dir().
pub fn logs_dir() -> std::path::PathBuf {
    static MIGRATED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let base = data_dir();
    let ldir = base.join("logs");
    let _ = fs::create_dir_all(&ldir);
    MIGRATED.get_or_init(|| {
        if let Ok(rd) = fs::read_dir(&base) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() {
                    let is_log = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|e| e.eq_ignore_ascii_case("log"))
                        .unwrap_or(false);
                    if is_log {
                        if let Some(fname) = p.file_name() {
                            let dest = ldir.join(fname);
                            if !dest.exists() {
                                let _ = fs::rename(&p, &dest);
                            }
                        }
                    }
                }
            }
        }
    });
    ldir
}

/// Append a single timestamped line to a file inside `logs_dir()`.
pub fn append_log(file_name: &str, msg: &str) {
    let path = logs_dir().join(file_name);
    let secs = crate::sessions::now_ms() / 1000;
    let line = format!("[{}] {}\n", format_epoch_seconds(secs), msg.trim_end());
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
}

/// Dedicated global logger for debugging LLM prompt cache hit rate.
/// Writes to cache_debug.log in logs_dir().
pub fn log_cache_debug(
    stage: &str,
    model: &str,
    url: &str,
    messages: &[serde_json::Value],
    resp_usage: Option<&serde_json::Value>,
    duration_ms: u64,
) {
    let log_path = logs_dir().join("cache_debug.log");
    let mut file = match fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(f) => f,
        Err(_) => return,
    };

    let now_ts = crate::sessions::now_ms();
    let secs = now_ts / 1000;
    let time_str = format_epoch_seconds(secs);

    let mut sys_len = 0usize;
    let mut sys_preview = String::new();
    let mut user_len = 0usize;
    let mut user_preview = String::new();
    let mut msg_roles: Vec<String> = Vec::new();

    for m in messages {
        let role = m.get("role").and_then(|v| v.as_str()).unwrap_or("unknown");
        let content_str = if let Some(s) = m.get("content").and_then(|v| v.as_str()) {
            s.to_string()
        } else if let Some(arr) = m.get("content").and_then(|v| v.as_array()) {
            arr.iter().filter_map(|p| p.get("text").and_then(|t| t.as_str())).collect::<Vec<_>>().join(" ")
        } else {
            String::new()
        };

        msg_roles.push(format!("{}({}c)", role, content_str.chars().count()));

        if role == "system" && sys_preview.is_empty() {
            sys_len = content_str.chars().count();
            sys_preview = content_str.chars().take(120).collect();
        } else if role == "user" && user_preview.is_empty() {
            user_len = content_str.chars().count();
            user_preview = content_str.chars().take(200).collect();
        }
    }

    let (prompt_toks, cached_toks, comp_toks) = if let Some(u) = resp_usage {
        let p = u.get("prompt_tokens").and_then(|v| v.as_u64());
        let c = u.get("completion_tokens").and_then(|v| v.as_u64());
        let cached = u.get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(|v| v.as_u64())
            .or_else(|| u.get("prompt_cache_hit_tokens").and_then(|v| v.as_u64()))
            .or_else(|| u.get("cache_read_input_tokens").and_then(|v| v.as_u64()));
        (p, cached, c)
    } else {
        (None, None, None)
    };

    let hit_rate_str = match (prompt_toks, cached_toks) {
        (Some(p), Some(c)) if p > 0 => {
            let pct = (c as f64 / p as f64) * 100.0;
            format!("{:.1}% ({}/{} tokens cached)", pct, c, p)
        }
        (Some(p), _) => format!("0.0% (0/{} tokens cached — CACHE MISS)", p),
        _ => "Usage not reported in response".to_string(),
    };

    let raw_usage_str = resp_usage
        .map(|u| u.to_string())
        .unwrap_or_else(|| "null".to_string());

    let entry = format!(
        "================================================================================\n\
         [{time_str}] STAGE: {stage} | MODEL: {model} | DURATION: {duration_ms}ms\n\
         ENDPOINT: {url}\n\
         MESSAGES: [{roles}]\n\
         SYSTEM: len={sys_len} | preview: \"{sys_preview}\"\n\
         USER:   len={user_len} | preview: \"{user_preview}\"\n\
         CACHE HIT RATE: {hit_rate_str}\n\
         COMPLETION TOKENS: {comp_str}\n\
         RAW USAGE: {raw_usage_str}\n",
        time_str = time_str,
        stage = stage,
        model = model,
        duration_ms = duration_ms,
        url = url,
        roles = msg_roles.join(", "),
        sys_len = sys_len,
        sys_preview = sys_preview.replace('\n', " "),
        user_len = user_len,
        user_preview = user_preview.replace('\n', " "),
        hit_rate_str = hit_rate_str,
        comp_str = comp_toks.map(|v| v.to_string()).unwrap_or_else(|| "N/A".to_string()),
        raw_usage_str = raw_usage_str,
    );

    let _ = file.write_all(entry.as_bytes());
}

fn format_epoch_seconds(epoch_secs: u64) -> String {
    let days = epoch_secs / 86400;
    let rem_secs = epoch_secs % 86400;
    let hours = rem_secs / 3600;
    let minutes = (rem_secs % 3600) / 60;
    let seconds = rem_secs % 60;

    let mut year = 1970i64;
    let mut day_count = days as i64;

    loop {
        let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
        let days_in_year = if is_leap { 366 } else { 365 };
        if day_count < days_in_year {
            break;
        }
        day_count -= days_in_year;
        year += 1;
    }

    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let month_days = [
        31, if is_leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31
    ];
    let mut month = 1usize;
    for &md in &month_days {
        if day_count < md {
            break;
        }
        day_count -= md;
        month += 1;
    }
    let day = day_count + 1;

    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC", year, month, day, hours, minutes, seconds)
}

pub fn settings_file() -> std::path::PathBuf {
    data_dir().join("decia-settings.json")
}

pub fn read_settings() -> Settings {
    let mut s = fs::read_to_string(settings_file())
        .ok()
        .and_then(|t| serde_json::from_str::<Settings>(&t).ok())
        .unwrap_or_default();
    let mut migrated_any_key = false;
    if let Some(list) = s.providers.as_mut() {
        for p in list.iter_mut() {
            p.normalize();
            if let Some(raw_k) = p.key.as_ref().map(|k| k.trim()).filter(|k| !k.is_empty()) {
                let plain = crate::crypto::enc_decode_v(raw_k);
                if !plain.trim().is_empty() {
                    let enc = crate::crypto::enc_encode_v(&plain);
                    crate::db::set_provider_key(&p.id, &enc, crate::sessions::now_ms());
                    migrated_any_key = true;
                }
                p.key = None;
            }
        }
    }
    if !s.qwen_api_key.trim().is_empty() {
        let plain = crate::crypto::enc_decode_v(&s.qwen_api_key);
        if !plain.trim().is_empty() {
            crate::db::set_provider_key("alibaba-qwen", &crate::crypto::enc_encode_v(&plain), crate::sessions::now_ms());
            migrated_any_key = true;
        }
        s.qwen_api_key = String::new();
    }
    if !s.openrouter_api_key.trim().is_empty() {
        let plain = crate::crypto::enc_decode_v(&s.openrouter_api_key);
        if !plain.trim().is_empty() {
            crate::db::set_provider_key("openrouter", &crate::crypto::enc_encode_v(&plain), crate::sessions::now_ms());
            migrated_any_key = true;
        }
        s.openrouter_api_key = String::new();
    }
    if migrated_any_key {
        write_settings_json_only(&s);
    }

    // Hydrate decrypted API keys from decia.db into in-memory Settings,
    // transparently re-encrypting any legacy enc:v1 / enc:v2 keys to enc:v3.
    let db_keys = crate::db::get_all_provider_keys();
    if let Some(list) = s.providers.as_mut() {
        for p in list.iter_mut() {
            if let Some(ek) = db_keys.get(&p.id) {
                let plain = crate::crypto::enc_decode_v(ek);
                if !plain.trim().is_empty() {
                    if !crate::crypto::is_current_format(ek) {
                        let upgraded = crate::crypto::enc_encode_v(&plain);
                        if !upgraded.is_empty() {
                            crate::db::set_provider_key(&p.id, &upgraded, crate::sessions::now_ms());
                        }
                    }
                    p.key = Some(plain);
                }
            }
        }
    }

    if s.proxy.is_none() && (s.proxy_enabled.is_some() || s.proxy_host.is_some()) {
        s.proxy = Some(s.get_proxy());
    }
    if s.thinking_effort.is_none() {
        s.thinking_effort = Some("medium".to_string());
    }
    decrypt_settings(s)
}

pub fn decrypt_settings(mut s: Settings) -> Settings {
    if let Some(list) = s.providers.as_mut() {
        for p in list.iter_mut() {
            p.key = p.key.as_ref().map(|k| crate::crypto::enc_decode_v(k));
        }
    }
    s.qwen_api_key = crate::crypto::enc_decode_v(&s.qwen_api_key);
    s.openrouter_api_key = crate::crypto::enc_decode_v(&s.openrouter_api_key);
    s
}

fn write_settings_json_only(s: &Settings) {
    let mut out = s.clone();
    if out.is_browser_automation_enabled() {
        out.web_search_enabled = Some(false);
    } else if out.web_search_enabled == Some(true) {
        out.browser_automation_enabled = Some(false);
    }
    if out.maximized.is_none() {
        out.maximized = Some(LAST_SAVED_MAXIMIZED.load(std::sync::atomic::Ordering::SeqCst));
    }
    // Strip all API keys from decia-settings.json (keys live in decia.db)
    if let Some(list) = out.providers.as_mut() {
        for p in list.iter_mut() {
            p.key = None;
        }
    }
    out.proxy = Some(out.get_proxy());
    out.proxy_enabled = None;
    out.proxy_protocol = None;
    out.proxy_host = None;
    out.proxy_port = None;
    out.qwen_api_key = String::new();
    out.qwen_host = None;
    out.lmstudio_host = None;
    out.openrouter_api_key = String::new();
    out.openrouter_jev_model = None;
    out.openrouter_llm_model = None;

    if let Ok(json) = serde_json::to_string_pretty(&out) {
        let _ = fs::write(settings_file(), json);
    }
}

pub fn write_settings(s: &Settings) {
    let now = crate::sessions::now_ms();
    if let Some(list) = s.providers.as_ref() {
        let present_ids: std::collections::HashSet<&str> = list.iter().map(|p| p.id.as_str()).collect();
        for p in list {
            if let Some(k) = p.key.as_ref().map(|x| x.trim()).filter(|x| !x.is_empty()) {
                let enc = crate::crypto::enc_encode_v(k);
                crate::db::set_provider_key(&p.id, &enc, now);
            } else {
                crate::db::delete_provider_key(&p.id);
            }
        }
        // Clean up keys for removed providers
        for pid in crate::db::get_all_provider_keys().keys() {
            if !present_ids.contains(pid.as_str()) {
                crate::db::delete_provider_key(pid);
            }
        }
    }
    write_settings_json_only(s);
}

pub fn create_http_client_builder() -> reqwest::ClientBuilder {
    let mut builder = reqwest::Client::builder();
    let s = read_settings();
    if let Some(proxy_str) = s.proxy_url() {
        if let Ok(proxy) = reqwest::Proxy::all(&proxy_str) {
            builder = builder.proxy(proxy);
        }
    }
    builder
}

pub fn create_http_client() -> reqwest::Client {
    create_http_client_builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(180))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

static LAST_SAVED_MAXIMIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static INITIALIZED_WINDOW_STATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TRACKING_WINDOW_STATE_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn enable_window_state_tracking() {
    TRACKING_WINDOW_STATE_ENABLED.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn is_keep_in_tray_enabled() -> bool {
    read_settings().keep_in_tray()
}

pub fn is_window_maximized() -> bool {
    let s = read_settings();
    let max = s.maximized.unwrap_or(false);
    LAST_SAVED_MAXIMIZED.store(max, std::sync::atomic::Ordering::SeqCst);
    INITIALIZED_WINDOW_STATE.store(true, std::sync::atomic::Ordering::SeqCst);
    max
}

pub fn set_window_maximized(maximized: bool) {
    if !TRACKING_WINDOW_STATE_ENABLED.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let prev = LAST_SAVED_MAXIMIZED.swap(maximized, std::sync::atomic::Ordering::SeqCst);
    let initialized = INITIALIZED_WINDOW_STATE.load(std::sync::atomic::Ordering::SeqCst);
    if !initialized || prev != maximized {
        INITIALIZED_WINDOW_STATE.store(true, std::sync::atomic::Ordering::SeqCst);
        let mut s = read_settings();
        s.maximized = Some(maximized);
        write_settings(&s);
    }
}
