use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelProfile {
    #[serde(default)]
    pub supports_temperature: Option<bool>,
    #[serde(default)]
    pub supports_reasoning_effort: Option<bool>,
    #[serde(default)]
    pub use_max_completion_tokens: Option<bool>,
}

static MODEL_CAPS: OnceLock<Mutex<HashMap<String, ModelProfile>>> = OnceLock::new();

fn get_caps_map() -> &'static Mutex<HashMap<String, ModelProfile>> {
    MODEL_CAPS.get_or_init(|| Mutex::new(crate::db::load_all_model_caps()))
}

pub fn make_key(provider_id: &str, model: &str) -> String {
    let p = provider_id.to_lowercase().trim().to_string();
    let m = model.to_lowercase().trim().to_string();
    format!("{}:{}", p, m)
}

pub fn get_model_profile(provider_id: &str, model: &str) -> ModelProfile {
    let key = make_key(provider_id, model);
    let ml = model.to_lowercase().trim().to_string();
    let mut prof = {
        let lock = get_caps_map().lock().unwrap_or_else(|e| e.into_inner());
        lock.get(&key).cloned().or_else(|| {
            lock.iter()
                .find(|(k, _)| k.ends_with(&format!(":{}", ml)) || k.as_str() == ml)
                .map(|(_, v)| v.clone())
        }).unwrap_or_default()
    };

    let ml = model.to_lowercase();
    // Intelligent built-in defaults for models known to reject custom temperature or reasoning_effort
    if ml.contains("kimi") || ml.contains("moonshot") || ml.starts_with("o1") || ml.starts_with("o3") {
        if prof.supports_temperature.is_none() {
            prof.supports_temperature = Some(false);
        }
    }
    if ml.contains("glm") && prof.supports_reasoning_effort.is_none() {
        prof.supports_reasoning_effort = Some(false);
    }

    prof
}

pub fn update_model_profile<F>(provider_id: &str, model: &str, f: F)
where
    F: FnOnce(&mut ModelProfile),
{
    let key = make_key(provider_id, model);
    let mut lock = get_caps_map().lock().unwrap_or_else(|e| e.into_inner());
    let prof = lock.entry(key.clone()).or_insert_with(ModelProfile::default);
    f(prof);
    let updated = prof.clone();
    drop(lock);
    crate::db::upsert_model_cap(&key, &updated);
}

/// Automatically adjusts JSON payload according to model capabilities
pub fn sanitize_payload_for_model(provider_id: &str, model: &str, body: &mut serde_json::Value) {
    let prof = get_model_profile(provider_id, model);
    let ml = model.to_lowercase();

    let no_temp = prof.supports_temperature == Some(false)
        || ml.contains("kimi")
        || ml.contains("moonshot")
        || ml.starts_with("o1")
        || ml.starts_with("o3");

    if no_temp {
        if let Some(obj) = body.as_object_mut() {
            obj.remove("temperature");
        }
    }

    if prof.supports_reasoning_effort == Some(false) {
        if let Some(obj) = body.as_object_mut() {
            obj.remove("reasoning_effort");
            obj.remove("reasoning");
            obj.remove("thinking");
            obj.remove("enable_thinking");
            obj.remove("thinking_budget");
        }
    }

    if prof.use_max_completion_tokens == Some(true) {
        if let Some(obj) = body.as_object_mut() {
            if let Some(toks) = obj.remove("max_tokens") {
                obj.insert("max_completion_tokens".to_string(), toks);
            }
        }
    }
}

/// Inspects an error response (like HTTP 400) and learns what parameters were rejected
pub fn learn_from_error_response(provider_id: &str, model: &str, err_text: &str) -> bool {
    let lower = err_text.to_lowercase();
    let mut learned = false;

    if lower.contains("temperature") && (
        lower.contains("invalidparameter")
        || lower.contains("not supported")
        || lower.contains("unknown parameter")
        || lower.contains("extra_forbidden")
        || lower.contains("unrecognized")
    ) {
        update_model_profile(provider_id, model, |p| p.supports_temperature = Some(false));
        learned = true;
    }

    if (lower.contains("reasoning_effort") || lower.contains("reasoning") || lower.contains("thinking") || lower.contains("enable_thinking") || lower.contains("thinking_budget")) && (
        lower.contains("not supported")
        || lower.contains("unknown")
        || lower.contains("invalid")
        || lower.contains("extra_forbidden")
    ) {
        update_model_profile(provider_id, model, |p| p.supports_reasoning_effort = Some(false));
        learned = true;
    }

    if lower.contains("max_completion_tokens") && (
        lower.contains("unsupported")
        || lower.contains("use max_completion_tokens")
        || lower.contains("max_tokens is not supported")
    ) {
        update_model_profile(provider_id, model, |p| p.use_max_completion_tokens = Some(true));
        learned = true;
    }

    learned
}
