/// Built-in virtual skills embedded directly in the binary (no folder on disk, cannot be deleted, disabled by default).

pub struct BuiltinSkillMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub path: &'static str,
    pub has_references: bool,
    pub has_scripts: bool,
}

pub const DECIA_UI_KIT_META: BuiltinSkillMeta = BuiltinSkillMeta {
    id: "decia-ui-kit",
    name: "Decia UI Kit",
    description: "Decia-style UI components (HTML/CSS/JS) with Dark & Light themes and color tokens.",
    path: "builtin://decia-ui-kit/SKILL.md",
    has_references: true,
    has_scripts: false,
};

pub fn all_builtin_skills() -> &'static [BuiltinSkillMeta] {
    &[DECIA_UI_KIT_META]
}

pub fn is_builtin_skill(id: &str) -> bool {
    all_builtin_skills().iter().any(|s| s.id == id)
}

pub fn is_builtin_path(path: &str) -> bool {
    path.trim().starts_with("builtin://")
}

pub fn read_builtin_file(path: &str) -> Option<&'static str> {
    let norm = path.trim().replace('\\', "/");
    match norm.as_str() {
        "builtin://decia-ui-kit/SKILL.md" | "builtin://decia-ui-kit/skill.md" => Some(SKILL_MD),
        "builtin://decia-ui-kit/references/tokens.md" => Some(REF_TOKENS),
        "builtin://decia-ui-kit/references/buttons.md" => Some(REF_BUTTONS),
        "builtin://decia-ui-kit/references/inputs.md" => Some(REF_INPUTS),
        "builtin://decia-ui-kit/references/containers.md" => Some(REF_CONTAINERS),
        "builtin://decia-ui-kit/references/feedback.md" => Some(REF_FEEDBACK),
        _ => None,
    }
}

const SKILL_MD: &str = r#"---
name: Decia UI Kit
description: Compact Decia-style UI components (HTML/CSS/JS) with Dark & Light themes and color tokens.
---

# Decia UI Kit (Minimal Samples)

Use these raw, token-efficient snippets to build apps matching Decia's visual style.
Dark theme is default (`:root`); add `data-theme="light"` on `<html>` or `<body>` for Light mode.

## Progressive Disclosure (Read Only What You Need)
Do NOT read all reference files at once. Call `read_file` only on the section(s) required:
- `builtin://decia-ui-kit/references/tokens.md` — Dark/Light CSS variables, color palette, typography & theme toggle.
- `builtin://decia-ui-kit/references/buttons.md` — Standard, Primary, Delete (2-click confirm), Toggle Switch & Segmented Switch (Compose/Browser style).
- `builtin://decia-ui-kit/references/inputs.md` — Text/Select inputs & Password input with eye toggle.
- `builtin://decia-ui-kit/references/containers.md` — Window/Modal box (with & without header), Cards & Collapsible section.
- `builtin://decia-ui-kit/references/feedback.md` — Badges/Chips, Toast pill & thin themed Scrollbar.
"#;

const REF_TOKENS: &str = r#"# Decia Color Tokens & Theme (Dark + Light)

```css
:root {
  --bg: #060b14;
  --surface: #0f1525;
  --surface-strong: #131e36;
  --text: #f0f2f8;
  --text-dim: #8892a5;
  --accent: #7ee787;   /* Green accent */
  --accent2: #58a6ff;  /* Blue accent */
  --danger: #ef4444;
  --warn: #f59e0b;
  --border: rgba(255,255,255,.07);
  --card-bg: rgba(255,255,255,.025);
  --card-border: rgba(255,255,255,.07);
  --input-bg: rgba(255,255,255,.035);
  --input-border: rgba(255,255,255,.1);
  --modal-bg: rgba(15,21,37,.97);
  --modal-overlay: rgba(6,11,20,.72);
  --pop-bg: rgba(20,30,45,.96);
}
[data-theme="light"] {
  --bg: #f4f6fa;
  --surface: #ffffff;
  --surface-strong: #eaeff8;
  --text: #111827;
  --text-dim: #4b5563;
  --border: rgba(0,0,0,.08);
  --card-bg: rgba(0,0,0,.02);
  --card-border: rgba(0,0,0,.08);
  --input-bg: #ffffff;
  --input-border: rgba(0,0,0,.15);
  --modal-bg: rgba(255,255,255,.98);
  --modal-overlay: rgba(15,23,42,.42);
  --pop-bg: rgba(255,255,255,.98);
}
body {
  background: var(--bg);
  color: var(--text);
  font-family: 'Inter', 'Vazirmatn', system-ui, sans-serif;
  margin: 0;
}
```
"#;

const REF_BUTTONS: &str = r#"# Decia Buttons & Switches (Dark + Light)

## 1. Standard, Primary & 2-Click Confirm Delete
```html
<button class="d-btn">Default</button>
<button class="d-btn d-btn-primary">Save</button>
<button class="d-btn d-btn-danger" onclick="confirmDelete(this, ()=>alert('Deleted'))">Delete</button>
```
```css
.d-btn {
  display: inline-flex; align-items: center; gap: .38rem;
  padding: .36rem .75rem; border-radius: .45rem; font-size: .76rem; font-weight: 600;
  border: 1px solid rgba(255,255,255,.12); background: rgba(255,255,255,.05);
  color: var(--text); cursor: pointer; transition: all .15s; white-space: nowrap;
}
.d-btn:hover { border-color: color-mix(in srgb, var(--accent) 60%, transparent); background: rgba(255,255,255,.09); }
[data-theme="light"] .d-btn { background: rgba(0,0,0,.04); border-color: rgba(0,0,0,.14); }
[data-theme="light"] .d-btn:hover { background: rgba(0,0,0,.08); border-color: var(--accent); }

.d-btn-primary { border: none; background: var(--accent); color: #060b14; font-weight: 700; }
.d-btn-primary:hover { filter: brightness(1.1); background: var(--accent); }

.d-btn-danger { border-color: rgba(255,110,110,.25); background: rgba(255,110,110,.06); color: #fca5a5; }
.d-btn-danger:hover { border-color: rgba(255,110,110,.5); background: rgba(255,110,110,.12); }
.d-btn-danger.armed { border-color: rgba(255,90,90,.7); background: rgba(239,68,68,.24); color: #fff; }
[data-theme="light"] .d-btn-danger { background: #fee2e2; border-color: #fca5a5; color: #dc2626; }
[data-theme="light"] .d-btn-danger.armed { background: #ef4444; border-color: #b91c1c; color: #fff; }
```
```js
function confirmDelete(btn, onConfirm) {
  if (btn.dataset.arm !== '1') {
    btn.dataset.arm = '1'; btn.classList.add('armed');
    const orig = btn.textContent; btn.dataset.orig = orig; btn.textContent = 'Confirm?';
    setTimeout(() => { if (btn.dataset.arm === '1') { delete btn.dataset.arm; btn.classList.remove('armed'); btn.textContent = orig; } }, 3500);
    return;
  }
  delete btn.dataset.arm; btn.classList.remove('armed'); btn.textContent = btn.dataset.orig || 'Delete';
  onConfirm && onConfirm();
}
```

## 2. Toggle Switch
```html
<label class="d-switch"><input type="checkbox" checked><span class="slider"></span></label>
```
```css
.d-switch { position: relative; display: inline-block; width: 38px; height: 20px; cursor: pointer; }
.d-switch input { opacity: 0; width: 0; height: 0; }
.d-switch .slider { position: absolute; inset: 0; border-radius: 9999px; background: rgba(255,255,255,.12); transition: background .2s; }
.d-switch .slider::before { content: ''; position: absolute; width: 14px; height: 14px; left: 3px; top: 3px; border-radius: 50%; background: #aab; transition: transform .18s, background .18s; }
.d-switch input:checked + .slider { background: color-mix(in srgb, var(--accent2) 35%, transparent); }
.d-switch input:checked + .slider::before { transform: translateX(18px); background: var(--accent2); }
[data-theme="light"] .d-switch .slider { background: rgba(0,0,0,.15); }
[data-theme="light"] .d-switch .slider::before { background: #fff; }
```

## 3. Pill Segmented Switch (Compose / Browser Style)
```html
<div class="d-seg">
  <button class="d-seg-btn active" onclick="setSeg(this)">
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>
    <span>Compose</span>
  </button>
  <button class="d-seg-btn" onclick="setSeg(this)">
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/></svg>
    <span>Browser</span>
  </button>
</div>
```
```css
.d-seg { display: inline-flex; align-items: center; background: rgba(255,255,255,.04); border: 1px solid var(--border); border-radius: 20px; padding: 2px 3px; gap: 2px; }
.d-seg-btn { display: inline-flex; align-items: center; gap: .3rem; min-height: 24px; padding: 0 10px; border-radius: 14px; border: 1px solid transparent; background: transparent; color: var(--text-dim); font-size: .72rem; font-weight: 600; cursor: pointer; transition: all .16s; }
.d-seg-btn:hover { color: var(--text); background: rgba(255,255,255,.06); }
.d-seg-btn.active { background: color-mix(in srgb, var(--accent) 18%, rgba(255,255,255,.06)); color: var(--accent); border-color: color-mix(in srgb, var(--accent) 35%, transparent); }
[data-theme="light"] .d-seg { background: #f1f5f9; border-color: #e2e8f0; }
[data-theme="light"] .d-seg-btn:hover { color: #0f172a; background: #e2e8f0; }
[data-theme="light"] .d-seg-btn.active { background: linear-gradient(135deg, var(--accent2), var(--accent)); color: #0f172a; border-color: rgba(0,0,0,.1); }
```
```js
function setSeg(btn) { btn.parentElement.querySelectorAll('.d-seg-btn').forEach(b => b.classList.remove('active')); btn.classList.add('active'); }
```
"#;

const REF_INPUTS: &str = r#"# Decia Form & Password Inputs (Dark + Light)

## 1. Standard Text & Select Field
```html
<div class="d-field">
  <label>Model Name</label>
  <input type="text" placeholder="Enter value..." autocomplete="off" spellcheck="false" />
</div>
```
```css
.d-field { display: flex; flex-direction: column; gap: .32rem; }
.d-field label { font-size: .76rem; font-weight: 600; color: var(--text-dim); }
.d-field input, .d-field select {
  width: 100%; box-sizing: border-box; padding: .45rem .65rem; border-radius: .45rem;
  border: 1px solid var(--input-border); background: var(--input-bg);
  color: var(--text); font-size: .84rem; outline: none; transition: border-color .15s, box-shadow .15s;
}
.d-field input:focus, .d-field select:focus {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 15%, transparent);
}
```

## 2. Password Input with Eye Toggle
```html
<div class="d-field">
  <label>API Key</label>
  <div class="d-pw-wrap">
    <input type="password" placeholder="sk-..." autocomplete="new-password" />
    <button type="button" class="d-pw-eye" onclick="togglePw(this)" aria-label="Toggle">
      <svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>
    </button>
  </div>
</div>
```
```css
.d-pw-wrap { position: relative; display: flex; align-items: center; width: 100%; }
.d-pw-wrap input { padding-inline-end: 2.15rem; }
.d-pw-eye {
  position: absolute; inset-inline-end: .4rem; top: 50%; transform: translateY(-50%);
  width: 26px; height: 26px; display: inline-flex; align-items: center; justify-content: center;
  border: none; border-radius: .35rem; background: transparent; color: var(--text-dim); cursor: pointer;
}
.d-pw-eye:hover { color: var(--text); background: rgba(255,255,255,.07); }
[data-theme="light"] .d-pw-eye:hover { background: rgba(0,0,0,.06); }
.d-pw-eye svg { width: 15px; height: 15px; stroke: currentColor; fill: none; stroke-width: 1.9; stroke-linecap: round; stroke-linejoin: round; }
```
```js
function togglePw(btn) {
  const inp = btn.closest('.d-pw-wrap').querySelector('input');
  const show = inp.type === 'password';
  inp.type = show ? 'text' : 'password';
  btn.innerHTML = show
    ? '<svg viewBox="0 0 24 24"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19m-6.72-1.07a3 3 0 1 1-4.24-4.24"/><line x1="1" y1="1" x2="23" y2="23"/></svg>'
    : '<svg viewBox="0 0 24 24"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>';
}
```
"#;

const REF_CONTAINERS: &str = r#"# Decia Windows, Cards & Collapsibles (Dark + Light)

## 1. Window / Modal Box (With Header & Headerless)
```html
<!-- With Header -->
<div class="d-win">
  <div class="d-win-head"><b>Window Title</b></div>
  <div class="d-win-body">Content here...</div>
</div>
<!-- Headerless -->
<div class="d-win"><div class="d-win-body">Headerless content...</div></div>
```
```css
.d-win {
  width: min(440px, 92vw); background: var(--modal-bg); border: 1px solid var(--border);
  border-radius: 1rem; box-shadow: 0 20px 60px rgba(0,0,0,.6); overflow: hidden;
}
[data-theme="light"] .d-win { box-shadow: 0 18px 48px rgba(0,0,0,.14); }
.d-win-head {
  display: flex; align-items: center; justify-content: space-between;
  padding: .75rem 1rem; border-bottom: 1px solid var(--border); font-size: .88rem;
}
.d-win-body { padding: 1rem; }
```

## 2. Standard & Compact Status Card
```html
<div class="d-card">
  <div class="d-card-head">
    <span class="d-dot on"></span><b>Card Title</b>
    <button class="d-btn" style="margin-inline-start:auto;">Action</button>
  </div>
  <p class="d-hint">Compact description text.</p>
</div>
```
```css
.d-card { background: var(--card-bg); border: 1px solid var(--card-border); border-radius: .85rem; padding: .9rem 1.05rem; }
.d-card-head { display: flex; align-items: center; gap: .5rem; font-size: .88rem; }
.d-hint { font-size: .74rem; color: var(--text-dim); margin: .4rem 0 0; line-height: 1.45; }
.d-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--text-dim); opacity: .45; }
.d-dot.on { background: var(--accent); opacity: 1; box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 60%, transparent); }
```

## 3. Collapsible Section (Default Closed)
```html
<div class="d-fold">
  <div class="d-fold-head" onclick="this.parentElement.classList.toggle('open')">
    <span class="d-fold-arrow">▶</span><b>Details</b>
  </div>
  <div class="d-fold-body">Hidden details until clicked.</div>
</div>
```
```css
.d-fold { background: var(--card-bg); border: 1px solid var(--card-border); border-radius: .75rem; overflow: hidden; }
.d-fold-head { display: flex; align-items: center; gap: .5rem; padding: .6rem .85rem; cursor: pointer; user-select: none; font-size: .82rem; }
.d-fold-arrow { font-size: .65rem; transition: transform .16s; opacity: .7; }
.d-fold.open .d-fold-arrow { transform: rotate(90deg); }
.d-fold-body { display: none; padding: .75rem .85rem; border-top: 1px solid var(--border); font-size: .78rem; }
.d-fold.open .d-fold-body { display: block; }
```
"#;

const REF_FEEDBACK: &str = r#"# Decia Badges, Toast & Scrollbar (Dark + Light)

## 1. Status Badges / Chips
```html
<span class="d-badge good">Connected</span>
<span class="d-badge warn">Pending</span>
<span class="d-badge info">v1.0</span>
```
```css
.d-badge { display: inline-flex; align-items: center; padding: .15rem .48rem; border-radius: 999px; font-size: .68rem; font-weight: 600; border: 1px solid var(--border); background: var(--card-bg); color: var(--text-dim); }
.d-badge.good { color: #10b981; border-color: rgba(16,185,129,.35); background: rgba(16,185,129,.1); }
.d-badge.warn { color: #f59e0b; border-color: rgba(245,158,11,.35); background: rgba(245,158,11,.1); }
.d-badge.info { color: var(--accent2); border-color: color-mix(in srgb, var(--accent2) 35%, transparent); background: color-mix(in srgb, var(--accent2) 12%, transparent); }
```

## 2. Floating Toast Pill
```html
<div id="dToast" class="d-toast">Saved!</div>
```
```css
.d-toast {
  position: fixed; top: 1rem; left: 50%; transform: translateX(-50%) translateY(-16px);
  opacity: 0; pointer-events: none; z-index: 999;
  padding: .42rem .9rem; border-radius: 999px; font-size: .78rem; font-weight: 600;
  background: var(--pop-bg); border: 1px solid var(--border); color: var(--text);
  box-shadow: 0 10px 30px rgba(0,0,0,.35); transition: all .2s;
}
.d-toast.show { opacity: 1; transform: translateX(-50%) translateY(0); }
```
```js
function showToast(msg) {
  const t = document.getElementById('dToast'); t.textContent = msg; t.classList.add('show');
  setTimeout(() => t.classList.remove('show'), 2200);
}
```

## 3. Thin Themed Scrollbar
```css
.d-scroll::-webkit-scrollbar { width: 6px; height: 6px; }
.d-scroll::-webkit-scrollbar-track { background: transparent; }
.d-scroll::-webkit-scrollbar-thumb { background: rgba(255,255,255,.15); border-radius: 999px; }
[data-theme="light"] .d-scroll::-webkit-scrollbar-thumb { background: rgba(0,0,0,.18); }
```
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_skill_paths_and_refs() {
        assert!(is_builtin_skill("decia-ui-kit"));
        assert!(!is_builtin_skill("non-existent-skill"));
        assert!(is_builtin_path("builtin://decia-ui-kit/SKILL.md"));
        assert!(!is_builtin_path("C:/Users/test/SKILL.md"));

        let md = read_builtin_file("builtin://decia-ui-kit/SKILL.md").expect("SKILL.md missing");
        assert!(md.contains("Progressive Disclosure"));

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
