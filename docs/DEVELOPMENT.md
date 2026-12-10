# PulseForge - Development Guide

## Toolchain

| Tool | Version | Notes |
| --- | --- | --- |
| Rust | 1.80+ (stable) | `rustup default stable` |
| Node.js | 20+ | 22 LTS recommended |
| pnpm | 10+ | `corepack enable` or [pnpm.io](https://pnpm.io/) |
| WebView2 | Evergreen runtime | Preinstalled on Windows 10/11 |

Windows 10/11 is the primary target (the activity tracker uses Win32 APIs). The core crates are platform-agnostic.

## Repository Layout

```text
PulseForge/
├── crates/
│   ├── pulseforge-core/      # Pure domain logic: SM-2, break engine, focus score, flowtime, regex, digest, crypto
│   ├── pulseforge-db/        # rusqlite SQLite WAL + FTS5, domain tables, tombstones, exports
│   ├── pulseforge-tracker/   # Win32 foreground/idle sampler, eco-loop, strict blocker, git correlator
│   ├── pulseforge-wakatime/  # axum loopback receiver + Host/Origin hardening
│   ├── pulseforge-rpc/       # Discord IPC named-pipe client
│   └── pulseforge-sync/      # Supabase PostgREST LWW + tombstone sync
├── src-tauri/                # Tauri 2 shell (`pulseforge-desktop`): tray, PiP, IPC commands, CSP
├── ui/                       # React 19 + Vite + Tailwind 4 frontend
│   ├── src/pages/            # 22 application pages
│   ├── src/components/       # Shared UI components
│   ├── src/utils/            # Pure helpers + tests
│   ├── src/lib/              # db (Dexie), tauriBridge, sync clients
│   └── src/store/            # Zustand app store
└── docs/                     # This documentation
```

## Common Commands

### Rust

```powershell
cargo test --workspace                       # all unit + integration tests
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p pulseforge-desktop  # optimized binary
cargo run -p pulseforge-desktop              # dev run (UI must be built)
```

### Windows installer

```powershell
# From the repository root, after `cd ui; pnpm build`
.\ui\node_modules\.bin\tauri.cmd build --bundles nsis
# Output: target/release/bundle/nsis/PulseForge_0.1.0_x64-setup.exe
```

### UI

```powershell
cd ui
pnpm install
pnpm dev        # Vite dev server
pnpm typecheck  # tsc --noEmit
pnpm lint       # eslint --max-warnings=0
pnpm test       # vitest run --coverage
pnpm build      # production bundle -> ui/dist
```

### Full local gate

```powershell
cd ui; pnpm typecheck; pnpm lint; pnpm test; pnpm build; cd ..
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Conventions

- **Rust**: 4-space indentation, `snake_case` modules, `thiserror` at crate boundaries, no `unwrap()` in non-test code.
- **TypeScript/React**: 2-space indentation, functional components, Zustand for global state, `@/` path alias.
- **Commits**: [Conventional Commits](https://www.conventionalcommits.org/) - `feat:`, `fix:`, `perf:`, `docs:`, `refactor:`, `test:`, `chore:`.
- **Docs**: update the relevant file in `docs/` in the same PR as the behavior change.

## Data Locations

| Store | Location |
| --- | --- |
| SQLite | `<app_data_dir>/pulseforge.db` (WAL mode) |
| IndexedDB (web mode / drafts) | Browser profile, database `PulseForgeDB` |
| Encrypted backups | User-chosen `.json` file |

Legacy data from the pre-rename build is migrated once on startup (localStorage keys, IndexedDB and the SQLite file).

## Troubleshooting

- **`error: linker not found`** - install the MSVC build tools via the Visual Studio Build Tools installer.
- **Blank window / `frontendDist` error** - run `cd ui; pnpm build` before `cargo run -p pulseforge-desktop`.
- **Port 7777 already in use** - another WakaTime-compatible receiver is running; stop it or use the settings page to change the port.
- **Tests fail only on `storageMigration`** - make sure Node is 20+ and run through pnpm so the jsdom environment resolves correctly.
