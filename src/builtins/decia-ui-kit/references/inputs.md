# Decia Form & Password Inputs (Classic, Glass, Liquid — Dark + Light)

## 1. Standard Text & Select Field
```html
<div class="d-field">
  <label>Model Name</label>
  <input type="text" placeholder="Enter value..." autocomplete="off" spellcheck="false" />
</div>
```
```css
/* Classic */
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

/* Glass */
html[data-ui-template="glass"] .d-field input,
html[data-ui-template="glass"] .d-field select {
  border-radius: 14px; background: var(--gl-well); border: 1px solid var(--gl-ed); color: var(--gl-ink);
}

/* Liquid recessed silicone wells */
html[data-ui-template="liquid"] .d-field input,
html[data-ui-template="liquid"] .d-field select {
  border: none; border-radius: 20px; background: var(--lq-trough);
  box-shadow: var(--lq-dome-trough); color: var(--lq-ink); padding: .52rem .85rem;
}
html[data-ui-template="liquid"] .d-field input:focus,
html[data-ui-template="liquid"] .d-field select:focus {
  box-shadow: var(--lq-dome-trough), 0 0 0 2px color-mix(in srgb, var(--accent) 32%, transparent);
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
html[data-ui-template="liquid"] .d-pw-eye { border-radius: 999px; }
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
