<div align="center">

<img src="assets/decia_icon.png" alt="Decia Logo" width="88" />

# Decia

**Speed by Decision, Power by LLM**

*A fast, token-efficient desktop AI coding & automation agent built in Rust.*

[![License](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Platforms](https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-brightgreen.svg)](#building-desktop-app-from-source)
[![Core](https://img.shields.io/badge/Backend-Rust-orange.svg)](#architecture)

</div>

---

**Decia** is engineered from the ground up around two core goals: **dramatically reducing token costs** and **maximizing execution speed** — even on modest hardware. By combining a lightweight compiled **Rust** backend with native OS WebViews, Decia avoids heavy Electron/Chromium overhead while giving you full control over models, context, and local privacy.

## What Makes Decia Different

- **Non-Interruptive Mid-Task Message Editing** — No matter what stage the agent is currently in while executing your request, if you see things progressing well but realize you missed a detail, you can edit your sent message mid-run without interrupting or restarting the active work.
- **Dual-Model Decision Orchestration** — Strategically delegates routing, planning, risk checks, and verification to fast Decision/Classification models instead of burning expensive main LLM tokens, delivering noticeably faster project execution.
- **Continuous Context & Token Cost Optimization** — Automatic pre-overflow history compaction, smart head+tail tool output trimming, and isolated sub-agent memory keep context lean and prevent runaway token bills.
- **Local Semantic Codebase Search** — Built-in local embedding inference paired with SQLite FTS5 indexing pinpoints exact symbols and files in large codebases without wasting tokens reading entire repositories.
- **Free-Tier Rate-Limit & Connection Resilience** — Automatically adapts output budgets on tight TPM limits, pauses cleanly with a per-session `Limit reached` banner (`60s` / `90s` auto-retry countdown), and lets you switch providers/models mid-task and resume from the exact checkpoint without losing progress.
- **Live-Supervised Browser Automation** — Run automated web workflows inside an integrated browser pane where you can watch every action in real time and step in whenever needed.
- **Ergonomic Compose & Touch-Style Chat Scrolling** — Purpose-built compose editor with per-attachment reference labels (`Add reference`) and smooth phone-like grab-and-drag scrolling across long conversations.
- **OS-Level Sandbox & Multi-Platform Native Core** — Compiled Rust core (`opt-level = "s"`, `lto = "thin"`, `strip = true`) with Windows Job Object containment, environment secret scrubbing, and **Reduced Motion** support so it stays snappy on older or low-spec machines.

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

- `src/` — Rust backend core (Axum HTTP/NDJSON server, SQLite storage, OS sandbox, agent loop, decision engine, local embeddings, and embedded Vanilla JS/CSS UI)
- `src-tauri/` — Desktop shell (native WebView2 / WKWebView / WebKitGTK, tray & multi-OS bundling)
- `installer/` & `installer_nsis/` — Desktop installer packaging
- `assets/` — Application icons and vector assets

---

## Building Desktop App from Source

### Prerequisites
- **Rust** (stable toolchain)
- **Desktop Bundler CLI:** `cargo install tauri-cli --version "^2"`
- **Linux only (Debian/Ubuntu):**
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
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

Licensed under the **Apache License, Version 2.0** — see [LICENSE](LICENSE) for full terms.
