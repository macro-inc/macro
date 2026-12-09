//! The orphaned attachment scan's progress in a local JSON file
//! ([`ScanProgressStore`]), so a stopped scan resumes where it left off.

use documents_core::released_attachments::orphans::{ScanProgress, ScanProgressStore};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write as _;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod test;

/// A scan state file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ScanStateFileError {
    /// Reading, writing or replacing the file failed.
    #[error("could not read or write the scan state file {path:?}: {source}")]
    Io {
        /// The state file.
        path: PathBuf,
        /// The failure.
        source: std::io::Error,
    },
    /// The file holds something other than scan progress.
    #[error("{path:?} is not a scan state file: {source}")]
    Invalid {
        /// The state file.
        path: PathBuf,
        /// Why it does not parse.
        source: serde_json::Error,
    },
    /// The path refers to a directory, symlink or another special file.
    #[error("{0:?} must be a regular file or a new file in an existing directory")]
    InvalidPath(PathBuf),
    /// Another scan currently holds the checkpoint lock.
    #[error("another scan is using the state file {0:?}")]
    InUse(PathBuf),
    /// The checkpoint belongs to another deployment or predates target binding.
    #[error(
        "{path:?} does not record the selected environment {expected}; use another --state-file (and --after to restart from a verified cursor)"
    )]
    WrongEnvironment {
        /// The state file.
        path: PathBuf,
        /// The deployment selected by the operator.
        expected: String,
    },
}

/// Scan progress kept as JSON at one path.
pub struct ScanStateFile {
    path: PathBuf,
    environment: String,
}

#[derive(Deserialize)]
struct SavedProgress {
    environment: Option<String>,
    #[serde(flatten)]
    progress: ScanProgress,
}

#[derive(Serialize)]
struct Checkpoint<'a> {
    environment: &'a str,
    #[serde(flatten)]
    progress: &'a ScanProgress,
}

impl ScanStateFile {
    /// The state file at `path` for the selected deployment.
    pub fn new(path: PathBuf, environment: String) -> Self {
        Self { path, environment }
    }

    /// Exclusively reserve this checkpoint until the returned file is dropped.
    /// The sidecar stays at a stable path while the checkpoint is replaced.
    pub fn try_lock(&self) -> Result<File, ScanStateFileError> {
        let mut path = self.path.as_os_str().to_os_string();
        path.push(".lock");
        let path = PathBuf::from(path);
        let io_error = |source| ScanStateFileError::Io {
            path: path.clone(),
            source,
        };
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(io_error)?;

        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(TryLockError::WouldBlock) => Err(ScanStateFileError::InUse(self.path.clone())),
            Err(TryLockError::Error(error)) => Err(io_error(error)),
        }
    }

    /// The saved progress, or `None` when nothing was saved yet.
    pub fn load(&self) -> Result<Option<ScanProgress>, ScanStateFileError> {
        let parent = self
            .path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        if !parent.is_dir() {
            return Err(ScanStateFileError::InvalidPath(self.path.clone()));
        }
        let io_error = |source| ScanStateFileError::Io {
            path: self.path.clone(),
            source,
        };
        match std::fs::symlink_metadata(&self.path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return Err(ScanStateFileError::InvalidPath(self.path.clone())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(io_error(error)),
        }
        let bytes = std::fs::read(&self.path).map_err(io_error)?;
        let saved: SavedProgress =
            serde_json::from_slice(&bytes).map_err(|source| ScanStateFileError::Invalid {
                path: self.path.clone(),
                source,
            })?;
        if saved.environment.as_deref() != Some(self.environment.as_str()) {
            return Err(ScanStateFileError::WrongEnvironment {
                path: self.path.clone(),
                expected: self.environment.clone(),
            });
        }
        Ok(Some(saved.progress))
    }
}

impl ScanProgressStore for ScanStateFile {
    type Err = ScanStateFileError;

    /// Write beside the file and rename over it, so a scan stopped mid-write
    /// leaves the last complete progress.
    async fn save(&self, progress: &ScanProgress) -> Result<(), Self::Err> {
        let json = serde_json::to_vec_pretty(&Checkpoint {
            environment: &self.environment,
            progress,
        })
        .map_err(|source| ScanStateFileError::Invalid {
            path: self.path.clone(),
            source,
        })?;

        let written = self
            .path
            .with_file_name(format!(".orphan-scan-{}.tmp", uuid::Uuid::now_v7()));
        let io_error = |source| ScanStateFileError::Io {
            path: self.path.clone(),
            source,
        };
        let mut file = File::create_new(&written).map_err(io_error)?;
        let result = file.write_all(&json);
        drop(file);
        let result = result.and_then(|()| std::fs::rename(&written, &self.path));
        if result.is_err() {
            let _ = std::fs::remove_file(written);
        }
        result.map_err(io_error)
    }
}
