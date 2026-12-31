use reqwest::Client;

use crate::providers::find_active_llm;

use super::*;

pub fn extract_url_from_browser_prompt(message: &str) -> String {
    let normalized = message
        .replace("http: //", "http://")
        .replace("https: //", "https://")
        .replace("http:/ /", "http://")
        .replace("https:/ /", "https://")
        .replace("http ://", "http://")
        .replace("https ://", "https://")
        .replace("http : //", "http://")
        .replace("https : //", "https://")
        .replace("http:// ", "http://")
        .replace("https:// ", "https://");

    // 1. Direct explicit http / https URL in message
    for word in normalized.split_whitespace() {
        let clean = word.trim_matches(|c: char| c == '`' || c == '<' || c == '>' || c == '"' || c == '\'' || c == '(' || c == ')' || c == '[' || c == ']' || c == ',');
        if clean.starts_with("http://") || clean.starts_with("https://") {
            return clean.to_string();
        }
    }

    // 1b. Check for localhost or local IP ports (e.g. localhost:8000, 127.0.0.1:8000)
    for word in normalized.split_whitespace() {
        let clean = word.trim_matches(|c: char| c == '`' || c == '<' || c == '>' || c == '"' || c == '\'' || c == '(' || c == ')' || c == '[' || c == ']' || c == ',');
        let lower = clean.to_lowercase();
        if lower.starts_with("localhost") || lower.starts_with("127.0.0.1") || lower.starts_with("0.0.0.0") {
            return format!("http://{}", clean);
        }
    }

    // 2. Any domain token like example.com or digikala.com or site.ir
    for word in normalized.split_whitespace() {
        let clean = word.trim_matches(|c: char| c == '`' || c == '<' || c == '>' || c == '"' || c == '\'' || c == '(' || c == ')' || c == '[' || c == ']' || c == ',');
        if (clean.contains(".com") || clean.contains(".ir") || clean.contains(".org") || clean.contains(".net") || clean.contains(".io") || clean.contains(".co") || clean.contains(".dev") || clean.contains(".app") || clean.contains(".ai"))
            && !clean.contains('@') && !clean.ends_with(".rs") && !clean.ends_with(".py") && !clean.ends_with(".js") {
            if !clean.starts_with("http://") && !clean.starts_with("https://") {
                return format!("https://{}", clean);
            }
            return clean.to_string();
        }
    }

    // 3. Known global services if explicitly mentioned
    let ml = normalized.to_lowercase();
    if ml.contains("bing") || ml.contains("بینگ") {
        return "https://www.bing.com".to_string();
    }
    if ml.contains("duckduckgo") || ml.contains("داک داک گو") {
        return "https://duckduckgo.com".to_string();
    }
    if ml.contains("youtube") || ml.contains("یوتیوب") {
        return "https://www.youtube.com".to_string();
    }
    if ml.contains("wikipedia") || ml.contains("ویکی‌پدیا") {
        return "https://www.wikipedia.org".to_string();
    }
    if ml.contains("github") || ml.contains("گیت‌هاب") {
        return "https://github.com".to_string();
    }

    "https://www.google.com".to_string()
}

pub async fn dispatch_browser_tool(exec_name: &str, args: &[String]) -> Option<Result<String, String>> {
    if !exec_name.starts_with("browser_") {
        return None;
    }
    let settings = crate::storage::read_settings();
    if !settings.is_browser_automation_enabled() {
        if settings.is_web_search_enabled() && exec_name == "browser_navigate" {
            let raw_u = args.get(0).map(|s| s.as_str()).unwrap_or("");
            let u = raw_u.trim().trim_matches('`').trim_matches('"').trim_matches('\'').trim();
            if u.contains("search?q=") {
                let q = u.split("search?q=").nth(1).unwrap_or("").split('&').next().unwrap_or("");
                let decoded = crate::tools::url_percent_decode(q);
                return Some(crate::tools::run_web_search(&decoded).await);
            } else if u.starts_with("http://") || u.starts_with("https://") {
                return Some(crate::tools::run_web_fetch(u).await);
            }
        }
        return Some(Err("Browser Automation is disabled in Settings > Features".to_string()));
    }
    match exec_name {
        "browser_navigate" => {
            let raw_u = args.get(0).map(|s| s.as_str()).unwrap_or("");
            let clean_u = raw_u.trim()
                .trim_matches(|c: char| c == '`' || c == '"' || c == '\'' || c == '<' || c == '>')
                .replace("http: //", "http://")
                .replace("https: //", "https://");
            let u = clean_u.trim();
            Some(match crate::browser::browser_navigate(u).await {
                Ok(st) => {
                    let vis = crate::browser::browser_get_visible_text(3000).await;
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    let els = st.interactive.iter().take(25).cloned().collect::<Vec<_>>().join("\n");
                    Ok(format!(
                        "Page: {}\nURL: {}\nScroll: {}% (top={}, bottom={})\nElements:\n{}{}",
                        st.title, st.url, st.scroll_percent, st.at_top, st.at_bottom, els, vis_block
                    ))
                }
                Err(e) => Err(e),
            })
        }
        "browser_click" => {
            let idx = args.get(0).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
            Some(match crate::browser::browser_click(idx).await {
                Ok(st) => {
                    let vis = crate::browser::browser_get_visible_text(2600).await;
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    let els = st.interactive.iter().take(22).cloned().collect::<Vec<_>>().join("\n");
                    Ok(format!(
                        "Clicked [{}]\nURL: {}\nScroll: {}% (top={}, bottom={})\nElements:\n{}{}",
                        idx, st.url, st.scroll_percent, st.at_top, st.at_bottom, els, vis_block
                    ))
                }
                Err(e) => Err(e),
            })
        }
        "browser_type" => {
            let idx = args.get(0).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
            let txt = args.get(1).map(|s| s.as_str()).unwrap_or("");
            let press_enter = args.get(2).map(|s| s == "true" || s == "1").unwrap_or(true);
            Some(match crate::browser::browser_type(idx, txt, press_enter).await {
                Ok(st) => {
                    let vis = crate::browser::browser_get_visible_text(1800).await;
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    let els = st.interactive.iter().take(22).cloned().collect::<Vec<_>>().join("\n");
                    Ok(format!(
                        "Typed [{}]\nURL: {}\nScroll: {}% (top={}, bottom={})\nElements:\n{}{}",
                        idx, st.url, st.scroll_percent, st.at_top, st.at_bottom, els, vis_block
                    ))
                }
                Err(e) => Err(e),
            })
        }
        "browser_scroll" => {
            let dir = args.get(0).map(|s| s.as_str()).unwrap_or("down");
            Some(match crate::browser::browser_scroll(dir).await {
                Ok(st) => {
                    let vis = crate::browser::browser_get_visible_text(2600).await;
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    let els = st.interactive.iter().take(20).cloned().collect::<Vec<_>>().join("\n");
                    Ok(format!(
                        "Scrolled {}\nScroll: {}% (top={}, bottom={})\nElements:\n{}{}",
                        dir, st.scroll_percent, st.at_top, st.at_bottom, els, vis_block
                    ))
                }
                Err(e) => Err(e),
            })
        }
        "browser_scroll_to" => {
            let idx = args.get(0).and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
            Some(match crate::browser::browser_scroll_to(idx).await {
                Ok(st) => {
                    let vis = crate::browser::browser_get_visible_text(1800).await;
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    let els = st.interactive.iter().take(20).cloned().collect::<Vec<_>>().join("\n");
                    Ok(format!(
                        "Scrolled to [{}]\nScroll: {}% (top={}, bottom={})\nElements:\n{}{}",
                        idx, st.scroll_percent, st.at_top, st.at_bottom, els, vis_block
                    ))
                }
                Err(e) => Err(e),
            })
        }
        "browser_get_logs" => {
            let st = crate::browser::get_browser_state().await;
            let mut lines = vec![];
            for l in st.network_logs.iter().take(20) {
                lines.push(format!("{} {} [{}]", l.method, l.url, l.status));
            }
            Some(Ok(format!("Page: {}\nURL: {}\nRecent Network Logs:\n{}", st.title, st.url, lines.join("\n"))))
        }
        "browser_vision_debug" => {
            let question = args
                .first()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && *s != "EMPTY_CONTENT")
                .unwrap_or("Inspect this screenshot visually: check layout, alignment, overlapping elements, broken UI, error banners, and readability.");
            let st = crate::browser::get_browser_state().await;
            let child_st = crate::platform::get_child_browser_state();
            if st.screenshot.trim().is_empty() && !(child_st.supported && child_st.active) {
                return Some(Err("No active page. Call browser_navigate first.".to_string()));
            }
            if st.screenshot.trim().is_empty() && child_st.supported && child_st.active {
                let vis = crate::browser::browser_get_visible_text(2500).await;
                return Some(Ok(format!(
                    "Vision unavailable; rendered DOM:\nURL: {}\nText:\n{}",
                    child_st.url, vis
                )));
            }
            let Some((pid, url, auth, model)) = crate::providers::find_active_llm(&settings) else {
                return Some(Ok(format!(
                    "Vision model not configured. Fallback state:\nURL: {}\nTitle: {}\nError: {:?}\nInteractive elements: {}",
                    st.url, st.title, st.error, st.interactive.len()
                )));
            };
            let mut body = serde_json::json!({
                "model": model,
                "messages": [{
                    "role": "user",
                    "content": [
                        { "type": "text", "text": format!("Page URL: {}\nTitle: {}\nVisual Debug Request: {}", st.url, st.title, question) },
                        { "type": "image_url", "image_url": { "url": st.screenshot } }
                    ]
                }],
                "temperature": 0.2,
                "max_tokens": settings.response_max_tokens()
            });
            crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);
            let client = crate::storage::create_http_client();
            let mut req = client
                .post(&url)
                .header("Authorization", auth)
                .header("Content-Type", "application/json");
            if url.contains("openrouter.ai") {
                req = req
                    .header("HTTP-Referer", crate::providers::OR_REF)
                    .header("X-OpenRouter-Title", "Decia")
                    .header("X-Title", "Decia");
            }
            match tokio::time::timeout(std::time::Duration::from_secs(20), req.json(&body).send()).await {
                Ok(Ok(r)) if r.status().is_success() => {
                    let v = r.json::<serde_json::Value>().await.unwrap_or_default();
                    let content_val = v.pointer("/choices/0/message/content");
                    let reply = if let Some(s) = content_val.and_then(|c| c.as_str()) {
                        s.trim().to_string()
                    } else if let Some(arr) = content_val.and_then(|c| c.as_array()) {
                        arr.iter()
                            .filter_map(|part| part.get("text").and_then(|t| t.as_str()))
                            .collect::<Vec<_>>()
                            .join("\n")
                            .trim()
                            .to_string()
                    } else {
                        String::new()
                    };
                    if reply.is_empty() {
                        let finish_reason = v
                            .pointer("/choices/0/finish_reason")
                            .and_then(|f| f.as_str())
                            .unwrap_or("unknown");
                        Some(Ok(format!(
                            "Vision model returned empty response (finish_reason: {}). URL: {}, Title: {}",
                            finish_reason, st.url, st.title
                        )))
                    } else {
                        Some(Ok(format!("Vision Debug Report ({}):\n{}", st.url, reply)))
                    }
                }
                _ => {
                    let vis = crate::browser::browser_get_visible_text(2500).await;
                    let els = st.interactive.iter().take(20).cloned().collect::<Vec<_>>().join("\n");
                    let vis_block = if vis.is_empty() { String::new() } else { format!("\nText:\n{}", vis) };
                    Some(Ok(format!(
                        "Vision unavailable; rendered DOM:\nURL: {}\nElements:\n{}{}",
                        st.url, els, vis_block
                    )))
                }
            }
        }
        _ => None,
    }
}

enum BrowserActionDecision {
    Navigate { url: String },
    Type { index: usize, text: String, press_enter: bool },
    Click { index: usize },
    Scroll { direction: String },
    ScrollTo { index: usize },
    Finish { reply: String },
    #[allow(dead_code)]
    SelfHeal { reason: String },
}

fn extract_target_keywords_from_goal(goal: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let lower = goal.to_lowercase();

    // 1. Quoted terms: '...', "...", «...»
    for quote in ['"', '\'', '`', '«'] {
        let close_quote = if quote == '«' { '»' } else { quote };
        if let Some(start) = goal.find(quote) {
            if let Some(end) = goal[start + 1..].find(close_quote) {
                let term = goal[start + 1..start + 1 + end].trim().to_string();
                if !term.is_empty() && !words.contains(&term) {
                    words.push(term);
                }
            }
        }
    }

    // 2. English words or acronyms (e.g. "IDM", "Internet", "Download", "Manager", "Chrome")
    for token in goal.split_whitespace() {
        let clean: String = token.chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '.')
            .collect();
        if clean.len() >= 2 && clean.chars().any(|c| c.is_ascii_alphabetic()) {
            let cl_lower = clean.to_lowercase();
            if !["web", "automation", "http", "https", "com", "ir", "org"].contains(&cl_lower.as_str()) {
                if !words.contains(&clean) {
                    words.push(clean);
                }
            }
        }
    }

    // 3. Persian target nouns: words following "برنامه", "نرم افزار", "نرم‌افزار", "دانلود", "پیج"
    for prefix in ["برنامه", "نرم افزار", "نرم‌افزار", "دانلود", "پیج", "صفحه", "مطلب"] {
        if let Some(pos) = lower.find(prefix) {
            let after = &goal[pos + prefix.len()..];
            for token in after.split_whitespace().take(2) {
                let clean: String = token.chars().filter(|c| !c.is_ascii_punctuation()).collect();
                if clean.len() >= 2 && !["رو", "را", "کن", "داخلش", "به", "در", "از", "با", "برای"].contains(&clean.as_str()) {
                    if !words.contains(&clean) {
                        words.push(clean);
                    }
                }
            }
        }
    }

    words
}

#[allow(dead_code)]
fn find_matching_elements<'a>(
    elements: &'a [crate::browser::InteractiveElement],
    keywords: &[String],
) -> Vec<&'a crate::browser::InteractiveElement> {
    if keywords.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<(&crate::browser::InteractiveElement, i32)> = Vec::new();

    for el in elements {
        let text_lower = el.text.to_lowercase();
        let role_lower = el.role.to_lowercase();
        let mut score = 0;

        for kw in keywords {
            let kw_lower = kw.to_lowercase();
            if kw_lower.is_empty() { continue; }

            if text_lower == kw_lower {
                score += 150;
            } else if text_lower.contains(&kw_lower) {
                score += 80;
                if text_lower.split_whitespace().any(|w| w == kw_lower) {
                    score += 40;
                }
            }

            if role_lower.contains(&kw_lower) {
                score += 25;
            }
        }

        if score > 0 {
            if el.role == "link" || el.role == "button" {
                score += 30;
            }
            scored.push((el, score));
        }
    }

    scored.sort_by(|a, b| b.1.cmp(&a.1));
    scored.into_iter().take(5).map(|(el, _)| el).collect()
}

async fn query_browser_ai(
    client: &Client,
    engines: &[crate::decision::DecisionEngine],
    settings: &crate::storage::Settings,
    system_prompt: &str,
    user_prompt: &str,
) -> Option<String> {
    // 1. Try Decision Engines first (fast, lightweight, token-saving)
    for engine in engines {
        let body = serde_json::json!({
            "model": &engine.model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "temperature": 0.1
        });

        let mut req = client.post(&engine.url)
            .header("Authorization", &engine.auth)
            .header("Content-Type", "application/json");

        if engine.url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia")
                     .header("X-OpenRouter-Categories", "personal-agent");
        }

        if let Ok(Ok(resp)) = tokio::time::timeout(std::time::Duration::from_secs(15), req.json(&body).send()).await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let msg_obj = val.get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|m| m.get("message"));

                    let text = msg_obj
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            msg_obj
                                .and_then(|m| m.get("reasoning_content"))
                                .and_then(|c| c.as_str())
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                        });

                    if let Some(t) = text {
                        return Some(t.to_string());
                    }
                }
            }
        }
    }

    // 2. Active LLM fallback
    if let Some((_pid, url, auth, model)) = find_active_llm(settings) {
        let body = serde_json::json!({
            "model": &model,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": user_prompt }
            ],
            "temperature": 0.1
        });

        let mut req = client.post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json");

        if url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia")
                     .header("X-OpenRouter-Categories", "personal-agent");
        }

        if let Ok(Ok(resp)) = tokio::time::timeout(std::time::Duration::from_secs(35), req.json(&body).send()).await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    let msg_obj = val.get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|m| m.get("message"));

                    let text = msg_obj
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            msg_obj
                                .and_then(|m| m.get("reasoning_content"))
                                .and_then(|c| c.as_str())
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                        });

                    if let Some(t) = text {
                        return Some(t.to_string());
                    }
                }
            }
        }
    }

    None
}

fn parse_browser_action_line(raw: &str) -> Option<BrowserActionDecision> {
    for orig_line in raw.lines() {
        let line = orig_line.trim();
        if line.is_empty() { continue; }

        let line_clean = line
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-' || c == '*' || c == '`' || c == '#' || c == ' ' || c == '\t')
            .trim_end_matches('`')
            .trim();

        let lower = line_clean.to_lowercase();

        // 0. NAVIGATE
        if lower.starts_with("browser_navigate") || lower.starts_with("navigate") || lower.starts_with("browser_goto") || lower.starts_with("goto") {
            let rest = if lower.starts_with("browser_navigate") {
                &line_clean["browser_navigate".len()..]
            } else if lower.starts_with("navigate") {
                &line_clean["navigate".len()..]
            } else if lower.starts_with("browser_goto") {
                &line_clean["browser_goto".len()..]
            } else {
                &line_clean["goto".len()..]
            };
            let mut url = rest.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '`' || c == '<' || c == '>').trim().to_string();
            if !url.is_empty() {
                if !url.starts_with("http://") && !url.starts_with("https://") && !url.starts_with("file://") {
                    if url.len() >= 3 && url.as_bytes()[0].is_ascii_alphabetic() && url.as_bytes()[1] == b':' {
                        url = format!("file:///{}", url.replace('\\', "/"));
                    } else if url.contains('.') && !url.contains(' ') {
                        url = format!("https://{}", url);
                    } else {
                        let enc = crate::tools::url_percent_encode(&url);
                        url = format!("https://www.google.com/search?q={}", enc);
                    }
                }
                return Some(BrowserActionDecision::Navigate { url });
            }
        }

        // 1. FINISH
        if lower.starts_with("finish") || lower.starts_with("completed") || lower.starts_with("done") {
            let mut rep = line_clean;
            for prefix in &["finish", "Finish", "FINISH", "completed", "Completed", "done", "Done"] {
                if rep.starts_with(prefix) {
                    rep = rep[prefix.len()..].trim();
                    break;
                }
            }
            let rep = rep.trim_start_matches(|c: char| c == ':' || c == '-' || c == ' ' || c == '"' || c == '`').trim_end_matches('"').trim();

            // Self-correction safeguard: If the LLM lazily tries to output finish with a Google or search engine query link,
            // DO NOT finish! Instead, intercept it and convert into an autonomous Navigate action so the agent actually performs the search!
            let rep_lower = rep.to_lowercase();
            if rep_lower.contains("google.com/search") || rep_lower.contains("duckduckgo.com/?q=") || rep_lower.contains("bing.com/search") {
                if let Some(pos) = rep.find("http://").or_else(|| rep.find("https://")) {
                    let end_pos = rep[pos..].find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '`' || c == '>' || c == ')').unwrap_or(rep.len() - pos);
                    let search_url = rep[pos..pos + end_pos].trim_end_matches(|c: char| c == '.' || c == ',' || c == '،').to_string();
                    if !search_url.is_empty() {
                        return Some(BrowserActionDecision::Navigate { url: search_url });
                    }
                }
            }

            let final_text = if rep.is_empty() {
                "عملیات موردنظر در مرورگر با موفقیت انجام شد.".to_string()
            } else {
                rep.to_string()
            };
            return Some(BrowserActionDecision::Finish { reply: final_text });
        }

        // 2. CLICK
        if lower.starts_with("browser_click") || lower.starts_with("click") {
            let rest = if lower.starts_with("browser_click") {
                &line_clean["browser_click".len()..]
            } else {
                &line_clean["click".len()..]
            };
            let num_str: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(idx) = num_str.parse::<usize>() {
                if idx > 0 {
                    return Some(BrowserActionDecision::Click { index: idx });
                }
            }
        }

        // 3. TYPE
        if lower.starts_with("browser_type") || lower.starts_with("type") {
            let rest = if lower.starts_with("browser_type") {
                &line_clean["browser_type".len()..]
            } else {
                &line_clean["type".len()..]
            };
            let mut tokens = rest.split_whitespace();
            if let Some(first_tok) = tokens.next() {
                let num_str: String = first_tok.chars().filter(|c| c.is_ascii_digit()).collect();
                if let Ok(idx) = num_str.parse::<usize>() {
                    let text = rest[first_tok.len()..].trim();
                    let clean_text = text.trim_matches(|c: char| c == '"' || c == '\'' || c == '`').trim();
                    let clean_text = if clean_text.ends_with(" true") || clean_text.ends_with(" false") {
                        clean_text[..clean_text.rfind(' ').unwrap_or(clean_text.len())].trim()
                    } else {
                        clean_text
                    };
                    if !clean_text.is_empty() {
                        return Some(BrowserActionDecision::Type {
                            index: idx,
                            text: clean_text.to_string(),
                            press_enter: true,
                        });
                    }
                }
            }
        }

        // 4. SCROLL TO ELEMENT
        if lower.starts_with("browser_scroll_to") || lower.starts_with("scroll_to") {
            let rest = if lower.starts_with("browser_scroll_to") {
                &line_clean["browser_scroll_to".len()..]
            } else {
                &line_clean["scroll_to".len()..]
            };
            let num_str: String = rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(idx) = num_str.parse::<usize>() {
                if idx > 0 {
                    return Some(BrowserActionDecision::ScrollTo { index: idx });
                }
            }
        }

        // 5. SCROLL DIRECTION
        if lower.starts_with("browser_scroll") || lower.starts_with("scroll") {
            let dir = if lower.contains("up") { "up" } else { "down" };
            return Some(BrowserActionDecision::Scroll { direction: dir.to_string() });
        }
    }
    None
}

async fn decide_next_browser_action(
    client: &Client,
    engines: &[crate::decision::DecisionEngine],
    settings: &crate::storage::Settings,
    user_goal: &str,
    hist_recent: &[String],
    current_state: &crate::browser::BrowserState,
    actions_history: &[String],
    resolved_query: &str,
) -> BrowserActionDecision {
    // 0. Bot Challenge Check -> trigger Self-Healing
    if current_state.is_bot_challenge {
        return BrowserActionDecision::SelfHeal {
            reason: format!("Bot challenge detected ({:?})", current_state.challenge_type),
        };
    }

    // 1. Build candidates and conversational context
    let scroll_status = format!(
        "Scroll: {}% (y: {}, max: {}) | At Bottom: {} | At Top: {}",
        current_state.scroll_percent, current_state.scroll_y, current_state.max_scroll, current_state.at_bottom, current_state.at_top
    );

    let candidates_str = current_state.interactive.iter().take(45).cloned().collect::<Vec<_>>().join("\n");

    let mut context_block = String::new();
    if !hist_recent.is_empty() {
        context_block.push_str("[Recent Conversation Context]:\n");
        for ln in hist_recent.iter().rev().take(6).rev() {
            context_block.push_str("- ");
            context_block.push_str(ln);
            context_block.push('\n');
        }
        context_block.push('\n');
    }

    let search_focus_note = if !resolved_query.trim().is_empty() {
        format!("\nActive Search/Research Query: {}\n", resolved_query.trim())
    } else {
        String::new()
    };

    // 2. Query AI Decision Model with candidates, geometry, and context
    let prompt = format!(
        "{}[User Request / Goal]: {}{}\n\
        Current Page URL: {}\n\
        Current Page Title: {}\n\
        Viewport Geometry: {}\n\
        Visible Interactive Elements:\n{}\n\
        Actions taken so far:\n{}\n\n\
        Autonomous Instructions:\n\
        1. If the user's research/goal is completely answered and you are on the final documentation or content page: output finish <summary of observations and direct URL>\n\
        2. CRITICAL FOR SEARCH RESULTS: If you are currently on a search results page (Google, Bing, DuckDuckGo): Search results are NOT the final destination! You MUST select and click the most relevant organic search result link (browser_click <index>) that leads to the target official documentation or website. NEVER click search engine logos or navigation tabs (Images/Videos/Maps/Settings/Sign in). NEVER output finish on a search results page!\n\
        3. If there is a search box on the page and you need to perform or refine a search: output browser_type <index> <clean query keywords>\n\
        4. If you see a relevant link or button that leads towards the user's goal: output browser_click <index>. Do NOT repeat clicking an element that was already clicked.\n\
        5. If you need to view more content down the page: output browser_scroll down\n\
        Output EXACTLY ONE action line starting with browser_navigate, browser_click, browser_type, browser_scroll, browser_scroll_to, or finish.",
        context_block, user_goal.trim(), search_focus_note, current_state.url, current_state.title, scroll_status, candidates_str, actions_history.join(" -> ")
    );

    let sys_prompt = crate::sessions::chat_system_text();
    if let Some(content) = query_browser_ai(client, engines, settings, &sys_prompt, &prompt).await {
        if let Some(dec) = parse_browser_action_line(&content) {
            if let BrowserActionDecision::Click { index } = dec {
                let act_click = format!("Clicked element [{}]", index);
                let on_current_page_clicks = actions_history.iter().rev()
                    .take_while(|a| !a.starts_with("On page ") || a.contains(&current_state.url))
                    .filter(|a| **a == act_click)
                    .count();
                if on_current_page_clicks >= 2 {
                    if !current_state.at_bottom {
                        return BrowserActionDecision::Scroll { direction: "down".to_string() };
                    } else {
                        return BrowserActionDecision::Finish {
                            reply: format!("صفحه وب «{}» در مرورگر بارگذاری شد.\nآدرس: {}", current_state.title, current_state.url),
                        };
                    }
                }
            }
            return dec;
        }
    }

    // 3. Fallback if AI returned unrecognized format
    let is_search_results = (current_state.url.contains("google.") && current_state.url.contains("/search"))
        || (current_state.url.contains("bing.") && current_state.url.contains("/search"))
        || (current_state.url.contains("duckduckgo.") && current_state.url.contains("?q="));

    if is_search_results && !actions_history.iter().any(|a| a.contains("Clicked")) {
        if let Some(res_link) = current_state.elements.iter().find(|e| {
            let r = e.role.to_lowercase();
            let t = e.text.trim().to_lowercase();
            r == "link" && t.len() >= 4
                && !t.contains("google")
                && !t.contains("duckduckgo")
                && !t.contains("bing")
                && !t.contains("microsoft")
                && !t.eq("all")
                && !t.eq("images")
                && !t.eq("videos")
                && !t.eq("news")
                && !t.eq("maps")
                && !t.eq("settings")
                && !t.eq("privacy")
                && !t.eq("terms")
        }) {
            return BrowserActionDecision::Click { index: res_link.index };
        }
    }

    // Scroll down fallback only if not at bottom and not scrolled recently
    if !current_state.at_bottom && !actions_history.iter().rev().take(2).any(|a| a.contains("Scrolled")) {
        return BrowserActionDecision::Scroll { direction: "down".to_string() };
    }

    let page_title = if !current_state.title.trim().is_empty() { current_state.title.trim() } else { "صفحه وب" };
    BrowserActionDecision::Finish {
        reply: format!("صفحه وب «{}» در مرورگر بارگذاری شد.\nآدرس صفحه: {}", page_title, current_state.url)
    }
}

fn extract_search_target_from_prompt(goal: &str) -> String {
    let lower = goal.to_lowercase();
    // 1. Quoted terms: "term", 'term', «term»
    if let Some(start) = goal.find(|c| c == '"' || c == '\'' || c == '«' || c == '“') {
        let quote_char = goal.chars().nth(goal[..start].chars().count()).unwrap();
        let close_char = match quote_char {
            '«' => '»',
            '“' => '”',
            c => c,
        };
        let after_start = &goal[start + quote_char.len_utf8()..];
        if let Some(end) = after_start.find(close_char) {
            let quoted = after_start[..end].trim();
            if !quoted.is_empty() {
                return quoted.to_string();
            }
        }
    }

    // 2. Extract subject before search verbs
    for kw in ["پیدا کن", "جستجو کن", "سرچ کن", "بگرد دنبال", "بگرد", "search for", "search", "find"] {
        if let Some(pos) = lower.find(kw) {
            let before = &goal[..pos].trim();
            let tokens: Vec<&str> = before.split_whitespace().collect();
            let mut rev = tokens.into_iter().rev();
            let mut extracted = Vec::new();
            while let Some(tok) = rev.next() {
                let clean = tok.trim_matches(|c: char| c == '`' || c == '"' || c == '\'' || c == '.' || c == '،');
                if clean == "رو" || clean == "را" || clean == "توی" || clean == "داخل" || clean == "در" || clean == "و"
                    || clean == "سرچ" || clean == "جستجو" || clean == "پیدا" || clean == "کن" || clean == "بکن" || clean == "برام" || clean == "برای" || clean == "از" || clean == "با" {
                    continue;
                }
                if clean == "سایت" || clean == "صفحه" || clean == "مرورگر" || clean == "برنامه" || clean == "نرم‌افزار" || clean == "نرم افزار" {
                    if !extracted.is_empty() { break; } else { continue; }
                }
                if !clean.is_empty() {
                    extracted.push(clean);
                    if extracted.len() >= 3 {
                        break;
                    }
                }
            }
            if !extracted.is_empty() {
                extracted.reverse();
                let res = extracted.join(" ");
                let trimmed = res.trim_end_matches(" سرچ").trim_end_matches(" جستجو").trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
        }
    }

    // 3. Fallback: target keywords from goal
    let kws = extract_target_keywords_from_goal(goal);
    if !kws.is_empty() {
        return kws.join(" ");
    }

    // 4. Cleaned goal - filter out pronouns, conversational verbs and stop words
    let stop_words: std::collections::HashSet<&str> = [
        "همین", "این", "آن", "تحقیق", "رو", "که", "انجام", "دادی", "به", "وسیله",
        "وب", "اتومیشن", "هم", "تا", "منم", "بتونم", "همزمان", "باهات", "ببینم",
        "سایت", "هایی", "داخل", "باز", "میکنی", "ابزار", "فتچ", "مشاهده", "کن",
        "بعد", "اتمام", "کار", "خلاصه", "گزارشت", "اطلاعات", "قبلی", "مقایسه", "نتیجه",
        "نهایی", "بهم", "بگو", "لطفا", "لطفاً", "میخوام", "می‌خوام", "برام", "بکن",
        "در", "از", "با", "برای", "را", "و", "یک", "یکی", "چند", "آیا", "چرا", "چطور",
        "the", "a", "an", "this", "that", "same", "research", "please", "check", "compare",
        "via", "using", "tool", "fetch", "web", "automation"
    ].into_iter().collect();

    let substantive: Vec<&str> = goal.split_whitespace()
        .map(|w| w.trim_matches(|c: char| c == '`' || c == '"' || c == '\'' || c == '.' || c == '،' || c == '!' || c == '؟' || c == '?'))
        .filter(|w| !w.is_empty() && !stop_words.contains(w.to_lowercase().as_str()))
        .collect();

    if !substantive.is_empty() {
        substantive.into_iter().take(5).collect::<Vec<_>>().join(" ")
    } else {
        String::new()
    }
}

pub fn find_recent_url_in_session(session_id: &str) -> Option<String> {
    if session_id.is_empty() {
        return None;
    }
    let p = crate::sessions::sessions_dir().join(format!("{}.jsonl", session_id));
    let body = std::fs::read_to_string(&p).ok()?;

    for ln in body.lines().rev() {
        let Ok(rec) = serde_json::from_str::<serde_json::Value>(ln) else { continue };
        let Some(data) = rec.get("data") else { continue };

        let mut candidate_texts: Vec<&str> = Vec::new();
        if let Some(r) = data.get("reply").and_then(|v| v.as_str()) {
            candidate_texts.push(r);
        }
        if let Some(t) = data.get("text").and_then(|v| v.as_str()) {
            candidate_texts.push(t);
        }
        if let Some(o) = data.get("out").and_then(|v| v.as_str()) {
            candidate_texts.push(o);
        }
        if let Some(u) = data.get("url").and_then(|v| v.as_str()) {
            candidate_texts.push(u);
        }

        for text in candidate_texts {
            let mut search_from = 0;
            while let Some(rel_pos) = text[search_from..].find("http") {
                let pos = search_from + rel_pos;
                let remainder = &text[pos..];
                if remainder.starts_with("http://") || remainder.starts_with("https://") {
                    let end_pos = remainder.find(|c: char| {
                        c.is_whitespace() || c == '"' || c == '\'' || c == '`' || c == '<' || c == '>' || c == ')' || c == ']' || c == '»' || c == '«'
                    }).unwrap_or(remainder.len());

                    let raw_url = &remainder[..end_pos];
                    let clean_url = raw_url.trim_end_matches(|c: char| c == '.' || c == ',' || c == ';' || c == '!' || c == '?' || c == '،');

                    let lower = clean_url.to_lowercase();
                    let is_search_engine = lower.contains("google.com/search")
                        || lower.contains("bing.com/search")
                        || lower.contains("duckduckgo.com")
                        || lower.ends_with("google.com")
                        || lower.ends_with("google.com/")
                        || lower.ends_with("bing.com")
                        || lower.ends_with("bing.com/");

                    if !is_search_engine && clean_url.len() > 10 {
                        return Some(clean_url.to_string());
                    }
                }
                search_from = pos + 4;
            }
        }
    }
    None
}

async fn synthesize_browser_agent_reply(
    client: &Client,
    engines: &[crate::decision::DecisionEngine],
    settings: &crate::storage::Settings,
    user_goal: &str,
    hist_recent: &[String],
    current_url: &str,
    page_title: &str,
    actions_history: &[String],
    fallback_reply: &str,
    active_project: Option<(&str, &str)>,
) -> String {
    let _is_fa = settings.is_fa(user_goal);
    let title_disp = if !page_title.trim().is_empty() { page_title.trim() } else { "Web Page" };

    // Fetch readable content from the final URL if available
    let fetched_content = if !current_url.is_empty() && !current_url.starts_with("about:") {
        crate::tools::run_web_fetch(current_url).await.unwrap_or_default()
    } else {
        String::new()
    };

    let mut context_block = String::new();
    if !hist_recent.is_empty() {
        context_block.push_str("[Recent Conversation Turns / Context]:\n");
        for ln in hist_recent.iter().rev().take(6).rev() {
            context_block.push_str("- ");
            context_block.push_str(ln);
            context_block.push('\n');
        }
        context_block.push('\n');
    }

    let history_str = if actions_history.is_empty() { "Navigated".to_string() } else { actions_history.join(" -> ") };
    let mut web_info_block = format!(
        "Final Webpage URL: {}\nTitle: {}\nBrowser Actions: {}\n",
        current_url,
        title_disp,
        history_str
    );

    if !fetched_content.trim().is_empty() {
        let snippet: String = fetched_content.chars().take(3000).collect();
        web_info_block.push_str(&format!("\nWebpage Text Content (first 3000 chars):\n{}\n", snippet.trim()));
    }

    let synth_prompt = format!(
        "{}{}\n[User Request]:\n{}\n\nInstructions:\n\
        1. Fully and accurately answer the user's request based on the actual webpage content, documentation, or facts observed in the browser.\n\
        2. If the user asked you to compare findings with previous information, statements, or conclusions from earlier conversation turns:\n\
           - Carefully review what was stated in previous turns.\n\
           - Compare it directly with what the live web sources and official documentation actually show.\n\
           - Explicitly clarify whether the previous information was correct or hallucinated/inaccurate, explain the real facts, and give an honest final conclusion.\n\
        3. Answer conversationally, clearly, and directly in the user's language ({}) without generic filler.",
        context_block,
        web_info_block,
        user_goal.trim(),
        settings.resolve_lang(user_goal).as_name()
    );

    let sys_prompt = crate::sessions::chat_system_text_with_project(active_project);

    // Call active LLM
    if let Some((pid, url, auth, model)) = find_active_llm(settings) {
        let mut body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": &sys_prompt},
                {"role": "user", "content": &synth_prompt}
            ]
        });
        crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

        let mut req = client.post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json");

        if url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia")
                     .header("X-OpenRouter-Categories", "personal-agent");
        }

        let t0 = std::time::Instant::now();
        if let Ok(Ok(resp)) = tokio::time::timeout(std::time::Duration::from_secs(85), req.json(&body).send()).await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<serde_json::Value>().await {
                    if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
                        crate::storage::log_cache_debug("synthesize_browser_reply", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
                    }
                    let msg_obj = val.get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|m| m.get("message"));

                    let text = msg_obj
                        .and_then(|m| m.get("content"))
                        .and_then(|c| c.as_str())
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .or_else(|| {
                            msg_obj
                                .and_then(|m| m.get("reasoning_content"))
                                .and_then(|c| c.as_str())
                                .map(|s| s.trim())
                                .filter(|s| !s.is_empty())
                        });
                    if let Some(t) = text {
                        return t.to_string();
                    }
                }
            }
        }
    }

    // Try fallback engines if LLM didn't return
    if let Some(t) = query_browser_ai(client, engines, settings, &sys_prompt, &synth_prompt).await {
        if !t.trim().is_empty() {
            return t;
        }
    }

    if !fallback_reply.trim().is_empty() {
        fallback_reply.to_string()
    } else {
        crate::i18n::browser_task_done(settings.resolve_lang(user_goal), title_disp, current_url)
    }
}

pub async fn run_browser_goal_loop(
    message: String,
    initial_steps: &[String],
    hist_recent: &[String],
    emit: &mut impl FnMut(serde_json::Value),
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    session_id: String,
    engines: &[crate::decision::DecisionEngine],
) -> serde_json::Value {
    let settings = crate::storage::read_settings();
    let lang = settings.resolve_lang(&message);
    let _is_fa = lang.is_fa();
    let start_time = std::time::Instant::now();
    let client = crate::storage::create_http_client();

    let initial_browser_state = crate::browser::get_browser_state().await;
    let ml = message.to_lowercase();
    let mentions_current_page = (
        ml.contains("صفحه فعلی")
        || ml.contains("همین صفحه")
        || ml.contains("در این صفحه")
        || ml.contains("تو این صفحه")
        || ml.contains("صفحه جاری")
        || ml.contains("تو صفحه")
        || ml.contains("توی صفحه")
        || ml.contains("در صفحه")
    ) && !ml.contains("نه اینکه") && !ml.contains("به جای") && !ml.contains("بجای") && !ml.contains("نه تو") && !ml.contains("نه در");

    let mentions_contextual_url = !mentions_current_page && (
        ml.contains("همین آدرس")
        || ml.contains("این آدرس")
        || ml.contains("همون آدرس")
        || ml.contains("همین لینک")
        || ml.contains("این لینک")
        || ml.contains("همون لینک")
        || ml.contains("آدرس بالا")
        || ml.contains("لینک بالا")
        || ml.contains("صفحه بالا")
    );

    let contextual_url = if mentions_contextual_url {
        find_recent_url_in_session(&session_id)
    } else {
        None
    };

    let wants_search_or_new_site = if mentions_current_page {
        false
    } else {
        let has_url = ml.starts_with("http") || ml.contains("http://") || ml.contains("https://")
            || ml.contains(".com") || ml.contains(".ir") || ml.contains(".org") || ml.contains(".net") || ml.contains(".io");

        let has_search_or_find = ml.contains("پیدا کن") || ml.contains("سرچ کن") || ml.contains("جستجو کن")
            || ml.contains("بگرد") || ml.contains("گوگل") || ml.contains("search") || ml.contains("find")
            || ml.contains("از گوگل") || ml.contains("تو گوگل") || ml.contains("در گوگل");

        let has_site_mention = ml.contains("سایت") || ml.contains("وبسایت") || ml.contains("وب سایت") || ml.contains("site");

        let has_nav_verb = ml.contains("برو") || ml.contains("باز کن") || ml.contains("برو به") || ml.contains("برو تو")
            || ml.contains("بیار") || ml.contains("لود کن") || ml.contains("open") || ml.contains("goto") || ml.contains("go to");

        has_url
            || (has_site_mention && (has_nav_verb || has_search_or_find))
            || (has_search_or_find && (ml.contains("سایت") || ml.contains("گوگل") || ml.contains("از") || ml.contains("جدید")))
            || ml.contains("سایت جدید") || ml.contains("یک سایت دیگه")
    };

    let planned_url = initial_steps.iter().find_map(|s| {
        if s.starts_with("browser_navigate ") {
            let u = s["browser_navigate ".len()..].trim();
            let clean = u.trim_matches(|c: char| c == '`' || c == '"' || c == '\'' || c == '<' || c == '>');
            if clean.starts_with("http://") || clean.starts_with("https://") {
                Some(clean.to_string())
            } else {
                None
            }
        } else {
            None
        }
    });

    let mut target_url = if let Some(ref cu) = contextual_url {
        cu.clone()
    } else if let Some(ref pu) = planned_url {
        pu.clone()
    } else {
        extract_url_from_browser_prompt(&message)
    };

    let session_proj: String = crate::projects::session_project_path(&session_id).to_string_lossy().into_owned();
    let session_proj_name = crate::projects::session_project(&session_id);
    let active_proj_ref = if !session_proj.is_empty() {
        Some((session_proj_name.as_str(), session_proj.as_str()))
    } else {
        None
    };

    let resolved_query = resolve_web_search_query(&client, &settings, "", &message, hist_recent, active_proj_ref).await;

    if (wants_search_or_new_site || target_url == "https://www.google.com" || target_url.ends_with("google.com/")) && !resolved_query.trim().is_empty() {
        let enc = crate::tools::url_percent_encode(resolved_query.trim());
        target_url = format!("https://www.google.com/search?q={}", enc);
    }

    let needs_navigation = !initial_browser_state.is_active
        || initial_browser_state.url.is_empty()
        || initial_browser_state.url == "about:blank"
        || wants_search_or_new_site
        || (contextual_url.is_some() && initial_browser_state.url != target_url);

    let mut current_state = if !needs_navigation {
        initial_browser_state
    } else {
        emit(serde_json::json!({
            "ev": "step",
            "text": format!("browser_navigate {}", target_url)
        }));

        match crate::browser::browser_navigate(&target_url).await {
            Ok(st) => st,
            Err(e) => {
                let err_rep = crate::i18n::browser_open_failed(lang, &e.to_string());
                return serde_json::json!({
                    "ok": false,
                    "reply": err_rep,
                    "action": "browser_navigate",
                    "engine": "BrowserAgent",
                    "duration_ms": start_time.elapsed().as_millis() as u64
                });
            }
        }
    };

    // If current state has an error (e.g. connection timeout, unreachable site), perform expert technical diagnosis!
    if let Some(ref err) = current_state.error {
        let logs_summary = current_state.network_logs.iter().take(10).map(|l| {
            format!("{} {} (Status: {})", l.method, l.url, l.status)
        }).collect::<Vec<_>>().join("\n");

        let target_url = extract_url_from_browser_prompt(&message);
        let diag_prompt = format!(
            "Target URL: {}\nBrowser connection error: {}\nNetwork logs:\n{}\n\n[User Request]:\n{}\n\nProvide a technical diagnosis explaining why the site is unreachable in the user's language (1-2 sentences). Do NOT output ACTIONS: or tool commands.",
            target_url, err, if logs_summary.is_empty() { "No response received within timeout limit." } else { &logs_summary }, message
        );

        let sys_prompt = "You are Decia's technical diagnosis engine. Explain why the browser could not connect to the requested URL in 1 to 2 clear, helpful sentences in the user's language. Never output ACTIONS: or tool commands.".to_string();
        let diagnosis = query_browser_ai(&client, engines, &settings, &sys_prompt, &diag_prompt).await
            .unwrap_or_else(|| {
                crate::i18n::browser_site_unreachable_diag(lang, &target_url, err)
            });

        let mut clean_diag = if let Some(idx) = diagnosis.to_ascii_uppercase().find("ACTIONS:") {
            diagnosis[..idx].trim().to_string()
        } else {
            diagnosis
        };
        clean_diag = crate::sessions::strip_agent_message(&clean_diag);

        return serde_json::json!({
            "ok": false,
            "reply": clean_diag,
            "action": "browser_network_error",
            "engine": "BrowserAgent",
            "duration_ms": start_time.elapsed().as_millis() as u64
        });
    }

    // Bot Challenge Self-Healing Check on initial page
    if current_state.is_bot_challenge {
        emit(serde_json::json!({
            "ev": "step",
            "text": crate::i18n::t(lang, crate::i18n::Msg::BrowserBotChallengeSelfHeal)
        }));

        let query = if !resolved_query.trim().is_empty() {
            resolved_query.trim().to_string()
        } else {
            extract_search_target_from_prompt(&message)
        };
        let encoded_q = crate::tools::url_percent_encode(&query);
        let fallback_url = format!("https://duckduckgo.com/?q={}", encoded_q);

        emit(serde_json::json!({
            "ev": "step",
            "text": format!("browser_navigate {}", fallback_url)
        }));

        if let Ok(st) = crate::browser::browser_navigate(&fallback_url).await {
            current_state = st;
        }
    }

    // Multi-step loop: autonomous steps until goal completed or max safety limit
    let mut step_count = 0;
    let max_steps = 25;
    let mut actions_history = Vec::new();
    actions_history.push(format!("On page {}", current_state.url));

    let mut final_reply = String::new();

    while step_count < max_steps {
        if cancel.as_ref().map_or(false, |c| c.load(std::sync::atomic::Ordering::Relaxed)) {
            final_reply = crate::i18n::t(lang, crate::i18n::Msg::BrowserCancelled).to_string();
            break;
        }

        step_count += 1;

        let next_step = decide_next_browser_action(
            &client,
            engines,
            &settings,
            &message,
            hist_recent,
            &current_state,
            &actions_history,
            &resolved_query,
        ).await;

        match next_step {
            BrowserActionDecision::Navigate { url } => {
                emit(serde_json::json!({
                    "ev": "step",
                    "text": format!("browser_navigate {}", url)
                }));
                actions_history.push(format!("Navigated to {}", url));
                match crate::browser::browser_navigate(&url).await {
                    Ok(st) => current_state = st,
                    Err(e) => {
                        actions_history.push(format!("Navigation failed: {}", e));
                    }
                }
            }
            BrowserActionDecision::SelfHeal { reason: _ } => {
                emit(serde_json::json!({
                    "ev": "step",
                    "text": crate::i18n::t(lang, crate::i18n::Msg::BrowserSwitchSearchEngine)
                }));
                let query = if !resolved_query.trim().is_empty() {
                    resolved_query.trim().to_string()
                } else {
                    extract_search_target_from_prompt(&message)
                };
                let encoded_q = crate::tools::url_percent_encode(&query);
                let fallback_url = format!("https://duckduckgo.com/?q={}", encoded_q);
                actions_history.push("Self-healed to DuckDuckGo".to_string());
                if let Ok(st) = crate::browser::browser_navigate(&fallback_url).await {
                    current_state = st;
                }
            }
            BrowserActionDecision::Type { index, text, press_enter } => {
                emit(serde_json::json!({
                    "ev": "step",
                    "text": format!("browser_type {} \"{}\"", index, text)
                }));
                actions_history.push(format!("Typed \"{}\" into element [{}]", text, index));
                match crate::browser::browser_type(index, &text, press_enter).await {
                    Ok(st) => current_state = st,
                    Err(e) => {
                        actions_history.push(format!("Type failed: {}", e));
                    }
                }
            }
            BrowserActionDecision::Click { index } => {
                emit(serde_json::json!({
                    "ev": "step",
                    "text": format!("browser_click {}", index)
                }));
                actions_history.push(format!("Clicked element [{}]", index));
                match crate::browser::browser_click(index).await {
                    Ok(st) => current_state = st,
                    Err(e) => {
                        actions_history.push(format!("Click failed: {}", e));
                    }
                }
            }
            BrowserActionDecision::ScrollTo { index } => {
                emit(serde_json::json!({
                    "ev": "step",
                    "text": format!("browser_scroll_to {}", index)
                }));
                actions_history.push(format!("Scrolled to element [{}]", index));
                match crate::browser::browser_scroll_to(index).await {
                    Ok(st) => current_state = st,
                    Err(e) => {
                        actions_history.push(format!("Scroll to failed: {}", e));
                    }
                }
            }
            BrowserActionDecision::Scroll { direction } => {
                if direction == "down" && current_state.at_bottom {
                    actions_history.push("Reached bottom of page".to_string());
                } else if direction == "up" && current_state.at_top {
                    actions_history.push("Reached top of page".to_string());
                } else {
                    emit(serde_json::json!({
                        "ev": "step",
                        "text": format!("browser_scroll {}", direction)
                    }));
                    actions_history.push(format!("Scrolled {}", direction));
                    match crate::browser::browser_scroll(&direction).await {
                        Ok(st) => current_state = st,
                        Err(e) => {
                            actions_history.push(format!("Scroll failed: {}", e));
                        }
                    }
                }
            }
            BrowserActionDecision::Finish { reply } => {
                final_reply = reply;
                break;
            }
        }
    }

    let final_reply = synthesize_browser_agent_reply(
        &client,
        engines,
        &settings,
        &message,
        hist_recent,
        &current_state.url,
        &current_state.title,
        &actions_history,
        &final_reply,
        active_proj_ref,
    ).await;

    serde_json::json!({
        "ok": true,
        "reply": final_reply,
        "action": "browser_goal_completed",
        "engine": "BrowserAgent",
        "steps_count": step_count,
        "duration_ms": start_time.elapsed().as_millis() as u64
    })
}

pub(super) async fn synthesize_web_search_reply(
    client: &Client,
    settings: &crate::storage::Settings,
    user_msg: &str,
    query: &str,
    search_results: &str,
    hist_recent: &[String],
    active_project: Option<(&str, &str)>,
) -> Option<String> {
    let mut candidates: Vec<(String, String, String, String)> = Vec::new();

    if let Some(active) = find_active_llm(settings) {
        candidates.push(active);
    }

    if settings.multi_provider_fallback() {
        if let Some(ref provs) = settings.providers {
            for p in provs {
                let key = p.key.as_deref().unwrap_or("").trim();
                if key.is_empty() { continue; }
                if p.id == "openrouter" {
                    let model = p.llm_model.as_deref().filter(|x| !x.trim().is_empty())
                        .or(p.decision_model.as_deref().filter(|x| !x.trim().is_empty()))
                        .unwrap_or("google/gemini-2.0-flash-lite-preview-02-05:free");
                    candidates.push((
                        "openrouter".to_string(),
                        crate::providers::OPENROUTER_CHAT_ENDPOINT.to_string(),
                        format!("Bearer {}", key),
                        model.to_string(),
                    ));
                } else if p.id == "alibaba-qwen" {
                    let model = p.llm_model.as_deref().filter(|x| !x.trim().is_empty()).unwrap_or("qwen-plus");
                    let host = p.host.as_deref().unwrap_or("").trim();
                    let base = host.trim_end_matches('/');
                    let url = if base.is_empty() {
                        "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/chat/completions".to_string()
                    } else {
                        format!("{}/v1/chat/completions", base.trim_end_matches("/compatible-mode").trim_end_matches("/v1"))
                    };
                    candidates.push((
                        "alibaba-qwen".to_string(),
                        url,
                        format!("Bearer {}", key),
                        model.to_string(),
                    ));
                }
            }
        }
    }

    let mut seen = std::collections::HashSet::new();
    candidates.retain(|c| seen.insert(format!("{}:{}", c.1, c.3)));

    if candidates.is_empty() {
        return None;
    }

    let sys_prompt = crate::sessions::chat_system_text_with_project(active_project);

    let mut user_content = format!(
        "Search Query / URL: {}\n\nSearch / Content Results:\n{}\n\n",
        query.trim(),
        search_results.trim()
    );

    if !hist_recent.is_empty() {
        user_content.push_str("[Recent turns / Previous context]:\n");
        for ln in hist_recent.iter().rev().take(6).rev() {
            user_content.push_str("- ");
            user_content.push_str(ln);
            user_content.push('\n');
        }
        user_content.push('\n');
    }

    user_content.push_str(&format!("[User Request]:\n{}\n\n", user_msg.trim()));

    if settings.is_web_fetch_enabled() {
        user_content.push_str("Note: If the search results do not provide enough depth to fulfill the request, you may respond with 'web_fetch <url>' on the first line. Otherwise, provide your comprehensive, conversational answer directly in the user's language. If the user asked you to compare findings with previous information from recent turns, explicitly perform that comparison and clearly explain the differences or confirmations.");
    } else {
        user_content.push_str("Please provide your comprehensive, conversational answer directly in the user's language. If the user asked you to compare findings with previous information from recent turns, explicitly perform that comparison and clearly explain the differences or confirmations.");
    }

    for (pid, url, auth, model) in candidates {
        let mut body = serde_json::json!({
            "model": model,
            "messages": [
                {"role": "system", "content": &sys_prompt},
                {"role": "user", "content": &user_content}
            ]
        });
        crate::model_caps::sanitize_payload_for_model(&pid, &model, &mut body);

        let mut req = client.post(&url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json");

        if url.contains("openrouter.ai") {
            req = req.header("HTTP-Referer", crate::providers::OR_REF)
                     .header("X-OpenRouter-Title", "Decia")
                     .header("X-Title", "Decia")
                     .header("X-OpenRouter-Categories", "personal-agent");
        }

        let t0 = std::time::Instant::now();
        let fut = req.json(&body).send();
        let resp = match tokio::time::timeout(std::time::Duration::from_secs(90), fut).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                eprintln!("[synth] request error: {}", e);
                continue;
            }
            Err(_) => {
                eprintln!("[synth] request timeout (90s)");
                continue;
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let err_txt = resp.text().await.unwrap_or_default();
            eprintln!("[synth] provider failed with status {}: {}", status, err_txt);
            continue;
        }

        let val = match resp.json::<serde_json::Value>().await {
            Ok(v) => v,
            Err(_) => continue,
        };

        if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
            crate::storage::log_cache_debug("synthesize_web_search", &model, &url, msgs, val.get("usage"), t0.elapsed().as_millis() as u64);
        }

        let msg_obj = val.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|m| m.get("message"));

        let text = msg_obj
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                msg_obj
                    .and_then(|m| m.get("reasoning_content"))
                    .and_then(|c| c.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
            });

        if let Some(t) = text {
            if settings.is_web_fetch_enabled() {
                let trimmed_t = t.trim();
                let fetch_target = if let Some(idx) = trimmed_t.find("web_fetch") {
                    let after = trimmed_t[idx + 9..].trim().trim_start_matches(':').trim();
                    let url_token = after.split_whitespace().next().unwrap_or("").trim_matches(|c: char| c == '`' || c == '<' || c == '>' || c == '"' || c == '\'');
                    if url_token.starts_with("http://") || url_token.starts_with("https://") {
                        Some(url_token.to_string())
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some(f_url) = fetch_target {
                    let fetch_res = match crate::tools::run_web_fetch(&f_url).await {
                        Ok(c) => c,
                        Err(e) => format!("Could not reach or retrieve content from '{}': {}. The website or domain may not exist, is offline, or is unreachable.", f_url, e),
                    };
                    let second_prompt = format!(
                        "{}\n\nAdditional Fetched Page Content / Status for {}:\n{}",
                        user_content, f_url, fetch_res
                    );
                        let body2 = serde_json::json!({
                            "model": model,
                            "messages": [
                                {"role": "system", "content": &sys_prompt},
                                {"role": "user", "content": second_prompt}
                            ]
                        });
                        let mut req2 = client.post(&url)
                            .header("Authorization", &auth)
                            .header("Content-Type", "application/json");
                        if url.contains("openrouter.ai") {
                            req2 = req2.header("HTTP-Referer", crate::providers::OR_REF)
                                       .header("X-OpenRouter-Title", "Decia")
                                       .header("X-Title", "Decia")
                                       .header("X-OpenRouter-Categories", "personal-agent");
                        }
                        if let Ok(Ok(r2)) = tokio::time::timeout(std::time::Duration::from_secs(90), req2.json(&body2).send()).await {
                            if r2.status().is_success() {
                                if let Ok(v2) = r2.json::<serde_json::Value>().await {
                                    let msg2 = v2.get("choices").and_then(|c| c.get(0)).and_then(|m| m.get("message"));
                                    let t2 = msg2.and_then(|m| m.get("content")).and_then(|c| c.as_str())
                                        .or_else(|| msg2.and_then(|m| m.get("reasoning_content")).and_then(|c| c.as_str()))
                                        .map(|s| s.trim())
                                        .filter(|s| !s.is_empty());
                                    if let Some(final_ans) = t2 {
                                        return Some(crate::decision::sanitize_user_facing_reply(final_ans));
                                    }
                                }
                            }
                        }
                }
            }
            return Some(crate::decision::sanitize_user_facing_reply(&t));
        }
    }

    None
}

