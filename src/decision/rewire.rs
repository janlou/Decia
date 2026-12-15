use std::fs;
use crate::tools::{TOOLS, folder_dir, strip_articles, wsl_windows_users};
use crate::storage::home_dir;

#[derive(Clone, Debug)]
pub struct DecisionEngine {
    pub name: &'static str,
    pub model: String,
    pub url: String,
    pub auth: String,
}

/// Extract quoted "arguments" from a free-form user message (primitive param passing)
pub fn quoted_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start: Option<char> = None;
    let mut buf = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        match start {
            None => {
                if ch == '"' || ch == '\'' || ch == '`' || ch == '«' {
                    let end_char = if ch == '«' { '»' } else { ch };
                    start = Some(end_char);
                    buf.clear();
                }
            }
            Some(end_char) => {
                if ch == '\\' && i + 1 < chars.len() && chars[i + 1] == end_char {
                    buf.push(end_char);
                    i += 1;
                } else if ch == end_char {
                    if !buf.is_empty() {
                        out.push(std::mem::take(&mut buf));
                    }
                    start = None;
                } else {
                    buf.push(ch);
                }
            }
        }
        i += 1;
    }
    out
}

/// Map a raw decision-model choice onto a known tool name (or chat)
pub fn normalize_choice(c: &str) -> String {
    let lower = c.trim().to_lowercase();
    for (srv, tool) in crate::mcp::get_cached_tools_sync() {
        let qname = crate::mcp::qualified_mcp_name(&srv, &tool.name);
        let q_low = qname.to_lowercase();
        let t_low = tool.name.to_lowercase();
        let mcp_low = format!("mcp:{}", t_low);
        if lower == q_low || lower == mcp_low || lower == t_low || lower.contains(&q_low) || lower.contains(&mcp_low) {
            return qname;
        }
    }
    if lower.contains("mcp:") {
        if let Some(pos) = lower.find("mcp:") {
            let rest = &lower[pos..];
            let name = rest.split_whitespace().next().unwrap_or(rest).trim_matches(|ch: char| !ch.is_alphanumeric() && ch != ':' && ch != '-' && ch != '_');
            if let Some((srv, tool)) = crate::mcp::find_tool_with_server(name) {
                return crate::mcp::qualified_mcp_name(&srv, &tool.name);
            }
            return name.to_string();
        }
    }
    for t in TOOLS {
        if lower.contains(t.name) {
            return t.name.to_string();
        }
    }
    if lower.contains("list directory") || lower.contains("list_directory") || lower.contains("list folder") || lower.contains("list_folder") {
        return "list_files".to_string();
    }
    if lower.contains("web search") || lower.contains("web_search") || lower.contains("سرچ در وب") || lower.contains("جستجو در وب") || lower.contains("جستجو در اینترنت") || lower.contains("تو وب") || lower.contains("در وب") || lower.contains("وب سرچ") || lower.contains("تو اینترنت") || lower.contains("در اینترنت") {
        return "web_search".to_string();
    }
    if lower.contains("code_search") || lower.contains("code search") || lower.contains("جستجو در کد") || lower.contains("سرچ کد") || lower.contains("پیدا کردن تابع") || lower.contains("find symbol") || lower.contains("find function") {
        return "code_search".to_string();
    }
    for (srv, tool) in crate::mcp::get_cached_tools_sync() {
        if lower.contains(&tool.name.to_lowercase()) || lower.contains(&srv.name.to_lowercase()) {
            return crate::mcp::qualified_mcp_name(&srv, &tool.name);
        }
    }
    let settings = crate::storage::read_settings();
    if let Some(ref servers) = settings.mcp_servers {
        for srv in servers.iter().filter(|s| s.enabled == Some(true)) {
            if lower.contains(&srv.name.to_lowercase()) {
                return format!("mcp:{}", srv.name);
            }
        }
    }
    "none".to_string()
}

/// Strip matched quote pairs (", ', `, «») wrapping the whole value
pub fn strip_quote_pair(t: &str) -> Option<String> {
    let ch: Vec<char> = t.chars().collect();
    if ch.len() >= 2 {
        let f = ch[0];
        let l = ch[ch.len() - 1];
        let close_quote = match f {
            '"' if l == '"' => '"',
            '\'' if l == '\'' => '\'',
            '`' if l == '`' => '`',
            '«' if l == '»' => '»',
            _ => return None,
        };
        // Verify that the opening quote does not close before the final index
        let mut escaped = false;
        for i in 1..ch.len() - 1 {
            let c = ch[i];
            if escaped {
                escaped = false;
                continue;
            }
            if c == '\\' {
                escaped = true;
                continue;
            }
            if c == close_quote {
                // The quote at index 0 closed before the end of string (e.g. "a" "b")
                return None;
            }
        }
        return Some(ch[1..ch.len() - 1].iter().collect::<String>().trim().to_string());
    }
    None
}

pub fn strip_all_quotes(t: &str) -> String {
    let mut t = t.trim().to_string();
    while let Some(inner) = strip_quote_pair(&t) {
        t = inner;
        if t.is_empty() {
            break;
        }
    }
    t
}

pub fn is_nullish(s: &str) -> bool {
    let t = s.trim().to_lowercase();
    t.is_empty() || t == "null" || t == "none" || t == "?" || t == "n/a"
}

/// Casual keyword → standard folder name inside the home directory
pub const KEYWORDS: &[(&str, &str)] = &[
    ("desktop", "Desktop"),
    ("دسکتاپ", "Desktop"),
    ("دسك تاپ", "Desktop"),
    ("downloads", "Downloads"),
    ("دانلود", "Downloads"),
    ("documents", "Documents"),
    ("اسناد", "Documents"),
    ("مستندات", "Documents"),
    ("pictures", "Pictures"),
    ("عکس", "Pictures"),
    ("تصاویر", "Pictures"),
    ("music", "Music"),
    ("موسیقی", "Music"),
    ("videos", "Videos"),
    ("ویدیو", "Videos"),
];

/// When running inside WSL, resolve the Windows profile folder (/mnt/<d>/Users/<name>)
/// Does this message ask WHERE something is / to FIND a file or folder?
pub fn looks_like_locate(msg: &str) -> bool {
    const FA: [&str; 10] = ["کجاست", "کجا قرار", "مسیر", "آدرس", "پیداش کن", "پیدا کن", "کجاست؟", "کدوم پوشه", "کجا ذخیره", "کو فولدر"];
    const EN: [&str; 8] = ["where is", "where are", "where can i find", "where do i find", "locate", "which folder", "find the path", "full path"];
    let l = msg.to_lowercase();
    FA.iter().any(|k| msg.contains(k)) || EN.iter().any(|k| l.contains(k))
}

pub fn locate_file_candidates(basename: &str) -> Vec<String> {
    let needle = basename.to_lowercase();
    let allow_dot = needle.starts_with('.');
    let mut found: Vec<String> = Vec::new();
    let mut roots: Vec<(std::path::PathBuf, u32)> = vec![(std::path::PathBuf::from("."), 0)];
    if let Some(h) = home_dir() {
        roots.push((std::path::PathBuf::from(&h), 1));
    }
    for (root, base) in roots {
        let mut stack: Vec<(std::path::PathBuf, u32)> = vec![(root, base)];
        while let Some((dir, depth)) = stack.pop() {
            if found.len() >= 5 || depth > base + 3 { continue; }
            let entries = match fs::read_dir(&dir) { Ok(e) => e, Err(_) => continue };
            for e in entries.flatten() {
                let p = e.path();
                let raw = e.file_name().to_string_lossy().into_owned();
                let name = raw.to_lowercase();
                if !allow_dot && raw.starts_with('.') {
                    let strip = raw.trim_start_matches('.').to_lowercase();
                    if strip != needle { continue; }
                }
                if p.is_dir() {
                    if name == "target" || name == "node_modules" || name == ".git" { continue; }
                    stack.push((p.clone(), depth + 1));
                }
                let eff = if raw.starts_with('.') && !allow_dot {
                    raw.trim_start_matches('.').to_lowercase()
                } else {
                    name.clone()
                };
                if name == needle || eff == needle {
                    found.push(p.display().to_string());
                    if found.len() >= 5 { break; }
                }
            }
            if found.len() >= 5 { break; }
        }
        if !found.is_empty() { break; }
    }
    found
}

pub fn recovery_candidates(basename: &str) -> Vec<String> {
    let needle = basename.to_lowercase();
    let allow_dot = needle.starts_with('.');
    let mut found: Vec<String> = Vec::new();
    let mut roots: Vec<(std::path::PathBuf, u32)> = vec![(std::path::PathBuf::from("."), 0)];
    if let Some(h) = home_dir() {
        roots.push((std::path::PathBuf::from(&h), 1));
    }
    for (root, base) in roots {
        let mut stack: Vec<(std::path::PathBuf, u32)> = vec![(root, base)];
        while let Some((dir, depth)) = stack.pop() {
            if found.len() >= 8 || depth > base + 3 { continue; }
            let entries = match fs::read_dir(&dir) { Ok(e) => e, Err(_) => continue };
            for e in entries.flatten() {
                let p = e.path();
                let raw = e.file_name().to_string_lossy().into_owned();
                let name = raw.to_lowercase();
                if !allow_dot && raw.starts_with('.') {
                    let strip = raw.trim_start_matches('.').to_lowercase();
                    if strip != needle { continue; }
                }
                if p.is_dir() {
                    if name == "target" || name == "node_modules" || name == ".git" { continue; }
                    stack.push((p.clone(), depth + 1));
                }
                let eff = if raw.starts_with('.') && !allow_dot {
                    raw.trim_start_matches('.').to_lowercase()
                } else {
                    name.clone()
                };
                if name == needle || eff == needle {
                    let shown = p.display().to_string();
                    if !found.iter().any(|f| f == &shown) {
                        found.push(shown);
                    }
                    if found.len() >= 8 { break; }
                }
            }
            if found.len() >= 8 { break; }
        }
        if found.len() >= 8 { break; }
    }
    found
}

pub fn recovery_menu(token: &str) -> Vec<String> {
    let mut out = recovery_candidates(token);
    let mut variants: Vec<String> = vec![];
    if token.contains('/') {
        for seg in token.split('/') {
            let s = strip_articles(seg.trim_matches(|c| "،.؛:!؟()[]{}«»\"'`".contains(c)).trim());
            if !s.is_empty() { variants.push(s); }
        }
    }
    for w in token.split_whitespace() {
        let s = strip_articles(w.trim_matches(|c| "،.؛:!؟()[]{}«»\"'`".contains(c)).trim());
        if !s.is_empty() { variants.push(s); }
    }
    for tok in variants {
        if tok.chars().count() > 2 {
            for h in recovery_candidates(&tok) {
                if !out.iter().any(|x| x == &h) { out.push(h); }
                if out.len() >= 8 { break; }
            }
        }
        if out.len() >= 8 { break; }
    }
    out
}

pub fn exists_variants(path: &str) -> Vec<String> {
    let p = std::path::Path::new(path);
    let dir = p.parent().unwrap_or_else(|| std::path::Path::new("."));
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file").to_string();
    let ext = p.extension().and_then(|s| s.to_str()).map(|e| format!(".{}", e)).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for i in 2..=8 {
        let cand = dir.join(format!("{}_{}{}", stem, i, ext));
        if !cand.exists() {
            out.push(cand.to_string_lossy().replace('\\', "/"));
        }
        if out.len() >= 4 { break; }
    }
    out
}

/// Normalize a path answer: strip quotes, expand `~`, map casual words, trim trailing separators
pub fn normalize_path(input: &str) -> String {
    let mut t = strip_all_quotes(input.trim());
    if is_nullish(&t) {
        return String::new();
    }
    while t.ends_with('/') || t.ends_with('\\') {
        t.pop();
    }
    if !t.is_empty() {
        if t.starts_with('~') {
            if let Some(h) = home_dir() {
                let rest = t.trim_start_matches('~').trim_start_matches(['/', '\\']);
                let joined = format!("{}/{}", h.trim_end_matches(['/', '\\']), rest);
                return joined;
            }
        }
        if t.starts_with('/') || t.contains(':') || fs::metadata(&t).is_ok() {
            return t;
        }
        let lower = t.to_lowercase();
        for (kw, folder) in KEYWORDS {
            if lower.contains(kw) {
                if let Some(h) = home_dir() {
                    let hb = format!("{}/{}", h.trim_end_matches(['/', '\\']), folder);
                    if fs::metadata(&hb).is_ok() {
                        return hb;
                    }
                }
                if let Some(wu) = wsl_windows_users() {
                    return format!("{}/{}", wu.trim_end_matches('/'), folder);
                }
                if let Some(h) = home_dir() {
                    return format!("{}/{}", h.trim_end_matches(['/', '\\']), folder);
                }
            }
        }
    }
    t
}

/// Clean non-path answers (content/find/replace): quotes off, nulls → empty
pub fn normalize_text(input: &str) -> String {
    let t = strip_all_quotes(input.trim());
    if is_nullish(&t) {
        String::new()
    } else {
        t
    }
}

/// Semantic target variables the decision model can answer with
pub const TARGET_VARS: [(&str, &str); 13] = [
    ("PROJECT_DIR", "The active project directory/folder of this session — user mentions 'پروژه', 'تو پروژه', 'داخل پروژه', 'پروژه فعلی', 'project folder', 'in project'"),
    ("SESSION_FOCUS", "The file or folder the conversation is CURRENTLY about — the most recently listed, found, confirmed or opened item. In-it/that-one pronouns ('داخلش', 'داخلشو', 'توش', 'توشو', 'درونش', 'درونشو', 'همون', 'همونو', 'اون', 'اونو', 'اینو', 'محتویاتش' with no further name) refer to THIS, never to the working directory"),
    ("CURRENT_DIR", "The agent's current working directory — user says 'پوشه فعلی', 'current', 'here', 'this folder'"),
    ("HOME_DIR", "The user's home directory"),
    ("PARENT_DIR", "The parent of the current working directory ('..' / 'یکی بالاتر')"),
    ("DESKTOP_DIR", "The Desktop folder"),
    ("DOWNLOADS_DIR", "The Downloads folder"),
    ("DOCUMENTS_DIR", "The Documents folder"),
    ("PICTURES_DIR", "The Pictures folder"),
    ("MUSIC_DIR", "The Music folder"),
    ("VIDEOS_DIR", "The Videos folder"),
    ("HOME_SUBDIR", "A subfolder INSIDE the home directory whose exact name is not listed as a variable (its name will be resolved in a follow-up step)"),
    ("NONE", "None of these variables matches the user's intent"),
];

pub fn target_var_criteria() -> serde_json::Map<String, serde_json::Value> {
    let mut m = serde_json::Map::new();
    for (k, d) in TARGET_VARS {
        m.insert(k.to_string(), serde_json::json!(d));
    }
    m
}

pub fn literal_menu(msg: &str) -> Vec<String> {
    fn push_lit(out: &mut Vec<String>, s: &str) {
        let mut t = s.trim().to_string();
        // Strip trailing sentence punctuation: Persian/English commas, semicolons, question/exclamation marks
        // Note: never strip '()' or '[]' or '{}' or quotes indiscriminately, as they are crucial in code!
        let trimmed = t.trim_matches(|c| "،؛؟!?:".contains(c)).trim();
        if trimmed != t {
            t = trimmed.to_string();
        }
        if t.ends_with('.') && !t.ends_with("..") && !t.ends_with("/.") && !t.ends_with("\\.") {
            t = t.trim_end_matches('.').trim().to_string();
        }
        if let Some(inner) = strip_quote_pair(&t) {
            t = inner.trim().to_string();
        }
        if t.starts_with('(') && t.ends_with(')') && t.len() >= 2 {
            let inner = &t[1..t.len() - 1];
            if !inner.contains('(') && !inner.contains(')') {
                t = inner.trim().to_string();
            }
        }
        if t.is_empty() || t.chars().count() > 1024 {
            return;
        }
        if out.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            return;
        }
        out.push(t);
    }
    let mut out: Vec<String> = Vec::new();
    for q in quoted_args(msg) {
        push_lit(&mut out, &q);
    }
    // Direct command lines (e.g. exec_command ..., python3 ..., node ..., bash ...)
    if let Some(idx) = msg.to_lowercase().find("exec_command") {
        let rest = msg[idx + 12..].trim().trim_start_matches(':').trim().trim_matches(|c| c == '`');
        let first_line = rest.lines().next().unwrap_or("").trim();
        if !first_line.is_empty() {
            push_lit(&mut out, first_line);
        }
    }
    for runner in ["python3 ", "python ", "node ", "bash ", "sh ", "npm ", "cargo ", "pip ", "git "] {
        if let Some(pos) = msg.to_lowercase().find(runner) {
            let cmd_str = msg[pos..].trim().trim_matches(|c| c == '`');
            let first_line = cmd_str.lines().next().unwrap_or("").trim();
            if !first_line.is_empty() {
                push_lit(&mut out, first_line);
            }
        }
    }
    for key in [
        "content=", "text=", "find=", "replace=", "with=",
        "with content ", "with the content ", "with text ", "with the text ",
        "with code ", "with the code ", "having content ", "having code ",
        "content: ", "text: ",
        "با متن ", "با متنی که ", "با محتوای ", "با کد ", "با کدی که ",
    ] {
        if let Some(idx) = msg.to_lowercase().find(key) {
            let after = msg[idx + key.len()..].trim();
            let clean = if (after.starts_with('"') || after.starts_with('\'') || after.starts_with('`')) && after.len() >= 2 {
                let quote_char = after.chars().next().unwrap();
                let mut found_end = None;
                let mut escaped = false;
                for (c_idx, c) in after[1..].char_indices() {
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if c == '\\' {
                        escaped = true;
                        continue;
                    }
                    if c == quote_char {
                        found_end = Some(c_idx + 1);
                        break;
                    }
                }
                if let Some(end_idx) = found_end {
                    after[1..end_idx].to_string()
                } else {
                    after.trim_matches(quote_char).to_string()
                }
            } else if after.contains('(') {
                // Code expression with parentheses like print("Hello World")
                let mut depth = 0usize;
                let mut end_idx = None;
                let mut in_quote: Option<char> = None;
                let mut escaped = false;
                for (c_idx, c) in after.char_indices() {
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if c == '\\' {
                        escaped = true;
                        continue;
                    }
                    if let Some(q) = in_quote {
                        if c == q {
                            in_quote = None;
                        }
                    } else if c == '"' || c == '\'' || c == '`' {
                        in_quote = Some(c);
                    } else if c == '(' {
                        depth += 1;
                    } else if c == ')' {
                        if depth > 0 {
                            depth -= 1;
                            if depth == 0 {
                                end_idx = Some(c_idx + c.len_utf8());
                                break;
                            }
                        }
                    }
                }
                if let Some(e) = end_idx {
                    after[..e].to_string()
                } else {
                    after.chars().take(120).collect()
                }
            } else {
                if let Some(q_start) = after.find(|c| c == '"' || c == '\'' || c == '`') {
                    let q_char = after[q_start..].chars().next().unwrap();
                    let rest = &after[q_start + q_char.len_utf8()..];
                    if let Some(q_end) = rest.find(q_char) {
                        push_lit(&mut out, &rest[..q_end]);
                    }
                }
                let clause = after
                    .split(['\n', '\r', ';'])
                    .next()
                    .unwrap_or("")
                    .trim();
                clause.chars().take(120).collect()
            };
            if !clean.is_empty() {
                push_lit(&mut out, &clean);
            }
            if let Some(first_w) = after.split_whitespace().next() {
                if first_w != clean && !first_w.is_empty() {
                    push_lit(&mut out, first_w);
                }
            }
        }
    }
    for prefix in ["at ", "in ", "into ", "to "] {
        if let Some(idx) = msg.to_lowercase().find(prefix) {
            let mut candidate = msg[idx + prefix.len()..].trim();
            if let Some(cidx) = candidate.to_lowercase().find(" with ") {
                candidate = candidate[..cidx].trim();
            }
            let cand_trimmed = candidate.trim().trim_matches(|c| "،.؛:!؟«»\"'`".contains(c));
            if cand_trimmed.contains('/') || cand_trimmed.contains('\\') {
                push_lit(&mut out, cand_trimmed);
            }
        }
    }
    let tokens: Vec<String> = msg
        .split_whitespace()
        .map(|t| t.trim_matches(|c| "،.؛:!؟«»".contains(c)).to_string())
        .filter(|t| t.chars().count() > 1)
        .collect();
    let mut paths: Vec<&String> = tokens.iter().filter(|t| t.contains('/') || t.contains('\\')).collect();
    let mut files: Vec<&String> = tokens
        .iter()
        .filter(|t| {
            !paths.contains(t) && {
                match t.rfind('.') {
                    Some(d) => {
                        let (b, e) = (&t[..d], &t[d + 1..]);
                        !b.is_empty() && e.len() <= 6 && e.chars().all(|c| c.is_ascii_alphanumeric())
                    }
                    None => false,
                }
            }
        })
        .collect();
    let mut plain: Vec<&String> = tokens.iter().filter(|t| !paths.contains(t) && !files.contains(t)).collect();
    for t in paths.drain(..) {
        push_lit(&mut out, t);
    }
    for t in files.drain(..) {
        push_lit(&mut out, t);
    }
    for t in plain.drain(..std::cmp::min(plain.len(), 16)) {
        push_lit(&mut out, t);
    }
    let n = tokens.len();
    if out.len() < 26 {
        for size in 2..=4 {
            if n < size {
                break;
            }
            for i in 0..=(n - size) {
                if out.len() >= 26 {
                    break;
                }
                push_lit(&mut out, &tokens[i..i + size].join(" "));
            }
            if out.len() >= 26 {
                break;
            }
        }
    }
    out
}

pub fn target_lit_criteria(msg: &str, ctx_items: &[String]) -> serde_json::Map<String, serde_json::Value> {
    let mut m = serde_json::Map::new();
    m.insert("NONE".to_string(), serde_json::json!("No fragment of the message is itself the target path"));
    for l in literal_menu(msg) {
        m.insert(format!("LIT:{}", l), serde_json::json!(format!("Literal fragment of the user's message: {}", l)));
    }
    for p in ctx_items.iter().take(30) {
        m.insert(
            format!("CTX:{}", p),
            serde_json::json!(format!("Item from the PREVIOUS tool result in state.recent — choose this when the user refers to it ('اینا', 'اونا', 'از بین اینا', 'همون', 'the listed ones')")),
        );
    }
    m
}

pub fn value_lit_criteria(msg: &str, empty_key: &str, empty_desc: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut m = serde_json::Map::new();
    m.insert(empty_key.to_string(), serde_json::json!(empty_desc));
    for l in literal_menu(msg) {
        m.insert(format!("LIT:{}", l), serde_json::json!(format!("Literal fragment of the user's message: {}", l)));
    }
    m
}

pub fn match_criteria(criteria: &serde_json::Value, ans: &str) -> Option<String> {
    criteria
        .as_object()?
        .iter()
        .find(|(k, _)| k.to_lowercase() == ans)
        .map(|(k, _)| k.clone())
}

pub fn resolve_var(name: &str, focus: &str, project_dir: Option<&str>) -> String {
    match name {
        "SESSION_FOCUS" => focus.to_string(),
        "CURRENT_DIR" => {
            if let Some(p) = project_dir.filter(|x| !x.trim().is_empty()) {
                p.to_string()
            } else {
                ".".to_string()
            }
        }
        "PARENT_DIR" => "..".to_string(),
        "HOME_DIR" => home_dir().unwrap_or_default(),
        "PROJECT_DIR" => project_dir.unwrap_or_default().to_string(),
        other => {
            let folder = match other {
                "DESKTOP_DIR" => "Desktop",
                "DOWNLOADS_DIR" => "Downloads",
                "DOCUMENTS_DIR" => "Documents",
                "PICTURES_DIR" => "Pictures",
                "MUSIC_DIR" => "Music",
                "VIDEOS_DIR" => "Videos",
                _ => return String::new(),
            };
            folder_dir(folder)
        }
    }
}

pub fn find_explicit_dir_in_message(message: &str, exclude_name: &str) -> Option<String> {
    let exclude_trimmed = exclude_name.trim().trim_matches('"').trim_matches('\'').trim();

    // 1. Scan for multi-word or single-word paths starting with /mnt/ or / or Windows drive [A-Za-z]:
    let words: Vec<&str> = message.split_whitespace().collect();
    for i in 0..words.len() {
        let w = words[i].trim_matches(|c: char| "،.؛:!؟«»\"'`()[]{}".contains(c));
        if w.starts_with('/') || (w.len() >= 2 && w.chars().nth(1) == Some(':')) {
            let mut accumulated = String::new();
            for j in i..words.len() {
                let segment = words[j].trim_matches(|c: char| "،.؛:!؟«»\"'`()[]{}".contains(c));
                if !accumulated.is_empty() {
                    accumulated.push(' ');
                }
                accumulated.push_str(segment);
                if accumulated == exclude_trimmed {
                    continue;
                }
                let p = crate::tools::resolve_target_path(&accumulated);
                if p.is_dir() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }

    // 2. Scan for quoted strings in message:
    let mut in_quote = false;
    let mut quote_buf = String::new();
    for c in message.chars() {
        if c == '"' || c == '\'' || c == '`' || c == '«' || c == '»' {
            if in_quote {
                let clean = quote_buf.trim();
                if !clean.is_empty() && clean != exclude_trimmed {
                    let p = crate::tools::resolve_target_path(clean);
                    if p.is_dir() {
                        return Some(p.to_string_lossy().into_owned());
                    }
                }
                quote_buf.clear();
                in_quote = false;
            } else {
                in_quote = true;
            }
        } else if in_quote {
            quote_buf.push(c);
        }
    }

    None
}

