use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Maximum number of activity entries retained in the in-memory activity log.
pub const ACTIVITY_LOG_CAP: usize = 2000;

/// Pushes an [`ActivityEntry`] into `log`, evicting the oldest entries (FIFO)
/// so that `log.len()` never exceeds [`ACTIVITY_LOG_CAP`].
pub fn push_activity_capped(log: &mut Vec<ActivityEntry>, entry: ActivityEntry) {
    if log.len() >= ACTIVITY_LOG_CAP {
        let overflow = log.len() - ACTIVITY_LOG_CAP + 1;
        log.drain(..overflow);
    }
    log.push(entry);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subject {
    pub id: String,
    pub name: String,
    pub color: String,
    pub target_hours: Option<f64>,
    pub weekly_goal_minutes: Option<u32>,
    pub emoji: Option<String>,
    pub url: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Planned,
    InProgress,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudySession {
    pub id: String,
    pub subject_id: String,
    pub start_time: String,
    pub end_time: Option<String>,
    pub planned_minutes: u32,
    pub actual_seconds: u64,
    pub notes: Option<String>,
    pub tags: Option<Vec<String>>,
    pub status: SessionStatus,
    pub is_overdue: Option<bool>,
    pub streak_contribution: Option<bool>,
    pub color_tag: Option<String>,
    pub manual_entry: Option<bool>,
    pub series_id: Option<String>,
    pub parent_session_id: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub subject_id: Option<String>,
    pub estimated_minutes: Option<u32>,
    pub actual_minutes: Option<u32>,
    pub status: String,
    pub priority: Option<String>,
    pub due_date: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub app_name: String,
    pub raw_process: String,
    pub title: String,
    pub duration_seconds: u64,
    pub active_seconds: u64,
    pub afk_seconds: u64,
    pub start_time: String,
    pub date: String,
    pub hour: u8,
    pub minute: u8,
    pub is_afk: bool,
    pub idle_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flashcard {
    pub id: String,
    pub subject_id: Option<String>,
    pub front: String,
    pub back: String,
    pub tags: Vec<String>,
    pub repetition: u32,
    pub ease_factor: f64,
    pub interval: u32,
    pub next_review_date: String,
    pub next_review_at: Option<String>,
    pub phase: String,
    pub learning_step: u32,
    pub lapses: u32,
    pub leech: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamCountdown {
    pub id: String,
    pub title: String,
    pub subject_id: Option<String>,
    pub exam_date: String,
    pub target_score: Option<String>,
    pub notes: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyNote {
    pub id: String,
    pub title: String,
    pub content: String,
    pub category: String,
    pub subject_id: Option<String>,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteboardSlide {
    pub id: String,
    pub title: String,
    pub canvas_json: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteboardDeck {
    pub id: String,
    pub title: String,
    pub slides: Vec<WhiteboardSlide>,
    pub active_slide_id: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindMapDoc {
    pub id: String,
    pub title: String,
    pub nodes_json: String,
    pub relationships_json: Option<String>,
    pub layout_mode: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub daily_goal_hours: f64,
    pub strict_mode: bool,
    pub theme: String,
    pub eye_care_2020_enabled: bool,
    pub continuous_focus_50_enabled: bool,
    pub posture_stretch_90_enabled: bool,
    pub ocr_enabled: bool,
    pub mask_subject_in_rpc: bool,
    #[serde(default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            daily_goal_hours: 4.0,
            strict_mode: false,
            theme: "ocean".to_string(),
            eye_care_2020_enabled: true,
            continuous_focus_50_enabled: true,
            posture_stretch_90_enabled: true,
            ocr_enabled: false,
            mask_subject_in_rpc: false,
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tombstone {
    pub id: String,
    pub table_name: String,
    pub deleted_at: String,
}

/// Alias matching `DATA_MODEL_AND_STORAGE.md`.
pub type SyncTombstone = Tombstone;

#[cfg(test)]
mod tests {
    use super::*;

    fn make_activity(id: usize) -> ActivityEntry {
        ActivityEntry {
            id: format!("act-{id}"),
            app_name: "Code".to_string(),
            raw_process: "Code.exe".to_string(),
            title: "main.rs".to_string(),
            duration_seconds: 10,
            active_seconds: 10,
            afk_seconds: 0,
            start_time: "2026-01-01T10:00:00Z".to_string(),
            date: "2026-01-01".to_string(),
            hour: 10,
            minute: 0,
            is_afk: false,
            idle_seconds: 0,
        }
    }

    #[test]
    fn activity_log_cap_enforces_fifo_eviction() {
        let mut log = Vec::new();
        for i in 0..2050 {
            push_activity_capped(&mut log, make_activity(i));
        }
        assert_eq!(log.len(), ACTIVITY_LOG_CAP);
        assert_eq!(log.first().unwrap().id, "act-50");
        assert_eq!(log.last().unwrap().id, "act-2049");
    }

    #[test]
    fn domain_structs_serde_roundtrip() {
        let subject = Subject {
            id: "sub-1".into(),
            name: "Algorithms".into(),
            color: "#6366f1".into(),
            target_hours: Some(12.0),
            weekly_goal_minutes: Some(300),
            emoji: Some("📘".into()),
            url: None,
            created_at: Some("2026-01-01T00:00:00Z".into()),
            updated_at: None,
        };
        let json = serde_json::to_string(&subject).unwrap();
        assert!(json.contains("\"targetHours\""));
        let decoded: Subject = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, subject);

        let session = StudySession {
            id: "ses-1".into(),
            subject_id: "sub-1".into(),
            start_time: "2026-01-01T09:00:00Z".into(),
            end_time: Some("2026-01-01T09:50:00Z".into()),
            planned_minutes: 50,
            actual_seconds: 3000,
            notes: None,
            tags: Some(vec!["deep-work".into()]),
            status: SessionStatus::Completed,
            is_overdue: None,
            streak_contribution: Some(true),
            color_tag: None,
            manual_entry: Some(false),
            series_id: None,
            parent_session_id: None,
            created_at: None,
            updated_at: None,
        };
        let s_json = serde_json::to_string(&session).unwrap();
        let s_dec: StudySession = serde_json::from_str(&s_json).unwrap();
        assert_eq!(s_dec, session);

        let task = Task {
            id: "t-1".into(),
            title: "Solve DP".into(),
            description: None,
            subject_id: Some("sub-1".into()),
            estimated_minutes: Some(45),
            actual_minutes: None,
            status: "todo".into(),
            priority: Some("high".into()),
            due_date: None,
            created_at: "2026-01-01T08:00:00Z".into(),
            completed_at: None,
        };
        assert_eq!(
            serde_json::from_str::<Task>(&serde_json::to_string(&task).unwrap()).unwrap(),
            task
        );

        let card = Flashcard {
            id: "fc-1".into(),
            subject_id: Some("sub-1".into()),
            front: "What is Dijkstra's complexity?".into(),
            back: "O((V + E) log V)".into(),
            tags: vec!["graphs".into()],
            repetition: 2,
            ease_factor: 2.5,
            interval: 6,
            next_review_date: "2026-01-07".into(),
            next_review_at: None,
            phase: "review".into(),
            learning_step: 0,
            lapses: 0,
            leech: false,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<Flashcard>(&serde_json::to_string(&card).unwrap()).unwrap(),
            card
        );

        let exam = ExamCountdown {
            id: "ex-1".into(),
            title: "Midterm".into(),
            subject_id: Some("sub-1".into()),
            exam_date: "2026-02-15".into(),
            target_score: Some("95%".into()),
            notes: None,
            created_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<ExamCountdown>(&serde_json::to_string(&exam).unwrap()).unwrap(),
            exam
        );

        let note = StudyNote {
            id: "n-1".into(),
            title: "Trees".into(),
            content: "AVL rotations".into(),
            category: "cs".into(),
            subject_id: None,
            pinned: true,
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<StudyNote>(&serde_json::to_string(&note).unwrap()).unwrap(),
            note
        );

        let deck = WhiteboardDeck {
            id: "wb-1".into(),
            title: "System Design".into(),
            slides: vec![WhiteboardSlide {
                id: "s-1".into(),
                title: "Slide 1".into(),
                canvas_json: "{}".into(),
            }],
            active_slide_id: "s-1".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<WhiteboardDeck>(&serde_json::to_string(&deck).unwrap())
                .unwrap(),
            deck
        );

        let mm = MindMapDoc {
            id: "mm-1".into(),
            title: "Rust Ownership".into(),
            nodes_json: "[]".into(),
            relationships_json: None,
            layout_mode: Some("balanced".into()),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<MindMapDoc>(&serde_json::to_string(&mm).unwrap()).unwrap(),
            mm
        );

        let settings = AppSettings::default();
        assert_eq!(
            serde_json::from_str::<AppSettings>(&serde_json::to_string(&settings).unwrap())
                .unwrap(),
            settings
        );

        let tomb = Tombstone {
            id: "sub-99".into(),
            table_name: "subjects".into(),
            deleted_at: "2026-01-02T00:00:00Z".into(),
        };
        assert_eq!(
            serde_json::from_str::<Tombstone>(&serde_json::to_string(&tomb).unwrap()).unwrap(),
            tomb
        );
    }
}
