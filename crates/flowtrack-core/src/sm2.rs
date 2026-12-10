use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

pub const MIN_EASE_FACTOR: f64 = 1.3;
pub const DEFAULT_EASE_FACTOR: f64 = 2.5;
pub const DEFAULT_MAX_INTERVAL: u32 = 365;
pub const LEECH_LAPSE_THRESHOLD: u32 = 8;

/// User recall grade for a flashcard review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReviewGrade {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl ReviewGrade {
    /// Maps a 1..=4 review grade to SuperMemo-2 quality `q` in `{0, 3, 4, 5}`.
    pub fn to_quality(self) -> u8 {
        match self {
            Self::Again => 0,
            Self::Hard => 3,
            Self::Good => 4,
            Self::Easy => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CardPhase {
    Learning,
    #[default]
    Review,
    Relearning,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SM2CardData {
    pub repetition: u32,
    pub ease_factor: f64,
    pub interval: u32,
    pub next_review_date: String,
    pub next_review_at: Option<String>,
    pub phase: CardPhase,
    pub learning_step: u32,
    pub lapses: u32,
    pub leech: bool,
}

impl Default for SM2CardData {
    fn default() -> Self {
        Self {
            repetition: 0,
            ease_factor: DEFAULT_EASE_FACTOR,
            interval: 0,
            next_review_date: "1970-01-01".to_string(),
            next_review_at: None,
            phase: CardPhase::Learning,
            learning_step: 0,
            lapses: 0,
            leech: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScheduleOptions {
    pub card_id: Option<String>,
    pub max_interval: u32,
    pub reference_time: DateTime<Utc>,
}

impl Default for ScheduleOptions {
    fn default() -> Self {
        Self {
            card_id: None,
            max_interval: DEFAULT_MAX_INTERVAL,
            reference_time: Utc::now(),
        }
    }
}

/// Computes a deterministic interval fuzz offset in `[-5%, +5%]` for intervals >= 7 days.
pub fn calculate_deterministic_fuzz(interval: u32, seed: &str) -> i32 {
    if interval < 7 {
        return 0;
    }
    let mut hash: i32 = 0;
    for ch in seed.chars() {
        hash = hash
            .wrapping_shl(5)
            .wrapping_sub(hash)
            .wrapping_add(ch as i32);
    }
    let bucket = (hash.unsigned_abs() % 1000) as f64 / 1000.0;
    let factor = (bucket - 0.5) * 0.10;
    (interval as f64 * factor).round() as i32
}

/// Updates ease factor using the SuperMemo-2 formula, clamped at [`MIN_EASE_FACTOR`] (1.3).
pub fn update_ease_factor(current_ef: f64, quality: u8) -> f64 {
    let q_diff = 5.0 - f64::from(quality);
    let delta = 0.1 - q_diff * (0.08 + q_diff * 0.02);
    (current_ef + delta).max(MIN_EASE_FACTOR)
}

/// Evaluates an Anki/SM-2 card review and returns the updated card state.
pub fn review_card(card: &SM2CardData, grade: ReviewGrade, opts: &ScheduleOptions) -> SM2CardData {
    let quality = grade.to_quality();
    let new_ef = update_ease_factor(card.ease_factor, quality);
    let ref_dt = opts.reference_time;
    let ref_date = ref_dt.date_naive();

    let mut next = card.clone();
    next.ease_factor = new_ef;

    // Lapse / Failure (q < 3, i.e. Again)
    if quality < 3 {
        next.lapses = next.lapses.saturating_add(1);
        if next.lapses >= LEECH_LAPSE_THRESHOLD {
            next.leech = true;
        }
        next.repetition = 0;
        next.phase = CardPhase::Relearning;
        next.learning_step = 0;
        next.interval = 0;
        let due_dt = ref_dt + Duration::minutes(1);
        next.next_review_at = Some(due_dt.to_rfc3339());
        next.next_review_date = due_dt.date_naive().format("%Y-%m-%d").to_string();
        return next;
    }

    // Passing grades (q >= 3)
    match next.phase {
        CardPhase::Learning | CardPhase::Relearning => match quality {
            3 => {
                // Hard: repeat current intra-day step
                let mins = if next.learning_step == 0 { 1 } else { 10 };
                next.repetition = 0;
                next.interval = 0;
                let due_dt = ref_dt + Duration::minutes(mins);
                next.next_review_at = Some(due_dt.to_rfc3339());
                next.next_review_date = due_dt.date_naive().format("%Y-%m-%d").to_string();
                return next;
            }
            4 => {
                // Good: advance step 0 -> step 1 (+10m), or graduate to Review (interval = 1d)
                if next.learning_step == 0 {
                    next.learning_step = 1;
                    next.interval = 0;
                    let due_dt = ref_dt + Duration::minutes(10);
                    next.next_review_at = Some(due_dt.to_rfc3339());
                    next.next_review_date = due_dt.date_naive().format("%Y-%m-%d").to_string();
                    return next;
                }
                next.phase = CardPhase::Review;
                next.learning_step = 0;
                next.repetition = 1;
                next.interval = 1;
            }
            _ => {
                // Easy (q == 5): graduate immediately
                next.phase = CardPhase::Review;
                next.learning_step = 0;
                next.repetition = 1;
                next.interval = (4.0 * new_ef).round().max(1.0) as u32;
            }
        },
        CardPhase::Review => {
            let base_interval = match next.repetition {
                0 => 1,
                1 => 6,
                _ => match quality {
                    3 => ((next.interval as f64 * 1.2).round() as u32).max(next.repetition + 1),
                    4 => (next.interval as f64 * new_ef).round() as u32,
                    _ => (next.interval as f64 * new_ef * 1.3).round() as u32,
                },
            };
            next.repetition = next.repetition.saturating_add(1);
            next.interval = base_interval;
        }
    }

    // Apply deterministic fuzz & clamp for graduated review intervals
    let date_str = ref_date.format("%Y-%m-%d").to_string();
    let seed = opts
        .card_id
        .clone()
        .unwrap_or_else(|| format!("{}-{}-{}", next.repetition, next.interval, date_str));
    let fuzz = calculate_deterministic_fuzz(next.interval, &seed);
    let fuzzed = (next.interval as i64 + i64::from(fuzz)).clamp(1, i64::from(opts.max_interval));
    next.interval = fuzzed as u32;

    let due_date = ref_date + Duration::days(i64::from(next.interval));
    next.next_review_date = due_date.format("%Y-%m-%d").to_string();
    next.next_review_at = None;
    next
}

/// Checks whether a card is due at `now`.
pub fn is_card_due(card: &SM2CardData, now: DateTime<Utc>) -> bool {
    if let Some(ref ts) = card.next_review_at {
        if let Ok(parsed) = DateTime::parse_from_rfc3339(ts) {
            return parsed.with_timezone(&Utc) <= now;
        }
    }
    if let Ok(due_date) = NaiveDate::parse_from_str(&card.next_review_date, "%Y-%m-%d") {
        return due_date <= now.date_naive();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ref_dt() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap()
    }

    #[test]
    fn sm2_review_progression_follows_1_6_and_ef_product() {
        let mut card = SM2CardData {
            repetition: 0,
            ease_factor: 2.5,
            interval: 0,
            phase: CardPhase::Review,
            ..Default::default()
        };
        let opts = ScheduleOptions {
            card_id: Some("card-1".into()),
            max_interval: 365,
            reference_time: ref_dt(),
        };

        card = review_card(&card, ReviewGrade::Good, &opts);
        assert_eq!(card.repetition, 1);
        assert_eq!(card.interval, 1);
        assert!((card.ease_factor - 2.5).abs() < 1e-9);

        card = review_card(&card, ReviewGrade::Good, &opts);
        assert_eq!(card.repetition, 2);
        assert_eq!(card.interval, 6);

        card = review_card(&card, ReviewGrade::Good, &opts);
        assert_eq!(card.repetition, 3);
        // 6 * 2.5 = 15, plus/minus <= 5% fuzz (14..=16)
        assert!((14..=16).contains(&card.interval));
    }

    #[test]
    fn ease_factor_never_drops_below_1_3() {
        let mut card = SM2CardData {
            ease_factor: 1.35,
            phase: CardPhase::Review,
            repetition: 3,
            interval: 10,
            ..Default::default()
        };
        let opts = ScheduleOptions {
            reference_time: ref_dt(),
            ..Default::default()
        };
        for _ in 0..5 {
            card = review_card(&card, ReviewGrade::Again, &opts);
            assert!(card.ease_factor >= MIN_EASE_FACTOR);
        }
        assert!((card.ease_factor - MIN_EASE_FACTOR).abs() < 1e-9);
    }

    #[test]
    fn lapses_trigger_leech_at_eight() {
        let mut card = SM2CardData {
            phase: CardPhase::Review,
            ..Default::default()
        };
        let opts = ScheduleOptions {
            reference_time: ref_dt(),
            ..Default::default()
        };
        for i in 1..=7 {
            card = review_card(&card, ReviewGrade::Again, &opts);
            assert_eq!(card.lapses, i);
            assert!(!card.leech);
        }
        card = review_card(&card, ReviewGrade::Again, &opts);
        assert_eq!(card.lapses, 8);
        assert!(card.leech);
        assert_eq!(card.phase, CardPhase::Relearning);
    }

    #[test]
    fn learning_steps_graduate_on_second_good() {
        let card = SM2CardData::default();
        let opts = ScheduleOptions {
            reference_time: ref_dt(),
            ..Default::default()
        };
        let step1 = review_card(&card, ReviewGrade::Good, &opts);
        assert_eq!(step1.phase, CardPhase::Learning);
        assert_eq!(step1.learning_step, 1);
        assert!(step1.next_review_at.is_some());

        let graduated = review_card(&step1, ReviewGrade::Good, &opts);
        assert_eq!(graduated.phase, CardPhase::Review);
        assert_eq!(graduated.repetition, 1);
        assert_eq!(graduated.interval, 1);
        assert!(graduated.next_review_at.is_none());
    }

    #[test]
    fn deterministic_fuzz_is_zero_below_7_and_stable_above() {
        assert_eq!(calculate_deterministic_fuzz(6, "abc"), 0);
        let f1 = calculate_deterministic_fuzz(30, "card-xyz");
        let f2 = calculate_deterministic_fuzz(30, "card-xyz");
        assert_eq!(f1, f2);
        assert!((-2..=2).contains(&f1));
    }

    #[test]
    fn is_card_due_checks_timestamp_and_date() {
        let now = ref_dt();
        let due_ts = SM2CardData {
            next_review_at: Some((now - Duration::seconds(5)).to_rfc3339()),
            ..Default::default()
        };
        assert!(is_card_due(&due_ts, now));

        let future_ts = SM2CardData {
            next_review_at: Some((now + Duration::minutes(5)).to_rfc3339()),
            ..Default::default()
        };
        assert!(!is_card_due(&future_ts, now));
    }
}
