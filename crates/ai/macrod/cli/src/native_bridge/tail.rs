//! Thin filesystem adapter over [`macrod_core::transcript::ByteCursor`].

use std::io::{Read as _, Seek as _};
use std::path::Path;

use macrod_core::domain::TranscriptBatchLimit;
use macrod_core::ports::{TranscriptFilePort, TranscriptReadError};
use macrod_core::transcript::ByteCursor;

/// Cross-platform JSONL transcript cursor backed by `std::fs::File` and pure
/// [`ByteCursor`] framing in `macrod_core`.
#[derive(Default)]
pub(crate) struct Cursor {
    inner: ByteCursor,
}

impl Cursor {
    pub(crate) fn offset(&self) -> u64 {
        self.inner.offset
    }

    /// Advance only over complete UTF-8 lines. A replaced or truncated log
    /// fails so the caller triggers an explicit history reload instead of
    /// replaying into live output.
    pub(crate) fn read(&mut self, path: &Path) -> std::io::Result<Vec<String>> {
        FsTranscriptFile
            .read_lines(path, &mut self.inner, TranscriptBatchLimit::MAX)
            .map_err(|error| match error {
                TranscriptReadError::Io(io_err) => io_err,
                TranscriptReadError::Frame(frame_err) => match frame_err {
                    macrod_core::transcript::FrameError::InvalidUtf8 { message } => {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, message)
                    }
                    other => std::io::Error::other(other.to_string()),
                },
            })
    }
}

/// Filesystem implementation of [`TranscriptFilePort`].
pub(crate) struct FsTranscriptFile;

impl TranscriptFilePort for FsTranscriptFile {
    type Error = std::io::Error;

    fn read_lines(
        &self,
        path: &Path,
        cursor: &mut ByteCursor,
        limit: TranscriptBatchLimit,
    ) -> Result<Vec<String>, TranscriptReadError<Self::Error>> {
        let mut file = std::fs::File::open(path).map_err(TranscriptReadError::Io)?;
        let metadata = file.metadata().map_err(TranscriptReadError::Io)?;
        #[cfg(unix)]
        let current_identity = {
            use std::os::unix::fs::MetadataExt as _;
            Some((metadata.dev(), metadata.ino()))
        };
        #[cfg(not(unix))]
        let current_identity = None;

        cursor.check_file_state(metadata.len(), current_identity)?;

        file.seek(std::io::SeekFrom::Start(cursor.offset))
            .map_err(TranscriptReadError::Io)?;
        let mut bytes = Vec::new();
        file.take(limit.bytes())
            .read_to_end(&mut bytes)
            .map_err(TranscriptReadError::Io)?;
        cursor
            .consume_chunk(&bytes, limit)
            .map_err(TranscriptReadError::Frame)
    }
}
