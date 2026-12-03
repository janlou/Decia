use std::fs;
use reqwest::Client;
use crate::providers::OR_REF;
use crate::tools::strip_articles;

pub fn first_quoted(s: &str) -> Option<String> {
    let a = s.find('\'')?;
    let rest = &s[a + 1..];
    let b = rest.find('\'')?;
    if rest[..b].trim().is_empty() { None } else { Some(rest[..b].trim().to_string()) }
}

pub fn fold_fa(s: &str) -> String {
    s.chars().map(|c| match c {
        '\u{0643}' => 'ک',
        '\u{0649}' | '\u{064A}' => 'ی',
        '\u{0629}' => 'ه',
        '\u{0623}' | '\u{0625}' => 'ا',
        '\u{0640}' => ' ',
        _ => c,
    }).collect()
}

pub fn ru_latin(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let lc = c.to_lowercase().next().unwrap_or(c);
        if c == 'و' {
            if out.is_empty() || out.ends_with('a') {
                out.push('o');
                continue;
            }
        }
        let add: String = match lc {
            'ا' | 'آ' | 'أ' | 'إ' | 'ع' => "a".into(),
            'ب' => "b".into(), 'پ' => "p".into(), 'ت' => "t".into(),
            'ث' => "s".into(), 'ج' => "j".into(), 'چ' => "c".into(),
            'ح' | 'ه' => "h".into(), 'خ' => "kh".into(),
            'د' => "d".into(), 'ذ' | 'ض' | 'ظ' | 'ز' => "z".into(),
            'ر' => "r".into(), 'ژ' => "j".into(),
            'س' | 'ص' => "s".into(), 'ش' => "sh".into(),
            'ط' => "t".into(), 'غ' | 'ق' => "gh".into(),
            'ف' => "f".into(), 'ک' | 'ك' => "k".into(), 'گ' => "g".into(),
            'ل' => "l".into(), 'م' => "m".into(), 'ن' => "n".into(),
            'و' => "v".into(), 'ی' | 'ي' | 'ئ' => "i".into(),
            c2 if c2.is_ascii_alphanumeric() => c2.to_string(),
            _ => String::new(),
        };
        out.push_str(&add);
    }
    out
}

pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() { return b.len(); }
    if b.is_empty() { return a.len(); }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur: Vec<usize> = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + usize::from(a[i - 1] != b[j - 1]));
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

pub fn name_similarity(tok: &str, name: &str) -> f64 {
    let t = ru_latin(tok).to_lowercase();
    let n = ru_latin(name).to_lowercase();
    if t.is_empty() || n.is_empty() { return 0.0; }
    if t == n { return 1.0; }
    let m = t.chars().count().max(n.chars().count());
    if m == 0 { return 0.0; }
    let lev = levenshtein(&t, &n);
    let mut sim = 1.0 - (lev as f64 / m as f64);
    let contains = n.contains(&t) || t.contains(&n);
    if contains {
        sim += 0.15;
    } else {
        // If initial character / sound differs and neither contains the other,
        // penalize false matches (e.g. 'trinr' vs 'mainrs')
        let t_first = t.chars().next();
        let n_first = n.chars().next();
        if t_first.is_some() && n_first.is_some() && t_first != n_first {
            sim -= 0.25;
        }
    }
    sim.clamp(0.0, 1.0)
}

pub fn parse_llm_fix(text: &str) -> Option<Vec<String>> {
    let upper = text.to_uppercase();
    if upper.contains("CORRECT") && !upper.contains("INCORRECT") && !upper.contains("WRONG") && !upper.contains("NOT CORRECT") {
        return None;
    }

    let mut tool_override: Option<String> = None;
    let tool_markers = ["TOOL:", "TOOL =", "TOOL=", "ACTION:", "ACTION =", "ACTION=", "OVERRIDE_TOOL:"];
    for tm in &tool_markers {
        if let Some(pos) = upper.find(tm) {
            let after = text[pos + tm.len()..].trim_start();
            let first_token = after.split(|c: char| c.is_whitespace() || c == ',' || c == '"' || c == '\'' || c == '`' || c == '[' || c == ']')
                .next().unwrap_or("").trim();
            if crate::tools::TOOLS.iter().any(|t| t.name == first_token) {
                tool_override = Some(first_token.to_string());
                break;
            }
        }
    }

    let mut args = Vec::new();
    if let Some(start) = text.find('[') {
        if let Some(end) = text.rfind(']') {
            if start < end {
                if let Ok(arr) = serde_json::from_str::<Vec<String>>(&text[start..=end]) {
                    if !arr.is_empty() { args = arr; }
                } else {
                    let fixed = text[start..=end]
                        .chars()
                        .map(|c| match c {
                            '\u{00AB}' | '\u{00BB}' | '\u{201C}' | '\u{201D}' | '\u{2018}' | '\u{2019}' => '"',
                            _ => c,
                        })
                        .collect::<String>();
                    if let Ok(arr) = serde_json::from_str::<Vec<String>>(&fixed) {
                        if !arr.is_empty() { args = arr; }
                    }
                }
            }
        }
    }
    if args.is_empty() {
        if let Some(i) = upper.find("ARGS").or_else(|| upper.find("FIXED")) {
            if let Some(q) = first_quoted(&text[i..]) {
                if !q.is_empty() { args = vec![q]; }
            }
        }
    }

    if let Some(to) = tool_override {
        let has_tool_tag = args.iter().any(|a| a.starts_with("TOOL:"));
        if !has_tool_tag {
            args.insert(0, format!("TOOL:{}", to));
        }
    }

    if args.is_empty() {
        Some(vec![String::new()])
    } else {
        Some(args)
    }
}

pub async fn ask_llm_preclear(
    client: &Client,
    msg: &str,
    action: &str,
    args: &[String],
    cfg: (String, String, String, String),
    active_project: Option<(&str, &str)>,
) -> Option<Vec<String>> {
    let (_id, url, auth, model) = cfg;
    let proj_note = if let Some((_, p)) = active_project.filter(|(_, x)| !x.trim().is_empty()) {
        format!("\nActive project folder: {}", p)
    } else {
        String::new()
    };
    let is_dual = crate::storage::read_settings().is_dual_model();
    let base_sys = if is_dual {
        crate::sessions::chat_system_text_light(active_project)
    } else {
        crate::sessions::chat_system_text_with_project(active_project)
    };
    let prompt = format!(
        "Execution verification precheck:\nUltra-brief execution precheck (<50 words). CORRECT when the upcoming run fulfills the request as stated. When the chosen TOOL itself is fundamentally wrong (e.g. read_file chosen when user wants to edit/complete/write code, or vice-versa), reply with DIRECT_FIXED_ARGS: [\"TOOL:<correct_tool>\", \"<target_path>\"]. Otherwise give DIRECT_FIXED_ARGS as a JSON array for the SAME tool (bare folder/file names allowed — they get anchored to the base dir). Append a filter token as the last array element ONLY when the user explicitly asked to show just a subset: 'FILTER:hidden', 'FILTER:files', 'FILTER:dirs'.\n\nThe agent is ABOUT to run: TOOL={action} ARGS={args:?}\nUSER said: {msg}{proj_note}\nDoes this execution fulfill the user's request? (If the user asks to modify, complete, wire, implement, or edit code, TOOL must be edit_file, NOT read_file! If the wrong tool was chosen, specify TOOL: <correct_tool>).\n\nCRITICAL RULES:\n1. Strict length limit: Output ONLY a single short line under 60 characters.\n2. Reply ONLY: CORRECT, or DIRECT_FIXED_ARGS: [\"params\"] (optionally include 'TOOL:<tool>' if the action tool itself must be changed, or trailing 'FILTER:hidden' / 'FILTER:files' / 'FILTER:dirs'). No markdown, no explanation.",
        action = action, args = args, msg = msg.trim(), proj_note = proj_note
    );
    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role":"system","content": base_sys},
            {"role":"user","content": prompt}
        ],
        "max_tokens": 4096,
        "temperature": 0.15,
    });
    crate::model_caps::sanitize_payload_for_model("", &model, &mut body);
    let t0 = std::time::Instant::now();
    match client.post(&url)
        .header("Content-Type","application/json")
        .header("Authorization", auth)
        .header("HTTP-Referer", OR_REF)
        .header("X-OpenRouter-Title", "Decia")
        .header("X-Title", "Decia")
        .json(&body)
        .timeout(std::time::Duration::from_secs(12))
        .send().await {
        Ok(r) => {
            if !r.status().is_success() { return None; }
            let t = r.text().await.unwrap_or_default();
            if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&t) {
                if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
                    crate::storage::log_cache_debug("preclear", &model, &url, msgs, obj.get("usage"), t0.elapsed().as_millis() as u64);
                }
                let content = obj.get("choices").and_then(|c| c.as_array()).and_then(|arr| arr.first()).and_then(|ch| ch.get("message")).and_then(|m| m.get("content")).and_then(|c| c.as_str()).unwrap_or("");
                let text = content.trim();
                let upper = text.to_uppercase();
                let is_negated = upper.contains("NOT CORRECT")
                    || upper.contains("INCORRECT")
                    || upper.contains("WRONG")
                    || upper.contains("NOT ACCURATE")
                    || upper.contains("INVALID");
                if upper.starts_with("CORRECT") || (upper.contains("CORRECT") && !is_negated) {
                    return None;
                }
                return parse_llm_fix(text);
            }
            None
        }
        Err(_) => None,
    }
}

pub fn anchor_llm_args(tool: &str, vals: Vec<String>, var_base: &Option<String>) -> Vec<String> {
    vals.into_iter().enumerate().map(|(i, s)| {
        let is_target = (i == 0 && tool != "run_terminal_command" && tool != "exec_command" && tool != "run_command" && tool != "web_search" && tool != "web_fetch" && tool != "manage_automation") || (tool == "copy_file" && i == 1);
        if !is_target {
            return s;
        }
        let t = s.trim().to_string();
        let base_ok = var_base.as_ref().map(|b| fs::metadata(b).is_ok()).unwrap_or(false);
        let bare = !t.is_empty()
            && !t.starts_with('/')
            && !t.starts_with('\\')
            && t.as_bytes().get(1) != Some(&b':');
        if base_ok && bare {
            let b = var_base.clone().unwrap_or_default();
            let cand = format!("{}/{}", b.trim_end_matches(['/', '\\']), t.trim_start_matches(['/', '\\']));
            if fs::metadata(&cand).is_ok() || fs::metadata(&t).is_err() { cand } else { t }
        } else {
            t
        }
    }).collect()
}

pub fn sought_name(message: &str) -> Option<String> {
    let nz = message.replace('\u{200c}', "");
    let ml = nz.to_lowercase();
    let markers = ["به اسمی به اسم", "به اسم", "به نام", "با نام", "named", "called"];
    let mut at: Option<(usize, usize)> = None;
    for mk in markers {
        if let Some(p) = ml.find(mk) {
            if at.map_or(true, |(q, _)| p < q) {
                at = Some((p, mk.len()));
            }
        }
    }
    let (pos, mlen) = at?;
    let after = &nz[pos + mlen..];
    let mut rest = after.trim_start();
    for a in ["ای ", "ی "] {
        if rest.starts_with(a) {
            rest = &rest[a.len()..];
            break;
        }
    }
    let mut end = rest.len();
    for b in ["هست", "است", "وجود", "نیست", "داره", "داریم", " در ", "؟", "?", "،", ",", ".", "\n"] {
        if let Some(p) = rest.find(b) {
            end = end.min(p);
        }
    }
    let mut name: String = rest[..end].to_string();
    name = name.trim().to_string();
    for t in [" رو", " را", " ی", " ای"] {
        name = name.trim_end_matches(t).trim().to_string();
    }
    let name = name.trim().trim_matches('«').trim_matches('»').trim_matches('"').trim_matches('\'').to_string();
    if name.chars().count() < 2 { None } else { Some(name) }
}

/// Strip generic container-kind words («پوشه/فایل/فولدر», folder/file/directory)
/// from a candidate phrase BEFORE sound-matching — «پوشه تلگرام بوت» must
/// sound-match 'telegram-bot', the KIND word never belongs to the stem.
pub fn strip_container_words(s: &str) -> String {
    s.split_whitespace()
        .filter(|t| {
            let l = t.trim_matches(|c| "،.؛:!؟()«»\"'".contains(c)).to_lowercase();
            !["پوشه", "فایل", "فولدر", "دایرکتوری", "directory", "folders", "folder", "files", "file", "dir"].contains(&l.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn confirm_listing_sought(message: &str, out: &str) -> Option<String> {
    let sought = strip_articles(sought_name(message)?.trim());
    if sought.chars().count() < 2 { return None; }
    let mut best: Option<(f64, bool, String)> = None;
    for line in out.lines() {
        let t = line.trim_start();
        let parsed = if let Some(n) = t.strip_prefix("dir ") {
            Some((true, n.trim().to_string()))
        } else if let Some(n) = t.strip_prefix("file ") {
            Some((false, n.trim().to_string()))
        } else {
            None
        };
        if let Some((is_dir, name)) = parsed {
            if name.is_empty() { continue; }
            let exact = name.to_lowercase() == sought.to_lowercase();
            let score = name_similarity(&sought, &name).max(if exact { 1.0 } else { 0.0 });
            if best.as_ref().map_or(true, |(b, _, _)| score > *b) {
                best = Some((score, is_dir, name));
            }
        }
    }
    let head = out.lines().next().unwrap_or("");
    let where_ = head.split(" in ").nth(1).unwrap_or("the requested folder").trim().to_string();
    match best {
        Some((s, is_dir, name)) if s >= 0.45 => {
            let kind = if is_dir { "folder" } else { "file" };
            Some(format!("Found — '{}' exists in {} ({})", name, where_, kind))
        }
        _ => Some(format!(
            "Not found — no '{}' (neither file nor folder) in {}",
            sought, where_
        )),
    }
}

pub fn apply_output_filter(kind: &str, obs: &str, target: &str) -> Option<String> {
    if !matches!(kind, "hidden" | "files" | "dirs") { return None; }
    let mut kept: Vec<String> = Vec::new();
    for line in obs.lines() {
        let t = line.trim_start();
        if let Some(n) = t.strip_prefix("dir ") {
            if kind != "files" { kept.push(format!("dir  {}", n.trim())); }
        } else if let Some(n) = t.strip_prefix("file ") {
            if kind != "dirs" { kept.push(format!("file {}", n.trim())); }
        }
    }
    if kind == "hidden" {
        kept.retain(|l| l.trim_start()[4..].trim().starts_with('.'));
    }
    let display = format!("'{}'", target.trim().trim_matches('\''));
    let label = match kind {
        "hidden" => "hidden items",
        "files" => "file items",
        _ => "folder items",
    };
    let mut out = format!("{} {} in {}", kept.len(), label, display);
    if !kept.is_empty() {
        out.push('\n');
        out.push_str(&kept.join("\n"));
    }
    Some(out)
}
