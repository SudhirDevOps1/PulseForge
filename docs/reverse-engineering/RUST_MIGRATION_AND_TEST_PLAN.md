# PulseForge — Rust Migration & Parity Test Plan

**Target Architecture:** Tauri 2.x + Rust Core Workspace (Primary) with Pure Rust (`egui` / `dioxus`) Frontend Appendix  
**Source Baseline:** `PulseForge` v0.6.0 (`desktop-app/` + `web-app/` SSOT, 22 UI pages, 27 Vitest suites / 179 unit & integration tests)

---

## 1. Migration Philosophy & Zero-Drift Rules

1. **Behavior-First Parity:** Every existing feature, invariant, port, pipe, schema table, and UI page in `desktop-app/` and `web-app/` must be preserved with zero feature removal.
2. **Core-First Extraction:** Pure domain logic, math, sanitization, cryptography, and sync engines are migrated first into platform-agnostic Rust crates (`pulseforge-core`, `pulseforge-db`, `pulseforge-sync`) with `cargo test` parity before wiring OS/GUI bindings.
3. **Single Source of Truth (SSOT):** In the Tauri 2.x target, the existing React 19 + TypeScript UI (`desktop-app/src/`) can be reused during Phases 1–5 by swapping `window.electronAPI` calls to Tauri `invoke()` / `listen()` bindings, while `pulseforge-core` replaces Node.js/Electron main-process modules (`electron.js`, `preload.js`, `electron-main/*`, `win-tracker.cs`, and `web-app/backend.py`).
4. **Pure Rust Option:** Once all backend crates pass 100% of the parity test matrix, the UI can optionally be ported to `egui` (`eframe`) or `dioxus` without touching any core crate.

---

## 2. Phased Crate-by-Crate Migration Roadmap

| Phase | Crate(s) | Scope & Replaced Source Modules | Exit Gate |
| :--- | :--- | :--- | :--- |
| **Phase 0: Workspace Bootstrap** | `Cargo.toml` (workspace) | Initialize Cargo workspace, `rustfmt.toml`, `clippy.toml`, GitHub Actions (`cargo fmt`, `cargo clippy -- -D warnings`, `cargo test --workspace`). | Clean workspace build on Windows & Linux. |
| **Phase 1: Pure Core & Security** | `pulseforge-core` | Pure algorithms & validators: `spacedRepetition.ts` (SM-2), `breakEngine.ts` (20-20-20 / 50m / 90m), `focusScore.ts`, `afkTracking.ts`, `trackerMath.ts`, `sessionValidation.ts`, `taskModel.ts`, `blockMatch.ts`, `security.ts`, `ocrEngine.ts` (secret redaction), `latexToMathML.ts`, `mermaidHelper.ts`, `mindmapGraph.ts`, `boardMath.ts`, `localDate.ts`, `reviewGenerator.ts`, `editorInfo.ts`. | 100% pass on all 20 pure-logic & security Rust test modules (~139 tests). |
| **Phase 2: Storage, Crypto & Sync** | `pulseforge-db`, `pulseforge-sync` | SQLite WAL (`rusqlite` / `sqlx`) replacing Dexie v1/v2/v3 (`subjects`, `sessions`, `settings`, `tasks`, `timeboxes`, `ocrEntries`, `mindMaps`, `boards`, `notepadDocs`, `tombstones`) + `backend.py` SQLite tables; `backupEngine.ts` (AES-256-GCM + PBKDF2-HMAC-SHA256 100k iterations); `supabaseSync.ts` (PostgREST LWW + tombstone replication via `reqwest`). | Schema migration, backup roundtrip, and mocked PostgREST LWW sync tests pass. |
| **Phase 3: OS Trackers, Loopback & RPC** | `pulseforge-tracker`, `pulseforge-wakatime`, `pulseforge-rpc` | Win32 foreground window & idle poller via `windows-rs` (`GetForegroundWindow`, `GetWindowThreadProcessId`, `GetLastInputInfo`) replacing `win-tracker.cs` + `electron.js` Eco-Loop (`3.0s` / `4.5s` / `6.0s` adaptive backoff); `axum` loopback server on `127.0.0.1:7777` (WakaTime heartbeats, DNS-rebinding `Host` guard, `Origin` 403, `Content-Type` 415, diagnostic purge) + optional port `5001` query API; native Discord RPC named-pipe client (`\\.\pipe\discord-ipc-0..9`, 8-byte LE header framing, `maskSubject` privacy mode). | Loopback HTTP, Discord binary framing, and Eco-Loop state-machine tests pass. |
| **Phase 4: AI Client & Export** | `ui/src/utils/aiClient.ts` | `aiModelFetcher.ts`, `aiClient.ts` error decoding, and local/cloud LLM request adapters via the Tauri `secure_proxy_fetch` bridge. (No separate Rust crate was shipped; the client stayed in the UI layer.) | Model list parsing and provider error decoding tests pass. |
| **Phase 5: Tauri 2.x Desktop Shell** | `pulseforge-desktop` (`src-tauri/`) | Tauri 2.x main binary: system tray, window lifecycle, PiP always-on-top widget, `2,000`-entry `activityLog` ring buffer, dangerous download interceptor (`.exe`, `.bat`, `.cmd`, `.msi`, `.ps1`, `.vbs`, `.scr`, `.com`, `.jar`), CSP & navigation guards, `tauri-plugin-updater` (`latest.json` / GitHub Releases), and `invoke` / `emit` IPC bridge replacing `preload.js`. | Full Tauri desktop build (`cargo tauri build`) + IPC smoke tests pass. |
| **Phase 6: UI & E2E Parity** | `ui/` (React or Pure Rust) | Verify all 22 pages (`AchievementsPage` through `WhiteboardPage`), 3-slot LRU WebPortals, Fabric/canvas whiteboard, MindMap portal, and E2E flows. | All 5 E2E scenarios (`pulseforge-e2e.test.ts`, 7 tests) pass against Rust backend. |
| **Phase 7: Release & Hardening** | CI / Packaging | `cargo audit`, `cargo deny`, NSIS / AppImage / `.deb` installers, <0.5% idle CPU & low-RAM profiling. | Release artifacts built and verified on Windows & Linux. |

---

## 3. Complete 27-Suite Parity Test Matrix (179 Tests)

Baseline verified from `desktop-app/src/utils/__tests__/` (26 suites, 172 tests) and `desktop-app/src/__tests__/e2e/` (1 suite, 7 tests) = **27 suites, 179 tests**.

| # | Vitest Suite (`desktop-app/src/...`) | Vitest Tests | Primary `describe` / Coverage Scope | Target Rust Crate & Module | Rust `cargo test` Mapping & Key Crates |
| :-: | :--- | :-: | :--- | :--- | :--- |
| 1 | `utils/__tests__/afkTracking.test.ts` | 4 | AFK & Idle Tracking Engine (real tracker math) | `pulseforge-core::tracker::afk` | `cargo test -p pulseforge-core tracker::afk::tests` (pure state transitions & idle thresholds) |
| 2 | `utils/__tests__/aiModelFetcher.test.ts` | 9 | `aiModelFetcher`, `decodeAiProviderError` | `ui/src/utils/aiModelFetcher.ts` | `pnpm test aiModelFetcher` (Vitest + mocked HTTP responses) |
| 3 | `utils/__tests__/backupEngine.test.ts` | 3 | Backup & Restore Engine (Rule S10: AES-256-GCM, PBKDF2 100k) | `pulseforge-db::backup` | `cargo test -p pulseforge-db backup::tests` (`aes-gcm`, `pbkdf2`, `sha2`, `rand`) |
| 4 | `utils/__tests__/blockMatch.test.ts` | 14 | Block Match Engine: system protection, schedules (B13), app/website rules (B14/B15), hosts validation (B9) | `pulseforge-core::blocker` | `cargo test -p pulseforge-core blocker::tests` (domain normalization, wildcard/schedule matching) |
| 5 | `utils/__tests__/boardMath.test.ts` | 9 | Study Notes Board geometric math & layout helpers | `pulseforge-core::board_math` | `cargo test -p pulseforge-core board_math::tests` (bounding boxes, collision/stagger math) |
| 6 | `utils/__tests__/breakEngine.test.ts` | 10 | AFK-Aware Break Engine (20-20-20, 50m stretch, 90m ultradian) | `pulseforge-core::breaks` | `cargo test -p pulseforge-core breaks::tests` (timer intervals, AFK reset logic) |
| 7 | `utils/__tests__/discordRpc.test.ts` | 5 | Discord RPC: `\\.\pipe\discord-ipc-0..9`, 8-byte LE encode/decode, `maskSubject`, disable/disconnect | `pulseforge-rpc::client` | `cargo test -p pulseforge-rpc client::tests` (`bytes` LE framing, mock transport trait) |
| 8 | `utils/__tests__/downloadManager.test.ts` | 2 | Dangerous extension blocklist & download path safety | `pulseforge-core::downloads` | `cargo test -p pulseforge-core downloads::tests` (extension set & filename sanitization) |
| 9 | `utils/__tests__/editorInfo.test.ts` | 2 | Coding Stats & Editor Aggregator | `pulseforge-core::editor_info` | `cargo test -p pulseforge-core editor_info::tests` (editor/project aggregation) |
| 10 | `utils/__tests__/focusScore.test.ts` | 3 | Transparent Focus Score Engine | `pulseforge-core::focus_score` | `cargo test -p pulseforge-core focus_score::tests` (weighted score & clamping invariants) |
| 11 | `utils/__tests__/heartbeatReceiver.test.ts` | 8 | WakaTime loopback (`127.0.0.1`), 201 create, 403 foreign `Origin`, 415 non-JSON, 120s gap cap, diagnostic purge, `today` clear | `pulseforge-wakatime::server` | `cargo test -p pulseforge-wakatime server::tests` (`axum::Router` + `tower::ServiceExt::oneshot`, `tempfile`) |
| 12 | `utils/__tests__/latexToMathML.test.ts` | 25 | Native LaTeX-to-MathML engine (zero external libs) | `pulseforge-core::latex` | `cargo test -p pulseforge-core latex::tests` (tokenizer, AST, MathML output parity) |
| 13 | `utils/__tests__/localDate.test.ts` | 4 | Local date formatting & boundary helpers | `pulseforge-core::date` | `cargo test -p pulseforge-core date::tests` (`chrono` / `time` local-tz formatting) |
| 14 | `utils/__tests__/localQueryApi.test.ts` | 4 | Local read-only query API (`127.0.0.1:7777`, empty date handling, zeroed stats) | `pulseforge-wakatime::query` | `cargo test -p pulseforge-wakatime query::tests` (empty-day & stats query parity) |
| 15 | `utils/__tests__/mermaidHelper.test.ts` | 11 | `mermaidHelper`, AI Mermaid normalization | `pulseforge-core::mermaid` | `cargo test -p pulseforge-core mermaid::tests` (fence stripping, syntax repair, sanitization) |
| 16 | `utils/__tests__/mindmapGraph.test.ts` | 7 | MindMap Graph algorithms & layout engine | `pulseforge-core::mindmap` | `cargo test -p pulseforge-core mindmap::tests` (tree/radial layout, bounds calculation) |
| 17 | `utils/__tests__/ocrEngine.test.ts` | 3 | Local OCR engine & Rule S4 secret redaction | `pulseforge-core::ocr` | `cargo test -p pulseforge-core ocr::tests` (regex/pattern secret redaction -> `[REDACTED_SECRET]`) |
| 18 | `utils/__tests__/reviewGenerator.test.ts` | 1 | Markdown Standup & Review Generator | `pulseforge-core::review` | `cargo test -p pulseforge-core review::tests` (deterministic Markdown output) |
| 19 | `utils/__tests__/security.test.ts` | 6 | Security & Sanitization quality gate | `pulseforge-core::security` | `cargo test -p pulseforge-core security::tests` (XSS/HTML/URL sanitization) |
| 20 | `utils/__tests__/securityContract.test.ts` | 5 | Security & Privacy Contract (Rules S1, S2, S4, S10, S16) | `tests/security_contract.rs` | `cargo test --test security_contract` (workspace integration contract test) |
| 21 | `utils/__tests__/sessionValidation.test.ts` | 5 | Session overlap & duplicate validation (Defect B24) | `pulseforge-core::session` | `cargo test -p pulseforge-core session::tests` (interval overlap detection) |
| 22 | `utils/__tests__/spacedRepetition.test.ts` | 9 | Spaced Repetition Engine (SM-2 & Anki parity) | `pulseforge-core::sm2` | `cargo test -p pulseforge-core sm2::tests` ($I_n = I_{n-1} \times EF$, ease factor, deterministic fuzz) |
| 23 | `utils/__tests__/storageMigration.test.ts` | 4 | Storage migration & Dexie v2/v3 schema integrity | `pulseforge-db::migration` | `cargo test -p pulseforge-db migration::tests` (`rusqlite` in-memory `:memory:` SQLite WAL migration & roundtrips) |
| 24 | `utils/__tests__/supabaseSync.test.ts` | 5 | Supabase offline-first LWW & tombstone sync | `pulseforge-sync::engine` | `cargo test -p pulseforge-sync engine::tests` (`wiremock` PostgREST mock + `pulseforge-db` `:memory:`) |
| 25 | `utils/__tests__/taskModel.test.ts` | 2 | Task Model & Timeboxing integrity | `pulseforge-core::tasks` | `cargo test -p pulseforge-core tasks::tests` (task state & timebox validation) |
| 26 | `utils/__tests__/trackerMath.test.ts` | 13 | `trackerMath` primitives & `splitSegment` calculations | `pulseforge-core::tracker::math` | `cargo test -p pulseforge-core tracker::math::tests` (segment splitting, duration aggregation) |
| 27 | `__tests__/e2e/pulseforge-e2e.test.ts` | 7 | 5 E2E scenarios: safe image saving, mind-map framing, AI tutor, sticky-note dynamic layout, whiteboard bounding box | `tests/e2e_parity.rs` | `cargo test --test e2e_parity` (cross-crate integration + headless UI/Tauri IPC smoke) |
| **Total** | **27 Suites** | **179** | **100% Utility, Contract & E2E Coverage** | **Workspace Crates** | **`cargo test --workspace` (179+ tests)** |

---

## 4. Non-Negotiable Verification & Acceptance Gates

Before any Rust phase is considered complete, all of the following must pass:

1. **Static & Lint Gates:**
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
2. **Test Parity Gate:**
   - `cargo test --workspace` passes all **179+ mapped tests** with zero `#[ignore]` regressions.
3. **Security Contract Gate (`Rules S1–S18`):**
   - `127.0.0.1:7777` rejects non-loopback `Host` headers (DNS rebinding), foreign `Origin` (`403`), and non-JSON `Content-Type` (`415`).
   - Backup encryption envelope asserts `"pulseforge_encrypted": true`, `"algorithm": "AES-256-GCM"`, `"kdf": "PBKDF2-SHA256"`, `"iterations": 100000`.
   - OCR sanitizer strips passwords/tokens to `[REDACTED_SECRET]` with zero raw image persistence.
   - Dangerous download extensions (`.exe`, `.bat`, `.cmd`, `.msi`, `.ps1`, `.vbs`, `.scr`, `.com`, `.jar`) are intercepted.
4. **Eco-Loop & Resource Budget Gate:**
   - Adaptive polling backoff verified at `3.0s` (active) → `4.5s` (idle/reading) → `6.0s` (AFK).
   - `activityLog` strictly bounded at `2,000` entries (FIFO eviction).
   - Idle CPU `< 0.5%` when minimized/in tray; SQLite WAL mode enabled (`PRAGMA journal_mode = WAL;`).
