use reqwest::Client;
use crate::storage::{provider_list, ProviderCfg, Settings};

pub const DECISION_MODEL: &str = "decision-model-preview";
pub const DECISION_ENDPOINT: &str = "https://ws-f4ovj13pyjiovvqk.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/systemone";
pub const OPENROUTER_CHAT_ENDPOINT: &str = "https://openrouter.ai/api/v1/chat/completions";
pub const OPENROUTER_DECISION_ENDPOINT: &str = "https://openrouter.ai/api/alpha/decisions";
pub const OR_REF: &str = "https://github.com/janlou/Decia";

#[derive(Debug, Clone, Copy)]
pub struct ProviderSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub default_base_url: &'static str,
    pub default_chat_url: &'static str,
    pub default_models_url: &'static str,
    pub default_decision_url: &'static str,
    pub requires_key: bool,
    pub is_openrouter: bool,
    pub default_chat_model: &'static str,
    pub fallback_models: &'static [&'static str],
}

pub const PROVIDER_CATALOG: &[ProviderSpec] = &[
    ProviderSpec {
        id: "openrouter",
        display_name: "OpenRouter",
        default_base_url: "https://openrouter.ai/api/v1",
        default_chat_url: OPENROUTER_CHAT_ENDPOINT,
        default_models_url: "https://openrouter.ai/api/v1/models",
        default_decision_url: OPENROUTER_DECISION_ENDPOINT,
        requires_key: true,
        is_openrouter: true,
        default_chat_model: "cohere/north-mini-code:free",
        fallback_models: &[
            "cohere/north-mini-code:free",
            "meta-llama/llama-3.3-70b-instruct:free",
            "google/gemini-2.0-flash-exp:free",
            "deepseek/deepseek-r1:free",
            "deepseek/deepseek-chat:free",
            "qwen/qwen-2.5-coder-32b-instruct:free",
        ],
    },
    ProviderSpec {
        id: "opencode",
        display_name: "OpenCode (Zen)",
        default_base_url: "https://opencode.ai/zen/v1",
        default_chat_url: "https://opencode.ai/zen/v1/chat/completions",
        default_models_url: "https://opencode.ai/zen/v1/models",
        default_decision_url: "https://opencode.ai/zen/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "big-pickle",
        fallback_models: &["big-pickle", "glm-4.7-free", "deepseek-v4.1-flash"],
    },
    ProviderSpec {
        id: "gemini",
        display_name: "Google Gemini",
        default_base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        default_chat_url: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        default_models_url: "https://generativelanguage.googleapis.com/v1beta/openai/models",
        default_decision_url: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "gemini-2.5-flash",
        fallback_models: &[
            "gemini-2.5-flash",
            "gemini-2.5-pro",
            "gemini-2.5-flash-lite",
            "gemini-2.0-flash",
        ],
    },
    ProviderSpec {
        id: "groq",
        display_name: "Groq",
        default_base_url: "https://api.groq.com/openai/v1",
        default_chat_url: "https://api.groq.com/openai/v1/chat/completions",
        default_models_url: "https://api.groq.com/openai/v1/models",
        default_decision_url: "https://api.groq.com/openai/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "llama-3.3-70b-versatile",
        fallback_models: &[
            "llama-3.3-70b-versatile",
            "llama-3.1-8b-instant",
            "qwen/qwen3-32b",
            "openai/gpt-oss-120b",
        ],
    },
    ProviderSpec {
        id: "cerebras",
        display_name: "Cerebras",
        default_base_url: "https://api.cerebras.ai/v1",
        default_chat_url: "https://api.cerebras.ai/v1/chat/completions",
        default_models_url: "https://api.cerebras.ai/v1/models",
        default_decision_url: "https://api.cerebras.ai/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "llama-3.3-70b",
        fallback_models: &["llama-3.3-70b", "qwen-3-32b", "llama3.1-8b"],
    },
    ProviderSpec {
        id: "deepseek",
        display_name: "DeepSeek",
        default_base_url: "https://api.deepseek.com",
        default_chat_url: "https://api.deepseek.com/chat/completions",
        default_models_url: "https://api.deepseek.com/models",
        default_decision_url: "https://api.deepseek.com/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "deepseek-chat",
        fallback_models: &["deepseek-chat", "deepseek-reasoner"],
    },
    ProviderSpec {
        id: "mistral",
        display_name: "Mistral AI",
        default_base_url: "https://api.mistral.ai/v1",
        default_chat_url: "https://api.mistral.ai/v1/chat/completions",
        default_models_url: "https://api.mistral.ai/v1/models",
        default_decision_url: "https://api.mistral.ai/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "codestral-latest",
        fallback_models: &[
            "codestral-latest",
            "mistral-large-latest",
            "mistral-small-latest",
            "devstral-small-latest",
        ],
    },
    ProviderSpec {
        id: "openai",
        display_name: "OpenAI",
        default_base_url: "https://api.openai.com/v1",
        default_chat_url: "https://api.openai.com/v1/chat/completions",
        default_models_url: "https://api.openai.com/v1/models",
        default_decision_url: "https://api.openai.com/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "gpt-4.1-mini",
        fallback_models: &["gpt-4.1", "gpt-4.1-mini", "o4-mini", "gpt-4o"],
    },
    ProviderSpec {
        id: "xai",
        display_name: "xAI (Grok)",
        default_base_url: "https://api.x.ai/v1",
        default_chat_url: "https://api.x.ai/v1/chat/completions",
        default_models_url: "https://api.x.ai/v1/models",
        default_decision_url: "https://api.x.ai/v1/chat/completions",
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "grok-3-mini",
        fallback_models: &["grok-3", "grok-3-mini", "grok-2-latest"],
    },
    ProviderSpec {
        id: "alibaba-qwen",
        display_name: "Alibaba (Qwen)",
        default_base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        default_chat_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/chat/completions",
        default_models_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/models",
        default_decision_url: DECISION_ENDPOINT,
        requires_key: true,
        is_openrouter: false,
        default_chat_model: "qwen-plus",
        fallback_models: &[
            "qwen-plus",
            "qwen-turbo",
            "qwen-max",
            "qwen-long",
            "qwen2.5-72b-instruct",
            "qwen2.5-32b-instruct",
            "qwen2.5-14b-instruct",
            "qwen2.5-7b-instruct",
            "qwen2.5-coder-32b-instruct",
            "qwen2.5-coder-7b-instruct",
            "kimi-k3",
        ],
    },
    ProviderSpec {
        id: "ollama",
        display_name: "Ollama (Local)",
        default_base_url: "http://127.0.0.1:11434/v1",
        default_chat_url: "http://127.0.0.1:11434/v1/chat/completions",
        default_models_url: "http://127.0.0.1:11434/v1/models",
        default_decision_url: "http://127.0.0.1:11434/v1/chat/completions",
        requires_key: false,
        is_openrouter: false,
        default_chat_model: "qwen2.5-coder:7b",
        fallback_models: &[],
    },
    ProviderSpec {
        id: "lmstudio",
        display_name: "LM Studio",
        default_base_url: "http://127.0.0.1:1234",
        default_chat_url: "http://127.0.0.1:1234/v1/chat/completions",
        default_models_url: "http://127.0.0.1:1234/v1/models",
        default_decision_url: "http://127.0.0.1:1234/v1/chat/completions",
        requires_key: false,
        is_openrouter: false,
        default_chat_model: "local-model",
        fallback_models: &[],
    },
    ProviderSpec {
        id: "custom-openai",
        display_name: "Custom OpenAI-Compatible",
        default_base_url: "",
        default_chat_url: "",
        default_models_url: "",
        default_decision_url: "",
        requires_key: false,
        is_openrouter: false,
        default_chat_model: "default",
        fallback_models: &[],
    },
];

pub fn is_custom_openai_id(id: &str) -> bool {
    id == "custom-openai" || id.starts_with("custom-openai-")
}

pub fn find_provider_spec(id: &str) -> Option<&'static ProviderSpec> {
    if is_custom_openai_id(id) {
        return PROVIDER_CATALOG.iter().find(|spec| spec.id == "custom-openai");
    }
    PROVIDER_CATALOG.iter().find(|spec| spec.id == id)
}

pub fn provider_display_name(id: &str) -> &'static str {
    find_provider_spec(id)
        .map(|s| s.display_name)
        .unwrap_or("Custom Provider")
}

pub fn provider_requires_key(id: &str) -> bool {
    find_provider_spec(id).map(|s| s.requires_key).unwrap_or(true)
}

pub fn is_provider_configured(p: &ProviderCfg) -> bool {
    if !provider_requires_key(&p.id) {
        let host_ok = p.host.as_deref().map(|h| !h.trim().is_empty()).unwrap_or(false);
        return host_ok || find_provider_spec(&p.id).is_some();
    }
    p.key.as_deref().map(|k| !k.trim().is_empty()).unwrap_or(false)
}

pub fn normalized_custom_base(id: &str, raw_host: &str) -> String {
    let mut base = raw_host.trim().trim_end_matches('/').to_string();
    if id == "alibaba-qwen" {
        base = base
            .trim_end_matches("/systemone")
            .trim_end_matches("/compatible-mode")
            .trim_end_matches("/v1")
            .to_string();
        return format!("{}/v1", base);
    }
    if base.ends_with("/v1") || base.ends_with("/openai") || base.contains("/zen/v1") || id == "deepseek" {
        return base;
    }
    if id == "lmstudio" || id == "ollama" {
        return format!("{}/v1", base);
    }
    // Custom OpenAI-compatible: if user gave bare host:port or domain without path, append /v1
    if !base.split("://").nth(1).unwrap_or("").contains('/') {
        return format!("{}/v1", base);
    }
    base
}

fn resolve_auth_header(id: &str, key: &str) -> String {
    if !provider_requires_key(id) && key.trim().is_empty() {
        "Bearer local-no-key".to_string()
    } else {
        format!("Bearer {}", key.trim())
    }
}

/// Central resolver for any provider's `/chat/completions` endpoint and auth header.
pub fn resolve_provider_chat(p: &ProviderCfg, host_override: Option<&str>) -> Option<(String, String, &'static str)> {
    let key = p.key.as_deref().unwrap_or("").trim();
    if provider_requires_key(&p.id) && key.is_empty() {
        return None;
    }
    let spec = find_provider_spec(&p.id);
    let raw_host = host_override
        .or(p.host.as_deref())
        .unwrap_or("")
        .trim();

    let url = if let Some(sp) = spec {
        if sp.id == "openrouter" {
            sp.default_chat_url.to_string()
        } else if raw_host.is_empty() {
            if sp.default_chat_url.is_empty() {
                return None;
            }
            if (sp.id == "lmstudio" || sp.id == "ollama") && host_override.is_none() && p.host.as_deref().unwrap_or("").trim().is_empty() {
                return None;
            }
            sp.default_chat_url.to_string()
        } else {
            let base = normalized_custom_base(&p.id, raw_host);
            format!("{}/chat/completions", base)
        }
    } else if !raw_host.is_empty() {
        let base = normalized_custom_base(&p.id, raw_host);
        format!("{}/chat/completions", base)
    } else {
        return None;
    };

    let auth = resolve_auth_header(&p.id, key);
    let name = spec.map(|s| s.display_name).unwrap_or("Custom Provider");
    Some((url, auth, name))
}

/// Central resolver for any provider's Decision Maker endpoint and auth header.
pub fn resolve_provider_decision(p: &ProviderCfg, host_override: Option<&str>) -> Option<(String, String, &'static str)> {
    let key = p.key.as_deref().unwrap_or("").trim();
    if provider_requires_key(&p.id) && key.is_empty() {
        return None;
    }
    let spec = find_provider_spec(&p.id)?;
    let raw_host = host_override
        .or(p.host.as_deref())
        .unwrap_or("")
        .trim();

    let url = match spec.id {
        "openrouter" => spec.default_decision_url.to_string(),
        "alibaba-qwen" => {
            if raw_host.is_empty() {
                spec.default_decision_url.to_string()
            } else if raw_host.contains("/systemone") || raw_host.contains("/compatible-mode") {
                if raw_host.ends_with("/systemone") {
                    raw_host.to_string()
                } else {
                    format!("{}/compatible-mode/v1/systemone", raw_host.trim_end_matches('/'))
                }
            } else {
                raw_host.to_string()
            }
        }
        _ => {
            if raw_host.is_empty() {
                if spec.default_decision_url.is_empty() {
                    return None;
                }
                spec.default_decision_url.to_string()
            } else {
                let base = normalized_custom_base(&p.id, raw_host);
                format!("{}/chat/completions", base)
            }
        }
    };

    let auth = resolve_auth_header(&p.id, key);
    Some((url, auth, spec.display_name))
}

/// Central resolver for `/v1/models` discovery URL + optional auth header.
pub fn resolve_provider_models_url(p: &ProviderCfg, host_override: Option<&str>) -> Option<(String, Option<String>)> {
    let spec = find_provider_spec(&p.id);
    let raw_host = host_override
        .or(p.host.as_deref())
        .unwrap_or("")
        .trim();
    let url = if let Some(sp) = spec {
        if sp.id == "openrouter" {
            sp.default_models_url.to_string()
        } else if raw_host.is_empty() {
            if sp.default_models_url.is_empty() {
                return None;
            }
            sp.default_models_url.to_string()
        } else {
            let base = normalized_custom_base(&p.id, raw_host);
            format!("{}/models", base)
        }
    } else if !raw_host.is_empty() {
        let base = normalized_custom_base(&p.id, raw_host);
        format!("{}/models", base)
    } else {
        return None;
    };
    let key = p.key.as_deref().unwrap_or("").trim();
    let auth = if key.is_empty() {
        None
    } else {
        Some(format!("Bearer {}", key))
    };
    Some((url, auth))
}

fn find_active_by_role(s: &Settings, is_advisor: bool) -> Option<(String, String, String, String)> {
    for p in provider_list(s) {
        let active = if is_advisor { p.active_advisor == Some(true) } else { p.active_llm == Some(true) };
        if !active { continue; }
        let model_opt = if is_advisor { &p.advisor_model } else { &p.llm_model };
        let model = match model_opt.clone().filter(|x| !x.trim().is_empty()).map(|x| x.trim().to_string()) {
            Some(m) => m,
            None => continue,
        };
        if let Some((url, auth, _name)) = resolve_provider_chat(&p, None) {
            return Some((p.id.clone(), url, auth, model));
        }
    }
    None
}

pub fn find_active_llm(s: &Settings) -> Option<(String, String, String, String)> {
    find_active_by_role(s, false)
}

/// Resolves the LLM for a specific session:
/// - If the session uses `None` / `"primary"`, returns the global primary LLM.
/// - If the session has an explicit `"<prov_id>::<model>"` override and that model still exists,
///   returns that provider + model.
/// - If the overridden model was deleted from Settings, automatically resets the session back to
///   `"primary"` in the database and falls back to the global primary LLM.
pub fn find_llm_for_session(s: &Settings, session_id: &str) -> Option<(String, String, String, String)> {
    let Some(raw) = crate::sessions::get_session_llm_model(session_id) else {
        return find_active_llm(s);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("primary") {
        return find_active_llm(s);
    }
    if let Some((pid, mdl)) = trimmed.split_once("::") {
        let model_clean = mdl.trim();
        if let Some(p) = provider_list(s).into_iter().find(|p| p.id == pid) {
            let exists = p.llm_model.as_deref().map(str::trim) == Some(model_clean)
                || p.advisor_model.as_deref().map(str::trim) == Some(model_clean)
                || p.backup_llm_models.iter().any(|x| x.trim() == model_clean);
            if exists {
                if let Some((url, auth, _name)) = resolve_provider_chat(&p, None) {
                    return Some((p.id.clone(), url, auth, model_clean.to_string()));
                }
            }
        }
    }
    // Overridden model no longer exists (deleted from Settings): reset session to primary automatically.
    crate::sessions::set_session_llm_model(session_id, Some("primary".to_string()));
    find_active_llm(s)
}

pub fn find_active_advisor(s: &Settings) -> Option<(String, String, String, String)> {
    find_active_by_role(s, true)
}

pub fn find_active_decision_engines(s: &Settings) -> Vec<crate::decision::DecisionEngine> {
    let mut engines = Vec::new();
    for p in provider_list(s).iter().filter(|p| p.active_decision == Some(true)) {
        let Some(dec_model) = p.decision_model.clone().filter(|x| !x.trim().is_empty()).map(|x| x.trim().to_string()) else {
            continue;
        };
        if let Some((url, auth, name)) = resolve_provider_decision(p, None) {
            engines.push(crate::decision::DecisionEngine {
                name,
                model: dec_model,
                url,
                auth,
            });
        }
    }
    engines
}

pub fn has_active_dual_decision_mode(s: &Settings) -> bool {
    provider_list(s)
        .iter()
        .any(|p| p.active_decision == Some(true) && is_provider_configured(p))
}

/// Wrap the active Chat LLM as a `/chat/completions` DecisionEngine for single-model mode
/// or per-turn fallback when the configured Decision Maker fails.
pub fn llm_as_decision_engine(s: &Settings) -> Option<crate::decision::DecisionEngine> {
    let (_pid, url, auth, model) = find_active_llm(s)?;
    Some(crate::decision::DecisionEngine {
        name: "ChatLLM (Fallback)",
        model,
        url,
        auth,
    })
}

pub async fn jpost(client: &Client, url: &str, auth: String, body: Option<&serde_json::Value>, _x: bool) -> (bool, u16, String) {
    let rb = client.post(url).header("Content-Type", "application/json").header("Authorization", auth);
    let rb = match body { Some(b) => rb.json(b), None => rb };
    read_probe(rb.send().await).await
}

pub async fn jpost_openrouter(client: &Client, url: &str, key: &str, body: &serde_json::Value) -> (bool, u16, String) {
    let sent = client.post(url)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", key))
        .header("HTTP-Referer", OR_REF)
        .header("X-OpenRouter-Title", "Decia")
        .header("X-Title", "Decia")
        .json(body)
        .send().await;
    read_probe(sent).await
}

pub async fn probe_get(client: &Client, url: &str) -> (bool, u16, String) {
    read_probe(client.get(url).send().await).await
}

pub async fn read_probe(r: Result<reqwest::Response, reqwest::Error>) -> (bool, u16, String) {
    match r {
        Ok(resp) => {
            let st = resp.status().as_u16();
            let ok = resp.status().is_success();
            let t = resp.text().await.unwrap_or_default();
            let msg = if let Ok(val) = serde_json::from_str::<serde_json::Value>(&t) {
                if let Some(err_msg) = val.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
                    err_msg.to_string()
                } else if let Some(m) = val.get("message").and_then(|m| m.as_str()) {
                    m.to_string()
                } else {
                    t.chars().take(300).collect()
                }
            } else {
                t.chars().take(300).collect()
            };
            (ok, st, msg)
        }
        Err(_) => (false, 0u16, "no connection to service".to_string()),
    }
}

pub fn is_local_endpoint(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.contains("127.0.0.1") || lower.contains("localhost") || lower.contains("0.0.0.0") || lower.contains("[::1]")
}

pub async fn check_internet_online() -> bool {
    let endpoints = [
        "1.1.1.1:443",
        "8.8.8.8:443",
        "1.0.0.1:443",
    ];
    for ep in endpoints {
        let probe = tokio::net::TcpStream::connect(ep);
        if tokio::time::timeout(std::time::Duration::from_millis(800), probe).await.is_ok_and(|res| res.is_ok()) {
            return true;
        }
    }
    false
}

#[allow(dead_code)]
pub async fn wait_for_online<F, C>(mut heartbeat: F, cancel: C) -> bool
where
    F: FnMut(),
    C: Fn() -> bool,
{
    while !check_internet_online().await {
        if cancel() {
            return false;
        }
        heartbeat();
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    }
    true
}
