use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::categorizer::AppCategory;

/// A user-defined regex rule for classifying an active window by app and/or title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexRule {
    pub id: String,
    pub app_pattern: Option<String>,
    pub title_pattern: Option<String>,
    pub category: AppCategory,
    pub priority: i32,
    pub enabled: bool,
}

/// Evaluates `rules` in descending `priority` order against `(app, title)`.
///
/// Disabled rules, rules with no patterns, and rules with invalid regex syntax
/// are skipped safely. Returns `None` if no rule matches.
pub fn categorize_with_rules(
    app: &str,
    title: &str,
    rules: &[RegexRule],
) -> Option<AppCategory> {
    let mut ordered: Vec<&RegexRule> = rules
        .iter()
        .filter(|r| r.enabled && (r.app_pattern.is_some() || r.title_pattern.is_some()))
        .collect();
    ordered.sort_by_key(|a| std::cmp::Reverse(a.priority));

    for rule in ordered {
        if let Some(ref pat) = rule.app_pattern {
            let Ok(re) = Regex::new(pat) else {
                continue;
            };
            if !re.is_match(app) {
                continue;
            }
        }
        if let Some(ref pat) = rule.title_pattern {
            let Ok(re) = Regex::new(pat) else {
                continue;
            };
            if !re.is_match(title) {
                continue;
            }
        }
        return Some(rule.category);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(
        id: &str,
        app_pattern: Option<&str>,
        title_pattern: Option<&str>,
        category: AppCategory,
        priority: i32,
        enabled: bool,
    ) -> RegexRule {
        RegexRule {
            id: id.to_string(),
            app_pattern: app_pattern.map(str::to_string),
            title_pattern: title_pattern.map(str::to_string),
            category,
            priority,
            enabled,
        }
    }

    #[test]
    fn matches_app_and_title_patterns_with_priority() {
        let rules = vec![
            rule(
                "r-browser",
                Some(r"(?i)chrome|firefox"),
                None,
                AppCategory::Browser,
                10,
                true,
            ),
            rule(
                "r-docs",
                Some(r"(?i)chrome|firefox"),
                Some(r"(?i)docs\.rs|rust-lang\.org"),
                AppCategory::StudyDocs,
                50,
                true,
            ),
        ];

        assert_eq!(
            categorize_with_rules("chrome.exe", "tokio - docs.rs", &rules),
            Some(AppCategory::StudyDocs)
        );
        assert_eq!(
            categorize_with_rules("chrome.exe", "News Portal", &rules),
            Some(AppCategory::Browser)
        );
        assert_eq!(
            categorize_with_rules("notepad.exe", "scratch.txt", &rules),
            None
        );
    }

    #[test]
    fn skips_disabled_empty_and_invalid_regex_rules() {
        let rules = vec![
            rule(
                "r-disabled",
                Some(r".*"),
                None,
                AppCategory::Distraction,
                100,
                false,
            ),
            rule("r-empty", None, None, AppCategory::Distraction, 90, true),
            rule(
                "r-invalid",
                Some(r"[unclosed"),
                None,
                AppCategory::Distraction,
                80,
                true,
            ),
            rule(
                "r-valid",
                None,
                Some(r"^FlowTrack"),
                AppCategory::IdeCode,
                10,
                true,
            ),
        ];

        assert_eq!(
            categorize_with_rules("Code.exe", "FlowTrack Pro", &rules),
            Some(AppCategory::IdeCode)
        );
        assert_eq!(
            categorize_with_rules("Code.exe", "Other", &rules),
            None
        );
    }
}
