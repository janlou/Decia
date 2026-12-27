# Decia Windows, Cards & Collapsibles (Classic, Glass, Liquid — Dark + Light)

> Convention: Decia modals/popups do **not** include an `×` close button — clicking the overlay backdrop or pressing `Esc` closes them.

## 1. Window / Modal Box (With Header & Headerless)
```html
<!-- With Header (no close button) -->
<div class="d-win">
  <div class="d-win-head"><b>Window Title</b></div>
  <div class="d-win-body">Content here...</div>
</div>
<!-- Headerless -->
<div class="d-win"><div class="d-win-body">Headerless content...</div></div>
```
```css
/* Classic */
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

/* Glass */
html[data-ui-template="glass"] .d-win {
  border-radius: 28px; background: var(--gl-panel); border: 1px solid var(--gl-ed);
  box-shadow: inset 0 1px 0 var(--gl-rim-hi), 0 28px 70px -20px var(--gl-sh);
}
html[data-ui-template="glass"] .d-win-head { background: transparent; border-bottom: 1px solid var(--gl-ed); }

/* Liquid */
html[data-ui-template="liquid"] .d-win {
  border: none; border-radius: 32px; background: var(--lq-gel-float);
  box-shadow: var(--lq-dome-panel);
}
html[data-ui-template="liquid"] .d-win-head {
  border-bottom: none; padding: 1.1rem 1.5rem .8rem;
}
html[data-ui-template="liquid"] .d-win-body { padding: 1rem 1.5rem 1.35rem; }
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
/* Classic */
.d-card { background: var(--card-bg); border: 1px solid var(--card-border); border-radius: .85rem; padding: .9rem 1.05rem; }
.d-card-head { display: flex; align-items: center; gap: .5rem; font-size: .88rem; }
.d-hint { font-size: .74rem; color: var(--text-dim); margin: .4rem 0 0; line-height: 1.45; }
.d-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--text-dim); opacity: .45; }
.d-dot.on { background: var(--accent); opacity: 1; box-shadow: 0 0 8px color-mix(in srgb, var(--accent) 60%, transparent); }

/* Glass */
html[data-ui-template="glass"] .d-card {
  border-radius: 20px; background: var(--gl-card); border: 1px solid var(--gl-ed);
  transition: border-color .25s ease, background .25s ease, transform .35s var(--glass-sp);
}
html[data-ui-template="glass"] .d-card:hover {
  background: var(--gl-card-hover); border-color: color-mix(in srgb, var(--accent) 45%, var(--gl-ed));
}

/* Liquid */
html[data-ui-template="liquid"] .d-card {
  border: none; border-radius: 26px; background: var(--lq-gel-soft);
  box-shadow: var(--lq-dome-bubble);
  transition: transform .34s var(--lq-bounce), background .22s ease;
}
html[data-ui-template="liquid"] .d-card:hover {
  transform: translateY(-2px) scale(1.01); background: var(--lq-gel-soft-hi);
}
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
/* Classic */
.d-fold { background: var(--card-bg); border: 1px solid var(--card-border); border-radius: .75rem; overflow: hidden; }
.d-fold-head { display: flex; align-items: center; gap: .5rem; padding: .6rem .85rem; cursor: pointer; user-select: none; font-size: .82rem; }
.d-fold-arrow { font-size: .65rem; transition: transform .16s; opacity: .7; }
.d-fold.open .d-fold-arrow { transform: rotate(90deg); }
.d-fold-body { display: none; padding: .75rem .85rem; border-top: 1px solid var(--border); font-size: .78rem; }
.d-fold.open .d-fold-body { display: block; }

/* Glass */
html[data-ui-template="glass"] .d-fold { border-radius: 18px; background: var(--gl-card); border-color: var(--gl-ed); }
html[data-ui-template="glass"] .d-fold-body { border-top-color: var(--gl-ed); }

/* Liquid */
html[data-ui-template="liquid"] .d-fold { border: none; border-radius: 22px; background: var(--lq-gel-soft); box-shadow: var(--lq-dome-bubble); }
html[data-ui-template="liquid"] .d-fold-body { border-top: none; background: var(--lq-trough); box-shadow: var(--lq-dome-trough); }
```
