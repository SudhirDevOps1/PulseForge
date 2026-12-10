# PulseForge

**PulseForge** is a local-first, low-RAM desktop study & deep-work productivity suite forged in **Rust + Tauri 2.x** with a **React 19 + TypeScript** UI.

Designed for students, researchers, and software engineers who want **zero cloud telemetry**, **sub-15 MB release binaries**, **minimal idle CPU (<0.5%)**, and an all-in-one workspace combining automated activity tracking, Pomodoro/Flowtime timers, Anki SM-2 flashcards, infinite whiteboards, mind maps, and instant local search.

---

## Key Features

### Core Study & Deep Work Suite (22 Pages)
- **Pomodoro & Flowtime Timers** (`TimerPage`): Classic Pomodoro, flexible **Flowtime** (`elapsed / 5` proportional breaks), CBT anti-procrastination prompts, **20-20-20** eye-care, **50m** focus stretch, and **90m** ultradian break engine.
- **Ambient Focus Soundscape Mixer**: Pure Web Audio procedural generator (Brown Noise, Pink Noise, Rain, 40Hz Gamma & 10Hz Alpha binaural beats) + harmonic chimes.
- **Global Command Palette (`Ctrl+K` / `Ctrl+Shift+Space`)**: Instant 22-page navigation, quick-add tasks, timer toggle, and **SQLite FTS5** full-text search across notes, flashcards, tasks, and tracked activity.
- **Automated Win32 Eco-Loop Tracker**: Native `windows-rs` foreground window + idle tracker (`3.0s` active → `4.5s` reading → `6.0s` AFK) with custom **Regex Auto-Categorization** rules and a strict `2,000`-entry activity cap.
- **OS-Level Strict Mode Blocker**: Evaluates distraction rules during active focus sessions and emits real-time block nudges / window minimization.
- **Anki SM-2 Spaced Repetition (`FlashcardsPage`)**: Dynamic Ease Factor (`EF >= 1.3`), deterministic fuzzing, learning/relearning steps, and leech detection.
- **Infinite Whiteboard & MindMap Portal**: Fabric.js multi-slide sketchy whiteboard + React-portal MindMap with 5 node geometries, 4 themes, and mini-map radar.
- **Developer Integrations**:
  - **WakaTime Loopback Receiver** (`127.0.0.1:7777` with strict DNS-rebinding `Host` & CORS guards + 1-click `.wakatime.cfg` setup).
  - **Local Git Commit Timeline Correlator**: Correlates local `git log` commits with study/coding sessions and generates **Daily Focus Digests** + **Raw CSV/JSON Exports**.
  - **Discord Rich Presence (RPC)**: Native OS named pipe (`\\.\pipe\discord-ipc-0..9`) with `15s` throttle and strict privacy masking.
- **Offline-First Storage & Encrypted Backups**:
  - Local **SQLite WAL + FTS5** (`rusqlite`) + IndexedDB/Dexie v3 tombstones.
  - **AES-256-GCM + PBKDF2-HMAC-SHA256** (100,000 iterations) encrypted backup export/import.
  - Optional Supabase PostgREST Last-Write-Wins (LWW) sync.

---

## Architecture Overview

```text
PulseForge/
├── Cargo.toml                  # 7-crate Rust workspace + release LTO/strip profile
├── crates/
│   ├── flowtrack-core/         # SM-2, BreakEngine, FocusScore, Flowtime, Regex, Digest, AES-256-GCM
│   ├── flowtrack-db/           # SQLite WAL + FTS5 search_index + tombstones + CSV/JSON export
│   ├── flowtrack-tracker/      # Win32 Eco-Loop poller + Strict Blocker + Git commit correlator
│   ├── flowtrack-wakatime/     # Axum loopback receiver (127.0.0.1:7777) + DNS-rebinding guard
│   ├── flowtrack-rpc/          # Discord IPC binary pipe client + privacy masking
│   └── flowtrack-sync/         # Supabase PostgREST LWW + tombstone conflict resolver
├── src-tauri/                  # Tauri 2.x desktop shell, Tray, PiP, 60+ IPC commands, CSP
├── ui/                         # React 19 + Vite + Tailwind + tauriBridge.ts
└── docs/                       # Use cases, user guide, architecture, and reverse-engineering specs
```

---

## Quick Start & Build

### Prerequisites
- **Rust** (`rustc` / `cargo` 1.80+)
- **Node.js** (20+) & `npm`
- Windows 10/11 (WebView2 runtime)

### 1. Build the Frontend UI
```powershell
cd ui
npm install --legacy-peer-deps
npm run typecheck
npm run lint
npm run build
```

### 2. Run All Rust Tests & Clippy
```powershell
cd ..
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

### 3. Build Optimized Release Binary (~14.2 MB)
```powershell
cargo build --release -p pulseforge-desktop
# Output: target/release/pulseforge-desktop.exe
```

---

## Documentation
- [Use Cases & Real-World Workflows](docs/USE_CASES.md)
- [Features & User Guide (All 22 Pages)](docs/FEATURES_AND_USER_GUIDE.md)
- [System Architecture](docs/ARCHITECTURE.md)
- [Contributing Guide](docs/CONTRIBUTING.md)
- [Reverse-Engineering & Rust Blueprint](docs/reverse-engineering/README.md)

## License
[MIT](LICENSE)
