/// Built-in virtual skills embedded directly in the binary (no folder on disk, cannot be deleted, disabled by default).

pub struct BuiltinSkillMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub path: &'static str,
    pub has_references: bool,
    pub has_scripts: bool,
}

pub use super::decia_ui_kit::DECIA_UI_KIT_META;
pub use super::decia_writer::DECIA_WRITER_META;

pub const DAP_META: BuiltinSkillMeta = BuiltinSkillMeta {
    id: "dap",
    name: "DAP (Decia AutoPilot)",
    description: "Low-token OS screen observer & mouse/keyboard autopilot (no vision model).",
    path: "builtin://dap/SKILL.md",
    has_references: false,
    has_scripts: false,
};

pub fn all_builtin_skills() -> &'static [BuiltinSkillMeta] {
    &[DECIA_UI_KIT_META, DECIA_WRITER_META, DAP_META]
}

pub fn is_builtin_skill(id: &str) -> bool {
    all_builtin_skills().iter().any(|s| s.id == id)
}

pub fn is_builtin_path(path: &str) -> bool {
    path.trim().starts_with("builtin://")
}

pub fn read_builtin_file(path: &str) -> Option<&'static str> {
    let norm = path.trim().replace('\\', "/");
    if let Some(content) = super::decia_ui_kit::read_file(norm.as_str()) {
        return Some(content);
    }
    if let Some(content) = super::decia_writer::read_file(norm.as_str()) {
        return Some(content);
    }
    match norm.as_str() {
        "builtin://dap/SKILL.md" | "builtin://dap/skill.md" => Some(DAP_SKILL_MD),
        _ => None,
    }
}

const DAP_SKILL_MD: &str = r#"---
name: DAP (Decia AutoPilot)
description: Low-token OS UI accessibility autopilot (no vision).
---
mode: text-only UI tree + mouse/keyboard (no vision model).
tools:
- dap_fs(action,path,to?,query?,content?,base?): preferred headless file ops (no overlay except open; open auto-snaps in multi-DAP; trash->Recycle Bin). actions: open|mkdir|write_file|read_text|exists|list|search|info|copy|rename|move|zip|unzip|trash. Quick Access: Desktop,Downloads,Documents,Pictures,Music,Videos,Home.
- dap_clip(action,text?): get|set (headless), paste (overlay+Ctrl+V).
- dap_app(action,target?,browser?): launch|open_url|focus|minimize|maximize|close (auto-snaps in multi-DAP).
- dap_sys(action,target?,title?,text?): open_settings|volume(up|down|mute)|notify.
- dap_overview(scope?): windows|taskbar|desktop|all (app names only, no titles; marks [mine]/[occupied]).
- dap_observe(scope?,full?): scope=active|desktop|taskbar|all; full=false (default diff)|true.
- dap_act(action,...): mouse move|click(button=left|right|middle)|double_click|drag|scroll(direction=down|up|left|right or dy:-5 down/+5 up), target id(e.g. e3) or x,y (click link directly on search results). key/hotkey (win+d/win+m/alt+tab blocked in multi-DAP). type(text,press_enter?). wait(ms<=5000).
rules:
- file ops: call dap_fs directly (never open File Explorer just to mkdir/list/rename).
- GUI: start with dap_overview, focus/open app, then dap_observe(scope="active").
- browser: wait until "Stop"->"Reload"; navigate with ctrl+l + type + press_enter=true.
- call dap_observe after key actions; never repeat same failing action >2x.
- stay in DAP for pages already open in user's browser.
- respect "Action cancelled by user" / "occupied by another DAP".
- privacy: passwords=[REDACTED], bookmarks=[hidden bookmarks bar], overview hides titles.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_skill_paths_and_refs() {
        assert!(is_builtin_skill("decia-ui-kit"));
        assert!(is_builtin_skill("decia-writer"));
        assert!(is_builtin_skill("dap"));
        assert!(!is_builtin_skill("non-existent-skill"));
        assert!(is_builtin_path("builtin://decia-ui-kit/SKILL.md"));
        assert!(is_builtin_path("builtin://dap/SKILL.md"));
        assert!(!is_builtin_path("C:/example/SKILL.md"));

        let md = read_builtin_file("builtin://decia-ui-kit/SKILL.md").expect("SKILL.md missing");
        assert!(md.contains("tokens.md"));
        assert!(md.contains("Classic"));

        let dap_md = read_builtin_file("builtin://dap/SKILL.md").expect("DAP SKILL.md missing");
        assert!(dap_md.contains("dap_observe"));
        assert!(dap_md.contains("dap_act"));

        for r in [
            "builtin://decia-ui-kit/references/tokens.md",
            "builtin://decia-ui-kit/references/buttons.md",
            "builtin://decia-ui-kit/references/inputs.md",
            "builtin://decia-ui-kit/references/containers.md",
            "builtin://decia-ui-kit/references/feedback.md",
        ] {
            let content = read_builtin_file(r).unwrap_or_else(|| panic!("missing {}", r));
            assert!(content.contains("[data-theme=\"light\"]"), "{} must support light theme", r);
        }
    }
}
