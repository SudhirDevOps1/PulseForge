use serde::{Deserialize, Serialize};

/// Input metrics used to render a daily Markdown productivity digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyDigestInput {
    pub date: String,
    pub total_focus_secs: u64,
    pub completed_sessions: u32,
    pub completed_tasks: u32,
    pub focus_score: u32,
    pub top_subjects: Vec<(String, u64)>,
    pub streak_days: u32,
}

/// Formats seconds into `Xh Ym` (or `Ym` when under an hour).
fn format_duration(secs: u64) -> String {
    let total_mins = secs / 60;
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

/// Generates a Markdown daily digest report from [`DailyDigestInput`].
pub fn generate_daily_digest_markdown(input: &DailyDigestInput) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Daily Focus Digest — {}\n\n", input.date));
    out.push_str(&format!(
        "- **Total Focus Time:** {}\n",
        format_duration(input.total_focus_secs)
    ));
    out.push_str(&format!(
        "- **Completed Sessions:** {}\n",
        input.completed_sessions
    ));
    out.push_str(&format!(
        "- **Completed Tasks:** {}\n",
        input.completed_tasks
    ));
    out.push_str(&format!("- **Focus Score:** {}/100\n", input.focus_score));
    out.push_str(&format!("- **Current Streak:** {} days\n\n", input.streak_days));

    out.push_str("## Top Subjects\n");
    if input.top_subjects.is_empty() {
        out.push_str("- No subject sessions recorded.\n");
    } else {
        for (name, secs) in &input.top_subjects {
            out.push_str(&format!("- **{}**: {}\n", name, format_duration(*secs)));
        }
    }

    out
}

/// Tracks streak freeze tokens that protect a study streak on a missed day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreakFreezeState {
    pub tokens: u32,
    pub max_tokens: u32,
    pub last_freeze_date: Option<String>,
}

impl StreakFreezeState {
    /// Creates a new [`StreakFreezeState`] with `tokens` clamped to `max_tokens`.
    pub fn new(tokens: u32, max_tokens: u32) -> Self {
        Self {
            tokens: tokens.min(max_tokens),
            max_tokens,
            last_freeze_date: None,
        }
    }

    /// Consumes one freeze token if `missed_day` is true and a token is available.
    ///
    /// Calling this multiple times for the same `date` is idempotent and will not
    /// consume a second token. Returns `true` if a token was consumed.
    pub fn consume_freeze_if_needed(&mut self, missed_day: bool, date: &str) -> bool {
        if !missed_day || self.tokens == 0 {
            return false;
        }
        if self.last_freeze_date.as_deref() == Some(date) {
            return false;
        }
        self.tokens -= 1;
        self.last_freeze_date = Some(date.to_string());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_markdown_with_subjects_and_empty_state() {
        let md = generate_daily_digest_markdown(&DailyDigestInput {
            date: "2026-12-10".to_string(),
            total_focus_secs: 5400,
            completed_sessions: 3,
            completed_tasks: 4,
            focus_score: 88,
            top_subjects: vec![
                ("Algorithms".to_string(), 3600),
                ("Linear Algebra".to_string(), 1800),
            ],
            streak_days: 12,
        });

        assert!(md.contains("# Daily Focus Digest — 2026-12-10"));
        assert!(md.contains("1h 30m"));
        assert!(md.contains("88/100"));
        assert!(md.contains("**Algorithms**: 1h 0m"));
        assert!(md.contains("**Linear Algebra**: 30m"));

        let empty_md = generate_daily_digest_markdown(&DailyDigestInput {
            date: "2026-12-11".to_string(),
            total_focus_secs: 0,
            completed_sessions: 0,
            completed_tasks: 0,
            focus_score: 0,
            top_subjects: vec![],
            streak_days: 0,
        });
        assert!(empty_md.contains("No subject sessions recorded."));
    }

    #[test]
    fn streak_freeze_consumes_once_per_missed_day_when_available() {
        let mut freeze = StreakFreezeState::new(2, 3);

        assert!(!freeze.consume_freeze_if_needed(false, "2026-12-09"));
        assert_eq!(freeze.tokens, 2);

        assert!(freeze.consume_freeze_if_needed(true, "2026-12-10"));
        assert_eq!(freeze.tokens, 1);
        assert_eq!(freeze.last_freeze_date.as_deref(), Some("2026-12-10"));

        // Idempotent on the same date
        assert!(!freeze.consume_freeze_if_needed(true, "2026-12-10"));
        assert_eq!(freeze.tokens, 1);

        // Consumes last token on another missed day
        assert!(freeze.consume_freeze_if_needed(true, "2026-12-11"));
        assert_eq!(freeze.tokens, 0);

        // No tokens left
        assert!(!freeze.consume_freeze_if_needed(true, "2026-12-12"));
        assert_eq!(freeze.tokens, 0);
    }
}
