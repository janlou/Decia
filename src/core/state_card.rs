#[derive(Debug, Clone)]
pub struct TrackedError {
    pub step: String,
    pub summary: String,
    pub resolved: bool,
}

#[derive(Debug, Clone)]
pub struct LiveStateCard {
    pub goal: String,
    pub milestones: Vec<String>,
    pub modified_files: Vec<(String, u64, u64)>,
    pub last_error: Option<TrackedError>,
    pub resets_count: usize,
}

impl LiveStateCard {
    pub fn new(goal: &str) -> Self {
        let g: String = goal.trim().chars().take(160).collect();
        Self {
            goal: g,
            milestones: Vec::new(),
            modified_files: Vec::new(),
            last_error: None,
            resets_count: 0,
        }
    }

    /// Records a completed tool step in strict chronological order and updates error/resolution state.
    pub fn record_step(
        &mut self,
        tool: &str,
        args: &[String],
        ok: bool,
        out: &str,
        diff_opt: Option<&serde_json::Value>,
    ) {
        let first_arg = args.first().map(|s| s.trim()).unwrap_or("");
        let short_arg: String = if first_arg.is_empty() {
            String::new()
        } else {
            let leaf = std::path::Path::new(first_arg)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(first_arg);
            format!(" {}", leaf.chars().take(36).collect::<String>())
        };

        let status = if ok { "OK" } else { "ERR" };
        let entry = format!("{}{} [{}]", tool, short_arg, status);
        if self.milestones.last() != Some(&entry) {
            self.milestones.push(entry);
        }

        // Track modified files (deduplicated, cumulative +added/-removed)
        if let Some(d) = diff_opt {
            let fp = d
                .get("file_name")
                .or_else(|| d.get("file_path"))
                .and_then(|v| v.as_str())
                .unwrap_or(first_arg);
            let add_n = d.get("added").and_then(|v| v.as_u64()).unwrap_or(0);
            let rem_n = d.get("removed").and_then(|v| v.as_u64()).unwrap_or(0);
            if !fp.is_empty() {
                let norm = fp.replace('\\', "/");
                if let Some(existing) = self.modified_files.iter_mut().find(|(p, _, _)| p.eq_ignore_ascii_case(&norm)) {
                    existing.1 += add_n;
                    existing.2 += rem_n;
                } else {
                    self.modified_files.push((norm, add_n, rem_n));
                }
            }
        }

        // Error & Resolution tracking: mark [UNRESOLVED] on failure or Auto-Diagnostics error,
        // and mark [RESOLVED] when a subsequent edit passes diagnostics or a verification command succeeds.
        let has_diag_err = out.contains("[Auto-Diagnostics ERRORS");
        let has_diag_ok = out.contains("[Auto-Diagnostics PASSED");
        if !ok || has_diag_err {
            let err_line = out
                .lines()
                .find(|l| {
                    let lt = l.trim();
                    !lt.is_empty() && !lt.starts_with("[Auto-Diagnostics ERRORS")
                })
                .unwrap_or(out)
                .trim();
            self.last_error = Some(TrackedError {
                step: format!("{}{}", tool, short_arg),
                summary: err_line.chars().take(130).collect(),
                resolved: false,
            });
        } else if has_diag_ok || (ok && matches!(tool, "run_terminal_command" | "auto_heal")) {
            if let Some(ref mut err) = self.last_error {
                err.resolved = true;
            }
        }
    }

    /// Renders an ultra-dense ~150-220 token Live State Card (capped <= 950 chars) preserving
    /// chronological origin -> current trajectory, modified files, and error resolution status.
    pub fn render_compact_card(&self, current_phase: &str) -> String {
        let mut out = String::from("[LIVE STATE CARD — Phase Reset]\n");
        out.push_str(&format!("Goal: {}\n", self.goal));

        // Preserve earliest 2 steps (where we started) + latest 5 steps (where we are going)
        if !self.milestones.is_empty() {
            out.push_str("Timeline:\n");
            let total = self.milestones.len();
            if total <= 7 {
                for (i, m) in self.milestones.iter().enumerate() {
                    out.push_str(&format!("{}. {}\n", i + 1, m));
                }
            } else {
                for i in 0..2 {
                    out.push_str(&format!("{}. {}\n", i + 1, self.milestones[i]));
                }
                out.push_str(&format!("... ({} earlier steps) ...\n", total - 7));
                for i in (total - 5)..total {
                    out.push_str(&format!("{}. {}\n", i + 1, self.milestones[i]));
                }
            }
        }

        if !self.modified_files.is_empty() {
            let files_str: Vec<String> = self
                .modified_files
                .iter()
                .take(8)
                .map(|(f, a, r)| format!("{} (+{}/-{})", f, a, r))
                .collect();
            out.push_str(&format!("Modified: {}\n", files_str.join(", ")));
        }

        if let Some(ref err) = self.last_error {
            let tag = if err.resolved { "[RESOLVED]" } else { "[UNRESOLVED]" };
            out.push_str(&format!("Last error: {} {}: {}\n", tag, err.step, err.summary));
        }

        out.push_str(&format!("Current phase: {}\n", current_phase));
        out.push_str("Guidance: Prior raw tool outputs were cleared to save tokens. Continue in order from the last step; do NOT retry [RESOLVED] errors.");

        if out.chars().count() > 950 {
            out.chars().take(950).collect()
        } else {
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_card_preserves_order_and_marks_resolved_errors() {
        let mut card = LiveStateCard::new("Fix auth bug and verify tests");
        card.record_step("read_file", &["src/auth.rs".into()], true, "content...", None);
        card.record_step("run_terminal_command", &["cargo test".into()], false, "error[E0308]: mismatched types", None);
        assert!(!card.last_error.as_ref().unwrap().resolved);

        let diff = serde_json::json!({"file_name": "auth.rs", "added": 3, "removed": 1});
        card.record_step(
            "edit_file",
            &["src/auth.rs".into()],
            true,
            "edited 'src/auth.rs' (+3 -1)\n\n[Auto-Diagnostics PASSED: cargo check]",
            Some(&diff),
        );
        assert!(card.last_error.as_ref().unwrap().resolved);

        let rendered = card.render_compact_card("Final verification");
        assert!(rendered.contains("1. read_file auth.rs [OK]"));
        assert!(rendered.contains("2. run_terminal_command cargo test [ERR]"));
        assert!(rendered.contains("3. edit_file auth.rs [OK]"));
        assert!(rendered.contains("[RESOLVED]"));
        assert!(rendered.chars().count() <= 950);
    }
}
