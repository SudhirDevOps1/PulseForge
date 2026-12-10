//! Pure-Rust Discord Rich Presence IPC client over named pipes / Unix sockets.

pub mod client;
pub mod error;
pub mod frame;
pub mod models;

pub use client::{ipc_pipe_path, ipc_pipe_path_with_env, DiscordRpcClient, IpcStream, UpdateThrottle};
pub use error::RpcError;
pub use frame::{decode_frame, encode_frame, Frame, Opcode, MAX_FRAME_PAYLOAD_BYTES};
pub use models::{
    apply_privacy_mask, ActivityAssets, ActivityTimestamps, HandshakePayload,
    RichPresenceActivity, SetActivityArgs, SetActivityPayload, DEFAULT_CLIENT_ID,
    MASKED_DETAILS, MASKED_STATE, MIN_UPDATE_INTERVAL,
};

/// Returns the crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
