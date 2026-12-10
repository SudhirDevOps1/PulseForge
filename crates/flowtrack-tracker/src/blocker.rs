//! Strict distraction blocker rules and Windows window minimization helper.

use serde::{Deserialize, Serialize};

/// A rule defining an application or window title pattern to block during focus sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrictBlockRule {
    /// Case-insensitive substring to match against the foreground application/process name.
    pub app_pattern: String,
    /// Case-insensitive substring to match against the foreground window title.
    pub title_pattern: String,
    /// Whether this rule is active.
    pub enabled: bool,
}

/// Result of evaluating the active window against strict block rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockDecision {
    /// `true` if the current window should be blocked/minimized.
    pub blocked: bool,
    /// The first matching enabled rule, if blocked.
    pub matched_rule: Option<StrictBlockRule>,
}

/// Evaluates whether the given foreground `app` and `title` should be blocked.
///
/// Returns an unblocked decision immediately when `focus_active` is `false`.
/// Enabled rules match case-insensitively by substring. If both `app_pattern` and
/// `title_pattern` are non-empty, both must match; if only one is non-empty, that
/// pattern must match. Rules with both patterns empty never match.
#[must_use]
pub fn evaluate_strict_block(
    app: &str,
    title: &str,
    focus_active: bool,
    rules: &[StrictBlockRule],
) -> BlockDecision {
    if !focus_active {
        return BlockDecision {
            blocked: false,
            matched_rule: None,
        };
    }

    let app_lower = app.to_lowercase();
    let title_lower = title.to_lowercase();

    for rule in rules {
        if !rule.enabled {
            continue;
        }

        let app_pat = rule.app_pattern.trim().to_lowercase();
        let title_pat = rule.title_pattern.trim().to_lowercase();

        if app_pat.is_empty() && title_pat.is_empty() {
            continue;
        }

        let app_matches = app_pat.is_empty() || app_lower.contains(&app_pat);
        let title_matches = title_pat.is_empty() || title_lower.contains(&title_pat);

        if app_matches && title_matches {
            return BlockDecision {
                blocked: true,
                matched_rule: Some(rule.clone()),
            };
        }
    }

    BlockDecision {
        blocked: false,
        matched_rule: None,
    }
}

/// Minimizes the OS window identified by `hwnd` on Windows.
///
/// Returns `false` if `hwnd` is `0` or if `ShowWindow` reports the window was not
/// previously visible (or failed).
#[cfg(windows)]
pub fn minimize_window(hwnd: isize) -> bool {
    use core::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_MINIMIZE};

    if hwnd == 0 {
        return false;
    }

    // SAFETY: `hwnd` is non-zero and cast to the Win32 `HWND` pointer wrapper.
    // `ShowWindow` safely returns FALSE if the handle is invalid.
    unsafe { ShowWindow(HWND(hwnd as *mut c_void), SW_MINIMIZE) }.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(app: &str, title: &str, enabled: bool) -> StrictBlockRule {
        StrictBlockRule {
            app_pattern: app.to_string(),
            title_pattern: title.to_string(),
            enabled,
        }
    }

    #[test]
    fn inactive_focus_never_blocks() {
        let rules = vec![rule("chrome", "YouTube", true)];
        let decision = evaluate_strict_block("chrome", "YouTube - Music", false, &rules);
        assert!(!decision.blocked);
        assert!(decision.matched_rule.is_none());
    }

    #[test]
    fn disabled_rule_is_ignored() {
        let rules = vec![rule("discord", "", false)];
        let decision = evaluate_strict_block("Discord", "General Chat", true, &rules);
        assert!(!decision.blocked);
        assert!(decision.matched_rule.is_none());
    }

    #[test]
    fn empty_patterns_do_not_match() {
        let rules = vec![rule("   ", "", true)];
        let decision = evaluate_strict_block("Code", "main.rs", true, &rules);
        assert!(!decision.blocked);
        assert!(decision.matched_rule.is_none());
    }

    #[test]
    fn app_only_rule_matches_case_insensitively() {
        let rules = vec![rule("steam", "", true)];
        let decision = evaluate_strict_block("Steam.exe", "Library", true, &rules);
        assert!(decision.blocked);
        assert_eq!(decision.matched_rule, Some(rules[0].clone()));
    }

    #[test]
    fn title_only_rule_matches_case_insensitively() {
        let rules = vec![rule("", "reddit", true)];
        let decision = evaluate_strict_block("firefox", "r/rust - Reddit", true, &rules);
        assert!(decision.blocked);
        assert_eq!(decision.matched_rule, Some(rules[0].clone()));
    }

    #[test]
    fn combined_app_and_title_requires_both() {
        let rules = vec![rule("chrome", "youtube", true)];
        let allowed = evaluate_strict_block("chrome", "Rust Documentation", true, &rules);
        assert!(!allowed.blocked);

        let blocked = evaluate_strict_block("Chrome", "YouTube Shorts", true, &rules);
        assert!(blocked.blocked);
        assert_eq!(blocked.matched_rule, Some(rules[0].clone()));
    }

    #[cfg(windows)]
    #[test]
    fn minimize_null_hwnd_returns_false() {
        assert!(!minimize_window(0));
    }
}
