import { useState, useMemo } from "react";
import { format } from "date-fns";
import { GitCommitHorizontal, FileDown, FileText, Copy, Check, RefreshCw, FolderGit2 } from "lucide-react";
import { Panel } from "@/components/common/Panel";
import { isTauriRuntime, tauriInvoke } from "@/lib/tauriBridge";
import type { StudySession, Subject } from "@/types/models";

interface GitCommitEntry {
  hash: string;
  author: string;
  timestamp: string;
  message: string;
  repo_name?: string;
  repoName?: string;
}

interface GitDigestExportPanelProps {
  sessions: StudySession[];
  subjects: Subject[];
  focusScoreTotal: number;
}

function escapeCsvCell(value: string | number | undefined): string {
  const str = String(value ?? "");
  if (/[",\n\r]/.test(str)) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}

function triggerDownload(filename: string, content: string, mimeType: string): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

export function GitDigestExportPanel({
  sessions,
  subjects,
  focusScoreTotal,
}: GitDigestExportPanelProps) {
  const [repoPath, setRepoPath] = useState<string>(() => {
    try {
      return localStorage.getItem("pulseforge_git_repo_path") || "";
    } catch {
      return "";
    }
  });
  const [commits, setCommits] = useState<GitCommitEntry[]>([]);
  const [scanningGit, setScanningGit] = useState(false);
  const [gitStatus, setGitStatus] = useState<string | null>(null);
  const [digestMarkdown, setDigestMarkdown] = useState<string | null>(null);
  const [copiedDigest, setCopiedDigest] = useState(false);

  const subjectMap = useMemo(() => {
    const map = new Map<string, Subject>();
    for (const s of subjects) map.set(s.id, s);
    return map;
  }, [subjects]);

  const handleScanCommits = async () => {
    const cleanPath = repoPath.trim();
    if (!cleanPath) {
      setGitStatus("Enter a local Git repository path to correlate commits.");
      return;
    }
    try {
      localStorage.setItem("pulseforge_git_repo_path", cleanPath);
    } catch {}

    setScanningGit(true);
    setGitStatus(null);
    try {
      if (isTauriRuntime()) {
        const res = await tauriInvoke<GitCommitEntry[]>("get_git_commits", {
          repoPath: cleanPath,
          sinceDays: 14,
        });
        setCommits(Array.isArray(res) ? res : []);
        if (!res || res.length === 0) {
          setGitStatus("No commits found in the last 14 days for this repository.");
        }
      } else {
        setCommits([]);
        setGitStatus("Git repository scanning requires the PulseForge Desktop (Tauri) runtime.");
      }
    } catch (err) {
      setGitStatus(err instanceof Error ? err.message : "Failed to scan local git commits.");
    } finally {
      setScanningGit(false);
    }
  };

  const handleGenerateDigest = async () => {
    const todayKey = format(new Date(), "yyyy-MM-dd");
    const todaySessions = sessions.filter(
      (s) => format(new Date(s.startTime), "yyyy-MM-dd") === todayKey
    );
    const totalSeconds = todaySessions.reduce((acc, s) => acc + (s.actualSeconds || 0), 0);
    const totalMins = Math.round(totalSeconds / 60);

    if (isTauriRuntime()) {
      try {
        const md = await tauriInvoke<string>("generate_daily_digest_markdown", {
          date: todayKey,
          focusMinutes: totalMins,
          focusScore: focusScoreTotal,
          commitsCount: commits.length,
        });
        if (typeof md === "string" && md.trim().length > 0) {
          setDigestMarkdown(md);
          return;
        }
      } catch {
        // Fall through to local generator
      }
    }

    const bySubject = new Map<string, number>();
    for (const s of todaySessions) {
      const name = subjectMap.get(s.subjectId)?.name ?? "General Study";
      bySubject.set(name, (bySubject.get(name) ?? 0) + (s.actualSeconds || 0));
    }

    const lines: string[] = [
      `# PulseForge Daily Digest — ${todayKey}`,
      "",
      `- **Total Focus Time**: ${Math.floor(totalMins / 60)}h ${totalMins % 60}m (${todaySessions.length} sessions)`,
      `- **Focus Score**: ${focusScoreTotal}/100`,
      `- **Correlated Git Commits**: ${commits.length}`,
      "",
      "## Subject Breakdown",
    ];

    if (bySubject.size === 0) {
      lines.push("- No recorded study sessions yet today.");
    } else {
      for (const [name, secs] of bySubject.entries()) {
        lines.push(`- **${name}**: ${Math.round(secs / 60)}m`);
      }
    }

    if (commits.length > 0) {
      lines.push("", "## Recent Git Commits");
      for (const c of commits.slice(0, 10)) {
        lines.push(`- \`${c.hash.slice(0, 7)}\` ${c.message} _(${c.author})_`);
      }
    }

    setDigestMarkdown(lines.join("\n"));
  };

  const handleExportRawCsv = async () => {
    const todayKey = format(new Date(), "yyyy-MM-dd");
    if (isTauriRuntime()) {
      try {
        const csv = await tauriInvoke<string>("export_raw_csv");
        if (typeof csv === "string" && csv.trim().length > 0) {
          triggerDownload(`pulseforge-activity-${todayKey}.csv`, csv, "text/csv;charset=utf-8;");
          return;
        }
      } catch {
        // Fall through to local CSV generation
      }
    }

    const header = [
      "id",
      "date",
      "subject",
      "startTime",
      "endTime",
      "plannedMinutes",
      "actualSeconds",
      "status",
      "notes",
    ].join(",");

    const rows = sessions.map((s) => {
      const subjectName = subjectMap.get(s.subjectId)?.name ?? s.subjectId;
      return [
        escapeCsvCell(s.id),
        escapeCsvCell(format(new Date(s.startTime), "yyyy-MM-dd")),
        escapeCsvCell(subjectName),
        escapeCsvCell(s.startTime),
        escapeCsvCell(s.endTime ?? ""),
        escapeCsvCell(s.plannedMinutes),
        escapeCsvCell(s.actualSeconds),
        escapeCsvCell(s.status),
        escapeCsvCell(s.notes ?? ""),
      ].join(",");
    });

    triggerDownload(
      `pulseforge-sessions-${todayKey}.csv`,
      [header, ...rows].join("\n"),
      "text/csv;charset=utf-8;"
    );
  };

  const handleCopyDigest = async () => {
    if (!digestMarkdown) return;
    try {
      await navigator.clipboard.writeText(digestMarkdown);
      setCopiedDigest(true);
      setTimeout(() => setCopiedDigest(false), 1800);
    } catch {}
  };

  return (
    <Panel className="space-y-4 border-white/10">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/5 pb-3">
        <div className="flex items-center gap-2.5">
          <div className="h-9 w-9 rounded-xl bg-emerald-500/15 border border-emerald-500/30 flex items-center justify-center text-emerald-400">
            <GitCommitHorizontal className="w-4 h-4" />
          </div>
          <div>
            <h3 className="text-sm font-bold text-white">Git Commit Timeline &amp; Daily Digest / Raw CSV Export</h3>
            <p className="text-[11px] text-slate-400">
              Correlate local Git commits with focus blocks, generate Markdown digests, or export raw CSV telemetry.
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleGenerateDigest()}
            className="flex items-center gap-1.5 rounded-xl bg-indigo-500/20 border border-indigo-400/30 px-3 py-1.5 text-xs font-bold text-indigo-200 hover:bg-indigo-500/30 transition-colors"
          >
            <FileText className="w-3.5 h-3.5" />
            Daily Digest (.md)
          </button>
          <button
            type="button"
            onClick={() => void handleExportRawCsv()}
            className="flex items-center gap-1.5 rounded-xl bg-emerald-500/20 border border-emerald-400/30 px-3 py-1.5 text-xs font-bold text-emerald-200 hover:bg-emerald-500/30 transition-colors"
          >
            <FileDown className="w-3.5 h-3.5" />
            Raw CSV Export
          </button>
        </div>
      </div>

      {/* Git Repo Scanner */}
      <div className="flex flex-col sm:flex-row gap-2">
        <div className="relative flex-1">
          <FolderGit2 className="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={repoPath}
            onChange={(e) => setRepoPath(e.target.value)}
            placeholder="Local Git repository path (e.g. D:\coding project\PulseForge)"
            className="w-full rounded-xl border border-white/10 bg-slate-950/70 pl-9 pr-3 py-2 text-xs text-white placeholder-slate-500 outline-none focus:border-cyan-400/50"
          />
        </div>
        <button
          type="button"
          onClick={() => void handleScanCommits()}
          disabled={scanningGit}
          className="flex items-center justify-center gap-1.5 rounded-xl bg-cyan-500/20 border border-cyan-400/30 px-4 py-2 text-xs font-bold text-cyan-200 hover:bg-cyan-500/30 disabled:opacity-50 transition-colors shrink-0"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${scanningGit ? "animate-spin" : ""}`} />
          {scanningGit ? "Scanning..." : "Scan Git Commits"}
        </button>
      </div>

      {gitStatus && (
        <p className="text-xs text-amber-300/90 bg-amber-500/10 border border-amber-500/20 rounded-xl px-3 py-2">
          {gitStatus}
        </p>
      )}

      {commits.length > 0 && (
        <div className="pretty-scrollbar max-h-56 overflow-y-auto space-y-1.5 pr-1">
          {commits.map((c) => (
            <div
              key={`${c.hash}-${c.timestamp}`}
              className="flex items-center justify-between gap-3 rounded-xl border border-white/10 bg-slate-900/60 px-3 py-2 text-xs"
            >
              <div className="flex items-center gap-2.5 min-w-0">
                <span className="font-mono text-[11px] font-bold text-cyan-400 shrink-0">
                  {c.hash.slice(0, 7)}
                </span>
                <span className="truncate font-medium text-slate-200">{c.message}</span>
              </div>
              <div className="flex items-center gap-2 shrink-0 text-[10px] text-slate-400">
                <span>{c.author}</span>
                <span>•</span>
                <span className="font-mono">{c.timestamp.slice(0, 16).replace("T", " ")}</span>
              </div>
            </div>
          ))}
        </div>
      )}

      {digestMarkdown && (
        <div className="rounded-2xl border border-indigo-500/25 bg-slate-950/80 p-3.5 space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-xs font-bold text-indigo-300">Generated Daily Digest (Markdown)</span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void handleCopyDigest()}
                className="flex items-center gap-1 rounded-lg bg-white/10 px-2.5 py-1 text-[11px] font-semibold text-slate-200 hover:bg-white/15"
              >
                {copiedDigest ? <Check className="w-3 h-3 text-emerald-400" /> : <Copy className="w-3 h-3" />}
                {copiedDigest ? "Copied" : "Copy"}
              </button>
              <button
                type="button"
                onClick={() =>
                  triggerDownload(
                    `pulseforge-digest-${format(new Date(), "yyyy-MM-dd")}.md`,
                    digestMarkdown,
                    "text/markdown;charset=utf-8;"
                  )
                }
                className="flex items-center gap-1 rounded-lg bg-indigo-500/20 px-2.5 py-1 text-[11px] font-semibold text-indigo-200 hover:bg-indigo-500/30"
              >
                <FileDown className="w-3 h-3" />
                Download .md
              </button>
            </div>
          </div>
          <pre className="pretty-scrollbar max-h-48 overflow-y-auto whitespace-pre-wrap font-mono text-[11px] text-slate-300 leading-relaxed">
            {digestMarkdown}
          </pre>
        </div>
      )}
    </Panel>
  );
}
