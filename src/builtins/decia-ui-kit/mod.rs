use super::skills::BuiltinSkillMeta;

pub const DECIA_UI_KIT_META: BuiltinSkillMeta = BuiltinSkillMeta {
    id: "decia-ui-kit",
    name: "Decia UI Kit",
    description: "Decia-style UI components (HTML/CSS/JS) for Classic, Glass & Liquid templates with Dark & Light themes.",
    path: "builtin://decia-ui-kit/SKILL.md",
    has_references: true,
    has_scripts: false,
};

const SKILL_MD: &str = include_str!("SKILL.md");
const REF_TOKENS: &str = include_str!("references/tokens.md");
const REF_BUTTONS: &str = include_str!("references/buttons.md");
const REF_INPUTS: &str = include_str!("references/inputs.md");
const REF_CONTAINERS: &str = include_str!("references/containers.md");
const REF_FEEDBACK: &str = include_str!("references/feedback.md");

pub fn read_file(norm_path: &str) -> Option<&'static str> {
    match norm_path {
        "builtin://decia-ui-kit/SKILL.md" | "builtin://decia-ui-kit/skill.md" => Some(SKILL_MD),
        "builtin://decia-ui-kit/references/tokens.md" => Some(REF_TOKENS),
        "builtin://decia-ui-kit/references/buttons.md" => Some(REF_BUTTONS),
        "builtin://decia-ui-kit/references/inputs.md" => Some(REF_INPUTS),
        "builtin://decia-ui-kit/references/containers.md" => Some(REF_CONTAINERS),
        "builtin://decia-ui-kit/references/feedback.md" => Some(REF_FEEDBACK),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decia_ui_kit_refs() {
        let md = read_file("builtin://decia-ui-kit/SKILL.md").expect("SKILL.md missing");
        assert!(md.contains("Classic"));
        assert!(md.contains("Glass"));
        assert!(md.contains("Liquid"));
        assert!(md.contains("tokens.md"));

        for r in [
            "builtin://decia-ui-kit/references/tokens.md",
            "builtin://decia-ui-kit/references/buttons.md",
            "builtin://decia-ui-kit/references/inputs.md",
            "builtin://decia-ui-kit/references/containers.md",
            "builtin://decia-ui-kit/references/feedback.md",
        ] {
            let content = read_file(r).unwrap_or_else(|| panic!("missing {}", r));
            assert!(content.contains("[data-theme=\"light\"]"), "{} must support light theme", r);
            assert!(content.contains("data-ui-template=\"glass\""), "{} must cover glass template", r);
            assert!(content.contains("data-ui-template=\"liquid\""), "{} must cover liquid template", r);
        }
    }
}
