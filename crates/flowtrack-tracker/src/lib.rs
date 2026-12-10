//! Adaptive Eco-Loop window tracker and OS idle detection for FlowTrack Pro.

pub mod blocker;
pub mod eco_loop;
pub mod error;
pub mod git_correlator;
pub mod sampler;

pub use blocker::{evaluate_strict_block, BlockDecision, StrictBlockRule};
#[cfg(windows)]
pub use blocker::minimize_window;
pub use eco_loop::{
    ActivitySegment, EcoLoopConfig, EcoLoopPoller, PollState, PollTickOutcome,
    ACTIVE_POLL_INTERVAL, AFK_POLL_INTERVAL, DEFAULT_AFK_THRESHOLD_SECS,
    DEFAULT_CHECKPOINT_INTERVAL_MS, DEFAULT_DISK_FLUSH_INTERVAL_MS,
    DEFAULT_READING_THRESHOLD_SECS, IDLE_READING_POLL_INTERVAL,
};
pub use error::TrackerError;
pub use git_correlator::{parse_git_log_output, scan_local_git_commits, GitCommitEntry};
pub use sampler::{ActiveWindowInfo, NativeSystemSampler, SystemSampler};

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
