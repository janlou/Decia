# Decia Badges, Toast & Scrollbar (Classic, Glass, Liquid — Dark + Light)

## 1. Status Badges / Chips
```html
<span class="d-badge good">Connected</span>
<span class="d-badge warn">Pending</span>
<span class="d-badge info">v1.0</span>
```
```css
/* Classic */
.d-badge { display: inline-flex; align-items: center; padding: .15rem .48rem; border-radius: 999px; font-size: .68rem; font-weight: 600; border: 1px solid var(--border); background: var(--card-bg); color: var(--text-dim); }
.d-badge.good { color: #10b981; border-color: rgba(16,185,129,.35); background: rgba(16,185,129,.1); }
.d-badge.warn { color: #f59e0b; border-color: rgba(245,158,11,.35); background: rgba(245,158,11,.1); }
.d-badge.info { color: var(--accent2); border-color: color-mix(in srgb, var(--accent2) 35%, transparent); background: color-mix(in srgb, var(--accent2) 12%, transparent); }

/* Glass */
html[data-ui-template="glass"] .d-badge { border-color: var(--gl-ed); background: var(--gl-btn); }

/* Liquid */
html[data-ui-template="liquid"] .d-badge { border: none; box-shadow: var(--lq-dome-bubble); background: var(--lq-gel-soft); }
html[data-ui-template="liquid"] .d-badge.good { background: rgba(16,185,129,.16); color: #10b981; }
html[data-ui-template="liquid"] .d-badge.warn { background: rgba(245,158,11,.16); color: #f59e0b; }
html[data-ui-template="liquid"] .d-badge.info { background: color-mix(in srgb, var(--accent2) 18%, transparent); color: var(--accent2); }
```

## 2. Floating Toast Pill
```html
<div id="dToast" class="d-toast">Saved!</div>
```
```css
/* Classic */
.d-toast {
  position: fixed; top: 1rem; left: 50%; transform: translateX(-50%) translateY(-16px);
  opacity: 0; pointer-events: none; z-index: 999;
  padding: .42rem .9rem; border-radius: 999px; font-size: .78rem; font-weight: 600;
  background: var(--pop-bg); border: 1px solid var(--border); color: var(--text);
  box-shadow: 0 10px 30px rgba(0,0,0,.35); transition: all .2s;
}
.d-toast.show { opacity: 1; transform: translateX(-50%) translateY(0); }

/* Glass */
html[data-ui-template="glass"] .d-toast {
  background: var(--gl-panel-float); border-color: var(--gl-ed);
  box-shadow: var(--gl-pill-rim);
}

/* Liquid */
html[data-ui-template="liquid"] .d-toast {
  border: none; border-radius: 999px; background: var(--lq-gel-float);
  box-shadow: var(--lq-dome-panel);
  transition: opacity .22s ease, transform .36s var(--lq-bounce);
}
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
.d-scroll::-webkit-scrollbar-thumb:hover { background: rgba(255,255,255,.28); }
[data-theme="light"] .d-scroll::-webkit-scrollbar-thumb { background: rgba(0,0,0,.18); }
[data-theme="light"] .d-scroll::-webkit-scrollbar-thumb:hover { background: rgba(0,0,0,.32); }
```
