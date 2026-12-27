//! Pure-Rust PDF 1.4 generator for session export (zero browser / zero external crate dependencies).
//! Supports both Latin and Persian/Arabic (RTL + contextual shaping) using a system TrueType font
//! (Tahoma / Arial / DejaVuSans) embedded as Type0 CIDFontType2 (/Identity-H) with a ToUnicode CMap,
//! falling back cleanly to built-in Helvetica when no Unicode TTF is found.

use std::collections::BTreeMap;

/// Structured card parsed from the session export HTML.
#[derive(Debug, Clone)]
enum CardKind {
    User,
    Assistant,
    Compact,
    Divider,
}

#[derive(Debug, Clone)]
struct Card {
    kind: CardKind,
    header: String,
    body: String,
}

struct ParsedDoc {
    title: String,
    subtitle: String,
    cards: Vec<Card>,
}

fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel_semi) = s[i..].find(';') {
                if rel_semi <= 10 {
                    let ent = &s[i + 1..i + rel_semi];
                    let ch = match ent {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "#39" | "apos" => Some('\''),
                        "nbsp" => Some(' '),
                        "ndash" => Some('-'),
                        "mdash" => Some('-'),
                        "hellip" => Some('.'),
                        _ => {
                            if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                                u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                            } else if let Some(dec) = ent.strip_prefix('#') {
                                dec.parse::<u32>().ok().and_then(char::from_u32)
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(c) = ch {
                        out.push(c);
                        i += rel_semi + 1;
                        continue;
                    }
                }
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    let mut in_skip = false;
    let mut tag_buf = String::new();
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("style") || t.starts_with("script") {
                    in_skip = true;
                } else if t.starts_with("/style") || t.starts_with("/script") {
                    in_skip = false;
                } else if t.starts_with("br")
                    || t.starts_with("/p")
                    || t.starts_with("/div")
                    || t.starts_with("/li")
                    || t.starts_with("/h1")
                    || t.starts_with("/h2")
                    || t.starts_with("/h3")
                    || t.starts_with("/h4")
                    || t.starts_with("/pre")
                    || t.starts_with("/tr")
                {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                } else if t.starts_with("li") {
                    out.push_str("• ");
                } else if t.starts_with("/td") || t.starts_with("/th") {
                    out.push_str("  ");
                }
            } else {
                tag_buf.push(ch);
            }
            continue;
        }
        if !in_skip {
            out.push(ch);
        }
    }
    let decoded = decode_html_entities(&out);
    // Clean excessive blank lines
    let mut cleaned = String::with_capacity(decoded.len());
    let mut empty_run = 0;
    for line in decoded.lines() {
        let trimmed = line.trim_end();
        if trimmed.trim().is_empty() {
            empty_run += 1;
            if empty_run <= 1 && !cleaned.is_empty() {
                cleaned.push('\n');
            }
        } else {
            empty_run = 0;
            cleaned.push_str(trimmed);
            cleaned.push('\n');
        }
    }
    cleaned.trim().to_string()
}

fn extract_between<'a>(s: &'a str, start_marker: &str, end_marker: &str) -> Option<&'a str> {
    let i = s.find(start_marker)?;
    let rest = &s[i + start_marker.len()..];
    let j = rest.find(end_marker)?;
    Some(&rest[..j])
}

fn parse_export_html(html: &str, fallback_title: &str) -> ParsedDoc {
    let title = extract_between(html, "<title>", "</title>")
        .map(strip_html_tags)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| fallback_title.to_string());

    let subtitle = extract_between(html, "class=\"pdf-meta\"", "</div>")
        .or_else(|| extract_between(html, "class=\"pdf-header-meta\"", "</div>"))
        .map(|s| s.split_once('>').map(|x| x.1).unwrap_or(s))
        .map(strip_html_tags)
        .unwrap_or_default();

    let mut cards = Vec::new();
    let mut pos = 0;
    while pos < html.len() {
        let slice = &html[pos..];
        let next_card = slice.find("class=\"pdf-card ");
        let next_div = slice.find("class=\"pdf-divider\"");
        let card_pos = match (next_card, next_div) {
            (None, None) => break,
            (Some(c), Some(dv)) if c < dv => Some(c),
            (Some(c), None) => Some(c),
            _ => None,
        };
        if let Some(c) = card_pos {
                let start = pos + c;
                let rest = &html[start..];
                let kind = if rest.starts_with("class=\"pdf-card user") {
                    CardKind::User
                } else if rest.starts_with("class=\"pdf-card compact") {
                    CardKind::Compact
                } else {
                    CardKind::Assistant
                };
                // Find card end by next card/divider or end of document
                let body_start_rel = rest.find("class=\"pdf-card-body").unwrap_or(0);
                let after_hdr = &rest[..body_start_rel];
                let header = extract_between(after_hdr, "class=\"pdf-card-header", "</div>")
                    .and_then(|s| s.split_once('>').map(|x| x.1))
                    .map(strip_html_tags)
                    .map(|s| s.replace(['👤', '🤖', '📦'], "").trim().to_string())
                    .unwrap_or_else(|| match kind {
                        CardKind::User => "User".to_string(),
                        CardKind::Compact => "Compact Summary".to_string(),
                        _ => "Decia".to_string(),
                    });
                let body_rest = &rest[body_start_rel..];
                let next_boundary = body_rest[1..]
                    .find("class=\"pdf-card ")
                    .into_iter()
                    .chain(body_rest[1..].find("class=\"pdf-divider\""))
                    .min()
                    .map(|x| x + 1)
                    .unwrap_or(body_rest.len());
                let body_raw = body_rest[..next_boundary]
                    .split_once('>')
                    .map(|x| x.1)
                    .unwrap_or(&body_rest[..next_boundary]);
                let body = strip_html_tags(body_raw);
                cards.push(Card { kind, header, body });
                pos = start + body_start_rel + next_boundary;
        } else if let Some(dv) = next_div {
                let start = pos + dv;
                let rest = &html[start..];
                let end = rest.find("</div>").unwrap_or(rest.len());
                let text = strip_html_tags(&rest[..end]).replace('📦', "").trim().to_string();
                cards.push(Card {
                    kind: CardKind::Divider,
                    header: String::new(),
                    body: if text.is_empty() { "Prior history compacted".to_string() } else { text },
                });
                pos = start + end;
        }
    }

    if cards.is_empty() {
        let fallback = strip_html_tags(html);
        if !fallback.is_empty() {
            cards.push(Card {
                kind: CardKind::Assistant,
                header: title.clone(),
                body: fallback,
            });
        }
    }

    ParsedDoc { title, subtitle, cards }
}

// ── Minimal Persian/Arabic Contextual Shaper & Visual Line Ordering ──────────

fn is_arabic_letter(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

fn is_rtl_strong(c: char) -> bool {
    is_arabic_letter(c) && !matches!(c, '۰'..='۹' | '٠'..='٩' | '،' | '؛' | '؟')
}

/// Returns `(isolated, final, initial, medial)` presentation form code points if shapeable.
fn arabic_forms(c: char) -> Option<(u16, u16, u16, u16)> {
    // 0 means no initial/medial form (right-joining only)
    let f = match c {
        'ا' => (0xFE8D, 0xFE8E, 0, 0),
        'آ' => (0xFE81, 0xFE82, 0, 0),
        'أ' => (0xFE83, 0xFE84, 0, 0),
        'إ' => (0xFE87, 0xFE88, 0, 0),
        'ؤ' => (0xFE85, 0xFE86, 0, 0),
        'ئ' => (0xFE89, 0xFE8A, 0xFE8B, 0xFE8C),
        'ب' => (0xFE8F, 0xFE90, 0xFE91, 0xFE92),
        'پ' => (0xFB56, 0xFB57, 0xFB58, 0xFB59),
        'ت' => (0xFE95, 0xFE96, 0xFE97, 0xFE98),
        'ث' => (0xFE99, 0xFE9A, 0xFE9B, 0xFE9C),
        'ج' => (0xFE9D, 0xFE9E, 0xFE9F, 0xFEA0),
        'چ' => (0xFB7A, 0xFB7B, 0xFB7C, 0xFB7D),
        'ح' => (0xFEA1, 0xFEA2, 0xFEA3, 0xFEA4),
        'خ' => (0xFEA5, 0xFEA6, 0xFEA7, 0xFEA8),
        'د' => (0xFEA9, 0xFEAA, 0, 0),
        'ذ' => (0xFEAB, 0xFEAC, 0, 0),
        'ر' => (0xFEAD, 0xFEAE, 0, 0),
        'ز' => (0xFEAF, 0xFEB0, 0, 0),
        'ژ' => (0xFB8A, 0xFB8B, 0, 0),
        'س' => (0xFEB1, 0xFEB2, 0xFEB3, 0xFEB4),
        'ش' => (0xFEB5, 0xFEB6, 0xFEB7, 0xFEB8),
        'ص' => (0xFEB9, 0xFEBA, 0xFEBB, 0xFEBC),
        'ض' => (0xFEBD, 0xFEBE, 0xFEBF, 0xFEC0),
        'ط' => (0xFEC1, 0xFEC2, 0xFEC3, 0xFEC4),
        'ظ' => (0xFEC5, 0xFEC6, 0xFEC7, 0xFEC8),
        'ع' => (0xFEC9, 0xFECA, 0xFECB, 0xFECC),
        'غ' => (0xFECD, 0xFECE, 0xFECF, 0xFED0),
        'ف' => (0xFED1, 0xFED2, 0xFED3, 0xFED4),
        'ق' => (0xFED5, 0xFED6, 0xFED7, 0xFED8),
        'ک' | 'ك' => (0xFB8E, 0xFB8F, 0xFB90, 0xFB91),
        'گ' => (0xFB92, 0xFB93, 0xFB94, 0xFB95),
        'ل' => (0xFEDD, 0xFEDE, 0xFEDF, 0xFEE0),
        'م' => (0xFEE1, 0xFEE2, 0xFEE3, 0xFEE4),
        'ن' => (0xFEE5, 0xFEE6, 0xFEE7, 0xFEE8),
        'و' => (0xFEED, 0xFEEE, 0, 0),
        'ه' | 'ة' | 'ۀ' => (0xFEE9, 0xFEEA, 0xFEEB, 0xFEEC),
        'ی' | 'ى' => (0xFBFC, 0xFBFD, 0xFBFE, 0xFBFF),
        'ي' => (0xFEF1, 0xFEF2, 0xFEF3, 0xFEF4),
        _ => return None,
    };
    Some(f)
}

fn shape_arabic_visual(line: &str) -> (String, bool) {
    let has_rtl = line.chars().any(is_rtl_strong);
    if !has_rtl {
        return (line.to_string(), false);
    }
    let chars: Vec<char> = line.chars().collect();
    let mut shaped: Vec<char> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\u{200C}' || c == '\u{200D}' {
            i += 1;
            continue;
        }
        // Check lam-alef ligature
        if c == 'ل' && i + 1 < chars.len() {
            let lig = match chars[i + 1] {
                'ا' => Some((0xFEFB, 0xFEFC)),
                'آ' => Some((0xFEF5, 0xFEF6)),
                'أ' => Some((0xFEF7, 0xFEF8)),
                'إ' => Some((0xFEF9, 0xFEFA)),
                _ => None,
            };
            if let Some((iso, fin)) = lig {
                let prev_joins = i > 0
                    && arabic_forms(chars[i - 1]).map_or(false, |f| f.2 != 0);
                let cp = if prev_joins { fin } else { iso };
                shaped.push(char::from_u32(cp as u32).unwrap_or(c));
                i += 2;
                continue;
            }
        }
        if let Some((iso, fin, ini, med)) = arabic_forms(c) {
            let prev_joins = i > 0
                && chars[i - 1] != '\u{200C}'
                && arabic_forms(chars[i - 1]).map_or(false, |f| f.2 != 0);
            let next_joins = i + 1 < chars.len()
                && chars[i + 1] != '\u{200C}'
                && arabic_forms(chars[i + 1]).is_some();
            let cp = match (prev_joins, next_joins, ini != 0) {
                (true, true, true) => med,
                (false, true, true) => ini,
                (true, false, _) => fin,
                _ => iso,
            };
            shaped.push(char::from_u32(cp as u32).unwrap_or(c));
        } else {
            // Mirror simple brackets in RTL lines
            let m = match c {
                '(' => ')',
                ')' => '(',
                '[' => ']',
                ']' => '[',
                '{' => '}',
                '}' => '{',
                _ => c,
            };
            shaped.push(m);
        }
        i += 1;
    }

    // Visual RTL reordering while keeping contiguous ASCII/digit runs left-to-right.
    let mut rev: Vec<char> = shaped.into_iter().rev().collect();
    let mut j = 0;
    while j < rev.len() {
        let is_ltr = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '/' | ':' | '-' | '@' | '+' | '#');
        if is_ltr(rev[j]) {
            let s = j;
            while j < rev.len() && is_ltr(rev[j]) {
                j += 1;
            }
            // Don't flip standalone punctuation
            if rev[s..j].iter().any(|ch| ch.is_ascii_alphanumeric()) {
                rev[s..j].reverse();
            }
        } else {
            j += 1;
        }
    }
    (rev.into_iter().collect(), true)
}

// ── Minimal TrueType Reader (cmap format 4 + hmtx + head/hhea/maxp) ──────────

struct TtfFont {
    data: Vec<u8>,
    units_per_em: u16,
    #[allow(dead_code)]
    num_hmetrics: u16,
    advance_widths: Vec<u16>,
    cmap: BTreeMap<u16, u16>,
}

fn read_u16(d: &[u8], o: usize) -> Option<u16> {
    if o + 2 > d.len() { return None; }
    Some(u16::from_be_bytes([d[o], d[o + 1]]))
}
fn read_i16(d: &[u8], o: usize) -> Option<i16> {
    read_u16(d, o).map(|v| v as i16)
}
fn read_u32(d: &[u8], o: usize) -> Option<u32> {
    if o + 4 > d.len() { return None; }
    Some(u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]))
}

fn load_system_ttf() -> Option<TtfFont> {
    let candidates = [
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ];
    let path = candidates.iter().find(|p| std::path::Path::new(p).is_file())?;
    let data = std::fs::read(path).ok()?;
    let num_tables = read_u16(&data, 4)? as usize;
    let mut tables: BTreeMap<[u8; 4], (usize, usize)> = BTreeMap::new();
    for i in 0..num_tables {
        let base = 12 + i * 16;
        if base + 16 > data.len() { return None; }
        let tag: [u8; 4] = [data[base], data[base + 1], data[base + 2], data[base + 3]];
        let off = read_u32(&data, base + 8)? as usize;
        let len = read_u32(&data, base + 12)? as usize;
        tables.insert(tag, (off, len));
    }
    let head = tables.get(b"head")?.0;
    let hhea = tables.get(b"hhea")?.0;
    let hmtx = tables.get(b"hmtx")?.0;
    let cmap_off = tables.get(b"cmap")?.0;
    let units_per_em = read_u16(&data, head + 18)?;
    let num_hmetrics = read_u16(&data, hhea + 34)?;

    let mut advance_widths = Vec::with_capacity(num_hmetrics as usize);
    for i in 0..num_hmetrics as usize {
        advance_widths.push(read_u16(&data, hmtx + i * 4)?);
    }

    // Parse cmap format 4 (Unicode BMP)
    let n_enc = read_u16(&data, cmap_off + 2)? as usize;
    let mut sub_off = None;
    for i in 0..n_enc {
        let rec = cmap_off + 4 + i * 8;
        let pid = read_u16(&data, rec)?;
        let eid = read_u16(&data, rec + 2)?;
        let rel = read_u32(&data, rec + 4)? as usize;
        let off = cmap_off + rel;
        if read_u16(&data, off)? == 4 && ((pid == 3 && (eid == 1 || eid == 10)) || pid == 0) {
            sub_off = Some(off);
            if pid == 3 && eid == 1 { break; }
        }
    }
    let sub = sub_off?;
    let seg_count = (read_u16(&data, sub + 6)? / 2) as usize;
    let end_off = sub + 14;
    let start_off = end_off + seg_count * 2 + 2;
    let delta_off = start_off + seg_count * 2;
    let range_off = delta_off + seg_count * 2;

    let mut cmap = BTreeMap::new();
    for s in 0..seg_count {
        let end = read_u16(&data, end_off + s * 2)?;
        let start = read_u16(&data, start_off + s * 2)?;
        let delta = read_i16(&data, delta_off + s * 2)? as i32;
        let ro_pos = range_off + s * 2;
        let ro = read_u16(&data, ro_pos)? as usize;
        if start == 0xFFFF { break; }
        for cp in start..=end {
            let gid = if ro == 0 {
                ((cp as i32 + delta) & 0xFFFF) as u16
            } else {
                let gpos = ro_pos + ro + (cp - start) as usize * 2;
                let g = read_u16(&data, gpos).unwrap_or(0);
                if g == 0 { 0 } else { ((g as i32 + delta) & 0xFFFF) as u16 }
            };
            if gid != 0 {
                cmap.insert(cp, gid);
            }
        }
    }

    Some(TtfFont { data, units_per_em, num_hmetrics, advance_widths, cmap })
}

impl TtfFont {
    fn gid(&self, c: char) -> u16 {
        let cp = c as u32;
        if cp <= 0xFFFF {
            *self.cmap.get(&(cp as u16)).unwrap_or(&0)
        } else {
            0
        }
    }
    fn width_pt(&self, c: char, size: f32) -> f32 {
        let g = self.gid(c) as usize;
        let idx = g.min(self.advance_widths.len().saturating_sub(1));
        let aw = self.advance_widths.get(idx).copied().unwrap_or(self.units_per_em / 2);
        (aw as f32 / self.units_per_em as f32) * size
    }
    fn line_width_pt(&self, s: &str, size: f32) -> f32 {
        s.chars().map(|c| self.width_pt(c, size)).sum()
    }
    fn encode_hex(&self, s: &str, used: &mut BTreeMap<u16, u16>) -> String {
        let mut out = String::with_capacity(s.len() * 4 + 2);
        out.push('<');
        for c in s.chars() {
            let cp = if c as u32 <= 0xFFFF { c as u16 } else { b'?' as u16 };
            let g = self.gid(c);
            used.entry(g).or_insert(cp);
            out.push_str(&format!("{:04X}", g));
        }
        out.push('>');
        out
    }
}

fn wrap_text(text: &str, max_w: f32, size: f32, font: Option<&TtfFont>) -> Vec<String> {
    let measure = |s: &str| -> f32 {
        if let Some(f) = font {
            f.line_width_pt(s, size)
        } else {
            s.chars().count() as f32 * size * 0.52
        }
    };
    let mut lines = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{} {}", cur, word)
            };
            if measure(&cand) <= max_w {
                cur = cand;
            } else {
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                if measure(word) <= max_w {
                    cur = word.to_string();
                } else {
                    // Break very long token (e.g. URL/path/code)
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if measure(&chunk) > max_w {
                            let popped = chunk.pop();
                            if !chunk.is_empty() {
                                lines.push(chunk);
                            }
                            chunk = popped.map(|c| c.to_string()).unwrap_or_default();
                        }
                    }
                    cur = chunk;
                }
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn escape_pdf_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let b = if c.is_ascii() { c } else { '?' };
        match b {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Generate a valid PDF 1.4 document from the session export HTML.
pub fn generate_session_pdf(html: &str, fallback_title: &str) -> Vec<u8> {
    let doc = parse_export_html(html, fallback_title);
    let ttf = load_system_ttf();
    let use_ttf = ttf.is_some();

    const PAGE_W: f32 = 595.0;
    const PAGE_H: f32 = 842.0;
    const MARGIN_X: f32 = 42.0;
    const TOP_Y: f32 = PAGE_H - 42.0;
    const BOTTOM_Y: f32 = 44.0;
    const CONTENT_W: f32 = PAGE_W - MARGIN_X * 2.0;

    let mut pages: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut y = TOP_Y;
    let mut used_gids: BTreeMap<u16, u16> = BTreeMap::new();

    let mut draw_text = |buf: &mut String, x: f32, ty: f32, size: f32, r: f32, g: f32, b: f32, text: &str, align_right_w: Option<f32>| {
        let (vis, is_rtl) = shape_arabic_visual(text);
        let draw_x = if is_rtl {
            if let Some(w) = align_right_w {
                let tw = ttf.as_ref().map(|f| f.line_width_pt(&vis, size)).unwrap_or(vis.chars().count() as f32 * size * 0.52);
                (x + w - tw).max(x)
            } else {
                x
            }
        } else {
            x
        };
        if let Some(ref f) = ttf {
            let hex = f.encode_hex(&vis, &mut used_gids);
            buf.push_str(&format!(
                "BT /F1 {:.1} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {:.1} {:.1} Tm {} Tj ET\n",
                size, r, g, b, draw_x, ty, hex
            ));
        } else {
            buf.push_str(&format!(
                "BT /F1 {:.1} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {:.1} {:.1} Tm ({}) Tj ET\n",
                size, r, g, b, draw_x, ty, escape_pdf_ascii(text)
            ));
        }
    };

    // Header band on page 1
    let header_h = if doc.subtitle.is_empty() { 42.0 } else { 54.0 };
    cur.push_str(&format!(
        "0.008 0.518 0.780 rg {:.1} {:.1} {:.1} 2.5 re f\n",
        MARGIN_X, y - header_h, CONTENT_W
    ));
    draw_text(&mut cur, MARGIN_X, y - 18.0, 15.0, 0.06, 0.09, 0.16, &doc.title, Some(CONTENT_W));
    if !doc.subtitle.is_empty() {
        draw_text(&mut cur, MARGIN_X, y - 36.0, 8.5, 0.39, 0.45, 0.55, &doc.subtitle, Some(CONTENT_W));
    }
    y -= header_h + 16.0;

    for card in &doc.cards {
        match card.kind {
            CardKind::Divider => {
                if y - 28.0 < BOTTOM_Y {
                    pages.push(std::mem::take(&mut cur));
                    y = TOP_Y;
                }
                let mid_y = y - 10.0;
                cur.push_str(&format!(
                    "0.80 0.84 0.88 RG 0.8 w {:.1} {:.1} m {:.1} {:.1} l S\n",
                    MARGIN_X, mid_y, MARGIN_X + CONTENT_W, mid_y
                ));
                draw_text(&mut cur, MARGIN_X + 6.0, mid_y + 4.0, 8.5, 0.42, 0.47, 0.55, &card.body, Some(CONTENT_W - 12.0));
                y -= 26.0;
            }
            _ => {
                let (bg, border, hdr_col) = match card.kind {
                    CardKind::User => ((0.94, 0.97, 1.00), (0.65, 0.81, 0.96), (0.01, 0.41, 0.63)),
                    CardKind::Compact => ((0.99, 0.97, 0.91), (0.93, 0.82, 0.54), (0.62, 0.42, 0.04)),
                    _ => ((0.97, 0.98, 0.99), (0.85, 0.88, 0.92), (0.12, 0.16, 0.23)),
                };
                let pad_x = 12.0;
                let line_h = 13.5;
                let body_lines = wrap_text(&card.body, CONTENT_W - pad_x * 2.0, 9.5, ttf.as_ref());

                let mut li = 0;
                let mut first_chunk = true;
                while li < body_lines.len() || first_chunk {
                    let hdr_space = if first_chunk { 22.0 } else { 10.0 };
                    let avail = y - BOTTOM_Y - hdr_space - 10.0;
                    let max_lines = (avail / line_h).floor() as usize;
                    if max_lines == 0 {
                        pages.push(std::mem::take(&mut cur));
                        y = TOP_Y;
                        continue;
                    }
                    let take = max_lines.min(body_lines.len().saturating_sub(li));
                    let chunk = &body_lines[li..li + take];
                    let box_h = hdr_space + (chunk.len() as f32 * line_h) + 10.0;
                    let box_y = y - box_h;

                    cur.push_str(&format!(
                        "{:.3} {:.3} {:.3} rg {:.3} {:.3} {:.3} RG 0.8 w {:.1} {:.1} {:.1} {:.1} re B\n",
                        bg.0, bg.1, bg.2, border.0, border.1, border.2, MARGIN_X, box_y, CONTENT_W, box_h
                    ));
                    // Left accent bar
                    cur.push_str(&format!(
                        "{:.3} {:.3} {:.3} rg {:.1} {:.1} 3.0 {:.1} re f\n",
                        hdr_col.0, hdr_col.1, hdr_col.2, MARGIN_X, box_y, box_h
                    ));
                    let mut ty = y - 14.0;
                    if first_chunk {
                        draw_text(&mut cur, MARGIN_X + pad_x, ty, 8.8, hdr_col.0, hdr_col.1, hdr_col.2, &card.header, Some(CONTENT_W - pad_x * 2.0));
                        ty -= 15.0;
                    }
                    for line in chunk {
                        if !line.is_empty() {
                            draw_text(&mut cur, MARGIN_X + pad_x, ty, 9.5, 0.12, 0.16, 0.23, line, Some(CONTENT_W - pad_x * 2.0));
                        }
                        ty -= line_h;
                    }
                    y = box_y - 10.0;
                    li += take;
                    first_chunk = false;
                }
            }
        }
    }
    if !cur.is_empty() || pages.is_empty() {
        pages.push(cur);
    }

    // Add page footers
    let total_pages = pages.len();
    for (idx, p) in pages.iter_mut().enumerate() {
        let foot = format!("Decia  |  Page {} / {}", idx + 1, total_pages);
        p.push_str(&format!(
            "BT /F1 8 Tf 0.45 0.50 0.58 rg 1 0 0 1 {:.1} 22.0 Tm ",
            PAGE_W / 2.0 - 40.0
        ));
        if let Some(ref f) = ttf {
            p.push_str(&format!("{} Tj ET\n", f.encode_hex(&foot, &mut used_gids)));
        } else {
            p.push_str(&format!("({}) Tj ET\n", escape_pdf_ascii(&foot)));
        }
    }

    // Assemble PDF objects
    let mut out: Vec<u8> = Vec::with_capacity(64 * 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = vec![0]; // obj 0 unused

    let push_obj = |buf: &mut Vec<u8>, offs: &mut Vec<usize>, id: usize, body: &[u8]| {
        debug_assert_eq!(offs.len(), id);
        offs.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n", id).as_bytes());
        buf.extend_from_slice(body);
        buf.extend_from_slice(b"\nendobj\n");
    };

    // Reserve IDs:
    // 1: Catalog
    // 2: Pages
    // 3: Font (/F1)
    let page_count = pages.len();
    let mut next_id = 4usize;

    // If TTF is available: reserve font descriptor (4), fontfile2 (5), cidfont (6), tounicode (7)
    let font_extra_start = next_id;
    if use_ttf {
        next_id += 4;
    }
    let page_obj_start = next_id;
    let kids: Vec<String> = (0..page_count)
        .map(|i| format!("{} 0 R", page_obj_start + i * 2))
        .collect();

    push_obj(&mut out, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(
        &mut out,
        &mut offsets,
        2,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), page_count).as_bytes(),
    );

    if let Some(ref f) = ttf {
        let fd_id = font_extra_start;
        let ff_id = font_extra_start + 1;
        let cid_id = font_extra_start + 2;
        let tu_id = font_extra_start + 3;

        push_obj(
            &mut out,
            &mut offsets,
            3,
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /DeciaSans /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
                cid_id, tu_id
            )
            .as_bytes(),
        );
        push_obj(
            &mut out,
            &mut offsets,
            fd_id,
            format!(
                "<< /Type /FontDescriptor /FontName /DeciaSans /Flags 32 /FontBBox [-500 -250 1200 1000] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 /FontFile2 {} 0 R >>",
                ff_id
            )
            .as_bytes(),
        );
        let mut ff_body = format!("<< /Length {} /Length1 {} >>\nstream\n", f.data.len(), f.data.len()).into_bytes();
        ff_body.extend_from_slice(&f.data);
        ff_body.extend_from_slice(b"\nendstream");
        push_obj(&mut out, &mut offsets, ff_id, &ff_body);

        // /W array for used glyphs only
        let mut w_parts = Vec::with_capacity(used_gids.len());
        for &g in used_gids.keys() {
            let idx = (g as usize).min(f.advance_widths.len().saturating_sub(1));
            let aw = f.advance_widths.get(idx).copied().unwrap_or(f.units_per_em / 2);
            let w1000 = ((aw as f32 / f.units_per_em as f32) * 1000.0).round() as i32;
            w_parts.push(format!("{} [{}]", g, w1000));
        }
        push_obj(
            &mut out,
            &mut offsets,
            cid_id,
            format!(
                "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /DeciaSans /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 500 /W [{}] /CIDToGIDMap /Identity >>",
                fd_id,
                w_parts.join(" ")
            )
            .as_bytes(),
        );

        let mut cmap_str = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        let entries: Vec<(u16, u16)> = used_gids.iter().map(|(&g, &u)| (g, u)).collect();
        for chunk in entries.chunks(100) {
            cmap_str.push_str(&format!("{} beginbfchar\n", chunk.len()));
            for &(g, u) in chunk {
                cmap_str.push_str(&format!("<{:04X}> <{:04X}>\n", g, u));
            }
            cmap_str.push_str("endbfchar\n");
        }
        cmap_str.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
        let tu_body = format!("<< /Length {} >>\nstream\n{}\nendstream", cmap_str.len(), cmap_str);
        push_obj(&mut out, &mut offsets, tu_id, tu_body.as_bytes());
    } else {
        push_obj(&mut out, &mut offsets, 3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    }

    for (i, content) in pages.iter().enumerate() {
        let page_id = page_obj_start + i * 2;
        let cont_id = page_id + 1;
        push_obj(
            &mut out,
            &mut offsets,
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                PAGE_W, PAGE_H, cont_id
            )
            .as_bytes(),
        );
        let cont_body = format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        );
        push_obj(&mut out, &mut offsets, cont_id, cont_body.as_bytes());
    }

    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            offsets.len(),
            xref_pos
        )
        .as_bytes(),
    );
    out
}
