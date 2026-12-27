pub mod docx;

use super::skills::BuiltinSkillMeta;
use docx::{parse_html_blocks, resolve_writer_path_for_base, Block, DocxDocument, ListKind, Para, Table, TextStyle};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, OnceLock};

pub const DECIA_WRITER_META: BuiltinSkillMeta = BuiltinSkillMeta {
    id: "decia-writer",
    name: "Decia Writer",
    description: "Headless Word (.docx) & HTML writer with low-token range reading.",
    path: "builtin://decia-writer/SKILL.md",
    has_references: true,
    has_scripts: false,
};

const SKILL_MD: &str = include_str!("SKILL.md");
const REF_OPS: &str = include_str!("references/ops.md");

pub fn read_file(norm_path: &str) -> Option<&'static str> {
    match norm_path {
        "builtin://decia-writer/SKILL.md" | "builtin://decia-writer/skill.md" => Some(SKILL_MD),
        "builtin://decia-writer/references/ops.md" => Some(REF_OPS),
        _ => None,
    }
}

fn sessions() -> &'static Mutex<HashMap<String, DocxDocument>> {
    static SESS: OnceLock<Mutex<HashMap<String, DocxDocument>>> = OnceLock::new();
    SESS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn writer_read_for_session(session_id: &str, args: &Value) -> Result<String, String> {
    let mode = args
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("info")
        .trim()
        .to_ascii_lowercase();
    let path_opt = args
        .get("path")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let proj_dir = crate::projects::session_project_path(session_id);
    let resolve_p = |raw: &str| resolve_writer_path_for_base(raw, Some(proj_dir.as_path()));

    let mut guard = sessions().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(raw_p) = path_opt {
        let resolved = resolve_p(raw_p);
        let need_load = guard
            .get(session_id)
            .and_then(|d| d.path.as_ref())
            .map(|p| p != &resolved)
            .unwrap_or(true);
        if need_load {
            let doc = DocxDocument::load_from_path(&resolved)?;
            guard.insert(session_id.to_string(), doc);
        }
    }

    let doc = guard
        .get(session_id)
        .ok_or_else(|| "no document open; pass `path` or call writer_edit with open(...)/new(...)".to_string())?;

    Ok(match mode.as_str() {
        "info" => doc.read_info(),
        "outline" => doc.read_outline(),
        "range" => {
            let start = args.get("start").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let count = args.get("count").and_then(|v| v.as_u64()).unwrap_or(15) as usize;
            let max_chars = args.get("max_chars").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            doc.read_range(start, count, max_chars)
        }
        "search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let max_hits = args.get("max_hits").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
            doc.search(q, max_hits)
        }
        "header" => doc
            .header_text
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "(empty header)".into()),
        "footer" => doc
            .footer_text
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "(empty footer)".into()),
        other => return Err(format!("unknown writer_read mode '{}'; use info|outline|range|search|header|footer", other)),
    })
}

pub fn writer_edit_for_session(session_id: &str, args: &Value) -> Result<String, String> {
    let pipeline = args
        .get("pipeline")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing `pipeline` string".to_string())?;

    let steps = split_pipeline(pipeline);
    if steps.is_empty() {
        return Err("empty pipeline".into());
    }

    let proj_dir = crate::projects::session_project_path(session_id);
    let resolve_p = |raw: &str| resolve_writer_path_for_base(raw, Some(proj_dir.as_path()));

    let mut guard = sessions().lock().unwrap_or_else(|e| e.into_inner());
    let mut applied = 0usize;
    let mut notes: Vec<String> = Vec::new();
    let mut closed = false;

    for (idx, step) in steps.iter().enumerate() {
        let (op, pos_args, kw_args) = parse_call(step)
            .map_err(|e| format!("op #{} ({}) parse error: {}", idx + 1, step, e))?;
        let norm_path_arg = |s: &str| -> String {
            // Protect against JSON/pipeline unescaping turning `\t` in `\testtt` into a literal tab.
            s.replace('\t', "\\t")
                .replace('\r', "")
                .replace('\n', "\\n")
        };

        match op.as_str() {
            "open" => {
                let raw = pos_args.first().ok_or("open() requires a path")?;
                let path = resolve_p(&norm_path_arg(raw));
                let doc = DocxDocument::load_from_path(&path)?;
                guard.insert(session_id.to_string(), doc);
            }
            "new" => {
                let path = pos_args.first().map(|p| resolve_p(&norm_path_arg(p)));
                let doc = DocxDocument::new_blank(path);
                guard.insert(session_id.to_string(), doc);
            }
            "close" => {
                guard.remove(session_id);
                closed = true;
            }
            "save" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("save(): no document open")?;
                let target = pos_args.first().map(|p| resolve_p(&norm_path_arg(p)));
                let saved = doc.save_to_path(target.as_deref())?;
                crate::exported_files::record_direct_export(session_id, &saved, "decia-writer");
                notes.push(format!("saved {}", saved.display()));
                let want_pdf = kw_args
                    .get("pdf")
                    .map(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
                    .unwrap_or(false);
                if want_pdf {
                    let pdf_path = saved.with_extension("pdf");
                    let exported = doc.export_pdf(&pdf_path, Some(&saved))?;
                    crate::exported_files::record_direct_export(session_id, &exported, "decia-writer");
                    notes.push(format!("pdf {}", exported.display()));
                }
            }
            "export_pdf" => {
                let doc = guard
                    .get(session_id)
                    .ok_or("export_pdf(): no document open")?;
                let pdf_path = if let Some(raw) = pos_args.first() {
                    resolve_p(&norm_path_arg(raw))
                } else if let Some(dp) = &doc.path {
                    dp.with_extension("pdf")
                } else {
                    return Err("export_pdf() requires output path".into());
                };
                let exported = doc.export_pdf(&pdf_path, doc.path.as_deref())?;
                crate::exported_files::record_direct_export(session_id, &exported, "decia-writer");
                notes.push(format!("pdf {}", exported.display()));
            }
            "export_html" => {
                let doc = guard
                    .get(session_id)
                    .ok_or("export_html(): no document open")?;
                let raw = pos_args.first().ok_or("export_html() requires output path")?;
                let dest = resolve_p(&norm_path_arg(raw));
                if let Some(parent) = dest.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                fs::write(&dest, doc.to_html()).map_err(|e| format!("write html: {}", e))?;
                notes.push(format!("exported {}", dest.display()));
            }
            "append" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("append(): no document open")?;
                let text = pos_args.first().cloned().unwrap_or_default();
                let st = style_from_kwargs(&kw_args);
                doc.blocks.push(Block::Paragraph(Para::new(text, st)));
            }
            "insert" | "insert_after" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or_else(|| format!("{}(): no document open", op))?;
                let base_i: usize = pos_args
                    .first()
                    .ok_or_else(|| format!("{}() requires index", op))?
                    .parse()
                    .map_err(|_| format!("{}(): invalid index", op))?;
                let text = pos_args.get(1).cloned().unwrap_or_default();
                let st = style_from_kwargs(&kw_args);
                let target = if op == "insert_after" {
                    (base_i + 1).min(doc.blocks.len())
                } else {
                    base_i.min(doc.blocks.len())
                };
                doc.blocks.insert(target, Block::Paragraph(Para::new(text, st)));
            }
            "set_para" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("set_para(): no document open")?;
                let i: usize = pos_args
                    .first()
                    .ok_or("set_para() requires index")?
                    .parse()
                    .map_err(|_| "set_para(): invalid index")?;
                let text = pos_args.get(1).cloned().unwrap_or_default();
                let patch = style_from_kwargs(&kw_args);
                let len = doc.blocks.len();
                let blk = doc
                    .blocks
                    .get_mut(i)
                    .ok_or_else(|| format!("set_para(): index {} out of range ({})", i, len))?;
                match blk {
                    Block::Paragraph(p) => {
                        p.text = text;
                        p.style.merge_from(&patch);
                        p.raw_xml = None;
                    }
                    _ => return Err(format!("set_para(): block {} is not a paragraph", i)),
                }
            }
            "style" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("style(): no document open")?;
                let i: usize = pos_args
                    .first()
                    .ok_or("style() requires index")?
                    .parse()
                    .map_err(|_| "style(): invalid index")?;
                let patch = style_from_kwargs(&kw_args);
                let len = doc.blocks.len();
                let blk = doc
                    .blocks
                    .get_mut(i)
                    .ok_or_else(|| format!("style(): index {} out of range ({})", i, len))?;
                match blk {
                    Block::Paragraph(p) => {
                        p.style.merge_from(&patch);
                        p.raw_xml = None;
                    }
                    _ => return Err(format!("style(): block {} is not a paragraph", i)),
                }
            }
            "delete" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("delete(): no document open")?;
                let i: usize = pos_args
                    .first()
                    .ok_or("delete() requires index")?
                    .parse()
                    .map_err(|_| "delete(): invalid index")?;
                if i >= doc.blocks.len() {
                    return Err(format!("delete(): index {} out of range ({})", i, doc.blocks.len()));
                }
                doc.blocks.remove(i);
            }
            "delete_range" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("delete_range(): no document open")?;
                let from: usize = pos_args
                    .first()
                    .ok_or("delete_range() requires from, to")?
                    .parse()
                    .map_err(|_| "delete_range(): invalid from")?;
                let to: usize = pos_args
                    .get(1)
                    .ok_or("delete_range() requires from, to")?
                    .parse()
                    .map_err(|_| "delete_range(): invalid to")?;
                if from > to || from >= doc.blocks.len() {
                    return Err(format!("delete_range(): invalid range {}..={}", from, to));
                }
                let end = (to + 1).min(doc.blocks.len());
                doc.blocks.drain(from..end);
            }
            "replace_text" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("replace_text(): no document open")?;
                let find = pos_args.first().ok_or("replace_text() requires find, replace")?;
                let repl = pos_args.get(1).map(String::as_str).unwrap_or("");
                let all = kw_args
                    .get("all")
                    .map(|v| !v.eq_ignore_ascii_case("false") && v != "0")
                    .unwrap_or(true);
                let mut count = 0usize;
                for b in &mut doc.blocks {
                    if let Block::Paragraph(p) = b {
                        if p.text.contains(find.as_str()) {
                            if all {
                                let c = p.text.matches(find.as_str()).count();
                                p.text = p.text.replace(find.as_str(), repl);
                                p.raw_xml = None;
                                count += c;
                            } else if count == 0 {
                                p.text = p.text.replacen(find.as_str(), repl, 1);
                                p.raw_xml = None;
                                count = 1;
                                break;
                            }
                        }
                    }
                }
                notes.push(format!("replaced {}", count));
            }
            "import_html" | "append_html" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or_else(|| format!("{}(): no document open", op))?;
                let html = pos_args.first().ok_or_else(|| format!("{}() requires html string", op))?;
                let parsed = parse_html_blocks(html);
                if op == "import_html" {
                    doc.blocks = parsed;
                } else {
                    doc.blocks.extend(parsed);
                }
            }
            "page_break" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("page_break(): no document open")?;
                doc.blocks.push(Block::PageBreak);
            }
            "table" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("table(): no document open")?;
                let raw = pos_args.first().ok_or("table() requires JSON 2D array")?;
                let rows: Vec<Vec<String>> = serde_json::from_str(raw)
                    .map_err(|e| format!("table() invalid JSON array: {}", e))?;
                doc.blocks.push(Block::Table(Table { rows, raw_xml: None }));
            }
            "set_header" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("set_header(): no document open")?;
                let text = pos_args.first().cloned().unwrap_or_default();
                let st = style_from_kwargs(&kw_args);
                doc.set_header(text, st);
            }
            "set_footer" => {
                let doc = guard
                    .get_mut(session_id)
                    .ok_or("set_footer(): no document open")?;
                let text = pos_args.first().cloned().unwrap_or_default();
                let st = style_from_kwargs(&kw_args);
                doc.set_footer(text, st);
            }
            other => return Err(format!("op #{} unknown op '{}'", idx + 1, other)),
        }
        applied += 1;
    }

    if closed || !guard.contains_key(session_id) {
        return Ok(format!("ok: {} ops (document closed)", applied));
    }
    let summary = guard[session_id].summary_line();
    let extra = if notes.is_empty() {
        String::new()
    } else {
        format!(" [{}]", notes.join(", "))
    };
    Ok(format!("ok: {} ops{} -> {}", applied, extra, summary))
}

fn style_from_kwargs(kw: &HashMap<String, String>) -> TextStyle {
    let mut st = TextStyle::default();
    let parse_bool = |v: &str| matches!(v.to_ascii_lowercase().as_str(), "true" | "1" | "yes");
    if let Some(v) = kw.get("bold") { st.bold = Some(parse_bool(v)); }
    if let Some(v) = kw.get("italic") { st.italic = Some(parse_bool(v)); }
    if let Some(v) = kw.get("underline") { st.underline = Some(parse_bool(v)); }
    if let Some(v) = kw.get("strike") { st.strike = Some(parse_bool(v)); }
    if let Some(v) = kw.get("font") { st.font = Some(v.clone()); }
    if let Some(v) = kw.get("size") {
        if let Ok(n) = v.parse::<f32>() { st.size_pt = Some(n); }
    }
    if let Some(v) = kw.get("color") { st.color = Some(v.clone()); }
    if let Some(v) = kw.get("align") { st.align = Some(v.to_ascii_lowercase()); }
    if let Some(v) = kw.get("justify") {
        let jl = v.to_ascii_lowercase();
        if matches!(jl.as_str(), "default" | "both" | "true" | "1" | "low" | "medium" | "med" | "high" | "lowkashida" | "mediumkashida" | "highkashida") {
            st.justify = Some(jl);
        }
    }
    if let Some(v) = kw.get("dir") {
        match v.to_ascii_lowercase().as_str() {
            "rtl" => st.rtl = Some(true),
            "ltr" => st.rtl = Some(false),
            _ => st.rtl = None,
        }
    }
    if let Some(v) = kw.get("heading") {
        if let Ok(h) = v.parse::<u8>() { st.heading = Some(h.clamp(1, 6)); }
    }
    if let Some(v) = kw.get("list") {
        match v.to_ascii_lowercase().as_str() {
            "bullet" | "ul" => st.list = Some(ListKind::Bullet),
            "number" | "ordered" | "ol" => st.list = Some(ListKind::Number),
            _ => {}
        }
    }
    st
}

fn split_pipeline(src: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in src.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if let Some(q) = quote {
            cur.push(ch);
            if ch == '\\' {
                escape = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' => { paren_depth += 1; cur.push(ch); }
            ')' => { paren_depth = paren_depth.saturating_sub(1); cur.push(ch); }
            '[' => { bracket_depth += 1; cur.push(ch); }
            ']' => { bracket_depth = bracket_depth.saturating_sub(1); cur.push(ch); }
            '|' if paren_depth == 0 && bracket_depth == 0 => {
                let s = cur.trim().to_string();
                if !s.is_empty() { parts.push(s); }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn parse_call(step: &str) -> Result<(String, Vec<String>, HashMap<String, String>), String> {
    let s = step.trim();
    let Some(open_p) = s.find('(') else {
        return Ok((s.to_ascii_lowercase(), Vec::new(), HashMap::new()));
    };
    let Some(close_p) = s.rfind(')') else {
        return Err("missing closing ')'".into());
    };
    let name = s[..open_p].trim().to_ascii_lowercase();
    let inner = s[open_p + 1..close_p].trim();
    let mut pos_args = Vec::new();
    let mut kw_args = HashMap::new();
    if inner.is_empty() {
        return Ok((name, pos_args, kw_args));
    }
    for token in split_args(inner) {
        if let Some((k, v)) = split_kwarg(&token) {
            kw_args.insert(k.to_ascii_lowercase(), unquote(&v));
        } else {
            pos_args.push(unquote(&token));
        }
    }
    Ok((name, pos_args, kw_args))
}

fn split_args(inner: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut escape = false;
    let mut depth = 0usize;
    for ch in inner.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if let Some(q) = quote {
            cur.push(ch);
            if ch == '\\' {
                escape = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => { quote = Some(ch); cur.push(ch); }
            '[' | '{' | '(' => { depth += 1; cur.push(ch); }
            ']' | '}' | ')' => { depth = depth.saturating_sub(1); cur.push(ch); }
            ',' if depth == 0 => {
                let s = cur.trim().to_string();
                if !s.is_empty() { args.push(s); }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim().to_string();
    if !tail.is_empty() {
        args.push(tail);
    }
    args
}

fn split_kwarg(token: &str) -> Option<(String, String)> {
    let first = token.chars().next()?;
    if first == '"' || first == '\'' || first == '[' || first == '{' {
        return None;
    }
    let (k, v) = token.split_once('=')?;
    let kt = k.trim();
    if !kt.is_empty() && kt.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Some((kt.to_string(), v.trim().to_string()))
    } else {
        None
    }
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\''))) {
        let inner = &t[1..t.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('\\') => out.push('\\'),
                    Some('"') => out.push('"'),
                    Some('\'') => out.push('\''),
                    Some(other) => { out.push('\\'); out.push(other); }
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_decia_writer_roundtrip_and_batch() {
        let tmp = std::env::temp_dir().join("decia_writer_unit_test.docx");
        let tmp_str = tmp.to_string_lossy().replace('\\', "/");
        let sid = "writer-unit-test";

        let pipeline = format!(
            "new(\"{}\") | set_header(\"Test Report\", align=\"center\") | \
             append(\"Title\", heading=1, align=\"center\") | \
             append(\"Hello world paragraph\", size=12, justify=\"default\") | \
             append(\"First bullet\", list=\"bullet\") | \
             replace_text(\"world\", \"Decia\") | save()",
            tmp_str
        );
        let res = writer_edit_for_session(sid, &json!({ "pipeline": pipeline }))
            .expect("pipeline failed");
        assert!(res.starts_with("ok: 6 ops"));

        let info = writer_read_for_session(sid, &json!({ "mode": "info" })).unwrap();
        assert!(info.contains("3 paras"));
        assert!(info.contains("Test Report"));

        let hit = writer_read_for_session(sid, &json!({ "mode": "search", "query": "Decia" })).unwrap();
        assert!(hit.contains("Hello Decia paragraph"));

        let range = writer_read_for_session(sid, &json!({ "mode": "range", "start": 0, "count": 2 })).unwrap();
        assert!(range.contains("[0] (H1) Title"));

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn test_decia_writer_align_auto_and_justify_modes() {
        let mut st = docx::TextStyle::default();
        st.justify = Some("low".into());
        let xml = docx::render_paragraph_xml("Sample paragraph", &st, None);
        assert!(xml.contains("lowKashida"));

        st.justify = None;
        st.align = Some("auto".into());
        let xml_auto = docx::render_paragraph_xml("Plain LTR text", &st, None);
        assert!(!xml_auto.contains("<w:jc"));
    }
}
