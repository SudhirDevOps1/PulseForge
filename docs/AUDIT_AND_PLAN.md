# PulseForge - Repository Audit, Cleanup Plan & Status

> Executed on 2026-12-10 against commit `63439e0` (`main`).
> Verification gate after the cleanup: Rust **91 tests**, clippy `-D warnings`, UI **167 tests**, `tsc --noEmit`, ESLint, Vite build - all green.

---

## 1. Audit Findings (Evidence)

### 1.1 Brand Inconsistency (highest impact) - FIXED
The product is **PulseForge**, but legacy **FlowTrack / FlowTrack Pro** identifiers were present in **~120 files / 550+ occurrences**:

| Area | Legacy value | Current value |
|---|---|---|
| Rust crates (6) | `flowtrack-core`, `flowtrack-db`, `flowtrack-rpc`, `flowtrack-sync`, `flowtrack-tracker`, `flowtrack-wakatime` | `pulseforge-*` |
| Rust imports | `use flowtrack_core::...` | `use pulseforge_core::...` |
| UI package metadata | `"author": "FlowTrack Community"`, homepage/repo `SudhirDevOps1/FlowTrack-Pro` | PulseForge / `SudhirDevOps1/PulseForge` |
| UI lockfile root | `flowtrack-pro-desktop` | `pulseforge-ui` |
| Central version config | `APP_NAME = "FlowTrack Pro"`, `APP_VERSION = "0.5.0"` | `PulseForge`, `0.6.0` (matches Cargo/tauri) |
| SQLite data file | `flowtrack.db` | `pulseforge.db` (+ one-time rename fallback) |
| Dexie database | `FlowTrackDB` | `PulseForgeDB` (+ one-time copy migration) |
| localStorage keys | 97 uses of `flowtrack_*` / `FlowTrack_*` | `pulseforge_*` (+ one-time copy migration) |
| Tray id / temp dir / logs | `flowtrack-tray`, `FlowTrackPro`, "FlowTrack Pro Tauri backend initialized" | PulseForge equivalents |
| WakaTime local key | `flowtrack-local` | `pulseforge-local` |
| Discord diagnostic entity | `flowtrack://diagnostic-test` | `pulseforge://diagnostic-test` |
| Docs and public assets | `FlowTrack Pro` in docs, `flowtrack-*.png` in `ui/public/images` | PulseForge / `pulseforge-*.png` |
| E2E test file | `flowtrack-e2e.test.ts` | `pulseforge-e2e.test.ts` |

Only the legacy-migration code keeps the old name on purpose (`legacyBrandMigration.ts`, the SQLite fallback in `state.rs`), so existing user data is not lost.

### 1.2 Documentation Gaps - FIXED
- Missing `SECURITY.md`, `CODE_OF_CONDUCT.md`, `CHANGELOG.md`, issue/PR templates, CI workflow, `.editorconfig` - all added.
- `ui/index.html` referenced `/manifest.webmanifest`, but the file did not exist - added `ui/public/manifest.webmanifest`.
- `docs/reverse-engineering/*` described crates that do not exist (`pulseforge-ai`) and stale counts - corrected and marked as historical snapshots.
- The README binary-size claim (`~14.2 MB`) was unverifiable - replaced with the actual release profile description.
- `npm` instructions vs the pnpm standard - migrated the repo to pnpm (`pnpm-lock.yaml`, `pnpm-workspace.yaml`) and updated all docs.

### 1.3 Test Debt (UI) - FIXED
- Before: **4 failed / 153 passed / 23 skipped** (180 tests). Causes:
  - `storageMigration.test.ts` used the bare `localStorage` global, which Node 26 shadows with an undefined experimental global when `--localstorage-file` is not set.
  - Five suites imported `../../../electron-main/...` from the deleted Electron app and were silently skipped.
- After: **167 passed / 0 failed / 0 skipped**.
  - Added `ui/vitest.setup.ts` (in-memory Storage polyfill for the jsdom environment).
  - Rewrote `localDate.test.ts` and `securityContract.test.ts` against real modules.
  - Replaced the obsolete download test with `downloadOptimization.test.ts`.
  - Removed the three suites whose behavior now lives in the Rust crates (`heartbeatReceiver`, `localQueryApi`, `discordRpc`).

### 1.4 Code & Config Smells - PARTIALLY FIXED
- ~~`ui/package.json` had `"main": "electron.js"` (missing file) and `"type": "commonjs"`~~ - removed / switched to ESM.
- ~~`withGlobalTauri: true`~~ - disabled; the UI uses `@tauri-apps/api` imports and the global `window.__TAURI__` was never used.
- ~~`react-is` was a dead direct dependency~~ - kept: it is a peer dependency of the chart stack.
- ~~User-facing "Electron" claims in the Guide/Settings/Licenses UI~~ - corrected to Tauri.
- Direct `window.electron` fallbacks still live inside pages/components instead of being isolated in the `tauriBridge` adapter - follow-up.
- 182 `unwrap()/expect()` and 34 `TODO/FIXME/HACK` markers in Rust/TS sources (mostly tests).
- `index.html` monkey-patches `Document.prototype.querySelector` at runtime (fragile hack, documented as "v0 runtime compatibility").
- CSP keeps `style-src 'unsafe-inline'` (required by the inline-style UI); `script-src` stays strict.

### 1.5 GitHub / Repository State
- `origin` = `https://github.com/SudhirDevOps1/PulseForge.git`; the repo is public. It was empty before this push.
- `gh` is authenticated as `SudhirDevOps1` with `repo` scope.
- Local history before this work: 1 commit (`feat: initial PulseForge Rust + Tauri 2 release`).

### 1.6 Verified Baseline
| Check | Result |
|---|---|
| `cargo test --workspace` | 91 passed (core 33, db 9, desktop 15, rpc 5, sync 7, tracker 16, wakatime 6) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `pnpm typecheck` | clean |
| `pnpm lint` | clean |
| `pnpm test` | 167 passed |
| `pnpm build` | production bundle OK |
| `cargo build --release -p pulseforge-desktop` | optimized binary, **14.17 MB** (stripped, thin LTO) |

---

## 2. Open Follow-ups

1. **Download interceptor is documented but not implemented** in the Rust shell. The old Electron guard (`.exe`, `.bat`, `.cmd`, `.msi`, `.ps1`, `.vbs`, `.scr`, `.com`, `.jar`) has no Tauri equivalent yet. Track with a Rust-side download handler when Tauri exposes the event.
2. Route direct `window.electron` calls through `ui/src/lib/tauriBridge.ts` and rename the adapter to a Tauri-native concept.
3. Remove the `querySelector` monkey-patch after verifying hash routing on a current WebView2.
4. Burn down `TODO/FIXME` markers and replace non-test `unwrap()`/`expect()` with error propagation.
5. Add packaging/release automation (installers, code signing, updater) - `bundle.active` is currently `false`.
6. Keep the reverse-engineering docs in sync with the shipped crate layout (or move them to a `docs/history/` folder).

---

## 3. Execution Log

| Phase | Scope | Status |
|---|---|---|
| 1 | Brand unification (crates, UI, docs, assets, migrations) | ✅ done |
| 2 | Documentation suite (README, guides, community files, manifest) | ✅ done |
| 3 | Repository hygiene (.gitignore, .editorconfig, CI, package metadata, pnpm) | ✅ done |
| 4 | Test debt (storage polyfill, stale suites, E2E rename) | ✅ done |
| 5 | Verification gate (Rust + UI) | ✅ green |
| 6 | Git commit and push to `SudhirDevOps1/PulseForge` | ✅ done |
