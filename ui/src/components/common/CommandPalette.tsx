import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Command } from "cmdk";
import {
  Search,
  Timer,
  Play,
  Pause,
  PlusCircle,
  ArrowRight,
  Home,
  ClipboardList,
  Globe2,
  CalendarClock,
  FileText,
  ScanText,
  Palette,
  PenTool,
  Brain,
  Sparkles,
  BarChart2,
  ShieldCheck,
  Monitor,
  Award,
  History,
  Calendar,
  Target,
  Book,
  HelpCircle,
  Settings,
  PictureInPicture2,
  Database,
  Check,
  X,
} from "lucide-react";
import { db } from "@/lib/db";
import { isTauriRuntime, tauriInvoke } from "@/lib/tauriBridge";
import { useAppStore, type AppState } from "@/store/useAppStore";
import type { Task } from "@/types/models";

interface PageRouteItem {
  id: string;
  label: string;
  path: string;
  category: "Core" | "Tools" | "Focus" | "Planning" | "Window";
  keywords: string;
  Icon: typeof Home;
}

const ALL_22_PAGES: PageRouteItem[] = [
  { id: "page-dashboard", label: "Dashboard", path: "/dashboard", category: "Core", keywords: "home overview stats", Icon: Home },
  { id: "page-today", label: "Today Tasks", path: "/today", category: "Core", keywords: "todo checklist eisenhower", Icon: ClipboardList },
  { id: "page-timer", label: "Study Timer", path: "/timer", category: "Core", keywords: "pomodoro flowtime stopwatch focus", Icon: Timer },
  { id: "page-web-portals", label: "Web Browser", path: "/web-portals", category: "Core", keywords: "portals youtube study browser", Icon: Globe2 },
  { id: "page-scheduler", label: "AI Scheduler", path: "/scheduler", category: "Tools", keywords: "plan schedule calendar", Icon: CalendarClock },
  { id: "page-notes-board", label: "Notes Board", path: "/notes-board", category: "Tools", keywords: "sticky notes kanban board", Icon: FileText },
  { id: "page-study-workspace", label: "PDF / OCR Reader", path: "/study-workspace", category: "Tools", keywords: "pdf ocr notes reader", Icon: ScanText },
  { id: "page-mind-map", label: "Mind Maps", path: "/mind-map", category: "Tools", keywords: "diagram graph nodes", Icon: Palette },
  { id: "page-whiteboard", label: "Whiteboard", path: "/whiteboard", category: "Tools", keywords: "canvas draw sketch excalidraw", Icon: PenTool },
  { id: "page-flashcards", label: "SRS Flashcards", path: "/flashcards", category: "Tools", keywords: "anki sm2 spaced repetition", Icon: Brain },
  { id: "page-ai", label: "AI Assistant", path: "/ai", category: "Tools", keywords: "chat llm tutor", Icon: Sparkles },
  { id: "page-analytics", label: "Analytics", path: "/analytics", category: "Focus", keywords: "charts heatmap csv git digest", Icon: BarChart2 },
  { id: "page-blocker", label: "Focus Blocker", path: "/blocker", category: "Focus", keywords: "block apps shield", Icon: ShieldCheck },
  { id: "page-app-tracking", label: "App Tracking", path: "/app-tracking", category: "Focus", keywords: "activitywatch wakatime screen time", Icon: Monitor },
  { id: "page-achievements", label: "Achievements", path: "/achievements", category: "Focus", keywords: "badges streaks xp", Icon: Award },
  { id: "page-history", label: "History", path: "/history", category: "Focus", keywords: "sessions log past", Icon: History },
  { id: "page-calendar", label: "Calendar", path: "/calendar", category: "Planning", keywords: "month week schedule", Icon: Calendar },
  { id: "page-exams", label: "Exam Countdown", path: "/exams", category: "Planning", keywords: "tests deadlines", Icon: Target },
  { id: "page-subjects", label: "Subjects", path: "/subjects", category: "Planning", keywords: "courses topics", Icon: Book },
  { id: "page-guide", label: "Guide", path: "/guide", category: "Planning", keywords: "help docs shortcuts", Icon: HelpCircle },
  { id: "page-settings", label: "Settings", path: "/settings", category: "Planning", keywords: "preferences backup sync theme", Icon: Settings },
  { id: "page-pip", label: "PiP Mini Timer", path: "/pip-widget", category: "Window", keywords: "floating picture in picture", Icon: PictureInPicture2 },
];

interface FtsSearchHit {
  id: string;
  kind: string;
  title: string;
  body?: string;
  snippet?: string;
}

export function CommandPalette() {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [ftsHits, setFtsHits] = useState<FtsSearchHit[]>([]);
  const [quickTaskSuccess, setQuickTaskSuccess] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const navigate = useNavigate();

  const timer = useAppStore((s: AppState) => s.timer);
  const subjects = useAppStore((s: AppState) => s.subjects);
  const pauseSession = useAppStore((s: AppState) => s.pauseSession);
  const resumeSession = useAppStore((s: AppState) => s.resumeSession);
  const createSession = useAppStore((s: AppState) => s.createSession);

  // Global keyboard shortcuts (Ctrl+K, Ctrl+Shift+Space) and custom pulseforge:quick-capture event
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const isCtrlK = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k";
      const isCtrlShiftSpace = e.ctrlKey && e.shiftKey && e.code === "Space";

      if (isCtrlK) {
        e.preventDefault();
        setOpen((prev) => !prev);
      } else if (isCtrlShiftSpace) {
        e.preventDefault();
        setOpen(true);
      } else if (e.key === "Escape" && open) {
        setOpen(false);
      }
    };

    const handleQuickCapture = () => {
      setOpen(true);
    };

    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("pulseforge:quick-capture", handleQuickCapture);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("pulseforge:quick-capture", handleQuickCapture);
    };
  }, [open]);

  useEffect(() => {
    if (open) {
      setQuickTaskSuccess(null);
      setTimeout(() => inputRef.current?.focus(), 20);
    } else {
      setQuery("");
      setFtsHits([]);
    }
  }, [open]);

  // FTS5 search via Tauri with local Dexie fallback
  useEffect(() => {
    const trimmed = query.trim();
    if (!open || trimmed.length < 2) {
      setFtsHits([]);
      return;
    }

    let cancelled = false;
    const timerId = setTimeout(() => {
      void (async () => {
        // 1. Try Tauri SQLite FTS5 if running in Tauri
        if (isTauriRuntime()) {
          try {
            const hits = await tauriInvoke<FtsSearchHit[]>("search_fts5", {
              query: trimmed,
              limit: 8,
            });
            if (!cancelled && Array.isArray(hits) && hits.length > 0) {
              setFtsHits(hits);
              return;
            }
          } catch {
            // Fall through to local Dexie search
          }
        }

        // 2. Local Dexie fallback across tasks, notes, subjects, flashcards
        const q = trimmed.toLowerCase();
        const localHits: FtsSearchHit[] = [];

        try {
          const [tasks, notepadDocs, mindMaps] = await Promise.all([
            db.tasks?.toArray().catch(() => []) ?? [],
            db.notepadDocs?.toArray().catch(() => []) ?? [],
            db.mindMaps?.toArray().catch(() => []) ?? [],
          ]);

          for (const s of subjects) {
            if (s.name.toLowerCase().includes(q)) {
              localHits.push({ id: `subj-${s.id}`, kind: "subject", title: s.name, body: "Subject" });
            }
          }
          for (const t of tasks) {
            if (t.title.toLowerCase().includes(q)) {
              localHits.push({ id: `task-${t.id}`, kind: "task", title: t.title, body: `${t.estimatedMinutes}m • ${t.status}` });
            }
          }
          for (const n of notepadDocs) {
            const title = n.title || "";
            const content = n.content || "";
            if (title.toLowerCase().includes(q) || content.toLowerCase().includes(q)) {
              localHits.push({ id: `note-${n.id}`, kind: "note", title: title || "Untitled Note", body: content.slice(0, 70) });
            }
          }
          for (const mm of mindMaps) {
            const title = mm.title || "";
            if (title.toLowerCase().includes(q)) {
              localHits.push({ id: `mm-${mm.id}`, kind: "mindmap", title, body: "Mind Map" });
            }
          }
        } catch {}

        if (!cancelled) {
          setFtsHits(localHits.slice(0, 8));
        }
      })();
    }, 140);

    return () => {
      cancelled = true;
      clearTimeout(timerId);
    };
  }, [open, query, subjects]);

  const handleNavigate = (path: string) => {
    setOpen(false);
    navigate(path);
  };

  const handleToggleTimer = async () => {
    setOpen(false);
    if (timer.activeSessionId) {
      if (timer.isPaused) {
        await resumeSession();
      } else {
        await pauseSession();
      }
    } else {
      const defaultSubject = subjects[0];
      const now = new Date();
      const end = new Date(now.getTime() + 25 * 60 * 1000);
      await createSession({
        subjectId: defaultSubject?.id ?? "general",
        startTime: now.toISOString(),
        endTime: end.toISOString(),
        colorTag: defaultSubject?.color ?? "#22d3ee",
        notes: "Quick Focus Session",
        tags: [],
      });
      navigate("/timer");
    }
  };

  const handleQuickAddTask = async (titleText: string) => {
    const cleanTitle = titleText.replace(/^add task:\s*/i, "").trim();
    if (!cleanTitle) return;

    const newTask: Task = {
      id: `task-${Date.now()}`,
      title: cleanTitle,
      subjectId: subjects[0]?.id,
      estimatedMinutes: 25,
      actualMinutes: 0,
      status: "todo",
      priority: "medium",
      createdAt: new Date().toISOString(),
    };

    try {
      await db.tasks.add(newTask);
      window.dispatchEvent(new CustomEvent("data-imported"));
      setQuickTaskSuccess(`Added "${cleanTitle}" to Today Tasks`);
      setQuery("");
      setTimeout(() => {
        setQuickTaskSuccess(null);
      }, 2200);
    } catch {}
  };

  const hitDestination = (kind: string): string => {
    switch (kind.toLowerCase()) {
      case "task":
        return "/today";
      case "note":
        return "/study-workspace";
      case "flashcard":
        return "/flashcards";
      case "mindmap":
        return "/mind-map";
      case "subject":
        return "/subjects";
      default:
        return "/dashboard";
    }
  };

  const timerLabel = useMemo(() => {
    if (!timer.activeSessionId) return "Start Quick 25m Focus Session";
    return timer.isPaused ? "Resume Active Focus Timer" : "Pause Active Focus Timer";
  }, [timer.activeSessionId, timer.isPaused]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-[100] flex items-start justify-center bg-slate-950/75 pt-[12vh] px-4 backdrop-blur-sm"
      onClick={() => setOpen(false)}
    >
      <div
        className="w-full max-w-2xl overflow-hidden rounded-2xl border border-white/15 bg-slate-900/95 shadow-2xl shadow-black/60"
        onClick={(e) => e.stopPropagation()}
      >
        <Command
          className="flex flex-col"
          shouldFilter={true}
          loop
        >
          <div className="flex items-center gap-3 border-b border-white/10 px-4 py-3">
            <Search className="h-4 w-4 shrink-0 text-cyan-400" />
            <Command.Input
              ref={inputRef}
              value={query}
              onValueChange={setQuery}
              placeholder="Jump to any of 22 pages, search FTS5, toggle timer, or type a task..."
              className="w-full bg-transparent text-sm text-white placeholder-slate-400 outline-none"
            />
            <button
              type="button"
              onClick={() => setOpen(false)}
              className="rounded-lg p-1 text-slate-400 hover:bg-white/10 hover:text-white"
              title="Close (Esc)"
            >
              <X className="h-4 w-4" />
            </button>
          </div>

          {quickTaskSuccess && (
            <div className="flex items-center gap-2 border-b border-emerald-500/20 bg-emerald-500/10 px-4 py-2 text-xs font-semibold text-emerald-300">
              <Check className="h-3.5 w-3.5" />
              <span>{quickTaskSuccess}</span>
            </div>
          )}

          <Command.List className="pretty-scrollbar max-h-[58vh] overflow-y-auto p-2 space-y-2">
            <Command.Empty className="py-6 text-center text-xs text-slate-400">
              No matching command or page. Press Enter on &ldquo;Quick-Add Task&rdquo; to capture it.
            </Command.Empty>

            {/* Quick Actions */}
            <Command.Group
              heading="Quick Actions"
              className="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400"
            >
              <Command.Item
                value={`toggle timer ${timerLabel}`}
                onSelect={() => void handleToggleTimer()}
                className="mt-1 flex cursor-pointer items-center justify-between rounded-xl px-3 py-2.5 text-xs font-medium text-slate-200 aria-selected:bg-cyan-500/15 aria-selected:text-cyan-200"
              >
                <div className="flex items-center gap-2.5">
                  {timer.activeSessionId && !timer.isPaused ? (
                    <Pause className="h-4 w-4 text-amber-400" />
                  ) : (
                    <Play className="h-4 w-4 text-emerald-400" />
                  )}
                  <span>{timerLabel}</span>
                </div>
                <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-slate-400">Timer</span>
              </Command.Item>

              {query.trim().length > 0 && (
                <Command.Item
                  value={`add task ${query}`}
                  onSelect={() => void handleQuickAddTask(query)}
                  className="mt-1 flex cursor-pointer items-center justify-between rounded-xl px-3 py-2.5 text-xs font-medium text-emerald-200 bg-emerald-500/10 border border-emerald-500/20 aria-selected:bg-emerald-500/20"
                >
                  <div className="flex items-center gap-2.5">
                    <PlusCircle className="h-4 w-4 text-emerald-400" />
                    <span>Quick-Add Task: &ldquo;{query.trim()}&rdquo;</span>
                  </div>
                  <span className="rounded bg-emerald-500/20 px-1.5 py-0.5 text-[10px] text-emerald-300">25m • Todo</span>
                </Command.Item>
              )}
            </Command.Group>

            {/* FTS5 / Local Knowledge Search */}
            {ftsHits.length > 0 && (
              <Command.Group
                heading="Search Results (FTS5)"
                className="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400"
              >
                {ftsHits.map((hit) => (
                  <Command.Item
                    key={hit.id}
                    value={`${query} ${hit.title} ${hit.kind} ${hit.body ?? ""}`}
                    onSelect={() => handleNavigate(hitDestination(hit.kind))}
                    className="mt-1 flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 text-xs text-slate-200 aria-selected:bg-indigo-500/20 aria-selected:text-white"
                  >
                    <div className="flex items-center gap-2.5 min-w-0">
                      <Database className="h-3.5 w-3.5 shrink-0 text-indigo-400" />
                      <div className="truncate">
                        <span className="font-semibold">{hit.title}</span>
                        {(hit.snippet || hit.body) && (
                          <span className="ml-2 text-[11px] text-slate-400">
                            {hit.snippet || hit.body}
                          </span>
                        )}
                      </div>
                    </div>
                    <span className="ml-2 shrink-0 rounded bg-white/10 px-1.5 py-0.5 text-[10px] uppercase text-slate-400">
                      {hit.kind}
                    </span>
                  </Command.Item>
                ))}
              </Command.Group>
            )}

            {/* 22-Page Navigation */}
            <Command.Group
              heading={`Pages (${ALL_22_PAGES.length})`}
              className="px-2 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400"
            >
              {ALL_22_PAGES.map((page) => {
                const PageIcon = page.Icon;
                return (
                  <Command.Item
                    key={page.id}
                    value={`${page.label} ${page.category} ${page.keywords} ${page.path}`}
                    onSelect={() => handleNavigate(page.path)}
                    className="mt-0.5 flex cursor-pointer items-center justify-between rounded-xl px-3 py-2 text-xs font-medium text-slate-200 aria-selected:bg-white/10 aria-selected:text-white"
                  >
                    <div className="flex items-center gap-2.5">
                      <PageIcon className="h-3.5 w-3.5 text-cyan-400" />
                      <span>{page.label}</span>
                    </div>
                    <div className="flex items-center gap-2">
                      <span className="text-[10px] text-slate-500">{page.category}</span>
                      <ArrowRight className="h-3 w-3 text-slate-500" />
                    </div>
                  </Command.Item>
                );
              })}
            </Command.Group>
          </Command.List>

          <div className="flex items-center justify-between border-t border-white/10 bg-slate-950/60 px-4 py-2 text-[10px] text-slate-400">
            <div className="flex items-center gap-3">
              <span><kbd className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-slate-300">Ctrl+K</kbd> Toggle</span>
              <span><kbd className="rounded bg-white/10 px-1.5 py-0.5 font-mono text-slate-300">Ctrl+Shift+Space</kbd> Quick Capture</span>
            </div>
            <span>↑↓ Navigate • ↵ Select • Esc Close</span>
          </div>
        </Command>
      </div>
    </div>
  );
}
