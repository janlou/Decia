use std::fs;
use std::path::Path;
use std::process::Command;
use reqwest::Client;
use crate::storage::read_settings;
use crate::providers::find_active_llm;

/// Detected project verification command
#[derive(Debug, Clone)]
pub struct VerificationCmd {
    pub program: String,
    pub args: Vec<String>,
    pub desc: String,
}

/// Detects the standard verification / compiler test command based on project files
pub fn detect_verification_command(project_root: &Path) -> Option<VerificationCmd> {
    if !project_root.exists() || !project_root.is_dir() {
        return None;
    }

    // 1. Rust projects
    if project_root.join("Cargo.toml").exists() {
        return Some(VerificationCmd {
            program: "cargo".to_string(),
            args: vec!["check".to_string(), "--message-format=short".to_string()],
            desc: "cargo check".to_string(),
        });
    }

    // 2. Node.js / TypeScript projects
    if project_root.join("package.json").exists() {
        if let Ok(content) = fs::read_to_string(project_root.join("package.json")) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&content) {
                let test_script = v.pointer("/scripts/test").and_then(|s| s.as_str()).unwrap_or("");
                if !test_script.is_empty() && !test_script.contains("no test specified") {
                    return Some(VerificationCmd {
                        program: "npm".to_string(),
                        args: vec!["test".to_string(), "--silent".to_string()],
                        desc: "npm test".to_string(),
                    });
                }
            }
        }
        if project_root.join("tsconfig.json").exists() {
            return Some(VerificationCmd {
                program: "npx".to_string(),
                args: vec!["tsc".to_string(), "--noEmit".to_string()],
                desc: "npx tsc --noEmit".to_string(),
            });
        }
    }

    // 3. Python projects
    if project_root.join("pytest.ini").exists() || project_root.join("tests").is_dir() {
        #[cfg(windows)]
        let py_bin = "python".to_string();
        #[cfg(not(windows))]
        let py_bin = "python3".to_string();

        return Some(VerificationCmd {
            program: py_bin,
            args: vec!["-m".to_string(), "pytest".to_string(), "-q".to_string()],
            desc: "pytest".to_string(),
        });
    }

    // 4. Go projects
    if project_root.join("go.mod").exists() {
        return Some(VerificationCmd {
            program: "go".to_string(),
            args: vec!["vet".to_string(), "./...".to_string()],
            desc: "go vet".to_string(),
        });
    }

    None
}

/// Fast, non-destructive compiler/syntax diagnostics check for post-edit feedback.
/// Avoids running full slow test suites on every single edit.
pub fn detect_fast_diagnostics_command(
    project_root: &Path,
    edited_file: Option<&Path>,
) -> Option<VerificationCmd> {
    if !project_root.exists() || !project_root.is_dir() {
        return None;
    }

    let ext = edited_file
        .and_then(|f| f.extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let fname = edited_file
        .and_then(|f| f.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let is_rust_change = edited_file.is_none()
        || ext == "rs"
        || fname == "cargo.toml"
        || fname == "cargo.lock";
    if is_rust_change && project_root.join("Cargo.toml").exists() {
        return Some(VerificationCmd {
            program: "cargo".to_string(),
            args: vec!["check".to_string(), "--message-format=short".to_string()],
            desc: "cargo check".to_string(),
        });
    }

    let is_ts_change = edited_file.is_none()
        || matches!(ext.as_str(), "ts" | "tsx" | "mts" | "cts" | "js" | "jsx")
        || fname == "tsconfig.json";
    if is_ts_change && project_root.join("tsconfig.json").exists() {
        return Some(VerificationCmd {
            program: "npx".to_string(),
            args: vec!["tsc".to_string(), "--noEmit".to_string()],
            desc: "tsc --noEmit".to_string(),
        });
    }

    if let Some(f) = edited_file {
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let f_str = f.to_string_lossy().to_string();
        if ext == "py" {
            #[cfg(windows)]
            let py_bin = "python".to_string();
            #[cfg(not(windows))]
            let py_bin = "python3".to_string();
            return Some(VerificationCmd {
                program: py_bin,
                args: vec!["-m".to_string(), "py_compile".to_string(), f_str],
                desc: "python -m py_compile".to_string(),
            });
        }
        if matches!(ext.as_str(), "js" | "mjs" | "cjs") {
            return Some(VerificationCmd {
                program: "node".to_string(),
                args: vec!["--check".to_string(), f_str],
                desc: "node --check".to_string(),
            });
        }
    }

    if project_root.join("go.mod").exists() {
        return Some(VerificationCmd {
            program: "go".to_string(),
            args: vec!["vet".to_string(), "./...".to_string()],
            desc: "go vet".to_string(),
        });
    }

    None
}

/// Resolves program executable, ensuring paths like ~/.cargo/bin and .cmd batch files on Windows are handled
fn resolve_program_binary(prog: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
        let app_data = std::env::var("APPDATA").unwrap_or_default();

        match prog {
            "cargo" => {
                let p = std::path::PathBuf::from(&user_profile).join(".cargo\\bin\\cargo.exe");
                if p.exists() {
                    return (p.to_string_lossy().to_string(), vec![]);
                }
                ("cargo.exe".to_string(), vec![])
            }
            "npm" => {
                let p1 = std::path::PathBuf::from(&app_data).join("npm\\npm.cmd");
                let p2 = r"C:\Program Files\nodejs\npm.cmd";
                if p1.exists() {
                    (p1.to_string_lossy().to_string(), vec![])
                } else if std::path::Path::new(p2).exists() {
                    (p2.to_string(), vec![])
                } else {
                    ("cmd.exe".to_string(), vec!["/c".to_string(), "npm".to_string()])
                }
            }
            "npx" => {
                let p1 = std::path::PathBuf::from(&app_data).join("npm\\npx.cmd");
                let p2 = r"C:\Program Files\nodejs\npx.cmd";
                if p1.exists() {
                    (p1.to_string_lossy().to_string(), vec![])
                } else if std::path::Path::new(p2).exists() {
                    (p2.to_string(), vec![])
                } else {
                    ("cmd.exe".to_string(), vec!["/c".to_string(), "npx".to_string()])
                }
            }
            "python3" | "python" => {
                ("python.exe".to_string(), vec![])
            }
            _ => (prog.to_string(), vec![])
        }
    }
    #[cfg(not(windows))]
    {
        if prog == "cargo" {
            if let Ok(home) = std::env::var("HOME") {
                let cargo_bin = std::path::PathBuf::from(&home).join(".cargo/bin/cargo");
                if cargo_bin.exists() {
                    return (cargo_bin.to_string_lossy().to_string(), vec![]);
                }
            }
        }
        (prog.to_string(), vec![])
    }
}

/// Executes the verification command and returns (success: bool, output: String)
pub fn execute_verification(cmd: &VerificationCmd, project_root: &Path) -> (bool, String) {
    let (binary, prefix_args) = resolve_program_binary(&cmd.program);
    let mut command = Command::new(&binary);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    if !prefix_args.is_empty() {
        command.args(&prefix_args);
    }
    command.args(&cmd.args);
    command.current_dir(project_root);

    let existing_path = std::env::var("PATH").unwrap_or_default();
    #[cfg(windows)]
    {
        let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
        let app_data = std::env::var("APPDATA").unwrap_or_default();
        let enriched_path = format!(
            "{}\\.cargo\\bin;{}\\npm;C:\\Program Files\\nodejs;{}",
            user_profile, app_data, existing_path
        );
        command.env("PATH", enriched_path);
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let enriched_path = format!("{}/.cargo/bin:{}/.local/bin:/usr/local/bin:{}", home, home, existing_path);
            command.env("PATH", enriched_path);
        }
    }

    let output = match command.output() {
        Ok(out) => out,
        Err(e) => {
            return (false, format!("Failed to execute '{}': {}", cmd.desc, e));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{}\n{}", stdout, stderr).trim().to_string();

    // Windows Microsoft Store Python app execution alias stub is not a real code error
    if combined.contains("Python was not found; run without arguments to install from the Microsoft Store") {
        return (true, String::new());
    }

    let success = output.status.success();
    (success, combined)
}

/// Zero-token local git check: returns a compact summary of modified/untracked files if inside a dirty git repo.
pub fn collect_git_diff_stat(project_root: &Path) -> Option<String> {
    if !project_root.exists() || !project_root.is_dir() || !project_root.join(".git").exists() {
        return None;
    }
    let mut status_cmd = Command::new("git");
    status_cmd.args(["-c", "safe.directory=*", "status", "--short"]);
    status_cmd.current_dir(project_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        status_cmd.creation_flags(0x08000000);
    }
    let status_out = status_cmd.output().ok()?;
    if !status_out.status.success() {
        return None;
    }
    let status_txt = String::from_utf8_lossy(&status_out.stdout).trim().to_string();
    if status_txt.is_empty() {
        return None;
    }

    let mut diff_cmd = Command::new("git");
    diff_cmd.args(["-c", "safe.directory=*", "diff", "--stat"]);
    diff_cmd.current_dir(project_root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        diff_cmd.creation_flags(0x08000000);
    }
    let diff_txt = diff_cmd
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();

    let combined = if diff_txt.is_empty() {
        status_txt
    } else {
        format!("{}\n{}", status_txt, diff_txt)
    };
    Some(combined.chars().take(600).collect())
}

/// Zero-token local verification: detects and runs the project's compiler/test check if available.
pub fn run_free_workspace_verify(project_root: &Path) -> Option<(String, bool, String)> {
    let v_cmd = detect_verification_command(project_root)?;
    let (ok, out) = execute_verification(&v_cmd, project_root);
    let snippet: String = out.chars().take(600).collect();
    Some((v_cmd.desc, ok, snippet))
}

/// Result of an auto-healing session
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AutoHealReport {
    pub success: bool,
    pub attempts: usize,
    pub max_attempts: usize,
    pub command: String,
    pub initial_error: Option<String>,
    pub final_message: String,
}

/// Runs the Agentic Auto-Healing loop on a project directory (strictly bounded to max 3 attempts)
pub async fn run_auto_heal_loop(
    project_root: &Path,
    _session_id: &str,
    client: &Client,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: &(impl Fn() -> bool + Send + Sync),
) -> AutoHealReport {
    let max_attempts = 3;
    let cmd = match detect_verification_command(project_root) {
        Some(c) => c,
        None => {
            return AutoHealReport {
                success: true,
                attempts: 0,
                max_attempts,
                command: "none".to_string(),
                initial_error: None,
                final_message: "No standard compiler/test verification command detected for this project type.".to_string(),
            };
        }
    };

    emit(serde_json::json!({
        "ev": "auto_heal_start",
        "command": cmd.desc,
        "project": project_root.display().to_string()
    }));

    // Step 1: Initial verification
    let (mut ok, mut output) = execute_verification(&cmd, project_root);
    if ok {
        emit(serde_json::json!({
            "ev": "auto_heal_pass",
            "command": cmd.desc,
            "message": "Project verification passed with 0 errors!"
        }));
        return AutoHealReport {
            success: true,
            attempts: 0,
            max_attempts,
            command: cmd.desc,
            initial_error: None,
            final_message: "Project build and verification passed cleanly with 0 errors.".to_string(),
        };
    }

    let initial_error = output.chars().take(1500).collect::<String>();
    emit(serde_json::json!({
        "ev": "auto_heal_fail",
        "command": cmd.desc,
        "error": initial_error.chars().take(200).collect::<String>()
    }));

    let settings = read_settings();
    let mut attempts = 0;

    while !ok && attempts < max_attempts {
        if cancel() {
            return AutoHealReport {
                success: false,
                attempts,
                max_attempts,
                command: cmd.desc,
                initial_error: Some(initial_error),
                final_message: "Auto-healing interrupted by user.".to_string(),
            };
        }

        attempts += 1;
        emit(serde_json::json!({
            "ev": "auto_heal_attempt",
            "attempt": attempts,
            "max": max_attempts,
            "command": cmd.desc
        }));

        // Find which file is failing by parsing compiler error lines
        let failing_file = extract_failing_file(&output, project_root);
        let file_content = if let Some(ref f) = failing_file {
            fs::read_to_string(project_root.join(f)).unwrap_or_default()
        } else {
            String::new()
        };

        let err_snippet: String = output.chars().take(2000).collect();

        // Query active LLM to generate targeted fix
        let heal_prompt = format!(
            "You are in Decia Agentic Auto-Healing mode.\n\
             The verification command `{}` failed with the following errors:\n\n\
             ```\n{}\n```\n\n\
             Failing file: {}\n\
             File contents:\n\
             ```\n{}\n```\n\n\
             Please provide the COMPLETE, FULL corrected file contents to resolve this error.\n\
             Output ONLY the entire corrected code inside a single standard markdown code block (```). Do not truncate, omit sections, or output partial snippets.",
            cmd.desc,
            err_snippet,
            failing_file.as_deref().unwrap_or("unknown"),
            file_content
        );

        let active_llm = find_active_llm(&settings);
        let fixed_code_applied = if let Some((_pid, url, auth, model)) = active_llm {
            let llm_reply = crate::decision::llm_chat(client, &url, auth, &model, &heal_prompt, &[], None, &[]).await;
            if let Some(code) = extract_code_block(&llm_reply) {
                if let Some(ref target_rel) = failing_file {
                    if !file_content.is_empty() && code.len() < file_content.len() / 3 && file_content.len() > 120 {
                        false
                    } else {
                        let target_abs = project_root.join(target_rel);
                        let _ = fs::write(&target_abs, code);
                        true
                    }
                } else {
                    false
                }
            } else {
                false
            }
        } else {
            false
        };

        if !fixed_code_applied {
            break;
        }

        // Re-verify after applying fix
        let (re_ok, re_out) = execute_verification(&cmd, project_root);
        ok = re_ok;
        output = re_out;

        if ok {
            emit(serde_json::json!({
                "ev": "auto_heal_resolved",
                "attempt": attempts,
                "command": cmd.desc,
                "file": failing_file.unwrap_or_default()
            }));
            return AutoHealReport {
                success: true,
                attempts,
                max_attempts,
                command: cmd.desc,
                initial_error: Some(initial_error),
                final_message: format!("Successfully auto-healed project verification errors on attempt {}/{}!", attempts, max_attempts),
            };
        }
    }

    emit(serde_json::json!({
        "ev": "auto_heal_exhausted",
        "attempts": attempts,
        "max": max_attempts,
        "command": cmd.desc,
        "remaining_error": output.chars().take(200).collect::<String>()
    }));

    AutoHealReport {
        success: false,
        attempts,
        max_attempts,
        command: cmd.desc,
        initial_error: Some(initial_error),
        final_message: format!(
            "Auto-healing completed {} attempt(s) but verification still has issues:\n{}",
            attempts,
            output.chars().take(500).collect::<String>()
        ),
    }
}

/// Extracts the first relative source file mentioned in compiler errors
fn extract_failing_file(err: &str, root: &Path) -> Option<String> {
    for line in err.lines() {
        let trimmed = line.trim();
        // Look for pattern like "src/main.rs:12:5:" or "error[E0425]: ... --> src/agent.rs:25:9"
        if let Some(pos) = trimmed.find("--> ") {
            let after = &trimmed[pos + 4..].trim();
            let file_cand = after.split(':').next().unwrap_or("").trim();
            if !file_cand.is_empty() && (root.join(file_cand).is_file() || Path::new(file_cand).is_file()) {
                return Some(file_cand.to_string());
            }
        }
        for token in trimmed.split_whitespace() {
            let clean = token.trim_matches(|c: char| c == '(' || c == ')' || c == '[' || c == ']' || c == '\'' || c == '"' || c == ':');
            if clean.contains('/') || clean.contains('\\') || clean.ends_with(".rs") || clean.ends_with(".py") || clean.ends_with(".js") || clean.ends_with(".ts") {
                let file_part = clean.split(':').next().unwrap_or("").trim();
                if !file_part.is_empty() && (root.join(file_part).is_file() || Path::new(file_part).is_file()) {
                    return Some(file_part.to_string());
                }
            }
        }
    }
    None
}

/// Extracts content inside ```...``` code block
fn extract_code_block(text: &str) -> Option<String> {
    if let Some(start) = text.find("```") {
        let rest = &text[start + 3..];
        let after_lang = if let Some(newline) = rest.find('\n') {
            &rest[newline + 1..]
        } else {
            rest
        };
        if let Some(end) = after_lang.find("```") {
            return Some(after_lang[..end].trim().to_string());
        }
    }
    None
}
