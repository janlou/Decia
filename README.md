<div align="center">

<img width="1920" height="762" alt="postercuted" src="https://github.com/user-attachments/assets/077c1412-cd8a-48b4-8e72-95a078a2f319" />


*A fast, token-efficient desktop AI coding & automation agent built in Rust.*

[![License](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-brightgreen.svg)](#building-desktop-app-from-source)
[![Core](https://img.shields.io/badge/Backend-Rust-orange.svg)](#architecture)

</div>

---

**Decia** is engineered from the ground up around two core goals: **dramatically reducing token costs** and **maximizing execution speed** — even on modest hardware. By combining a lightweight compiled **Rust** backend with native OS WebViews, Decia avoids heavy Electron/Chromium overhead while giving you full control over models, context, and local privacy.

## What Makes Decia Different

- **Non-Interruptive Mid-Task Message Editing & Live Tips** — Edit your sent message mid-run or send a quick tip while the agent is working without restarting active work.
- **Dual-Model Decision & Advisor Orchestration** — Delegates routing, planning, risk checks, and verification to fast Decision/Classification models and optionally consults a stronger **Advisor** model for upfront roadmaps and mid-task guidance.
- **Sequential `batch` Pipeline & Token Optimization** — Execute ordered multi-tool sequences (`edit`/`write`/`run`/`read`) in a single round-trip with stop-on-first-error, automatic pre-overflow compaction, head+tail trimming, and isolated sub-agent memory.
- **Voice Assistant (Local & Online Audio)** — Built-in wake-word/push-to-talk Voice Assistant supporting local Whisper models, online **Transcription** models, and optional **Speech (TTS)** reply playback with adjustable speed (`1x–3x`), caching, and live word highlighting.
- **DAP (Decia AutoPilot)** — Low-token OS screen observer and mouse/keyboard autopilot via accessibility trees (no vision model required), plus headless OS file/clipboard/app tools.
- **Decia Writer (`.docx` & PDF)** — Headless Word document & HTML engine with full RTL/Persian + Kashida justification support, low-token range reading/editing, optional `pdf=true` export (LibreOffice / Word COM / headless browser), and inline PDF preview.
- **Project Memory (`DECIA.md`), `remember` & Dreaming** — Save lasting preferences/rules on the fly with `remember`, refined automatically in the background by **Dreaming**.
- **Local Semantic Codebase Search** — Built-in local embedding inference paired with SQLite FTS5 indexing pinpoints exact symbols and files in large codebases without wasting tokens reading entire repositories.
- **Free-Tier Rate-Limit & Connection Resilience** — Automatically adapts output budgets on tight TPM limits, pauses cleanly with a per-session `Limit reached` banner (`60s` / `90s` auto-retry countdown), and lets you switch providers/models mid-task and resume from the exact checkpoint without losing progress.
- **Native Integrated Browser** — Live embedded browser pane with smooth navigation, back/forward controls, and low-token text/element extraction for agent browsing.
- **Three UI Templates & Rich Message Tools** — Choose between **Classic**, **Glass**, and **Liquid** templates (Dark & Light), with copy, TTS playback, bookmarks, minimap markers, and in-chat search.
- **OS-Level Sandbox & Multi-Platform Native Core** — Compiled Rust core (`opt-level = "s"`, `lto = "thin"`, `strip = true`) with strict read/write permission scoping, DB-stored encryption key (`ChaCha20-Poly1305`), Windows Job Object containment, and **Reduced Motion** support.

---

## System Requirements

Decia's Rust + Tauri v2 architecture keeps memory and CPU footprint low. Enabling **Reduced Motion** (`Settings → Appearance`) disables UI animations for even smoother performance on low-spec hardware.

| Component | Minimum | Recommended |
|---|---|---|
| **OS** | Windows 10 (64-bit), macOS 11+, Ubuntu 22.04+ | Windows 11, macOS 13+, Ubuntu 24.04+ |
| **CPU** | 2-core x64 / ARM64 | 4-core+ modern CPU |
| **RAM (Core App)** | **2 GB** (4 GB with **Reduced Motion** for heavy sessions) | **8 GB+** |
| **Disk Space** | ~100 MB (app + SQLite state) | 1 GB+ (if caching local embedding models) |

> **Local Embedding Models (Semantic Search):**
> Running local embedding models on-device for **Semantic Search** requires at least **4 GB RAM** (with **8 GB RAM** recommended for large repositories) and ~300–600 MB of free disk space for the model weights. On lower-memory systems, Decia automatically falls back to lightweight FTS5 structural search.

---

## Architecture

- `src/` — Rust backend core (Axum HTTP/NDJSON server, SQLite storage, OS sandbox, agent loop, decision/advisor engine, `builtins/` for DAP, Decia Writer & Decia UI Kit, local embeddings, voice/audio, and embedded Vanilla JS/CSS UI)
- `src-tauri/` — Desktop shell (native WebView2 / WKWebView / WebKitGTK, tray & multi-OS bundling)
- `vendor/whisper-rs-sys/` — Patched local build of `whisper.cpp` bindings required for offline voice transcription
- `installer/` — Windows NSIS installer packaging
- `assets/` — Application icons and vector assets

---

## Building Desktop App from Source

### Prerequisites
- **Rust** (stable toolchain)
- **Desktop Bundler CLI:** `cargo install tauri-cli --version "^2"`
- **Linux only (Debian/Ubuntu):**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libasound2-dev
  ```

### Test & Build
```bash
# Run unit tests
cargo test --lib -- --test-threads=1

# Build desktop installer for current OS (Windows .exe, macOS .dmg, Linux .deb / .AppImage)
cd src-tauri
cargo tauri build
```

Automated CI and multi-OS release builds (Windows, macOS Apple Silicon/Intel, and Linux) are configured in [`.github/workflows/`](.github/workflows/).

---

## License

Licensed under the **GNU General Public License v3.0 or later (GPL-3.0-or-later)** — see [LICENSE](LICENSE) for full terms.
