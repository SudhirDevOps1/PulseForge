//! Binary frame encoder and decoder for Discord IPC (`4B LE opcode` + `4B LE length` + JSON).

use serde_json::Value;

use crate::error::RpcError;

/// Maximum allowed IPC payload size (16 MiB) to guard against malformed length headers.
pub const MAX_FRAME_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Discord IPC binary frame opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Opcode {
    /// Initial client handshake (`v` and `client_id`).
    Handshake = 0,
    /// Standard JSON command frame (`SET_ACTIVITY`, etc.).
    Frame = 1,
    /// Connection close frame.
    Close = 2,
    /// Heartbeat ping from Discord.
    Ping = 3,
    /// Heartbeat pong reply to Discord.
    Pong = 4,
}

impl TryFrom<i32> for Opcode {
    type Error = RpcError;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Handshake),
            1 => Ok(Self::Frame),
            2 => Ok(Self::Close),
            3 => Ok(Self::Ping),
            4 => Ok(Self::Pong),
            other => Err(RpcError::InvalidFrame(format!("unknown opcode: {other}"))),
        }
    }
}

/// Decoded Discord IPC frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Frame opcode.
    pub opcode: Opcode,
    /// Parsed UTF-8 JSON payload.
    pub payload: Value,
}

/// Encodes an [`Opcode`] and JSON [`Value`] into Discord's binary IPC wire format:
/// `[opcode: i32 LE][length: u32 LE][utf8 json bytes]`.
pub fn encode_frame(opcode: Opcode, payload: &Value) -> Result<Vec<u8>, RpcError> {
    let json_bytes = serde_json::to_vec(payload)?;
    let len_u32 = u32::try_from(json_bytes.len())
        .map_err(|_| RpcError::InvalidFrame("payload exceeds u32::MAX".to_string()))?;

    let mut buf = Vec::with_capacity(8 + json_bytes.len());
    buf.extend_from_slice(&(opcode as i32).to_le_bytes());
    buf.extend_from_slice(&len_u32.to_le_bytes());
    buf.extend_from_slice(&json_bytes);
    Ok(buf)
}

/// Decodes a single Discord IPC frame from `bytes`, returning `(Frame, bytes_consumed)`.
pub fn decode_frame(bytes: &[u8]) -> Result<(Frame, usize), RpcError> {
    if bytes.len() < 8 {
        return Err(RpcError::InvalidFrame(
            "incomplete frame header (< 8 bytes)".to_string(),
        ));
    }

    let raw_opcode = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let opcode = Opcode::try_from(raw_opcode)?;

    let payload_len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if payload_len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(RpcError::InvalidFrame(format!(
            "payload length {payload_len} exceeds limit"
        )));
    }

    let total_len = 8 + payload_len;
    if bytes.len() < total_len {
        return Err(RpcError::InvalidFrame(format!(
            "incomplete frame payload: expected {total_len} bytes, got {}",
            bytes.len()
        )));
    }

    let payload: Value = serde_json::from_slice(&bytes[8..total_len])?;
    Ok((Frame { opcode, payload }, total_len))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn roundtrips_handshake_and_activity_frames() {
        let payload = json!({
            "v": 1,
            "client_id": "1346850020310257777"
        });
        let encoded = encode_frame(Opcode::Handshake, &payload).unwrap();

        // Verify 4B LE opcode (0) and 4B LE length
        assert_eq!(&encoded[0..4], &0i32.to_le_bytes());
        let expected_len = (encoded.len() - 8) as u32;
        assert_eq!(&encoded[4..8], &expected_len.to_le_bytes());

        let (decoded, consumed) = decode_frame(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded.opcode, Opcode::Handshake);
        assert_eq!(decoded.payload, payload);
    }

    #[test]
    fn rejects_truncated_header_and_unknown_opcode() {
        assert!(decode_frame(&[0, 1, 2]).is_err());

        let mut bad_op = Vec::new();
        bad_op.extend_from_slice(&99i32.to_le_bytes());
        bad_op.extend_from_slice(&2u32.to_le_bytes());
        bad_op.extend_from_slice(b"{}");
        assert!(decode_frame(&bad_op).is_err());
    }
}
