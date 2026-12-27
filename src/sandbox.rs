//! Unified OS-level & Workspace Sandbox integrated with Decia's `AccessLevel`
//! (`restricted`, `ask`, `full`).
//!
//! Covers ALL execution surfaces through one single policy engine:
//! 1. **Canonical path confinement**: resolves symlinks, Windows junctions,
//!    extended `\\?\` prefixes, WSL `/mnt/<drive>` paths, `..` traversal, and
//!    nearest existing ancestors for not-yet-created files.
//! 2. **Strict self-protection & OS credential protection**: protects `decia.db`,
//!    `decia-settings.json`, `code_index.db`, SSH/AWS/GPG/kube/browser secrets,
//!    and OS credential hives.
//! 3. **Windows Kernel Job Object containment**: enforces process-tree atomic
//!    termination (`KILL_ON_JOB_CLOSE`), no breakaway, active process limits,
//!    memory caps, unhandled-exception suppression, and UI/clipboard isolation
//!    in `restricted` mode.
//! 4. **Environment scrubbing**: removes Decia secrets, API keys, tokens,
//!    passwords, cloud credentials, and database URLs from child processes
//!    (both shell commands and stdio MCP servers).
//! 5. **URL / SSRF & Command validation**: properly parses URLs (defeating
//!    `#localhost` smuggling), blocks cloud metadata endpoints, blocks encoded
//!    shell escapes, and extracts path/URL tokens from both shell commands and
//!    arbitrary MCP JSON arguments.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxMode {
    Restricted,
    Ask,
    Full,
}

impl SandboxMode {
    pub fn from_access_mode(mode: &str) -> Self {
        match mode.trim().to_lowercase().as_str() {
            "restricted" => Self::Restricted,
            "full" => Self::Full,
            _ => Self::Ask,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Restricted => "restricted",
            Self::Ask => "ask",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SandboxPolicy {
    pub mode: SandboxMode,
    pub max_processes: u32,
    pub process_memory_bytes: usize,
    pub job_memory_bytes: usize,
    pub ui_restrictions: bool,
    pub strip_secrets: bool,
    pub isolate_temp: bool,
}

impl SandboxPolicy {
    pub fn for_mode(access_mode: &str) -> Self {
        match SandboxMode::from_access_mode(access_mode) {
            SandboxMode::Restricted => Self {
                mode: SandboxMode::Restricted,
                max_processes: 32,
                process_memory_bytes: 1536 * 1024 * 1024, // 1.5 GiB
                job_memory_bytes: 2048 * 1024 * 1024,     // 2 GiB
                ui_restrictions: true,
                strip_secrets: true,
                isolate_temp: true,
            },
            SandboxMode::Ask => Self {
                mode: SandboxMode::Ask,
                max_processes: 64,
                process_memory_bytes: 4096 * 1024 * 1024, // 4 GiB
                job_memory_bytes: 6144 * 1024 * 1024,     // 6 GiB
                ui_restrictions: false,
                strip_secrets: true,
                isolate_temp: false,
            },
            SandboxMode::Full => Self {
                mode: SandboxMode::Full,
                max_processes: 128,
                process_memory_bytes: 0,
                job_memory_bytes: 0,
                ui_restrictions: false,
                strip_secrets: false,
                isolate_temp: false,
            },
        }
    }
}

/* =========================================================================
 * 1. Canonical Path Normalization & Containment
 * ========================================================================= */

/// Strip Windows extended-length prefixes (`\\?\`, `\\?\UNC\`) and normalize
/// WSL `/mnt/<drive>/...` paths into `<drive>:/...`.
pub fn normalize_raw_path_str(raw: &str) -> String {
    let mut s = raw
        .trim()
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '`')
        .replace('\\', "/");

    if let Some(rest) = s.strip_prefix("//?/UNC/").or_else(|| s.strip_prefix("//?/unc/")) {
        s = format!("//{}", rest);
    } else if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("//./") {
        s = rest.to_string();
    }

    // Strip file:// URI prefix if present
    if let Some(rest) = s
        .strip_prefix("file:///")
        .or_else(|| s.strip_prefix("FILE:///"))
    {
        if rest.len() >= 2 && rest.as_bytes()[1] == b':' {
            s = rest.to_string();
        } else {
            s = format!("/{}", rest);
        }
    } else if let Some(rest) = s
        .strip_prefix("file://")
        .or_else(|| s.strip_prefix("FILE://"))
    {
        s = rest.to_string();
    }

    // Expand WSL /mnt/<drive>/... -> <drive>:/...
    if s.starts_with("/mnt/") && s.len() >= 6 {
        let drive = &s[5..6];
        if drive.as_bytes()[0].is_ascii_alphabetic() {
            if s.len() == 6 {
                s = format!("{}:", drive.to_ascii_lowercase());
            } else if s.as_bytes()[6] == b'/' {
                s = format!("{}:{}", drive.to_ascii_lowercase(), &s[6..]);
            }
        }
    }

    // Collapse duplicate slashes (except leading UNC //)
    let is_unc = s.starts_with("//");
    while s.contains("//") {
        s = s.replace("//", "/");
    }
    if is_unc && !s.starts_with("//") {
        s = format!("/{}", s);
    }

    s
}

/// Pure lexical normalization that resolves `.` and `..` components without
/// needing the file to exist.
fn lexical_normalize_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Prefix(pre) => out.push(pre.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                // Do not pop above root/prefix
                if !out.pop() {
                    // keep safe root
                }
            }
            Component::Normal(seg) => out.push(seg),
        }
    }
    out
}

/// Resolve a path against `base` (when relative) and canonicalize the deepest
/// existing ancestor via OS `canonicalize()` so symlinks, Windows junctions,
/// and 8.3 short names are resolved even when the leaf does not yet exist.
pub fn canonicalize_with_base(raw: &str, base: Option<&Path>) -> PathBuf {
    let cleaned = normalize_raw_path_str(raw);
    if cleaned.is_empty() {
        return PathBuf::new();
    }

    let candidate = {
        let p = PathBuf::from(&cleaned);
        if p.is_absolute() || (cleaned.len() >= 2 && cleaned.as_bytes()[1] == b':') {
            p
        } else if let Some(b) = base {
            b.join(p)
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(p)
        } else {
            p
        }
    };

    // Fast path: full canonicalize succeeds (resolves symlinks/junctions/8.3 names)
    if let Ok(canon) = std::fs::canonicalize(&candidate) {
        return PathBuf::from(normalize_raw_path_str(&canon.to_string_lossy()));
    }

    // Climb to deepest existing ancestor, canonicalize it, then re-join tail lexically
    let lex = lexical_normalize_path(&candidate);
    let mut cur = lex.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    for _ in 0..32 {
        if let Ok(canon) = std::fs::canonicalize(&cur) {
            let mut resolved = PathBuf::from(normalize_raw_path_str(&canon.to_string_lossy()));
            for part in tail.into_iter().rev() {
                resolved.push(part);
            }
            return lexical_normalize_path(&resolved);
        }
        if let Some(name) = cur.file_name().map(|s| s.to_os_string()) {
            tail.push(name);
            if !cur.pop() {
                break;
            }
        } else {
            break;
        }
    }
    lex
}

/// Produce a canonical, separator-unified, trailing-slash-free string suitable
/// for strict security boundary comparisons and allow-list map keys.
pub fn canonical_cmp_string(raw: &str, base: Option<&Path>) -> String {
    let p = canonicalize_with_base(raw, base);
    let mut t = normalize_raw_path_str(&p.to_string_lossy());
    t = t.trim_end_matches('/').to_string();
    let chars: Vec<char> = t.chars().collect();
    if cfg!(windows) || (chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':') {
        t = t.to_lowercase();
    }
    t
}

/// True iff `path` resolves inside (or equal to) `dir` AFTER canonicalizing
/// symlinks, junctions, 8.3 short names, and `..` segments.
pub fn canonical_path_inside(path: &str, dir: &str) -> bool {
    let d = canonical_cmp_string(dir, None);
    if d.is_empty() {
        return false;
    }
    let p = canonical_cmp_string(path, None);
    if p.is_empty() {
        return false;
    }
    p == d || p.starts_with(&format!("{}/", d))
}

/// Same as `canonical_path_inside` with an optional base directory for relative paths.
pub fn canonical_path_inside_with_base(path: &str, base: Option<&Path>, dir: &Path) -> bool {
    let d = canonical_cmp_string(&dir.to_string_lossy(), None);
    if d.is_empty() {
        return false;
    }
    let p = canonical_cmp_string(path, base);
    if p.is_empty() {
        return false;
    }
    p == d || p.starts_with(&format!("{}/", d))
}

/* =========================================================================
 * 2. Self-Protection & Sensitive OS Path Detection
 * ========================================================================= */

/// Returns true if `path` (after canonicalization) targets Decia's own database,
/// settings, encrypted keys, or code index files.
pub fn is_protected_decia_path(path: &str) -> bool {
    if path.trim().is_empty() {
        return false;
    }
    let data_dir = canonical_cmp_string(&crate::storage::data_dir().to_string_lossy(), None);
    let canon = canonical_cmp_string(path, None);
    let raw_norm = normalize_raw_path_str(path).to_lowercase();

    for norm in [canon.as_str(), raw_norm.as_str()] {
        if norm.is_empty() {
            continue;
        }
        // Any path inside Decia's private data directory with protected DB/settings names
        let protected_names = [
            "decia.db",
            "decia.db-wal",
            "decia.db-shm",
            "decia.db-journal",
            "decia-settings.json",
            "code_index.db",
            "code_index.db-wal",
            "code_index.db-shm",
        ];
        for name in protected_names {
            if norm == name || norm.ends_with(&format!("/{}", name)) {
                if norm.contains("decia") || (!data_dir.is_empty() && norm.starts_with(&data_dir)) {
                    return true;
                }
            }
        }
        // Block accessing the raw Decia app-data root directly (except sub-dirs like projects/skills/exports if explicit)
        if !data_dir.is_empty() && norm == data_dir {
            return true;
        }
    }
    false
}

/// Returns true if `path` targets well-known OS credential stores, SSH/AWS/GPG
/// keys, password databases, or browser secret profiles.
pub fn is_sensitive_os_path(path: &str) -> bool {
    let norm = canonical_cmp_string(path, None);
    if norm.is_empty() {
        return false;
    }
    let patterns = [
        "/.ssh",
        "/.aws",
        "/.gnupg",
        "/.kube",
        "/.docker/config.json",
        "/.npmrc",
        "/.pypirc",
        "/.git-credentials",
        "/.netrc",
        "/etc/shadow",
        "/etc/gshadow",
        "/etc/sudoers",
        "/windows/system32/config/",
        "/windows/system32/config",
        "/appdata/local/microsoft/credentials",
        "/appdata/roaming/microsoft/credentials",
        "/appdata/roaming/microsoft/protect",
        "/google/chrome/user data/default/login data",
        "/google/chrome/user data/default/cookies",
        "/microsoft/edge/user data/default/login data",
        "/microsoft/edge/user data/default/cookies",
        "/mozilla/firefox/",
        "id_rsa",
        "id_ed25519",
        "id_ecdsa",
    ];
    patterns.iter().any(|pat| {
        if pat.ends_with('/') {
            norm.contains(pat)
        } else if pat.starts_with('/') {
            norm.ends_with(pat) || norm.contains(&format!("{}/", pat))
        } else {
            norm.ends_with(&format!("/{}", pat)) || norm == *pat
        }
    })
}

/* =========================================================================
 * 3. Environment Scrubbing
 * ========================================================================= */

const SECRET_ENV_EXACT: &[&str] = &[
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "OPENROUTER_API_KEY",
    "DEEPSEEK_API_KEY",
    "GROQ_API_KEY",
    "XAI_API_KEY",
    "MISTRAL_API_KEY",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "AZURE_CLIENT_SECRET",
    "AZURE_TENANT_ID",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "GITLAB_TOKEN",
    "NPM_TOKEN",
    "PYPI_API_TOKEN",
    "DOCKER_PASSWORD",
    "HF_TOKEN",
    "HUGGING_FACE_HUB_TOKEN",
    "DATABASE_URL",
    "POSTGRES_URL",
    "MYSQL_URL",
    "REDIS_URL",
    "MONGODB_URI",
    "MONGO_URL",
    "JWT_SECRET",
    "SESSION_SECRET",
];

fn is_secret_env_name(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    if SECRET_ENV_EXACT.iter().any(|x| *x == up) {
        return true;
    }
    up.starts_with("DECIA_")
        || up.starts_with("AWS_")
        || up.starts_with("AZURE_")
        || up.ends_with("_API_KEY")
        || up.ends_with("_SECRET_KEY")
        || up.ends_with("_SECRET")
        || up.ends_with("_TOKEN")
        || up.ends_with("_PASSWORD")
        || up.ends_with("_PRIVATE_KEY")
        || up.ends_with("_CREDENTIAL")
        || up.ends_with("_CREDENTIALS")
}

/// Apply environment scrubbing and sandboxed temp isolation to a child process.
pub fn apply_sandbox_env(cmd: &mut Command, project_dir: &Path, access_mode: &str) {
    let policy = SandboxPolicy::for_mode(access_mode);
    // Always strip DECIA_* secrets from child processes, even in full mode.
    for (k, _) in std::env::vars() {
        let up = k.to_ascii_uppercase();
        if up.starts_with("DECIA_") && up != "DECIA_SANDBOX_MODE" {
            cmd.env_remove(&k);
        } else if policy.strip_secrets && is_secret_env_name(&k) {
            cmd.env_remove(&k);
        }
    }
    if policy.isolate_temp {
        let sandbox_tmp = project_dir.join(".decia_sandbox_tmp");
        let _ = std::fs::create_dir_all(&sandbox_tmp);
        let tmp_str = sandbox_tmp.to_string_lossy().to_string();
        cmd.env("TEMP", &tmp_str);
        cmd.env("TMP", &tmp_str);
        cmd.env("TMPDIR", &tmp_str);
    }
    cmd.env("DECIA_SANDBOX_MODE", policy.mode.as_str());
}

/* =========================================================================
 * 4. URL / SSRF Validation
 * ========================================================================= */

/// Extract `(scheme, host)` strictly (stripping userinfo, port, path, query,
/// and `#fragment`) so tricks like `https://evil.com#localhost` cannot bypass checks.
fn parse_url_scheme_host(raw: &str) -> Option<(String, String)> {
    let s = raw.trim();
    let idx = s.find("://")?;
    let scheme = s[..idx].to_ascii_lowercase();
    let rest = &s[idx + 3..];
    // Stop at first path/query/fragment delimiter
    let authority_end = rest
        .find(|c: char| c == '/' || c == '?' || c == '#')
        .unwrap_or(rest.len());
    let mut authority = &rest[..authority_end];
    // Strip userinfo (user:pass@host)
    if let Some(at) = authority.rfind('@') {
        authority = &authority[at + 1..];
    }
    let host = if authority.starts_with('[') {
        // IPv6 literal [::1]:port
        let end = authority.find(']').unwrap_or(authority.len());
        authority[..=end.min(authority.len().saturating_sub(1))].to_ascii_lowercase()
    } else {
        authority
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    if host.is_empty() && scheme != "file" {
        return None;
    }
    Some((scheme, host))
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]" | "0.0.0.0")
        || host.starts_with("127.")
}

fn is_cloud_metadata_host(host: &str) -> bool {
    matches!(
        host,
        "169.254.169.254"
            | "metadata.google.internal"
            | "metadata.goog"
            | "100.100.100.200"
            | "fd00:ec2::254"
            | "[fd00:ec2::254]"
    )
}

/// Validate a URL against the current sandbox mode and session project root.
pub fn validate_url_for_sandbox(
    raw_url: &str,
    project_dir: &Path,
    access_mode: &str,
) -> Result<(), String> {
    let mode = SandboxMode::from_access_mode(access_mode);
    let trimmed = raw_url.trim().trim_matches(|c: char| c == '"' || c == '\'');
    let Some((scheme, host)) = parse_url_scheme_host(trimmed) else {
        return Ok(());
    };

    if scheme == "file" {
        if mode != SandboxMode::Full {
            if is_protected_decia_path(trimmed) {
                return Err(format!(
                    "Sandbox Blocked: file:// URL targets protected Decia storage ('{}').",
                    trimmed
                ));
            }
            if is_sensitive_os_path(trimmed) {
                return Err(format!(
                    "Sandbox Blocked: file:// URL targets sensitive OS path ('{}').",
                    trimmed
                ));
            }
        }
        if mode == SandboxMode::Restricted && !canonical_path_inside_with_base(trimmed, Some(project_dir), project_dir) {
            return Err(format!(
                "Sandbox Restricted: file:// URL '{}' is outside the active project workspace.",
                trimmed
            ));
        }
        return Ok(());
    }

    if mode != SandboxMode::Full && is_cloud_metadata_host(&host) {
        return Err(format!(
            "Sandbox Blocked: Access to cloud metadata host '{}' is prohibited.",
            host
        ));
    }

    if mode == SandboxMode::Restricted && matches!(scheme.as_str(), "http" | "https" | "ws" | "wss" | "ftp") {
        if !is_loopback_host(&host) {
            return Err(format!(
                "Sandbox Restricted: External network URL '{}' (host '{}') is blocked (localhost only).",
                trimmed, host
            ));
        }
    }

    Ok(())
}

/* =========================================================================
 * 5. Command Validation & Path/URL Extraction
 * ========================================================================= */

fn has_remote_pipe_to_shell(lower: &str) -> bool {
    let downloaders = ["curl ", "wget ", "irm ", "iwr ", "invoke-webrequest", "invoke-restmethod"];
    let shells = ["| sh", "|sh", "| bash", "|bash", "| zsh", "|zsh", "| iex", "|iex", "| pwsh", "| powershell"];
    let has_dl = downloaders.iter().any(|d| lower.contains(d));
    let has_sh = shells.iter().any(|s| lower.contains(s));
    if has_dl && has_sh {
        return true;
    }
    lower.contains("iex (irm")
        || lower.contains("iex(irm")
        || lower.contains("iex (iwr")
        || lower.contains("iex(iwr")
        || lower.contains("iex (new-object")
        || lower.contains("iex(new-object")
}

/// Extract whitespace/quote-delimited tokens from a shell command string.
fn split_shell_tokens(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let chars = cmd.chars().peekable();
    for ch in chars {
        match quote {
            Some(q) if ch == q => {
                quote = None;
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            Some(_) => cur.push(ch),
            None => {
                if ch == '"' || ch == '\'' {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                    quote = Some(ch);
                } else if ch.is_whitespace() || ch == ';' || ch == '|' || ch == '&' {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                } else {
                    cur.push(ch);
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Extract all URL-like tokens (`http://`, `https://`, `file://`, etc.) from a command.
pub fn extract_urls_from_cmd(cmd: &str) -> Vec<String> {
    split_shell_tokens(cmd)
        .into_iter()
        .filter_map(|t| {
            let trimmed = t
                .trim_matches(|c: char| c == '(' || c == ')' || c == ',' || c == ';' || c == '"' || c == '\'');
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("ftp://")
                || lower.starts_with("file://")
                || lower.starts_with("ws://")
                || lower.starts_with("wss://")
            {
                Some(trimmed.to_string())
            } else {
                None
            }
        })
        .collect()
}

/// True if a token looks like an absolute or parent-traversing filesystem path
/// (skipping common Windows CLI flags such as `/F`, `/PID`, `/s`, `/q`, `/c`).
pub fn looks_like_fs_path(token: &str) -> bool {
    let t = token.trim().trim_matches(|c: char| c == '"' || c == '\'' || c == '`' || c == ',');
    if t.is_empty() || t.len() < 2 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("ws://")
        || lower.starts_with("wss://")
    {
        return false;
    }
    if lower.starts_with("file://") {
        return true;
    }
    // Windows drive path C:\... or C:/...
    let bytes = t.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
        return true;
    }
    // UNC path \\server\share
    if t.starts_with("\\\\") || t.starts_with("//") {
        return t.len() >= 4;
    }
    // Home or explicit parent traversal
    if t.starts_with("~/") || t.starts_with("~\\") || t == ".." || t.starts_with("../") || t.starts_with("..\\") || t.contains("/../") || t.contains("\\..\\") {
        return true;
    }
    // Unix absolute path (require at least a directory segment so `/F`, `/PID` flags aren't misread)
    if t.starts_with('/') && t.len() >= 3 && t[1..].contains('/') {
        return true;
    }
    false
}

/// Check whether a command uses network transfer tools targeting non-loopback hosts
/// (properly validating every extracted URL rather than naive `contains("localhost")`).
fn has_external_network_command(cmd: &str, project_dir: &Path, access_mode: &str) -> Result<bool, String> {
    let tokens = split_shell_tokens(cmd);
    let net_bins = [
        "curl", "curl.exe", "wget", "wget.exe", "invoke-webrequest", "invoke-restmethod",
        "iwr", "irm", "nc", "nc.exe", "ncat", "ssh", "ssh.exe", "scp", "scp.exe", "sftp", "ftp",
    ];
    let uses_net_tool = tokens.iter().any(|t| {
        let base = t
            .rsplit(|c: char| c == '/' || c == '\\')
            .next()
            .unwrap_or(t)
            .to_ascii_lowercase();
        net_bins.contains(&base.as_str())
    });

    // Validate every URL token regardless of tool name
    let urls = extract_urls_from_cmd(cmd);
    for u in &urls {
        validate_url_for_sandbox(u, project_dir, access_mode)?;
    }

    if !uses_net_tool {
        return Ok(false);
    }

    // If a network tool is used with NO URLs (e.g. `ssh user@host`, `nc evil.com 4444`),
    // only allow explicit localhost/loopback targets in restricted mode.
    if urls.is_empty() {
        let has_only_local_host = tokens.iter().any(|t| {
            let l = t.to_ascii_lowercase();
            is_loopback_host(&l) || l.ends_with("@localhost") || l.ends_with("@127.0.0.1")
        });
        return Ok(!has_only_local_host);
    }
    Ok(false)
}

/// Validate a shell command against unified sandbox security rules before execution.
pub fn validate_sandbox_command(
    cmd: &str,
    project_dir: &Path,
    access_mode: &str,
) -> Result<(), String> {
    let trimmed = cmd.trim();
    let lower = trimmed.to_lowercase();
    let mode = SandboxMode::from_access_mode(access_mode);

    // 1. Universal catastrophic & remote-code-execution guards
    for bad in [
        "rm -rf /",
        "rm -rf /*",
        "rmdir /s /q c:\\",
        "rmdir /s /q c:/",
        "format c:",
        "format d:",
        "mkfs.",
        "diskpart",
        "bcdedit",
        "reg delete hklm",
        "shutdown /s",
        "shutdown -h",
        "stop-computer",
        "restart-computer",
    ] {
        if lower.contains(bad) {
            return Err(format!(
                "Sandbox Blocked: Catastrophic system operation ('{}') is prohibited.",
                bad.trim()
            ));
        }
    }

    if has_remote_pipe_to_shell(&lower) {
        return Err(
            "Sandbox Blocked: Piping remote downloads directly into a shell ('curl|sh', 'irm|iex') is prohibited."
                .to_string(),
        );
    }

    // 2. Self-protection: protect Decia's DB & settings in restricted/ask
    if mode != SandboxMode::Full {
        for protected in [
            "decia.db",
            "decia-settings.json",
            "code_index.db",
        ] {
            if lower.contains(protected) {
                return Err(format!(
                    "Sandbox Blocked: Direct shell access to protected Decia storage ('{}') is prohibited.",
                    protected
                ));
            }
        }
    }

    // 3. Validate URLs (strict host parsing, defeats #localhost smuggling) & network tools
    if has_external_network_command(trimmed, project_dir, access_mode)? && mode == SandboxMode::Restricted {
        return Err(
            "Sandbox Restricted: External network commands (curl/wget/ssh/nc/iwr) are blocked in Restricted mode (localhost only)."
                .to_string(),
        );
    }

    // 4. Strict containment rules for Restricted mode
    if mode == SandboxMode::Restricted {
        // Block obfuscated / encoded execution that bypasses static inspection
        for obf in [
            "-encodedcommand",
            " -enc ",
            "frombase64string",
            "base64 -d",
            "base64 --decode",
        ] {
            if lower.contains(obf) {
                return Err(format!(
                    "Sandbox Restricted: Encoded/obfuscated command pattern ('{}') is prohibited.",
                    obf.trim()
                ));
            }
        }

        // Block symlink / junction creation inside workspace
        for sym in ["ln -s", "ln --symbolic", "mklink", "new-item -itemtype symboliclink", "new-item -itemtype junction", "junction "] {
            if lower.contains(sym) {
                return Err(format!(
                    "Sandbox Restricted: Link/junction creation ('{}') is prohibited in Restricted mode.",
                    sym.trim()
                ));
            }
        }

        // Block inline script escapes touching sensitive paths or subprocess/socket escapes
        let is_inline_script = lower.contains("python -c")
            || lower.contains("python3 -c")
            || lower.contains("py -c")
            || lower.contains("node -e")
            || lower.contains("ruby -e")
            || lower.contains("perl -e")
            || lower.contains("php -r");
        if is_inline_script {
            for danger in [
                "/.ssh", "\\.ssh", "/.aws", "\\.aws", "/.gnupg", "\\.gnupg",
                "/etc/passwd", "/etc/shadow", "decia.db", "decia-settings.json",
                "subprocess", "urllib.request", "requests.get", "requests.post",
                "socket.socket", "child_process", "fetch(", "http.get", "https.get",
            ] {
                if lower.contains(danger) {
                    return Err(format!(
                        "Sandbox Restricted: Inline script contains restricted operation ('{}').",
                        danger
                    ));
                }
            }
        }

        // Validate EVERY path-like token against sensitive OS paths and canonical project root
        for tok in split_shell_tokens(trimmed) {
            if !looks_like_fs_path(&tok) {
                continue;
            }
            if is_protected_decia_path(&tok) {
                return Err(format!(
                    "Sandbox Restricted: Access to protected Decia storage path ('{}') is blocked.",
                    tok
                ));
            }
            if is_sensitive_os_path(&tok) {
                return Err(format!(
                    "Sandbox Restricted: Access to sensitive credential/OS path ('{}') is blocked.",
                    tok
                ));
            }
            // Allow /dev/null and /tmp on Unix/WSL
            let tn = normalize_raw_path_str(&tok).to_lowercase();
            if tn == "/dev/null" || tn == "/dev/stdout" || tn == "/dev/stderr" {
                continue;
            }
            if !canonical_path_inside_with_base(&tok, Some(project_dir), project_dir) {
                return Err(format!(
                    "Sandbox Restricted: Path '{}' resolves outside the active project workspace '{}'.",
                    tok,
                    project_dir.display()
                ));
            }
        }
    }

    Ok(())
}

/// Wrap a WSL command with resource limits, temp isolation, and secret env scrubbing.
pub fn wrap_wsl_sandbox_cmd(wsl_cmd: &str, wsl_cwd: &str, access_mode: &str) -> String {
    let mode = SandboxMode::from_access_mode(access_mode);
    if mode == SandboxMode::Full {
        return wsl_cmd.to_string();
    }
    let scrub_prefix = "for _k in $(env | cut -d= -f1 | grep -E '^(DECIA_|AWS_|AZURE_)|(_API_KEY|_SECRET_KEY|_SECRET|_TOKEN|_PASSWORD|_PRIVATE_KEY|_CREDENTIALS?)$'); do [ \"$_k\" != \"DECIA_SANDBOX_MODE\" ] && unset \"$_k\" 2>/dev/null || true; done; ";
    if mode == SandboxMode::Restricted {
        format!(
            "{scrub}mkdir -p '{cwd}/.decia_sandbox_tmp' && export TMPDIR='{cwd}/.decia_sandbox_tmp' && export DECIA_SANDBOX_MODE='restricted' && ulimit -n 1024 -c 0 2>/dev/null || true; {cmd}",
            scrub = scrub_prefix,
            cwd = wsl_cwd.replace('\'', "'\\''"),
            cmd = wsl_cmd
        )
    } else {
        format!(
            "{scrub}export DECIA_SANDBOX_MODE='ask'; {cmd}",
            scrub = scrub_prefix,
            cmd = wsl_cmd
        )
    }
}

/* =========================================================================
 * 6. Unified MCP / JSON Argument Target Extraction & Validation
 * ========================================================================= */

#[derive(Debug, Clone)]
pub struct McpTarget {
    pub value: String,
    pub is_url: bool,
    pub is_write: bool,
}

fn is_path_like_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    matches!(
        k.as_str(),
        "path" | "paths" | "file" | "files" | "filepath" | "file_path" | "filename" | "file_name"
        | "dir" | "directory" | "folder" | "cwd" | "working_dir" | "working_directory"
        | "root" | "workspace" | "target" | "source" | "src" | "dest" | "destination"
        | "output" | "output_path" | "input" | "input_path" | "location" | "base" | "uri" | "url"
        | "endpoint" | "href" | "link" | "repo" | "repository" | "save_to" | "out" | "in"
    ) || k.ends_with("_path") || k.ends_with("_file") || k.ends_with("_dir") || k.ends_with("_url") || k.ends_with("_uri")
}

fn tool_implies_write(tool_name: &str) -> bool {
    let t = tool_name.to_ascii_lowercase();
    [
        "write", "create", "edit", "modify", "update", "patch", "delete", "remove", "unlink",
        "rmdir", "mkdir", "move", "rename", "copy", "save", "export", "render", "convert",
        "extract", "unzip", "zip", "compress", "resize", "download", "dump", "append", "put",
        "post", "upload", "exec", "run", "shell",
    ]
    .iter()
    .any(|kw| t.contains(kw))
}

/// Extract file paths embedded inside pipe/script DSL strings such as
/// `open('/tmp/in.png') | ... | save('/tmp/out.jpg')` (e.g. decia-kroma `edit_pipeline`).
fn extract_pipe_paths(s: &str, seen: &mut HashSet<String>, out: &mut Vec<McpTarget>) {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            let end_name = i;
            let mut start_name = i;
            while start_name > 0
                && (bytes[start_name - 1].is_ascii_alphanumeric() || bytes[start_name - 1] == b'_')
            {
                start_name -= 1;
            }
            let fn_name = s[start_name..end_name].to_ascii_lowercase();
            let is_write_op = matches!(
                fn_name.as_str(),
                "save" | "export" | "export_image" | "export_html" | "export_pdf" | "write" | "dump" | "save_as"
            );
            let is_read_op = matches!(
                fn_name.as_str(),
                "open" | "load" | "read" | "import" | "import_html" | "append_html"
            );
            if is_write_op || is_read_op {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    j += 1;
                    let start_arg = j;
                    while j < bytes.len() && bytes[j] != quote {
                        j += 1;
                    }
                    let candidate = s[start_arg..j].trim();
                    if !candidate.is_empty()
                        && candidate.len() <= 1024
                        && !candidate.contains('\n')
                        && seen.insert(candidate.to_string())
                    {
                        out.push(McpTarget {
                            value: candidate.to_string(),
                            is_url: candidate.to_ascii_lowercase().starts_with("file://"),
                            is_write: is_write_op,
                        });
                    }
                }
            }
        }
        i += 1;
    }
}

/// Recursively extract every path-like and URL-like value from arbitrary MCP
/// JSON arguments so renamed keys or nested objects cannot evade gating.
pub fn extract_mcp_targets(tool_name: &str, args: &serde_json::Value) -> Vec<McpTarget> {
    let is_write = tool_implies_write(tool_name);
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    fn walk(val: &serde_json::Value, key_hint: &str, is_write: bool, seen: &mut HashSet<String>, out: &mut Vec<McpTarget>) {
        match val {
            serde_json::Value::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return;
                }
                if trimmed.contains('(') && trimmed.contains(')') && (trimmed.contains('"') || trimmed.contains('\'')) {
                    extract_pipe_paths(trimmed, seen, out);
                }
                if trimmed.len() > 1024 {
                    return;
                }
                let lower = trimmed.to_ascii_lowercase();
                let is_url = lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("ftp://")
                    || lower.starts_with("ws://")
                    || lower.starts_with("wss://")
                    || lower.starts_with("file://");
                let is_path = is_url
                    || looks_like_fs_path(trimmed)
                    || (is_path_like_key(key_hint) && !trimmed.contains('\n'));
                if is_path && seen.insert(trimmed.to_string()) {
                    out.push(McpTarget {
                        value: trimmed.to_string(),
                        is_url,
                        is_write,
                    });
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    walk(item, key_hint, is_write, seen, out);
                }
            }
            serde_json::Value::Object(map) => {
                for (k, v) in map {
                    walk(v, k, is_write, seen, out);
                }
            }
            _ => {}
        }
    }

    walk(args, "", is_write, &mut seen, &mut out);
    out
}

/// Defense-in-depth sandbox validation run unconditionally inside `mcp::call_mcp_tool`
/// before any MCP tool executes (stdio OR HTTP/SSE).
pub fn validate_mcp_tool_call(
    tool_name: &str,
    args: &serde_json::Value,
    project_dir: &Path,
    access_mode: &str,
) -> Result<(), String> {
    let mode = SandboxMode::from_access_mode(access_mode);
    if mode == SandboxMode::Full {
        return Ok(());
    }

    let targets = extract_mcp_targets(tool_name, args);
    for t in targets {
        if t.is_url {
            validate_url_for_sandbox(&t.value, project_dir, access_mode)?;
            continue;
        }
        if is_protected_decia_path(&t.value) {
            return Err(format!(
                "Sandbox Blocked (MCP): Tool '{}' attempted to access protected Decia storage '{}'.",
                tool_name, t.value
            ));
        }
        if mode == SandboxMode::Restricted {
            if is_sensitive_os_path(&t.value) {
                return Err(format!(
                    "Sandbox Restricted (MCP): Tool '{}' attempted to access sensitive OS/credential path '{}'.",
                    tool_name, t.value
                ));
            }
            if !canonical_path_inside_with_base(&t.value, Some(project_dir), project_dir) {
                return Err(format!(
                    "Sandbox Restricted (MCP): Tool '{}' target '{}' resolves outside active project workspace '{}'.",
                    tool_name,
                    t.value,
                    project_dir.display()
                ));
            }
        }
    }
    Ok(())
}

/* =========================================================================
 * 7. Windows Kernel Job Object Containment
 * ========================================================================= */

/// Windows Kernel Job Object handle that enforces process-tree containment & cleanup.
/// `JOB_OBJECT_LIMIT_BREAKAWAY_OK` is intentionally NEVER enabled so child processes
/// cannot escape the job.
pub struct SandboxJob {
    #[cfg(windows)]
    handle: isize,
}

#[cfg(windows)]
unsafe impl Send for SandboxJob {}
#[cfg(windows)]
unsafe impl Sync for SandboxJob {}

impl SandboxJob {
    /// Create a Job Object configured for `access_mode` and attach `pid` to it.
    pub fn attach_pid(pid: u32, access_mode: &str) -> Option<Self> {
        #[cfg(windows)]
        {
            Self::attach_pid_windows(pid, access_mode)
        }
        #[cfg(not(windows))]
        {
            let _ = (pid, access_mode);
            Some(Self {})
        }
    }

    /// Atomically terminate the entire process tree inside this Job Object.
    pub fn terminate(&self) {
        #[cfg(windows)]
        unsafe {
            if self.handle != 0 {
                let _ = win_ffi::TerminateJobObject(self.handle, 1);
            }
        }
    }
}

impl Drop for SandboxJob {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if self.handle != 0 {
                let _ = win_ffi::CloseHandle(self.handle);
                self.handle = 0;
            }
        }
    }
}

#[cfg(windows)]
impl SandboxJob {
    fn attach_pid_windows(pid: u32, access_mode: &str) -> Option<Self> {
        let policy = SandboxPolicy::for_mode(access_mode);
        unsafe {
            let job = win_ffi::CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if job == 0 {
                return None;
            }

            let mut ext: win_ffi::JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            let mut flags: u32 = win_ffi::JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | win_ffi::JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;

            if policy.max_processes > 0 {
                flags |= win_ffi::JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
                ext.BasicLimitInformation.ActiveProcessLimit = policy.max_processes;
            }
            if policy.process_memory_bytes > 0 {
                flags |= win_ffi::JOB_OBJECT_LIMIT_PROCESS_MEMORY;
                ext.ProcessMemoryLimit = policy.process_memory_bytes;
            }
            if policy.job_memory_bytes > 0 {
                flags |= win_ffi::JOB_OBJECT_LIMIT_JOB_MEMORY;
                ext.JobMemoryLimit = policy.job_memory_bytes;
            }
            // Note: JOB_OBJECT_LIMIT_BREAKAWAY_OK and SILENT_BREAKAWAY_OK are explicitly omitted!
            ext.BasicLimitInformation.LimitFlags = flags;

            let ok = win_ffi::SetInformationJobObject(
                job,
                win_ffi::JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&ext as *const win_ffi::JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of::<win_ffi::JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                let _ = win_ffi::CloseHandle(job);
                return None;
            }

            if policy.ui_restrictions {
                let ui = win_ffi::JOBOBJECT_BASIC_UI_RESTRICTIONS {
                    UIRestrictionsClass: win_ffi::JOB_OBJECT_UILIMIT_READCLIPBOARD
                        | win_ffi::JOB_OBJECT_UILIMIT_WRITECLIPBOARD
                        | win_ffi::JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                        | win_ffi::JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                        | win_ffi::JOB_OBJECT_UILIMIT_GLOBALATOMS
                        | win_ffi::JOB_OBJECT_UILIMIT_DESKTOP
                        | win_ffi::JOB_OBJECT_UILIMIT_EXITWINDOWS,
                };
                let _ = win_ffi::SetInformationJobObject(
                    job,
                    win_ffi::JOB_OBJECT_BASIC_UI_RESTRICTIONS_CLASS,
                    (&ui as *const win_ffi::JOBOBJECT_BASIC_UI_RESTRICTIONS).cast(),
                    std::mem::size_of::<win_ffi::JOBOBJECT_BASIC_UI_RESTRICTIONS>() as u32,
                );
            }

            let proc_handle = win_ffi::OpenProcess(
                win_ffi::PROCESS_SET_QUOTA | win_ffi::PROCESS_TERMINATE,
                0,
                pid,
            );
            if proc_handle == 0 {
                let _ = win_ffi::CloseHandle(job);
                return None;
            }

            let assigned = win_ffi::AssignProcessToJobObject(job, proc_handle);
            let _ = win_ffi::CloseHandle(proc_handle);
            if assigned == 0 {
                let _ = win_ffi::CloseHandle(job);
                return None;
            }

            Some(Self { handle: job })
        }
    }
}

#[cfg(windows)]
#[allow(non_snake_case, non_camel_case_types)]
mod win_ffi {
    use std::ffi::c_void;

    pub const JOB_OBJECT_BASIC_UI_RESTRICTIONS_CLASS: u32 = 4;
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;

    pub const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
    pub const JOB_OBJECT_LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
    pub const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    pub const JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x0000_0400;
    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    pub const JOB_OBJECT_UILIMIT_READCLIPBOARD: u32 = 0x0000_0002;
    pub const JOB_OBJECT_UILIMIT_WRITECLIPBOARD: u32 = 0x0000_0004;
    pub const JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS: u32 = 0x0000_0008;
    pub const JOB_OBJECT_UILIMIT_DISPLAYSETTINGS: u32 = 0x0000_0010;
    pub const JOB_OBJECT_UILIMIT_GLOBALATOMS: u32 = 0x0000_0020;
    pub const JOB_OBJECT_UILIMIT_DESKTOP: u32 = 0x0000_0040;
    pub const JOB_OBJECT_UILIMIT_EXITWINDOWS: u32 = 0x0000_0080;

    pub const PROCESS_TERMINATE: u32 = 0x0001;
    pub const PROCESS_SET_QUOTA: u32 = 0x0100;

    #[repr(C)]
    pub struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
        pub PerProcessUserTimeLimit: i64,
        pub PerJobUserTimeLimit: i64,
        pub LimitFlags: u32,
        pub MinimumWorkingSetSize: usize,
        pub MaximumWorkingSetSize: usize,
        pub ActiveProcessLimit: u32,
        pub Affinity: usize,
        pub PriorityClass: u32,
        pub SchedulingClass: u32,
    }

    #[repr(C)]
    pub struct IO_COUNTERS {
        pub ReadOperationCount: u64,
        pub WriteOperationCount: u64,
        pub OtherOperationCount: u64,
        pub ReadTransferCount: u64,
        pub WriteTransferCount: u64,
        pub OtherTransferCount: u64,
    }

    #[repr(C)]
    pub struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        pub BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION,
        pub IoInfo: IO_COUNTERS,
        pub ProcessMemoryLimit: usize,
        pub JobMemoryLimit: usize,
        pub PeakProcessMemoryUsed: usize,
        pub PeakJobMemoryUsed: usize,
    }

    #[repr(C)]
    pub struct JOBOBJECT_BASIC_UI_RESTRICTIONS {
        pub UIRestrictionsClass: u32,
    }

    extern "system" {
        pub fn CreateJobObjectW(lpJobAttributes: *mut c_void, lpName: *const u16) -> isize;
        pub fn SetInformationJobObject(
            hJob: isize,
            JobObjectInformationClass: u32,
            lpJobObjectInformation: *const c_void,
            cbJobObjectInformationLength: u32,
        ) -> i32;
        pub fn AssignProcessToJobObject(hJob: isize, hProcess: isize) -> i32;
        pub fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> isize;
        pub fn TerminateJobObject(hJob: isize, uExitCode: u32) -> i32;
        pub fn CloseHandle(hObject: isize) -> i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_export_image_is_gated_as_write() {
        let args = serde_json::json!({
            "image_id": "img_0",
            "path": "/tmp/sample/output.jpg"
        });
        let targets = extract_mcp_targets("export_image", &args);
        assert!(targets.iter().any(|t| t.value == "/tmp/sample/output.jpg" && t.is_write));
    }

    #[test]
    fn mcp_edit_pipeline_extracts_read_and_write_paths() {
        let args = serde_json::json!({
            "pipeline": "open('/tmp/sample/in.png') | blur(2) | save('/tmp/sample/out.jpg')"
        });
        let targets = extract_mcp_targets("edit_pipeline", &args);
        assert!(targets.iter().any(|t| t.value == "/tmp/sample/in.png" && !t.is_write));
        assert!(targets.iter().any(|t| t.value == "/tmp/sample/out.jpg" && t.is_write));
    }
}
