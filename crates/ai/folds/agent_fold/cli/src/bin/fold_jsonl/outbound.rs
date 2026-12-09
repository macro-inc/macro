//! Filesystem adapter for reading local JSONL session recordings.

#[cfg(test)]
mod test;

use std::io;
use std::path::Path;

use crate::core::RecordingReader;

/// Reads a JSONL session recording from the local filesystem.
pub(crate) struct FsRecordingReader;

impl RecordingReader for FsRecordingReader {
    fn read_to_string(&self, path: &Path) -> Result<String, io::Error> {
        std::fs::read_to_string(path)
    }
}
