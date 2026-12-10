//! Core domain models, math utilities, and security contracts for FlowTrack Pro.

pub mod break_engine;
pub mod categorizer;
pub mod crypto;
pub mod digest;
pub mod flowtime;
pub mod focus_score;
pub mod models;
pub mod regex_categorizer;
pub mod sm2;

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
