//! Data models and privacy masking for Discord Rich Presence.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Official FlowTrack Pro Discord Application Client ID.
pub const DEFAULT_CLIENT_ID: &str = "1346850020310257777";
/// Discord Rich Presence rate-limit safety throttle (15 seconds).
pub const MIN_UPDATE_INTERVAL: Duration = Duration::from_secs(15);
/// Replacement `state` string when strict privacy masking is enabled.
pub const MASKED_STATE: &str = "Deep Focus Study Session";
/// Replacement `details` string when strict privacy masking is enabled.
pub const MASKED_DETAILS: &str = "Focused Learning";

/// Activity timestamps (epoch seconds).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityTimestamps {
    /// Session start timestamp (epoch seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u64>,
    /// Session end timestamp (epoch seconds).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<u64>,
}

/// Activity image assets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityAssets {
    /// Large image asset key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub large_image: Option<String>,
    /// Large image hover text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub large_text: Option<String>,
    /// Small image asset key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_image: Option<String>,
    /// Small image hover text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_text: Option<String>,
}

/// Discord Rich Presence activity payload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichPresenceActivity {
    /// Top-line details (e.g. course or subject name).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    /// Second-line state (e.g. current study task).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Optional start/end timestamps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamps: Option<ActivityTimestamps>,
    /// Optional icon assets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assets: Option<ActivityAssets>,
    /// Whether this activity is an instanced session.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<bool>,
}

/// Applies strict privacy masking when `mask_subject` is `true`, hiding
/// course and subject names behind generic focus labels.
#[must_use]
pub fn apply_privacy_mask(
    activity: &RichPresenceActivity,
    mask_subject: bool,
) -> RichPresenceActivity {
    let mut out = activity.clone();
    if mask_subject {
        out.state = Some(MASKED_STATE.to_string());
        if out.details.is_some() {
            out.details = Some(MASKED_DETAILS.to_string());
        }
    }
    out
}

/// Discord IPC handshake payload (`opcode 0`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandshakePayload {
    /// Protocol version (`1`).
    pub v: u32,
    /// Discord Application Client ID.
    pub client_id: String,
}

/// Arguments for `SET_ACTIVITY` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetActivityArgs {
    /// Current process ID.
    pub pid: u32,
    /// Activity to display (`None` clears presence).
    pub activity: Option<RichPresenceActivity>,
}

/// Discord `SET_ACTIVITY` frame payload (`opcode 1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetActivityPayload {
    /// Command name (`"SET_ACTIVITY"`).
    pub cmd: String,
    /// Command arguments.
    pub args: SetActivityArgs,
    /// Unique request nonce.
    pub nonce: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_mask_hides_course_and_subject_names() {
        let activity = RichPresenceActivity {
            details: Some("CS101: Operating Systems".to_string()),
            state: Some("Studying Page Replacement".to_string()),
            ..RichPresenceActivity::default()
        };

        let unmasked = apply_privacy_mask(&activity, false);
        assert_eq!(unmasked.details.as_deref(), Some("CS101: Operating Systems"));
        assert_eq!(unmasked.state.as_deref(), Some("Studying Page Replacement"));

        let masked = apply_privacy_mask(&activity, true);
        assert_eq!(masked.details.as_deref(), Some(MASKED_DETAILS));
        assert_eq!(masked.state.as_deref(), Some(MASKED_STATE));
    }
}
