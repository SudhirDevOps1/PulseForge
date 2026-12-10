# Changelog

All notable changes to PulseForge are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-10

### Added
- Initial public PulseForge release: Rust + Tauri 2 desktop shell with a React 19 UI.
- 7-crate Cargo workspace: core domain logic, SQLite WAL + FTS5 storage, Win32 eco-loop tracker, WakaTime loopback receiver, Discord RPC client and Supabase LWW sync.
- 22 study & deep-work pages: timers, flashcards, notes, whiteboard, mind maps, tasks, scheduler, analytics, app tracking/blocking, web portals, achievements and more.
- Encrypted (AES-256-GCM + PBKDF2) backup export/import and optional offline-first sync.
- Documentation suite: user guide, use cases, architecture, contributing guide and reverse-engineering specs.
- NSIS Windows installer (`setup.exe`) via Tauri bundling.
- Version tooling: `scripts/bump-version.ps1` keeps every manifest in sync, and the Release workflow publishes tagged builds.

### Changed
- Rebranded the whole repository to **PulseForge**: Rust crates are now `pulseforge-core`, `pulseforge-db`, `pulseforge-tracker`, `pulseforge-wakatime`, `pulseforge-rpc`, `pulseforge-sync` and the desktop shell is `pulseforge-desktop`.
- Persisted identifiers renamed: SQLite file `pulseforge.db`, Dexie database `PulseForgeDB`, `pulseforge_*` localStorage keys, tray id `pulseforge-tray`.
- One-time, best-effort data migration from the legacy brand for localStorage keys, IndexedDB and the SQLite file.
- Version reset to `0.1.0` for active development; the UI version config now reads from the same value as Cargo/Tauri.
- UI package manager moved from npm to pnpm.
- Removed unused workspace and crate dependencies.

### Fixed
- Storage migration tests no longer depend on Node's experimental global `localStorage` (they use `window.localStorage`).
- Removed stale Vitest suites that targeted deleted Electron modules; equivalent coverage lives in the Rust crates.
- Added the missing `ui/public/manifest.webmanifest` referenced by `index.html`.
- CI shares the built UI bundle with the Rust job and stays green on the newest stable Clippy.

[Unreleased]: https://github.com/SudhirDevOps1/PulseForge/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/SudhirDevOps1/PulseForge/releases/tag/v0.1.0
