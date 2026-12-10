<div align="center">

<img src="ui/public/images/pulseforge-banner.png" alt="PulseForge banner" width="720" />

# PulseForge

**A local-first, low-RAM study & deep-work productivity suite.**

Forged in **Rust** · **Tauri 2** · **React 19** · **TypeScript**

[![CI](https://github.com/SudhirDevOps1/PulseForge/actions/workflows/ci.yml/badge.svg)](https://github.com/SudhirDevOps1/PulseForge/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![Tauri 2](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri)](https://v2.tauri.app/)
[![React 19](https://img.shields.io/badge/React-19-61DAFB?logo=react)](https://react.dev/)

</div>

---

PulseForge is built for students, researchers and software engineers who want their study data to stay on their own machine: **zero cloud telemetry**, an **adaptive tracker that idles under 0.5% CPU**, and an all-in-one workspace with Pomodoro/Flowtime timers, Anki-compatible SM-2 flashcards, infinite whiteboards, mind maps, notes and instant local search.

![PulseForge screenshot](ui/public/images/pulseforge-screenshot.png)

## Table of Contents

- [Features](#features)
- [Architecture](#architecture)
- [Quick Start](#quick-start)
- [Quality Gates](#quality-gates)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

## Features

### Focus & Deep Work
- **Pomodoro + Flowtime timers** with proportional breaks, CBT anti-procrastination prompts, 20-20-20 eye care, 50-minute stretch and 90-minute ultradian break engine.
- **Ambient soundscape mixer** powered by the Web Audio API: brown/pink noise, rain, 40 Hz gamma and 10 Hz alpha binaural beats - zero audio files shipped.
- **Strict Mode blocker** evaluates distraction rules during focus sessions and reports real-time block nudges.
- **Command palette** (`Ctrl+K` / `Ctrl+Shift+Space`) for navigation, quick task add, timer toggle and SQLite FTS5 search across notes, cards, tasks and activity.

### Tracking & Insights
- **Native Win32 eco-loop tracker** (foreground window + idle) with adaptive polling (3.0 s active / 4.5 s reading / 6.0 s AFK), regex auto-categorization and a bounded 2,000-entry activity log.
- **WakaTime-compatible loopback receiver** on `127.0.0.1:7777` with DNS-rebinding `Host` and CORS guards, plus 1-click `.wakatime.cfg` setup.
- **Local Git commit correlator** that aligns repository commits with focus sessions and generates daily focus digests and raw CSV/JSON exports.
- **Discord Rich Presence** over the native IPC named pipe with a 15 s throttle and privacy masking.

### Learning Workspace (22 pages)
- **SM-2 flashcards** (Anki-compatible ease factor, learning/relearning steps, leech detection, deterministic fuzzing).
- **Study notes** with Markdown, LaTeX-to-MathML and Mermaid diagrams, plus OCR text extraction.
- **Infinite whiteboard** (Fabric.js, multi-slide, sketchy mode) and **mind maps** with 5 node geometries, 4 themes and a mini-map radar.
- **Tasks, subjects, scheduler, calendar, exam countdowns, analytics, achievements** and a built-in guide.

### Storage & Privacy
- **SQLite WAL + FTS5** (`rusqlite`, bundled) with tombstones for offline-first sync.
- **AES-256-GCM + PBKDF2-HMAC-SHA256** (100,000 iterations) encrypted backup export/import.
- **Optional Supabase PostgREST** last-write-wins sync - bring your own project; nothing phones home by default.
- **Dexie/IndexedDB** for web-mode drafts, with one-time migration from the legacy store.

## Architecture

PulseForge is a **7-crate Cargo workspace** with a React UI rendered in the OS WebView (WebView2 on Windows).

```text
PulseForge/
├── Cargo.toml                     # Workspace + release profile (LTO, strip, opt-level = "s")
├── crates/
│   ├── pulseforge-core/           # SM-2, break engine, focus score, flowtime, regex, digest, AES-GCM
│   ├── pulseforge-db/             # SQLite WAL + FTS5, 12 domain tables, tombstones, CSV/JSON export
│   ├── pulseforge-tracker/        # Win32 eco-loop poller, strict blocker, git commit correlator
│   ├── pulseforge-wakatime/       # axum loopback receiver (127.0.0.1:7777) + hardening middleware
│   ├── pulseforge-rpc/            # Discord IPC named-pipe client + privacy masking
│   └── pulseforge-sync/           # Supabase PostgREST LWW + tombstone conflict resolver
├── src-tauri/                     # Tauri 2 desktop shell: tray, PiP, 86 IPC commands, CSP
├── ui/                            # React 19 + Vite + Tailwind 4 UI (22 pages, tauriBridge)
└── docs/                          # User guide, use cases, architecture, roadmap, reverse-engineering specs
```

The frontend talks to Rust through `ui/src/lib/tauriBridge.ts`, a thin adapter that maps the legacy IPC channel names onto Tauri `invoke()`/`listen()` calls - which keeps the React code portable across desktop and browser builds.

## Quick Start

### Prerequisites
- **Rust** 1.80+ (`rustc`, `cargo`) - [rustup.rs](https://rustup.rs/)
- **Node.js** 20+ and **pnpm** - [pnpm.io](https://pnpm.io/)
- **Windows 10/11** with the WebView2 runtime (preinstalled on modern Windows)

### 1. Build the UI

```powershell
cd ui
pnpm install
pnpm typecheck
pnpm lint
pnpm build
```

### 2. Run the desktop app

```powershell
cd ..
cargo run -p pulseforge-desktop
```

### 3. Build an optimized release binary

```powershell
cargo build --release -p pulseforge-desktop
# Output: target/release/pulseforge-desktop.exe (~14.2 MB, stripped + LTO)
```

### 4. Build the Windows installer (`setup.exe`)

```powershell
# NSIS installer (requires the UI build from step 1)
.\ui\node_modules\.bin\tauri.cmd build --bundles nsis
# Output: target/release/bundle/nsis/PulseForge_0.1.0_x64-setup.exe
```

> Windows-first: the activity tracker uses Win32 APIs. The core crates (SM-2, DB, crypto, sync, WakaTime receiver, Discord RPC) are platform-agnostic.

## Quality Gates

Run these before every commit:

```powershell
# Rust
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# UI
cd ui
pnpm typecheck
pnpm lint
pnpm test
pnpm build
```

## Documentation

| Document | Description |
|---|---|
| [Features & User Guide](docs/FEATURES_AND_USER_GUIDE.md) | Every page, shortcut and workflow |
| [Use Cases](docs/USE_CASES.md) | Real-world workflows for students, developers and researchers |
| [Architecture](docs/ARCHITECTURE.md) | Runtime, crates, data flow and security boundaries |
| [Development Guide](docs/DEVELOPMENT.md) | Toolchain, commands, project layout and conventions |
| [Releasing](docs/RELEASING.md) | SemVer policy, version bumping and the release checklist |
| [Audit & Plan](docs/AUDIT_AND_PLAN.md) | Repository audit findings and phased roadmap |
| [Contributing](docs/CONTRIBUTING.md) | Setup, quality gates and commit conventions |
| [Security Policy](SECURITY.md) | How to report vulnerabilities |
| [Changelog](CHANGELOG.md) | Release history |
| [Reverse-Engineering Specs](docs/reverse-engineering/README.md) | Deep-dive specs for the Rust rebuild |

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](docs/CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), open an issue for anything larger than a typo fix, and keep the quality gates green.

## License

[MIT](LICENSE) © 2026 PulseForge Contributors
