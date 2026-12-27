use super::dispatch_browser_tool;
use crate::tools::exec_tool;

pub async fn run_batch_steps(
    raw_json: &str,
    session_proj: &str,
    session_id: &str,
    ui_watch: bool,
    emit: &mut impl FnMut(serde_json::Value),
    cancelled: &impl Fn() -> bool,
    notes: &mut serde_json::Map<String, serde_json::Value>,
    run_allow: &mut std::collections::HashSet<String>,
    run_noask: &mut std::collections::HashSet<String>,
    var_base: &Option<String>,
) -> Result<String, String> {
    let val: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("invalid batch JSON: {}", e))?;
    let steps = val
        .get("steps")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "batch requires a `steps` array".to_string())?;
    if steps.is_empty() {
        return Err("batch `steps` is empty".to_string());
    }
    if steps.len() > 20 {
        return Err("batch max is 20 steps".to_string());
    }

    let mut summary: Vec<String> = Vec::new();
    let mut last_out = String::new();

    for (idx, step) in steps.iter().enumerate() {
        if cancelled() {
            summary.push(format!("[{}] cancelled by user", idx + 1));
            return Err(summary.join("\n"));
        }
        let tool_name = step
            .get("tool")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if tool_name.is_empty() {
            summary.push(format!("[{}] error: missing tool name", idx + 1));
            return Err(summary.join("\n"));
        }
        if matches!(tool_name, "finish" | "batch") {
            summary.push(format!("[{}] stopped: '{}' is not allowed inside batch", idx + 1, tool_name));
            return Err(summary.join("\n"));
        }
        let step_args = step
            .get("args")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let (exec_name, args) = crate::native_tools::tool_call_to_exec_args(tool_name, &step_args, session_proj);

        emit(serde_json::json!({
            "ev": "batch_step_start",
            "index": idx + 1,
            "tool": exec_name,
            "args": args,
        }));

        if let crate::access::AccessVerdict::Blocked(reason) = crate::access::access_gate(
            &exec_name, &args, var_base, session_id, ui_watch, run_allow, run_noask, notes, emit,
        ).await {
            emit(serde_json::json!({
                "ev": "batch_step_done",
                "index": idx + 1,
                "tool": exec_name,
                "ok": false,
                "out": reason,
            }));
            summary.push(format!("[{}] {} BLOCKED: {}", idx + 1, exec_name, reason));
            return Err(summary.join("\n"));
        }

        let res = if exec_name == "run_terminal_command" || exec_name == "exec_command" || exec_name == "run_command" {
            let cmd_str = args.first().map(String::as_str).unwrap_or("");
            let cwd_opt = args.get(1).map(String::as_str);
            crate::terminal::run_monitored_command(cmd_str, cwd_opt, session_id, &mut *emit, cancelled).await
        } else if exec_name == "web_search" {
            let q = args.first().map(String::as_str).unwrap_or("");
            crate::tools::run_web_search(q).await
        } else if exec_name == "web_fetch" {
            let u = args.first().map(String::as_str).unwrap_or("");
            crate::tools::run_web_fetch(u).await
        } else if let Some(b_res) = dispatch_browser_tool(&exec_name, &args).await {
            b_res
        } else {
            exec_tool(&exec_name, &args, session_id)
        };

        match res {
            Ok(out) => {
                let clip: String = out.chars().take(2000).collect();
                emit(serde_json::json!({
                    "ev": "batch_step_done",
                    "index": idx + 1,
                    "tool": exec_name,
                    "ok": true,
                    "out": clip,
                }));
                summary.push(format!("[{}] {}: ok", idx + 1, exec_name));
                last_out = out;
            }
            Err(err) => {
                let clip: String = err.chars().take(2000).collect();
                emit(serde_json::json!({
                    "ev": "batch_step_done",
                    "index": idx + 1,
                    "tool": exec_name,
                    "ok": false,
                    "out": clip,
                }));
                summary.push(format!("[{}] {} ERROR: {}", idx + 1, exec_name, err));
                return Err(summary.join("\n"));
            }
        }
    }

    let mut out = summary.join("\n");
    if !last_out.trim().is_empty() {
        let clipped: String = last_out.chars().take(8000).collect();
        out.push_str("\n---\n");
        out.push_str(&clipped);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_batch_rejects_finish_and_nested_batch() {
        let mut events = Vec::new();
        let mut emit = |v: serde_json::Value| events.push(v);
        let cancel = || false;
        let mut notes = serde_json::Map::new();
        let mut allow = std::collections::HashSet::new();
        let mut noask = std::collections::HashSet::new();
        let base = None;

        let err1 = run_batch_steps(
            r#"{"steps":[{"tool":"finish","args":{"message":"done"}}]}"#,
            "",
            "batch-test-1",
            false,
            &mut emit,
            &cancel,
            &mut notes,
            &mut allow,
            &mut noask,
            &base,
        )
        .await
        .unwrap_err();
        assert!(err1.contains("not allowed inside batch"));

        let err2 = run_batch_steps(
            r#"{"steps":[{"tool":"batch","args":{"steps":[]}}]}"#,
            "",
            "batch-test-2",
            false,
            &mut emit,
            &cancel,
            &mut notes,
            &mut allow,
            &mut noask,
            &base,
        )
        .await
        .unwrap_err();
        assert!(err2.contains("not allowed inside batch"));

        let err3 = run_batch_steps(
            r#"{"steps":[]}"#,
            "",
            "batch-test-3",
            false,
            &mut emit,
            &cancel,
            &mut notes,
            &mut allow,
            &mut noask,
            &base,
        )
        .await
        .unwrap_err();
        assert!(err3.contains("empty"));
    }
}
