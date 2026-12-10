# PulseForge — System Architecture & Rust Rebuild Specification

This document reverse-engineers the runtime, desktop shell, IPC, tracking, networking, and security architecture of **PulseForge** (`d:\coding project\PulseForge`) as a 1:1 blueprint for rebuilding the system in **Rust** (primary target: **Tauri 2.x + Rust Core**, with notes for a pure-Rust UI such as `egui` or `dioxus`).

Every file path, symbol name, port, pipe path, and timing constant below is verified directly against the current repository.

---

## 1. Current vs. Target System Architecture

### 1.1 Current Polyglot Architecture
Currently, PulseForge is split across three runtimes (`AGENTS.md`):
- **Desktop Shell (`desktop-app/electron.js`, `desktop-app/preload.js`)**: Electron 43 main process + Chromium renderer running React 19 + Vite (`src/main.tsx`). Uses `desktop-app/win-tracker.exe` (compiled from `desktop-app/win-tracker.cs`) for Win32 foreground window polling, `electron-main/wakatime-receiver.js` on `127.0.0.1:7777`, `electron-main/discord-rpc.js` over named pipes, `electron-main/tracker-math.js` for segment splitting/merging, `electron-main/browser-shield.js`, and `electron-main/download-manager.js`.
- **Web Build (`web-app/`)**: Byte-identical `src/` UI (`npm run check:parity`) running in a standard browser with isomorphic `isElectron()` guards.
- **Optional Python Backend (`web-app/backend.py`)**: `ThreadingHTTPServer` on `localhost:5001` backed by SQLite WAL (`Store` + `AppAnalytics`), `pywin32`/`psutil` (Windows), `osascript`/`ioreg` (macOS), or `xdotool`/`xprintidle` (Linux).

### 1.2 Target Rust Architecture (Tauri 2.x + Rust Core)
In the Rust rebuild, the Electron main process, `win-tracker.exe`, and `web-app/backend.py` consolidate into a single memory-safe Rust core binary (`pulseforge-desktop` + workspace crates) hosting the existing React 19 UI inside Tauri 2.x's native WebView (WebView2 on Windows, WebKitGTK on Linux, WKWebView on macOS).

```mermaid
flowchart TB
    subgraph UI["Frontend Layer (Tauri WebView / Pure-Rust egui-dioxus)"]
        React["React 19 + Vite UI (22 Pages)"]
        Store["Zustand Store (useAppStore.ts)"]
        Dexie["Local DB Client (Tauri IPC / IndexedDB)"]
    end

    subgraph Core["Rust Core Workspace (pulseforge-desktop)"]
        Cmds["Tauri Commands & Event Bus"]
        Tracker["pulseforge-tracker (Eco-Loop + Win32/X11/Cocoa)"]
        DB["pulseforge-db (SQLite WAL + File Logs)"]
        Waka["pulseforge-wakatime (axum 127.0.0.1:7777)"]
        Rest["Optional REST Server (127.0.0.1:5001)"]
        RPC["pulseforge-rpc (Discord Named Pipe)"]
        Sync["pulseforge-sync (Supabase LWW + AES-256-GCM)"]
        Sec["Security & Proxy Guard (reqwest)"]
    end

    subgraph OS["OS & External Boundaries"]
        Win32["Win32 API (GetForegroundWindow / GetLastInputInfo)"]
        Discord["Discord Client (\\\\.\\pipe\\discord-ipc-0..9)"]
        IDE["IDEs (VS Code / Cursor / Antigravity)"]
        Supa["Supabase PostgREST (/rest/v1/)"]
    end

    React --> Store
    Store --> Cmds
    Cmds --> Tracker
    Cmds --> DB
    Cmds --> RPC
    Cmds --> Sync
    Cmds --> Sec
    Tracker --> Win32
    Tracker --> DB
    Waka --> DB
    Rest --> DB
    IDE -->|"POST /api/v1/users/current/heartbeats"| Waka
    RPC -->|"Binary IPC Frames"| Discord
    Sync -->|"HTTPS LWW + Tombstones"| Supa
```

### 1.3 Pure-Rust UI Alternative Notes (`egui` / `dioxus`)
If targeting a zero-WebView pure-Rust binary:
- **`pulseforge-core`**, **`pulseforge-tracker`**, **`pulseforge-db`**, **`pulseforge-wakatime`**, **`pulseforge-rpc`**, and **`pulseforge-sync`** remain 100% unchanged; only **`pulseforge-desktop`** swaps Tauri's `#[tauri::command]` transport for direct `tokio::sync::mpsc` / `watch` channels into the UI event loop.
- **Tauri 2.x** is the primary target because it preserves 100% of the React 19 UI, Fabric.js v6 canvas, Mermaid, LaTeX-to-MathML, and `WebPortalsPage` embedded browser views while eliminating Chromium's multi-process RAM overhead (~128 MB V8 heap cap + Electron runtime).

---

## 2. Rust Cargo Workspace Layout

```text
PulseForge/
├── Cargo.toml                     # Workspace manifest (resolver = "2")
└── crates/
    ├── pulseforge-core/            # Shared domain models, tracker math (FNV-1a hash8, splitSegment, mergeDayEntries), config, error types
    ├── pulseforge-tracker/         # Adaptive Eco-Loop poller, Win32/macOS/Linux foreground window + idle time, app blocker enforcement
    ├── pulseforge-db/              # SQLite WAL store (rusqlite/sqlx), daily JSON atomic log writer, 2,000-entry ring buffer, AES-256-GCM backup
    ├── pulseforge-wakatime/        # axum loopback server (127.0.0.1:7777), DNS-rebinding guard, ActivityWatch /api/0/buckets, 180-day purge
    ├── pulseforge-rpc/             # Pure-Rust Discord IPC named pipe / Unix socket client with 15s rate-limiter & privacy masking
    ├── pulseforge-sync/            # Supabase PostgREST LWW sync engine + tombstone replication + secure-proxy-fetch host whitelist
    └── pulseforge-desktop/         # Tauri 2.x shell: windows (main + PiP), tray, global shortcuts, autostart, updater, IPC command bindings
```

### Recommended Crate Stack
| Concern | Rust Crate(s) | Replaces (Current) |
| :--- | :--- | :--- |
| Async Runtime & Timers | `tokio` (`rt-multi-thread`, `time`, `sync`, `net`, `process`) | Node.js event loop, `setTimeout`/`setInterval` |
| Desktop Shell & Tray | `tauri` (`2.x`), `tauri-plugin-autostart`, `tauri-plugin-updater`, `tauri-plugin-global-shortcut`, `tauri-plugin-dialog`, `tauri-plugin-notification` | `electron`, `electron-updater`, `Tray`, `BrowserWindow` |
| Win32 Foreground & Idle | `windows` (`Win32_UI_WindowsAndMessaging`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_System_Threading`, `Win32_System_SystemInformation`) | `desktop-app/win-tracker.exe` (`win-tracker.cs`) & `powerMonitor.getSystemIdleTime()` |
| SQLite Persistence | `rusqlite` (`bundled`, `serde_json`) or `sqlx` (`sqlite`) | `web-app/backend.py` (`sqlite3`) + Dexie IndexedDB |
| Loopback HTTP Servers | `axum` + `tower-http` (`127.0.0.1:7777`, optional `127.0.0.1:5001`) | `http` in `wakatime-receiver.js` & `ThreadingHTTPServer` in `backend.py` |
| Outbound HTTP & Proxy | `reqwest` (`rustls-tls`, `json`) | `electron.net.request` in `secure-proxy-fetch` & browser `fetch` in `supabaseSync.ts` |
| Serialization | `serde`, `serde_json`, `chrono`, `uuid` | `JSON.parse`/`JSON.stringify`, `crypto.randomUUID()` |
| Cryptography & Backup | `aes-gcm`, `pbkdf2`, `sha2`, `subtle` (`ConstantTimeEq`), `rand`, `hex`, `base64` | WebCrypto in `backupEngine.ts`, `crypto.timingSafeEqual` in `wakatime-receiver.js` |

---

## 3. Adaptive Eco-Loop & Low-RAM Invariants

In `desktop-app/electron.js` (lines 67–78, 148–240, 842–899, 1098–1116, 1374–1399) and `AGENTS.md`, PulseForge enforces strict CPU and RAM invariants. The Rust rebuild must preserve every invariant identically:

### 3.1 Eco-Loop Adaptive Polling State Machine
In `electron.js` (`startActivityTracker`, lines 880–895), the tracker does **not** use a fixed-rate `setInterval`. After each tick completes, it inspects `powerMonitor.getSystemIdleTime()` and schedules the next poll dynamically:
- **Active Typing / Interaction** (`idleSec <= 20`): **3,000 ms** (`3.0s`)
- **Idle / Passive Reading** (`20 < idleSec <= 60`): **4,500 ms** (`4.5s`)
- **AFK / Away** (`idleSec > 60`): **6,000 ms** (`6.0s`)
- **Periodic Checkpoint**: Even if the foreground window has not changed, if `now - currentActivity.startMs >= 60_000` (60s), `flushCurrentActivity(now)` checkpoints the segment (`electron.js:861`).
- **Disk Auto-Save**: Dirty day buckets are flushed atomically every **30,000 ms** (`30s`, `electron.js:898`) via `.tmp` write + `renameSync`.

```mermaid
stateDiagram-v2
    [*] --> ActivePoll : "Startup delay 1000ms"
    ActivePoll --> ActivePoll : "idleSec <= 20s -> sleep 3000ms"
    ActivePoll --> ReadingPoll : "20s < idleSec <= 60s -> sleep 4500ms"
    ReadingPoll --> ActivePoll : "idleSec <= 20s -> sleep 3000ms"
    ReadingPoll --> ReadingPoll : "20s < idleSec <= 60s -> sleep 4500ms"
    ReadingPoll --> AfkPoll : "idleSec > 60s -> sleep 6000ms"
    ActivePoll --> AfkPoll : "idleSec > 60s -> sleep 6000ms"
    AfkPoll --> ActivePoll : "idleSec <= 20s -> sleep 3000ms"
    AfkPoll --> ReadingPoll : "20s < idleSec <= 60s -> sleep 4500ms"
    AfkPoll --> AfkPoll : "idleSec > 60s -> sleep 6000ms"

    ActivePoll --> BoundaryFlush : "OS suspend / lock-screen / quit"
    ReadingPoll --> BoundaryFlush : "OS suspend / lock-screen / quit"
    AfkPoll --> BoundaryFlush : "OS suspend / lock-screen / quit"
    BoundaryFlush --> [*] : "flushCurrentActivity + saveLogToFile + clear Discord RPC"
```

### 3.2 Native Win32 Tracker Replacement (`win-tracker.cs` -> `windows-rs`)
Currently, `electron.js` spawns `win-tracker.exe` (`desktop-app/win-tracker.cs`, lines 14–62) via `child_process.execFile`. `win-tracker.cs` calls:
1. `GetForegroundWindow()` (`user32.dll`)
2. `GetWindowText(hWnd, sb, 512)`
3. `GetWindowThreadProcessId(hWnd, out processId)`
4. `Process.GetProcessById((int)processId).ProcessName`

In Rust (`pulseforge-tracker`), **do not spawn any external helper binary**. Call `GetForegroundWindow`, `GetWindowTextW`, `GetWindowThreadProcessId`, `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `QueryFullProcessImageNameW` (or `GetModuleBaseNameW`), and `GetLastInputInfo` + `GetTickCount` directly in-process via `windows-rs`. This eliminates all process-creation overhead (0 child processes, `< 0.5%` idle CPU).

### 3.3 Memory & ActivityLog Caps
- **`activityLog` In-Memory Cap**: Strictly bounded to **2,000 entries** (`electron.js:234-236, 1362-1364`). In Rust, use `VecDeque<ActivityEntry>` with `capacity = 2000` and `pop_front()` on overflow.
- **`todayHeartbeats` In-Memory Cap**: Strictly bounded to **2,000 entries** (`wakatime-receiver.js:24, 136, 244-246`).
- **Per-Day Persisted Cap**: `mergeDayEntries` (`electron-main/tracker-math.js:30, 64`) caps each `YYYY-MM-DD.json` file at **50,000 entries** and aborts if merging would shrink the non-live entry count.
- **Electron Memory Flags Replaced**: `electron.js:70-78` passes `--max-old-space-size=128 --expose-gc`, `--renderer-process-limit=1`, `--disable-breakpad`, `--disable-component-update`, `--disable-speech-api`, `--disable-background-networking`, and `backgroundThrottling: true`, triggering `global.gc()` on `minimize`, `hide`, and every 5 minutes. In Tauri 2.x, the Rust backend has no V8 heap; WebView2 memory is minimized by suspending background pollers when `document.hidden` is true (`BackendActivityPanel`, `AppActivityList`) and using a 3-slot LRU webview pool for `WebPortalsPage`.

---

## 4. IPC Contract Mapping (`preload.js` -> Tauri 2.x)

`desktop-app/preload.js` exposes `window.electron.ipcRenderer` with an explicit allowlist of **67 `ALLOWED_INVOKE_CHANNELS`** (lines 4–82) and **11 `ALLOWED_LISTEN_CHANNELS`** (lines 84–96).

### 4.1 Invoke Channels -> `#[tauri::command]`
| Domain | `preload.js` Invoke Channel | Tauri Command (`#[tauri::command]`) | Notes / Rust Crate |
| :--- | :--- | :--- | :--- |
| **Proxy & External** | `secure-proxy-fetch` | `secure_proxy_fetch(url, method, headers, body)` | `pulseforge-sync` (`reqwest` + host whitelist) |
| **Proxy & External** | `open-external-link` | `open_external_link(url)` | `tauri_plugin_opener` (http/https only) |
| **Window Tracking** | `get-active-window` | `get_active_window()` | `pulseforge-tracker` (current + activeWebviewInfo) |
| **Window Tracking** | `get-foreground-window` | `get_foreground_window()` | `pulseforge-tracker` (raw Win32/OS window) |
| **Window Tracking** | `get-idle-time-ms` | `get_idle_time_ms()` | `pulseforge-tracker` (`GetLastInputInfo`) |
| **Window Tracking** | `get-activity-log` | `get_activity_log(date)` | `pulseforge-db` (today cache or `YYYY-MM-DD.json`) |
| **Window Tracking** | `get-tracked-dates` | `get_tracked_dates()` | `pulseforge-db` (list `YYYY-MM-DD.json` files) |
| **Window Tracking** | `clear-activity-log` | `clear_activity_log()` | `pulseforge-db` |
| **Window Tracking** | `export-activity-csv` | `export_activity_csv(date)` | `pulseforge-db` + save dialog |
| **Window Tracking** | `tracking-capability` | `tracking_capability()` | `pulseforge-tracker` (OS capability report) |
| **Window Tracking** | `set-focus-session-active` | `set_focus_session_active(active)` | `pulseforge-tracker` |
| **App Blocker** | `get-block-rules` | `get_block_rules()` | `pulseforge-tracker` |
| **App Blocker** | `save-block-rules` | `save_block_rules(rules, global_enabled)` | `pulseforge-tracker` |
| **App Blocker** | `enforce-block-rules` | `enforce_block_rules()` | `pulseforge-tracker` (soft/medium/hard) |
| **App Blocker** | `sync-hosts-file` | `sync_hosts_file()` | `pulseforge-tracker` (elevated hosts sync) |
| **App Blocker** | `get-running-apps` | `get_running_apps()` | `pulseforge-tracker` (`sysinfo` / Win32) |
| **Webview Tracking** | `webview-activity-report` | `webview_activity_report(url, title)` | `pulseforge-tracker` (`activeWebviewInfo`) |
| **Webview Tracking** | `webview-activity-clear` | `webview_activity_clear()` | `pulseforge-tracker` |
| **Webview Tracking** | `get-active-webview-domain` | `get_active_webview_domain()` | `pulseforge-tracker` |
| **WakaTime** | `heartbeat-status` | `heartbeat_status()` | `pulseforge-wakatime` |
| **WakaTime** | `heartbeat-get-day` | `heartbeat_get_day(date)` | `pulseforge-wakatime` |
| **WakaTime** | `heartbeat-stats` | `heartbeat_stats(date)` | `pulseforge-wakatime` |
| **WakaTime** | `heartbeat-clear` | `heartbeat_clear(options)` | `pulseforge-wakatime` |
| **WakaTime** | `purge-diagnostic-heartbeats` | `purge_diagnostic_heartbeats()` | `pulseforge-wakatime` |
| **WakaTime** | `open-heartbeat-folder` | `open_heartbeat_folder()` | `pulseforge-desktop` |
| **WakaTime** | `heartbeat-set-config` | `heartbeat_set_config(cfg)` | `pulseforge-wakatime` |
| **WakaTime** | `send-test-heartbeat` | `send_test_heartbeat()` | `pulseforge-wakatime` |
| **WakaTime** | `auto-configure-wakatime-cfg` | `auto_configure_wakatime_cfg()` | `pulseforge-wakatime` (`~/.wakatime.cfg`) |
| **Discord RPC** | `discord-set-activity` | `discord_set_activity(activity)` | `pulseforge-rpc` |
| **Discord RPC** | `discord-clear-activity` | `discord_clear_activity()` | `pulseforge-rpc` |
| **Discord RPC** | `discord-get-status` | `discord_get_status()` | `pulseforge-rpc` |
| **Discord RPC** | `discord-update-settings` | `discord_update_settings(settings)` | `pulseforge-rpc` + `desktop-settings.json` |
| **Window & PiP** | `window-minimize`, `window-maximize`, `window-close`, `is-window-maximized` | `window_minimize`, `window_maximize`, `window_close`, `is_window_maximized` | `tauri::WebviewWindow` |
| **Window & PiP** | `focus-main-window`, `toggle-always-on-top`, `set-taskbar-progress` | `focus_main_window`, `toggle_always_on_top`, `set_taskbar_progress` | `tauri::WebviewWindow` (380x580 compact / 360x240 normal) |
| **Window & PiP** | `open-pip-window` (`action`: open/close/minimize) | `open_pip_window(action)` | Secondary `WebviewWindow` (`#/pip-widget`) |
| **Window & PiP** | `sync-timer-state`, `request-timer-sync` | `sync_timer_state(data)`, `request_timer_sync()` | Tauri `emit_to("pip", ...)` / `emit_to("main", ...)` |
| **Files & Backup** | `save-file-dialog`, `save-image-dialog`, `save-image-file`, `open-image-safely` | `save_file_dialog`, `save_image_dialog`, `save_image_file`, `open_image_safely` | `tauri-plugin-dialog` + `fs` |
| **Files & Backup** | `export-app-data`, `import-app-data` | `export_app_data`, `import_app_data` | `pulseforge-db` |
| **Files & Backup** | `get-data-directory-path`, `open-activity-log-folder`, `scan-local-folder`, `open-in-vlc` | `get_data_directory_path`, `open_activity_log_folder`, `scan_local_folder`, `open_in_vlc` | `pulseforge-desktop` |
| **Settings & OS** | `get-desktop-settings`, `save-desktop-settings`, `set-open-at-login`, `send-windows-toast` | `get_desktop_settings`, `save_desktop_settings`, `set_open_at_login`, `send_windows_toast` | `pulseforge-desktop` |
| **Updater & RAM** | `get-app-version`, `check-for-updates`, `restart-and-install-update`, `purge-memory` | `get_app_version`, `check_for_updates`, `restart_and_install_update`, `purge_memory` | `tauri-plugin-updater` |
| **Web Portals** | `get-installed-extensions`, `install-extension-folder`, `toggle-extension`, `remove-extension`, `toggle-enhanced-adblock` | `get_installed_extensions`, `install_extension_folder`, `toggle_extension`, `remove_extension`, `toggle_enhanced_adblock` | `pulseforge-desktop` (WebView2 / adblock filter) |
| **Downloads** | `open-downloads-folder`, `show-item-in-folder` | `open_downloads_folder`, `show_item_in_folder` | `pulseforge-desktop` |

### 4.2 Listen Channels -> Tauri Events (`app.emit(...)`)
All 11 `ALLOWED_LISTEN_CHANNELS` in `desktop-app/preload.js` (lines 84–96) map 1:1 to Tauri events:
- `global-shortcut-toggle-timer` (triggered by `CommandOrControl+Alt+P`, `electron.js:1409`)
- `save-session-state-sync` (emitted on `before-quit`, `electron.js:1450`)
- `toast-message` (app blocker soft/medium/hard notifications)
- `update-status-event` (`checking-for-update`, `update-available`, `update-not-available`, `error`, `download-progress`, `update-downloaded`)
- `pip-window-closed` (emitted when `#/pip-widget` closes)
- `timer-state-updated` (forwarded from main window to PiP window)
- `request-timer-sync` (forwarded from PiP window to main window)
- `active-window-changed` (`{ process, title, appName, startTime }`, `electron.js:869`)
- `user-afk-status-changed`
- `download-progress`, `download-completed`

---

## 5. HTTP Loopback Servers (`127.0.0.1:7777` & `localhost:5001`)

### 5.1 WakaTime & ActivityWatch Loopback Receiver (`127.0.0.1:7777`)
Implemented in `desktop-app/electron-main/wakatime-receiver.js` and started in `electron.js:1166`:
- **Bind Address**: Strictly `127.0.0.1:7777` (loopback only).
- **Endpoints**:
  - `GET /`, `/api`, `/api/v1`, `/api/compat/wakatime/v1`, `/health`, `/api/v1/health` -> service status & `heartbeats_today`
  - `POST /api/v1/users/current/heartbeats` & `/api/compat/wakatime/v1/users/current/heartbeats` (plus `.bulk` variants) -> logs IDE heartbeats with 2-second deduplication (`entity|project|floor(time/2)`)
  - `GET /api/v1/users/current/status` & `/api/v1/users/current/summaries` (plus `/api/compat/wakatime/v1/...`)
  - `GET /api/0/buckets` & `/api/v1/buckets` -> ActivityWatch read-only buckets (`pulseforge-wakatime-heartbeats`, `pulseforge-activity-window`)
  - `GET /api/0/buckets/{id}/events` & `/api/v1/buckets/{id}/events` -> read-only event stream (max `limit=500`)
- **Security Hardening**:
  - Rejects non-loopback `remoteAddress` (`!= 127.0.0.1`, `::1`, `::ffff:127.0.0.1`) with `403`.
  - **DNS-Rebinding Guard**: Rejects `Host` headers not starting with `127.0.0.1`, `localhost`, or `[::1]` with `403`.
  - **CORS Origin Guard**: Rejects `Origin` headers not starting with `http(s)://127.0.0.1` or `http(s)://localhost` with `403`.
  - **Body Cap & Content-Type**: Enforces `application/json` (`415`) and hard **2 MB** (`2 * 1024 * 1024` bytes) body limit.
  - **Timing-Safe Auth**: When `requireApiKey` is enabled, validates `Basic` / `Bearer` token via `crypto.timingSafeEqual` (`subtle::ConstantTimeEq` in Rust).

### 5.2 Optional Python/REST Backend (`localhost:5001`)
Implemented in `web-app/backend.py` (`DEFAULT_PORT = 5001`, called directly by `desktop-app/src/store/useAppStore.ts` via `backendUrl: "http://localhost:5001"`):
- `GET /`, `/health`, `/active-window`, `/status`, `/config`, `/subjects`, `/sessions`, `/stats`, `/analytics`, `/heatmap`, `/sync`, `/export`, `/app-usage`, `/browser-usage`, `/peak-hours`, `/productivity-score`, `/api/v1/heartbeats`
- `POST /config`, `/subjects`, `/sessions`, `/sync`, `/app-usage`, `/tab-activity`, `/api/v1/heartbeats`, `/api/v1/users/current/heartbeats`
- `PATCH /subjects/{id}`, `/sessions/{id}`
- `DELETE /subjects/{id}`, `/sessions/{id}`

In the Rust rebuild, `pulseforge-desktop` can optionally expose this same REST surface on `127.0.0.1:5001` via `axum` so the browser `web-app` build can connect seamlessly without running Python.

---

## 6. Discord Binary IPC Framing (`pulseforge-rpc`)

Implemented in `desktop-app/electron-main/discord-rpc.js` with zero C++ native addons:
- **Transport**:
  - Windows: Named pipes `\\.\pipe\discord-ipc-0` through `\\.\pipe\discord-ipc-9` (tried sequentially).
  - Unix (Linux/macOS): `$XDG_RUNTIME_DIR` / `$TMPDIR` / `/tmp` + `/discord-ipc-0..9`.
- **Binary Packet Format**:
  - Bytes `0..4`: `opcode` (`i32` little-endian)
  - Bytes `4..8`: `length` (`i32` little-endian)
  - Bytes `8..8+length`: UTF-8 JSON payload
- **Opcodes**: `OP_HANDSHAKE = 0`, `OP_FRAME = 1`, `OP_CLOSE = 2`, `OP_PING = 3` (reply with `OP_PONG = 4`).
- **Handshake**: `{ "v": 1, "client_id": "<DEFAULT_CLIENT_ID: 1346850020310257777>" }`.
- **Rate Limit & Privacy**:
  - `MIN_UPDATE_INTERVAL_MS = 15000` (15s throttle; queues latest activity and flushes via timer).
  - When `maskSubject` is `true`, replaces `state` with `"Deep Focus Study Session"` and `details` with `"Focused Learning"`.
  - Clears activity (`activity: null`) on `suspend`, `lock-screen`, and `before-quit`.

---

## 7. Security & Sandbox Rules

The Rust rebuild must preserve all security boundaries observed in `electron.js` and `wakatime-receiver.js`:
1. **Strict Local-First Zero Telemetry**: No external analytics, crashpad (`--disable-breakpad`), or background networking. Known 3rd-party tracker URLs (`facebook.com/tr`, `connect.facebook.net`, `google-analytics.com`, `googletagmanager.com`, `analytics.twitter.com`, `bat.bing.com`, `hotjar.com`, `clarity.ms`) are cancelled at request interception (`electron.js:1065-1077`).
2. **WebView Isolation & Permissions**: `contextIsolation: true`, `nodeIntegration: false`, `webSecurity: true`, `spellcheck: false`. Permission requests are restricted exclusively to `["notifications", "fullscreen"]` (`electron.js:1036-1044`), blocking camera, microphone, and geolocation.
3. **External Navigation Guard**: Any `http:`/`https:` navigation outside `localhost:5173` / `127.0.0.1:5173` is intercepted and opened in the OS default browser (`shell.openExternal`).
4. **Outbound `secure-proxy-fetch` Whitelist (`electron.js:2576-2621`)**: Proxies AI API requests through the main/Rust process to bypass browser CORS while restricting destinations to the 23 whitelisted AI provider hosts (e.g., `api.groq.com`, `generativelanguage.googleapis.com`, `openrouter.ai`, `api.openai.com`, `api.deepseek.com`, `api.mistral.ai`, etc.) and local/private LAN hosts (`localhost`, `127.0.0.1`, `192.168.*`, `10.*`, `172.*`, `*.local`, `*.internal`).
5. **Custom Local Media Protocol**: `local-media://` (`electron.js:1173`) streams local video/audio files from any drive letter cleanly without exposing `file://` universally to untrusted webviews.
