import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface ElectronIpcAdapter {
  invoke: <T = unknown>(channel: string, args?: unknown) => Promise<T>;
  send: (channel: string, ...args: unknown[]) => void;
  on: (channel: string, listener: (...args: unknown[]) => void) => () => void;
  off: (channel: string, listener: (...args: unknown[]) => void) => void;
  removeListener: (channel: string, listener: (...args: unknown[]) => void) => void;
}

export interface ElectronAPIAdapter extends ElectronIpcAdapter {
  isTauri: boolean;
  isElectron: boolean;
  ipcRenderer: ElectronIpcAdapter;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    electronAPI?: ElectronAPIAdapter;
    electron?: {
      isElectron: boolean;
      isTauri?: boolean;
      ipcRenderer: ElectronIpcAdapter;
    };
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

/**
 * Safe Tauri invoke wrapper with fallback for web/browser or unimplemented commands.
 */
export async function tauriInvoke<T = unknown>(
  command: string,
  args?: Record<string, unknown>,
  fallback?: T
): Promise<T> {
  if (!isTauriRuntime()) {
    if (fallback !== undefined) return fallback;
    throw new Error(`Tauri runtime unavailable for command: ${command}`);
  }
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    if (fallback !== undefined) return fallback;
    throw err;
  }
}

const CHANNEL_TO_COMMAND: Record<string, string> = {
  "get-app-version": "get_app_version",
  "get-data-directory-path": "get_data_directory_path",
  "window-minimize": "window_minimize",
  "window-maximize": "window_maximize",
  "window-close": "window_close",
  "is-window-maximized": "is_window_maximized",
  "focus-main-window": "focus_main_window",
  "toggle-always-on-top": "toggle_always_on_top",
  "open-pip-window": "open_pip_window",
  "sync-timer-state": "sync_timer_state",
  "request-timer-sync": "request_timer_sync",
  "purge-memory": "purge_memory",
  "get-desktop-settings": "get_desktop_settings",
  "save-desktop-settings": "save_desktop_settings",
  "get-active-window": "get_active_window",
  "get-foreground-window": "get_foreground_window",
  "get-idle-time-ms": "get_idle_time_ms",
  "get-activity-log": "get_activity_log",
  "get-tracked-dates": "get_tracked_dates",
  "clear-activity-log": "clear_activity_log",
  "get-eco-loop-status": "get_eco_loop_status",
  "tracking-capability": "tracking_capability",
  "set-focus-session-active": "set_focus_session_active",
  "webview-activity-report": "webview_activity_report",
  "webview-activity-clear": "webview_activity_clear",
  "get-active-webview-domain": "get_active_webview_domain",
  "get-block-rules": "get_block_rules",
  "save-block-rules": "save_block_rules",
  "classify-app": "classify_app",
  "heartbeat-status": "heartbeat_status",
  "heartbeat-get-day": "heartbeat_get_day",
  "heartbeat-stats": "heartbeat_stats",
  "heartbeat-clear": "heartbeat_clear",
  "heartbeat-set-config": "heartbeat_set_config",
  "send-test-heartbeat": "send_test_heartbeat",
  "auto-configure-wakatime-cfg": "auto_configure_wakatime_cfg",
  "discord-get-status": "discord_get_status",
  "discord-update-settings": "discord_update_settings",
  "discord-set-activity": "discord_set_activity",
  "discord-clear-activity": "discord_clear_activity",
  "break-engine-status": "break_engine_status",
  "break-engine-tick": "break_engine_tick",
  "break-engine-complete": "break_engine_complete",
  "sm2-review-card": "sm2_review_card",
  "compute-focus-score": "compute_focus_score",
  "export-encrypted-backup": "export_encrypted_backup",
  "import-encrypted-backup": "import_encrypted_backup",
  "set-supabase-config": "set_supabase_config",
  "sync-supabase-now": "sync_supabase_now",
  "open-external-link": "open_external_link",
  "secure-proxy-fetch": "secure_proxy_fetch",
};

// Channels that are Electron-only UI sugar with safe no-op fallbacks in Tauri
const SAFE_NOOP_CHANNELS: Record<string, unknown> = {
  "set-taskbar-progress": null,
  "check-for-updates": { status: "not-available", version: null },
  "restart-and-install-update": null,
  "open-in-vlc": { ok: false, error: "Unsupported in Tauri sandbox" },
  "save-image-dialog": { canceled: true },
  "scan-local-folder": [],
  "show-item-in-folder": null,
};

function resolveCommandName(channel: string): string {
  return CHANNEL_TO_COMMAND[channel] ?? channel.replace(/-/g, "_");
}

function normalizeInvokeArgs(args: unknown): Record<string, unknown> | undefined {
  if (args === undefined || args === null) return undefined;
  if (typeof args === "object" && !Array.isArray(args)) {
    return args as Record<string, unknown>;
  }
  return { payload: args };
}

type ListenerEntry = {
  listener: (...args: unknown[]) => void;
  unlisten?: UnlistenFn;
  cancelled: boolean;
};

const listenerMap = new Map<string, ListenerEntry[]>();

function createTauriIpcAdapter(): ElectronIpcAdapter {
  const ipcInvoke = async <T = unknown>(channel: string, args?: unknown): Promise<T> => {
    if (channel === "send-windows-toast") {
      if (typeof Notification !== "undefined") {
        const msgObj = (args ?? {}) as { title?: string; message?: string };
        const title = msgObj.title || "PulseForge";
        const body = msgObj.message || "";
        if (Notification.permission === "granted") {
          new Notification(title, { body });
        } else if (Notification.permission === "default") {
          void Notification.requestPermission().then((perm) => {
            if (perm === "granted") new Notification(title, { body });
          });
        }
      }
      return null as T;
    }

    if (channel in SAFE_NOOP_CHANNELS) {
      return SAFE_NOOP_CHANNELS[channel] as T;
    }

    const command = resolveCommandName(channel);
    const payload = normalizeInvokeArgs(args);

    try {
      const result = await invoke<unknown>(command, payload);
      // Electron's window-maximize returned { isMaximized: boolean } while Tauri returns boolean
      if (channel === "window-maximize" && typeof result === "boolean") {
        return { isMaximized: result } as T;
      }
      return result as T;
    } catch (err) {
      if (channel === "send-windows-toast" && typeof Notification !== "undefined" && Notification.permission === "granted") {
        const msgObj = (args ?? {}) as { title?: string; message?: string };
        new Notification(msgObj.title || "PulseForge", { body: msgObj.message || "" });
        return null as T;
      }
      throw err;
    }
  };

  const ipcSend = (channel: string, ...args: unknown[]): void => {
    const command = CHANNEL_TO_COMMAND[channel];
    if (command) {
      const payload = channel === "sync-timer-state" ? { data: args[0] ?? {} } : normalizeInvokeArgs(args[0]);
      void invoke(command, payload).catch(() => {});
      return;
    }
    void emit(channel, args.length <= 1 ? args[0] : args).catch(() => {});
  };

  const ipcOn = (channel: string, listener: (...args: unknown[]) => void): (() => void) => {
    const entry: ListenerEntry = { listener, cancelled: false };
    const entries = listenerMap.get(channel) ?? [];
    entries.push(entry);
    listenerMap.set(channel, entries);

    void listen<unknown>(channel, (event) => {
      if (!entry.cancelled) {
        listener(event.payload);
      }
    }).then((unlisten) => {
      if (entry.cancelled) {
        unlisten();
      } else {
        entry.unlisten = unlisten;
      }
    }).catch(() => {});

    return () => ipcOff(channel, listener);
  };

  const ipcOff = (channel: string, listener: (...args: unknown[]) => void): void => {
    const entries = listenerMap.get(channel);
    if (!entries) return;
    const remaining: ListenerEntry[] = [];
    for (const entry of entries) {
      if (entry.listener === listener) {
        entry.cancelled = true;
        entry.unlisten?.();
      } else {
        remaining.push(entry);
      }
    }
    if (remaining.length > 0) {
      listenerMap.set(channel, remaining);
    } else {
      listenerMap.delete(channel);
    }
  };

  return {
    invoke: ipcInvoke,
    send: ipcSend,
    on: ipcOn,
    off: ipcOff,
    removeListener: ipcOff,
  };
}

export function initTauriBridge(): void {
  if (!isTauriRuntime()) return;

  const ipc = createTauriIpcAdapter();
  const adapter: ElectronAPIAdapter = {
    isTauri: true,
    isElectron: true,
    ...ipc,
    ipcRenderer: ipc,
  };

  window.electronAPI = adapter;
  if (!window.electron) {
    window.electron = {
      isElectron: true,
      isTauri: true,
      ipcRenderer: ipc,
    };
  }
}

initTauriBridge();
