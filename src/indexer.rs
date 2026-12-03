use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Instant, SystemTime};

/// A single indexed unit of code (symbol definition or logical block)
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CodeChunk {
    pub file: String,
    pub symbol: Option<String>,
    pub kind: String, // "function", "struct", "class", "impl", "snippet", etc.
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
    pub doc: String,
    pub snippet: String,
    pub tokens: HashMap<String, f32>, // token -> term frequency (with boosts)
    pub total_token_count: usize,
}

/// Ranked search result from the code index
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CodeSearchResult {
    pub file: String,
    pub symbol: Option<String>,
    pub kind: String,
    pub start_line: usize,
    pub end_line: usize,
    pub signature: String,
    pub doc: String,
    pub snippet: String,
    pub score: f32,
}

/// Supported source file extensions for code indexing
pub const CODE_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "ts", "tsx", "jsx", "go", "c", "cpp", "h", "hpp",
    "java", "cs", "php", "rb", "sh", "bash", "html", "css", "sql", "toml", "json", "yaml", "yml",
];

/// Ignored directory names to keep indexing instantaneous and 0-token
pub const IGNORED_DIRS: &[&str] = &[
    "target", "node_modules", ".git", "dist", "build", "vendor", ".venv", "venv", "__pycache__", ".next", ".turbo",
];

/// Splits identifiers (camelCase, PascalCase, snake_case) and normalizes terms
pub fn tokenize_query_or_code(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();

    let flush = |cur: &mut String, toks: &mut Vec<String>| {
        if cur.len() >= 2 {
            toks.push(cur.to_lowercase());
        }
        cur.clear();
    };

    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();

    for i in 0..len {
        let c = chars[i];
        if c.is_alphanumeric() || c == '_' {
            // camelCase / PascalCase boundary detection
            if c.is_uppercase() && !current.is_empty() {
                let prev_is_upper = chars[i.saturating_sub(1)].is_uppercase();
                let next_is_lower = (i + 1 < len) && chars[i + 1].is_lowercase();
                if !prev_is_upper || next_is_lower {
                    flush(&mut current, &mut tokens);
                }
            }
            if c == '_' {
                flush(&mut current, &mut tokens);
            } else {
                current.push(c);
            }
        } else {
            flush(&mut current, &mut tokens);
        }
    }
    flush(&mut current, &mut tokens);

    // Filter out common code stop-words
    const STOP_WORDS: &[&str] = &[
        "let", "var", "const", "pub", "fn", "def", "function", "return", "if", "else",
        "true", "false", "null", "none", "import", "from", "export", "class", "this", "self",
        "for", "while", "loop", "match", "switch", "case", "break", "continue", "async", "await",
    ];

    tokens.into_iter().filter(|t| !STOP_WORDS.contains(&t.as_str())).collect()
}

/// In-memory BM25 index over a directory codebase
#[derive(Debug, Clone)]
pub struct CodeIndex {
    pub chunks: Vec<CodeChunk>,
    pub doc_freq: HashMap<String, usize>, // term -> count of chunks containing term
    pub total_chunks: usize,
    pub avg_chunk_len: f32,
}

#[derive(Debug, Clone)]
pub struct ProjectCacheEntry {
    pub last_checked: Instant,
    pub file_mtimes: HashMap<PathBuf, SystemTime>,
    pub file_chunks: HashMap<PathBuf, Vec<CodeChunk>>,
    pub index: Arc<CodeIndex>,
}

static PROJECT_INDEX_CACHE: OnceLock<RwLock<HashMap<PathBuf, ProjectCacheEntry>>> = OnceLock::new();

fn get_cache() -> &'static RwLock<HashMap<PathBuf, ProjectCacheEntry>> {
    PROJECT_INDEX_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Scans directory files and collects their modified timestamps (up to 5,000 source files)
pub fn scan_files_with_mtimes(root: &Path) -> HashMap<PathBuf, SystemTime> {
    let mut files = HashMap::new();
    let mut stack = vec![root.to_path_buf()];
    let mut files_scanned = 0;

    while let Some(dir) = stack.pop() {
        if files_scanned >= 5000 {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || IGNORED_DIRS.contains(&name) {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if !CODE_EXTENSIONS.contains(&ext.as_str()) {
                    continue;
                }
                if let Ok(meta) = p.metadata() {
                    if meta.len() > 1_500_000 {
                        continue;
                    }
                    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    files_scanned += 1;
                    files.insert(p, mtime);
                }
            }
        }
    }
    files
}

/// Builds or incrementally updates a cached CodeIndex for the given directory
pub fn get_or_build_cached_index(root: &Path) -> Arc<CodeIndex> {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let cache = get_cache();

    // 1. Fast path: check read lock if recently validated (< 2.5s)
    if let Ok(guard) = cache.read() {
        if let Some(entry) = guard.get(&canonical) {
            if entry.last_checked.elapsed().as_secs_f32() < 2.5 {
                return Arc::clone(&entry.index);
            }
        }
    }

    // 2. Write lock path: validate mtimes or build
    let mut guard = match cache.write() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };

    let now = Instant::now();
    if let Some(entry) = guard.get_mut(&canonical) {
        if entry.last_checked.elapsed().as_secs_f32() < 2.5 {
            return Arc::clone(&entry.index);
        }

        let current_files = scan_files_with_mtimes(&canonical);
        let mut modified = false;

        if current_files.len() != entry.file_mtimes.len() {
            modified = true;
        } else {
            for (p, mtime) in &current_files {
                match entry.file_mtimes.get(p) {
                    Some(cached_mtime) if cached_mtime == mtime => {}
                    _ => {
                        modified = true;
                        break;
                    }
                }
            }
        }

        if !modified {
            entry.last_checked = now;
            return Arc::clone(&entry.index);
        }

        // Incremental update: drop removed files, parse only changed/added files
        entry.file_mtimes.retain(|p, _| current_files.contains_key(p));
        entry.file_chunks.retain(|p, _| current_files.contains_key(p));

        for (p, mtime) in current_files {
            let need_parse = match entry.file_mtimes.get(&p) {
                Some(cached_mtime) => cached_mtime != &mtime,
                None => true,
            };
            if need_parse {
                let chunks = index_single_file(&canonical, &p);
                entry.file_chunks.insert(p.clone(), chunks);
                entry.file_mtimes.insert(p, mtime);
            }
        }

        let mut all_chunks = Vec::new();
        for chunks in entry.file_chunks.values() {
            all_chunks.extend(chunks.clone());
        }

        let new_index = Arc::new(CodeIndex::from_chunks(all_chunks));
        entry.index = Arc::clone(&new_index);
        entry.last_checked = now;
        return new_index;
    }

    // First time for this project
    let current_files = scan_files_with_mtimes(&canonical);
    let mut file_mtimes = HashMap::new();
    let mut file_chunks = HashMap::new();
    let mut all_chunks = Vec::new();

    for (p, mtime) in current_files {
        let chunks = index_single_file(&canonical, &p);
        all_chunks.extend(chunks.clone());
        file_chunks.insert(p.clone(), chunks);
        file_mtimes.insert(p, mtime);
    }

    let index = Arc::new(CodeIndex::from_chunks(all_chunks));
    let entry = ProjectCacheEntry {
        last_checked: now,
        file_mtimes,
        file_chunks,
        index: Arc::clone(&index),
    };
    guard.insert(canonical, entry);
    index
}

impl CodeIndex {
    pub fn from_chunks(chunks: Vec<CodeChunk>) -> Self {
        let total_chunks = chunks.len();
        let mut doc_freq: HashMap<String, usize> = HashMap::new();
        let mut total_tokens = 0usize;

        for chunk in &chunks {
            total_tokens += chunk.total_token_count;
            for term in chunk.tokens.keys() {
                *doc_freq.entry(term.clone()).or_insert(0) += 1;
            }
        }

        let avg_chunk_len = if total_chunks > 0 {
            total_tokens as f32 / total_chunks as f32
        } else {
            1.0
        };

        CodeIndex {
            chunks,
            doc_freq,
            total_chunks,
            avg_chunk_len,
        }
    }

    /// Builds a new CodeIndex or returns cached version
    pub fn build_from_dir(root: &Path) -> Self {
        get_or_build_cached_index(root).as_ref().clone()
    }

    /// Queries the index using BM25 with symbol and docstring weighting
    pub fn search(&self, query: &str, limit: usize) -> Vec<CodeSearchResult> {
        let query_tokens = tokenize_query_or_code(query);
        if query_tokens.is_empty() || self.chunks.is_empty() {
            return Vec::new();
        }

        let query_lower = query.trim().to_lowercase();
        let k1: f32 = 1.2;
        let b: f32 = 0.75;
        let n = self.total_chunks as f32;

        let mut scored_results: Vec<CodeSearchResult> = Vec::new();

        for chunk in &self.chunks {
            let mut bm25_score: f32 = 0.0;
            let doc_len = chunk.total_token_count as f32;
            let len_norm = 1.0 - b + b * (doc_len / self.avg_chunk_len.max(1.0));

            for q_term in &query_tokens {
                if let Some(&tf) = chunk.tokens.get(q_term) {
                    let df = *self.doc_freq.get(q_term).unwrap_or(&1) as f32;
                    // Standard BM25 IDF formulation:
                    let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln().max(0.1);
                    let term_score = idf * ((tf * (k1 + 1.0)) / (tf + k1 * len_norm));
                    bm25_score += term_score;
                }
            }

            // Exact symbol or filename match bonus
            if let Some(ref sym) = chunk.symbol {
                let sym_lower = sym.to_lowercase();
                if sym_lower == query_lower {
                    bm25_score += 15.0;
                } else if sym_lower.contains(&query_lower) {
                    bm25_score += 6.0;
                }
            }

            let file_leaf = Path::new(&chunk.file).file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if file_leaf.contains(&query_lower) {
                bm25_score += 4.0;
            }

            if bm25_score > 0.1 {
                scored_results.push(CodeSearchResult {
                    file: chunk.file.clone(),
                    symbol: chunk.symbol.clone(),
                    kind: chunk.kind.clone(),
                    start_line: chunk.start_line,
                    end_line: chunk.end_line,
                    signature: chunk.signature.clone(),
                    doc: chunk.doc.clone(),
                    snippet: chunk.snippet.clone(),
                    score: bm25_score,
                });
            }
        }

        scored_results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        scored_results.truncate(limit);
        scored_results
    }
}

/// Indexes a single file by extracting symbols and structured code blocks
fn index_single_file(root: &Path, file_path: &Path) -> Vec<CodeChunk> {
    let mut chunks = Vec::new();
    let content = match fs::read_to_string(file_path) {
        Ok(c) => c,
        Err(_) => return chunks,
    };

    let rel_path = file_path.strip_prefix(root).unwrap_or(file_path).to_string_lossy().to_string();
    let ext = file_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return chunks;
    }

    let mut current_doc = Vec::new();
    let mut line_idx = 0;

    while line_idx < lines.len() {
        let line = lines[line_idx];
        let trimmed = line.trim();

        // Capture doc comments (//, ///, #, /*, *)
        if trimmed.starts_with("///") || trimmed.starts_with("//!") || trimmed.starts_with('#') || (trimmed.starts_with("//") && !trimmed.starts_with("//-")) {
            current_doc.push(trimmed.trim_start_matches(|c| c == '/' || c == '#' || c == ' '));
            line_idx += 1;
            continue;
        }

        // Check for symbol definition
        if let Some((kind, name)) = parse_definition(trimmed, &ext) {
            let doc_str = current_doc.join(" ");
            current_doc.clear();

            let start_line = line_idx + 1;
            // Gather snippet (next 12 lines)
            let snippet_lines: Vec<&str> = lines.iter().skip(line_idx).take(12).copied().collect();
            let snippet = snippet_lines.join("\n");
            let end_line = start_line + snippet_lines.len().saturating_sub(1);

            let mut token_map: HashMap<String, f32> = HashMap::new();
            let mut total_tokens = 0usize;

            // 1. Symbol name tokens (weight: 3.5x)
            for t in tokenize_query_or_code(&name) {
                *token_map.entry(t).or_insert(0.0) += 3.5;
                total_tokens += 1;
            }

            // 2. Docstring tokens (weight: 2.0x)
            for t in tokenize_query_or_code(&doc_str) {
                *token_map.entry(t).or_insert(0.0) += 2.0;
                total_tokens += 1;
            }

            // 3. Signature & Snippet body tokens (weight: 1.0x)
            for t in tokenize_query_or_code(&snippet) {
                *token_map.entry(t).or_insert(0.0) += 1.0;
                total_tokens += 1;
            }

            // 4. Filename tokens (weight: 2.0x)
            for t in tokenize_query_or_code(&rel_path) {
                *token_map.entry(t).or_insert(0.0) += 2.0;
                total_tokens += 1;
            }

            chunks.push(CodeChunk {
                file: rel_path.clone(),
                symbol: Some(name),
                kind: kind.to_string(),
                start_line,
                end_line,
                signature: trimmed.chars().take(120).collect(),
                doc: doc_str,
                snippet,
                tokens: token_map,
                total_token_count: total_tokens,
            });
        } else {
            current_doc.clear();
        }

        line_idx += 1;
    }

    // Fallback if no specific symbols detected (e.g. scripts, HTML, configs):
    // Chunk file into sliding windows of 35 lines with 10 lines overlap
    if chunks.is_empty() && !lines.is_empty() {
        let chunk_size = 35;
        let step = 25;
        let mut start = 0;
        while start < lines.len() {
            let end = (start + chunk_size).min(lines.len());
            let snippet_lines = &lines[start..end];
            let snippet = snippet_lines.join("\n");
            let mut token_map = HashMap::new();
            let mut total_tokens = 0usize;

            for t in tokenize_query_or_code(&snippet) {
                *token_map.entry(t).or_insert(0.0) += 1.0;
                total_tokens += 1;
            }
            for t in tokenize_query_or_code(&rel_path) {
                *token_map.entry(t).or_insert(0.0) += 2.0;
                total_tokens += 1;
            }

            chunks.push(CodeChunk {
                file: rel_path.clone(),
                symbol: None,
                kind: "snippet".to_string(),
                start_line: start + 1,
                end_line: end,
                signature: snippet_lines.first().map(|s| s.trim().chars().take(80).collect()).unwrap_or_default(),
                doc: String::new(),
                snippet,
                tokens: token_map,
                total_token_count: total_tokens,
            });

            if end >= lines.len() {
                break;
            }
            start += step;
        }
    }

    chunks
}

/// Detects definitions of functions, structs, classes, types, etc.
fn parse_definition(line: &str, ext: &str) -> Option<(&'static str, String)> {
    match ext {
        "rs" => {
            let stripped = line.strip_prefix("pub(crate) ").unwrap_or(line);
            let stripped = stripped.strip_prefix("pub ").unwrap_or(stripped);
            let stripped = stripped.strip_prefix("async ").unwrap_or(stripped);
            let stripped = stripped.strip_prefix("unsafe ").unwrap_or(stripped);
            if let Some(rest) = stripped.strip_prefix("fn ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = stripped.strip_prefix("struct ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("struct", name)); }
            } else if let Some(rest) = stripped.strip_prefix("enum ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("enum", name)); }
            } else if let Some(rest) = stripped.strip_prefix("trait ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("trait", name)); }
            } else if let Some(rest) = stripped.strip_prefix("impl ") {
                let name = rest.split('{').next().unwrap_or("").trim().to_string();
                if !name.is_empty() { return Some(("impl", name)); }
            }
        }
        "py" => {
            let stripped = line.strip_prefix("async ").unwrap_or(line);
            if let Some(rest) = stripped.strip_prefix("def ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = stripped.strip_prefix("class ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("class", name)); }
            }
        }
        "js" | "ts" | "tsx" | "jsx" => {
            let stripped = line.strip_prefix("export ").unwrap_or(line);
            let stripped = stripped.strip_prefix("default ").unwrap_or(stripped);
            let stripped = stripped.strip_prefix("async ").unwrap_or(stripped);
            if let Some(rest) = stripped.strip_prefix("function ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = stripped.strip_prefix("class ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("class", name)); }
            } else if let Some(rest) = stripped.strip_prefix("interface ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("interface", name)); }
            } else if let Some(rest) = stripped.strip_prefix("type ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("type", name)); }
            } else if (stripped.starts_with("const ") || stripped.starts_with("let ")) && stripped.contains("=>") {
                let rest = stripped.split_whitespace().nth(1).unwrap_or("");
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            }
        }
        "go" => {
            if let Some(rest) = line.strip_prefix("func ") {
                let target = if rest.starts_with('(') {
                    rest.split(')').nth(1).unwrap_or(rest).trim()
                } else {
                    rest
                };
                let name = extract_ident(target);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = line.strip_prefix("type ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("type", name)); }
            }
        }
        _ => {}
    }
    None
}

fn extract_ident(s: &str) -> String {
    s.trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// Formats search results into a clean, compact markdown snippet for LLM consumption
pub fn format_code_search_results(results: &[CodeSearchResult], query: &str) -> String {
    if results.is_empty() {
        return format!("No semantic code matches found for '{}'.", query);
    }

    let mut out = format!("### Semantic Code Search Results for '{}' ({} matches):\n\n", query, results.len());
    for (i, res) in results.iter().enumerate() {
        let sym_header = if let Some(ref sym) = res.symbol {
            format!("{} `{}` ({})", res.kind, sym, res.file)
        } else {
            format!("{} in `{}`", res.kind, res.file)
        };
        out.push_str(&format!("{}. **{}** [Lines {}-{} | BM25 Score: {:.2}]\n", i + 1, sym_header, res.start_line, res.end_line, res.score));
        if !res.doc.is_empty() {
            out.push_str(&format!("   *Doc: {}*\n", res.doc));
        }
        out.push_str("   ```\n");
        for line in res.snippet.lines().take(8) {
            out.push_str(&format!("   {}\n", line));
        }
        if res.snippet.lines().count() > 8 {
            out.push_str("   ...\n");
        }
        out.push_str("   ```\n\n");
    }
    out
}

fn is_conversational_word(w: &str) -> bool {
    const COMMON_WORDS: &[&str] = &[
        "the", "and", "that", "this", "with", "from", "into", "onto", "your", "have", "been",
        "file", "code", "line", "make", "show", "help", "please", "test", "find", "want",
        "need", "look", "edit", "call", "path", "read", "open", "text", "check", "view",
        "name", "type", "func", "some", "more", "then", "when", "here", "there", "what",
        "salam", "lotfan", "inro", "dorost", "taghir", "in", "ro", "be", "va", "baraye",
    ];
    COMMON_WORDS.contains(&w)
}

/// Selectively extracts the most relevant symbols for a user message or task.
/// Returns a super-compact snippet (~15-50 tokens) ONLY if real symbol definitions match.
/// Returns None if there are no matches (0 tokens added).
pub fn get_relevant_symbols_snippet(project_dir: &Path, user_message: &str, max_results: usize) -> Option<String> {
    if user_message.trim().is_empty() || !project_dir.exists() || !project_dir.is_dir() {
        return None;
    }

    let raw_tokens = tokenize_query_or_code(user_message);
    if raw_tokens.is_empty() {
        return None;
    }

    let code_tokens: Vec<&String> = raw_tokens.iter().filter(|t| {
        t.len() >= 3 && !is_conversational_word(t)
    }).collect();

    if code_tokens.is_empty() {
        return None;
    }

    let index = get_or_build_cached_index(project_dir);
    if index.total_chunks == 0 {
        return None;
    }

    let query_str = code_tokens.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ");
    let results = index.search(&query_str, max_results.max(1));

    let matched: Vec<&CodeSearchResult> = results.iter()
        .filter(|r| r.symbol.is_some() && r.score >= 4.0)
        .take(max_results)
        .collect();

    if matched.is_empty() {
        return None;
    }

    let mut out = String::new();
    for res in matched {
        let sym_name = res.symbol.as_deref().unwrap_or("");
        out.push_str(&format!("- `{}` ({}:{}) -> `{}`\n", sym_name, res.file, res.start_line, res.signature));
    }

    Some(out.trim_end().to_string())
}

/// Generates a high-level outline of the top-level symbols in the project grouped by file
pub fn get_project_symbol_map(project_dir: &Path, max_files: usize) -> String {
    if !project_dir.exists() || !project_dir.is_dir() {
        return String::new();
    }
    let index = get_or_build_cached_index(project_dir);
    let mut file_symbols: HashMap<String, Vec<String>> = HashMap::new();

    for chunk in &index.chunks {
        if let Some(ref sym) = chunk.symbol {
            let entry = file_symbols.entry(chunk.file.clone()).or_default();
            if !entry.contains(sym) && entry.len() < 8 {
                entry.push(sym.clone());
            }
        }
    }

    if file_symbols.is_empty() {
        return "(no symbol definitions indexed)".to_string();
    }

    let mut sorted_files: Vec<_> = file_symbols.into_iter().collect();
    sorted_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut lines = Vec::new();
    for (file, syms) in sorted_files.into_iter().take(max_files) {
        lines.push(format!("{}: {}", file, syms.join(", ")));
    }
    lines.join("\n")
}

// ============================================================================
// Smart Complexity-Aware Indexing (Level 1: Direct Fast Scan | Level 2: SQLite FTS5)
// ============================================================================

/// Automatic complexity tier chosen per-project based on file count & total code size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectComplexityTier {
    /// <= 120 code files and <= 1.5 MB total source: fast in-memory direct scan (zero DB overhead).
    Level1Small,
    /// > 120 code files or > 1.5 MB total source: persistent incremental SQLite FTS5 index.
    Level2Large,
}

#[derive(Debug, Clone)]
pub struct ProjectScanStats {
    /// Map of relative path (forward-slash normalized) -> (full_path, mtime_nanos, size_bytes)
    pub files: HashMap<String, (PathBuf, i64, u64)>,
    pub file_count: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SmartSearchReport {
    pub tier: ProjectComplexityTier,
    pub file_count: usize,
    pub total_bytes: u64,
    pub changed_files: usize,
    pub hybrid_used: bool,
    pub results: Vec<CodeSearchResult>,
}

const LEVEL2_FILE_THRESHOLD: usize = 120;
const LEVEL2_BYTES_THRESHOLD: u64 = 1_500_000;

pub fn classify_project_scale(file_count: usize, total_bytes: u64) -> ProjectComplexityTier {
    if file_count > LEVEL2_FILE_THRESHOLD || total_bytes > LEVEL2_BYTES_THRESHOLD {
        ProjectComplexityTier::Level2Large
    } else {
        ProjectComplexityTier::Level1Small
    }
}

fn system_time_to_nanos(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Walks project source files (up to 5,000) and collects normalized relative paths, mtimes, and sizes.
pub fn scan_project_stats(root: &Path) -> ProjectScanStats {
    let mut files = HashMap::new();
    let mut stack = vec![root.to_path_buf()];
    let mut file_count = 0usize;
    let mut total_bytes = 0u64;

    while let Some(dir) = stack.pop() {
        if file_count >= 5000 {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.starts_with('.') || IGNORED_DIRS.contains(&name) {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if !CODE_EXTENSIONS.contains(&ext.as_str()) {
                    continue;
                }
                if let Ok(meta) = p.metadata() {
                    let len = meta.len();
                    if len > 1_500_000 {
                        continue;
                    }
                    let mtime_ns = system_time_to_nanos(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH));
                    let rel = p
                        .strip_prefix(root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    file_count += 1;
                    total_bytes = total_bytes.saturating_add(len);
                    files.insert(rel, (p, mtime_ns, len));
                }
            }
        }
    }

    ProjectScanStats {
        files,
        file_count,
        total_bytes,
    }
}

fn open_code_index_db() -> Result<rusqlite::Connection, String> {
    let dir = crate::storage::data_dir();
    let _ = fs::create_dir_all(&dir);
    let db_path = dir.join("code_index.db");
    let conn = rusqlite::Connection::open(db_path).map_err(|e| format!("open code_index.db: {}", e))?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS indexed_files (
             project_root TEXT NOT NULL,
             file_path TEXT NOT NULL,
             mtime_ns INTEGER NOT NULL,
             size_bytes INTEGER NOT NULL,
             PRIMARY KEY (project_root, file_path)
         );
         CREATE TABLE IF NOT EXISTS code_chunks (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             project_root TEXT NOT NULL,
             file_path TEXT NOT NULL,
             symbol TEXT NOT NULL,
             kind TEXT NOT NULL,
             start_line INTEGER NOT NULL,
             end_line INTEGER NOT NULL,
             signature TEXT NOT NULL,
             doc TEXT NOT NULL,
             snippet TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_chunks_proj_file ON code_chunks(project_root, file_path);
         CREATE TABLE IF NOT EXISTS code_vectors (
             chunk_id INTEGER PRIMARY KEY,
             project_root TEXT NOT NULL,
             embedding BLOB NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_vectors_proj ON code_vectors(project_root);
         CREATE TABLE IF NOT EXISTS code_index_meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS code_chunks_fts USING fts5(
             symbol,
             signature,
             doc,
             snippet,
             file_path,
             content='code_chunks',
             content_rowid='id',
             tokenize='porter unicode61'
         );
         CREATE TRIGGER IF NOT EXISTS code_chunks_ai AFTER INSERT ON code_chunks BEGIN
             INSERT INTO code_chunks_fts(rowid, symbol, signature, doc, snippet, file_path)
             VALUES (new.id, new.symbol, new.signature, new.doc, new.snippet, new.file_path);
         END;
         CREATE TRIGGER IF NOT EXISTS code_chunks_ad AFTER DELETE ON code_chunks BEGIN
             INSERT INTO code_chunks_fts(code_chunks_fts, rowid, symbol, signature, doc, snippet, file_path)
             VALUES ('delete', old.id, old.symbol, old.signature, old.doc, old.snippet, old.file_path);
         END;
         CREATE TRIGGER IF NOT EXISTS code_chunks_au AFTER UPDATE ON code_chunks BEGIN
             INSERT INTO code_chunks_fts(code_chunks_fts, rowid, symbol, signature, doc, snippet, file_path)
             VALUES ('delete', old.id, old.symbol, old.signature, old.doc, old.snippet, old.file_path);
             INSERT INTO code_chunks_fts(rowid, symbol, signature, doc, snippet, file_path)
             VALUES (new.id, new.symbol, new.signature, new.doc, new.snippet, new.file_path);
         END;"
    )
    .map_err(|e| format!("init code_index.db schema: {}", e))?;
    Ok(conn)
}

fn build_fts5_match_expr(query: &str) -> Option<String> {
    let tokens = tokenize_query_or_code(query);
    if tokens.is_empty() {
        return None;
    }
    let parts: Vec<String> = tokens
        .into_iter()
        .take(12)
        .filter_map(|t| {
            let clean: String = t.chars().filter(|c| c.is_alphanumeric()).collect();
            if clean.len() < 2 {
                None
            } else {
                Some(format!("\"{}\"*", clean))
            }
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" OR "))
    }
}

fn ensure_vector_model_consistency(conn: &mut rusqlite::Connection) {
    let active_model = crate::embeddings::active_model_id();
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM code_index_meta WHERE key = 'vector_model_id'",
            [],
            |r| r.get(0),
        )
        .ok();
    if stored.as_deref() != Some(active_model.as_str()) {
        let _ = conn.execute("DELETE FROM code_vectors", []);
        let _ = conn.execute(
            "INSERT OR REPLACE INTO code_index_meta (key, value) VALUES ('vector_model_id', ?1)",
            [&active_model],
        );
    }
}

fn sync_sqlite_chunks_only(
    canonical_root: &Path,
    scan: &ProjectScanStats,
) -> Result<(rusqlite::Connection, String, usize), String> {
    let mut conn = open_code_index_db()?;
    let proj_key = canonical_root.to_string_lossy().replace('\\', "/");

    // 1. Load existing file metadata for this project
    let mut existing: HashMap<String, (i64, u64)> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT file_path, mtime_ns, size_bytes FROM indexed_files WHERE project_root = ?1")
            .map_err(|e| format!("prepare existing: {}", e))?;
        let rows = stmt
            .query_map([&proj_key], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?.max(0) as u64,
                ))
            })
            .map_err(|e| format!("query existing: {}", e))?;
        for r in rows.flatten() {
            existing.insert(r.0, (r.1, r.2));
        }
    }

    let mut to_delete: Vec<String> = Vec::new();
    for rel in existing.keys() {
        if !scan.files.contains_key(rel) {
            to_delete.push(rel.clone());
        }
    }

    let mut to_upsert: Vec<(String, PathBuf, i64, u64)> = Vec::new();
    for (rel, (full_path, mtime_ns, size_bytes)) in &scan.files {
        match existing.get(rel) {
            Some((old_mtime, old_size)) if old_mtime == mtime_ns && old_size == size_bytes => {}
            _ => {
                to_upsert.push((rel.clone(), full_path.clone(), *mtime_ns, *size_bytes));
            }
        }
    }

    let changed_files = to_delete.len() + to_upsert.len();

    // 2. Apply incremental diff in a single transaction (replaces modified files' chunks & vectors)
    if changed_files > 0 {
        let tx = conn.transaction().map_err(|e| format!("begin tx: {}", e))?;
        {
            let mut del_vectors = tx
                .prepare(
                    "DELETE FROM code_vectors WHERE project_root = ?1 AND chunk_id IN (
                        SELECT id FROM code_chunks WHERE project_root = ?1 AND file_path = ?2
                    )",
                )
                .map_err(|e| format!("prep del_vectors: {}", e))?;
            let mut del_chunks = tx
                .prepare("DELETE FROM code_chunks WHERE project_root = ?1 AND file_path = ?2")
                .map_err(|e| format!("prep del_chunks: {}", e))?;
            let mut del_file = tx
                .prepare("DELETE FROM indexed_files WHERE project_root = ?1 AND file_path = ?2")
                .map_err(|e| format!("prep del_file: {}", e))?;

            for rel in &to_delete {
                let _ = del_vectors.execute(rusqlite::params![&proj_key, rel]);
                let _ = del_chunks.execute(rusqlite::params![&proj_key, rel]);
                let _ = del_file.execute(rusqlite::params![&proj_key, rel]);
            }
            for (rel, _, _, _) in &to_upsert {
                let _ = del_vectors.execute(rusqlite::params![&proj_key, rel]);
                let _ = del_chunks.execute(rusqlite::params![&proj_key, rel]);
            }

            let mut ins_file = tx
                .prepare(
                    "INSERT OR REPLACE INTO indexed_files (project_root, file_path, mtime_ns, size_bytes)
                     VALUES (?1, ?2, ?3, ?4)",
                )
                .map_err(|e| format!("prep ins_file: {}", e))?;
            let mut ins_chunk = tx
                .prepare(
                    "INSERT INTO code_chunks (project_root, file_path, symbol, kind, start_line, end_line, signature, doc, snippet)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                )
                .map_err(|e| format!("prep ins_chunk: {}", e))?;

            for (rel, full_path, mtime_ns, size_bytes) in &to_upsert {
                let chunks = index_single_file(canonical_root, full_path);
                for c in chunks {
                    let sym = c.symbol.unwrap_or_default();
                    let _ = ins_chunk.execute(rusqlite::params![
                        &proj_key,
                        rel,
                        sym,
                        c.kind,
                        c.start_line as i64,
                        c.end_line as i64,
                        c.signature,
                        c.doc,
                        c.snippet,
                    ]);
                }
                let _ = ins_file.execute(rusqlite::params![
                    &proj_key,
                    rel,
                    *mtime_ns,
                    (*size_bytes).min(i64::MAX as u64) as i64,
                ]);
            }
        }
        tx.commit().map_err(|e| format!("commit tx: {}", e))?;
    }

    Ok((conn, proj_key, changed_files))
}

fn sync_and_search_sqlite_fts5(
    canonical_root: &Path,
    scan: &ProjectScanStats,
    query: &str,
    limit: usize,
) -> Result<(usize, Vec<CodeSearchResult>), String> {
    let (conn, proj_key, changed_files) = sync_sqlite_chunks_only(canonical_root, scan)?;

    // 3. Query FTS5 with weighted BM25 (symbol > signature > doc > snippet > file_path)
    let Some(match_expr) = build_fts5_match_expr(query) else {
        return Ok((changed_files, Vec::new()));
    };

    let fetch_limit = (limit.max(1) * 4) as i64;
    let mut stmt = conn
        .prepare(
            "SELECT c.file_path, c.symbol, c.kind, c.start_line, c.end_line, c.signature, c.doc, c.snippet,
                    bm25(code_chunks_fts, 4.0, 2.5, 1.5, 1.0, 0.8) AS rank
             FROM code_chunks_fts
             JOIN code_chunks c ON c.id = code_chunks_fts.rowid
             WHERE c.project_root = ?1 AND code_chunks_fts MATCH ?2
             ORDER BY rank ASC
             LIMIT ?3",
        )
        .map_err(|e| format!("prepare fts5 query: {}", e))?;

    let query_lower = query.trim().to_lowercase();
    let rows = stmt
        .query_map(rusqlite::params![&proj_key, &match_expr, fetch_limit], |row| {
            let file: String = row.get(0)?;
            let sym_raw: String = row.get(1)?;
            let kind: String = row.get(2)?;
            let start_line: i64 = row.get(3)?;
            let end_line: i64 = row.get(4)?;
            let signature: String = row.get(5)?;
            let doc: String = row.get(6)?;
            let snippet: String = row.get(7)?;
            let rank: f64 = row.get(8)?;
            Ok((file, sym_raw, kind, start_line, end_line, signature, doc, snippet, rank))
        })
        .map_err(|e| format!("exec fts5 query: {}", e))?;

    let mut results: Vec<CodeSearchResult> = Vec::new();
    for r in rows.flatten() {
        let symbol = if r.1.is_empty() { None } else { Some(r.1) };
        let mut score = (-r.8 as f32).max(0.05);
        if let Some(ref sym) = symbol {
            let sl = sym.to_lowercase();
            if sl == query_lower {
                score += 15.0;
            } else if sl.contains(&query_lower) {
                score += 6.0;
            }
        }
        let leaf = Path::new(&r.0)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        if leaf.contains(&query_lower) {
            score += 4.0;
        }
        results.push(CodeSearchResult {
            file: r.0,
            symbol,
            kind: r.2,
            start_line: r.3.max(1) as usize,
            end_line: r.4.max(1) as usize,
            signature: r.5,
            doc: r.6,
            snippet: r.7,
            score,
        });
    }

    results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    results.truncate(limit);
    Ok((changed_files, results))
}

/// Sync up to `batch_limit` unembedded chunks in `code_chunks` into `code_vectors`.
fn sync_missing_vectors(
    conn: &mut rusqlite::Connection,
    proj_key: &str,
    batch_limit: usize,
    yield_if_busy: bool,
) -> usize {
    ensure_vector_model_consistency(conn);
    let mut pending: Vec<(i64, String)> = Vec::new();
    {
        let Ok(mut stmt) = conn.prepare(
            "SELECT c.id, c.file_path, c.symbol, c.signature, c.doc, c.snippet
             FROM code_chunks c
             LEFT JOIN code_vectors v ON v.chunk_id = c.id
             WHERE c.project_root = ?1 AND v.chunk_id IS NULL
             LIMIT ?2",
        ) else {
            return 0;
        };
        let Ok(rows) = stmt.query_map(rusqlite::params![proj_key, batch_limit as i64], |row| {
            let id: i64 = row.get(0)?;
            let fp: String = row.get(1)?;
            let sym: String = row.get(2)?;
            let sig: String = row.get(3)?;
            let doc: String = row.get(4)?;
            let snip: String = row.get(5)?;
            let text = format!("{} {} {} {} {}", fp, sym, sig, doc, snip);
            Ok((id, text))
        }) else {
            return 0;
        };
        for r in rows.flatten() {
            pending.push(r);
        }
    }
    if pending.is_empty() {
        return 0;
    }
    let mut embedded = 0usize;
    if let Ok(tx) = conn.transaction() {
        if let Ok(mut ins) = tx.prepare(
            "INSERT OR REPLACE INTO code_vectors (chunk_id, project_root, embedding) VALUES (?1, ?2, ?3)",
        ) {
            for (id, text) in pending {
                if yield_if_busy && !crate::projects::is_system_idle(0) {
                    break;
                }
                if let Ok(vec) = crate::embeddings::embed_text(&text) {
                    let blob = crate::embeddings::encode_f32_blob(&vec);
                    if ins.execute(rusqlite::params![id, proj_key, blob]).is_ok() {
                        embedded += 1;
                    }
                }
            }
        }
        let _ = tx.commit();
    }
    embedded
}

fn vector_search_chunks(
    conn: &rusqlite::Connection,
    proj_key: &str,
    query: &str,
    top_k: usize,
) -> Vec<CodeSearchResult> {
    let Ok(q_vec) = crate::embeddings::embed_text(query) else {
        return Vec::new();
    };
    let mut scored: Vec<(i64, f32)> = Vec::new();
    {
        let Ok(mut stmt) = conn.prepare(
            "SELECT chunk_id, embedding FROM code_vectors WHERE project_root = ?1",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([proj_key], |row| {
            let cid: i64 = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((cid, blob))
        }) else {
            return Vec::new();
        };
        for (cid, blob) in rows.flatten() {
            let v = crate::embeddings::decode_f32_blob(&blob);
            let sim = crate::embeddings::cosine_similarity(&q_vec, &v);
            if sim > 0.15 {
                scored.push((cid, sim));
            }
        }
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(top_k);

    let mut out = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT file_path, symbol, kind, start_line, end_line, signature, doc, snippet
         FROM code_chunks WHERE id = ?1",
    ) {
        for (cid, sim) in scored {
            if let Ok(item) = stmt.query_row([cid], |row| {
                let sym_raw: String = row.get(1)?;
                Ok(CodeSearchResult {
                    file: row.get(0)?,
                    symbol: if sym_raw.is_empty() { None } else { Some(sym_raw) },
                    kind: row.get(2)?,
                    start_line: row.get::<_, i64>(3)?.max(1) as usize,
                    end_line: row.get::<_, i64>(4)?.max(1) as usize,
                    signature: row.get(5)?,
                    doc: row.get(6)?,
                    snippet: row.get(7)?,
                    score: sim,
                })
            }) {
                out.push(item);
            }
        }
    }
    out
}

/// QMD-style Reciprocal Rank Fusion (RRF) combining BM25 lexical hits + Candle vector hits.
fn rrf_fuse_results(
    bm25: Vec<CodeSearchResult>,
    vec_hits: Vec<CodeSearchResult>,
    limit: usize,
) -> Vec<CodeSearchResult> {
    const K: f32 = 60.0;
    let mut fused: HashMap<(String, usize, usize), (CodeSearchResult, f32)> = HashMap::new();

    for (rank, item) in bm25.into_iter().enumerate() {
        let key = (item.file.clone(), item.start_line, item.end_line);
        let rrf = 1.0 / (K + (rank as f32) + 1.0);
        fused
            .entry(key)
            .and_modify(|(_, s)| *s += rrf)
            .or_insert((item, rrf));
    }
    for (rank, item) in vec_hits.into_iter().enumerate() {
        let key = (item.file.clone(), item.start_line, item.end_line);
        let rrf = 1.0 / (K + (rank as f32) + 1.0);
        fused
            .entry(key)
            .and_modify(|(_, s)| *s += rrf)
            .or_insert((item, rrf));
    }

    let mut out: Vec<CodeSearchResult> = fused
        .into_values()
        .map(|(mut item, score)| {
            item.score = score * 100.0;
            item
        })
        .collect();
    out.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    out.truncate(limit);
    out
}

/// Complexity-aware smart code search:
/// - Level 1 (small projects): fast in-memory direct scan (zero SQLite disk overhead)
/// - Level 2 (medium/large projects): persistent incremental SQLite FTS5 index with BM25 ranking
/// - Hybrid Vector Semantic Search (when enabled & model downloaded): QMD-style BM25 + Candle Vector RRF fusion
pub fn smart_code_search(root: &Path, query: &str, limit: usize) -> SmartSearchReport {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let scan = scan_project_stats(&canonical);
    let tier = classify_project_scale(scan.file_count, scan.total_bytes);
    let semantic_on = crate::embeddings::is_semantic_active();

    if tier == ProjectComplexityTier::Level2Large {
        if let Ok((changed_files, bm25_results)) = sync_and_search_sqlite_fts5(&canonical, &scan, query, limit) {
            if semantic_on {
                if let Ok(mut conn) = open_code_index_db() {
                    let proj_key = canonical.to_string_lossy().replace('\\', "/");
                    sync_missing_vectors(&mut conn, &proj_key, 64, false);
                    let vec_hits = vector_search_chunks(&conn, &proj_key, query, limit.max(1) * 4);
                    if !vec_hits.is_empty() {
                        let fused = rrf_fuse_results(bm25_results.clone(), vec_hits, limit);
                        if !fused.is_empty() {
                            return SmartSearchReport {
                                tier,
                                file_count: scan.file_count,
                                total_bytes: scan.total_bytes,
                                changed_files,
                                hybrid_used: true,
                                results: fused,
                            };
                        }
                    }
                }
            }
            if !bm25_results.is_empty() {
                return SmartSearchReport {
                    tier,
                    file_count: scan.file_count,
                    total_bytes: scan.total_bytes,
                    changed_files,
                    hybrid_used: false,
                    results: bm25_results,
                };
            }
        }
    }

    // Level 1 (or fallback when FTS5 yields 0 hits / errors): in-memory BM25 index
    let index = get_or_build_cached_index(&canonical);
    let results = index.search(query, limit);
    SmartSearchReport {
        tier,
        file_count: scan.file_count,
        total_bytes: scan.total_bytes,
        changed_files: 0,
        hybrid_used: false,
        results,
    }
}

static IDLE_INDEXER_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const IDLE_INDEX_MIN_IDLE_MS: u64 = 30_000;
const IDLE_INDEX_BATCH_SIZE: usize = 16;

fn run_idle_index_step() -> bool {
    if !crate::embeddings::is_semantic_active() || !crate::projects::is_system_idle(IDLE_INDEX_MIN_IDLE_MS) {
        return false;
    }
    let mut sessions = crate::sessions::sessions_read_index();
    sessions.retain(|m| !m.archived);
    sessions.sort_by(|a, b| b.updated_ms.cmp(&a.updated_ms));

    let mut seen_roots = std::collections::HashSet::new();
    for m in sessions {
        if !crate::projects::is_system_idle(IDLE_INDEX_MIN_IDLE_MS) {
            return false;
        }
        let proj_path = crate::projects::session_project_path(&m.id);
        if !proj_path.exists() || !proj_path.is_dir() {
            continue;
        }
        let canonical = proj_path.canonicalize().unwrap_or(proj_path);
        if !seen_roots.insert(canonical.clone()) {
            continue;
        }
        let scan = scan_project_stats(&canonical);
        if scan.file_count == 0
            || classify_project_scale(scan.file_count, scan.total_bytes) != ProjectComplexityTier::Level2Large
        {
            continue;
        }
        if let Ok((mut conn, proj_key, _changed)) = sync_sqlite_chunks_only(&canonical, &scan) {
            let embedded = sync_missing_vectors(&mut conn, &proj_key, IDLE_INDEX_BATCH_SIZE, true);
            if embedded > 0 {
                // Embedded a gentle batch; return true so loop yields briefly then continues if still idle
                return true;
            }
        }
    }
    false
}

/// Starts the low-priority background Idle Indexing loop for remaining & modified code chunks.
pub fn start_idle_indexing_engine() {
    if IDLE_INDEXER_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    if tokio::runtime::Handle::try_current().is_err() {
        return;
    }
    tokio::spawn(async {
        loop {
            let sleep_secs = if crate::embeddings::is_semantic_active()
                && crate::projects::is_system_idle(IDLE_INDEX_MIN_IDLE_MS)
            {
                let did_work = tokio::task::spawn_blocking(run_idle_index_step)
                    .await
                    .unwrap_or(false);
                if did_work { 4 } else { 45 }
            } else {
                20
            };
            tokio::time::sleep(std::time::Duration::from_secs(sleep_secs)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static TEST_ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn small_project_routes_to_level1_and_finds_symbol() {
        let _g = TEST_ENV_LOCK.lock().unwrap();
        let tmp = std::env::temp_dir().join(format!("decia_idx_small_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        fs::write(
            tmp.join("auth.rs"),
            "/// Verifies user session token\npub fn verify_session_token(tok: &str) -> bool {\n    !tok.is_empty()\n}\n",
        )
        .unwrap();

        let report = smart_code_search(&tmp, "verify_session_token", 5);
        assert_eq!(report.tier, ProjectComplexityTier::Level1Small);
        assert_eq!(report.file_count, 1);
        assert!(!report.results.is_empty());
        assert_eq!(report.results[0].symbol.as_deref(), Some("verify_session_token"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn large_project_routes_to_level2_sqlite_fts5_and_updates_incrementally() {
        let _g = TEST_ENV_LOCK.lock().unwrap();
        let base = std::env::temp_dir().join(format!("decia_idx_large_{}", std::process::id()));
        let proj = base.join("repo");
        let data = base.join("data");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&proj).unwrap();
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("DECIA_DATA_DIR", &data);

        // Create 130 small Rust files (> LEVEL2_FILE_THRESHOLD)
        for i in 0..130 {
            let content = if i == 77 {
                "/// Handles quantum payment settlement\npub fn settle_quantum_invoice(id: u64) -> bool { id > 0 }\n".to_string()
            } else {
                format!("pub fn helper_func_{}() -> usize {{ {} }}\n", i, i)
            };
            fs::write(proj.join(format!("mod_{}.rs", i)), content).unwrap();
        }

        // First search: builds persistent SQLite FTS5 index
        let r1 = smart_code_search(&proj, "settle_quantum_invoice", 5);
        assert_eq!(r1.tier, ProjectComplexityTier::Level2Large);
        assert_eq!(r1.file_count, 130);
        assert_eq!(r1.changed_files, 130);
        assert!(!r1.results.is_empty());
        assert_eq!(r1.results[0].symbol.as_deref(), Some("settle_quantum_invoice"));
        assert!(data.join("code_index.db").exists());

        // Second search without edits: 0 files re-indexed
        let r2 = smart_code_search(&proj, "settle_quantum_invoice", 5);
        assert_eq!(r2.tier, ProjectComplexityTier::Level2Large);
        assert_eq!(r2.changed_files, 0);
        assert!(!r2.results.is_empty());

        // Modify 1 file: only 1 file re-indexed incrementally
        fs::write(
            proj.join("mod_12.rs"),
            "pub fn hyper_cache_invalidation() -> bool { true }\n",
        )
        .unwrap();
        let r3 = smart_code_search(&proj, "hyper_cache_invalidation", 5);
        assert_eq!(r3.tier, ProjectComplexityTier::Level2Large);
        assert_eq!(r3.changed_files, 1);
        assert!(!r3.results.is_empty());
        assert_eq!(r3.results[0].symbol.as_deref(), Some("hyper_cache_invalidation"));

        std::env::remove_var("DECIA_DATA_DIR");
        let _ = fs::remove_dir_all(&base);
    }
}
