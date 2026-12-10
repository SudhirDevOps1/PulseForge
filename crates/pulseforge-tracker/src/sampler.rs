//! System foreground window and idle-time sampling.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::TrackerError;

/// Snapshot of the currently focused OS window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveWindowInfo {
    /// Window title text (empty if no foreground window or untitled).
    pub title: String,
    /// Normalized process name without extension (e.g. `"Code"`, `"chrome"`, `"unknown"`).
    pub process: String,
    /// OS process identifier (`0` if unavailable).
    pub pid: u32,
    /// Full executable path if accessible.
    pub executable_path: Option<String>,
}

impl Default for ActiveWindowInfo {
    fn default() -> Self {
        Self {
            title: String::new(),
            process: "unknown".to_string(),
            pid: 0,
            executable_path: None,
        }
    }
}

/// Abstraction over OS-specific foreground window and user-idle queries.
///
/// Enables deterministic unit testing of [`crate::EcoLoopPoller`] with mock samplers.
pub trait SystemSampler: Send + Sync {
    /// Returns the currently focused window and its owning process.
    fn active_window(&self) -> Result<ActiveWindowInfo, TrackerError>;

    /// Returns seconds elapsed since the last keyboard or mouse input event.
    fn idle_seconds(&self) -> Result<u64, TrackerError>;
}

/// Native OS implementation of [`SystemSampler`].
///
/// On Windows, queries `GetForegroundWindow`, `GetWindowTextW`, `GetWindowThreadProcessId`,
/// `OpenProcess`, `QueryFullProcessImageNameW`, and `GetLastInputInfo` in-process without
/// spawning child processes.
#[derive(Debug, Default, Clone, Copy)]
pub struct NativeSystemSampler;

impl NativeSystemSampler {
    /// Creates a new [`NativeSystemSampler`].
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// Extracts a clean process name (without `.exe` extension) from a full executable path.
pub(crate) fn process_name_from_path(exe_path: &str) -> String {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return "unknown".to_string();
    }
    Path::new(trimmed)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

#[cfg(windows)]
mod imp {
    use std::mem::size_of;

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    use super::{process_name_from_path, ActiveWindowInfo, NativeSystemSampler, SystemSampler};
    use crate::error::TrackerError;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetTickCount() -> u32;
    }

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is a valid process handle owned by this guard.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn query_process_image(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is safe for any PID.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let guard = HandleGuard(handle);

        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` is valid for `len` UTF-16 code units.
        let ok = unsafe {
            QueryFullProcessImageNameW(
                guard.0,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        if ok.is_err() || len == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    impl SystemSampler for NativeSystemSampler {
        fn active_window(&self) -> Result<ActiveWindowInfo, TrackerError> {
            // SAFETY: `GetForegroundWindow` has no preconditions and returns null HWND if none.
            let hwnd: HWND = unsafe { GetForegroundWindow() };
            if hwnd.0.is_null() {
                return Ok(ActiveWindowInfo::default());
            }

            let mut title_buf = [0u16; 512];
            // SAFETY: `hwnd` is non-null and `title_buf` is valid for 512 UTF-16 code units.
            let title_len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
            let title = if title_len > 0 {
                String::from_utf16_lossy(&title_buf[..title_len as usize])
                    .replace(['\r', '\n'], " ")
                    .trim()
                    .to_string()
            } else {
                String::new()
            };

            let mut pid: u32 = 0;
            // SAFETY: `hwnd` is non-null and `pid` is a valid out-pointer.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }

            let executable_path = query_process_image(pid);
            let process = executable_path
                .as_deref()
                .map(process_name_from_path)
                .unwrap_or_else(|| "unknown".to_string());

            Ok(ActiveWindowInfo {
                title,
                process,
                pid,
                executable_path,
            })
        }

        fn idle_seconds(&self) -> Result<u64, TrackerError> {
            let mut lii = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                dwTime: 0,
            };
            // SAFETY: `lii.cbSize` is initialized to the exact struct size.
            let ok = unsafe { GetLastInputInfo(&mut lii) };
            if !ok.as_bool() {
                return Err(TrackerError::SystemSampler(
                    "GetLastInputInfo failed".to_string(),
                ));
            }

            // SAFETY: `GetTickCount` takes no parameters and returns ms since system start.
            let now_ticks = unsafe { GetTickCount() };
            let elapsed_ms = now_ticks.wrapping_sub(lii.dwTime);
            Ok(u64::from(elapsed_ms / 1000))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{ActiveWindowInfo, NativeSystemSampler, SystemSampler};
    use crate::error::TrackerError;

    impl SystemSampler for NativeSystemSampler {
        fn active_window(&self) -> Result<ActiveWindowInfo, TrackerError> {
            Ok(ActiveWindowInfo::default())
        }

        fn idle_seconds(&self) -> Result<u64, TrackerError> {
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_process_stem_from_windows_and_unix_paths() {
        assert_eq!(
            process_name_from_path(r"C:\Program Files\Microsoft VS Code\Code.exe"),
            "Code"
        );
        assert_eq!(process_name_from_path("/usr/bin/firefox"), "firefox");
        assert_eq!(process_name_from_path(""), "unknown");
        assert_eq!(process_name_from_path("   "), "unknown");
    }

    #[cfg(windows)]
    #[test]
    fn native_sampler_queries_idle_seconds_without_error() {
        let sampler = NativeSystemSampler::new();
        let idle = sampler.idle_seconds().expect("GetLastInputInfo should succeed");
        // Idle seconds on an active machine should be finite and reasonable (< 30 days)
        assert!(idle < 30 * 24 * 3600);
        let _win = sampler
            .active_window()
            .expect("active_window query should not error");
    }
}
