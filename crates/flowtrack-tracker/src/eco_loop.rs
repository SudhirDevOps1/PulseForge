//! Adaptive Eco-Loop state machine for low-CPU window tracking.
//!
//! Matches FlowTrack Pro's Eco-Loop invariants:
//! - Active typing (`idle_secs <= 20`): `3.0s` poll interval
//! - Idle / passive reading (`20 < idle_secs < afk_threshold`): `4.5s` poll interval
//! - AFK (`idle_secs >= afk_threshold`, default `60s`): `6.0s` poll interval
//! - Periodic checkpoint every `60s` even if the foreground window has not changed
//! - Atomic disk flush trigger every `30s` when dirty

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::TrackerError;
use crate::sampler::{ActiveWindowInfo, SystemSampler};

/// Default polling interval during active typing/interaction (3.0s).
pub const ACTIVE_POLL_INTERVAL: Duration = Duration::from_millis(3_000);
/// Default polling interval during passive reading/idle (4.5s).
pub const IDLE_READING_POLL_INTERVAL: Duration = Duration::from_millis(4_500);
/// Default polling interval while AFK (6.0s).
pub const AFK_POLL_INTERVAL: Duration = Duration::from_millis(6_000);
/// Default idle threshold separating active typing from passive reading (20s).
pub const DEFAULT_READING_THRESHOLD_SECS: u64 = 20;
/// Default idle threshold separating passive reading from AFK (60s).
pub const DEFAULT_AFK_THRESHOLD_SECS: u64 = 60;
/// Default periodic segment checkpoint interval (60s).
pub const DEFAULT_CHECKPOINT_INTERVAL_MS: u64 = 60_000;
/// Default atomic disk flush interval (30s).
pub const DEFAULT_DISK_FLUSH_INTERVAL_MS: u64 = 30_000;

/// Current adaptive polling tier of the Eco-Loop state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PollState {
    /// User is actively typing or moving the mouse (`idle_secs <= reading_threshold_secs`).
    Active,
    /// User is passively reading (`reading_threshold_secs < idle_secs < afk_threshold_secs`).
    IdleReading,
    /// User is AFK (`idle_secs >= afk_threshold_secs`).
    Afk,
}

impl PollState {
    /// Returns the poll interval associated with this state under the given config.
    #[must_use]
    pub fn poll_interval(self, config: &EcoLoopConfig) -> Duration {
        match self {
            Self::Active => config.active_interval,
            Self::IdleReading => config.idle_reading_interval,
            Self::Afk => config.afk_interval,
        }
    }
}

/// Configuration for [`EcoLoopPoller`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcoLoopConfig {
    /// Poll interval when active (default `3.0s`).
    pub active_interval: Duration,
    /// Poll interval when idle/reading (default `4.5s`).
    pub idle_reading_interval: Duration,
    /// Poll interval when AFK (default `6.0s`).
    pub afk_interval: Duration,
    /// Seconds of idle time after which the poller enters `IdleReading` (default `20`).
    pub reading_threshold_secs: u64,
    /// Seconds of idle time at or above which the poller enters `Afk` (default `60`).
    pub afk_threshold_secs: u64,
    /// Maximum duration of a single live segment before checkpointing (default `60_000` ms).
    pub checkpoint_interval_ms: u64,
    /// Interval between atomic disk flush triggers when dirty (default `30_000` ms).
    pub disk_flush_interval_ms: u64,
}

impl Default for EcoLoopConfig {
    fn default() -> Self {
        Self {
            active_interval: ACTIVE_POLL_INTERVAL,
            idle_reading_interval: IDLE_READING_POLL_INTERVAL,
            afk_interval: AFK_POLL_INTERVAL,
            reading_threshold_secs: DEFAULT_READING_THRESHOLD_SECS,
            afk_threshold_secs: DEFAULT_AFK_THRESHOLD_SECS,
            checkpoint_interval_ms: DEFAULT_CHECKPOINT_INTERVAL_MS,
            disk_flush_interval_ms: DEFAULT_DISK_FLUSH_INTERVAL_MS,
        }
    }
}

impl EcoLoopConfig {
    /// Validates threshold ordering and non-zero intervals.
    pub fn validate(&self) -> Result<(), TrackerError> {
        if self.reading_threshold_secs >= self.afk_threshold_secs {
            return Err(TrackerError::InvalidConfig(
                "reading_threshold_secs must be less than afk_threshold_secs".to_string(),
            ));
        }
        if self.checkpoint_interval_ms == 0 || self.disk_flush_interval_ms == 0 {
            return Err(TrackerError::InvalidConfig(
                "checkpoint_interval_ms and disk_flush_interval_ms must be > 0".to_string(),
            ));
        }
        Ok(())
    }
}

/// A completed or checkpointed foreground activity segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivitySegment {
    /// Process name (e.g. `"Code"`).
    pub process: String,
    /// Window title.
    pub title: String,
    /// Segment start timestamp in epoch milliseconds.
    pub start_ms: u64,
    /// Segment end timestamp in epoch milliseconds.
    pub end_ms: u64,
    /// Whether the user was AFK during this segment.
    pub is_afk: bool,
}

impl ActivitySegment {
    /// Duration of the segment in milliseconds.
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        self.end_ms.saturating_sub(self.start_ms)
    }
}

/// In-progress foreground window session.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ActiveSegment {
    window: ActiveWindowInfo,
    start_ms: u64,
    is_afk: bool,
}

/// Output produced by a single [`EcoLoopPoller::tick`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollTickOutcome {
    /// Current polling state after evaluating `idle_seconds()`.
    pub state: PollState,
    /// Delay to wait before scheduling the next tick.
    pub next_delay: Duration,
    /// Observed idle seconds from the sampler.
    pub idle_secs: u64,
    /// Observed foreground window.
    pub window: ActiveWindowInfo,
    /// Segment emitted due to window change, AFK transition, or 60s checkpoint.
    pub flushed_segment: Option<ActivitySegment>,
    /// True when dirty data has exceeded the 30s atomic disk flush interval.
    pub should_flush_disk: bool,
}

/// Adaptive Eco-Loop poller driven by a [`SystemSampler`].
pub struct EcoLoopPoller<S: SystemSampler> {
    sampler: S,
    config: EcoLoopConfig,
    state: PollState,
    current: Option<ActiveSegment>,
    last_disk_flush_ms: Option<u64>,
    dirty: bool,
}

impl<S: SystemSampler> EcoLoopPoller<S> {
    /// Creates a new [`EcoLoopPoller`] with the given sampler and configuration.
    pub fn new(sampler: S, config: EcoLoopConfig) -> Result<Self, TrackerError> {
        config.validate()?;
        Ok(Self {
            sampler,
            config,
            state: PollState::Active,
            current: None,
            last_disk_flush_ms: None,
            dirty: false,
        })
    }

    /// Creates a new [`EcoLoopPoller`] with [`EcoLoopConfig::default()`].
    pub fn with_defaults(sampler: S) -> Self {
        Self {
            sampler,
            config: EcoLoopConfig::default(),
            state: PollState::Active,
            current: None,
            last_disk_flush_ms: None,
            dirty: false,
        }
    }

    /// Returns the current [`PollState`].
    #[must_use]
    pub fn state(&self) -> PollState {
        self.state
    }

    /// Returns a reference to the underlying [`EcoLoopConfig`].
    #[must_use]
    pub fn config(&self) -> &EcoLoopConfig {
        &self.config
    }

    /// Returns whether there are un-flushed segments pending disk persistence.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Classifies `idle_secs` into the corresponding [`PollState`].
    #[must_use]
    pub fn classify_idle(&self, idle_secs: u64) -> PollState {
        if idle_secs >= self.config.afk_threshold_secs {
            PollState::Afk
        } else if idle_secs > self.config.reading_threshold_secs {
            PollState::IdleReading
        } else {
            PollState::Active
        }
    }

    /// Executes one poll tick at `now_ms` (epoch milliseconds).
    ///
    /// Queries `idle_seconds()` and `active_window()` from the [`SystemSampler`],
    /// updates the Eco-Loop state, checkpoints if window/AFK changed or 60s elapsed,
    /// and signals `should_flush_disk` when 30s have elapsed since the last flush.
    pub fn tick(&mut self, now_ms: u64) -> Result<PollTickOutcome, TrackerError> {
        let idle_secs = self.sampler.idle_seconds()?;
        let window = self.sampler.active_window()?;

        let next_state = self.classify_idle(idle_secs);
        self.state = next_state;
        let is_afk = next_state == PollState::Afk;
        let next_delay = next_state.poll_interval(&self.config);

        if self.last_disk_flush_ms.is_none() {
            self.last_disk_flush_ms = Some(now_ms);
        }

        let mut flushed_segment = None;

        match self.current.take() {
            None => {
                self.current = Some(ActiveSegment {
                    window: window.clone(),
                    start_ms: now_ms,
                    is_afk,
                });
            }
            Some(prev) => {
                let window_changed =
                    prev.window.process != window.process || prev.window.title != window.title;
                let afk_changed = prev.is_afk != is_afk;
                let checkpoint_due =
                    now_ms.saturating_sub(prev.start_ms) >= self.config.checkpoint_interval_ms;

                if window_changed || afk_changed || checkpoint_due {
                    flushed_segment = Some(ActivitySegment {
                        process: prev.window.process,
                        title: prev.window.title,
                        start_ms: prev.start_ms,
                        end_ms: now_ms,
                        is_afk: prev.is_afk,
                    });
                    self.dirty = true;
                    self.current = Some(ActiveSegment {
                        window: window.clone(),
                        start_ms: now_ms,
                        is_afk,
                    });
                } else {
                    self.current = Some(prev);
                }
            }
        }

        let should_flush_disk = if self.dirty {
            let last = self.last_disk_flush_ms.unwrap_or(now_ms);
            if now_ms.saturating_sub(last) >= self.config.disk_flush_interval_ms {
                self.last_disk_flush_ms = Some(now_ms);
                self.dirty = false;
                true
            } else {
                false
            }
        } else {
            false
        };

        Ok(PollTickOutcome {
            state: next_state,
            next_delay,
            idle_secs,
            window,
            flushed_segment,
            should_flush_disk,
        })
    }

    /// Flushes any active in-progress segment at a lifecycle boundary (suspend, lock, quit).
    pub fn flush_boundary(&mut self, now_ms: u64) -> Option<ActivitySegment> {
        let prev = self.current.take()?;
        self.dirty = false;
        self.last_disk_flush_ms = Some(now_ms);
        Some(ActivitySegment {
            process: prev.window.process,
            title: prev.window.title,
            start_ms: prev.start_ms,
            end_ms: now_ms,
            is_afk: prev.is_afk,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Clone)]
    struct MockSamplerState {
        window: ActiveWindowInfo,
        idle_secs: u64,
    }

    struct MockSystemSampler {
        inner: Arc<Mutex<MockSamplerState>>,
    }

    impl MockSystemSampler {
        fn new(process: &str, title: &str, idle_secs: u64) -> (Self, Arc<Mutex<MockSamplerState>>) {
            let state = Arc::new(Mutex::new(MockSamplerState {
                window: ActiveWindowInfo {
                    title: title.to_string(),
                    process: process.to_string(),
                    pid: 4242,
                    executable_path: None,
                },
                idle_secs,
            }));
            (
                Self {
                    inner: Arc::clone(&state),
                },
                state,
            )
        }
    }

    impl SystemSampler for MockSystemSampler {
        fn active_window(&self) -> Result<ActiveWindowInfo, TrackerError> {
            Ok(self.inner.lock().unwrap().window.clone())
        }

        fn idle_seconds(&self) -> Result<u64, TrackerError> {
            Ok(self.inner.lock().unwrap().idle_secs)
        }
    }

    #[test]
    fn eco_loop_transitions_between_active_reading_and_afk_intervals() {
        let (sampler, state) = MockSystemSampler::new("Code", "main.rs", 0);
        let mut poller = EcoLoopPoller::with_defaults(sampler);

        // Active typing: idle <= 20s -> 3.0s
        let t0 = poller.tick(1_000).unwrap();
        assert_eq!(t0.state, PollState::Active);
        assert_eq!(t0.next_delay, Duration::from_millis(3_000));
        assert!(t0.flushed_segment.is_none());

        // Passive reading: 20 < idle < 60 -> 4.5s
        state.lock().unwrap().idle_secs = 35;
        let t1 = poller.tick(4_000).unwrap();
        assert_eq!(t1.state, PollState::IdleReading);
        assert_eq!(t1.next_delay, Duration::from_millis(4_500));
        assert!(t1.flushed_segment.is_none());

        // AFK: idle >= 60 -> 6.0s, and AFK transition flushes prior segment
        state.lock().unwrap().idle_secs = 60;
        let t2 = poller.tick(8_500).unwrap();
        assert_eq!(t2.state, PollState::Afk);
        assert_eq!(t2.next_delay, Duration::from_millis(6_000));
        let seg = t2.flushed_segment.expect("AFK transition should flush segment");
        assert_eq!(seg.process, "Code");
        assert_eq!(seg.duration_ms(), 7_500);
        assert!(!seg.is_afk);

        // Returning to active typing flushes AFK segment
        state.lock().unwrap().idle_secs = 2;
        let t3 = poller.tick(14_500).unwrap();
        assert_eq!(t3.state, PollState::Active);
        assert_eq!(t3.next_delay, Duration::from_millis(3_000));
        let afk_seg = t3.flushed_segment.expect("Return from AFK should flush segment");
        assert!(afk_seg.is_afk);
        assert_eq!(afk_seg.duration_ms(), 6_000);
    }

    #[test]
    fn checkpoints_at_60s_and_triggers_atomic_disk_flush_at_30s() {
        let (sampler, state) = MockSystemSampler::new("Code", "lib.rs", 5);
        let mut poller = EcoLoopPoller::with_defaults(sampler);

        // Initial tick at t=0
        let t0 = poller.tick(0).unwrap();
        assert!(!t0.should_flush_disk);

        // Window change at t=10_000 marks dirty, but < 30s so no disk flush yet
        state.lock().unwrap().window.title = "eco_loop.rs".to_string();
        let t1 = poller.tick(10_000).unwrap();
        assert!(t1.flushed_segment.is_some());
        assert!(!t1.should_flush_disk);
        assert!(poller.is_dirty());

        // At t=30_000, disk flush triggers
        let t2 = poller.tick(30_000).unwrap();
        assert!(t2.flushed_segment.is_none());
        assert!(t2.should_flush_disk);
        assert!(!poller.is_dirty());

        // Same window held until t=70_000 (60s since segment started at t=10_000) -> 60s checkpoint
        let t3 = poller.tick(70_000).unwrap();
        let checkpoint = t3.flushed_segment.expect("60s checkpoint should emit segment");
        assert_eq!(checkpoint.title, "eco_loop.rs");
        assert_eq!(checkpoint.start_ms, 10_000);
        assert_eq!(checkpoint.end_ms, 70_000);
        assert_eq!(checkpoint.duration_ms(), 60_000);
        // 40s since last disk flush at 30_000 -> disk flush also triggers immediately
        assert!(t3.should_flush_disk);
    }

    #[test]
    fn flush_boundary_emits_current_segment_and_clears_dirty() {
        let (sampler, _) = MockSystemSampler::new("firefox", "Rust Docs", 1);
        let mut poller = EcoLoopPoller::with_defaults(sampler);

        poller.tick(5_000).unwrap();
        let seg = poller
            .flush_boundary(12_500)
            .expect("boundary should flush active segment");
        assert_eq!(seg.process, "firefox");
        assert_eq!(seg.title, "Rust Docs");
        assert_eq!(seg.duration_ms(), 7_500);
        assert!(!poller.is_dirty());
        assert!(poller.flush_boundary(13_000).is_none());
    }

    #[test]
    fn rejects_invalid_config_thresholds() {
        let (sampler, _) = MockSystemSampler::new("Code", "main.rs", 0);
        let bad = EcoLoopConfig {
            reading_threshold_secs: 60,
            afk_threshold_secs: 60,
            ..EcoLoopConfig::default()
        };
        assert!(EcoLoopPoller::new(sampler, bad).is_err());
    }
}
