use axum::{response::Html, Json, Form};
use serde::Deserialize;
use reqwest::Client;
use crate::storage::{Settings, ProviderCfg, read_settings, write_settings, provider_list, sync_legacy};
use crate::access::{access_asks, AccessLevelQuery, AccessAnswerQuery, capability_asks, CapabilityAnswerQuery};
use crate::providers::{
    DECISION_MODEL, DECISION_ENDPOINT,
    jpost, jpost_openrouter, probe_get,
};

const UI_HTML_TEMPLATE: &str = include_str!("ui/ui.html");
const CLASSIC_TEMPLATE: &str = include_str!("ui/classic.html");
const GLASS_TEMPLATE: &str = include_str!("ui/glass.html");
const LIQUID_TEMPLATE: &str = include_str!("ui/liquid.html");

/// Find a standalone marker line (`marker` followed by `\r\n` or `\n`) so inline
/// prose mentions (e.g. "serves the <style> block") in header comments are never matched.
fn find_marker_end(file: &str, marker: &str) -> usize {
    let crlf = format!("{marker}\r\n");
    let lf = format!("{marker}\n");
    let pos_crlf = file.find(&crlf).map(|p| (p, crlf.len()));
    let pos_lf = file.find(&lf).map(|p| (p, lf.len()));
    let (pos, len) = match (pos_crlf, pos_lf) {
        (Some(a), Some(b)) => if a.0 <= b.0 { a } else { b },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => panic!("template marker `{marker}` not found"),
    };
    pos + len
}

/// Extract a named `<!-- @part:name --> ... <!-- /@part:name -->` section from a template file.
/// Handles both LF (`\n`) and CRLF (`\r\n`) line endings safely.
fn template_part<'a>(file: &'a str, name: &str) -> &'a str {
    let open = format!("<!-- @part:{name} -->");
    let close = format!("<!-- /@part:{name} -->");
    let start = find_marker_end(file, &open);
    let end = file[start..].find(&close).unwrap_or_else(|| panic!("template part `{name}` not closed")) + start;
    &file[start..end]
}

/// Extract the content between `open` and the next `close` in a template file
/// (used to serve the `<style>` block as CSS and the `<script>` block as JS).
/// Handles both LF (`\n`) and CRLF (`\r\n`) line endings safely.
fn template_block<'a>(file: &'a str, open: &str, close: &str) -> &'a str {
    let needle = open.trim_end_matches(&['\r', '\n'][..]);
    let start = find_marker_end(file, needle);
    let end = file[start..].find(close).unwrap_or_else(|| panic!("template block `{needle}` not closed")) + start;
    &file[start..end]
}

/// Assemble the UI page: base `ui.html` plus the template-specific fragments from
/// `classic.html` / `glass.html` / `liquid.html` at the `<!-- @include template:part -->` markers.
fn assemble_ui_html() -> String {
    let mut html = UI_HTML_TEMPLATE.to_string();
    for (token, file, part) in [
        ("<!-- @include glass:backdrop -->", GLASS_TEMPLATE, "backdrop"),
        ("<!-- @include liquid:backdrop -->", LIQUID_TEMPLATE, "backdrop"),
        ("<!-- @include glass:dock -->", GLASS_TEMPLATE, "dock"),
        ("<!-- @include classic:empty -->", CLASSIC_TEMPLATE, "empty"),
        ("<!-- @include glass:empty -->", GLASS_TEMPLATE, "empty"),
        ("<!-- @include liquid:empty -->", LIQUID_TEMPLATE, "empty"),
    ] {
        let content = template_part(file, part);
        let crlf_tok = format!("{token}\r\n");
        let lf_tok = format!("{token}\n");
        if html.contains(&crlf_tok) {
            html = html.replacen(&crlf_tok, content, 1);
        } else if html.contains(&lf_tok) {
            html = html.replacen(&lf_tok, content, 1);
        } else {
            html = html.replacen(token, content, 1);
        }
    }
    html
}

pub async fn index() -> ([(axum::http::HeaderName, &'static str); 3], Html<String>) {
    static PAGE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let page = PAGE.get_or_init(assemble_ui_html);
    (
        [
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        Html(page.clone()),
    )
}

pub async fn ui_css() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        include_str!("ui/ui.css"),
    )
}

pub async fn ui_classic_css() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(CLASSIC_TEMPLATE, "<style>\n", "</style>"),
    )
}

pub async fn ui_glass_css() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(GLASS_TEMPLATE, "<style>\n", "</style>"),
    )
}

pub async fn ui_liquid_css() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(LIQUID_TEMPLATE, "<style>\n", "</style>"),
    )
}

/// Generates a static JS asset handler for one UI module file under `src/ui/`.
macro_rules! ui_js_module {
    ($name:ident, $file:literal) => {
        pub async fn $name() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
            (
                [
                    (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
                    (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
                    (axum::http::header::PRAGMA, "no-cache"),
                    (axum::http::header::EXPIRES, "0"),
                ],
                include_str!($file),
            )
        }
    };
}
ui_js_module!(ui_icons_js, "ui/ui-icons.js");
ui_js_module!(ui_diff_exports_js, "ui/ui-diff-exports.js");
ui_js_module!(ui_terminal_js, "ui/ui-terminal.js");
ui_js_module!(ui_attachments_js, "ui/ui-attachments.js");
ui_js_module!(ui_automations_js, "ui/ui-automations.js");
ui_js_module!(ui_mind_skills_js, "ui/ui-mind-skills.js");
ui_js_module!(ui_mcp_js, "ui/ui-mcp.js");
ui_js_module!(ui_notifications_search_js, "ui/ui-notifications-search.js");
ui_js_module!(ui_providers_js, "ui/ui-providers.js");
ui_js_module!(ui_compose_js, "ui/ui-compose.js");
ui_js_module!(ui_chat_js, "ui/ui-chat.js");
ui_js_module!(ui_agent_stream_js, "ui/ui-agent-stream.js");
ui_js_module!(ui_send_queue_js, "ui/ui-send-queue.js");
ui_js_module!(ui_settings_js, "ui/ui-settings.js");
ui_js_module!(ui_sessions_js, "ui/ui-sessions.js");
ui_js_module!(ui_misc_js, "ui/ui-misc.js");
ui_js_module!(ui_browser_js, "ui/ui-browser.js");
ui_js_module!(ui_providers_nodes_js, "ui/ui-providers-nodes.js");

pub async fn ui_classic_js() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(CLASSIC_TEMPLATE, "<script>\n", "</script>"),
    )
}

pub async fn ui_glass_js() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(GLASS_TEMPLATE, "<script>\n", "</script>"),
    )
}

pub async fn ui_liquid_js() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        template_block(LIQUID_TEMPLATE, "<script>\n", "</script>"),
    )
}

pub async fn ui_i18n_js_handler() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "no-cache, no-store, must-revalidate"),
            (axum::http::header::PRAGMA, "no-cache"),
            (axum::http::header::EXPIRES, "0"),
        ],
        crate::i18n::ui_i18n_js(),
    )
}

pub async fn hljs_js() -> ([(axum::http::HeaderName, &'static str); 4], &'static str) {
    (
        [
            (axum::http::header::CONTENT_TYPE, "application/javascript; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "public, max-age=86400"),
            (axum::http::header::PRAGMA, "cache"),
            (axum::http::header::EXPIRES, "86400"),
        ],
        include_str!("hljs.min.js"),
    )
}

pub async fn favicon() -> ([(axum::http::HeaderName, &'static str); 1], &'static [u8]) {
    ([(axum::http::header::CONTENT_TYPE, "image/x-icon")], include_bytes!("../assets/icon.ico"))
}

pub async fn icon_png() -> ([(axum::http::HeaderName, &'static str); 1], &'static [u8]) {
    ([(axum::http::header::CONTENT_TYPE, "image/png")], include_bytes!("../assets/decia_vector.png"))
}

pub async fn decia_vector_png() -> ([(axum::http::HeaderName, &'static str); 1], &'static [u8]) {
    ([(axum::http::header::CONTENT_TYPE, "image/png")], include_bytes!("../assets/decia_vector.png"))
}

pub async fn window_focus_handler() -> axum::Json<serde_json::Value> {
    crate::platform::trigger_show_window_callback();
    crate::platform::focus_existing_app_window();
    axum::Json(serde_json::json!({ "ok": true }))
}

pub async fn settings_page() -> Html<&'static str> {
    Html(r#"<!DOCTYPE html>
<html lang="fa" dir="rtl">
<head><meta charset="UTF-8"><meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>تنظیمات — Decia</title>
<style>
:root{--bg:#0b0f14;--surface:#111827;--text:#e6edf3;--accent:#58a6ff;--muted:#9ca3af;}
*{box-sizing:border-box;margin:0;padding:0;}
body{font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:var(--bg);color:var(--text);line-height:1.6;}
.container{max-width:640px;margin:3rem auto;padding:1.2rem;}
h1{font-size:1.75rem;color:var(--accent);margin-bottom:.25rem;}
.subtitle{color:var(--muted);margin-bottom:1.5rem;font-size:.95rem;}
.card{background:var(--surface);border:1px solid #1f2937;border-radius:1rem;padding:1.25rem;margin-bottom:1rem;}
.card h2{font-size:1.05rem;margin-bottom:.6rem;color:var(--accent);}
.field{margin-bottom:.8rem;}
label{display:block;font-size:.85rem;color:var(--muted);margin-bottom:.2rem;}
input{width:100%;padding:.55rem .7rem;border-radius:.5rem;border:1px solid #374151;background:#0b1221;color:var(--text);font-size:.9rem;}
input:focus{outline:none;border-color:var(--accent);}
.note{font-size:.8rem;color:var(--muted);margin-top:.3rem;}
button{margin-top:.5rem;padding:.6rem 1rem;background:var(--accent);color:#0b0f14;border:none;border-radius:.5rem;font-weight:700;cursor:pointer;}
</style></head>
<body><div class="container">
<h1>⚙️ تنظیمات</h1>
<p class="subtitle">Provider ها و کلیدهای API</p>
<form action="/api/settings" method="post">
<div class="card">
<h2>Decision — Qwen Alibaba</h2>
<div class="field">
<label for="qwen_key">API Key (الزامی)</label>
<input id="qwen_key" name="qwen_api_key" placeholder="sk-..." />
</div>
<div class="field">
<label for="qwen_host">Host URL (اختیاری)</label>
<input id="qwen_host" name="qwen_host" placeholder="https://ws-f4ovj13pyjiovvqk.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1/systemone" />
<p class="note">در صورت خالی ماندن، پیش‌فرض از API رسمی علی‌بابا استفاده می‌شود.</p>
</div>
</div>
<div class="card">
<h2>Decision — OpenRouter</h2>
<div class="field">
<label for="or_key">API Key (اختیاری)</label>
<input id="or_key" name="openrouter_api_key" placeholder="sk-or-..." />
</div>
<div class="field">
<label for="or_jev_model">مدل Decision (اختیاری)</label>
<input id="or_jev_model" name="openrouter_jev_model" placeholder="openrouter/thinkingmachines/inkling:free" />
<p class="note">شناسه مدل در OpenRouter برای تصمیم‌گیری (مثال: thinkingmachines/inkling:free).</p>
</div>
</div>
<div class="card">
<h2>LLM — LMStudio</h2>
<div class="field">
<label for="lm_host">Host URL (اختیاری)</label>
<input id="lm_host" name="lmstudio_host" placeholder="http://localhost:1234" />
<p class="note">در صورت فعال‌سازی، مدل‌ها به‌صورت خودکار از API محلی LMStudio بارگذاری می‌شوند.</p>
</div>
</div>
<div class="card">
<h2>LLM — OpenRouter</h2>
<div class="field">
<label for="or_llm_model">مدل LLM (اختیاری)</label>
<input id="or_llm_model" name="openrouter_llm_model" placeholder="cohere/north-mini-code:free" />
<p class="note">شناسه مدل OpenRouter برای LLM (در صورت خالی بودن، از مدل Decision مشترک استفاده می‌شود).</p>
</div>
</div>
<button type="submit">ذخیره تنظیمات</button>
</form>
<form action="/test-connection" method="post" style="margin-top:.5rem;">
<input type="hidden" name="qwen_api_key" id="test_key_hidden" />
<input type="hidden" name="qwen_host" id="test_host_hidden" />
<button type="submit" onclick="document.getElementById('test_key_hidden').value=document.getElementById('qwen_key').value; document.getElementById('test_host_hidden').value=document.getElementById('qwen_host').value;" style="background:#f59e0b;">تست اتصال به مدل decision-model-preview</button>
<p class="note" style="margin-top:.3rem;">با کلیک روی این دکمه، اتصال به endpoint Decision با هدر Authorization بررسی می‌شود.</p>
</form>
</div></body></html>"#)
}

pub async fn access_level_set(Json(q): Json<AccessLevelQuery>) -> Json<serde_json::Value> {
    let lv = q.level.trim().to_lowercase();
    if !["ask", "full", "restricted"].contains(&lv.as_str()) {
        return Json(serde_json::json!({"ok": false, "error": "unknown level"}));
    }
    let mut s = read_settings();
    s.access_level = Some(lv.clone());
    write_settings(&s);
    Json(serde_json::json!({"ok": true, "access_level": lv}))
}

pub async fn access_answer(Json(q): Json<AccessAnswerQuery>) -> Json<bool> {
    let tx = access_asks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(q.ask_id.trim());
    match tx {
        Some(t) => {
            let _ = t.send(q.answer.trim().to_lowercase());
            Json(true)
        }
        None => Json(false),
    }
}

pub async fn capability_answer(Json(q): Json<CapabilityAnswerQuery>) -> Json<bool> {
    let tx = capability_asks()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(q.ask_id.trim());
    match tx {
        Some(t) => {
            let _ = t.send(q.answer.trim().to_lowercase());
            Json(true)
        }
        None => Json(false),
    }
}

pub async fn get_settings() -> Json<serde_json::Value> {
    crate::embeddings::startup_verify_semantic_setting();
    let s = read_settings();
    let eff = provider_list(&s);
    let entries: Vec<serde_json::Value> = eff
        .iter()
        .map(|p| {
            let key_set = p.key.as_deref().map(|x| !x.trim().is_empty()).unwrap_or(false);
            serde_json::json!({
                "id": p.id,
                "name": p.name.clone().unwrap_or_default(),
                "host": p.host.clone().unwrap_or_default(),
                "decision_host": p.host.clone().unwrap_or_default(),
                "decision_model": p.decision_model.clone().unwrap_or_default(),
                "llm_model": p.llm_model.clone().unwrap_or_default(),
                "backup_llm_models": p.backup_llm_models,
                "advisor_model": p.advisor_model.clone().unwrap_or_default(),
                "active_decision": p.active_decision == Some(true),
                "active_llm": p.active_llm == Some(true),
                "active_advisor": p.active_advisor == Some(true),
                "key_set": key_set
            })
        })
        .collect();
    let mut v = serde_json::to_value(&s).unwrap_or_else(|_| serde_json::json!({}));
    let obj = match v.as_object_mut() { Some(o) => o, None => return Json(serde_json::json!({})) };
    obj.remove("qwen_api_key");
    obj.remove("openrouter_api_key");
    obj.remove("qwen_host");
    obj.remove("lmstudio_host");
    obj.remove("openrouter_jev_model");
    obj.remove("openrouter_llm_model");
    obj.insert("providers".to_string(), serde_json::Value::Array(entries));
    if !obj.contains_key("proxy") {
        obj.insert("proxy".to_string(), serde_json::to_value(s.get_proxy()).unwrap_or_default());
    }
    Json(v)
}

pub async fn update_settings(Json(mut settings): Json<Settings>) -> Json<&'static str> {
    let cur = read_settings();
    let cur_providers = provider_list(&cur);
    if settings.maximized.is_none() {
        settings.maximized = cur.maximized;
    }
    if settings.providers.is_none() {
        settings.providers = cur.providers.clone();
    }
    if settings.mcp_servers.is_none() {
        settings.mcp_servers = cur.mcp_servers.clone();
    }
    if settings.expert_substeps.is_none() { settings.expert_substeps = cur.expert_substeps; }
    if settings.expert_network_retries.is_none() { settings.expert_network_retries = cur.expert_network_retries; }
    if settings.expert_network_delay.is_none() { settings.expert_network_delay = cur.expert_network_delay; }
    if settings.advisor_max_uses.is_none() { settings.advisor_max_uses = cur.advisor_max_uses; }
    if settings.chat_minimap_lines.is_none() { settings.chat_minimap_lines = cur.chat_minimap_lines; }
    if settings.agent_retries.is_none() { settings.agent_retries = cur.agent_retries; }
    if settings.agent_gate.is_none() { settings.agent_gate = cur.agent_gate; }
    if settings.agent_preclear_skip.is_none() { settings.agent_preclear_skip = cur.agent_preclear_skip; }
    if settings.touch_pan.is_none() { settings.touch_pan = cur.touch_pan; }
    if settings.lang.is_none() { settings.lang = cur.lang.clone(); }
    if settings.accent.is_none() { settings.accent = cur.accent.clone(); }
    if settings.theme.is_none() { settings.theme = cur.theme.clone(); }
    if settings.ui_template.is_none() { settings.ui_template = cur.ui_template.clone(); }
    if settings.font_size.is_none() { settings.font_size = cur.font_size.clone(); }
    if settings.reduced_motion.is_none() { settings.reduced_motion = cur.reduced_motion; }
    if settings.auto_collapse_details.is_none() { settings.auto_collapse_details = cur.auto_collapse_details; }
    if settings.auto_retry_rate_limit.is_none() { settings.auto_retry_rate_limit = cur.auto_retry_rate_limit; }
    if settings.diff_auto_apply.is_none() { settings.diff_auto_apply = cur.diff_auto_apply; }
    if settings.thinking_effort.is_none() { settings.thinking_effort = cur.thinking_effort.clone().or_else(|| Some("medium".to_string())); }
    if settings.auto_naming_model.is_none() { settings.auto_naming_model = cur.auto_naming_model.clone(); }
    if settings.web_search_enabled.is_none() { settings.web_search_enabled = cur.web_search_enabled; }
    if settings.web_fetch_enabled.is_none() { settings.web_fetch_enabled = cur.web_fetch_enabled; }
    if settings.multi_provider_fallback.is_none() { settings.multi_provider_fallback = cur.multi_provider_fallback; }
    if settings.browser_automation_enabled.is_none() { settings.browser_automation_enabled = cur.browser_automation_enabled; }
    if settings.mind_dreaming_enabled.is_none() { settings.mind_dreaming_enabled = cur.mind_dreaming_enabled; }
    if settings.mind_require_approval.is_none() { settings.mind_require_approval = cur.mind_require_approval; }
    if settings.semantic_search_enabled.is_none() { settings.semantic_search_enabled = cur.semantic_search_enabled; }
    if settings.semantic_model_id.is_none() { settings.semantic_model_id = cur.semantic_model_id.clone(); }
    if settings.voice_assistant_enabled.is_none() { settings.voice_assistant_enabled = cur.voice_assistant_enabled; }
    if settings.voice_assistant_model_id.is_none() { settings.voice_assistant_model_id = cur.voice_assistant_model_id.clone(); }
    if settings.voice_auto_disabled_by_transcription.is_none() { settings.voice_auto_disabled_by_transcription = cur.voice_auto_disabled_by_transcription; }
    if settings.transcription_model.is_none() { settings.transcription_model = cur.transcription_model.clone(); }
    if settings.speech_model.is_none() { settings.speech_model = cur.speech_model.clone(); }
    if settings.speech_speed.is_none() { settings.speech_speed = cur.speech_speed; }
    if let Some(v) = settings.speech_speed { settings.speech_speed = Some(if v.is_finite() { v.clamp(1.0, 3.0) } else { 1.0 }); }
    if settings.audio_models.is_empty() && !cur.audio_models.is_empty() { settings.audio_models = cur.audio_models.clone(); }
    if settings.voice_intent_threshold.is_none() { settings.voice_intent_threshold = cur.voice_intent_threshold; }
    if let Some(v) = settings.voice_intent_threshold { settings.voice_intent_threshold = Some(v.clamp(0.05, 0.99)); }
    if settings.voice_activation_mode.is_none() { settings.voice_activation_mode = cur.voice_activation_mode.clone(); }
    if settings.voice_ptt_hotkey.is_none() { settings.voice_ptt_hotkey = cur.voice_ptt_hotkey.clone(); }
    if settings.voice_widget_enabled.is_none() { settings.voice_widget_enabled = cur.voice_widget_enabled; }
    if settings.voice_sound_volume.is_none() { settings.voice_sound_volume = cur.voice_sound_volume; }
    if let Some(v) = settings.notification_volume { settings.notification_volume = Some(v.clamp(10, 100)); }
    if let Some(v) = settings.voice_sound_volume { settings.voice_sound_volume = Some(v.clamp(10, 100)); }
    if settings.semantic_search_enabled == Some(true) && !crate::embeddings::is_model_installed() {
        settings.semantic_search_enabled = Some(false);
    }
    if settings.semantic_search_enabled != Some(true) {
        crate::projects::clear_all_force_semantic_search();
    }
    if settings.prevent_sleep.is_none() { settings.prevent_sleep = cur.prevent_sleep; }
    if settings.auto_update_enabled.is_none() { settings.auto_update_enabled = cur.auto_update_enabled; }
    if settings.disabled_skills.is_none() { settings.disabled_skills = cur.disabled_skills.clone(); }
    if settings.enabled_builtin_skills.is_none() { settings.enabled_builtin_skills = cur.enabled_builtin_skills.clone(); }

    if let Some(list) = settings.providers.as_mut() {
        for p in list.iter_mut() {
            let stored = cur_providers.iter().find(|c| c.id == p.id);
            if let Some(c) = stored {
                if p.key.as_ref().map(|x| x.trim().is_empty()).unwrap_or(true) {
                    p.key = c.key.clone();
                }
                if p.name.as_ref().map(|x| x.trim().is_empty()).unwrap_or(true) {
                    p.name = c.name.clone();
                }
            }
        }
    } else {
        settings.qwen_api_key = String::new();
        settings.openrouter_api_key = String::new();
    }
    normalize_switches(&mut settings);
    let _disabled_voice = crate::kws::audio_models::sync_voice_with_transcription(&mut settings, true);
    let new_providers = provider_list(&settings);
    write_settings(&settings);
    crate::sessions::sync_session_models_on_settings_change(&cur_providers, &new_providers);
    crate::kws::sync_with_settings(&settings);
    crate::platform::apply_prevent_sleep(settings.is_prevent_sleep());
    Json("settings saved")
}

pub fn normalize_switches(settings: &mut Settings) {
    if let Some(list) = settings.providers.as_mut() {
        let mut ad = false;
        let mut al = false;
        let mut aa = false;
        for p in list.iter_mut() {
            if p.active_decision == Some(true) {
                if ad { p.active_decision = Some(false); } else { ad = true; }
            }
            if p.active_llm == Some(true) {
                if al { p.active_llm = Some(false); } else { al = true; }
            }
            if p.active_advisor == Some(true) {
                if aa { p.active_advisor = Some(false); } else { aa = true; }
            }
        }
        sync_legacy(settings);
    }
}

#[derive(Deserialize)]
pub struct KeyReq { pub id: String, pub key: String }

pub async fn provider_key(Json(req): Json<KeyReq>) -> Json<serde_json::Value> {
    let k = req.key.trim().to_string();
    if k.is_empty() {
        return Json(serde_json::json!({"ok": false, "error": "API key is empty"}));
    }
    let mut s = read_settings();
    let mut list = s.providers.clone().unwrap_or_default();
    if list.is_empty() {
        list = provider_list(&s);
    }
    if !list.iter().any(|p| p.id == req.id) {
        list.push(ProviderCfg {
            id: req.id.clone(),
            key: None,
            host: None,
            decision_model: None,
            llm_model: None,
            active_decision: Some(false),
            active_llm: Some(false),
            ..Default::default()
        });
    }
    if let Some(p) = list.iter_mut().find(|p| p.id == req.id) {
        p.key = Some(k);
        p.active_decision = p.active_decision.or(Some(false));
        p.active_llm = p.active_llm.or(Some(false));
    }
    s.providers = Some(list);
    normalize_switches(&mut s);
    write_settings(&s);
    Json(serde_json::json!({"ok": true}))
}

#[derive(Deserialize)]
pub struct DelReq { pub id: String }

pub async fn provider_delete(Json(req): Json<DelReq>) -> Json<serde_json::Value> {
    let mut s = read_settings();
    let old_providers = provider_list(&s);
    let mut list = s.providers.clone().unwrap_or_default();
    if list.is_empty() {
        list = old_providers.clone();
    }
    list.retain(|p| p.id != req.id);
    s.providers = Some(list);
    normalize_switches(&mut s);
    let new_providers = provider_list(&s);
    write_settings(&s);
    crate::sessions::sync_session_models_on_settings_change(&old_providers, &new_providers);
    Json(serde_json::json!({"ok": true, "purged": req.id}))
}

#[derive(Deserialize)]
pub struct TestReq {
    pub id: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
}

async fn probe_llm_with_cap_discovery(
    client: &Client,
    provider_id: &str,
    url: &str,
    auth: String,
    model: &str,
    is_openrouter: bool,
    openrouter_key: &str,
) -> (bool, u16, String) {
    let mut test_body = serde_json::json!({
        "model": model,
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 1,
        "temperature": 0.2
    });
    crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut test_body);

    let (mut ok, mut status, mut msg) = if is_openrouter {
        jpost_openrouter(client, url, openrouter_key, &test_body).await
    } else {
        jpost(client, url, auth.clone(), Some(&test_body), false).await
    };

    if ok {
        let has_temp = test_body.get("temperature").is_some();
        let used_max_comp = test_body.get("max_completion_tokens").is_some();
        crate::model_caps::update_model_profile(provider_id, model, |p| {
            if has_temp && p.supports_temperature.is_none() {
                p.supports_temperature = Some(true);
            }
            if p.use_max_completion_tokens.is_none() {
                p.use_max_completion_tokens = Some(used_max_comp);
            }
        });
    } else if status == 400 && crate::model_caps::learn_from_error_response(provider_id, model, &msg) {
        // Temperature or max_tokens rejected -> retry immediately with sanitized body
        crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut test_body);
        let (ok2, status2, msg2) = if is_openrouter {
            jpost_openrouter(client, url, openrouter_key, &test_body).await
        } else {
            jpost(client, url, auth.clone(), Some(&test_body), false).await
        };
        ok = ok2;
        status = status2;
        msg = if ok2 {
            "Connected (model settings auto-configured)".to_string()
        } else {
            msg2
        };
        if ok2 {
            let used_max_comp = test_body.get("max_completion_tokens").is_some();
            crate::model_caps::update_model_profile(provider_id, model, |p| {
                if p.use_max_completion_tokens.is_none() {
                    p.use_max_completion_tokens = Some(used_max_comp);
                }
            });
        }
    }

    // Probe reasoning_effort support once per model if still unknown
    if ok {
        let prof = crate::model_caps::get_model_profile(provider_id, model);
        if prof.supports_reasoning_effort.is_none() {
            let mut r_body = serde_json::json!({
                "model": model,
                "messages": [{"role": "user", "content": "hi"}],
                "max_tokens": 1,
                "reasoning_effort": "low"
            });
            if is_openrouter {
                r_body["reasoning"] = serde_json::json!({ "effort": "low" });
            } else if provider_id == "alibaba-qwen" || url.contains("dashscope") || url.contains("aliyuncs") {
                r_body["enable_thinking"] = serde_json::json!(false);
            }
            crate::model_caps::sanitize_payload_for_model(provider_id, model, &mut r_body);
            let (r_ok, r_status, _) = if is_openrouter {
                jpost_openrouter(client, url, openrouter_key, &r_body).await
            } else {
                jpost(client, url, auth, Some(&r_body), false).await
            };
            if r_ok {
                crate::model_caps::update_model_profile(provider_id, model, |p| {
                    p.supports_reasoning_effort = Some(true);
                });
            } else if r_status == 400 {
                crate::model_caps::update_model_profile(provider_id, model, |p| {
                    p.supports_reasoning_effort = Some(false);
                });
            }
        }
    }

    (ok, status, msg)
}

pub async fn provider_test(Json(req): Json<TestReq>) -> Json<serde_json::Value> {
    let cfg = read_settings();
    let p = provider_list(&cfg).into_iter().find(|c| c.id == req.id).unwrap_or_else(|| ProviderCfg {
        id: req.id.clone(),
        host: req.host.clone(),
        decision_model: req.model.clone(),
        llm_model: req.model.clone(),
        ..Default::default()
    });
    if crate::providers::provider_requires_key(&req.id) {
        let has = p.key.as_deref().map(|x| !x.trim().is_empty()).unwrap_or(false);
        if !has {
            return Json(serde_json::json!({"ok": false, "status": 0, "msg": "API key not set"}));
        }
    }
    let client = crate::storage::create_http_client_builder().timeout(std::time::Duration::from_secs(15)).build().unwrap_or_else(|_| Client::new());
    let key = p.key.clone().unwrap_or_default();
    let host_card = req.host.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());
    let model = req.model.clone().unwrap_or_default().trim().to_string();
    let is_openrouter = crate::providers::find_provider_spec(&req.id).map(|s| s.is_openrouter).unwrap_or(false);

    let (ok, status, msg) = if req.role == "decision" {
        if let Some((url, auth, _)) = crate::providers::resolve_provider_decision(&p, host_card) {
            if req.id == "alibaba-qwen" {
                if model.is_empty() {
                    (false, 400, "Model name is empty".to_string())
                } else {
                    jpost(&client, &url, auth, Some(&serde_json::json!({
                        "model": model,
                        "state": {"ticket_id": "T-1001", "content": "test"},
                        "questions": {"escalate": {"type": "null", "instructions": "Notify on-call?"}}
                    })), false).await
                }
            } else if is_openrouter {
                if model.is_empty() {
                    (false, 400, "Model name is empty".to_string())
                } else {
                    jpost_openrouter(&client, &url, &key, &serde_json::json!({
                        "model": model,
                        "state": "test",
                        "questions": {"escalate": {"type": "noul", "instructions": "Notify on-call?"}}
                    })).await
                }
            } else if !model.is_empty() {
                jpost(&client, &url, auth, Some(&serde_json::json!({
                    "model": model, "messages": [{"role": "user", "content": "hi"}], "max_tokens": 1
                })), false).await
            } else if let Some((models_url, _)) = crate::providers::resolve_provider_models_url(&p, host_card) {
                probe_get(&client, &models_url).await
            } else {
                (false, 400, "Model name is empty".to_string())
            }
        } else {
            (false, 0u16, "unknown provider".to_string())
        }
    } else if let Some((url, auth, _)) = crate::providers::resolve_provider_chat(&p, host_card) {
        if !model.is_empty() {
            probe_llm_with_cap_discovery(&client, &req.id, &url, auth, &model, is_openrouter, &key).await
        } else if !crate::providers::provider_requires_key(&req.id) {
            if let Some((models_url, _)) = crate::providers::resolve_provider_models_url(&p, host_card) {
                probe_get(&client, &models_url).await
            } else {
                (false, 400, "Host URL is empty".to_string())
            }
        } else {
            (false, 400, "Model name is empty".to_string())
        }
    } else {
        (false, 0u16, "unknown provider".to_string())
    };
    Json(serde_json::json!({"ok": ok, "status": status, "msg": msg}))
}

#[derive(Deserialize)]
pub struct ModelsReq {
    pub id: String,
    #[serde(default)]
    pub host: Option<String>,
}

fn infer_vision_from_id(id: &str) -> bool {
    let s = id.trim().to_ascii_lowercase();
    if s.contains("embed") || s.contains("tts") || s.contains("whisper") || s.contains("audio") || s.contains("realtime") {
        return false;
    }
    s.contains("vision")
        || s.contains("-vl-")
        || s.ends_with("-vl")
        || s.contains("vl-")
        || s.contains("llava")
        || s.contains("pixtral")
        || s.contains("minicpm-v")
        || s.contains("internvl")
        || s.contains("molmo")
        || s.contains("qvq")
        || s.contains("glm-4v")
        || s.contains("gpt-4o")
        || s.contains("gpt-4.1")
        || s.contains("o3")
        || s.contains("o4-mini")
        || s.starts_with("o1") && !s.starts_with("o1-mini")
        || s.contains("claude-3")
        || s.contains("claude-sonnet-4")
        || s.contains("claude-opus-4")
        || s.contains("claude-haiku-4")
        || s.contains("gemini-1.5")
        || s.contains("gemini-2.")
        || s.contains("gemini-3")
        || s.contains("gemma-3")
        || s.contains("llama-4")
        || s.contains("grok-3")
        || s.contains("grok-4")
}

pub async fn provider_models(Json(req): Json<ModelsReq>) -> Json<serde_json::Value> {
    let cfg = read_settings();
    let p = provider_list(&cfg).into_iter().find(|c| c.id == req.id).unwrap_or_else(|| ProviderCfg {
        id: req.id.clone(),
        host: req.host.clone(),
        ..Default::default()
    });
    let client = crate::storage::create_http_client_builder().timeout(std::time::Duration::from_secs(10)).build().unwrap_or_else(|_| Client::new());
    let host_card = req.host.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let mut models: Vec<String> = Vec::new();
    let mut model_meta = serde_json::Map::new();
    if req.id == "gemini" && host_card.is_none() {
        let key = p.key.as_deref().unwrap_or("").trim();
        if !key.is_empty() {
            let native_url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models?key={}&pageSize=100",
                key
            );
            if let Ok(resp) = client.get(&native_url).send().await {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = json.get("models").and_then(|d| d.as_array()) {
                        for item in arr {
                            let raw_name = item.get("name").and_then(|i| i.as_str()).unwrap_or("").trim();
                            if raw_name.is_empty() { continue; }
                            let id = raw_name.trim_start_matches("models/");
                            let id_lower = id.to_ascii_lowercase();
                            let methods = item.get("supportedGenerationMethods").and_then(|v| v.as_array());
                            let supports_chat = methods.map(|arr| {
                                arr.iter().any(|m| m.as_str() == Some("generateContent"))
                            }).unwrap_or(false);
                            if !supports_chat || id_lower.contains("-tts") || id_lower.contains("embedding") {
                                continue;
                            }
                            let vision = !id_lower.starts_with("gemini-1.0")
                                && !id_lower.starts_with("gemma-2")
                                && !id_lower.contains("image-generation");
                            models.push(id.to_string());
                            model_meta.insert(
                                id.to_string(),
                                serde_json::json!({ "vision": vision }),
                            );
                        }
                    }
                }
            }
        }
    }
    if models.is_empty() {
        if let Some((url, auth_opt)) = crate::providers::resolve_provider_models_url(&p, host_card) {
            let mut rb = client.get(&url);
            if let Some(auth) = auth_opt {
                rb = rb.header("Authorization", auth);
            }
            if let Ok(resp) = rb.send().await {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(arr) = json.get("data").and_then(|d| d.as_array()) {
                        if req.id == "openrouter" {
                            let parse_or = |m: &serde_json::Value| -> Option<(String, bool)> {
                                let id = m.get("id").and_then(|i| i.as_str())?.trim();
                                if id.is_empty() { return None; }
                                let arch = m.get("architecture");
                                let in_mods = arch.and_then(|a| a.get("input_modalities")).and_then(|v| v.as_array());
                                let out_mods = arch.and_then(|a| a.get("output_modalities")).and_then(|v| v.as_array());
                                let mod_str = arch.and_then(|a| a.get("modality")).and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
                                let has_text_in = if let Some(im) = in_mods {
                                    im.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("text")).unwrap_or(false))
                                } else if !mod_str.is_empty() {
                                    (mod_str.starts_with("text") || mod_str.contains("+text")) && !mod_str.contains("embedding")
                                } else {
                                    true
                                };
                                let has_text_out = if let Some(om) = out_mods {
                                    om.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("text")).unwrap_or(false))
                                } else if !mod_str.is_empty() {
                                    !mod_str.contains("embedding") && !mod_str.ends_with("->image")
                                } else {
                                    true
                                };
                                if !has_text_in || !has_text_out {
                                    return None;
                                }
                                let vision = in_mods
                                    .map(|im| im.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("image")).unwrap_or(false)))
                                    .unwrap_or_else(|| mod_str.contains("image->") || mod_str.contains("+image"));
                                Some((id.to_string(), vision))
                            };
                            for (id, vision) in arr.iter().filter_map(parse_or) {
                                model_meta.insert(id.clone(), serde_json::json!({ "vision": vision }));
                                models.push(id);
                            }
                        } else if req.id == "mistral" {
                            for item in arr {
                                let Some(id) = item.get("id").and_then(|i| i.as_str()) else { continue; };
                                let caps = item.get("capabilities");
                                if let Some(c) = caps {
                                    if c.get("completion_chat").and_then(|v| v.as_bool()) == Some(false) {
                                        continue;
                                    }
                                }
                                if item.get("type").and_then(|v| v.as_str()) == Some("embedding") {
                                    continue;
                                }
                                let vision = caps.and_then(|c| c.get("vision")).and_then(|v| v.as_bool()).unwrap_or_else(|| infer_vision_from_id(id));
                                model_meta.insert(id.to_string(), serde_json::json!({ "vision": vision }));
                                models.push(id.to_string());
                            }
                        } else {
                            for item in arr {
                                if let Some(id) = item.get("id").and_then(|i| i.as_str()) {
                                    let vision = item.pointer("/capabilities/vision").and_then(|v| v.as_bool())
                                        .or_else(|| item.get("vision").and_then(|v| v.as_bool()))
                                        .or_else(|| item.get("type").and_then(|v| v.as_str()).map(|t| t.eq_ignore_ascii_case("vlm")))
                                        .or_else(|| item.pointer("/architecture/input_modalities").and_then(|v| v.as_array()).map(|im| im.iter().any(|x| x.as_str().map(|s| s.eq_ignore_ascii_case("image")).unwrap_or(false))))
                                        .unwrap_or_else(|| infer_vision_from_id(id));
                                    model_meta.insert(id.to_string(), serde_json::json!({ "vision": vision }));
                                    models.push(id.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if models.is_empty() {
        if let Some(spec) = crate::providers::find_provider_spec(&req.id) {
            models = spec.fallback_models.iter().map(|s| s.to_string()).collect();
            for id in &models {
                model_meta.insert(id.clone(), serde_json::json!({ "vision": infer_vision_from_id(id) }));
            }
        }
    }
    Json(serde_json::json!({"ok": true, "models": models, "model_meta": model_meta}))
}

pub async fn test_connection(Form(settings): Form<Settings>) -> Html<String> {
    if settings.qwen_api_key.trim().is_empty() {
        return Html(r#"<h1>خطا ۴۰۱</h1><p>API Key خالی است. لطفاً کلید DashScope (decision-model-preview) را وارد کنید.</p><a href="/settings">بازگشت</a>"#.to_string());
    }

    let client = crate::storage::create_http_client();
    let body = serde_json::json!({
        "model": DECISION_MODEL,
        "state": {"ticket_id":"T-1001","content":"More than 24 hours have passed since the order was paid, but"},
        "questions": {
            "department": {"type":"choice","instructions":"Which team should handle this?","criteria":{"billing":"Payment, refund, and billing issues","technical":"Product malfunction or outage"}},
            "escalate": {"type":"null","instructions":"Does the on-call staff need to be notified immediately"},
            "severity": {"type":"score","instructions":"How severe is this issue?","criteria":["Minor issue, does not affect functionality","Partial functionality affected","Core functionality unavailable, no workaround","Causes severe business or customer impact"]}
        }
    });

    let endpoint = settings.qwen_host.as_deref().filter(|s| !s.is_empty()).unwrap_or(DECISION_ENDPOINT);

    let res = client
        .post(endpoint)
        .header("Authorization", format!("Bearer {}", settings.qwen_api_key.trim()))
        .header("Content-Type", "application/json")
        .header("HTTP-Referer", "https://github.com/janlou/Decia")
        .header("X-OpenRouter-Title", "Decia")
        .header("X-Title", "Decia")
        .json(&body)
        .send()
        .await;

    match res {
        Ok(response) => {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            if status.is_success() {
                Html(format!(r#"<h1>اتصال موفق</h1><p>مدل <b>{}</b> پاسخ داد.</p><p>پاسخ: {}</p><a href="/settings">بازگشت</a>"#, DECISION_MODEL, text))
            } else {
                Html(format!(r#"<h1>خطا {}</h1><p>مدل <b>{}</b> خطا داد.</p><p>هدر Authorization ارسال شده با مقدار کلید.</p><p>پاسخ سرور: {}</p><a href="/settings">بازگشت</a>"#, status.as_u16(), DECISION_MODEL, text))
            }
        }
        Err(e) => Html(format!(r#"<h1>خطای شبکه</h1><p>ارتباط با endpoint ({}) برقرار نشد.</p><p>خطا: {}</p><a href="/settings">بازگشت</a>"#, endpoint, e))
    }
}

pub async fn mcp_probe_handler(
    axum::Json(cfg): axum::Json<crate::mcp::McpServerConfig>,
) -> axum::Json<crate::mcp::McpProbeResult> {
    let res = crate::mcp::probe_mcp(&cfg).await;
    axum::Json(res)
}

#[derive(serde::Deserialize)]
pub struct DiffApplyReq {
    pub diff_id: String,
}

pub async fn diff_apply_handler(
    axum::Json(q): axum::Json<DiffApplyReq>,
) -> axum::Json<serde_json::Value> {
    match crate::tools::apply_pending_diff(&q.diff_id) {
        Ok(msg) => axum::Json(serde_json::json!({ "ok": true, "message": msg })),
        Err(err) => axum::Json(serde_json::json!({ "ok": false, "error": err })),
    }
}

pub async fn diff_reject_handler(
    axum::Json(q): axum::Json<DiffApplyReq>,
) -> axum::Json<serde_json::Value> {
    match crate::tools::reject_pending_diff(&q.diff_id) {
        Ok(msg) => axum::Json(serde_json::json!({ "ok": true, "message": msg })),
        Err(err) => axum::Json(serde_json::json!({ "ok": false, "error": err })),
    }
}

#[derive(serde::Deserialize)]
pub struct GitStatusReq {
    #[serde(default)]
    pub session_id: Option<String>,
}

pub async fn git_status_handler(
    axum::extract::Query(q): axum::extract::Query<GitStatusReq>,
) -> axum::Json<serde_json::Value> {
    let sess_id = q.session_id.unwrap_or_default();
    match crate::tools::run_git_status(&sess_id) {
        Ok(status) => axum::Json(serde_json::json!({ "ok": true, "is_repo": true, "status": status })),
        Err(err) => axum::Json(serde_json::json!({ "ok": false, "is_repo": false, "error": err })),
    }
}

#[derive(serde::Deserialize)]
pub struct CodeSearchReq {
    pub query: String,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn code_search_handler(
    axum::Json(q): axum::Json<CodeSearchReq>,
) -> axum::Json<serde_json::Value> {
    let sess = q.session_id.unwrap_or_default();
    let root = if !sess.is_empty() {
        let p = crate::projects::session_project_path(&sess);
        if p.exists() && p.is_dir() && std::fs::read_dir(&p).map(|mut r| r.next().is_some()).unwrap_or(false) {
            p
        } else {
            std::path::PathBuf::from(".")
        }
    } else {
        std::path::PathBuf::from(".")
    };
    let limit = q.limit.unwrap_or(8);
    let index = crate::indexer::CodeIndex::build_from_dir(&root);
    let results = index.search(&q.query, limit);
    let formatted = crate::indexer::format_code_search_results(&results, &q.query);
    axum::Json(serde_json::json!({
        "ok": true,
        "query": q.query,
        "count": results.len(),
        "results": results,
        "formatted": formatted,
    }))
}

#[derive(serde::Deserialize)]
pub struct AutoHealReq {
    #[serde(default)]
    pub session_id: Option<String>,
}

pub async fn auto_heal_handler(
    axum::Json(q): axum::Json<AutoHealReq>,
) -> axum::Json<serde_json::Value> {
    let sess = q.session_id.unwrap_or_default();
    let root = if !sess.is_empty() {
        let p = crate::projects::session_project_path(&sess);
        if p.exists() && p.is_dir() && std::fs::read_dir(&p).map(|mut r| r.next().is_some()).unwrap_or(false) {
            p
        } else {
            std::path::PathBuf::from(".")
        }
    } else {
        std::path::PathBuf::from(".")
    };
    let client = crate::storage::create_http_client();
    let mut dummy_emit = |_v: serde_json::Value| {};
    let cancel_fn = || false;
    let report = crate::autoheal::run_auto_heal_loop(&root, &sess, &client, &mut dummy_emit, &cancel_fn).await;
    axum::Json(serde_json::json!({
        "ok": report.success,
        "report": report
    }))
}

#[derive(serde::Deserialize, Default)]
pub struct ProxyTestReq {
    pub protocol: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
}

pub async fn proxy_test_handler(
    axum::Json(payload): axum::Json<ProxyTestReq>,
) -> axum::Json<serde_json::Value> {
    let settings = crate::storage::read_settings();
    let proto = payload.protocol.as_deref().unwrap_or(settings.proxy_protocol.as_deref().unwrap_or("http"));
    let host = payload.host.as_deref().unwrap_or(settings.proxy_host.as_deref().unwrap_or("")).trim();
    let port = payload.port.or(settings.proxy_port).unwrap_or(0);

    if host.is_empty() || port == 0 {
        return axum::Json(serde_json::json!({
            "ok": false,
            "error": "Host and port are required"
        }));
    }

    let clean_host = host.trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_start_matches("socks5://")
        .trim_start_matches("socks5h://");
    let scheme = if proto == "socks5" { "socks5h" } else { "http" };
    let proxy_url = format!("{}://{}:{}", scheme, clean_host, port);

    // Fast socket check first (1000ms timeout)
    let socket_addr = format!("{}:{}", clean_host, port);
    let socket_check = tokio::time::timeout(
        std::time::Duration::from_millis(1000),
        tokio::net::TcpStream::connect(&socket_addr),
    ).await;
    match socket_check {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            return axum::Json(serde_json::json!({
                "ok": false,
                "error": format!("Cannot connect to proxy host/port: {}", e),
                "proxy_url": proxy_url
            }));
        }
        Err(_) => {
            return axum::Json(serde_json::json!({
                "ok": false,
                "error": "Connection to proxy timed out",
                "proxy_url": proxy_url
            }));
        }
    }

    let proxy = match reqwest::Proxy::all(&proxy_url) {
        Ok(p) => p,
        Err(e) => return axum::Json(serde_json::json!({
            "ok": false,
            "error": format!("Invalid proxy config: {}", e)
        })),
    };

    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .timeout(std::time::Duration::from_millis(3000))
        .build() {
        Ok(c) => c,
        Err(e) => return axum::Json(serde_json::json!({
            "ok": false,
            "error": format!("Failed to create client: {}", e)
        })),
    };

    let probe_urls = ["http://www.google.com/generate_204", "https://1.1.1.1"];
    let mut last_err = String::new();
    for url in probe_urls {
        match client.get(url).send().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if (200..=399).contains(&code) {
                    return axum::Json(serde_json::json!({
                        "ok": true,
                        "msg": "Proxy connection successful",
                        "proxy_url": proxy_url
                    }));
                }
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }

    axum::Json(serde_json::json!({
        "ok": false,
        "error": if last_err.is_empty() { "Proxy connection failed".to_string() } else { last_err },
        "proxy_url": proxy_url
    }))
}

pub async fn proxy_status_handler() -> axum::Json<serde_json::Value> {
    let settings = crate::storage::read_settings();
    if !settings.is_proxy_enabled() {
        return axum::Json(serde_json::json!({
            "enabled": false,
            "connected": true,
            "msg": "Proxy is disabled"
        }));
    }

    let p = settings.get_proxy();
    let host = p.host.trim();
    let port = p.port.unwrap_or(0);
    if host.is_empty() || port == 0 {
        return axum::Json(serde_json::json!({
            "enabled": true,
            "connected": false,
            "error": "Proxy configuration is incomplete (host or port missing)"
        }));
    }

    let proxy_url = match settings.proxy_url() {
        Some(u) => u,
        None => {
            return axum::Json(serde_json::json!({
                "enabled": true,
                "connected": false,
                "error": "Proxy configuration is incomplete"
            }));
        }
    };

    let clean_host = host.trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_start_matches("socks5://")
        .trim_start_matches("socks5h://");

    // Fast socket check first (600ms timeout)
    let socket_addr = format!("{}:{}", clean_host, port);
    let socket_check = tokio::time::timeout(
        std::time::Duration::from_millis(600),
        tokio::net::TcpStream::connect(&socket_addr),
    ).await;

    match socket_check {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            return axum::Json(serde_json::json!({
                "enabled": true,
                "connected": false,
                "error": format!("Proxy connection refused: {}", e),
                "proxy_url": proxy_url
            }));
        }
        Err(_) => {
            return axum::Json(serde_json::json!({
                "enabled": true,
                "connected": false,
                "error": "Proxy connection timed out",
                "proxy_url": proxy_url
            }));
        }
    }

    let proxy = match reqwest::Proxy::all(&proxy_url) {
        Ok(p) => p,
        Err(e) => {
            return axum::Json(serde_json::json!({
                "enabled": true,
                "connected": false,
                "error": format!("Invalid proxy: {}", e),
                "proxy_url": proxy_url
            }));
        }
    };

    let client = match reqwest::Client::builder()
        .proxy(proxy)
        .timeout(std::time::Duration::from_millis(2000))
        .build() {
        Ok(c) => c,
        Err(e) => {
            return axum::Json(serde_json::json!({
                "enabled": true,
                "connected": false,
                "error": format!("Client error: {}", e),
                "proxy_url": proxy_url
            }));
        }
    };

    let probe_urls = ["http://www.google.com/generate_204", "https://1.1.1.1"];
    for url in probe_urls {
        if let Ok(resp) = client.get(url).send().await {
            let status = resp.status().as_u16();
            if (200..=399).contains(&status) {
                return axum::Json(serde_json::json!({
                    "enabled": true,
                    "connected": true,
                    "msg": "Proxy connected",
                    "proxy_url": proxy_url
                }));
            }
        }
    }

    axum::Json(serde_json::json!({
        "enabled": true,
        "connected": false,
        "error": "Cannot reach internet through proxy",
        "proxy_url": proxy_url
    }))
}

#[derive(serde::Deserialize)]
pub struct BrowserNavigatePayload {
    pub url: String,
}

#[derive(serde::Deserialize)]
pub struct BrowserClickPayload {
    #[serde(default)]
    pub index: Option<usize>,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
}

#[derive(serde::Deserialize)]
pub struct BrowserTypePayload {
    pub index: usize,
    pub text: String,
    #[serde(default)]
    pub press_enter: Option<bool>,
}

#[derive(serde::Deserialize)]
pub struct BrowserScrollPayload {
    pub direction: String,
}

pub async fn browser_state_handler() -> axum::Json<crate::browser::BrowserState> {
    axum::Json(crate::browser::get_browser_state().await)
}

pub async fn browser_navigate_handler(
    axum::Json(payload): axum::Json<BrowserNavigatePayload>,
) -> axum::Json<serde_json::Value> {
    match crate::browser::browser_navigate(&payload.url).await {
        Ok(state) => axum::Json(serde_json::json!({ "ok": true, "state": state })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

pub async fn browser_click_handler(
    axum::Json(payload): axum::Json<BrowserClickPayload>,
) -> axum::Json<serde_json::Value> {
    let res = if let (Some(x), Some(y)) = (payload.x, payload.y) {
        crate::browser::browser_click_coords(x, y).await
    } else {
        crate::browser::browser_click(payload.index.unwrap_or(1)).await
    };
    match res {
        Ok(state) => axum::Json(serde_json::json!({ "ok": true, "state": state })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

pub async fn browser_type_handler(
    axum::Json(payload): axum::Json<BrowserTypePayload>,
) -> axum::Json<serde_json::Value> {
    let press_enter = payload.press_enter.unwrap_or(true);
    match crate::browser::browser_type(payload.index, &payload.text, press_enter).await {
        Ok(state) => axum::Json(serde_json::json!({ "ok": true, "state": state })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

pub async fn browser_scroll_handler(
    axum::Json(payload): axum::Json<BrowserScrollPayload>,
) -> axum::Json<serde_json::Value> {
    match crate::browser::browser_scroll(&payload.direction).await {
        Ok(state) => axum::Json(serde_json::json!({ "ok": true, "state": state })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[derive(serde::Deserialize)]
pub struct BrowserHistoryPayload {
    pub delta: i32,
}

pub async fn browser_history_handler(
    axum::Json(payload): axum::Json<BrowserHistoryPayload>,
) -> axum::Json<serde_json::Value> {
    let d = if payload.delta < 0 { -1 } else { 1 };
    match crate::browser::browser_history_step(d).await {
        Ok(url_opt) => axum::Json(serde_json::json!({
            "ok": true,
            "moved": url_opt.is_some(),
            "url": url_opt.unwrap_or_default()
        })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

pub async fn browser_close_handler() -> axum::Json<serde_json::Value> {
    crate::browser::close_browser().await;
    axum::Json(serde_json::json!({ "ok": true }))
}

// ---- Cross-platform Native Child WebView Browser endpoints ----
#[derive(serde::Deserialize)]
pub struct ChildBrowserOpenPayload {
    pub url: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(serde::Deserialize)]
pub struct ChildBrowserBoundsPayload {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub visible: bool,
}

pub async fn browser_child_state_handler() -> axum::Json<serde_json::Value> {
    let st = crate::platform::get_child_browser_state();
    axum::Json(serde_json::json!({
        "ok": true,
        "supported": st.supported,
        "active": st.active,
        "url": st.url,
        "loading": st.loading
    }))
}

pub async fn browser_child_open_handler(
    axum::Json(p): axum::Json<ChildBrowserOpenPayload>,
) -> axum::Json<serde_json::Value> {
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Open {
        url: p.url,
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
    });
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_bounds_handler(
    axum::Json(p): axum::Json<ChildBrowserBoundsPayload>,
) -> axum::Json<serde_json::Value> {
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::SetBounds {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
        visible: p.visible,
    });
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_navigate_handler(
    axum::Json(p): axum::Json<BrowserNavigatePayload>,
) -> axum::Json<serde_json::Value> {
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Navigate { url: p.url });
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_history_handler(
    axum::Json(p): axum::Json<BrowserHistoryPayload>,
) -> axum::Json<serde_json::Value> {
    let d = if p.delta < 0 { -1 } else { 1 };
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::History { delta: d });
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_reload_handler() -> axum::Json<serde_json::Value> {
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Reload);
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_close_handler() -> axum::Json<serde_json::Value> {
    let ok = crate::platform::send_child_browser_cmd(crate::platform::ChildBrowserCmd::Close);
    axum::Json(serde_json::json!({ "ok": ok }))
}

pub async fn browser_child_eval_result_handler(body: axum::body::Bytes) -> axum::Json<serde_json::Value> {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&body) {
        if let Some(id) = v.get("id").and_then(|x| x.as_u64()) {
            let val = v.get("value").cloned().unwrap_or(serde_json::Value::Null);
            crate::platform::resolve_child_browser_eval(id, val);
        }
    }
    axum::Json(serde_json::json!({ "ok": true }))
}

pub async fn browser_frame_handler() -> axum::response::Response {
    use axum::response::IntoResponse;
    match crate::browser::capture_live_frame_jpeg().await {
        Some((bytes, url, is_loading)) => {
            let safe_url = axum::http::HeaderValue::from_str(&url)
                .unwrap_or_else(|_| axum::http::HeaderValue::from_static(""));
            let loading_hdr = axum::http::HeaderValue::from_static(if is_loading { "1" } else { "0" });
            (
                axum::http::StatusCode::OK,
                [
                    (axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("image/jpeg")),
                    (axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store")),
                    (axum::http::header::HeaderName::from_static("x-decia-browser-url"), safe_url),
                    (axum::http::header::HeaderName::from_static("x-decia-browser-loading"), loading_hdr),
                ],
                bytes,
            )
                .into_response()
        }
        None => axum::http::StatusCode::NO_CONTENT.into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct BrowserFastClickPayload {
    pub x: i32,
    pub y: i32,
}

pub async fn browser_fast_click_handler(
    axum::Json(payload): axum::Json<BrowserFastClickPayload>,
) -> axum::Json<serde_json::Value> {
    match crate::browser::browser_fast_click(payload.x, payload.y).await {
        Ok(()) => axum::Json(serde_json::json!({ "ok": true })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[derive(serde::Deserialize)]
pub struct BrowserWheelPayload {
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub dx: i32,
    pub dy: i32,
}

pub async fn browser_wheel_handler(
    axum::Json(payload): axum::Json<BrowserWheelPayload>,
) -> axum::Json<serde_json::Value> {
    match crate::browser::browser_wheel(payload.x, payload.y, payload.dx, payload.dy).await {
        Ok(()) => axum::Json(serde_json::json!({ "ok": true })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[derive(serde::Deserialize)]
pub struct BrowserKeyPayload {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub text: Option<String>,
}

pub async fn browser_key_handler(
    axum::Json(payload): axum::Json<BrowserKeyPayload>,
) -> axum::Json<serde_json::Value> {
    match crate::browser::browser_send_key(&payload.key, payload.text.as_deref()).await {
        Ok(()) => axum::Json(serde_json::json!({ "ok": true })),
        Err(e) => axum::Json(serde_json::json!({ "ok": false, "error": e })),
    }
}

#[derive(Deserialize)]
pub struct SessionExportReq {
    pub format: String,   // "md" | "pdf"
    pub filename: String, // suggested filename (e.g. "My Session_2026-11-28_06-30-00.pdf")
    pub content: String,  // markdown text or full HTML document
}

#[cfg(windows)]
fn show_native_save_dialog(default_name: &str, ext: &str) -> Option<String> {
    use std::ffi::c_void;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct OPENFILENAMEW {
        lStructSize: u32,
        hwndOwner: isize,
        hInstance: isize,
        lpstrFilter: *const u16,
        lpstrCustomFilter: *mut u16,
        nMaxCustFilter: u32,
        nFilterIndex: u32,
        lpstrFile: *mut u16,
        nMaxFile: u32,
        lpstrFileTitle: *mut u16,
        nMaxFileTitle: u32,
        lpstrInitialDir: *const u16,
        lpstrTitle: *const u16,
        Flags: u32,
        nFileOffset: u16,
        nFileExtension: u16,
        lpstrDefExt: *const u16,
        lCustData: isize,
        lpfnHook: isize,
        lpTemplateName: *const u16,
        pvReserved: *mut c_void,
        dwReserved: u32,
        FlagsEx: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetSaveFileNameW(lpofn: *mut OPENFILENAMEW) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let filter_str = if ext == "pdf" {
        "PDF Document (*.pdf)\0*.pdf\0All Files (*.*)\0*.*\0\0"
    } else {
        "Markdown File (*.md)\0*.md\0All Files (*.*)\0*.*\0\0"
    };
    let filter_w: Vec<u16> = filter_str.encode_utf16().collect();
    let def_ext_w = to_wide(ext);
    let title_w = to_wide(if ext == "pdf" { "Save Session as PDF" } else { "Save Session as Markdown" });

    let mut file_buf = vec![0u16; 1024];
    for (i, ch) in default_name.encode_utf16().take(file_buf.len() - 1).enumerate() {
        file_buf[i] = ch;
    }

    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = crate::platform::get_app_hwnd();
    ofn.lpstrFilter = filter_w.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file_buf.as_mut_ptr();
    ofn.nMaxFile = file_buf.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.lpstrDefExt = def_ext_w.as_ptr();
    // OFN_OVERWRITEPROMPT (0x2) | OFN_NOCHANGEDIR (0x8) | OFN_PATHMUSTEXIST (0x800)
    ofn.Flags = 0x0000_0002 | 0x0000_0008 | 0x0000_0800;

    let prev_cwd = std::env::current_dir().ok();
    let ok = unsafe { GetSaveFileNameW(&mut ofn) };
    if let Some(cwd) = prev_cwd {
        let _ = std::env::set_current_dir(cwd);
    }
    if ok == 0 {
        return None;
    }
    let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    let chosen = String::from_utf16_lossy(&file_buf[..end]).trim().to_string();
    if chosen.is_empty() { None } else { Some(chosen) }
}

#[cfg(not(windows))]
fn show_native_save_dialog(_default_name: &str, _ext: &str) -> Option<String> {
    None
}

pub async fn sessions_export_file_handler(
    Json(req): Json<SessionExportReq>,
) -> Json<serde_json::Value> {
    let fmt = req.format.trim().to_lowercase();
    if fmt != "md" && fmt != "pdf" {
        return Json(serde_json::json!({ "ok": false, "error": "Unsupported export format" }));
    }

    let filename = req.filename.trim().to_string();
    let content = req.content;

    let res = tokio::task::spawn_blocking(move || -> serde_json::Value {
        let Some(chosen_path) = show_native_save_dialog(&filename, &fmt) else {
            return serde_json::json!({ "ok": true, "cancelled": true });
        };

        if fmt == "md" {
            return match std::fs::write(&chosen_path, content.as_bytes()) {
                Ok(_) => serde_json::json!({ "ok": true, "path": chosen_path }),
                Err(e) => serde_json::json!({ "ok": false, "error": e.to_string() }),
            };
        }

        // Pure-Rust PDF 1.4 generation (zero browser, zero Edge/Chrome, zero Tauri print dialog).
        let fallback_title = filename
            .strip_suffix(".pdf")
            .unwrap_or(&filename)
            .to_string();
        let pdf_bytes = crate::pdf::generate_session_pdf(&content, &fallback_title);
        match std::fs::write(&chosen_path, &pdf_bytes) {
            Ok(_) => serde_json::json!({ "ok": true, "path": chosen_path }),
            Err(e) => serde_json::json!({ "ok": false, "error": format!("Failed to write PDF: {}", e) }),
        }
    })
    .await;

    match res {
        Ok(val) => Json(val),
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
    }
}
