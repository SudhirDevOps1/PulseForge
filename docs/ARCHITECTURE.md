# PulseForge — System Architecture

**PulseForge** replaces Electron's multi-process Chromium/Node overhead with a **Tauri 2.x + 7-Crate Rust Core** architecture.

```mermaid
flowchart TB
    UI["React 19 + Vite UI (WebView2, --max-old-space-size=128)"]
    Bridge["tauriBridge.ts (window.electronAPI -> Tauri invoke/listen)"]
    Tauri["pulseforge-desktop (src-tauri: Tray, PiP, 60+ Commands, CSP)"]
    Core["pulseforge-core (SM-2, BreakEngine, FocusScore, Flowtime, Regex, Digest, AES-256-GCM)"]
    DB["pulseforge-db (SQLite WAL + FTS5 search_index + Tombstones)"]
    Tracker["pulseforge-tracker (Win32 Eco-Loop 3s/4.5s/6s + Strict Blocker + Git Correlator)"]
    Waka["pulseforge-wakatime (Axum 127.0.0.1:7777 + DNS-Rebinding Guard)"]
    RPC["pulseforge-rpc (Discord IPC Named Pipe + 15s Throttle + Privacy Mask)"]
    Sync["pulseforge-sync (Supabase PostgREST LWW + Tombstone Sync)"]

    UI --> Bridge --> Tauri
    Tauri --> Core
    Tauri --> DB
    Tauri --> Tracker
    Tauri --> Waka
    Tauri --> RPC
    Tauri --> Sync
```

## Workspace Crates
- **`crates/pulseforge-core`**: Pure business logic & cryptography with zero OS/UI dependencies.
- **`crates/pulseforge-db`**: `rusqlite` SQLite WAL persistence (`journal_mode = WAL`, `synchronous = NORMAL`, `foreign_keys = ON`), 12 domain tables + `search_index` FTS5 virtual table, `2,000`-entry `activity_log` FIFO cap, and CSV/JSON exports.
- **`crates/pulseforge-tracker`**: Native Win32 `SystemSampler` (`GetForegroundWindow`, `GetWindowTextW`, `QueryFullProcessImageNameW`, `GetLastInputInfo`), Adaptive Eco-Loop (`3.0s` → `4.5s` → `6.0s`), `StrictBlockRule` evaluator, and `git log` commit scanner.
- **`crates/pulseforge-wakatime`**: `axum` HTTP server strictly bound to `127.0.0.1:7777` with `Host` DNS-rebinding protection and strict loopback CORS. (Optional port `5001` REST API enabled only when `PULSEFORGE_LOCAL_API=1`).
- **`crates/pulseforge-rpc`**: Binary IPC client for `\\.\pipe\discord-ipc-0..9` (`4B LE opcode` + `4B LE length` + JSON) with `15s` update throttling.
- **`crates/pulseforge-sync`**: Offline-first PostgREST sync using Last-Write-Wins (`updated_at`) and `tombstones` deletion replication.
- **`src-tauri` (`pulseforge-desktop`)**: Tauri 2.x shell managing WebView2 memory args, System Tray live status, PiP window, background async tasks, and strict CSP.
