# FlowTrack Pro — Rust Reverse-Engineering Documentation Suite

This directory contains the complete, verified reverse-engineering blueprint for rebuilding **FlowTrack Pro** (`v0.6.0`) in **Rust** with **100% feature, security, and performance parity**.

**Primary Target:** **Tauri 2.x + Rust Core** (7-crate Cargo workspace hosting the React 19 + TypeScript UI in a native WebView).  
**Secondary Target:** **Pure Rust UI** (`egui` / `dioxus`) reusing the exact same 6 headless Rust core crates.

---

## 1. Document Index (All 7 Files)

| # | Document | Purpose & Scope |
| :-: | :--- | :--- |
| 1 | [README.md](./README.md) | Suite index, architecture summary, and instructions for using `MASTER_PROMPT.md`. |
| 2 | [MASTER_PROMPT.md](./MASTER_PROMPT.md) | Copy-pasteable Master System Prompt for any AI coding agent/swarm (invariants, Cargo workspace, crate choices, 22 pages, phased gates, Pure Rust appendix). |
| 3 | [PRD.md](./PRD.md) | Product Requirements Document: vision, user personas, non-functional SLAs (`< 0.5%` idle CPU, zero telemetry), and functional acceptance criteria for all **22 UI pages**. |
| 4 | [ARCHITECTURE.md](./ARCHITECTURE.md) | System architecture, Mermaid C4/data-flow & Eco-Loop state diagrams, 7-crate workspace, 67 invoke + 11 listen IPC mappings, `127.0.0.1:7777` & `5001` HTTP specs, Discord binary IPC, and sandbox rules. |
| 5 | [DATA_MODEL_AND_STORAGE.md](./DATA_MODEL_AND_STORAGE.md) | Dexie v1/v2/v3 schemas (10 tables + `tombstones`), `backend.py` SQLite WAL tables, Supabase LWW + tombstone sync, AES-256-GCM + PBKDF2-100k backups, and Rust `serde` + SQLite DDL. |
| 6 | [FEATURE_SPEC_MODULES.md](./FEATURE_SPEC_MODULES.md) | Deep algorithmic & technical specs for SM-2 spaced repetition, Break Engine, Web Audio synthesizer, Focus Score, Whiteboard (`StickyNoteBox`), MindMap Portal, Mermaid, LaTeX-to-MathML, AI Client, OCR, App Blocker, and 3-slot LRU WebPortals. |
| 7 | [RUST_MIGRATION_AND_TEST_PLAN.md](./RUST_MIGRATION_AND_TEST_PLAN.md) | Phased crate-by-crate migration roadmap and parity test matrix mapping all **27 Vitest suites (179 tests)** to Rust `cargo test` equivalents. |

---

## 2. How to Use `MASTER_PROMPT.md`

1. **Single-Agent Rebuild:**
   - Open [MASTER_PROMPT.md](./MASTER_PROMPT.md) and copy the full prompt block into your AI agent's system prompt.
   - Attach [ARCHITECTURE.md](./ARCHITECTURE.md) and [DATA_MODEL_AND_STORAGE.md](./DATA_MODEL_AND_STORAGE.md) for Phases 0–4 (core crates, DB, tracker, WakaTime, Discord RPC, Tauri shell).
   - Attach [PRD.md](./PRD.md), [FEATURE_SPEC_MODULES.md](./FEATURE_SPEC_MODULES.md), and [RUST_MIGRATION_AND_TEST_PLAN.md](./RUST_MIGRATION_AND_TEST_PLAN.md) for core algorithms and parity testing.
2. **Multi-Agent Swarm Rebuild:**
   - Assign `flowtrack-core` + `flowtrack-db` + `flowtrack-sync` to a Core/Storage worker using [DATA_MODEL_AND_STORAGE.md](./DATA_MODEL_AND_STORAGE.md) and [FEATURE_SPEC_MODULES.md](./FEATURE_SPEC_MODULES.md).
   - Assign `flowtrack-tracker` + `flowtrack-wakatime` + `flowtrack-rpc` + `flowtrack-desktop` to a Systems/Tauri worker using [ARCHITECTURE.md](./ARCHITECTURE.md).
   - Assign parity verification to a QA worker using the 27-suite matrix in [RUST_MIGRATION_AND_TEST_PLAN.md](./RUST_MIGRATION_AND_TEST_PLAN.md).

---

## 3. Architecture & Parity Summary

| Dimension | Current Baseline (`FlowTrack-Pro` v0.6.0) | Rust Target (`flowtrack-rs`) |
| :--- | :--- | :--- |
| **Desktop Shell** | Electron 43 + `preload.js` (67 invoke / 11 listen) | **Tauri 2.x** (`flowtrack-desktop`) with 1:1 `#[tauri::command]` & event parity |
| **Window & AFK Tracker** | `win-tracker.exe` (`win-tracker.cs`) + `electron.js` Eco-Loop | In-process `windows-rs` (`flowtrack-tracker`), **3.0s / 4.5s / 6.0s** adaptive backoff, **`< 0.5%` idle CPU** |
| **Storage & Sync** | Dexie v1–v3 (10 tables) + `backend.py` SQLite WAL + Supabase LWW | Unified **SQLite WAL** (`flowtrack-db`), `2,000`-entry `activityLog` cap, **AES-256-GCM / PBKDF2-100k** backups, PostgREST LWW (`flowtrack-sync`) |
| **Loopback & RPC** | `wakatime-receiver.js` (`127.0.0.1:7777`) + `discord-rpc.js` | `axum` loopback (`flowtrack-wakatime`) with DNS-rebinding guard + native named pipe `\\.\pipe\discord-ipc-0..9` (`flowtrack-rpc`) |
| **UI & Algorithms** | 22 React 19 pages + 35+ utility modules (`src/`) | Reused React 19 UI in Tauri WebView (or `egui`/`dioxus` via Appendix A) + `flowtrack-core` |
| **Test Coverage** | 27 Vitest suites (**179 unit & E2E tests**) | `cargo test --workspace` (**179+ mapped parity tests** + `clippy -D warnings`) |
