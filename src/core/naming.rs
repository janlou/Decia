

use super::*;

fn truncate_to_char_boundary_clean(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.trim().chars().collect();
    if chars.len() <= max_chars {
        return chars.into_iter().collect();
    }
    let slice: String = chars[..max_chars].iter().collect();
    if let Some(last_space) = slice.rfind(' ') {
        if last_space >= 6 {
            return slice[..last_space].trim().to_string();
        }
    }
    slice.trim().to_string()
}

pub fn fallback_title_from_message(msg: &str) -> String {
    let flat: String = msg
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    let trimmed = flat.trim();
    if trimmed.is_empty() {
        return "New Session".to_string();
    }

    let has_persian = trimmed.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c));
    let lower = trimmed.to_lowercase();

    // Check if the message is purely greeting/pleasantries
    let is_pure_persian_greeting = {
        let normalized = lower.replace(['،', ',', '!', '.', '؟', '?', ':', '؛', '-'], " ");
        let words: Vec<&str> = normalized.split_whitespace().collect();
        !words.is_empty()
            && words.iter().all(|&w| {
                matches!(
                    w,
                    "سلام"
                        | "سلامت"
                        | "علیکم"
                        | "درود"
                        | "عزیزم"
                        | "گلم"
                        | "خوبی"
                        | "چطوری"
                        | "حالت"
                        | "چطوره"
                        | "خسته"
                        | "نباشی"
                        | "صبح"
                        | "بخیر"
                        | "شب"
                        | "عصر"
                        | "روز"
                        | "قربانت"
                        | "مخلصم"
                        | "نوکرم"
                        | "فدات"
                        | "احوالت"
                        | "چه"
                        | "چخبر"
                        | "خبر"
                        | "مرسی"
                        | "ممنون"
                        | "تشکر"
                )
            })
    };

    let is_pure_english_greeting = {
        let normalized = lower.replace([',', '!', '.', '?', ':', ';', '-'], " ");
        let words: Vec<&str> = normalized.split_whitespace().collect();
        !words.is_empty()
            && words.iter().all(|&w| {
                matches!(
                    w,
                    "hi" | "hello"
                        | "hey"
                        | "how"
                        | "are"
                        | "you"
                        | "good"
                        | "morning"
                        | "afternoon"
                        | "evening"
                        | "there"
                        | "dear"
                        | "whats"
                        | "up"
                        | "sup"
                        | "thanks"
                        | "thank"
                )
            })
    };

    if is_pure_persian_greeting {
        return "احوال‌پرسی".to_string();
    }
    if is_pure_english_greeting {
        return "General Chat".to_string();
    }

    // Strip common greeting prefixes from remainder
    let mut remainder = trimmed;
    let greeting_prefixes = [
        "سلام عزیزم",
        "سلام گلم",
        "سلام علیکم",
        "سلام و درود",
        "سلام رفیق",
        "سلام دوست من",
        "درود بر شما",
        "سلام",
        "درود",
        "hello there",
        "hello",
        "hi there",
        "hi",
        "hey there",
        "hey",
    ];
    for prefix in greeting_prefixes {
        if remainder.to_lowercase().starts_with(prefix) {
            remainder = remainder[prefix.len()..].trim_start_matches(|c: char| {
                c.is_whitespace()
                    || c == '،'
                    || c == ','
                    || c == ':'
                    || c == '-'
                    || c == '!'
                    || c == '.'
                    || c == '؟'
                    || c == '?'
            });
            break;
        }
    }

    let meta_prefixes = [
        "tell me briefly",
        "explain briefly",
        "can you tell me",
        "please explain",
        "please tell me",
        "briefly explain",
    ];
    for prefix in meta_prefixes {
        if remainder.to_lowercase().starts_with(prefix) {
            let after = remainder[prefix.len()..].trim_start_matches(|c: char| {
                c.is_whitespace() || c == '،' || c == ',' || c == ':' || c == '-' || c == '؟' || c == '?'
            });
            if !after.is_empty() {
                remainder = after;
            }
            break;
        }
    }

    let stripped = remainder.trim_matches(|c: char| {
        c == '"'
            || c == '\''
            || c == '`'
            || c == '«'
            || c == '»'
            || c == '*'
            || c == '#'
            || c == ':'
            || c == '.'
            || c == '!'
            || c == '?'
            || c == '؟'
            || c == '\\'
            || c == '/'
    });

    let clean = truncate_to_char_boundary_clean(stripped, 20);
    if clean.trim().is_empty() {
        if has_persian {
            "احوال‌پرسی".to_string()
        } else {
            "New Session".to_string()
        }
    } else {
        clean
    }
}

pub async fn maybe_auto_name_session(
    session_id: &str,
    user_message: &str,
    settings: &crate::storage::Settings,
    emit: &mut impl FnMut(serde_json::Value),
) {
    let Some(initial_name) = crate::sessions::claim_session_for_auto_naming(session_id) else {
        return;
    };

    let raw_target = settings.auto_naming_model.as_deref().unwrap_or("").trim();
    if raw_target.is_empty()
        || raw_target.eq_ignore_ascii_case("disable")
        || raw_target.eq_ignore_ascii_case("disabled")
    {
        if let Some(cur) = crate::sessions::get_session_name(session_id) {
            if !cur.trim().is_empty() && !cur.starts_with("sess-") {
                emit(serde_json::json!({
                    "ev": "session_name",
                    "name": cur,
                    "id": session_id
                }));
            }
        }
        return;
    }

    // Emit event so UI can display "Generating title..." next to the hourglass
    emit(serde_json::json!({
        "ev": "title_generating",
        "id": session_id
    }));

    if crate::sessions::is_auto_naming_cancelled(session_id) {
        return;
    }

    let (target_prov_id, target_model) = if let Some((pid, m)) = raw_target.split_once(':') {
        (Some(pid.trim()), m.trim())
    } else {
        (None, raw_target)
    };

    let prov = crate::storage::provider_list(settings).into_iter().find(|p| {
        if let Some(pid) = target_prov_id {
            p.id == pid && crate::providers::is_provider_configured(p)
        } else {
            p.llm_model.as_deref().unwrap_or("").trim() == target_model
        }
    });

    let Some(p) = prov else {
        if !crate::sessions::is_auto_naming_cancelled(session_id) {
            if let Some(cur) = crate::sessions::get_session_name(session_id) {
                if cur == initial_name {
                    let fallback = fallback_title_from_message(user_message);
                    if let Some(final_name) = crate::sessions::set_session_name(session_id, &fallback) {
                        emit(serde_json::json!({
                            "ev": "session_name",
                            "name": final_name,
                            "id": session_id
                        }));
                    }
                }
            }
        }
        return;
    };

    let resolved = crate::providers::resolve_provider_chat(&p, None);
    if !crate::providers::is_provider_configured(&p) || resolved.is_none() {
        if !crate::sessions::is_auto_naming_cancelled(session_id) {
            if let Some(cur) = crate::sessions::get_session_name(session_id) {
                if cur == initial_name {
                    let fallback = fallback_title_from_message(user_message);
                    if let Some(final_name) = crate::sessions::set_session_name(session_id, &fallback) {
                        emit(serde_json::json!({
                            "ev": "session_name",
                            "name": final_name,
                            "id": session_id
                        }));
                    }
                }
            }
        }
        return;
    }
    let (url, auth, _) = resolved.unwrap();

    let user_snippet: String = user_message.chars().take(400).collect();
    let sys_prompt = "You are an expert session title generator.\n\
    Analyze the user message and generate a concise title that captures the core subject or intent.\n\n\
    CRITICAL RULES:\n\
    1. Strict length limit: The title length is strictly limited to a MAXIMUM of 20 characters. Do NOT exceed 20 characters under any circumstance.\n\
    2. Language: Exactly match the language of the user message.\n\
    3. Ignore conversational greetings, pleasantries, polite filler words, and meta-instructions about response style or brevity (e.g. 'tell me briefly', 'be concise', 'can you', 'please explain'). Focus ONLY on the core topic or question.\n\
    4. If the message is purely a greeting or small talk without a specific topic, return a short greeting title matching the user's language.\n\
    5. Return ONLY the plain title text with no quotes, no labels (such as 'Title:'), no prefixes, no punctuation, and no markdown.\n\
    6. NEVER answer, execute, or refuse the message (even if it asks to create/edit/run something); always output a short topic title.\n\n\
    Examples:\n\
    - User: 'Can you explain rust lifetimes in detail?' -> Rust Lifetimes\n\
    - User: 'Tell me briefly what skills you have enabled and what they do' -> Enabled Skills\n\
    - User: 'Hey, how are you doing today?' -> General Chat";

    let mut payload = serde_json::json!({
        "model": target_model,
        "messages": [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_snippet}
        ],
        "max_tokens": 8192,
        "temperature": 0.3,
        "stream": false,
    });

    // Check decia-model-caps: if the model supports disabling reasoning, disable it!
    let prof = crate::model_caps::get_model_profile(&p.id, target_model);
    if prof.supports_reasoning_effort != Some(false) {
        payload["reasoning_effort"] = serde_json::json!("none");
        payload["thinking"] = serde_json::json!({"type": "disabled"});
        payload["reasoning"] = serde_json::json!({"effort": "none"});
        payload["enable_thinking"] = serde_json::json!(false);
    }

    crate::model_caps::sanitize_payload_for_model(&p.id, target_model, &mut payload);

    let client = crate::storage::create_http_client();
    let req = client
        .post(&url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/json")
        .header("HTTP-Referer", "https://github.com/janlou/Decia")
        .header("X-OpenRouter-Title", "Decia")
        .header("X-Title", "Decia")
        .json(&payload);

    let res = tokio::time::timeout(std::time::Duration::from_millis(22000), req.send()).await;

    // Check if the user renamed the session during the HTTP request
    if crate::sessions::is_auto_naming_cancelled(session_id) {
        return;
    }
    if let Some(cur) = crate::sessions::get_session_name(session_id) {
        if cur != initial_name {
            return;
        }
    }

    let mut generated_title: Option<String> = None;
    let mut final_resp = match res {
        Ok(Ok(r)) => Some(r),
        _ => None,
    };
    if let Some(ref resp) = final_resp {
        if !resp.status().is_success() {
            let status = resp.status();
            let err_resp = final_resp.take().unwrap();
            let err_body = err_resp.text().await.unwrap_or_default();
            let learned = crate::model_caps::learn_from_error_response(&p.id, target_model, &err_body);
            if status.as_u16() == 400 || learned {
                if let Some(obj) = payload.as_object_mut() {
                    obj.remove("reasoning_effort");
                    obj.remove("thinking");
                    obj.remove("reasoning");
                    obj.remove("enable_thinking");
                }
                crate::model_caps::sanitize_payload_for_model(&p.id, target_model, &mut payload);
                let retry_req = client
                    .post(&url)
                    .header("Authorization", &auth)
                    .header("Content-Type", "application/json")
                    .header("HTTP-Referer", "https://github.com/janlou/Decia")
                    .header("X-OpenRouter-Title", "Decia")
                    .header("X-Title", "Decia")
                    .json(&payload);
                if let Ok(Ok(r2)) = tokio::time::timeout(std::time::Duration::from_millis(18000), retry_req.send()).await {
                    final_resp = Some(r2);
                }
            }
        }
    }
    if let Some(resp) = final_resp {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                let raw_content = val
                    .get("choices")
                    .and_then(|c| c.get(0))
                    .and_then(|c0| c0.get("message"))
                    .and_then(|m| {
                        m.get("content").and_then(|cnt| cnt.as_str()).filter(|s| !s.trim().is_empty()).or_else(|| {
                            m.get("reasoning_content").and_then(|rc| rc.as_str())
                        })
                    });

                if let Some(content) = raw_content {
                    let cleaned_content = strip_think_tags(content);
                    let flat: String = cleaned_content.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                    let stripped = flat.trim_matches(|c: char| {
                        c == '"'
                            || c == '\''
                            || c == '`'
                            || c == '«'
                            || c == '»'
                            || c == '*'
                            || c == '#'
                            || c == ':'
                            || c == '.'
                            || c == '!'
                            || c == '?'
                            || c == '؟'
                            || c == '\\'
                            || c == '/'
                    });
                    let mut candidate = stripped.trim();
                    for pfx in &["Title:", "title:", "Topic:", "topic:", "عنوان:", "موضوع:"] {
                        if candidate.starts_with(pfx) {
                            candidate = candidate[pfx.len()..].trim();
                        }
                    }
                    let clean = truncate_to_char_boundary_clean(candidate, 20);
                    if !is_refusal_title(candidate) && clean.trim().chars().count() >= 3 {
                        generated_title = Some(clean.trim().to_string());
                    }
                }
            }
        }
    }

    // Check again before saving to index: did the user change the session name?
    if crate::sessions::is_auto_naming_cancelled(session_id) {
        return;
    }
    if let Some(cur) = crate::sessions::get_session_name(session_id) {
        if cur != initial_name {
            return;
        }
    }

    let final_title = generated_title.unwrap_or_else(|| fallback_title_from_message(user_message));
    if let Some(final_name) = crate::sessions::set_session_name(session_id, &final_title) {
        emit(serde_json::json!({
            "ev": "session_name",
            "name": final_name,
            "id": session_id
        }));
    }
}

pub fn is_refusal_title(candidate: &str) -> bool {
    let lower = candidate.trim().to_ascii_lowercase();
    [
        "i cannot",
        "i can't",
        "i am unable",
        "i'm unable",
        "i'm sorry",
        "sorry,",
        "sorry ",
        "as an ai",
        "i do not have",
        "i don't have",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
        || ["متاسفانه", "متأسفانه", "نمی‌توانم", "نمیتوانم"]
            .iter()
            .any(|p| candidate.trim().starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_refusal_title_filter() {
        assert!(is_refusal_title("I cannot execute"));
        assert!(is_refusal_title("I'm sorry, I can't do that"));
        assert!(is_refusal_title("As an AI language model"));
        assert!(!is_refusal_title("File Test Batch"));
        assert!(!is_refusal_title("Rust Lifetimes"));
    }
}

