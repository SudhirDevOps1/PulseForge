use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppCategory {
    IdeCode,
    StudyDocs,
    Browser,
    Distraction,
    Neutral,
}

const SELF_APPS: &[&str] = &["electron", "flowtrack", "flowtrack pro", "study tracker"];

const IDE_PROCESSES: &[&str] = &[
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "zed",
    "idea64",
    "intellij",
    "pycharm64",
    "webstorm64",
    "clion64",
    "rustrover64",
    "devenv",
    "nvim",
    "vim",
    "helix",
    "sublime_text",
    "windowsterminal",
    "wt",
    "powershell",
    "pwsh",
    "cmd",
    "alacritty",
    "wezterm-gui",
    "warp",
];

const STUDY_DOCS_PROCESSES: &[&str] = &[
    "obsidian",
    "notion",
    "anki",
    "zotero",
    "winword",
    "excel",
    "powerpnt",
    "onenote",
    "acrobat",
    "acrord32",
    "sumatrapdf",
    "okular",
    "foxitpdfreader",
    "xournalpp",
    "logseq",
    "typora",
];

const BROWSER_PROCESSES: &[&str] = &[
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "safari",
    "chromium",
    "arc",
    "web-portal-browser",
];

const DISTRACTION_PROCESSES: &[&str] = &[
    "discord",
    "slack",
    "telegram",
    "whatsapp",
    "spotify",
    "vlc",
    "steam",
    "epicgameslauncher",
    "riotclientservices",
    "netflix",
    "tiktok",
];

const STUDY_KEYWORDS: &[&str] = &[
    "study",
    "lecture",
    "course",
    "tutorial",
    "documentation",
    "docs",
    "arxiv",
    "github",
    "gitlab",
    "stackoverflow",
    "leetcode",
    "hackerrank",
    "coursera",
    "edx",
    "khan academy",
    "mit ocw",
    "rust",
    "algorithm",
    "mathematics",
    "physics",
    "chemistry",
    "anki",
    "flashcard",
    "paper",
    "textbook",
];

const DISTRACTION_KEYWORDS: &[&str] = &[
    "netflix",
    "twitch",
    "tiktok",
    "instagram",
    "facebook",
    "twitter",
    "x.com",
    "reddit",
    "9gag",
    "disney+",
    "prime video",
    "hulu",
    "valorant",
    "minecraft",
    "fortnite",
    "gaming",
    "shorts",
    "reels",
];

fn normalize_process_name(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    trimmed
        .strip_suffix(".exe")
        .or_else(|| trimmed.strip_suffix(".app"))
        .unwrap_or(&trimmed)
        .to_string()
}

fn contains_any(haystack_lower: &str, needles: &[&str]) -> bool {
    needles.iter().any(|k| haystack_lower.contains(k))
}

/// Classifies an application and window title into an [`AppCategory`].
pub fn classify_application(
    app_name: &str,
    window_title: &str,
    custom_overrides: Option<&HashMap<String, AppCategory>>,
) -> AppCategory {
    let clean_app = normalize_process_name(app_name);
    let title_lower = window_title.trim().to_ascii_lowercase();

    if let Some(overrides) = custom_overrides {
        if let Some(&cat) = overrides
            .get(&clean_app)
            .or_else(|| overrides.get(app_name.trim()))
        {
            return cat;
        }
    }

    if SELF_APPS.contains(&clean_app.as_str()) {
        return AppCategory::Neutral;
    }

    if IDE_PROCESSES.contains(&clean_app.as_str()) {
        return AppCategory::IdeCode;
    }

    if STUDY_DOCS_PROCESSES.contains(&clean_app.as_str()) {
        return AppCategory::StudyDocs;
    }

    if DISTRACTION_PROCESSES.contains(&clean_app.as_str()) {
        return AppCategory::Distraction;
    }

    if BROWSER_PROCESSES.contains(&clean_app.as_str()) {
        if title_lower.contains("youtube") {
            return if contains_any(&title_lower, STUDY_KEYWORDS) {
                AppCategory::StudyDocs
            } else {
                AppCategory::Distraction
            };
        }
        if contains_any(&title_lower, DISTRACTION_KEYWORDS) {
            return AppCategory::Distraction;
        }
        if contains_any(&title_lower, STUDY_KEYWORDS) {
            return AppCategory::StudyDocs;
        }
        return AppCategory::Browser;
    }

    if contains_any(&title_lower, STUDY_KEYWORDS) {
        return AppCategory::StudyDocs;
    }

    AppCategory::Neutral
}

fn is_disallowed_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback() // 127.0.0.0/8
        || ip.is_private() // 10/8, 172.16/12, 192.168/16
        || ip.is_link_local() // 169.254.0.0/16 (cloud metadata)
        || ip.is_broadcast()
        || ip.is_unspecified() // 0.0.0.0/8
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT 100.64.0.0/10
}

fn is_disallowed_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_disallowed_ipv4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback() // ::1
        || ip.is_unspecified() // ::
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00 // fc00::/7 ULA
        || (seg0 & 0xffc0) == 0xfe80 // fe80::/10 link-local
}

fn is_disallowed_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return true;
    }

    // Strip IPv6 brackets if present
    let unbracketed = lower
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&lower);

    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_disallowed_ipv4(v4),
            IpAddr::V6(v6) => is_disallowed_ipv6(v6),
        };
    }

    false
}

/// Validates that `raw_url` is a safe public `http://` or `https://` URL.
/// Blocks `javascript:`, `file:`, `data:`, `vbscript:`, and private/loopback/SSRF hosts.
pub fn is_safe_http_url(raw_url: &str) -> bool {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }

    let lower = trimmed.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };

    // Extract authority before '/', '?', or '#'
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }

    // Reject embedded credentials (user:pass@host)
    if authority.contains('@') {
        return false;
    }

    // Strip optional :port (handling [ipv6]:port)
    let host = if authority.starts_with('[') {
        match authority.find(']') {
            Some(end_idx) => &authority[..=end_idx],
            None => return false,
        }
    } else {
        authority.split(':').next().unwrap_or("")
    };

    if is_disallowed_host(host) {
        return false;
    }

    true
}

/// Sanitizes URLs for UI/webview navigation, allowing only `http:`, `https:`, `blob:`,
/// and `local-media://`, while returning `fallback` for dangerous schemes.
pub fn sanitize_safe_url(raw_url: &str, fallback: &str) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return fallback.to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if is_safe_http_url(trimmed) {
            return trimmed.to_string();
        }
        return fallback.to_string();
    }
    if lower.starts_with("blob:") || lower.starts_with("local-media://") {
        return trimmed.to_string();
    }
    fallback.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categorizes_ide_study_browser_distraction_and_neutral() {
        assert_eq!(
            classify_application("Code.exe", "main.rs - FlowTrack", None),
            AppCategory::IdeCode
        );
        assert_eq!(
            classify_application("obsidian", "Graph Theory Notes", None),
            AppCategory::StudyDocs
        );
        assert_eq!(
            classify_application("discord.exe", "#general", None),
            AppCategory::Distraction
        );
        assert_eq!(
            classify_application("chrome.exe", "Rust Ownership Tutorial - YouTube", None),
            AppCategory::StudyDocs
        );
        assert_eq!(
            classify_application("chrome.exe", "Funny Cats - YouTube", None),
            AppCategory::Distraction
        );
        assert_eq!(
            classify_application("chrome.exe", "Example Portal", None),
            AppCategory::Browser
        );
        assert_eq!(
            classify_application("FlowTrack Pro", "Dashboard", None),
            AppCategory::Neutral
        );
    }

    #[test]
    fn custom_override_takes_precedence() {
        let mut overrides = HashMap::new();
        overrides.insert("discord".to_string(), AppCategory::StudyDocs);
        assert_eq!(
            classify_application("discord.exe", "CS Study Group", Some(&overrides)),
            AppCategory::StudyDocs
        );
    }

    #[test]
    fn safe_http_url_allows_public_and_blocks_ssrf_and_dangerous_schemes() {
        assert!(is_safe_http_url("https://docs.rs/tokio/latest"));
        assert!(is_safe_http_url("http://example.com:8080/path?q=1"));

        // Dangerous schemes
        assert!(!is_safe_http_url("javascript:alert(1)"));
        assert!(!is_safe_http_url("JAVASCRIPT:alert(1)"));
        assert!(!is_safe_http_url("file:///C:/Windows/System32"));
        assert!(!is_safe_http_url("data:text/html,<script>alert(1)</script>"));
        assert!(!is_safe_http_url("vbscript:msgbox(1)"));

        // SSRF / private / loopback / metadata
        assert!(!is_safe_http_url("http://localhost:5001/api"));
        assert!(!is_safe_http_url("http://127.0.0.1:7777/heartbeat"));
        assert!(!is_safe_http_url("http://10.0.0.1/admin"));
        assert!(!is_safe_http_url("http://172.16.5.4/"));
        assert!(!is_safe_http_url("http://192.168.1.1/"));
        assert!(!is_safe_http_url("http://169.254.169.254/latest/meta-data/"));
        assert!(!is_safe_http_url("http://[::1]:8080/"));
        assert!(!is_safe_http_url("http://user:pass@example.com/"));
    }

    #[test]
    fn sanitize_safe_url_respects_fallback() {
        assert_eq!(
            sanitize_safe_url("javascript:alert(1)", "about:blank"),
            "about:blank"
        );
        assert_eq!(
            sanitize_safe_url("local-media://notes/diagram.png", "about:blank"),
            "local-media://notes/diagram.png"
        );
    }
}
