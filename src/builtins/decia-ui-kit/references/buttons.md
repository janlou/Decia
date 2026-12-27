# Decia Buttons & Switches (Classic, Glass, Liquid — Dark + Light)

## 1. Standard, Primary & 2-Click Confirm Delete
```html
<button class="d-btn">Default</button>
<button class="d-btn d-btn-primary">Save</button>
<button class="d-btn d-btn-danger" onclick="confirmDelete(this, ()=>alert('Deleted'))">Delete</button>
```
```css
/* Classic */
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
[data-theme="light"] .d-btn-primary { color: #ffffff; }

.d-btn-danger { border-color: rgba(255,110,110,.25); background: rgba(255,110,110,.06); color: #fca5a5; }
.d-btn-danger:hover { border-color: rgba(255,110,110,.5); background: rgba(255,110,110,.12); }
.d-btn-danger.armed { border-color: rgba(255,90,90,.7); background: rgba(239,68,68,.24); color: #fff; }
[data-theme="light"] .d-btn-danger { background: #fee2e2; border-color: #fca5a5; color: #dc2626; }
[data-theme="light"] .d-btn-danger.armed { background: #ef4444; border-color: #b91c1c; color: #fff; }

/* Glass */
html[data-ui-template="glass"] .d-btn {
  border-radius: 999px; background: var(--gl-btn); border-color: var(--gl-ed);
  transition: transform .36s var(--glass-sp), background .2s ease, border-color .2s ease;
}
html[data-ui-template="glass"] .d-btn:hover { border-color: color-mix(in srgb, var(--accent) 48%, var(--gl-ed)); }
html[data-ui-template="glass"] .d-btn:active { transform: scale(.96); }
html[data-ui-template="glass"] .d-btn-primary {
  background: color-mix(in srgb, var(--accent) 88%, #fff 12%); color: #060b14;
  box-shadow: var(--gl-pill-rim);
}
html[data-ui-template="glass"][data-theme="light"] .d-btn-primary { color: #fff; background: var(--accent); }

/* Liquid */
html[data-ui-template="liquid"] .d-btn {
  border: none; border-radius: 999px; background: var(--lq-gel-soft);
  box-shadow: var(--lq-dome-bubble);
  transition: transform .34s var(--lq-bounce), background .2s ease, box-shadow .2s ease;
}
html[data-ui-template="liquid"] .d-btn:hover { background: var(--lq-gel-soft-hi); transform: translateY(-1px) scale(1.03); }
html[data-ui-template="liquid"] .d-btn:active { transform: scale(.95); }
html[data-ui-template="liquid"] .d-btn-primary {
  background: var(--lq-cta); color: var(--lq-cta-ink); box-shadow: var(--lq-dome-cta);
}
html[data-ui-template="liquid"] .d-btn-danger {
  background: linear-gradient(165deg, rgba(239,68,68,.24), rgba(185,28,28,.16)); color: #fca5a5;
}
html[data-ui-template="liquid"][data-theme="light"] .d-btn-danger {
  background: #fee2e2; color: #dc2626;
}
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
/* Classic */
.d-switch { position: relative; display: inline-block; width: 38px; height: 20px; cursor: pointer; }
.d-switch input { opacity: 0; width: 0; height: 0; }
.d-switch .slider { position: absolute; inset: 0; border-radius: 9999px; background: rgba(255,255,255,.12); transition: background .2s; }
.d-switch .slider::before { content: ''; position: absolute; width: 14px; height: 14px; left: 3px; top: 3px; border-radius: 50%; background: #aab; transition: transform .18s, background .18s; }
.d-switch input:checked + .slider { background: color-mix(in srgb, var(--accent2) 35%, transparent); }
.d-switch input:checked + .slider::before { transform: translateX(18px); background: var(--accent2); }
[data-theme="light"] .d-switch .slider { background: rgba(0,0,0,.15); }
[data-theme="light"] .d-switch .slider::before { background: #fff; }

/* Liquid volumetric gel switch */
html[data-ui-template="liquid"] .d-switch .slider {
  background: var(--lq-trough); box-shadow: var(--lq-dome-trough);
}
html[data-ui-template="liquid"] .d-switch input:checked + .slider {
  background: var(--lq-cta);
  box-shadow: inset 0 2px 6px rgba(0,0,0,.2), 0 0 12px color-mix(in srgb, var(--accent) 45%, transparent);
}
html[data-ui-template="liquid"] .d-switch .slider::before {
  box-shadow: inset 0 2px 3px #fff, 0 2px 6px rgba(0,0,0,.45);
  transition: transform .34s var(--lq-bounce);
}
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
/* Classic */
.d-seg { display: inline-flex; align-items: center; background: rgba(255,255,255,.04); border: 1px solid var(--border); border-radius: 20px; padding: 2px 3px; gap: 2px; }
.d-seg-btn { display: inline-flex; align-items: center; gap: .3rem; min-height: 24px; padding: 0 10px; border-radius: 14px; border: 1px solid transparent; background: transparent; color: var(--text-dim); font-size: .72rem; font-weight: 600; cursor: pointer; transition: all .16s; }
.d-seg-btn:hover { color: var(--text); background: rgba(255,255,255,.06); }
.d-seg-btn.active { background: color-mix(in srgb, var(--accent) 18%, rgba(255,255,255,.06)); color: var(--accent); border-color: color-mix(in srgb, var(--accent) 35%, transparent); }
[data-theme="light"] .d-seg { background: #f1f5f9; border-color: #e2e8f0; }
[data-theme="light"] .d-seg-btn:hover { color: #0f172a; background: #e2e8f0; }
[data-theme="light"] .d-seg-btn.active { background: linear-gradient(135deg, var(--accent2), var(--accent)); color: #0f172a; border-color: rgba(0,0,0,.1); }

/* Glass */
html[data-ui-template="glass"] .d-seg { background: var(--gl-well); border-color: var(--gl-ed); border-radius: 999px; }
html[data-ui-template="glass"] .d-seg-btn { border-radius: 999px; }
html[data-ui-template="glass"] .d-seg-btn.active {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
  border-color: color-mix(in srgb, var(--accent) 44%, transparent);
  color: var(--accent);
}

/* Liquid */
html[data-ui-template="liquid"] .d-seg { border: none; border-radius: 999px; background: var(--lq-trough); box-shadow: var(--lq-dome-trough); padding: 3px; }
html[data-ui-template="liquid"] .d-seg-btn { border: none; border-radius: 999px; color: var(--lq-mut); }
html[data-ui-template="liquid"] .d-seg-btn.active {
  background: var(--lq-gel-soft-hi); box-shadow: var(--lq-dome-bubble); color: var(--accent);
}
```
```js
function setSeg(btn) { btn.parentElement.querySelectorAll('.d-seg-btn').forEach(b => b.classList.remove('active')); btn.classList.add('active'); }
```
