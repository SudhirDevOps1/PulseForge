# PulseForge — Product Requirements Document (PRD) for Rust Rebuild

> **Target Architecture**: Tauri 2.x + Rust Core (primary), with pure-Rust UI (`egui` / `dioxus`) parity notes.  
> **Source Baseline**: `desktop-app/src/pages/` (22 pages) & `desktop-app/src/utils/` (35+ modules) at `d:\coding project\PulseForge`.

---

## 1. Product Vision & Target Users

### 1.1 Product Vision
PulseForge is a **local-first, privacy-preserving study and developer productivity suite** that unifies automated window/IDE activity tracking, Pomodoro & ultradian focus timing, distraction blocking, spaced-repetition flashcards, infinite visual thinking (Whiteboard, MindMap, Sticky Notes), PDF/OCR study reading, and multi-provider AI tutoring in a single lightweight desktop application.

### 1.2 Target Users
1. **Competitive Exam & University Students** (e.g., JEE, NEET, UPSC, CS/Engineering): Need exam countdowns, SM-2 spaced repetition flashcards, Cornell/Feynman study boards, PDF OCR extraction, and distraction blocking.
2. **Software Engineers & Researchers**: Need passive IDE/language/project tracking (WakaTime-compatible `127.0.0.1:7777` heartbeat receiver), Mermaid architecture diagramming, LaTeX math rendering, and Discord Rich Presence.
3. **Privacy-Conscious Deep Workers**: Require zero cloud telemetry, 100% offline capability (Web Audio synthesis, offline academic AI fallback, local SQLite/IndexedDB), and optional user-owned Supabase sync.

---

## 2. Non-Functional SLAs & Architectural Invariants

| SLA / Invariant | Requirement | Current Baseline / Verification |
| :--- | :--- | :--- |
| **Local-First, Zero Telemetry** | All study sessions, window activity logs, OCR text, notes, and flashcards remain strictly on-device. No analytics beacons or third-party telemetry. | Local SQLite WAL (`web-app/backend.py`) + Dexie/IndexedDB; optional user-configured Supabase LWW sync. |
| **Idle CPU Budget** | `< 0.5%` idle CPU when minimized, in system tray, or when `document.hidden === true`. | Adaptive Eco-Loop polling (`3.0s` active → `4.5s` idle/reading → `6.0s` AFK) + background sleep guards in `BackendActivityPanel` and `AppActivityList`. |
| **Low-RAM Footprint** | Bounded memory usage with zero unbounded growth or canvas/listener leaks. | Electron baseline `--max-old-space-size=128 --expose-gc`, `--renderer-process-limit=1`; `activityLog` capped at **2,000 entries**; MindMap images downscaled to max **256px** (`<= 200 KB`); WebPortals capped at **3-slot LRU pool**. |
| **100% Offline-First** | Core app must function with zero internet access. | Zero-MP3 Web Audio API soundscapes (`audioSynthesizer.ts`), offline `local_rules` AI tutor + Mermaid fallback (`aiClient.ts`), native LaTeX-to-MathML (`latexToMathML.ts`), local Tesseract OCR (`ocrEngine.ts`). |
| **Zero Removal Principle** | 100% feature parity across all 22 pages, modals, shortcuts, and settings. | No existing feature, tab, button, or setting may be dropped in the Rust rebuild. |
| **Security & Sandboxing** | Prevent DOM XSS (CWE-79), DNS rebinding, secret leaks, and system process termination. | `sanitizeSafeUrl` / `getSafeYoutubeEmbedUrl` (`security.ts`), `127.0.0.1:7777` loopback binding, `sanitizeOcrText` secret redaction (`ocrEngine.ts`), `SYSTEM_DENY_LIST` protection (`blockMatch.ts`). |

---

## 3. Functional Requirements & Acceptance Criteria (All 22 Pages)

### 3.1 `DashboardPage.tsx` — Master Command Center
- **Purpose**: Unified daily overview combining study progress, streaks, XP level, live backend activity, and quick-launch study tools.
- **Functional Requirements**:
  - `DailyContextHeroCard`: Displays user greeting, current streak (`useStreak`), today's completed study duration vs. daily goal via animated SVG `ProgressRing`, weekly target progress, and 1-click session resume/start.
  - Gamification & Quests: Renders `LevelSystem` and `GamifiedFocusQuest` with live XP progression.
  - Activity & Summaries: Embeds `WeeklySummary`, `BackendActivityPanel` (with `document.hidden` sleep guard), `WeeklyReviewModal`, and `PerformanceScorecardModal`.
  - Embedded Reader & Changelog: Quick-access `PDFStudyReader` and version changelog banner (`APP_VERSION`, `hasSeenCurrentChangelog`, `markCurrentChangelogAsSeen`).
- **Acceptance Criteria**:
  - Progress rings animate smoothly and reflect exact `actualSeconds` from completed/in-progress sessions for `todayStr` (`YYYY-MM-DD`).
  - `BackendActivityPanel` suspends polling when window is minimized/hidden.

### 3.2 `TimerPage.tsx` — Focus Timer & Zen Workspace
- **Purpose**: Primary focus execution environment supporting standard sessions, Pomodoro cycles, ambient audio, and PiP handoff.
- **Functional Requirements**:
  - Live `TimerDisplay` with elapsed/remaining time, progress bar, Play/Pause/Stop controls, and `FloatingTimer`.
  - `PomodoroTimer` mode toggle (`pomodoroMode`) and `Strict Focus Mode` (`useInactivityDetector` auto-pause on AFK).
  - `AmbiencePlayer` (binaural beats, pink noise soundscapes, deep space drone) and `MediaSandbox` (safe YouTube/local media embedding).
  - Task handoff from `TodayTasksPage` via `pulseforge_timer_task_hand_off` localStorage key, extracting `goalHeadline` and `goalNotes`.
  - Session management: `SessionForm`, `SessionEditor`, `cloneSession`, `moveSessionToNextDay`, and filterable (`all` | `planned` | `completed` | `in_progress`) + scoped (`today` | `all`) session list.
  - Global keyboard shortcuts (disabled when focus is in `INPUT`/`TEXTAREA`/`SELECT`): `Space` (Play/Pause), `F` (Zen Mode), `Esc` (exit Zen Mode).
- **Acceptance Criteria**:
  - Keyboard shortcuts never hijack text inputs.
  - Pausing/stopping persists exact `actualSeconds` and syncs state to PiP window via IPC/Tauri events.

### 3.3 `PipStandalonePage.tsx` — Always-On-Top Picture-in-Picture Widget
- **Purpose**: Minimalist floating desktop timer overlay synchronized in real time with the main window.
- **Functional Requirements**:
  - Frameless draggable window (`WebkitAppRegion: "drag"`) with hover-revealed titlebar containing **Back to Tab** (`focus-main-window`) and **Close** (`open-pip-window` `{ action: "close" }`) non-draggable buttons.
  - Displays `PULSEFORGE` header, active `subjectName`, live ticking wall clock (`EEE, MMM d, hh:mm:ss a`), monospace `elapsed` time, `remaining` time, percentage, and gradient progress bar.
  - Requests initial state on mount (`request-timer-sync`) and subscribes to `timer-state-updated`.
- **Acceptance Criteria**:
  - Updates within `< 1s` of main timer state changes; window controls remain clickable without triggering window drag.

### 3.4 `TodayTasksPage.tsx` — Daily Task Manager & Eisenhower Matrix
- **Purpose**: Manage today's planned study sessions and custom tasks in either List view or 4-quadrant Eisenhower Matrix view.
- **Functional Requirements**:
  - Dual view mode (`list` | `matrix`) persisted in `pulseforge_tasks_view_mode`, with Eisenhower quadrant assignments persisted in `pulseforge_eisenhower_quadrants`.
  - CRUD for custom `Task` records stored in Dexie `db.tasks` (title, estimated minutes, subject, priority `low` | `medium` | `high`, inline editing, completion toggle).
  - Search (`/` keyboard shortcut focuses search input) and multi-axis filters (subject, status `all` | `active` | `planned` | `completed`, priority `all` | `high` | `medium` | `low`).
  - 1-click **Start Focus** handoff to `TimerPage` via `pulseforge_timer_task_hand_off`.
- **Acceptance Criteria**:
  - Pressing `/` outside inputs focuses search; task mutations persist to local DB and reload on `pulseforge_data_imported`.

### 3.5 `SubjectsPage.tsx` — Subject & Goal Customization
- **Purpose**: Create, edit, and delete study subjects with custom colors, emojis, weekly hour targets, and resource URLs.
- **Functional Requirements**:
  - Create/Edit form: Subject name, weekly goal (hours, converted to `weeklyGoalMinutes`), hex color picker, 12-emoji selector (`EMOJIS`), and resource URL / local file path.
  - `TemplateSelector` modal loading curated `StudyTemplate` presets (`studyTemplates.ts`) with recommended weekly goals.
  - Clicking a subject's resource URL navigates directly to `/web-portals` with `{ state: { url, name } }`.
- **Acceptance Criteria**:
  - Weekly goal input in hours accurately stores `weeklyGoalMinutes = hours * 60`.
  - Editing and deleting subjects updates all dependent views immediately.

### 3.6 `CalendarPage.tsx` — Multi-View Study Calendar
- **Purpose**: Visual scheduling and rescheduling of study sessions across Month, Week, and Year views.
- **Functional Requirements**:
  - View modes: `month`, `week`, `year` with prev/next navigation and `selectedDate` inspection drawer.
  - Drag-and-drop session rescheduling (`rescheduleSession`) across calendar day cells.
  - Quick session actions: Start (`startSession`), Edit (`SessionEditor`), Clone (`cloneSession`), Move to Next Day (`moveSessionToNextDay`).
  - Weekly summary metrics (`totalMinutes`, `completedCount`, `plannedCount`).
- **Acceptance Criteria**:
  - Dragging a session onto another day updates its `startTime`/`endTime` date while preserving duration.

### 3.7 `SchedulerPage.tsx` — Automated Study Scheduler & Recovery Planner
- **Purpose**: Goal-driven study schedule generator with deadline tracking and behind-schedule recovery pacing.
- **Functional Requirements**:
  - Manage `StudyGoal` items (`pulseforge_study_scheduler_goals_v1`) linking `subjectId`, `targetDate`, `totalHoursTarget`, and `priority`.
  - Automatically syncs `completedHours` from completed `sessions` in the store.
  - Quick presets (hours + days from now) and 3 tabs: `timeline`, `goals`, `analytics`.
  - Recovery pace modes (`smooth` vs `sprint`) and 1-click creation of planned `StudySession` blocks (`createSession`).
- **Acceptance Criteria**:
  - `completedHours` recalculates deterministically whenever `sessions` change.

### 3.8 `ExamCountdownPage.tsx` — Live Exam Countdowns
- **Purpose**: High-urgency countdown cards for upcoming exams with color-coded risk tiers.
- **Functional Requirements**:
  - CRUD for `Exam` records (`pulseforge_exams_v1`: `id`, `name`, `subjectId`, `date`, `notes`, `createdAt`).
  - Live 1-second ticking countdown (`days`, `hours`, `minutes`, `seconds`).
  - Urgency classification (`getUrgency`): `critical` (`<= 3` days, rose), `warning` (`<= 7` days, amber), `safe` (`> 7` days, emerald), `done` (past).
- **Acceptance Criteria**:
  - Countdown timers tick every 1,000ms and clean up `setInterval` on unmount.

### 3.9 `HistoryPage.tsx` — Session History & Audit Log
- **Purpose**: Searchable, filterable archive of all past and planned study sessions with pagination.
- **Functional Requirements**:
  - Filters: Subject dropdown, minimum completion % slider, date presets (`all`, `today`, `yesterday`, `7d`, `month`) or custom `startDate`/`endDate`, and text search.
  - Paginated display (`visibleCount` starting at 20, load more).
  - Actions per session: Start, Edit (`SessionEditor`), Clone, Move to Next Day, Delete.
- **Acceptance Criteria**:
  - Completion filter evaluates `(actualSeconds / 60 / plannedMinutes) * 100 >= completion`.

### 3.10 `AnalyticsPage.tsx` — Deep Productivity Analytics & Exports
- **Purpose**: Multi-range visual analytics, Focus Score breakdown, subject heatmaps, and report exports.
- **Functional Requirements**:
  - 6 time ranges (`ExtendedRange`): `last7days`, `last30days`, `last90days`, `last6months`, `last12months`, `alltime`.
  - Embeds `AnalyticsCharts`, `SubjectRanking`, `SubjectHeatmap`, `AppActivityList`, and `StudiedVsSkippedDaysPanel` (last 30 days studied vs. missed).
  - Transparent `calculateFocusScore` breakdown (0–100 score, `A+`–`D` grade) and `generateMarkdownReview` export.
  - Export modals: `DownloadModal` (PDF/CSV/JSON/HTML via `DownloadManager`) and `StudyReportModal`.
- **Acceptance Criteria**:
  - Untracked metrics (breaks, distractions) are never fabricated; `calculateFocusScore` dynamically re-normalizes weights.

### 3.11 `AppTrackingPage.tsx` — Passive Desktop, Web, IDE & OCR Activity Tracker
- **Purpose**: Inspect automated foreground window tracking, browser domain usage, WakaTime IDE coding stats, and local OCR timeline.
- **Functional Requirements**:
  - 5 tabs: `overview`, `timeline`, `websites`, `developer`, `windows` (deep-linkable via URL `?tab=`).
  - Classifies apps via `classifyApplication` (`study`, `browser`, `social`, `entertainment`, `system`) and normalizes durations (`normalizeEntryDuration`).
  - `developer` tab: Aggregates IDE heartbeats (`aggregateCodingStats`) from `127.0.0.1:7777` by language, project, and editor.
  - `timeline` tab: Opt-in local OCR search (`isOcrEnabled`, `setOcrEnabled`, `searchOcrTimeline`) with zero raw screenshot persistence.
- **Acceptance Criteria**:
  - OCR indexing defaults to `false` (opt-in) and redacts secrets before storage.

### 3.12 `AppBlockerPage.tsx` — Distraction Control Center
- **Purpose**: Configure and enforce process termination and hosts-file website blocking during focus.
- **Functional Requirements**:
  - Wraps `AppBlockingPanel` with rule creation for `app` (`.exe`) and `website` (domain) targets.
  - Scans running & installed apps via IPC (`get-running-apps`) and provides 15 `POPULAR_WEBSITES` presets.
  - Supports strictness levels (`BlockStrictLevel`) and schedules (`always`, `study_hours`, `custom` HH:mm windows).
  - Includes Windows `hosts` file cleanup guidance (`# --- PulseForge Blocks Start ---`) and **Sync Hosts (Admin)** trigger.
- **Acceptance Criteria**:
  - Protected system processes in `SYSTEM_DENY_LIST` (`explorer`, `dwm`, `csrss`, `pulseforgepro`, etc.) can never be matched or terminated.

### 3.13 `FlashcardsPage.tsx` — SM-2 Spaced Repetition System
- **Purpose**: Active-recall flashcard deck manager and study session runner using SuperMemo-2 scheduling.
- **Functional Requirements**:
  - Persists `Flashcard` decks in `pulseforge_flashcards_v1` (with 6 CS/system-design `STARTER_CARDS_DATA` cards).
  - 4-grade review UI: `Again` (1), `Hard` (2), `Good` (3), `Easy` (4) wired to `calculateSM2`.
  - Intra-day learning steps (`1m` → `10m` → `1d`), leech flagging (`lapses >= 8`), deterministic fuzzing for intervals `>= 7` days, and Markdown/LaTeX rendering (`MarkdownRenderer`).
  - AI flashcard generation via `callUnifiedAI`.
- **Acceptance Criteria**:
  - `Again` resets `repetition = 0`, increments `lapses`, sets `phase = "relearning"`, and schedules `nextReviewAt = +1m`.

### 3.14 `StudyNotesPage.tsx` — PDF & Image Study Reader
- **Purpose**: Local textbook PDF/image viewer with Tesseract OCR, highlighting, speech synthesis, and note export.
- **Functional Requirements**:
  - Wraps `PDFStudyReader` component for opening local PDFs and images.
  - Performs local Tesseract.js OCR with canvas preprocessing (`preprocessCanvasForOcr`) and text cleanup (`cleanExtractedText`).
  - Supports text highlighting, Web Speech API read-aloud, and exporting snippets to sticky notes.
- **Acceptance Criteria**:
  - All PDF/OCR processing runs locally without uploading documents to external servers.

### 3.15 `StudyNotesBoardPage.tsx` — Infinite Sticky Notes Board & Markdown Notepad
- **Purpose**: Dual-mode workspace combining a Miro-style sticky note canvas and a distraction-free Markdown + LaTeX notepad.
- **Functional Requirements**:
  - Tab 1 (`board`): `canvas` (infinite pan/zoom, grid snap 8px/16px, marquee selection) and `grid` view modes; `StickyNote`, `BoardFrame` (moving frame moves children via `moveFrameAndChildren`), and `BoardConnector` arrows.
  - 4 academic board templates (`generateBoardTemplate`: `cornell`, `feynman`, `lectureSummary`, `examRevision`).
  - Export board as PNG (`html2canvas` + `saveImageSafely`).
  - Tab 2 (`notepad`): Multi-document `NotepadDoc` editor with live `MarkdownRenderer` (GFM + MathML) and category/pin organization.
- **Acceptance Criteria**:
  - Deleting notes automatically cleans up dangling connectors (`cleanupBoardConnectors`).

### 3.16 `WhiteboardPage.tsx` — Infinite Excalidraw + draw.io Whiteboard
- **Purpose**: Full-featured vector drawing, sketchy diagramming, sticky notes, and multi-slide presentation board.
- **Functional Requirements**:
  - Wraps `FabricWhiteboard` (`storageKey: "pulseforge_fabric_whiteboard_desktop_v1"`) with fullscreen toggle (`Esc` exits fullscreen) and compact header with Dashboard back button.
  - Supports 16 tools (`select`, `lasso`, `pan`, `pen`, `marker`, `laser`, `eraser`, `rect`, `ellipse`, `diamond`, `triangle`, `cloud`, `line`, `arrow`, `text`, `note`), 7 themes, 14 fonts, 3 sloppiness levels (`architect`, `artist`, `cartoonist`), hachure/solid fills, 60-step undo/redo, multi-slide deck, Mermaid diagram modal + AI generator, and PNG/SVG/JSON export.
- **Acceptance Criteria**:
  - Empty/placeholder text objects are auto-cleaned on `editing:exited` / `deselected`; `StickyNoteBox` enforces `minHeight = 180`.

### 3.17 `MindMapPage.tsx` — Portal MindMap Studio
- **Purpose**: Hierarchical visual knowledge mapping with auto-layout, AI generation, and Mini-Map Radar.
- **Functional Requirements**:
  - Renders via React `createPortal` to `document.body` to bypass CSS transform containing-block traps.
  - Multi-deck persistence (`pulseforge_mindmap_decks_v2` + Dexie migration via `loadMindMap`/`saveMindMap`).
  - 3 layout modes (`balanced`, `right-only`, `tree` via `calculateTreeLayout`), 6 edge curve styles (`curved`, `flowchart`, `straight`, `rounded`, `bracket`, `fishbone`), 5 node shapes (`rounded`, `rectangle`, `diamond`, `hexagon`, `cloud`), 4 branch themes (`spectrum`, `ocean`, `forest`, `sunset`), Focus Branch mode (`Ctrl+Shift+F`), cycle-safe reparenting (`wouldCreateCycle`), node image downscaling (`<= 256px`), and Mini-Map Radar Navigator.
- **Acceptance Criteria**:
  - Reparenting a node into its own descendant is blocked with a warning toast; deleting a node removes all descendants and cleans up cross-links.

### 3.18 `AIAssistantPage.tsx` — Multi-Provider AI Study Tutor
- **Purpose**: Chat-based academic tutor supporting 20+ cloud/local LLM providers, subject personas, and offline fallback.
- **Functional Requirements**:
  - 6 `SUBJECT_PERSONAS` (`general`, `java`, `dsa`, `physics_math`, `exam_cram`, `custom`).
  - Multi-session chat history persisted in `pulseforge_ai_chat_sessions_v2` with collapsible sidebar.
  - Supports `local_rules` (offline), Gemini, Groq, OpenRouter, SambaNova, Cerebras, DeepSeek, GitHub Models, HuggingFace, Together, DeepInfra, Novita, Hyperbolic, Fireworks, Cohere, Perplexity, Mistral, Grok, OpenAI, Cloudflare, Ollama (`11434`), LM Studio (`1234`), and Custom endpoints.
  - Live model discovery (`fetchLiveModels`) and CORS-bypassing `universalAiFetch` via IPC `secure-proxy-fetch`.
- **Acceptance Criteria**:
  - Missing API keys or network errors gracefully fall back to `getLocalRuleFallback` without crashing.

### 3.19 `WebPortalsPage.tsx` — 3-Slot LRU Study Browser & Credential Vault
- **Purpose**: Embedded distraction-free study browser for courses, coding platforms, and localhost dev servers.
- **Functional Requirements**:
  - 16 curated `DEFAULT_PORTALS` across 4 categories (`Course Portal`, `Coding & DSA`, `Dev Tools`, `AI Tools`) plus custom user portals (`web_portals_custom_sites`).
  - **3-Slot Persistent LRU Pool**: Keeps up to 3 `<webview>` instances mounted (`display: none` for inactive) for 0ms tab switching without WebContents thrashing.
  - Encrypted local Credential Vault (`web_portals_vault_credentials`), per-origin zoom persistence (`pulseforge_zoom_<host>`), dark-mode injection (`pulseforge_webview_dark`), and `@mozilla/readability` + `DOMPurify` Reader Mode.
- **Acceptance Criteria**:
  - Maximum 3 `<webview>` nodes exist in the DOM simultaneously; opening a 4th tab evicts the least-recently-used tab.

### 3.20 `AchievementsPage.tsx` — Gamified Trophies & Scholar Rank
- **Purpose**: Track study milestones, XP, scholar rank, and badge progress.
- **Functional Requirements**:
  - Evaluates 23+ achievement definitions (`allAchievements` in `achievements.ts`) on mount via `recalculateAchievements`.
  - Computes `totalXp = unlocked * 150 + Math.round(totalProgress * 2.5)`, `userLevel = Math.max(1, Math.floor(earnedXp / 250) + 1)`, and 5 `rankTitle` tiers (`Novice Scholar` → `Focused Apprentice` → `Dedicated Master` → `Grandmaster of Focus` → `Zen Luminary`).
  - Filterable by category (`all`, `streak`, `hours`, `focus`, `goals`), status (`all`, `unlocked`, `in_progress`, `locked`), and search query.
- **Acceptance Criteria**:
  - Rarity tiers (`common`, `rare`, `epic`, `legendary`) and progress bars accurately reflect `progress / maxProgress`.

### 3.21 `GuidePage.tsx` — Interactive User Guide & System Diagnostics
- **Purpose**: In-app documentation, keyboard shortcut reference, and live system health diagnostics.
- **Functional Requirements**:
  - 8 tabs: `howToUse`, `overview`, `features`, `shortcuts`, `storage`, `fixes`, `tech`, `credits`.
  - Live diagnostic probes on mount: IndexedDB session count (`db.sessions.count()`), WakaTime loopback (`http://127.0.0.1:7777/api/v1` with 2s timeout), Audio Synthesizer readiness, and Native Window Poller readiness.
  - Interactive 10Hz Alpha Binaural Beat audio preview (`200Hz` L / `210Hz` R).
- **Acceptance Criteria**:
  - Diagnostics gracefully report `idle` when Port 7777 is not running (e.g., browser mode) without throwing unhandled errors.

### 3.22 `SettingsPage.tsx` — Unified Configuration, Sync & Data Vault
- **Purpose**: Central configuration hub for desktop behavior, coding integrations, themes, Pomodoro/ergonomics, cloud sync, and backups.
- **Functional Requirements**:
  - 8 category tabs: `all`, `desktop`, `coding`, `theme`, `profile`, `data`, `cloud`, `pomodoro`, `danger`.
  - `desktop`: Autostart, minimize-to-tray, Discord Rich Presence + privacy masking, native window tracking toggles.
  - `coding`: WakaTime `127.0.0.1:7777` status, 1-click `.wakatime.cfg` auto-configuration, live heartbeat stream, and clear heartbeats.
  - `pomodoro`: Work/break durations, 20-20-20 eye care, 50m focus stretch, 90m posture stretch (`pulseforge_break_settings`), and Web Audio chime test.
  - `data` & `cloud`: JSON/CSV full export/import (`backupEngine.ts`, `exportImport.ts`, `dataExport.ts`), Supabase LWW sync (`supabaseSync.ts`), and `LicensesModal`.
- **Acceptance Criteria**:
  - All backups preserve backward compatibility across Dexie schema versions; destructive resets require explicit confirmation in `danger` tab.

---

## 4. Pure-Rust UI (`egui` / `dioxus`) Rebuild Notes
- **Primary Target (Tauri 2.x + Rust Core)**: Keep the React 19 UI (or port incrementally) while moving all tracking, IPC, WakaTime HTTP server, Discord RPC, App Blocker, SQLite WAL storage, and SM-2/FocusScore/BreakEngine math into Rust crates.
- **Pure-Rust UI Alternative (`egui` or `dioxus`)**:
  - `FabricWhiteboard` → `egui::Painter` / `lyon` tessellation + rough-path generator for sketchy shapes, with `StickyNoteBox` custom widget.
  - `MindMapPage` → `egui::Area` / `petgraph` layout + pan/zoom transform matrix + mini-map radar viewport rect.
  - `WebPortalsPage` → Tauri multi-webview (`tauri::WebviewWindow` / child webviews) with 3-slot LRU visibility toggling; pure-Rust UI without webview must embed `wry` directly.
  - `LaTeX-to-MathML` → In pure-Rust `egui` (no browser MathML engine), pair the Rust LaTeX parser with a MathML/glyph layout renderer or `typst` subset.
