use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    Bullet,
    Number,
}

#[derive(Clone, Debug, Default)]
pub struct TextStyle {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub font: Option<String>,
    pub size_pt: Option<f32>,
    pub color: Option<String>,
    pub align: Option<String>,
    /// Optional Word Justify mode: "both"/"default", "low", "medium", "high"
    pub justify: Option<String>,
    /// None = auto-detect from text
    pub rtl: Option<bool>,
    pub heading: Option<u8>,
    pub list: Option<ListKind>,
}

impl TextStyle {
    pub fn merge_from(&mut self, other: &TextStyle) {
        if other.bold.is_some() { self.bold = other.bold; }
        if other.italic.is_some() { self.italic = other.italic; }
        if other.underline.is_some() { self.underline = other.underline; }
        if other.strike.is_some() { self.strike = other.strike; }
        if other.font.is_some() { self.font = other.font.clone(); }
        if other.size_pt.is_some() { self.size_pt = other.size_pt; }
        if other.color.is_some() { self.color = other.color.clone(); }
        if other.align.is_some() { self.align = other.align.clone(); }
        if other.justify.is_some() { self.justify = other.justify.clone(); }
        if other.rtl.is_some() { self.rtl = other.rtl; }
        if other.heading.is_some() { self.heading = other.heading; }
        if other.list.is_some() { self.list = other.list; }
    }
}

#[derive(Clone, Debug)]
pub struct Para {
    pub text: String,
    pub style: TextStyle,
    /// Preserved original XML when unmodified, so Word metadata/runs survive untouched.
    pub raw_xml: Option<String>,
}

impl Para {
    pub fn new(text: String, style: TextStyle) -> Self {
        Self { text, style, raw_xml: None }
    }

    pub fn is_heading(&self) -> Option<u8> {
        self.style.heading
    }

    pub fn to_xml(&self) -> String {
        if let Some(raw) = &self.raw_xml {
            return raw.clone();
        }
        render_paragraph_xml(&self.text, &self.style, None)
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    pub rows: Vec<Vec<String>>,
    pub raw_xml: Option<String>,
}

impl Table {
    pub fn plain_summary(&self) -> String {
        let r = self.rows.len();
        let c = self.rows.first().map(|x| x.len()).unwrap_or(0);
        let preview = self
            .rows
            .first()
            .map(|row| row.join(" | "))
            .unwrap_or_default();
        format!("[Table {}x{}] {}", r, c, clip_chars(&preview, 80))
    }

    pub fn word_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|r| r.iter())
            .map(|c| c.split_whitespace().count())
            .sum()
    }

    pub fn to_xml(&self) -> String {
        if let Some(raw) = &self.raw_xml {
            return raw.clone();
        }
        let mut out = String::from(
            "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders>\
             <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
             </w:tblBorders></w:tblPr>",
        );
        for (ri, row) in self.rows.iter().enumerate() {
            out.push_str("<w:tr>");
            for cell in row {
                let mut st = TextStyle::default();
                if ri == 0 {
                    st.bold = Some(true);
                }
                let p_xml = render_paragraph_xml(cell, &st, None);
                out.push_str("<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/></w:tcPr>");
                out.push_str(&p_xml);
                out.push_str("</w:tc>");
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
        out
    }
}

#[derive(Clone, Debug)]
pub enum Block {
    Paragraph(Para),
    Table(Table),
    PageBreak,
}

impl Block {
    pub fn plain_text(&self) -> String {
        match self {
            Block::Paragraph(p) => p.text.clone(),
            Block::Table(t) => t.plain_summary(),
            Block::PageBreak => "--- [Page Break] ---".to_string(),
        }
    }

    pub fn word_count(&self) -> usize {
        match self {
            Block::Paragraph(p) => p.text.split_whitespace().count(),
            Block::Table(t) => t.word_count(),
            Block::PageBreak => 0,
        }
    }

    pub fn to_xml(&self) -> String {
        match self {
            Block::Paragraph(p) => p.to_xml(),
            Block::Table(t) => t.to_xml(),
            Block::PageBreak => "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>".to_string(),
        }
    }
}

pub struct DocxDocument {
    pub path: Option<PathBuf>,
    pub entries: BTreeMap<String, Vec<u8>>,
    pub doc_open_tag: String,
    pub sect_pr: String,
    pub blocks: Vec<Block>,
    pub header_text: Option<String>,
    pub header_style: Option<TextStyle>,
    pub header_dirty: bool,
    pub footer_text: Option<String>,
    pub footer_style: Option<TextStyle>,
    pub footer_dirty: bool,
}

impl DocxDocument {
    pub fn new_blank(path: Option<PathBuf>) -> Self {
        let mut entries = BTreeMap::new();
        entries.insert("[Content_Types].xml".into(), DEFAULT_CONTENT_TYPES.as_bytes().to_vec());
        entries.insert("_rels/.rels".into(), DEFAULT_ROOT_RELS.as_bytes().to_vec());
        entries.insert(
            "word/_rels/document.xml.rels".into(),
            DEFAULT_DOC_RELS.as_bytes().to_vec(),
        );
        entries.insert("word/styles.xml".into(), DEFAULT_STYLES_XML.as_bytes().to_vec());
        entries.insert(
            "word/numbering.xml".into(),
            DEFAULT_NUMBERING_XML.as_bytes().to_vec(),
        );
        Self {
            path,
            entries,
            doc_open_tag: DEFAULT_DOC_OPEN_TAG.to_string(),
            sect_pr: DEFAULT_SECT_PR.to_string(),
            blocks: Vec::new(),
            header_text: None,
            header_style: None,
            header_dirty: false,
            footer_text: None,
            footer_style: None,
            footer_dirty: false,
        }
    }

    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path)
            .map_err(|e| format!("failed to read '{}': {}", path.display(), e))?;
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| format!("invalid .docx archive '{}': {}", path.display(), e))?;
        let mut entries = BTreeMap::new();
        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| format!("zip entry error: {}", e))?;
            if file.is_dir() {
                continue;
            }
            let name = file.name().map_err(|e| format!("zip entry name error: {}", e))?.to_string();
            let mut buf = Vec::new();
            file.read_to_end(&mut buf)
                .map_err(|e| format!("read entry '{}': {}", name, e))?;
            entries.insert(name, buf);
        }
        let doc_xml_bytes = entries
            .get("word/document.xml")
            .ok_or_else(|| "missing word/document.xml in .docx".to_string())?;
        let doc_xml = String::from_utf8_lossy(doc_xml_bytes).to_string();

        let (doc_open_tag, blocks, sect_pr) = parse_document_xml(&doc_xml)?;

        let header_text = entries
            .get("word/header1.xml")
            .map(|b| extract_all_w_t(&String::from_utf8_lossy(b)));
        let footer_text = entries
            .get("word/footer1.xml")
            .map(|b| extract_all_w_t(&String::from_utf8_lossy(b)));

        Ok(Self {
            path: Some(path.to_path_buf()),
            entries,
            doc_open_tag,
            sect_pr,
            blocks,
            header_text,
            header_style: None,
            header_dirty: false,
            footer_text,
            footer_style: None,
            footer_dirty: false,
        })
    }

    pub fn word_count(&self) -> usize {
        self.blocks.iter().map(|b| b.word_count()).sum()
    }

    pub fn para_count(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| matches!(b, Block::Paragraph(_)))
            .count()
    }

    pub fn table_count(&self) -> usize {
        self.blocks
            .iter()
            .filter(|b| matches!(b, Block::Table(_)))
            .count()
    }

    pub fn summary_line(&self) -> String {
        format!(
            "{} blocks ({} paras, {} tables, {} words)",
            self.blocks.len(),
            self.para_count(),
            self.table_count(),
            self.word_count()
        )
    }

    pub fn read_info(&self) -> String {
        let mut lines = Vec::new();
        let name = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "<unsaved>".into());
        lines.push(format!("File: {}", name));
        lines.push(format!("Stats: {}", self.summary_line()));
        if let Some(h) = &self.header_text {
            if !h.trim().is_empty() {
                lines.push(format!("Header: {}", clip_chars(h.trim(), 100)));
            }
        }
        if let Some(f) = &self.footer_text {
            if !f.trim().is_empty() {
                lines.push(format!("Footer: {}", clip_chars(f.trim(), 100)));
            }
        }
        let headings: Vec<String> = self
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b {
                Block::Paragraph(p) => p
                    .is_heading()
                    .map(|lvl| format!("  [{}] H{}: {}", i, lvl, clip_chars(&p.text, 80))),
                _ => None,
            })
            .take(20)
            .collect();
        if !headings.is_empty() {
            lines.push("Outline:".into());
            lines.extend(headings);
        }
        if !self.blocks.is_empty() {
            lines.push("Preview:".into());
            for (i, b) in self.blocks.iter().enumerate().take(3) {
                lines.push(format!("  [{}] {}", i, clip_chars(&b.plain_text(), 100)));
            }
        }
        lines.join("\n")
    }

    pub fn read_outline(&self) -> String {
        let headings: Vec<String> = self
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| match b {
                Block::Paragraph(p) => p
                    .is_heading()
                    .map(|lvl| format!("[{}] H{}: {}", i, lvl, clip_chars(&p.text, 100))),
                _ => None,
            })
            .collect();
        if headings.is_empty() {
            "No headings found.".into()
        } else {
            headings.join("\n")
        }
    }

    pub fn read_range(&self, start: usize, count: usize, max_chars: usize) -> String {
        let total = self.blocks.len();
        if total == 0 {
            return "Document is empty (0 blocks).".into();
        }
        let s = start.min(total);
        let c = count.clamp(1, 40);
        let mc = max_chars.clamp(40, 600);
        let end = (s + c).min(total);
        let mut lines = vec![format!("Blocks {}..{} of {}:", s, end, total)];
        for (i, b) in self.blocks.iter().enumerate().skip(s).take(end - s) {
            let tag = match b {
                Block::Paragraph(p) => {
                    if let Some(h) = p.is_heading() {
                        format!("H{}", h)
                    } else if p.style.list.is_some() {
                        "LI".to_string()
                    } else {
                        "P".to_string()
                    }
                }
                Block::Table(_) => "TBL".to_string(),
                Block::PageBreak => "BR".to_string(),
            };
            lines.push(format!("[{}] ({}) {}", i, tag, clip_chars(&b.plain_text(), mc)));
        }
        if end < total {
            lines.push(format!("... ({} more blocks; pass start={})", total - end, end));
        }
        lines.join("\n")
    }

    pub fn search(&self, query: &str, max_hits: usize) -> String {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return "Empty search query.".into();
        }
        let limit = max_hits.clamp(1, 20);
        let mut hits = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let txt = b.plain_text();
            if txt.to_lowercase().contains(&q) {
                hits.push(format!("[{}] {}", i, clip_chars(&txt, 140)));
                if hits.len() >= limit {
                    break;
                }
            }
        }
        if hits.is_empty() {
            format!("No matches for '{}'.", query)
        } else {
            hits.join("\n")
        }
    }

    pub fn set_header(&mut self, text: String, style: TextStyle) {
        self.header_text = Some(text);
        self.header_style = Some(style);
        self.header_dirty = true;
    }

    pub fn set_footer(&mut self, text: String, style: TextStyle) {
        self.footer_text = Some(text);
        self.footer_style = Some(style);
        self.footer_dirty = true;
    }

    pub fn to_html(&self) -> String {
        let mut out = String::from(
            "<!doctype html><html><head><meta charset=\"utf-8\"><style>\
             body{font-family:'Vazirmatn','Inter',system-ui,sans-serif;max-width:780px;margin:2rem auto;padding:0 1.2rem;line-height:1.65}\
             table{border-collapse:collapse;width:100%;margin:1rem 0}\
             td,th{border:1px solid #cbd5e1;padding:.45rem .65rem}\
             </style></head><body>\n",
        );
        if let Some(h) = &self.header_text {
            if !h.trim().is_empty() {
                let dir = if has_rtl_chars(h) { "rtl" } else { "ltr" };
                out.push_str(&format!(
                    "<header dir=\"{}\" style=\"text-align:center;color:#64748b;font-size:.85rem;margin-bottom:1.5rem\">{}</header>\n",
                    dir,
                    xml_escape(h)
                ));
            }
        }
        for b in &self.blocks {
            match b {
                Block::Paragraph(p) => {
                    let is_rtl = p.style.rtl.unwrap_or_else(|| has_rtl_chars(&p.text));
                    let dir = if is_rtl { "rtl" } else { "ltr" };
                    let mut css = Vec::new();
                    if let Some(j) = &p.style.justify {
                        let _ = j;
                        css.push("text-align:justify".into());
                    } else if let Some(a) = &p.style.align {
                        if !a.eq_ignore_ascii_case("auto") {
                            css.push(format!("text-align:{}", if a == "both" { "justify" } else { a }));
                        }
                    }
                    if let Some(f) = &p.style.font {
                        css.push(format!("font-family:'{}',sans-serif", f));
                    }
                    if let Some(sz) = p.style.size_pt {
                        css.push(format!("font-size:{}pt", sz));
                    }
                    if let Some(c) = &p.style.color {
                        css.push(format!("color:#{}", c.trim_start_matches('#')));
                    }
                    if p.style.bold == Some(true) { css.push("font-weight:bold".into()); }
                    if p.style.italic == Some(true) { css.push("font-style:italic".into()); }
                    let mut deco = Vec::new();
                    if p.style.underline == Some(true) { deco.push("underline"); }
                    if p.style.strike == Some(true) { deco.push("line-through"); }
                    if !deco.is_empty() { css.push(format!("text-decoration:{}", deco.join(" "))); }
                    let style_attr = if css.is_empty() {
                        String::new()
                    } else {
                        format!(" style=\"{}\"", css.join(";"))
                    };
                    let tag = if let Some(h) = p.is_heading() {
                        format!("h{}", h.clamp(1, 6))
                    } else if p.style.list.is_some() {
                        "li".to_string()
                    } else {
                        "p".to_string()
                    };
                    out.push_str(&format!("<{} dir=\"{}\"{}>{}</{}>\n", tag, dir, style_attr, xml_escape(&p.text), tag));
                }
                Block::Table(t) => {
                    out.push_str("<table>\n");
                    for (ri, row) in t.rows.iter().enumerate() {
                        out.push_str("<tr>");
                        let ctag = if ri == 0 { "th" } else { "td" };
                        for c in row {
                            out.push_str(&format!("<{}>{}</{}>", ctag, xml_escape(c), ctag));
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</table>\n");
                }
                Block::PageBreak => out.push_str("<hr style=\"page-break-after:always\">\n"),
            }
        }
        if let Some(f) = &self.footer_text {
            if !f.trim().is_empty() {
                let dir = if has_rtl_chars(f) { "rtl" } else { "ltr" };
                out.push_str(&format!(
                    "<footer dir=\"{}\" style=\"text-align:center;color:#64748b;font-size:.82rem;margin-top:1.5rem\">{}</footer>\n",
                    dir,
                    xml_escape(f)
                ));
            }
        }
        out.push_str("</body></html>");
        out
    }

    pub fn save_to_path(&mut self, target: Option<&Path>) -> Result<PathBuf, String> {
        let dest = target
            .map(PathBuf::from)
            .or_else(|| self.path.clone())
            .ok_or_else(|| "no save path specified".to_string())?;

        // Ensure numbering.xml exists if any list item is present
        let needs_num = self.blocks.iter().any(|b| match b {
            Block::Paragraph(p) => p.style.list.is_some(),
            _ => false,
        });
        if needs_num && !self.entries.contains_key("word/numbering.xml") {
            self.entries.insert(
                "word/numbering.xml".into(),
                DEFAULT_NUMBERING_XML.as_bytes().to_vec(),
            );
            self.ensure_content_type(
                "/word/numbering.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml",
            );
            self.ensure_doc_rel(
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering",
                "numbering.xml",
            );
        }

        // Update header/footer if modified
        if self.header_dirty {
            let txt = self.header_text.clone().unwrap_or_default();
            let mut st = self.header_style.clone().unwrap_or_default();
            if st.align.is_none() {
                st.align = Some("center".into());
            }
            let hdr_xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                 <w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{}</w:hdr>",
                render_paragraph_xml(&txt, &st, Some("Header"))
            );
            self.entries.insert("word/header1.xml".into(), hdr_xml.into_bytes());
            self.ensure_content_type(
                "/word/header1.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml",
            );
            let rid = self.ensure_doc_rel(
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header",
                "header1.xml",
            );
            if !self.sect_pr.contains("w:headerReference") {
                let tag = format!("<w:headerReference w:type=\"default\" r:id=\"{}\"/>", rid);
                if let Some(pos) = self.sect_pr.find('>') {
                    self.sect_pr.insert_str(pos + 1, &tag);
                }
            }
            self.header_dirty = false;
        }

        if self.footer_dirty {
            let txt = self.footer_text.clone().unwrap_or_default();
            let mut st = self.footer_style.clone().unwrap_or_default();
            if st.align.is_none() {
                st.align = Some("center".into());
            }
            let ftr_xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
                 <w:ftr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{}</w:ftr>",
                render_paragraph_xml(&txt, &st, Some("Footer"))
            );
            self.entries.insert("word/footer1.xml".into(), ftr_xml.into_bytes());
            self.ensure_content_type(
                "/word/footer1.xml",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml",
            );
            let rid = self.ensure_doc_rel(
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer",
                "footer1.xml",
            );
            if !self.sect_pr.contains("w:footerReference") {
                let tag = format!("<w:footerReference w:type=\"default\" r:id=\"{}\"/>", rid);
                if let Some(pos) = self.sect_pr.find('>') {
                    self.sect_pr.insert_str(pos + 1, &tag);
                }
            }
            self.footer_dirty = false;
        }

        // Rebuild word/document.xml
        let mut doc_xml = String::with_capacity(4096);
        doc_xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
        doc_xml.push_str(&self.doc_open_tag);
        doc_xml.push_str("<w:body>");
        for b in &self.blocks {
            doc_xml.push_str(&b.to_xml());
        }
        doc_xml.push_str(&self.sect_pr);
        doc_xml.push_str("</w:body></w:document>");
        self.entries
            .insert("word/document.xml".into(), doc_xml.into_bytes());

        // Atomic write via temp file in same directory
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create dir '{}': {}", parent.display(), e))?;
            }
        }
        let tmp_path = dest.with_extension("docx.decia_tmp");
        {
            let file = File::create(&tmp_path)
                .map_err(|e| format!("create temp '{}': {}", tmp_path.display(), e))?;
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            for (name, data) in &self.entries {
                zip.start_file(name, opts)
                    .map_err(|e| format!("zip start '{}': {}", name, e))?;
                zip.write_all(data)
                    .map_err(|e| format!("zip write '{}': {}", name, e))?;
            }
            zip.finish().map_err(|e| format!("zip finish: {}", e))?;
        }
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        fs::rename(&tmp_path, &dest)
            .map_err(|e| format!("commit save '{}': {}", dest.display(), e))?;
        self.path = Some(dest.clone());
        Ok(dest)
    }

    /// Headless PDF export next to the saved `.docx` (or at `pdf_path`).
    /// Prefers LibreOffice if installed (exact Word fidelity), else falls back to
    /// headless Edge/Chrome printing `self.to_html()` (supports Persian RTL & fonts).
    pub fn export_pdf(&self, pdf_path: &Path, saved_docx: Option<&Path>) -> Result<PathBuf, String> {
        if let Some(parent) = pdf_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("create pdf dir '{}': {}", parent.display(), e))?;
            }
        }

        // 1. Try LibreOffice headless conversion on the actual .docx
        if let Some(docx_p) = saved_docx.or(self.path.as_deref()) {
            let out_dir = pdf_path.parent().unwrap_or_else(|| Path::new("."));
            let lo_bins: &[&str] = if cfg!(windows) {
                &[
                    "soffice",
                    r"C:\Program Files\LibreOffice\program\soffice.exe",
                    r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
                ]
            } else {
                &["soffice", "libreoffice", "/Applications/LibreOffice.app/Contents/MacOS/soffice"]
            };
            for bin in lo_bins {
                let status = std::process::Command::new(bin)
                    .args(["--headless", "--convert-to", "pdf", "--outdir"])
                    .arg(out_dir)
                    .arg(docx_p)
                    .status();
                if let Ok(st) = status {
                    if st.success() {
                        let expected = out_dir.join(
                            docx_p
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string()
                                + ".pdf",
                        );
                        if expected.exists() {
                            if expected != pdf_path {
                                let _ = fs::rename(&expected, pdf_path);
                            }
                            if pdf_path.exists() {
                                return Ok(pdf_path.to_path_buf());
                            }
                        }
                    }
                }
            }
        }

        // 2. On Windows, try Microsoft Word COM headlessly (exact Word fidelity: RTL, Kashida, fonts)
        #[cfg(windows)]
        if let Some(docx_p) = saved_docx.or(self.path.as_deref()) {
            use std::os::windows::process::CommandExt;
            let esc_ps = |p: &Path| p.to_string_lossy().replace('\'', "''");
            let ps = format!(
                "$ErrorActionPreference='Stop'; $w=$null; $d=$null; \
                 try {{ \
                   $w=New-Object -ComObject Word.Application; \
                   $w.Visible=$false; $w.DisplayAlerts=0; \
                   $d=$w.Documents.Open('{}', $false, $true); \
                   $d.ExportAsFixedFormat('{}', 17); \
                 }} finally {{ \
                   if($d){{$d.Close($false)|Out-Null}}; \
                   if($w){{$w.Quit()|Out-Null}}; \
                 }}",
                esc_ps(docx_p),
                esc_ps(pdf_path)
            );
            let mut cmd = std::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &ps])
                .creation_flags(0x08000000);
            if let Ok(out) = cmd.output() {
                if out.status.success() && pdf_path.exists() {
                    return Ok(pdf_path.to_path_buf());
                }
            }
        }

        // 3. Fallback: headless Edge/Chrome rendering self.to_html() -> PDF
        let tmp_html = std::env::temp_dir().join(format!(
            "decia_writer_pdf_{}.html",
            crate::sessions::now_ms()
        ));
        fs::write(&tmp_html, self.to_html())
            .map_err(|e| format!("write temp html for pdf: {}", e))?;
        let html_url = format!(
            "file:///{}",
            tmp_html.to_string_lossy().replace('\\', "/").trim_start_matches('/')
        );

        let browser_bins: &[&str] = if cfg!(windows) {
            &[
                "msedge",
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            ]
        } else if cfg!(target_os = "macos") {
            &[
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
            ]
        } else {
            &["google-chrome", "chromium", "chromium-browser", "microsoft-edge"]
        };

        let mut last_err = String::from("no LibreOffice, Edge, or Chrome found for PDF export");
        let tmp_profile = std::env::temp_dir().join(format!(
            "decia_writer_pdf_profile_{}",
            crate::sessions::now_ms()
        ));
        let _ = fs::create_dir_all(&tmp_profile);
        for bin in browser_bins {
            let mut cmd = std::process::Command::new(bin);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            cmd.args([
                "--headless",
                "--disable-gpu",
                "--no-sandbox",
                "--disable-extensions",
                "--no-first-run",
                "--no-pdf-header-footer",
            ])
            .arg(format!("--user-data-dir={}", tmp_profile.display()))
            .arg(format!("--print-to-pdf={}", pdf_path.display()))
            .arg(&html_url);
            match cmd.status() {
                Ok(st) if st.success() && pdf_path.exists() => {
                    let _ = fs::remove_file(&tmp_html);
                    let _ = fs::remove_dir_all(&tmp_profile);
                    return Ok(pdf_path.to_path_buf());
                }
                Ok(st) => last_err = format!("{} exited with {} (pdf not created)", bin, st),
                Err(_) => {}
            }
        }
        let _ = fs::remove_file(&tmp_html);
        let _ = fs::remove_dir_all(&tmp_profile);
        Err(format!("PDF export failed: {}", last_err))
    }

    fn ensure_content_type(&mut self, part_name: &str, content_type: &str) {
        let key = "[Content_Types].xml";
        let mut xml = self
            .entries
            .get(key)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_else(|| DEFAULT_CONTENT_TYPES.to_string());
        if !xml.contains(part_name) {
            let override_tag = format!(
                "<Override PartName=\"{}\" ContentType=\"{}\"/>",
                part_name, content_type
            );
            if let Some(idx) = xml.rfind("</Types>") {
                xml.insert_str(idx, &override_tag);
            }
            self.entries.insert(key.into(), xml.into_bytes());
        }
    }

    fn ensure_doc_rel(&mut self, rel_type: &str, target: &str) -> String {
        let key = "word/_rels/document.xml.rels";
        let mut xml = self
            .entries
            .get(key)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_else(|| DEFAULT_DOC_RELS.to_string());
        // If target already registered, find its Id
        let needle = format!("Target=\"{}\"", target);
        if let Some(tpos) = xml.find(&needle) {
            if let Some(rstart) = xml[..tpos].rfind("<Relationship") {
                if let Some(id_attr) = extract_attr(&xml[rstart..tpos + needle.len()], "Id") {
                    return id_attr;
                }
            }
        }
        // Pick next unused rIdN
        let mut n = 1usize;
        while xml.contains(&format!("Id=\"rId{}\"", n)) {
            n += 1;
        }
        let rid = format!("rId{}", n);
        let tag = format!(
            "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>",
            rid, rel_type, target
        );
        if let Some(idx) = xml.rfind("</Relationships>") {
            xml.insert_str(idx, &tag);
        }
        self.entries.insert(key.into(), xml.into_bytes());
        rid
    }
}

pub fn render_paragraph_xml(text: &str, st: &TextStyle, force_pstyle: Option<&str>) -> String {
    let is_rtl = st.rtl.unwrap_or_else(|| has_rtl_chars(text));
    let mut ppr = String::new();
    if let Some(ps) = force_pstyle {
        ppr.push_str(&format!("<w:pStyle w:val=\"{}\"/>", xml_escape(ps)));
    } else if let Some(h) = st.heading {
        ppr.push_str(&format!("<w:pStyle w:val=\"Heading{}\"/>", h.clamp(1, 6)));
    } else if st.list.is_some() {
        ppr.push_str("<w:pStyle w:val=\"ListParagraph\"/>");
        let num_id = match st.list {
            Some(ListKind::Number) => "2",
            _ => "1",
        };
        ppr.push_str(&format!(
            "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{}\"/></w:numPr>",
            num_id
        ));
    }
    if is_rtl {
        ppr.push_str("<w:bidi/>");
    }
    if let Some(j) = &st.justify {
        let jc = match j.to_ascii_lowercase().as_str() {
            "low" | "lowkashida" => "lowKashida",
            "medium" | "med" | "mediumkashida" => "mediumKashida",
            "high" | "highkashida" => "highKashida",
            _ => "both",
        };
        ppr.push_str(&format!("<w:jc w:val=\"{}\"/>", jc));
    } else if let Some(a) = &st.align {
        match a.to_ascii_lowercase().as_str() {
            "center" => ppr.push_str("<w:jc w:val=\"center\"/>"),
            "both" | "justify" => ppr.push_str("<w:jc w:val=\"both\"/>"),
            "right" => {
                // In Word OOXML, <w:bidi/> already aligns paragraphs to the right edge;
                // writing <w:jc w:val="right"/> WITH <w:bidi/> flips it to LEFT in Word!
                if !is_rtl {
                    ppr.push_str("<w:jc w:val=\"right\"/>");
                }
            }
            "left" => {
                if is_rtl {
                    ppr.push_str("<w:jc w:val=\"end\"/>");
                } else {
                    ppr.push_str("<w:jc w:val=\"left\"/>");
                }
            }
            // "auto" or unknown: omit <w:jc> so Word aligns RTL->right, LTR->left automatically.
            _ => {}
        }
    }

    let mut rpr = String::new();
    if let Some(f) = &st.font {
        let fe = xml_escape(f);
        rpr.push_str(&format!(
            "<w:rFonts w:ascii=\"{}\" w:hAnsi=\"{}\" w:cs=\"{}\"/>",
            fe, fe, fe
        ));
    }
    if st.bold == Some(true) {
        rpr.push_str("<w:b/><w:bCs/>");
    }
    if st.italic == Some(true) {
        rpr.push_str("<w:i/><w:iCs/>");
    }
    if st.underline == Some(true) {
        rpr.push_str("<w:u w:val=\"single\"/>");
    }
    if st.strike == Some(true) {
        rpr.push_str("<w:strike/>");
    }
    if let Some(c) = &st.color {
        let hex = c.trim().trim_start_matches('#').to_ascii_uppercase();
        if hex.len() == 6 && hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
            rpr.push_str(&format!("<w:color w:val=\"{}\"/>", hex));
        }
    }
    if let Some(sz_pt) = st.size_pt {
        let half_pts = (sz_pt.clamp(4.0, 200.0) * 2.0).round() as u32;
        rpr.push_str(&format!("<w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/>", half_pts, half_pts));
    }
    if is_rtl {
        rpr.push_str("<w:rtl/><w:lang w:bidi=\"fa-IR\"/>");
    }

    let ppr_xml = if ppr.is_empty() {
        String::new()
    } else {
        format!("<w:pPr>{}</w:pPr>", ppr)
    };
    let rpr_xml = if rpr.is_empty() {
        String::new()
    } else {
        format!("<w:rPr>{}</w:rPr>", rpr)
    };
    let space_attr = if text.starts_with(' ') || text.ends_with(' ') || text.contains("  ") {
        " xml:space=\"preserve\""
    } else {
        ""
    };
    let run_xml = if text.is_empty() {
        String::new()
    } else {
        format!("<w:r>{}<w:t{}>{}</w:t></w:r>", rpr_xml, space_attr, xml_escape(text))
    };
    format!("<w:p>{}{}</w:p>", ppr_xml, run_xml)
}

fn parse_document_xml(xml: &str) -> Result<(String, Vec<Block>, String), String> {
    let doc_start = xml
        .find("<w:document")
        .ok_or_else(|| "missing <w:document> element".to_string())?;
    let doc_tag_end = xml[doc_start..]
        .find('>')
        .map(|i| doc_start + i + 1)
        .ok_or_else(|| "unclosed <w:document> tag".to_string())?;
    let mut doc_open_tag = xml[doc_start..doc_tag_end].to_string();
    if !doc_open_tag.contains("xmlns:r=") {
        doc_open_tag.pop();
        doc_open_tag.push_str(" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">");
    }

    let body_start = xml
        .find("<w:body>")
        .or_else(|| xml.find("<w:body "))
        .ok_or_else(|| "missing <w:body>".to_string())?;
    let body_inner_start = xml[body_start..]
        .find('>')
        .map(|i| body_start + i + 1)
        .ok_or_else(|| "unclosed <w:body>".to_string())?;
    let body_end = xml
        .rfind("</w:body>")
        .ok_or_else(|| "missing </w:body>".to_string())?;
    let body = &xml[body_inner_start..body_end];

    let mut blocks = Vec::new();
    let mut sect_pr = DEFAULT_SECT_PR.to_string();
    let mut pos = 0usize;

    while pos < body.len() {
        let rest = &body[pos..];
        let next_lt = match rest.find('<') {
            Some(i) => pos + i,
            None => break,
        };
        let slice = &body[next_lt..];
        if slice.starts_with("<w:p>") || slice.starts_with("<w:p ") || slice.starts_with("<w:p/>") {
            let (elem, next_pos) = read_balanced_element(body, next_lt, "w:p")?;
            let text = extract_all_w_t(elem);
            let style = parse_para_style(elem);
            blocks.push(Block::Paragraph(Para {
                text,
                style,
                raw_xml: Some(elem.to_string()),
            }));
            pos = next_pos;
        } else if slice.starts_with("<w:tbl>") || slice.starts_with("<w:tbl ") {
            let (elem, next_pos) = read_balanced_element(body, next_lt, "w:tbl")?;
            let rows = parse_table_rows(elem);
            blocks.push(Block::Table(Table {
                rows,
                raw_xml: Some(elem.to_string()),
            }));
            pos = next_pos;
        } else if slice.starts_with("<w:sectPr") {
            let (elem, next_pos) = read_balanced_element(body, next_lt, "w:sectPr")?;
            sect_pr = elem.to_string();
            pos = next_pos;
        } else {
            // Skip unknown tag
            match slice.find('>') {
                Some(gt) => pos = next_lt + gt + 1,
                None => break,
            }
        }
    }

    Ok((doc_open_tag, blocks, sect_pr))
}

fn read_balanced_element<'a>(src: &'a str, start: usize, tag: &str) -> Result<(&'a str, usize), String> {
    let open_prefix = format!("<{}", tag);
    let close_tag = format!("</{}>", tag);
    // Check self-closing first
    let first_gt = src[start..]
        .find('>')
        .map(|i| start + i)
        .ok_or_else(|| format!("unclosed <{}>", tag))?;
    if src[..=first_gt].ends_with("/>") {
        return Ok((&src[start..=first_gt], first_gt + 1));
    }

    let mut depth = 1usize;
    let mut cur = first_gt + 1;
    while cur < src.len() {
        let next_open = src[cur..].find(&open_prefix).map(|i| cur + i);
        let next_close = src[cur..].find(&close_tag).map(|i| cur + i);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                // Verify tag boundary
                let after = src[o + open_prefix.len()..].chars().next().unwrap_or(' ');
                if matches!(after, '>' | ' ' | '/' | '\t' | '\n' | '\r') {
                    let gt = src[o..].find('>').map(|i| o + i).unwrap_or(src.len() - 1);
                    if !src[..=gt].ends_with("/>") {
                        depth += 1;
                    }
                    cur = gt + 1;
                } else {
                    cur = o + open_prefix.len();
                }
            }
            (_, Some(c)) => {
                depth -= 1;
                let end = c + close_tag.len();
                if depth == 0 {
                    return Ok((&src[start..end], end));
                }
                cur = end;
            }
            _ => return Err(format!("missing </{}>", tag)),
        }
    }
    Err(format!("unterminated <{}>", tag))
}

fn parse_para_style(p_xml: &str) -> TextStyle {
    let mut st = TextStyle::default();
    if let Some(ppr_start) = p_xml.find("<w:pPr") {
        if let Ok((ppr, _)) = read_balanced_element(p_xml, ppr_start, "w:pPr") {
            if ppr.contains("<w:bidi") {
                st.rtl = Some(true);
            }
            if let Some(ps) = find_attr_in_tag(ppr, "w:pStyle", "w:val") {
                let lower = ps.to_ascii_lowercase();
                if let Some(num) = lower.strip_prefix("heading") {
                    if let Ok(h) = num.trim().parse::<u8>() {
                        st.heading = Some(h.clamp(1, 6));
                    }
                } else if lower == "listparagraph" {
                    st.list = Some(ListKind::Bullet);
                }
            }
            if let Some(jc) = find_attr_in_tag(ppr, "w:jc", "w:val") {
                match jc.to_ascii_lowercase().as_str() {
                    "both" => st.justify = Some("default".into()),
                    "lowkashida" => st.justify = Some("low".into()),
                    "mediumkashida" => st.justify = Some("medium".into()),
                    "highkashida" => st.justify = Some("high".into()),
                    _ => st.align = Some(jc),
                }
            }
        }
    }
    if p_xml.contains("<w:b/>") || p_xml.contains("<w:b ") {
        st.bold = Some(true);
    }
    if p_xml.contains("<w:i/>") || p_xml.contains("<w:i ") {
        st.italic = Some(true);
    }
    if p_xml.contains("<w:u ") {
        st.underline = Some(true);
    }
    if p_xml.contains("<w:strike") {
        st.strike = Some(true);
    }
    if let Some(sz) = find_attr_in_tag(p_xml, "w:sz", "w:val") {
        if let Ok(hp) = sz.parse::<f32>() {
            st.size_pt = Some(hp / 2.0);
        }
    }
    if let Some(f) = find_attr_in_tag(p_xml, "w:rFonts", "w:cs")
        .or_else(|| find_attr_in_tag(p_xml, "w:rFonts", "w:ascii"))
    {
        st.font = Some(f);
    }
    if let Some(col) = find_attr_in_tag(p_xml, "w:color", "w:val") {
        if col != "auto" {
            st.color = Some(col);
        }
    }
    st
}

fn parse_table_rows(tbl_xml: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut pos = 0usize;
    while let Some(i) = tbl_xml[pos..].find("<w:tr") {
        let tr_start = pos + i;
        let after = tbl_xml[tr_start + 5..].chars().next().unwrap_or(' ');
        if !matches!(after, '>' | ' ') {
            pos = tr_start + 5;
            continue;
        }
        let (tr, next_pos) = match read_balanced_element(tbl_xml, tr_start, "w:tr") {
            Ok(v) => v,
            Err(_) => break,
        };
        let mut cells = Vec::new();
        let mut cpos = 0usize;
        while let Some(ci) = tr[cpos..].find("<w:tc") {
            let tc_start = cpos + ci;
            let ca = tr[tc_start + 5..].chars().next().unwrap_or(' ');
            if !matches!(ca, '>' | ' ') {
                cpos = tc_start + 5;
                continue;
            }
            if let Ok((tc, cnext)) = read_balanced_element(tr, tc_start, "w:tc") {
                cells.push(extract_all_w_t(tc).trim().to_string());
                cpos = cnext;
            } else {
                break;
            }
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        pos = next_pos;
    }
    rows
}

pub fn extract_all_w_t(xml: &str) -> String {
    let mut out = String::new();
    let mut pos = 0usize;
    while let Some(i) = xml[pos..].find("<w:t") {
        let start = pos + i;
        let after = xml[start + 4..].chars().next().unwrap_or(' ');
        if after == '>' || after == ' ' {
            if let Some(gt) = xml[start..].find('>') {
                let open_end = start + gt + 1;
                if xml[start..open_end].ends_with("/>") {
                    pos = open_end;
                    continue;
                }
                if let Some(close) = xml[open_end..].find("</w:t>") {
                    let raw = &xml[open_end..open_end + close];
                    out.push_str(&xml_unescape(raw));
                    pos = open_end + close + 6;
                    continue;
                }
            }
        } else if xml[start..].starts_with("<w:tab") {
            out.push('\t');
            pos = start + 6;
            continue;
        }
        pos = start + 4;
    }
    out
}

pub fn parse_html_blocks(html: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut pos = 0usize;
    let bytes = html.as_bytes();
    while pos < bytes.len() {
        let Some(lt_rel) = html[pos..].find('<') else {
            let tail = xml_unescape(html[pos..].trim());
            if !tail.is_empty() {
                blocks.push(Block::Paragraph(Para::new(tail, TextStyle::default())));
            }
            break;
        };
        let lt = pos + lt_rel;
        if lt > pos {
            let lead = xml_unescape(html[pos..lt].trim());
            if !lead.is_empty() {
                blocks.push(Block::Paragraph(Para::new(lead, TextStyle::default())));
            }
        }
        let Some(gt_rel) = html[lt..].find('>') else { break };
        let gt = lt + gt_rel;
        let raw_tag = html[lt + 1..gt].trim();
        let lower_tag = raw_tag.to_ascii_lowercase();
        if lower_tag.starts_with("!--") {
            if let Some(end) = html[lt..].find("-->") {
                pos = lt + end + 3;
            } else {
                break;
            }
            continue;
        }
        if lower_tag.starts_with('/') {
            pos = gt + 1;
            continue;
        }
        let tag_name = lower_tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if tag_name == "hr" {
            blocks.push(Block::PageBreak);
            pos = gt + 1;
            continue;
        }
        if tag_name == "br" {
            blocks.push(Block::Paragraph(Para::new(String::new(), TextStyle::default())));
            pos = gt + 1;
            continue;
        }
        if tag_name == "ul" || tag_name == "ol" {
            let list_kind = if tag_name == "ol" { ListKind::Number } else { ListKind::Bullet };
            let close = format!("</{}>", tag_name);
            let inner_end = find_case_insensitive(&html[gt + 1..], &close)
                .map(|i| gt + 1 + i)
                .unwrap_or(html.len());
            let inner = &html[gt + 1..inner_end];
            let mut lpos = 0usize;
            while let Some(li_i) = find_case_insensitive(&inner[lpos..], "<li") {
                let ls = lpos + li_i;
                let Some(lgt) = inner[ls..].find('>') else { break };
                let li_tag = &inner[ls..ls + lgt + 1];
                let li_content_start = ls + lgt + 1;
                let li_end = find_case_insensitive(&inner[li_content_start..], "</li>")
                    .map(|i| li_content_start + i)
                    .unwrap_or(inner.len());
                let mut st = parse_html_attrs_style(li_tag);
                st.list = Some(list_kind);
                let txt = strip_html_tags(&inner[li_content_start..li_end]).trim().to_string();
                blocks.push(Block::Paragraph(Para::new(txt, st)));
                lpos = (li_end + 5).min(inner.len());
            }
            pos = (inner_end + close.len()).min(html.len());
            continue;
        }
        if tag_name == "table" {
            let close = "</table>";
            let inner_end = find_case_insensitive(&html[gt + 1..], close)
                .map(|i| gt + 1 + i)
                .unwrap_or(html.len());
            let inner = &html[gt + 1..inner_end];
            let mut rows = Vec::new();
            let mut rpos = 0usize;
            while let Some(ri) = find_case_insensitive(&inner[rpos..], "<tr") {
                let rs = rpos + ri;
                let Some(rgt) = inner[rs..].find('>') else { break };
                let rc_start = rs + rgt + 1;
                let rc_end = find_case_insensitive(&inner[rc_start..], "</tr>")
                    .map(|i| rc_start + i)
                    .unwrap_or(inner.len());
                let r_inner = &inner[rc_start..rc_end];
                let mut row = Vec::new();
                let mut cpos = 0usize;
                while cpos < r_inner.len() {
                    let td_pos = find_case_insensitive(&r_inner[cpos..], "<td");
                    let th_pos = find_case_insensitive(&r_inner[cpos..], "<th");
                    let next_cell = match (td_pos, th_pos) {
                        (Some(a), Some(b)) => Some((a.min(b), if a <= b { "</td>" } else { "</th>" })),
                        (Some(a), None) => Some((a, "</td>")),
                        (None, Some(b)) => Some((b, "</th>")),
                        (None, None) => None,
                    };
                    let Some((ci, cclose)) = next_cell else { break };
                    let cs = cpos + ci;
                    let Some(cgt) = r_inner[cs..].find('>') else { break };
                    let cc_start = cs + cgt + 1;
                    let cc_end = find_case_insensitive(&r_inner[cc_start..], cclose)
                        .map(|i| cc_start + i)
                        .unwrap_or(r_inner.len());
                    row.push(strip_html_tags(&r_inner[cc_start..cc_end]).trim().to_string());
                    cpos = (cc_end + cclose.len()).min(r_inner.len());
                }
                if !row.is_empty() {
                    rows.push(row);
                }
                rpos = (rc_end + 5).min(inner.len());
            }
            if !rows.is_empty() {
                blocks.push(Block::Table(Table { rows, raw_xml: None }));
            }
            pos = (inner_end + close.len()).min(html.len());
            continue;
        }
        if matches!(tag_name, "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li") {
            let close = format!("</{}>", tag_name);
            let inner_end = find_case_insensitive(&html[gt + 1..], &close)
                .map(|i| gt + 1 + i)
                .unwrap_or(html.len());
            let inner = &html[gt + 1..inner_end];
            let mut st = parse_html_attrs_style(raw_tag);
            if let Some(h) = tag_name.strip_prefix('h') {
                if let Ok(lvl) = h.parse::<u8>() {
                    st.heading = Some(lvl.clamp(1, 6));
                    if st.bold.is_none() { st.bold = Some(true); }
                }
            }
            let lower_in = inner.to_ascii_lowercase();
            if lower_in.contains("<strong") || lower_in.contains("<b>") { st.bold = Some(true); }
            if lower_in.contains("<em>") || lower_in.contains("<i>") { st.italic = Some(true); }
            if lower_in.contains("<u>") { st.underline = Some(true); }
            if lower_in.contains("<s>") || lower_in.contains("<del>") { st.strike = Some(true); }
            let txt = strip_html_tags(inner).trim().to_string();
            blocks.push(Block::Paragraph(Para::new(txt, st)));
            pos = (inner_end + close.len()).min(html.len());
            continue;
        }
        pos = gt + 1;
    }
    blocks
}

fn parse_html_attrs_style(raw_tag: &str) -> TextStyle {
    let mut st = TextStyle::default();
    if let Some(dir) = extract_attr(raw_tag, "dir") {
        match dir.to_ascii_lowercase().as_str() {
            "rtl" => st.rtl = Some(true),
            "ltr" => st.rtl = Some(false),
            _ => {}
        }
    }
    if let Some(style) = extract_attr(raw_tag, "style") {
        for part in style.split(';') {
            let Some((k, v)) = part.split_once(':') else { continue };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            match key.as_str() {
                "text-align" => st.align = Some(val.to_ascii_lowercase()),
                "font-family" => {
                    let f = val.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '\'' || c == '"');
                    if !f.is_empty() { st.font = Some(f.to_string()); }
                }
                "font-size" => {
                    let num = val.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.');
                    if let Ok(n) = num.parse::<f32>() {
                        if val.to_ascii_lowercase().ends_with("px") {
                            st.size_pt = Some((n * 0.75).round());
                        } else {
                            st.size_pt = Some(n);
                        }
                    }
                }
                "color" => st.color = Some(val.trim_start_matches('#').to_string()),
                "font-weight" => {
                    if val.eq_ignore_ascii_case("bold") || val == "700" || val == "800" {
                        st.bold = Some(true);
                    }
                }
                "font-style" => {
                    if val.eq_ignore_ascii_case("italic") {
                        st.italic = Some(true);
                    }
                }
                "text-decoration" => {
                    if val.to_ascii_lowercase().contains("underline") { st.underline = Some(true); }
                    if val.to_ascii_lowercase().contains("line-through") { st.strike = Some(true); }
                }
                _ => {}
            }
        }
    }
    st
}

fn find_case_insensitive(hay: &str, needle: &str) -> Option<usize> {
    hay.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    xml_unescape(&out)
}

fn find_attr_in_tag(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let pat = format!("<{}", tag);
    let idx = xml.find(&pat)?;
    let end = xml[idx..].find('>')?;
    extract_attr(&xml[idx..idx + end], attr)
}

fn extract_attr(slice: &str, attr: &str) -> Option<String> {
    for q in ['"', '\''] {
        let pat = format!("{}={}", attr, q);
        if let Some(i) = slice.find(&pat) {
            let vstart = i + pat.len();
            if let Some(vend) = slice[vstart..].find(q) {
                return Some(xml_unescape(&slice[vstart..vstart + vend]));
            }
        }
    }
    None
}

pub fn has_rtl_chars(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        (0x0600..=0x06FF).contains(&u)
            || (0x0750..=0x077F).contains(&u)
            || (0xFB50..=0xFDFF).contains(&u)
            || (0xFE70..=0xFEFF).contains(&u)
    })
}

pub fn clip_chars(s: &str, max_chars: usize) -> String {
    let clean = s.replace('\r', "").replace('\n', " ");
    let count = clean.chars().count();
    if count <= max_chars {
        clean
    } else {
        let prefix: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}…", prefix)
    }
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

pub fn resolve_writer_path(raw: &str) -> PathBuf {
    resolve_writer_path_for_base(raw, None)
}

pub fn resolve_writer_path_for_base(raw: &str, base: Option<&Path>) -> PathBuf {
    let p = raw.trim().replace('\\', "/");
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_else(|_| ".".to_string());
    let home_path = PathBuf::from(&home);
    for (prefix, sub) in [
        ("desktop/", "Desktop"),
        ("downloads/", "Downloads"),
        ("documents/", "Documents"),
        ("pictures/", "Pictures"),
        ("music/", "Music"),
        ("videos/", "Videos"),
        ("home/", ""),
    ] {
        if p.to_ascii_lowercase().starts_with(prefix) {
            let rest = &p[prefix.len()..];
            return if sub.is_empty() {
                home_path.join(rest)
            } else {
                home_path.join(sub).join(rest)
            };
        }
    }
    let pb = PathBuf::from(raw.trim());
    if pb.is_absolute() {
        pb
    } else if let Some(b) = base {
        b.join(pb)
    } else {
        pb
    }
}

const DEFAULT_DOC_OPEN_TAG: &str =
    "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">";

const DEFAULT_SECT_PR: &str =
    "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
     <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>\
     </w:sectPr>";

const DEFAULT_CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
</Types>"#;

const DEFAULT_ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DEFAULT_DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>
</Relationships>"#;

const DEFAULT_STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:bCs/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:bCs/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:bCs/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style>
  <w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Header"><w:name w:val="header"/><w:basedOn w:val="Normal"/></w:style>
  <w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/></w:style>
</w:styles>"#;

const DEFAULT_NUMBERING_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;
