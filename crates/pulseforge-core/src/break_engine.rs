use serde::{Deserialize, Serialize};

/// 20-20-20 eye care interval (20 minutes = 1200s) and 20s break.
pub const EYE_CARE_INTERVAL_SECS: u64 = 1200;
pub const EYE_CARE_DURATION_SECS: u64 = 20;

/// 50-minute focus stretch interval (3000s) and 5m (300s) break.
pub const FOCUS_STRETCH_INTERVAL_SECS: u64 = 3000;
pub const FOCUS_STRETCH_DURATION_SECS: u64 = 300;

/// 90-minute ultradian cycle interval (5400s) and 2m (120s) posture break.
pub const POSTURE_STRETCH_INTERVAL_SECS: u64 = 5400;
pub const POSTURE_STRETCH_DURATION_SECS: u64 = 120;

/// AFK threshold above which break prompts are suppressed (2 minutes = 120,000 ms).
pub const AFK_SUPPRESSION_MS: u64 = 120_000;

/// Trigger window tolerance in seconds (`continuous_seconds % interval < 3`).
const TRIGGER_WINDOW_SECS: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakType {
    EyeCare,
    ContinuousFocus,
    PostureStretch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakSettings {
    pub eye_care_2020_enabled: bool,
    pub eye_care_interval_seconds: u64,
    pub continuous_focus_50_enabled: bool,
    pub focus_interval_seconds: u64,
    pub posture_stretch_90_enabled: bool,
    pub posture_interval_seconds: u64,
}

impl Default for BreakSettings {
    fn default() -> Self {
        Self {
            eye_care_2020_enabled: true,
            eye_care_interval_seconds: EYE_CARE_INTERVAL_SECS,
            continuous_focus_50_enabled: true,
            focus_interval_seconds: FOCUS_STRETCH_INTERVAL_SECS,
            posture_stretch_90_enabled: true,
            posture_interval_seconds: POSTURE_STRETCH_INTERVAL_SECS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BreakEvaluationState {
    pub continuous_seconds: u64,
    pub idle_ms: u64,
    pub in_pomodoro_break: bool,
    pub dnd_enabled: bool,
    pub is_fullscreen_video: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakDecision {
    Trigger {
        break_type: BreakType,
        duration_seconds: u64,
    },
    Suppressed {
        reason: &'static str,
    },
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BreakEnginePhase {
    #[default]
    Focusing,
    OnBreak(BreakType),
    PausedAfk,
}

/// Stateful ergonomic break engine tracking continuous focus and active breaks.
#[derive(Debug, Clone)]
pub struct BreakEngine {
    pub settings: BreakSettings,
    pub phase: BreakEnginePhase,
    pub continuous_seconds: u64,
    pub break_remaining_seconds: u64,
    pub breaks_taken: u32,
}

impl Default for BreakEngine {
    fn default() -> Self {
        Self::new(BreakSettings::default())
    }
}

impl BreakEngine {
    pub fn new(settings: BreakSettings) -> Self {
        Self {
            settings,
            phase: BreakEnginePhase::Focusing,
            continuous_seconds: 0,
            break_remaining_seconds: 0,
            breaks_taken: 0,
        }
    }

    /// Evaluates whether a break should trigger given `state` and `settings`.
    pub fn should_break(settings: &BreakSettings, state: &BreakEvaluationState) -> BreakDecision {
        if state.idle_ms > AFK_SUPPRESSION_MS {
            return BreakDecision::Suppressed {
                reason: "User is AFK/idle",
            };
        }
        if state.in_pomodoro_break {
            return BreakDecision::Suppressed {
                reason: "In Pomodoro break",
            };
        }
        if state.dnd_enabled {
            return BreakDecision::Suppressed {
                reason: "Do Not Disturb enabled",
            };
        }
        if state.is_fullscreen_video {
            return BreakDecision::Suppressed {
                reason: "Fullscreen video active",
            };
        }

        let hits_interval = |interval: u64| -> bool {
            interval > 0
                && state.continuous_seconds >= interval
                && state.continuous_seconds % interval < TRIGGER_WINDOW_SECS
        };

        // Priority hierarchy: 90m posture_stretch > 50m continuous_focus > 20m eye_care
        if settings.posture_stretch_90_enabled && hits_interval(settings.posture_interval_seconds) {
            return BreakDecision::Trigger {
                break_type: BreakType::PostureStretch,
                duration_seconds: POSTURE_STRETCH_DURATION_SECS,
            };
        }
        if settings.continuous_focus_50_enabled && hits_interval(settings.focus_interval_seconds) {
            return BreakDecision::Trigger {
                break_type: BreakType::ContinuousFocus,
                duration_seconds: FOCUS_STRETCH_DURATION_SECS,
            };
        }
        if settings.eye_care_2020_enabled && hits_interval(settings.eye_care_interval_seconds) {
            return BreakDecision::Trigger {
                break_type: BreakType::EyeCare,
                duration_seconds: EYE_CARE_DURATION_SECS,
            };
        }

        BreakDecision::None
    }

    /// Advances the state machine by `elapsed_seconds`.
    pub fn tick(
        &mut self,
        elapsed_seconds: u64,
        idle_ms: u64,
        in_pomodoro_break: bool,
        dnd_enabled: bool,
        is_fullscreen_video: bool,
    ) -> BreakDecision {
        if idle_ms > AFK_SUPPRESSION_MS {
            self.phase = BreakEnginePhase::PausedAfk;
            self.continuous_seconds = 0;
            self.break_remaining_seconds = 0;
            return BreakDecision::Suppressed {
                reason: "User is AFK/idle",
            };
        }

        if let BreakEnginePhase::OnBreak(_) = self.phase {
            if elapsed_seconds >= self.break_remaining_seconds {
                self.break_remaining_seconds = 0;
                self.phase = BreakEnginePhase::Focusing;
                self.continuous_seconds = 0;
            } else {
                self.break_remaining_seconds -= elapsed_seconds;
            }
            return BreakDecision::None;
        }

        self.phase = BreakEnginePhase::Focusing;
        self.continuous_seconds = self.continuous_seconds.saturating_add(elapsed_seconds);

        let state = BreakEvaluationState {
            continuous_seconds: self.continuous_seconds,
            idle_ms,
            in_pomodoro_break,
            dnd_enabled,
            is_fullscreen_video,
        };
        let decision = Self::should_break(&self.settings, &state);
        if let BreakDecision::Trigger {
            break_type,
            duration_seconds,
        } = decision
        {
            self.phase = BreakEnginePhase::OnBreak(break_type);
            self.break_remaining_seconds = duration_seconds;
            self.breaks_taken = self.breaks_taken.saturating_add(1);
        }
        decision
    }

    /// Completes or skips the active break and resets the continuous focus timer.
    pub fn complete_break(&mut self) {
        self.phase = BreakEnginePhase::Focusing;
        self.break_remaining_seconds = 0;
        self.continuous_seconds = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triggers_eye_care_at_20_minutes() {
        let settings = BreakSettings::default();
        let decision = BreakEngine::should_break(
            &settings,
            &BreakEvaluationState {
                continuous_seconds: 1200,
                ..Default::default()
            },
        );
        assert_eq!(
            decision,
            BreakDecision::Trigger {
                break_type: BreakType::EyeCare,
                duration_seconds: 20
            }
        );
    }

    #[test]
    fn triggers_focus_stretch_at_50_minutes() {
        let settings = BreakSettings::default();
        let decision = BreakEngine::should_break(
            &settings,
            &BreakEvaluationState {
                continuous_seconds: 3000,
                ..Default::default()
            },
        );
        assert_eq!(
            decision,
            BreakDecision::Trigger {
                break_type: BreakType::ContinuousFocus,
                duration_seconds: 300
            }
        );
    }

    #[test]
    fn posture_stretch_takes_priority_at_90_minutes() {
        let settings = BreakSettings::default();
        // 5400s is divisible by 5400 (90m) and also 1200? 5400 % 1200 = 600; 5400 % 3000 = 2400.
        // At 18000s (300m), 18000 is divisible by 5400? 18000 % 5400 = 1800. At 27000s (450m), divisible by 5400, 3000, and 1200!
        let decision = BreakEngine::should_break(
            &settings,
            &BreakEvaluationState {
                continuous_seconds: 27_000,
                ..Default::default()
            },
        );
        assert_eq!(
            decision,
            BreakDecision::Trigger {
                break_type: BreakType::PostureStretch,
                duration_seconds: 120
            }
        );
    }

    #[test]
    fn suppression_rules_block_breaks() {
        let settings = BreakSettings::default();
        let base = BreakEvaluationState {
            continuous_seconds: 1200,
            ..Default::default()
        };

        assert!(matches!(
            BreakEngine::should_break(
                &settings,
                &BreakEvaluationState {
                    idle_ms: 120_001,
                    ..base
                }
            ),
            BreakDecision::Suppressed { .. }
        ));
        assert!(matches!(
            BreakEngine::should_break(
                &settings,
                &BreakEvaluationState {
                    in_pomodoro_break: true,
                    ..base
                }
            ),
            BreakDecision::Suppressed { .. }
        ));
        assert!(matches!(
            BreakEngine::should_break(
                &settings,
                &BreakEvaluationState {
                    dnd_enabled: true,
                    ..base
                }
            ),
            BreakDecision::Suppressed { .. }
        ));
        assert!(matches!(
            BreakEngine::should_break(
                &settings,
                &BreakEvaluationState {
                    is_fullscreen_video: true,
                    ..base
                }
            ),
            BreakDecision::Suppressed { .. }
        ));
    }

    #[test]
    fn state_machine_ticks_through_break_and_resets_on_afk() {
        let mut engine = BreakEngine::default();
        let d1 = engine.tick(1200, 0, false, false, false);
        assert_eq!(
            d1,
            BreakDecision::Trigger {
                break_type: BreakType::EyeCare,
                duration_seconds: 20
            }
        );
        assert_eq!(engine.phase, BreakEnginePhase::OnBreak(BreakType::EyeCare));
        assert_eq!(engine.breaks_taken, 1);

        // Finish break
        engine.tick(20, 0, false, false, false);
        assert_eq!(engine.phase, BreakEnginePhase::Focusing);
        assert_eq!(engine.continuous_seconds, 0);

        // Accumulate 500s then go AFK -> resets continuous_seconds
        engine.tick(500, 0, false, false, false);
        assert_eq!(engine.continuous_seconds, 500);
        engine.tick(10, 150_000, false, false, false);
        assert_eq!(engine.phase, BreakEnginePhase::PausedAfk);
        assert_eq!(engine.continuous_seconds, 0);
    }
}
