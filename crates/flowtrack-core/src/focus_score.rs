use chrono::DateTime;
use serde::{Deserialize, Serialize};

use crate::models::{SessionStatus, StudySession};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FocusGrade {
    #[serde(rename = "A+")]
    APlus,
    A,
    B,
    C,
    D,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusScoreFactors {
    pub study_minutes: f64,
    pub completed_sessions: u32,
    pub total_planned_sessions: u32,
    pub break_adherence_count: Option<u32>,
    pub distraction_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusScoreBreakdown {
    pub score: u8,
    pub grade: FocusGrade,
    pub focus_time_points: u32,
    pub completion_points: u32,
    pub break_adherence_points: Option<u32>,
    pub distraction_penalty: i32,
}

/// Computes the transparent 0..=100 focus score with dynamic weight re-normalization
/// when break adherence data is unavailable.
pub fn calculate_focus_score(factors: &FocusScoreFactors) -> FocusScoreBreakdown {
    if factors.study_minutes <= 0.0 && factors.completed_sessions == 0 {
        return FocusScoreBreakdown {
            score: 0,
            grade: FocusGrade::D,
            focus_time_points: 0,
            completion_points: 0,
            break_adherence_points: factors.break_adherence_count.map(|_| 0),
            distraction_penalty: 0,
        };
    }

    let study_mins = factors.study_minutes.max(0.0);

    let (focus_time_points, completion_points, break_adherence_points) =
        match factors.break_adherence_count {
            Some(breaks) => {
                let ft = ((study_mins / 4.0).round() as u32).min(45);
                let comp = if factors.total_planned_sessions > 0 {
                    let ratio = (f64::from(factors.completed_sessions)
                        / f64::from(factors.total_planned_sessions))
                    .min(1.0);
                    (ratio * 30.0).round() as u32
                } else if factors.completed_sessions > 0 {
                    25
                } else {
                    0
                };
                let brk = (breaks.saturating_mul(5)).min(25);
                (ft, comp, Some(brk))
            }
            None => {
                let ft = ((study_mins / 3.0).round() as u32).min(60);
                let comp = if factors.total_planned_sessions > 0 {
                    let ratio = (f64::from(factors.completed_sessions)
                        / f64::from(factors.total_planned_sessions))
                    .min(1.0);
                    (ratio * 40.0).round() as u32
                } else if factors.completed_sessions > 0 {
                    35
                } else {
                    0
                };
                (ft, comp, None)
            }
        };

    let distraction_penalty = match factors.distraction_seconds {
        Some(secs) => {
            let mins_rounded = (secs as f64 / 60.0).round() as i32;
            (-mins_rounded.div_euclid(3)).max(-20)
        }
        None => 0,
    };

    let positive_subtotal =
        focus_time_points + completion_points + break_adherence_points.unwrap_or(0);
    let raw_score = (positive_subtotal as i32 + distraction_penalty).clamp(0, 100);
    let score = raw_score as u8;

    let grade = match score {
        90..=100 => FocusGrade::APlus,
        80..=89 => FocusGrade::A,
        65..=79 => FocusGrade::B,
        50..=64 => FocusGrade::C,
        _ => FocusGrade::D,
    };

    FocusScoreBreakdown {
        score,
        grade,
        focus_time_points,
        completion_points,
        break_adherence_points,
        distraction_penalty,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionValidationError {
    EmptySubject,
    InvalidStartTimestamp,
    InvalidEndTimestamp,
    EndBeforeStart,
    ZeroDurationCompleted,
    OverlapsExisting { conflicting_session_id: String },
}

/// Validates a [`StudySession`] for structural correctness and overlap against `existing`.
pub fn validate_session(
    candidate: &StudySession,
    existing: &[StudySession],
) -> Result<(), SessionValidationError> {
    if candidate.subject_id.trim().is_empty() {
        return Err(SessionValidationError::EmptySubject);
    }
    let start = DateTime::parse_from_rfc3339(&candidate.start_time)
        .map_err(|_| SessionValidationError::InvalidStartTimestamp)?;

    let end = match &candidate.end_time {
        Some(end_str) => {
            let parsed = DateTime::parse_from_rfc3339(end_str)
                .map_err(|_| SessionValidationError::InvalidEndTimestamp)?;
            if parsed < start {
                return Err(SessionValidationError::EndBeforeStart);
            }
            Some(parsed)
        }
        None => None,
    };

    if candidate.status == SessionStatus::Completed && candidate.actual_seconds == 0 {
        return Err(SessionValidationError::ZeroDurationCompleted);
    }

    if let Some(cand_end) = end {
        for other in existing {
            if other.id == candidate.id || other.status == SessionStatus::Cancelled {
                continue;
            }
            if let (Ok(o_start), Some(o_end_str)) = (
                DateTime::parse_from_rfc3339(&other.start_time),
                &other.end_time,
            ) {
                if let Ok(o_end) = DateTime::parse_from_rfc3339(o_end_str) {
                    // Half-open interval overlap: [start, cand_end) vs [o_start, o_end)
                    if start < o_end && o_start < cand_end {
                        return Err(SessionValidationError::OverlapsExisting {
                            conflicting_session_id: other.id.clone(),
                        });
                    }
                }
            }
        }
    }

    Ok(())
}

/// Clamps raw tracker delta seconds to avoid sleep/hibernate spikes (max 120s per tick).
pub fn clamp_tracker_delta(delta_seconds: u64, max_gap_seconds: u64) -> u64 {
    delta_seconds.min(max_gap_seconds)
}

/// Splits a tracker segment `(active_secs, afk_secs)` ensuring `active + afk == total`.
pub fn split_active_and_afk(total_seconds: u64, is_afk: bool) -> (u64, u64) {
    if is_afk {
        (0, total_seconds)
    } else {
        (total_seconds, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_activity_guard_returns_zero_and_grade_d() {
        let res = calculate_focus_score(&FocusScoreFactors {
            study_minutes: 0.0,
            completed_sessions: 0,
            total_planned_sessions: 4,
            break_adherence_count: Some(0),
            distraction_seconds: None,
        });
        assert_eq!(res.score, 0);
        assert_eq!(res.grade, FocusGrade::D);
    }

    #[test]
    fn four_component_model_hits_100_at_max() {
        let res = calculate_focus_score(&FocusScoreFactors {
            study_minutes: 180.0,
            completed_sessions: 4,
            total_planned_sessions: 4,
            break_adherence_count: Some(5),
            distraction_seconds: Some(0),
        });
        assert_eq!(res.focus_time_points, 45);
        assert_eq!(res.completion_points, 30);
        assert_eq!(res.break_adherence_points, Some(25));
        assert_eq!(res.score, 100);
        assert_eq!(res.grade, FocusGrade::APlus);
    }

    #[test]
    fn two_component_renormalized_model_and_distraction_penalty() {
        let res = calculate_focus_score(&FocusScoreFactors {
            study_minutes: 180.0,
            completed_sessions: 2,
            total_planned_sessions: 2,
            break_adherence_count: None,
            distraction_seconds: Some(900), // 15 mins -> -5 penalty
        });
        assert_eq!(res.focus_time_points, 60);
        assert_eq!(res.completion_points, 40);
        assert_eq!(res.break_adherence_points, None);
        assert_eq!(res.distraction_penalty, -5);
        assert_eq!(res.score, 95);
        assert_eq!(res.grade, FocusGrade::APlus);
    }

    #[test]
    fn distraction_penalty_capped_at_minus_20() {
        let res = calculate_focus_score(&FocusScoreFactors {
            study_minutes: 60.0,
            completed_sessions: 1,
            total_planned_sessions: 0,
            break_adherence_count: None,
            distraction_seconds: Some(36_000),
        });
        assert_eq!(res.distraction_penalty, -20);
        // 20 + 35 - 20 = 35
        assert_eq!(res.score, 35);
        assert_eq!(res.grade, FocusGrade::D);
    }

    #[test]
    fn session_validation_detects_overlap_and_bad_bounds() {
        let existing = vec![StudySession {
            id: "s-1".into(),
            subject_id: "math".into(),
            start_time: "2026-03-01T10:00:00Z".into(),
            end_time: Some("2026-03-01T11:00:00Z".into()),
            planned_minutes: 60,
            actual_seconds: 3600,
            notes: None,
            tags: None,
            status: SessionStatus::Completed,
            is_overdue: None,
            streak_contribution: None,
            color_tag: None,
            manual_entry: None,
            series_id: None,
            parent_session_id: None,
            created_at: None,
            updated_at: None,
        }];

        let overlapping = StudySession {
            id: "s-2".into(),
            start_time: "2026-03-01T10:30:00Z".into(),
            end_time: Some("2026-03-01T11:30:00Z".into()),
            ..existing[0].clone()
        };
        assert_eq!(
            validate_session(&overlapping, &existing),
            Err(SessionValidationError::OverlapsExisting {
                conflicting_session_id: "s-1".into()
            })
        );

        let non_overlapping = StudySession {
            id: "s-3".into(),
            start_time: "2026-03-01T11:00:00Z".into(),
            end_time: Some("2026-03-01T12:00:00Z".into()),
            ..existing[0].clone()
        };
        assert_eq!(validate_session(&non_overlapping, &existing), Ok(()));
    }

    #[test]
    fn tracker_math_helpers() {
        assert_eq!(clamp_tracker_delta(500, 120), 120);
        assert_eq!(clamp_tracker_delta(45, 120), 45);
        assert_eq!(split_active_and_afk(30, false), (30, 0));
        assert_eq!(split_active_and_afk(30, true), (0, 30));
    }
}
