# Decia Color Tokens & Templates (Classic, Glass, Liquid — Dark + Light)

Set on `<html>`:
- Theme: default Dark, or `data-theme="light"`
- Template: default/Classic (`data-ui-template="classic"`), `data-ui-template="glass"`, or `data-ui-template="liquid"`

## 1. Classic Base Tokens (Dark + Light)
```css
:root {
  --bg: #060b14;
  --surface: #0f1525;
  --surface-strong: #131e36;
  --text: #f0f2f8;
  --text-dim: #8892a5;
  --accent: #7ee787;
  --accent2: #58a6ff;
  --accent-peak: #eaffef;
  --danger: #ef4444;
  --warn: #f59e0b;
  --border: rgba(255,255,255,.07);
  --glass: rgba(255,255,255,.03);
  --card-bg: rgba(255,255,255,.025);
  --card-border: rgba(255,255,255,.07);
  --input-bg: rgba(255,255,255,.035);
  --input-border: rgba(255,255,255,.1);
  --modal-bg: rgba(15,21,37,.97);
  --modal-overlay: rgba(0,0,0,.55);
  --modal-backdrop: blur(4px);
  --compose-bg: #070e18;
  --bubble-bg: rgba(255,255,255,.075);
  --bubble-border: rgba(255,255,255,.12);
  --pop-bg: rgba(20,30,45,.96);
  --pop-border: rgba(255,255,255,.09);
  --chat-bg: radial-gradient(900px 650px at 20% 5%, #0b1d36 0%, #060b14 70%);
}
[data-theme="light"] {
  --bg: #f4f6fa;
  --surface: #ffffff;
  --surface-strong: #eaeff8;
  --text: #111827;
  --text-dim: #4b5563;
  --accent: #15803d;
  --accent2: #0284c7;
  --accent-peak: #dcfce7;
  --border: rgba(0,0,0,.08);
  --glass: rgba(0,0,0,.03);
  --card-bg: rgba(0,0,0,.02);
  --card-border: rgba(0,0,0,.08);
  --input-bg: #ffffff;
  --input-border: rgba(0,0,0,.15);
  --modal-bg: rgba(255,255,255,.98);
  --modal-overlay: rgba(15,23,42,.42);
  --modal-backdrop: blur(4px);
  --compose-bg: #ffffff;
  --bubble-bg: #ffffff;
  --bubble-border: rgba(0,0,0,.09);
  --pop-bg: rgba(255,255,255,.98);
  --pop-border: rgba(0,0,0,.12);
  --chat-bg: radial-gradient(900px 650px at 20% 5%, #e0eafc 0%, #f4f6fa 70%);
}
body {
  background: var(--bg);
  color: var(--text);
  font-family: 'Inter', 'Vazirmatn', system-ui, sans-serif;
  margin: 0;
}
```

## 2. Glass Template Tokens (`data-ui-template="glass"`)
```css
html[data-ui-template="glass"] {
  --glass-sp: cubic-bezier(.34, 1.45, .5, 1);
  --glass-ec: cubic-bezier(.6, 0, .15, 1);
  --gl-bg: #050914;
  --gl-ink: #eef2fa;
  --gl-mut: #8e9ab5;
  --gl-panel: linear-gradient(155deg, color-mix(in srgb, #121a30 96%, var(--accent) 4%), #090e1c 92%);
  --gl-panel-float: rgba(11, 17, 32, 0.94);
  --gl-rail: rgba(7, 11, 22, 0.72);
  --gl-card: rgba(255, 255, 255, 0.038);
  --gl-card-hover: rgba(255, 255, 255, 0.062);
  --gl-well: #060a14;
  --gl-ed: rgba(255, 255, 255, 0.11);
  --gl-rim-hi: rgba(255, 255, 255, 0.16);
  --gl-sh: rgba(2, 4, 14, 0.72);
  --gl-pill: rgba(14, 21, 40, 0.72);
  --gl-btn: rgba(255, 255, 255, 0.065);
  --gl-pill-rim:
    inset 1px 1px 0 rgba(255, 255, 255, 0.24),
    inset -1px -1px 0 color-mix(in srgb, var(--accent) 38%, transparent),
    inset 0 0 0 1px rgba(255, 255, 255, 0.05),
    0 16px 34px -18px var(--gl-sh);
  --gl-msg-user: linear-gradient(155deg, color-mix(in srgb, var(--accent) 16%, #141d35), color-mix(in srgb, var(--accent) 6%, #0d1426));
  --gl-msg-agent: rgba(10, 15, 28, 0.88);
  --bg: #050914;
  --text: #eef2fa;
  --text-dim: #8e9ab5;
  --chat-bg: transparent;
  --compose-bg: transparent;
}
html[data-ui-template="glass"][data-theme="light"] {
  --gl-bg: #e9eff8;
  --gl-ink: #111827;
  --gl-mut: #5c6780;
  --gl-panel: linear-gradient(155deg, #ffffff, color-mix(in srgb, #f3f7ff 94%, var(--accent) 6%));
  --gl-panel-float: rgba(255, 255, 255, 0.96);
  --gl-rail: #f4f7fc;
  --gl-card: #ffffff;
  --gl-card-hover: #eff3fb;
  --gl-well: #f1f5fc;
  --gl-ed: rgba(15, 23, 42, 0.10);
  --gl-rim-hi: #ffffff;
  --gl-sh: rgba(35, 48, 95, 0.20);
  --gl-pill: rgba(255, 255, 255, 0.84);
  --gl-btn: rgba(255, 255, 255, 0.72);
  --gl-pill-rim:
    inset 1px 1px 0 #ffffff,
    inset -1px -1px 0 color-mix(in srgb, var(--accent) 28%, transparent),
    inset 0 0 0 1px rgba(15, 23, 42, 0.06),
    0 14px 28px -16px var(--gl-sh);
  --gl-msg-user: linear-gradient(155deg, color-mix(in srgb, var(--accent) 11%, #ffffff), color-mix(in srgb, var(--accent) 4%, #f4f7fc));
  --gl-msg-agent: rgba(255, 255, 255, 0.92);
  --bg: #e9eff8;
  --text: #111827;
  --text-dim: #5c6780;
}
html[data-ui-template="glass"] body { background: var(--gl-bg); color: var(--gl-ink); }
```

## 3. Liquid Template Tokens (`data-ui-template="liquid"`)
```css
html[data-ui-template="liquid"] {
  --lq-bounce: cubic-bezier(0.32, 1.56, 0.44, 1);
  --lq-flow: cubic-bezier(0.65, 0.0, 0.12, 1);
  --lq-ease: cubic-bezier(0.18, 0.9, 0.25, 1);
  --lq-bg: #0b0b0e;
  --lq-ink: #f4f3f1;
  --lq-mut: #9a9691;
  --lq-gel: linear-gradient(175deg, #212128 0%, #17171c 58%, #131317 100%);
  --lq-gel-float: #1b1b21;
  --lq-gel-soft: linear-gradient(175deg, #292932 0%, #1f1f26 100%);
  --lq-gel-soft-hi: linear-gradient(175deg, color-mix(in srgb, var(--accent) 20%, #2a2a34) 0%, color-mix(in srgb, var(--accent2) 12%, #202028) 100%);
  --lq-gel-puddle: #17171c;
  --lq-trough: #0d0d11;
  --lq-rail: #121216;
  --lq-sh: rgba(0, 0, 0, 0.62);
  --lq-dome-panel:
    inset 0 1.5px 0 rgba(255, 255, 255, 0.14),
    inset 0 -1.5px 0 color-mix(in srgb, var(--accent) 16%, transparent),
    0 22px 44px -18px var(--lq-sh);
  --lq-dome-bubble:
    inset 0 2px 3px rgba(255, 255, 255, 0.22),
    inset 0 -3px 5px rgba(0, 0, 0, 0.42),
    0 10px 20px -8px rgba(0, 0, 0, 0.62);
  --lq-dome-cta:
    inset 0 2px 4px rgba(255, 255, 255, 0.50),
    inset 0 -3px 6px rgba(0, 0, 0, 0.22),
    0 10px 22px -8px color-mix(in srgb, var(--accent) 68%, transparent);
  --lq-dome-trough:
    inset 0 3px 10px rgba(0, 0, 0, 0.52),
    inset 0 -1px 0 rgba(255, 255, 255, 0.08);
  --lq-cta: linear-gradient(165deg, color-mix(in srgb, var(--accent), #ffffff 34%) 0%, var(--accent) 46%, var(--accent2) 100%);
  --lq-cta-ink: #0d0d10;
  --lq-user-gel: linear-gradient(165deg, color-mix(in srgb, var(--accent) 30%, #2a2a34) 0%, color-mix(in srgb, var(--accent2) 18%, #18181f) 100%);
  --bg: #0b0b0e;
  --text: #f4f3f1;
  --text-dim: #9a9691;
  --chat-bg: transparent;
  --compose-bg: transparent;
}
html[data-ui-template="liquid"][data-theme="light"] {
  --lq-bg: #f1efe9;
  --lq-ink: #1c1a17;
  --lq-mut: #746f68;
  --lq-gel: linear-gradient(175deg, #ffffff 0%, #f6f4ef 62%, #eeeae2 100%);
  --lq-gel-float: #faf9f5;
  --lq-gel-soft: linear-gradient(175deg, #ffffff 0%, #f2efe9 100%);
  --lq-gel-soft-hi: linear-gradient(175deg, color-mix(in srgb, var(--accent) 16%, #ffffff) 0%, color-mix(in srgb, var(--accent2) 10%, #f5f2eb) 100%);
  --lq-gel-puddle: #f8f6f2;
  --lq-trough: #e5e1d8;
  --lq-rail: #ebe7df;
  --lq-sh: rgba(45, 38, 28, 0.18);
  --lq-dome-panel:
    inset 0 1.5px 0 #ffffff,
    inset 0 -1.5px 0 color-mix(in srgb, var(--accent) 14%, transparent),
    0 20px 40px -16px var(--lq-sh);
  --lq-dome-bubble:
    inset 0 2px 3px #ffffff,
    inset 0 -3px 5px rgba(45, 38, 28, 0.15),
    0 10px 20px -8px rgba(45, 38, 28, 0.22);
  --lq-dome-cta:
    inset 0 2px 4px rgba(255, 255, 255, 0.56),
    inset 0 -3px 6px rgba(0, 0, 0, 0.18),
    0 10px 22px -8px color-mix(in srgb, var(--accent) 62%, transparent);
  --lq-dome-trough:
    inset 0 3px 9px rgba(45, 38, 28, 0.14),
    inset 0 -1.5px 0 rgba(255, 255, 255, 0.85);
  --lq-cta: linear-gradient(165deg, color-mix(in srgb, var(--accent), #ffffff 22%) 0%, var(--accent) 50%, var(--accent2) 100%);
  --lq-cta-ink: #ffffff;
  --lq-user-gel: linear-gradient(165deg, color-mix(in srgb, var(--accent) 18%, #ffffff) 0%, color-mix(in srgb, var(--accent2) 12%, #f4f1ea) 100%);
  --bg: #f1efe9;
  --text: #1c1a17;
  --text-dim: #746f68;
}
html[data-ui-template="liquid"] body { background: var(--lq-bg); color: var(--lq-ink); }
```
