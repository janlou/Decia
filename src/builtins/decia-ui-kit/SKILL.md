---
name: Decia UI Kit
description: Compact UI snippets (HTML/CSS/JS) for Classic, Glass & Liquid, Dark/Light.
---
templates: Classic(default :root dark #060b14 / light #f4f6fa), Glass(data-ui-template="glass"), Liquid(data-ui-template="liquid").
theme: default dark; set data-theme="light" on <html> for light.
refs (read only needed via `read`):
- builtin://decia-ui-kit/references/tokens.md (CSS vars, Dark/Light, Classic/Glass/Liquid)
- builtin://decia-ui-kit/references/buttons.md (btn/primary/2-click delete/switch/segmented pill)
- builtin://decia-ui-kit/references/inputs.md (text/select/password eye toggle)
- builtin://decia-ui-kit/references/containers.md (modals NO x close btn/cards/collapsible)
- builtin://decia-ui-kit/references/feedback.md (badges/toast/scrollbar)
rules: modals close via backdrop click or Esc (never add x close btn).
