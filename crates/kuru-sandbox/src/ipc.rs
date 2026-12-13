use crate::SandboxError;

const IPC_MAGIC: [u8; 2] = [0x4B, 0x52]; // "KR"
const HEADER_LEN: usize = 8;
const MAX_PAYLOAD_LEN: usize = 64 * 1024 * 1024; // 64 MB maximum frame size

/// Encodes an IPC frame with header: `[magic: 2B][msg_type: 2B][length: 4B][payload: N B]`.
pub fn encode_frame(msg_type: u16, payload: &[u8]) -> Result<Vec<u8>, SandboxError> {
    if payload.len() > MAX_PAYLOAD_LEN {
        return Err(SandboxError::Ipc(format!("Payload exceeds maximum allowed length: {}", payload.len())));
    }

    let mut frame = Vec::with_capacity(HEADER_LEN + payload.len());
    frame.extend_from_slice(&IPC_MAGIC);
    frame.extend_from_slice(&msg_type.to_le_bytes());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Decodes an IPC frame from a byte buffer.
/// Returns `Ok(Some((msg_type, payload, total_bytes_consumed)))` if a complete frame is available,
/// or `Ok(None)` if more data is required.
pub fn decode_frame(buffer: &[u8]) -> Result<Option<(u16, Vec<u8>, usize)>, SandboxError> {
    if buffer.len() < HEADER_LEN {
        return Ok(None);
    }

    if buffer[0..2] != IPC_MAGIC {
        return Err(SandboxError::Ipc("Invalid IPC frame magic bytes".into()));
    }

    let msg_type = u16::from_le_bytes([buffer[2], buffer[3]]);
    let payload_len = u32::from_le_bytes([buffer[4], buffer[5], buffer[6], buffer[7]]) as usize;

    if payload_len > MAX_PAYLOAD_LEN {
        return Err(SandboxError::Ipc(format!("Frame header declares excessive payload: {payload_len} bytes")));
    }

    let total_frame_len = HEADER_LEN + payload_len;
    if buffer.len() < total_frame_len {
        return Ok(None); // Need more bytes from pipe
    }

    let payload = buffer[HEADER_LEN..total_frame_len].to_vec();
    Ok(Some((msg_type, payload, total_frame_len)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ipc_framing_roundtrip() {
        let original_payload = b"kuru-render-surface-ready";
        let encoded = encode_frame(101, original_payload).unwrap();

        let decoded = decode_frame(&encoded).unwrap();
        assert!(decoded.is_some());
        let (msg_type, payload, consumed) = decoded.unwrap();
        assert_eq!(msg_type, 101);
        assert_eq!(payload, original_payload);
        assert_eq!(consumed, encoded.len());
    }

    #[test]
    fn test_ipc_partial_buffer() {
        let original_payload = b"large-frame-chunk";
        let encoded = encode_frame(42, original_payload).unwrap();

        // Pass truncated buffer (only header)
        let partial = decode_frame(&encoded[0..HEADER_LEN]).unwrap();
        assert!(partial.is_none());
    }
}
