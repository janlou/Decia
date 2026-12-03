use std::fs;
use std::path::Path;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SymbolMatch {
    pub name: String,
    pub kind: String, // "function", "class", "struct", "type"
    pub file: String,
    pub line: usize,
    pub preview: String,
}

/// Supported file extensions for structural code scanning
const CODE_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "ts", "tsx", "jsx", "go", "c", "cpp", "h", "hpp",
    "php", "rb", "java", "cs", "sh", "lua", "swift", "kt",
];

/// Scan a single file for definition patterns (0 tokens, pure Rust)
pub fn scan_file_for_symbols(path: &Path, sought: Option<&str>) -> Vec<SymbolMatch> {
    let mut results = Vec::new();
    let ext = match path.extension().and_then(|e| e.to_str()) {
        Some(e) => e.to_lowercase(),
        None => return results,
    };

    if !CODE_EXTENSIONS.contains(&ext.as_str()) {
        return results;
    }

    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return results,
    };

    let path_str = path.to_string_lossy().to_string();
    let sought_lower = sought.map(|s| s.trim().to_lowercase());

    for (idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') || trimmed.starts_with("/*") {
            continue;
        }

        if let Some((kind, name)) = parse_symbol_definition(trimmed, &ext) {
            let matches = match &sought_lower {
                Some(q) => name.to_lowercase().contains(q),
                None => true,
            };

            if matches {
                results.push(SymbolMatch {
                    name,
                    kind: kind.to_string(),
                    file: path_str.clone(),
                    line: idx + 1,
                    preview: trimmed.chars().take(120).collect(),
                });
            }
        }
    }

    results
}

/// Parse symbol definition patterns for multiple programming languages
fn parse_symbol_definition(line: &str, ext: &str) -> Option<(&'static str, String)> {
    match ext {
        "py" => {
            if let Some(rest) = line.strip_prefix("def ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = line.strip_prefix("class ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("class", name)); }
            }
        }
        "rs" => {
            let stripped = line.strip_prefix("pub ").unwrap_or(line);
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
                // handle (receiver) Method()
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
        "c" | "cpp" | "h" | "hpp" => {
            if let Some(rest) = line.strip_prefix("class ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("class", name)); }
            } else if let Some(rest) = line.strip_prefix("struct ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("struct", name)); }
            }
        }
        "php" => {
            let stripped = line.strip_prefix("public ").unwrap_or(line);
            let stripped = stripped.strip_prefix("protected ").unwrap_or(stripped);
            let stripped = stripped.strip_prefix("private ").unwrap_or(stripped);
            let stripped = stripped.strip_prefix("static ").unwrap_or(stripped);
            if let Some(rest) = stripped.strip_prefix("function ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("function", name)); }
            } else if let Some(rest) = stripped.strip_prefix("class ") {
                let name = extract_ident(rest);
                if !name.is_empty() { return Some(("class", name)); }
            }
        }
        _ => {}
    }
    None
}

/// Extract identifier characters from the beginning of a string
fn extract_ident(s: &str) -> String {
    s.trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// Scan a directory recursively for symbols (capped at 500 files to remain instantaneous)
pub fn locate_symbol_in_dir(root: &Path, symbol_name: &str) -> Vec<SymbolMatch> {
    let mut matches = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut files_checked = 0;

    while let Some(dir) = stack.pop() {
        if files_checked >= 500 {
            break;
        }

        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };

        for entry in entries.flatten() {
            let p = entry.path();
            let leaf = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if leaf.starts_with('.') || leaf == "node_modules" || leaf == "target" || leaf == "dist" || leaf == "build" || leaf == "vendor" {
                continue;
            }

            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                files_checked += 1;
                let found = scan_file_for_symbols(&p, Some(symbol_name));
                matches.extend(found);
                if matches.len() >= 20 {
                    return matches;
                }
            }
        }
    }

    matches
}
