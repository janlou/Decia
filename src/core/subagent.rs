use reqwest::Client;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;

fn sanitize_sub_id(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .take(36)
        .collect()
}

fn silent_git_cmd() -> StdCommand {
    let mut c = StdCommand::new("git");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    c
}

fn try_create_git_worktree(proj_dir: &str, sub_id: &str) -> Option<PathBuf> {
    if proj_dir.trim().is_empty() {
        return None;
    }
    let check = silent_git_cmd()
        .args(["-C", proj_dir, "rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()?;
    if !check.status.success() || String::from_utf8_lossy(&check.stdout).trim() != "true" {
        return None;
    }
    // Ensure HEAD exists (repo has at least one commit)
    let head_ok = silent_git_cmd()
        .args(["-C", proj_dir, "rev-parse", "--verify", "HEAD"])
        .output()
        .ok()?;
    if !head_ok.status.success() {
        return None;
    }

    let wt_dir = std::env::temp_dir().join(format!(
        "decia_wt_{}_{}",
        crate::sessions::now_ms(),
        sanitize_sub_id(sub_id)
    ));
    let wt_str = wt_dir.to_string_lossy().to_string();
    let add = silent_git_cmd()
        .args(["-C", proj_dir, "worktree", "add", "--detach", &wt_str, "HEAD"])
        .output()
        .ok()?;
    if add.status.success() && wt_dir.exists() {
        Some(wt_dir)
    } else {
        None
    }
}

fn sync_worktree_changes_and_cleanup(
    proj_dir: &str,
    wt_dir: &Path,
    session_id: &str,
) -> Vec<String> {
    let wt_str = wt_dir.to_string_lossy().to_string();
    let mut changed_files = Vec::new();

    if let Ok(out) = silent_git_cmd()
        .args(["-C", &wt_str, "status", "--porcelain"])
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.len() < 4 {
                    continue;
                }
                let status = &line[..2];
                let mut rel = line[3..].trim();
                if let Some((_, rhs)) = rel.split_once(" -> ") {
                    rel = rhs.trim();
                }
                let rel_clean = rel.trim_matches('"');
                if rel_clean.is_empty() || rel_clean.starts_with(".decia_sandbox") {
                    continue;
                }
                let src = wt_dir.join(rel_clean);
                let dst = Path::new(proj_dir).join(rel_clean);
                let dst_str = dst.to_string_lossy().to_string();
                let snap_ts = crate::sessions::now_ms();
                if status.contains('D') {
                    if dst.exists() {
                        let _ = crate::sessions::record_file_snapshot(session_id, &dst_str, snap_ts);
                        let _ = std::fs::remove_file(&dst);
                        changed_files.push(format!("{} (deleted)", rel_clean));
                    }
                } else if src.is_file() {
                    if let Some(parent) = dst.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = crate::sessions::record_file_snapshot(session_id, &dst_str, snap_ts);
                    if std::fs::copy(&src, &dst).is_ok() {
                        changed_files.push(rel_clean.to_string());
                    }
                }
            }
        }
    }

    let _ = silent_git_cmd()
        .args(["-C", proj_dir, "worktree", "remove", "--force", &wt_str])
        .output();
    let _ = std::fs::remove_dir_all(wt_dir);
    changed_files
}

/// Clips a tool output using Head + Tail preservation so errors/summaries at the end are never lost
/// while keeping token growth bounded.
pub fn clip_tool_output_head_tail(out: &str, max_chars: usize) -> String {
    let total = out.chars().count();
    if total <= max_chars || max_chars < 64 {
        return out.to_string();
    }
    let head_len = (max_chars * 55) / 100;
    let tail_len = max_chars.saturating_sub(head_len).saturating_sub(48);
    let head: String = out.chars().take(head_len).collect();
    let tail: String = out.chars().skip(total.saturating_sub(tail_len)).collect();
    let omitted = total.saturating_sub(head_len + tail_len);
    format!("{}\n... [truncated {} chars] ...\n{}", head.trim_end(), omitted, tail.trim_start())
}

/// Mechanically compacts `role: "tool"` outputs from turns older than the most recent `keep_recent_turns`
/// (zero LLM cost, preserves `tool_call_id` and recent working context while preventing quadratic token growth).
pub fn compact_older_tool_messages(messages: &mut [serde_json::Value], keep_recent_turns: usize) {
    if messages.len() <= 2 {
        return;
    }
    let mut assistant_seen_from_end = 0usize;
    let mut cutoff_idx = 2usize;
    for idx in (2..messages.len()).rev() {
        if messages[idx].get("role").and_then(|r| r.as_str()) == Some("assistant") {
            assistant_seen_from_end += 1;
            if assistant_seen_from_end == keep_recent_turns {
                cutoff_idx = idx;
                break;
            }
        }
    }
    if assistant_seen_from_end < keep_recent_turns {
        return;
    }
    for msg in &mut messages[2..cutoff_idx] {
        if msg.get("role").and_then(|r| r.as_str()) == Some("tool") {
            if let Some(content) = msg.get("content").and_then(|c| c.as_str()) {
                if content.chars().count() > 280 && !content.starts_with("[older output compacted") {
                    let digest = clip_tool_output_head_tail(content, 240);
                    msg["content"] = serde_json::Value::String(format!("[older output compacted]\n{}", digest));
                }
            }
        }
    }
}

/// Runs an isolated Sub-Agent (`mode = "read"` or `"write"`) with its own fresh context window.
/// In `write` mode, uses an isolated Git worktree when available and syncs changes back with Undo snapshots.
/// Returns `(ok, turns_used, concise_summary)`.
pub async fn run_isolated_subagent(
    client: &Client,
    url: &str,
    auth: &str,
    model: &str,
    sub_id: &str,
    role: &str,
    task: &str,
    mode: &str,
    session_id: &str,
    session_proj: &str,
    emit: &mut impl FnMut(serde_json::Value),
    cancel: Option<&std::sync::Arc<std::sync::atomic::AtomicBool>>,
) -> (bool, usize, String) {
    let settings = crate::storage::read_settings();
    if !settings.is_subagents_enabled() {
        return (
            false,
            0,
            "Sub-Agents are disabled in General -> Agent & Execution settings.".to_string(),
        );
    }

    let is_write = mode.trim().eq_ignore_ascii_case("write");
    let mode_str = if is_write { "write" } else { "read" };
    let max_turns: usize = if is_write { 10 } else { 8 };

    let wt_opt = if is_write {
        try_create_git_worktree(session_proj, sub_id)
    } else {
        None
    };
    let isolated = wt_opt.is_some();
    let work_root = wt_opt
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| {
            if session_proj.is_empty() {
                ".".to_string()
            } else {
                session_proj.to_string()
            }
        });

    let task_preview: String = task.chars().take(180).collect();
    emit(serde_json::json!({
        "ev": "subagent_start",
        "id": sub_id,
        "role": role,
        "mode": mode_str,
        "isolated": isolated,
        "task": task_preview
    }));

    let sys_prompt = if is_write {
        format!(
            "You are an isolated Read/Write Sub-Agent ({role}).\n\
             Workspace root: {work_root}\n\
             Work independently inside this workspace: batch parallel reads/inspections, apply clean edits, and run ONE consolidated verification command at the end instead of many small commands.\n\
             When finished, return a concise Markdown summary listing exact file paths modified, key symbols, and exact test/command results (so the parent does not need to re-run them). Max {max_turns} steps."
        )
    } else {
        format!(
            "You are an isolated read-only Sub-Agent ({role}).\n\
             Project root: {work_root}\n\
             Use your read-only tools efficiently (batch parallel reads when possible) to investigate the task in minimal steps.\n\
             When finished, return a dense, factual Markdown summary with exact file paths, line numbers, and symbol names. Max {max_turns} steps."
        )
    };

    let mut sub_messages = vec![
        serde_json::json!({ "role": "system", "content": sys_prompt }),
        serde_json::json!({ "role": "user", "content": task }),
    ];
    let sub_tools = if is_write {
        crate::native_tools::worker_tool_schemas()
    } else {
        crate::native_tools::read_only_tool_schemas()
    };

    let mut turns_used = 0usize;
    let mut final_summary = String::new();
    let mut ok = true;

    for turn_idx in 0..max_turns {
        if cancel
            .map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap_or(false)
        {
            ok = false;
            final_summary = "Sub-Agent cancelled.".to_string();
            break;
        }
        turns_used = turn_idx + 1;
        compact_older_tool_messages(&mut sub_messages, 2);
        let turn_res = crate::decision::llm_chat_native(
            client,
            url,
            auth.to_string(),
            model,
            &sub_messages,
            Some(sub_tools.as_slice()),
        )
        .await;

        let turn = match turn_res {
            Ok(t) => t,
            Err(e) => {
                ok = false;
                final_summary = format!("Sub-Agent LLM error: {}", e);
                break;
            }
        };

        if turn.tool_calls.is_empty() {
            final_summary = turn.content;
            break;
        }

        let tc_json: Vec<serde_json::Value> = turn
            .tool_calls
            .iter()
            .map(|tc| {
                serde_json::json!({
                    "id": tc.id,
                    "type": "function",
                    "function": { "name": tc.name, "arguments": tc.arguments }
                })
            })
            .collect();
        sub_messages.push(serde_json::json!({
            "role": "assistant",
            "content": if turn.content.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(turn.content.clone()) },
            "tool_calls": tc_json
        }));

        for tc in &turn.tool_calls {
            let (ename, eargs) =
                crate::native_tools::tool_call_to_exec_args(&tc.name, &tc.arguments, &work_root);
            emit(serde_json::json!({
                "ev": "subagent_step",
                "id": sub_id,
                "text": format!("{} {}", ename, eargs.first().cloned().unwrap_or_default())
            }));
        }

        let all_ro = turn
            .tool_calls
            .iter()
            .all(|tc| crate::native_tools::is_read_only_tool(&tc.name));

        let results: Vec<String> = if all_ro {
            let futs = turn.tool_calls.iter().map(|tc| {
                let (ename, eargs) =
                    crate::native_tools::tool_call_to_exec_args(&tc.name, &tc.arguments, &work_root);
                let sid = session_id.to_string();
                async move {
                    match crate::tools::exec_tool(&ename, &eargs, &sid) {
                        Ok(o) => o,
                        Err(e) => format!("Error: {}", e),
                    }
                }
            });
            futures_util::future::join_all(futs).await
        } else {
            let mut seq_out = Vec::with_capacity(turn.tool_calls.len());
            for tc in &turn.tool_calls {
                let (ename, eargs) =
                    crate::native_tools::tool_call_to_exec_args(&tc.name, &tc.arguments, &work_root);
                let out = if ename == "run_terminal_command"
                    || ename == "exec_command"
                    || ename == "run_command"
                {
                    let cmd_arg = eargs.first().cloned().unwrap_or_default();
                    let cancel_flag = cancel.cloned();
                    let cancel_fn = move || {
                        cancel_flag
                            .as_ref()
                            .map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
                            .unwrap_or(false)
                    };
                    match crate::terminal::run_monitored_command(
                        &cmd_arg,
                        Some(&work_root),
                        session_id,
                        |_| {},
                        &cancel_fn,
                    )
                    .await
                    {
                        Ok(res) => res,
                        Err(e) => format!("Error: {}", e),
                    }
                } else {
                    if let Some(target_arg) = eargs.first() {
                        if crate::sandbox::is_protected_decia_path(target_arg) {
                            seq_out.push("Error: Protected Decia storage path.".to_string());
                            continue;
                        }
                        if matches!(ename.as_str(), "edit_file" | "write_file" | "delete_file")
                            && !isolated
                        {
                            let _ = crate::sessions::record_file_snapshot(session_id, target_arg, crate::sessions::now_ms());
                        }
                    }
                    match crate::tools::exec_tool(&ename, &eargs, session_id) {
                        Ok(o) => o,
                        Err(e) => format!("Error: {}", e),
                    }
                };
                seq_out.push(out);
            }
            seq_out
        };

        for (i, out) in results.into_iter().enumerate() {
            let tc = &turn.tool_calls[i];
            let clipped = clip_tool_output_head_tail(&out, 3000);
            sub_messages.push(serde_json::json!({
                "role": "tool",
                "tool_call_id": tc.id,
                "content": clipped
            }));
        }

        if turn_idx + 1 == max_turns && final_summary.is_empty() {
            final_summary = format!("Sub-Agent reached {}-turn limit.", max_turns);
        }
    }

    let changed_files = if let Some(wt_dir) = wt_opt.as_ref() {
        sync_worktree_changes_and_cleanup(session_proj, wt_dir, session_id)
    } else {
        Vec::new()
    };

    let trimmed_summary: String = final_summary.trim().chars().take(3000).collect();
    let preview: String = trimmed_summary.chars().take(280).collect();
    emit(serde_json::json!({
        "ev": "subagent_done",
        "id": sub_id,
        "role": role,
        "mode": mode_str,
        "isolated": isolated,
        "changed_files": changed_files,
        "ok": ok,
        "turns": turns_used,
        "summary": preview
    }));

    let files_note = if changed_files.is_empty() {
        String::new()
    } else {
        format!("\nFiles synced to workspace: {}", changed_files.join(", "))
    };
    let wrapped = if ok {
        format!(
            "[Sub-Agent ({}, mode={}) completed in {} turns]:{}\n{}",
            role, mode_str, turns_used, files_note, trimmed_summary
        )
    } else {
        format!(
            "[Sub-Agent ({}, mode={}) failed]:{}\n{}",
            role, mode_str, files_note, trimmed_summary
        )
    };
    (ok, turns_used, wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clip_tool_output_head_tail_preserves_short_and_truncates_long() {
        let short = "hello world";
        assert_eq!(clip_tool_output_head_tail(short, 3000), short);

        let long = format!("START_{}_END", "x".repeat(4000));
        let clipped = clip_tool_output_head_tail(&long, 300);
        assert!(clipped.starts_with("START_"));
        assert!(clipped.ends_with("_END"));
        assert!(clipped.contains("[truncated"));
        assert!(clipped.chars().count() < 320);
    }

    #[test]
    fn test_compact_older_tool_messages_keeps_recent_two_turns() {
        let long_out = "A".repeat(800);
        let mut msgs = vec![
            serde_json::json!({"role": "system", "content": "sys"}),
            serde_json::json!({"role": "user", "content": "task"}),
            // Turn 1 (old -> should compact)
            serde_json::json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c1"}]}),
            serde_json::json!({"role": "tool", "tool_call_id": "c1", "content": long_out}),
            // Turn 2 (recent -> keep)
            serde_json::json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c2"}]}),
            serde_json::json!({"role": "tool", "tool_call_id": "c2", "content": long_out}),
            // Turn 3 (recent -> keep)
            serde_json::json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c3"}]}),
            serde_json::json!({"role": "tool", "tool_call_id": "c3", "content": long_out}),
        ];
        compact_older_tool_messages(&mut msgs, 2);
        let t1 = msgs[3]["content"].as_str().unwrap();
        let t2 = msgs[5]["content"].as_str().unwrap();
        let t3 = msgs[7]["content"].as_str().unwrap();
        assert!(t1.starts_with("[older output compacted]"));
        assert_eq!(msgs[3]["tool_call_id"], "c1");
        assert_eq!(t2.len(), 800);
        assert_eq!(t3.len(), 800);
    }
}
