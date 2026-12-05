//! Push-based NDJSON line splitting: bytes in, complete lines out.

use super::SyncStreamError;

/// Longest accepted line. A Soup page of 500 full rows stays far below it,
/// but the server caps a page by items, not bytes (an `email-content` page
/// carries message bodies), so this is the backstop.
///
/// It is also part of what a run holds in memory: hosts bound the bytes they
/// read ahead of the cache (16 MiB plus the chunk read while waiting for
/// room), but a line the decoder has not completed yet stays in its buffer
/// until its newline arrives, and a completed line is copied out and parsed
/// into a frame before the chunk's budget returns. So a run holds at most
/// the read-ahead, plus one unfinished line of up to this size, plus that
/// line's copy and parsed frame.
pub const MAX_SYNC_LINE_BYTES: usize = 64 * 1024 * 1024;

/// Splits a byte stream into newline-terminated lines across chunk boundaries.
#[derive(Debug, Default)]
pub struct NdjsonDecoder {
    buffer: Vec<u8>,
    /// Bytes of `buffer` already known to contain no newline.
    scanned: usize,
}

impl NdjsonDecoder {
    /// Appends `bytes` and returns every line it completes, without the
    /// newline (`\n`, optionally preceded by `\r`). Blank lines are skipped.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, SyncStreamError> {
        self.buffer.extend_from_slice(bytes);
        let mut lines = Vec::new();
        let mut start = 0;
        let mut search = self.scanned;
        while let Some(offset) = self.buffer[search..].iter().position(|byte| *byte == b'\n') {
            let end = search + offset;
            let mut line = &self.buffer[start..end];
            if let Some(stripped) = line.strip_suffix(b"\r") {
                line = stripped;
            }
            // A line that arrived whole in one chunk never sat in the buffer
            // long enough for the check below, so check it before copying it.
            if line.len() > MAX_SYNC_LINE_BYTES {
                return Err(too_long());
            }
            if !line.iter().all(u8::is_ascii_whitespace) {
                lines.push(line.to_vec());
            }
            start = end + 1;
            search = start;
        }
        self.buffer.drain(..start);
        self.scanned = self.buffer.len();
        // The unfinished line already exceeds the limit: fail before the
        // rest of it arrives.
        if self.buffer.len() > MAX_SYNC_LINE_BYTES {
            return Err(too_long());
        }
        Ok(lines)
    }

    /// Fails when the stream ended inside a line.
    pub fn finish(&self) -> Result<(), SyncStreamError> {
        if self.buffer.iter().all(u8::is_ascii_whitespace) {
            Ok(())
        } else {
            Err(SyncStreamError::Truncated(
                "stream ended inside a line".to_owned(),
            ))
        }
    }
}

fn too_long() -> SyncStreamError {
    SyncStreamError::Decode(format!("a line exceeds {MAX_SYNC_LINE_BYTES} bytes"))
}
