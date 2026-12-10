# PulseForge - FAQ

### Is PulseForge really offline-first?
Yes. All study data, activity logs, notes and flashcards are stored locally (SQLite WAL in the desktop shell, IndexedDB in the browser build). Cloud sync with Supabase is optional and only runs when you configure it. There is no analytics or telemetry.

### Where is my data stored?
- Desktop: `<app_data_dir>/pulseforge.db` (WAL mode) - on Windows typically `%APPDATA%\com.pulseforge.studytracker\`.
- Web/draft mode: IndexedDB database `PulseForgeDB`.
- Backups: wherever you export them, encrypted with AES-256-GCM + PBKDF2.

### What happens to data from the old FlowTrack build?
The first launch of the renamed build performs a one-time, best-effort migration: legacy localStorage keys are copied, the legacy IndexedDB database is copied table by table, and `flowtrack.db` is renamed to `pulseforge.db`. Original browser keys are kept, so rolling back is still possible.

### Why Windows-first?
The automatic activity tracker reads the foreground window and idle time through Win32 APIs. The rest of the workspace (database, timers, flashcards, sync, WakaTime receiver, Discord RPC) is cross-platform Rust.

### What is the WakaTime receiver?
PulseForge listens on `127.0.0.1:7777` and accepts WakaTime-compatible heartbeats from your editor, so coding activity is tracked locally without sending anything to WakaTime's servers. It validates `Host`/`Origin` headers to prevent DNS-rebinding attacks.

### Does it need a Discord account?
No. Discord Rich Presence is optional and disabled by default. When enabled, a privacy mask can hide subject/repository names.

### How do I sync across devices?
Bring your own Supabase project: settings → Supabase, enter the URL and anon key. Sync uses last-write-wins on `updated_at` plus tombstones for deletions. You can also move data manually with encrypted backup export/import.

### Is there a mobile or web version?
The UI runs in a browser (Vite build) with IndexedDB storage; mobile is not officially supported.

### Which Rust crates are part of the workspace?
`pulseforge-core`, `pulseforge-db`, `pulseforge-tracker`, `pulseforge-wakatime`, `pulseforge-rpc`, `pulseforge-sync` and the `pulseforge-desktop` Tauri shell.

### How do I build it?
See [DEVELOPMENT.md](DEVELOPMENT.md): build the UI with `pnpm build`, then `cargo build --release -p pulseforge-desktop`.

### Why is the binary small?
Release builds use `opt-level = "s"`, thin LTO, one codegen unit, symbol stripping and `panic = "abort"`. The UI ships inside the OS WebView instead of bundling Chromium.

### Something isn't working - where do I report it?
Open an issue at <https://github.com/SudhirDevOps1/PulseForge/issues>. For security issues, follow [SECURITY.md](../SECURITY.md) instead.
