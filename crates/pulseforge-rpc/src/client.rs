//! Discord Rich Presence IPC client with 15s update throttling and privacy masking.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{
    error::RpcError,
    frame::{decode_frame, encode_frame, Frame, Opcode},
    models::{
        apply_privacy_mask, HandshakePayload, RichPresenceActivity, SetActivityArgs,
        SetActivityPayload, DEFAULT_CLIENT_ID, MIN_UPDATE_INTERVAL,
    },
};

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Trait alias for bidirectional async IPC streams (named pipe, Unix socket, or duplex test stream).
pub trait IpcStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> IpcStream for T {}

/// Computes the Discord IPC pipe/socket path for slot `index` (`0..=9`)
/// given explicit platform and environment overrides.
#[must_use]
pub fn ipc_pipe_path_with_env(
    index: u8,
    is_windows: bool,
    xdg_runtime_dir: Option<&str>,
    tmpdir: Option<&str>,
) -> PathBuf {
    if is_windows {
        return PathBuf::from(format!(r"\\.\pipe\discord-ipc-{index}"));
    }
    let dir = xdg_runtime_dir
        .filter(|s| !s.is_empty())
        .or_else(|| tmpdir.filter(|s| !s.is_empty()))
        .unwrap_or("/tmp");
    PathBuf::from(dir).join(format!("discord-ipc-{index}"))
}

/// Returns the OS-native Discord IPC pipe/socket path for slot `index` (`0..=9`).
#[must_use]
pub fn ipc_pipe_path(index: u8) -> PathBuf {
    let xdg = std::env::var("XDG_RUNTIME_DIR").ok();
    let tmp = std::env::var("TMPDIR")
        .or_else(|_| std::env::var("TMP"))
        .or_else(|_| std::env::var("TEMP"))
        .ok();
    ipc_pipe_path_with_env(
        index,
        cfg!(windows),
        xdg.as_deref(),
        tmp.as_deref(),
    )
}

/// Deterministic 15-second rate-limiter that queues the latest activity when throttled.
#[derive(Debug, Clone)]
pub struct UpdateThrottle {
    min_interval: Duration,
    last_sent: Option<Instant>,
    queued: Option<RichPresenceActivity>,
}

impl UpdateThrottle {
    /// Creates a new [`UpdateThrottle`] with the given minimum interval.
    #[must_use]
    pub fn new(min_interval: Duration) -> Self {
        Self {
            min_interval,
            last_sent: None,
            queued: None,
        }
    }

    /// Attempts to send `activity` at `now`.
    ///
    /// Returns `Some(activity)` if allowed immediately, or `None` if throttled
    /// (storing `activity` as the latest queued update).
    pub fn try_acquire(
        &mut self,
        now: Instant,
        activity: RichPresenceActivity,
    ) -> Option<RichPresenceActivity> {
        let can_send = match self.last_sent {
            None => true,
            Some(prev) => now.duration_since(prev) >= self.min_interval,
        };

        if can_send {
            self.last_sent = Some(now);
            self.queued = None;
            Some(activity)
        } else {
            self.queued = Some(activity);
            None
        }
    }

    /// Flushes the queued activity if the throttle interval has elapsed by `now`.
    pub fn flush_if_ready(&mut self, now: Instant) -> Option<RichPresenceActivity> {
        let can_send = match self.last_sent {
            None => true,
            Some(prev) => now.duration_since(prev) >= self.min_interval,
        };
        if can_send {
            if let Some(activity) = self.queued.take() {
                self.last_sent = Some(now);
                return Some(activity);
            }
        }
        None
    }

    /// Clears any pending queued activity (e.g. when presence is cleared).
    pub fn clear_queued(&mut self) {
        self.queued = None;
    }

    /// Returns `true` if an activity update is currently queued behind the throttle.
    #[must_use]
    pub fn has_queued(&self) -> bool {
        self.queued.is_some()
    }
}

impl Default for UpdateThrottle {
    fn default() -> Self {
        Self::new(MIN_UPDATE_INTERVAL)
    }
}

/// Async Discord Rich Presence IPC client.
pub struct DiscordRpcClient {
    stream: Box<dyn IpcStream>,
    client_id: String,
    mask_subject: bool,
    throttle: UpdateThrottle,
}

impl DiscordRpcClient {
    /// Connects to the first available local Discord IPC pipe (`discord-ipc-0..9`)
    /// and performs the `OP_HANDSHAKE` (`opcode 0`).
    pub async fn connect(client_id: impl Into<String>, mask_subject: bool) -> Result<Self, RpcError> {
        let client_id = {
            let cid = client_id.into();
            if cid.trim().is_empty() {
                DEFAULT_CLIENT_ID.to_string()
            } else {
                cid
            }
        };

        let stream = open_first_available_pipe().await?;
        Self::from_stream(stream, client_id, mask_subject).await
    }

    /// Wraps an already-opened [`IpcStream`] and sends the initial `OP_HANDSHAKE`.
    pub async fn from_stream<S: IpcStream + 'static>(
        stream: S,
        client_id: impl Into<String>,
        mask_subject: bool,
    ) -> Result<Self, RpcError> {
        let mut client = Self {
            stream: Box::new(stream),
            client_id: client_id.into(),
            mask_subject,
            throttle: UpdateThrottle::default(),
        };
        client.send_handshake().await?;
        Ok(client)
    }

    /// Enables or disables strict privacy masking at runtime.
    pub fn set_mask_subject(&mut self, mask_subject: bool) {
        self.mask_subject = mask_subject;
    }

    /// Returns whether strict privacy masking is enabled.
    #[must_use]
    pub fn mask_subject(&self) -> bool {
        self.mask_subject
    }

    /// Returns whether an update is queued behind the 15s throttle.
    #[must_use]
    pub fn has_queued_update(&self) -> bool {
        self.throttle.has_queued()
    }

    /// Sends `OP_HANDSHAKE` (`opcode 0`) with `{ "v": 1, "client_id": ... }`.
    pub async fn send_handshake(&mut self) -> Result<(), RpcError> {
        let payload = HandshakePayload {
            v: 1,
            client_id: self.client_id.clone(),
        };
        self.send_json(Opcode::Handshake, &serde_json::to_value(payload)?)
            .await
    }

    /// Sets Discord Rich Presence (`SET_ACTIVITY`, `opcode 1`), respecting the 15s throttle
    /// and applying strict privacy masking when enabled.
    ///
    /// Returns `Ok(true)` if sent immediately, or `Ok(false)` if throttled and queued.
    pub async fn set_activity(
        &mut self,
        activity: RichPresenceActivity,
        now: Instant,
    ) -> Result<bool, RpcError> {
        match self.throttle.try_acquire(now, activity) {
            Some(ready) => {
                self.send_activity_now(Some(ready)).await?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Flushes a queued activity update if the 15s throttle window has elapsed.
    pub async fn flush_queued(&mut self, now: Instant) -> Result<bool, RpcError> {
        if let Some(ready) = self.throttle.flush_if_ready(now) {
            self.send_activity_now(Some(ready)).await?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Clears the current Discord Rich Presence (`activity: null`).
    pub async fn clear_activity(&mut self) -> Result<(), RpcError> {
        self.throttle.clear_queued();
        self.send_activity_now(None).await
    }

    async fn send_activity_now(
        &mut self,
        activity: Option<RichPresenceActivity>,
    ) -> Result<(), RpcError> {
        let masked = activity.map(|a| apply_privacy_mask(&a, self.mask_subject));
        let seq = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let payload = SetActivityPayload {
            cmd: "SET_ACTIVITY".to_string(),
            args: SetActivityArgs {
                pid: std::process::id(),
                activity: masked,
            },
            nonce: format!("pulseforge-{}-{seq}", std::process::id()),
        };
        self.send_json(Opcode::Frame, &serde_json::to_value(payload)?)
            .await
    }

    /// Reads the next binary frame from the IPC stream and handles `Ping` -> `Pong`.
    pub async fn read_frame(&mut self) -> Result<Frame, RpcError> {
        let mut header = [0u8; 8];
        self.stream.read_exact(&mut header).await?;
        let payload_len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;

        let mut full = Vec::with_capacity(8 + payload_len);
        full.extend_from_slice(&header);
        full.resize(8 + payload_len, 0);
        self.stream.read_exact(&mut full[8..]).await?;

        let (frame, _) = decode_frame(&full)?;
        if frame.opcode == Opcode::Ping {
            self.send_json(Opcode::Pong, &frame.payload).await?;
        }
        Ok(frame)
    }

    async fn send_json(&mut self, opcode: Opcode, payload: &Value) -> Result<(), RpcError> {
        let bytes = encode_frame(opcode, payload)?;
        self.stream.write_all(&bytes).await?;
        self.stream.flush().await?;
        Ok(())
    }
}

#[cfg(windows)]
async fn open_first_available_pipe() -> Result<Box<dyn IpcStream>, RpcError> {
    use tokio::net::windows::named_pipe::ClientOptions;

    for idx in 0..=9 {
        let path = ipc_pipe_path(idx);
        if let Ok(client) = ClientOptions::new().open(&path) {
            return Ok(Box::new(client));
        }
    }
    Err(RpcError::PipeNotFound)
}

#[cfg(not(windows))]
async fn open_first_available_pipe() -> Result<Box<dyn IpcStream>, RpcError> {
    use tokio::net::UnixStream;

    for idx in 0..=9 {
        let path = ipc_pipe_path(idx);
        if let Ok(stream) = UnixStream::connect(&path).await {
            return Ok(Box::new(stream));
        }
    }
    Err(RpcError::PipeNotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read_one_frame<R: AsyncRead + Unpin>(reader: &mut R) -> Frame {
        let mut header = [0u8; 8];
        reader.read_exact(&mut header).await.unwrap();
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let mut buf = vec![0u8; 8 + len];
        buf[..8].copy_from_slice(&header);
        reader.read_exact(&mut buf[8..]).await.unwrap();
        let (frame, _) = decode_frame(&buf).unwrap();
        frame
    }

    #[test]
    fn formats_windows_and_unix_ipc_pipe_paths() {
        assert_eq!(
            ipc_pipe_path_with_env(0, true, None, None),
            PathBuf::from(r"\\.\pipe\discord-ipc-0")
        );
        assert_eq!(
            ipc_pipe_path_with_env(3, true, Some("/run/user/1000"), None),
            PathBuf::from(r"\\.\pipe\discord-ipc-3")
        );
        assert_eq!(
            ipc_pipe_path_with_env(2, false, Some("/run/user/1000"), Some("/tmp")),
            PathBuf::from("/run/user/1000/discord-ipc-2")
        );
        assert_eq!(
            ipc_pipe_path_with_env(9, false, None, None),
            PathBuf::from("/tmp/discord-ipc-9")
        );
    }

    #[tokio::test]
    async fn client_sends_handshake_masks_privacy_and_throttles_15s() {
        let (client_end, mut server_end) = tokio::io::duplex(4096);
        let mut client =
            DiscordRpcClient::from_stream(client_end, DEFAULT_CLIENT_ID, true)
                .await
                .unwrap();

        // 1. Handshake frame (opcode 0)
        let handshake = read_one_frame(&mut server_end).await;
        assert_eq!(handshake.opcode, Opcode::Handshake);
        assert_eq!(handshake.payload["v"], 1);
        assert_eq!(handshake.payload["client_id"], DEFAULT_CLIENT_ID);

        // 2. First SET_ACTIVITY sends immediately with privacy masking
        let t0 = Instant::now();
        let act1 = RichPresenceActivity {
            details: Some("Algorithms & Data Structures".to_string()),
            state: Some("Solving Graph DP".to_string()),
            ..RichPresenceActivity::default()
        };
        assert!(client.set_activity(act1, t0).await.unwrap());

        let frame1 = read_one_frame(&mut server_end).await;
        assert_eq!(frame1.opcode, Opcode::Frame);
        assert_eq!(frame1.payload["cmd"], "SET_ACTIVITY");
        assert_eq!(
            frame1.payload["args"]["activity"]["details"],
            "Focused Learning"
        );
        assert_eq!(
            frame1.payload["args"]["activity"]["state"],
            "Deep Focus Study Session"
        );

        // 3. Update within 15s is throttled and queued
        let act2 = RichPresenceActivity {
            details: Some("Linear Algebra".to_string()),
            state: Some("Eigenvalues".to_string()),
            ..RichPresenceActivity::default()
        };
        assert!(!client
            .set_activity(act2, t0 + Duration::from_secs(5))
            .await
            .unwrap());
        assert!(client.has_queued_update());

        // 4. Flushing before 15s does nothing; flushing at >= 15s sends queued update
        assert!(!client
            .flush_queued(t0 + Duration::from_secs(14))
            .await
            .unwrap());
        assert!(client
            .flush_queued(t0 + Duration::from_secs(15))
            .await
            .unwrap());
        assert!(!client.has_queued_update());

        let frame2 = read_one_frame(&mut server_end).await;
        assert_eq!(frame2.opcode, Opcode::Frame);
        assert_eq!(
            frame2.payload["args"]["activity"]["details"],
            "Focused Learning"
        );

        // 5. Clear activity sends null
        client.clear_activity().await.unwrap();
        let clear_frame = read_one_frame(&mut server_end).await;
        assert_eq!(clear_frame.opcode, Opcode::Frame);
        assert!(clear_frame.payload["args"]["activity"].is_null());
    }
}
