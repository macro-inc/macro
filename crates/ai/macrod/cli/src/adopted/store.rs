//! Filesystem implementation of [`macrod_core::ports::AdoptedStorePort`].
//!
//! Stores durable adopted-session records under
//! `~/.macrod/adopted/<harness_id>/sessions/<uuid>.json` using private
//! `0700` directories and `0600` atomic file writes.

use std::path::{Path, PathBuf};

use harness_id::HarnessId;
use macrod_core::adopted::{AdoptedRecord, RECORD_VERSION};
use macrod_core::domain::AdoptedSessionId;
use macrod_core::ports::AdoptedStorePort;

/// Persistent JSON-per-session store backed by the local filesystem.
#[derive(Debug, Clone)]
pub(crate) struct FsAdoptedStore(pub PathBuf);

impl FsAdoptedStore {
    /// Default storage root for one paired harness: `~/.macrod/adopted/<harness_id>`.
    pub(crate) fn default_for_harness(harness_id: HarnessId) -> Option<Self> {
        crate::config::macrod_directory()
            .map(|dir| Self(dir.join("adopted").join(harness_id.to_string())))
    }

    fn path(&self, id: AdoptedSessionId) -> PathBuf {
        self.0.join("sessions").join(id.filename())
    }
}

impl AdoptedStorePort for FsAdoptedStore {
    type Error = std::io::Error;

    fn save(&self, record: &AdoptedRecord) -> std::io::Result<()> {
        let path = self.path(record.acp_session_id);
        let parent = path.parent().unwrap_or(&self.0);
        create_private_dir(parent)?;
        crate::private_file::write(&path, &serde_json::to_vec(record)?)
    }

    fn load(&self, id: AdoptedSessionId) -> std::io::Result<AdoptedRecord> {
        let record: AdoptedRecord = serde_json::from_slice(&std::fs::read(self.path(id))?)?;
        if record.version != RECORD_VERSION || record.acp_session_id != id {
            return Err(std::io::Error::other(
                "unsupported or mismatched adopted session record",
            ));
        }
        Ok(record)
    }

    fn remove(&self, id: AdoptedSessionId) -> std::io::Result<()> {
        match std::fs::remove_file(self.path(id)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// Every valid adopted record. Missing directory means no sessions; a
    /// corrupt record is logged and skipped so one bad file never hides others.
    fn list(&self) -> std::io::Result<Vec<AdoptedRecord>> {
        let entries = match std::fs::read_dir(self.0.join("sessions")) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut records = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            let Ok(uuid) = uuid::Uuid::parse_str(stem) else {
                tracing::warn!(
                    file = %path.display(),
                    "skipped an adopted session file with a non-UUID name"
                );
                continue;
            };
            let id = AdoptedSessionId::from_uuid(uuid);
            match self.load(id) {
                Ok(record) => records.push(record),
                Err(error) => tracing::warn!(
                    file = %path.display(),
                    kind = %error.kind(),
                    "skipped an adopted session record that could not be read"
                ),
            }
        }
        Ok(records)
    }
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(path)
    }
}
