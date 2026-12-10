# FlowTrack Pro — Feature & Module Technical Specifications

> **Purpose**: Exact algorithmic, state-machine, and UI/engine specifications for rebuilding FlowTrack Pro's 35+ utility modules and core components in Rust (Tauri 2.x + Rust Core primary, with pure-Rust UI notes).  
> **Rule**: Every file path, symbol name, constant, and formula below is verified directly against `desktop-app/src/`.

---

## 1. SM-2 Spaced Repetition Engine (`desktop-app/src/utils/spacedRepetition.ts`)

### 1.1 Data Model & Constants
- `ReviewGrade`: `1 | 2 | 3 | 4` mapped via `gradeToQuality(grade)` to SuperMemo-2 quality $q \in \{0, 3, 4, 5\}$:
  - `1` (Again) $\rightarrow q = 0$
  - `2` (Hard) $\rightarrow q = 3$
  - `3` (Good) $\rightarrow q = 4$
  - `4` (Easy) $\rightarrow q = 5$
- `SM2CardData`:
  - `repetition: number` (default `0`)
  - `easeFactor: number` (default `2.5`, strict floor `1.3`)
  - `interval: number` (days, default `0`)
  - `nextReviewDate: string` (`YYYY-MM-DD`)
  - `nextReviewAt?: string` (ISO-8601 timestamp for intra-day learning steps)
  - `phase?: "learning" | "review" | "relearning"` (default `"review"`)
  - `learningStep?: number` (`0` = 1 min, `1` = 10 min)
  - `lapses?: number`, `leech?: boolean` (flagged when `lapses >= 8`)
- `ScheduleOptions`: `cardId?: string`, `maxInterval = 365` days, `referenceDate?: Date` (for deterministic testing).

### 1.2 Algorithm (`calculateSM2`)
1. **Lapse / Failure (`q < 3`, i.e., `Again`)**:
   - `lapses += 1`; if `lapses >= 8` $\rightarrow$ `leech = true`.
   - `repetition = 0`, `phase = "relearning"`, `learningStep = 0`.
   - Ease Factor update: $EF' = \max(1.3,\; EF + (0.1 - (5 - q)(0.08 + (5 - q) \cdot 0.02)))$ (for $q=0$, drops $EF$ by `0.8`).
   - Schedules `nextReviewAt = refDate + 1 minute`, `interval = 0`.
2. **Passing Grades (`q >= 3`)**:
   - Update $EF$: $EF' = \max(1.3,\; EF + (0.1 - (5 - q)(0.08 + (5 - q) \cdot 0.02)))$ ($q=5 \Rightarrow +0.10$, $q=4 \Rightarrow 0.00$, $q=3 \Rightarrow -0.14$).
   - **If `phase` is `"learning"` or `"relearning"`**:
     - `q === 3` (Hard): Repeat current step (`learningStep === 0 ? 1 : 10` minutes), `repetition = 0`, `interval = 0`.
     - `q === 4` (Good): If `learningStep === 0`, advance to `learningStep = 1` (`+10m`). Otherwise graduate to `phase = "review"`, `repetition = 1`, `interval = 1`.
     - `q === 5` (Easy): Graduate immediately to `phase = "review"`, `repetition = 1`, `interval = max(1, round(4 * EF))`.
   - **If `phase === "review"`**:
     - `repetition === 0` $\rightarrow$ `interval = 1`
     - `repetition === 1` $\rightarrow$ `interval = 6`
     - `repetition >= 2`:
       - `q === 3` (Hard): `max(repetition + 1, round(interval * 1.2))`
       - `q === 4` (Good): `round(interval * EF)`
       - `q === 5` (Easy): `round(interval * EF * 1.3)`
     - `repetition += 1`
3. **Deterministic Fuzzing & Clamping (`calculateDeterministicFuzz`)**:
   - If `interval < 7`, fuzz is `0`.
   - Otherwise, compute 32-bit signed polynomial hash of `seed` (`cardId` or `${repetition}-${interval}-${yyyy-MM-dd}`):
     `hash = (hash << 5) - hash + charCode` (wrapped with `| 0`).
   - Normalize: `factor = (((abs(hash) % 1000) / 1000) - 0.5) * 0.10` (range `[-0.05, +0.05]`).
   - `interval = min(maxInterval, max(1, interval + round(interval * factor)))`.
4. **Due Check (`isCardDue`)**: Checks `Date.parse(nextReviewAt) <= ref.getTime()` first, then `nextReviewDate <= todayStr`.

---

## 2. Break Engine & Offline Audio Synthesizer

### 2.1 Ergonomic Break Engine (`desktop-app/src/utils/breakEngine.ts`)
- `DEFAULT_BREAK_SETTINGS`:
  - `eyeCare2020Enabled: true` (`eyeCareIntervalSeconds = 1200` / 20m $\rightarrow$ 20s break)
  - `continuousFocus50Enabled: true` (`focusIntervalSeconds = 3000` / 50m $\rightarrow$ 300s / 5m break)
  - `postureStretch90Enabled: true` (`postureIntervalSeconds = 5400` / 90m $\rightarrow$ 120s / 2m break)
- **Suppression Rules** (`shouldBreak(state: BreakEvaluationState)`):
  1. `idleMs > 120_000` (2 min AFK) $\rightarrow$ suppressed (`"User is AFK/idle"`)
  2. `inPomodoroBreak === true` $\rightarrow$ suppressed
  3. `dndEnabled === true` $\rightarrow$ suppressed
  4. `isFullscreenVideo === true` $\rightarrow$ suppressed
- **Trigger Priority Hierarchy** (evaluated when `continuousSeconds >= interval && continuousSeconds % interval < 3`):
  1. `posture_stretch` (90m, `durationSeconds: 120`)
  2. `continuous_focus` (50m, `durationSeconds: 300`)
  3. `eye_care` (20m, `durationSeconds: 20`)

### 2.2 Web Audio Synthesizer (`desktop-app/src/utils/audioSynthesizer.ts` & `SettingsPage.tsx`)
- `AmbientAudioEngine` (`audioEngine` singleton) — zero MP3 assets, 100% offline:
  1. **Binaural Beats** (`toggleBinaural(enable, beatFreq = 10, baseFreq = 200)`):
     - `ChannelMergerNode(2)`: Left `OscillatorNode` (`sine`, `200 Hz`) $\rightarrow$ ch 0; Right `OscillatorNode` (`sine`, `200 + 10 = 210 Hz`) $\rightarrow$ ch 1; `GainNode` default `binauralVol = 0.3`.
  2. **Pink Noise Soundscapes** (`toggleNoise(enable, mode = "rain")`):
     - Generates 5-second mono `AudioBuffer` (`sampleRate * 5`) using Paul Kellet's pink noise 7-pole IIR filter (`b0..b6` coefficients, scaled `* 0.11`).
     - Loops through `BiquadFilterNode` per mode:
       - `"forest"`: `bandpass`, `2400 Hz`, `Q = 1.5`
       - `"lofi"` / `"coffee"`: `lowpass`, `450 Hz`
       - `"white_noise"` / `"river"`: `bandpass`, `1400 Hz`, `Q = 0.8`
       - `"rain"` (default): `lowpass`, `850 Hz`
     - Default `noiseVol = 0.2`.
  3. **Deep Space Drone** (`toggleSpaceDrone(enable)`):
     - Carrier `sine` oscillator at `65 Hz`, modulated by `0.2 Hz` `sine` LFO with `lfoGain = 5` connected to `osc.frequency`; default `spaceVol = 0.25`.
  4. **Harmonic Chime** (`SettingsPage.tsx` `playSynthesizedChime`):
     - `sine` oscillator ramping exponentially from `587.33 Hz` (D5) to `880.00 Hz` (A5) over `0.15s`, gain decaying from `0.09` to `0.001` over `0.45s`.
- **Rust Port Note**: Replicate via `rodio` / `cpal` procedural sample iterators or keep Web Audio in Tauri WebView.

---

## 3. Focus Score (`desktop-app/src/utils/focusScore.ts`)

- `calculateFocusScore(factors: FocusScoreFactors) -> FocusScoreBreakdown` (score `0..100`, grade `"A+" | "A" | "B" | "C" | "D"`).
- **Zero-Activity Guard**: If `studyMinutes <= 0 && completedSessions <= 0`, returns `score: 0, grade: "D"`.
- **Dynamic Weight Re-Normalization** (never fabricates untracked metrics):
  - **4-Component Model** (`breakAdherenceCount !== null`):
    - `focusTimePoints = min(45, round(studyMinutes / 4))` (180m = 45 pts)
    - `completionPoints`: if `totalPlannedSessions > 0`, `round(min(1, completedSessions / totalPlannedSessions) * 30)`; else if `completedSessions > 0`, `25`
    - `breakAdherencePoints = min(25, breakAdherenceCount * 5)`
  - **Re-Normalized 2-Component Model** (`breakAdherenceCount === null`):
    - `focusTimePoints = min(60, round(studyMinutes / 3))` (180m = 60 pts)
    - `completionPoints`: if `totalPlannedSessions > 0`, `round(min(1, completedSessions / totalPlannedSessions) * 40)`; else if `completedSessions > 0`, `35`
- **Distraction Penalty** (if `distractionSeconds !== null`):
  - `distractionPenalty = max(-20, -floor(round(distractionSeconds / 60) / 3))`
- **Final Score & Grade**: `score = clamp(0, 100, positiveSubtotal + (distractionPenalty || 0))`; `>=90: A+`, `>=80: A`, `>=65: B`, `>=50: C`, `<50: D`.

---

## 4. App Categorizer, Review Generator & Insight Engine

### 4.1 `appCategorizer.ts`
- `classifyApplication(appName, windowTitle, customOverrides?) -> AppCategory` (`"study" | "browser" | "social" | "entertainment" | "system"`):
  1. `customOverrides[cleanApp]` / `customOverrides[appName]` (highest priority).
  2. `isSelfApp` (`electron`, `flowtrack`, `flowtrack pro`, `study tracker`) $\rightarrow$ `"system"`.
  3. Dedicated sets: `ENTERTAINMENT_PROCESSES` $\rightarrow$ `SOCIAL_PROCESSES` $\rightarrow$ `STUDY_PROCESSES`.
  4. `BROWSER_PROCESSES` (or `"web-portal-browser"`): inspects `windowTitle` for `youtube` + `STUDY_KEYWORDS` (`"study"` vs `"entertainment"`), social domains (`instagram`, `facebook`, `twitter`, `x.com`, `linkedin`), `ENTERTAINMENT_KEYWORDS`, `STUDY_KEYWORDS`, else `"browser"`.
  5. Non-browser with `STUDY_KEYWORDS` in title $\rightarrow$ `"study"`, else `"system"`.

### 4.2 `reviewGenerator.ts` & `insightEngine.ts`
- `generateMarkdownReview(data: ReviewReportData)`: Outputs GFM daily/weekly standup with completed tasks, coding languages/workspaces, subject breakdown, SM-2 stats, and next priorities.
- `generateInsights(sessions, subjects)`: Computes peak focus hour (24-hour bucket histogram), neglected subjects (0s in last 7 days), and daily consistency recommendations (`0s` $\rightarrow$ `"Start Small"`, `> 14400s` / 4h $\rightarrow$ `"Zen Reminder"`).

---

## 5. Infinite Whiteboard & Sticky Board (`FabricWhiteboard.tsx` & `boardMath.ts`)

### 5.1 `FabricWhiteboard.tsx` (Fabric.js v6/v7 Engine)
- **Tools (16)**: `select` (`V`), `lasso` (`Q`), `pan` (`H`), `pen` (`P`), `marker` (`M`), `laser` (`X`, fading trail `LASER_MS = 900`, no history noise), `eraser` (`E`), `rect`, `ellipse`, `diamond`, `triangle`, `cloud`, `line`, `arrow`, `text`, `note`.
- **Canvas Constants**: `GRID = 20`, `MAX_HIST = 60` (undo/redo), `AUTOSAVE_MS = 500`, `MIN_ZOOM = 0.08`, `MAX_ZOOM = 8`, `DEFAULT_STORAGE_KEY = "excalidraw_board_v1"`.
- **Themes (7)**: `midnight`, `graph`, `oled`, `chalkboard`, `blueprint`, `white`, `paper` (`gtype: "dots" | "lines" | "none"`).
- **Fonts (14)** & **Note Palettes (7)** (`NOTE_PALETTES`: `yellow`, `peach`, `pink`, `purple`, `cyan`, `mint`, `dark`).
- **Custom `StickyNoteBox` Class**:
  - Extends `fabric.Textbox` with `static type = "StickyNoteBox"`, registered via `fabric.classRegistry.setClass(StickyNoteBox, "StickyNoteBox")` and `"stickyNote"`.
  - Enforces `minHeight = 180` in `initDimensions()` and `_renderBackground()`, padded bounds in `_getNonTransformedDimensions()`, rounded card (`r = 14`), and drop shadow (`rgba(0,0,0,0.22)`, `shadowBlur: 16`, `shadowOffsetY: 6`).
- **Orphan Cleanup & Anti-Collision Staggering**:
  - `addText` attaches `editing:exited` & `deselected` listeners that remove the object if text is empty or still `"Type text here"`.
  - `addNote` checks existing object bounding rects; if `abs(b.left - targetX) < 40 && abs(b.top - targetY) < 40`, staggers by `(+32, +32)` and clamps below the floating toolbar (`barH + 24`).
- **Sketchy Hand-Drawn Mode & Hachure Fills**:
  - `WhiteboardSloppiness`: `"architect"` (`0.6`), `"artist"` (`1.0`), `"cartoonist"` (`2.6`) roughness multipliers driving `getSketchyRectPath`, `getSketchyDiamondPath`, `getSketchyTrianglePath`, `getSketchyCloudPath`, `getSketchyEllipsePath`, `getSketchyLinePath`, and `arrowPathD`.
  - `WhiteboardFillStyle`: `"solid" | "hachure"` (`createHachurePattern(color, gap = 8, lineWidth = 1.5)`).
- **Multi-Slide Deck**: Persisted at `${storageKey}_slides_v1` as `{ id, title, json }[]` with `switchSlide`.

### 5.2 `boardMath.ts` (StudyNotesBoard Math)
- `snapToGrid(val, step = 16)`: `Math.round(val / step) * step`.
- `isInsideMarquee(note, marquee)`: AABB intersection test (default note `w = 260, h = 200`).
- `moveFrameAndChildren(notes, frame, dx, dy)`: Translates frame and all notes where `note.frameId === frame.id`.
- `cleanupBoardConnectors(connectors, deletedNoteIds)`: Filters out dangling connectors.
- `getNotesInReadingOrder(notes)`: Sorts top-to-bottom (`|yA - yB| < 40` treated as same row), then left-to-right.
- `generateBoardTemplate(templateKey, subjectName)`: Generates deterministic `"cornell"`, `"feynman"`, `"lectureSummary"`, or `"examRevision"` layouts.
- `calculateAlignment`, `calculateDistribution`, and ray-casting `isPointInPolygon`.

---

## 6. MindMap Portal Studio (`MindMapPage.tsx` & `mindmapGraph.ts`)

- **Portal Mounting**: Renders via `createPortal(..., document.body)` to bypass CSS `transform` containing-block traps.
- **5 Node Geometries (`NODE_SHAPES`)**: `rounded` (Pill Capsule), `rectangle` (Sharp Box), `diamond` (Diamond Rhombus), `hexagon` (Hexagon), `cloud` (Idea Cloud).
- **4 Branch Auto-Color Themes (`BRANCH_THEMES`)**:
  - `spectrum` (`🌈 Neon Spectrum`, 8 colors)
  - `ocean` (`🌊 Electric Ocean`, 6 colors)
  - `forest` (`🌲 Emerald Forest`, 6 colors)
  - `sunset` (`🌅 Sunset Rose`, 6 colors)
- **6 Edge Curve Styles (`MindMapCurveStyle`)**: `curved`, `flowchart` (with `#mindmap-arrow`), `straight`, `rounded`, `bracket`, `fishbone`.
- **Graph Safety & Layout (`mindmapGraph.ts`)**:
  - `wouldCreateCycle(nodes, draggedId, targetParentId)`: Walks ancestor chain with visited set to block self-parenting and descendant cycles.
  - `removeNodeAndDescendants` + `cleanupRelationships`: Cascading subtree delete + cross-link cleanup.
  - `calculateTreeLayout(nodes, mode)`: `"balanced"` (splits root children left/right, `horizontalGap = 240`, `verticalGap = 70`), `"right-only"`, and `"tree"` (vertical top-to-bottom, `levelHeight = 120`, `nodeWidth = 180`).
  - `calculateDownscaleDimensions(w, h, maxDimension = 256)`: Enforces Low-RAM invariant (`<= 256px` longest side, `<= 200 KB` dataURL).
- **Mini-Map Radar & Focus Mode**: `showMiniMap` floating radar navigator + `Ctrl+Shift+F` Focus Branch mode dimming non-branch nodes/edges to `0.15` opacity.

---

## 7. Mermaid & Native LaTeX-to-MathML

### 7.1 Mermaid Pipeline (`desktop-app/src/utils/mermaidHelper.ts`)
1. `extractMermaidCode(raw)`: Strips BOM/CRLF, extracts fenced ```` ```mermaid ```` or inline fence, locates first line matching `MERMAID_KEYWORDS` (26 keywords: `flowchart`, `graph`, `sequenceDiagram`, `classDiagram-v2`, `stateDiagram-v2`, `erDiagram`, `gantt`, `mindmap`, `C4Context`, `sankey-beta`, `xychart-beta`, etc.), and trims trailing prose.
2. `sanitizeMermaidLabels(code)`: Repairs class diagram `note right/left of X:` syntax and auto-quotes node/edge labels containing `()[ ]{}"#;`.
3. `buildFallbackMermaid(topic)`: Deterministic valid Mermaid diagram when offline or AI returns prose.
4. `renderMermaidToSvg(code)`: Renders with `htmlLabels: false` (native SVG `<text>` for HTML5 canvas safety), sanitizes via `DOMPurify`, and normalizes explicit `width`/`height`/`xmlns` from `viewBox` (`normalizeMermaidSvg`).
5. `renderMermaidToPngDataUrl(code, scale = 2)`: Rasterizes normalized SVG onto `2x` DPR canvas with `1500ms` safety timeout.

### 7.2 Native LaTeX-to-MathML (`desktop-app/src/utils/latexToMathML.ts`)
- Zero external dependencies, zero CDN fonts, never throws (`latexToMathML(latex, displayMode)`).
- Supports:
  - `GREEK_MAP` (33 lowercase/uppercase Greek letters), `SYMBOL_MAP` (42 math operators/arrows/integrals/set symbols), `FUNCTION_NAMES` (24 trig/log/limit functions).
  - Recursive `\frac{num}{den}` $\rightarrow$ `<mfrac>`, `\sqrt[n]{x}` $\rightarrow$ `<mroot>`, `\sqrt{x}` $\rightarrow$ `<msqrt>`, `\left`/`\right` fences, `\text`/`\mathrm`/`\mathbf` $\rightarrow$ `<mtext>`.
  - Subscript/superscript binding (`_`, `^`, and combined `x_i^2` $\rightarrow$ `<msubsup>`).
  - Unsupported commands render as safe inline amber fallback chips instead of throwing.

---

## 8. AI Client & Live Model Fetcher (`aiClient.ts` & `aiModelFetcher.ts`)

- **Transport (`universalAiFetch`)**: In desktop mode, routes via IPC `secure-proxy-fetch` to bypass CORS; in browser mode, falls back to `window.fetch`.
- **23 Supported Providers**:
  - `local_rules` (offline), `gemini` (`generativelanguage.googleapis.com`), `groq`, `openrouter`, `sambanova`, `cerebras`, `deepseek`, `github_models`, `huggingface`, `together`, `deepinfra`, `novita`, `hyperbolic`, `fireworks`, `cohere`, `perplexity`, `mistral`, `grok`, `openai`, `cloudflare`, `ollama` (`http://localhost:11434`), `lmstudio` (`http://localhost:1234`), `custom`.
- **Intent-Aware Offline Fallback (`AIIntent = "text" | "markdown" | "mermaid"`)**:
  - `"mermaid"` $\rightarrow$ `buildFallbackMermaid(prompt)` (never returns Markdown prose).
  - `"markdown"` $\rightarrow$ structured 6-section revision card scaffold.
  - `"text"` $\rightarrow$ topic-matched academic summary (Java, Python, DSA, or generic).
- **Live Model Discovery (`fetchLiveModels`)**: Queries provider `/models` (or Ollama `/api/tags`), filters out audio/whisper/embedding/moderation models, sorts priority models first (and `:free` models first on OpenRouter), and falls back to `FALLBACK_MODELS`.

---

## 9. Local OCR Engine (`desktop-app/src/utils/ocrEngine.ts`)

- **Opt-In Privacy Gate**: `isOcrEnabled()` reads `flowtrack_ocr_enabled` from `localStorage` (defaults to `false`).
- **Secret Redaction (`sanitizeOcrText`)**: Redacts `(bearer|token|key|secret|password|passwd) [: =] ...` $\rightarrow$ `[REDACTED_SECRET]` and `>=32`-char alphanumeric tokens $\rightarrow$ `[REDACTED_HASH]`.
- **Text & Canvas Preprocessing**:
  - `cleanExtractedText`: De-hyphenates line-wrapped words (`micro-\nprocessor` $\rightarrow$ `microprocessor`) and normalizes whitespace.
  - `preprocessCanvasForOcr(canvas, contrastVal = 45, thresholdVal = 145)`: Luminosity grayscale (`0.299R + 0.587G + 0.114B`), contrast stretch, and binary thresholding (`0` or `255`).
- **Persistence**: `recordOcrEntry` stores only sanitized text (`OcrEntry` in `db.ocrEntries`), **never** raw screenshot buffers.

---

## 10. App & Website Blocker (`blockMatch.ts` & `AppBlockingPanel.tsx`)

- **System Protection (`SYSTEM_DENY_LIST`)**: 19 protected processes (`explorer`, `applicationframehost`, `dwm`, `csrss`, `winlogon`, `services`, `lsass`, `svchost`, `electron`, `flowtrackpro`, `flowtrack`, `taskmgr`, `regedit`, `cmd`, `powershell`, `windowsterminal`, `system`, `idle`, `systemsettings`) can never be matched/killed.
- **Process Matching (`matchApp`)**: Exact normalized match (`cleanProc === cleanTarget`) or helper prefix (`cleanProc.startsWith(cleanTarget + "." | "-")`) — eliminates false-positive substring kills.
- **Website Matching (`matchWebsite`)**: Checks `BROWSER_PROCESSES` (`chrome`, `msedge`, `firefox`, `brave`, `opera`, `vivaldi`, `safari`, `chromium`, `arc`) window titles with boundary regex for domain/brand (`>= 4` chars), or direct substring in `isWebview` mode.
- **Schedule Evaluation (`isRuleScheduleActive`)**: Supports `"always"`, `"study_hours"` (active when timer is running & unpaused), and `"custom"` (`HH:mm` daytime and overnight wrap-around windows, e.g., `22:00`–`04:00`).

---

## 11. 3-Slot LRU WebPortals, Security & Download Manager

- **3-Slot Persistent LRU Pool (`WebPortalsPage.tsx`)**:
  - Tracks `lruOrder: string[]` updated on `activeTabId` change.
  - `lruPool = activeFirst.slice(0, 3)` — at most 3 `<webview>` instances are mounted in the DOM; inactive pooled tabs use `display: none` for `0ms` instant switching without WebContents thrashing.
- **Security (`desktop-app/src/utils/security.ts`)**:
  - `sanitizeSafeUrl(rawUrl, fallback = "about:blank")`: Allows only `http:`, `https:`, `blob:`, and `local-media://`; rejects `javascript:`, `data:`, `vbscript:`.
  - `getSafeYoutubeId` & `getSafeYoutubeEmbedUrl`: Strictly validates 11-character YouTube IDs (`/^[a-zA-Z0-9_-]{11}$/`) and embeds via `https://www.youtube-nocookie.com/embed/...`.
  - `isSafeStudyFile`: Whitelists `.pdf`, `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.mp4`, `.webm`, `.ogg`, `.mp3`, `.wav`, `.m4a`.
- **Download Manager (`desktop-app/src/utils/downloadManager.ts`)**:
  - `DownloadManager.downloadReport(format, sessions, subjects, onProgress)` throttled via `downloadThrottler.canDownload()`, supporting `"pdf"` (`window.print()`), `"csv"`, `"json"`, and self-contained `"html"` reports.
