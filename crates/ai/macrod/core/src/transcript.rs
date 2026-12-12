//! Pure zero-I/O JSONL transcript framing and cursor state.
//!
//! File opening, seeking, and Unix `(dev, ino)` inspection live in thin
//! adapters in `macrod_cli`; all byte-offset advancement, replacement checks,
//! UTF-8 validation, and bounded-batch framing happen purely here.

use crate::domain::TranscriptBatchLimit;

/// Failure detected while validating file state or framing JSONL bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("native transcript was replaced or truncated; reload the session")]
    ReplacedOrTruncated,
    #[error("native transcript record exceeds {} bytes", limit.bytes())]
    RecordExceedsLimit { limit: TranscriptBatchLimit },
    #[error("native transcript contains invalid UTF-8: {message}")]
    InvalidUtf8 { message: String },
}

/// Complete lines decoded from a single raw byte chunk and the number of bytes
/// consumed (including the final `\n`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBatch {
    pub lines: Vec<String>,
    pub bytes_consumed: u64,
}

/// Pure byte-offset and optional filesystem identity cursor.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ByteCursor {
    pub offset: u64,
    pub identity: Option<(u64, u64)>,
}

impl ByteCursor {
    /// Verify the file was neither truncated below `self.offset` nor replaced
    /// by a different `(dev, ino)` inode. Updates `self.identity` on first read.
    pub fn check_file_state(
        &mut self,
        file_len: u64,
        current_identity: Option<(u64, u64)>,
    ) -> Result<(), FrameError> {
        let replaced = match (self.identity, current_identity) {
            (Some(old), Some(curr)) => old != curr,
            _ => false,
        };
        if file_len < self.offset || replaced {
            return Err(FrameError::ReplacedOrTruncated);
        }
        if let Some(curr) = current_identity {
            self.identity = Some(curr);
        }
        Ok(())
    }

    /// Decode complete newline-terminated UTF-8 lines from `bytes` (read
    /// starting at `self.offset` up to `limit`) and advance `self.offset`.
    pub fn consume_chunk(
        &mut self,
        bytes: &[u8],
        limit: TranscriptBatchLimit,
    ) -> Result<Vec<String>, FrameError> {
        let batch = decode_complete_lines(bytes, limit)?;
        self.offset += batch.bytes_consumed;
        Ok(batch.lines)
    }
}

/// Decode complete `\n`-terminated UTF-8 lines from `bytes` without touching
/// trailing partial bytes.
pub fn decode_complete_lines(
    bytes: &[u8],
    limit: TranscriptBatchLimit,
) -> Result<FrameBatch, FrameError> {
    let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
        return if bytes.len() as u64 >= limit.bytes() {
            Err(FrameError::RecordExceedsLimit { limit })
        } else {
            Ok(FrameBatch {
                lines: Vec::new(),
                bytes_consumed: 0,
            })
        };
    };
    let text = std::str::from_utf8(&bytes[..end]).map_err(|error| FrameError::InvalidUtf8 {
        message: error.to_string(),
    })?;
    let lines = text.lines().map(str::to_owned).collect();
    Ok(FrameBatch {
        lines,
        bytes_consumed: end as u64 + 1,
    })
}
