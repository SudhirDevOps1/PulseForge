use serde::{Deserialize, Serialize};

/// Minimum Flowtime break duration in seconds (1 minute).
pub const MIN_FLOWTIME_BREAK_SECS: u64 = 60;
/// Maximum Flowtime break duration in seconds (30 minutes).
pub const MAX_FLOWTIME_BREAK_SECS: u64 = 1800;

/// Computes the recommended Flowtime break duration (`elapsed / 5`, clamped to `[60, 1800]`).
pub fn calculate_flowtime_break_secs(elapsed_secs: u64) -> u64 {
    (elapsed_secs / 5).clamp(MIN_FLOWTIME_BREAK_SECS, MAX_FLOWTIME_BREAK_SECS)
}

/// Represents a flexible Flowtime focus session with earned break calculation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowtimeSession {
    pub id: String,
    pub subject_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub elapsed_secs: u64,
    pub recommended_break_secs: u64,
    pub distraction_count: u32,
    pub notes: Option<String>,
}

impl FlowtimeSession {
    /// Creates a new active [`FlowtimeSession`].
    pub fn new(
        id: impl Into<String>,
        subject_id: Option<String>,
        started_at: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            subject_id,
            started_at: started_at.into(),
            ended_at: None,
            elapsed_secs: 0,
            recommended_break_secs: MIN_FLOWTIME_BREAK_SECS,
            distraction_count: 0,
            notes: None,
        }
    }

    /// Records a distraction interruption during the session.
    pub fn record_distraction(&mut self) {
        self.distraction_count = self.distraction_count.saturating_add(1);
    }

    /// Completes the session and computes `recommended_break_secs`.
    pub fn finish(&mut self, ended_at: impl Into<String>, elapsed_secs: u64) {
        self.ended_at = Some(ended_at.into());
        self.elapsed_secs = elapsed_secs;
        self.recommended_break_secs = calculate_flowtime_break_secs(elapsed_secs);
    }
}

/// A cognitive-behavioral prompt designed to help reframe distractions during focus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CbtDistractionPrompt {
    pub id: String,
    pub trigger: String,
    pub question: String,
    pub reframe: String,
}

/// Returns built-in CBT distraction-reframing prompts for Flowtime sessions.
pub fn cbt_distraction_prompts() -> Vec<CbtDistractionPrompt> {
    vec![
        CbtDistractionPrompt {
            id: "urge-surfing".to_string(),
            trigger: "Impulse to switch tabs or check messages".to_string(),
            question: "Is this urgent right now, or just a brief discomfort with the current task?"
                .to_string(),
            reframe: "Notice the urge for 60 seconds without acting; it peaks and passes."
                .to_string(),
        },
        CbtDistractionPrompt {
            id: "five-minute-rule".to_string(),
            trigger: "Task feels overwhelming or too large to start".to_string(),
            question: "What is the smallest concrete next action I can take for just 5 minutes?"
                .to_string(),
            reframe: "Momentum creates motivation—commit only to the next tiny step.".to_string(),
        },
        CbtDistractionPrompt {
            id: "perfectionism-check".to_string(),
            trigger: "Stalling because the output isn't ideal yet".to_string(),
            question: "Am I delaying progress in pursuit of an unrealistic first draft?"
                .to_string(),
            reframe: "A rough draft can be refined; an unstarted page cannot.".to_string(),
        },
        CbtDistractionPrompt {
            id: "friction-audit".to_string(),
            trigger: "Repeatedly reaching for a distracting app or site".to_string(),
            question: "What environmental cue triggered this distraction?"
                .to_string(),
            reframe: "Close the tab or mute notifications for this block to lower cognitive load."
                .to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn break_calculation_clamps_to_min_and_max() {
        assert_eq!(calculate_flowtime_break_secs(0), 60);
        assert_eq!(calculate_flowtime_break_secs(120), 60);
        assert_eq!(calculate_flowtime_break_secs(300), 60);
        assert_eq!(calculate_flowtime_break_secs(1500), 300);
        assert_eq!(calculate_flowtime_break_secs(3000), 600);
        assert_eq!(calculate_flowtime_break_secs(9000), 1800);
        assert_eq!(calculate_flowtime_break_secs(20_000), 1800);
    }

    #[test]
    fn session_tracks_distractions_and_computes_break_on_finish() {
        let mut session = FlowtimeSession::new(
            "ft-1",
            Some("sub-rust".to_string()),
            "2026-12-10T09:00:00Z",
        );
        session.record_distraction();
        session.record_distraction();
        session.finish("2026-12-10T09:45:00Z", 2700);

        assert_eq!(session.distraction_count, 2);
        assert_eq!(session.elapsed_secs, 2700);
        assert_eq!(session.recommended_break_secs, 540);
        assert_eq!(session.ended_at.as_deref(), Some("2026-12-10T09:45:00Z"));
    }

    #[test]
    fn cbt_prompts_are_populated() {
        let prompts = cbt_distraction_prompts();
        assert!(prompts.len() >= 4);
        for prompt in prompts {
            assert!(!prompt.id.is_empty());
            assert!(!prompt.trigger.is_empty());
            assert!(!prompt.question.is_empty());
            assert!(!prompt.reframe.is_empty());
        }
    }
}
