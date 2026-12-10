# PulseForge — Use Cases & Real-World Workflows

**PulseForge** is engineered to adapt to multiple deep-work and study workflows without requiring cloud accounts or heavy background RAM.

---

## 1. Exam Preparation & Spaced Repetition (Students)
- **Scenario**: Preparing for competitive exams (GATE, JEE, MCAT, USMLE, University Finals) across multiple subjects.
- **Workflow**:
  1. Create subjects and set target dates in **Exam Countdown** (`ExamCountdownPage`).
  2. Plan daily topics in **Today Tasks** (`TodayTasksPage`) and **Scheduler** (`SchedulerPage`).
  3. Study with **Pomodoro** or **Flowtime** + **Ambient Soundscape Mixer** (40Hz Gamma or Brown Noise) while **20-20-20 Eye Care** protects against screen fatigue.
  4. Capture formulas with **LaTeX-to-MathML** and **Mermaid** diagrams in **Study Notes** (`StudyNotesPage`), or extract text from textbook screenshots via **OCR**.
  5. Convert key concepts into **SM-2 Flashcards** (`FlashcardsPage`) for scientifically timed daily reviews (`I_n = I_{n-1} * EF`).

---

## 2. Software Engineering & Coding Deep Work (Developers)
- **Scenario**: Tracking coding hours across VS Code / JetBrains / Neovim without cloud SaaS trackers.
- **Workflow**:
  1. Enable **WakaTime Loopback Receiver** (`127.0.0.1:7777`) with 1-click `.wakatime.cfg` auto-configuration.
  2. PulseForge's **Win32 Eco-Loop** passively logs active IDE windows (`3.0s` active → `4.5s` reading → `6.0s` AFK) at `< 0.5%` idle CPU.
  3. Open **Analytics** (`AnalyticsPage`) and point the **Local Git Commit Correlator** at your repository to see commits aligned with focus sessions.
  4. Optionally enable **Discord Rich Presence** (`\\.\pipe\discord-ipc-0..9`) with **Privacy Masking** (`"Deep Focus Study Session"`) so friends see you are in deep work without leaking repo/subject names.

---

## 3. Visual Learning & Concept Mapping (Researchers & Creators)
- **Scenario**: Synthesizing papers, system designs, and lecture notes visually.
- **Workflow**:
  1. Build hierarchical knowledge trees in **MindMap** (`MindMapPage`) with 5 node geometries, 4 auto-color themes, and the Mini-Map Radar Navigator.
  2. Sketch diagrams and sticky-note decks on the **Infinite Whiteboard** (`WhiteboardPage`) with multi-slide support and sketchy hand-drawn mode.
  3. Use **`Ctrl+K` Command Palette** + **SQLite FTS5 Search** to jump instantly to any note, task, or tracked session across thousands of records.

---

## 4. Distraction-Free Deep Work (Strict Mode)
- **Scenario**: Eliminating context-switching to social media, YouTube, or chat apps during study blocks.
- **Workflow**:
  1. Configure **App & Website Block Rules** (`AppBlockerPage`) and custom **Regex Categorizer** rules.
  2. Start a Focus Timer — PulseForge's **Strict Mode Blocker** monitors foreground windows in Rust (`pulseforge-tracker`) and flags/minimizes blocked distractions immediately.
  3. If distracted, **CBT Anti-Procrastination Prompts** help you log why and reset into flow.
  4. At the end of the day, generate a **Daily Focus Digest** (Markdown) or export **Raw CSV/JSON** for personal archiving.

---

## 5. Privacy-First, Multi-Device Offline Sync
- **Scenario**: Working offline on a laptop and syncing progress to a desktop without vendor lock-in.
- **Workflow**:
  1. All data lives locally in **SQLite WAL** + **Dexie IndexedDB**.
  2. Export password-protected **AES-256-GCM + PBKDF2-SHA256** (100,000 iterations) encrypted backups anytime.
  3. Optionally connect your own **Supabase** project for **Last-Write-Wins (LWW)** + tombstone deletion sync.
