//! Durable native-session identities. No prompts or MCP credentials are stored here.

use super::acp_agent::TuiAgent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(test)]
mod test;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Record {
    pub version: u32,
    pub id: String,
    pub kind: TuiAgent,
    pub cwd: PathBuf,
    pub model: String,
    pub native_id: Option<String>,
    pub transcript: Option<PathBuf>,
    pub started: u64,
}

pub(crate) struct Store(pub PathBuf);

impl Store {
    fn path(&self, id: &str) -> std::io::Result<PathBuf> {
        let id = uuid::Uuid::parse_str(id).map_err(std::io::Error::other)?;
        Ok(self.0.join("sessions").join(format!("{id}.json")))
    }

    pub fn save(&self, record: &Record) -> std::io::Result<()> {
        use std::os::unix::fs::DirBuilderExt as _;
        let path = self.path(&record.id)?;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path.parent().unwrap_or(&self.0))?;
        crate::private_file::write(&path, &serde_json::to_vec(record)?)
    }

    pub fn load(&self, id: &str) -> std::io::Result<Record> {
        let record: Record = serde_json::from_slice(&std::fs::read(self.path(id)?)?)?;
        if record.version != 1 || record.id != id {
            return Err(std::io::Error::other(
                "unsupported or mismatched native session record",
            ));
        }
        Ok(record)
    }

    /// Every valid record. No sessions directory means no sessions; a
    /// record that cannot be read is logged and skipped, so one bad file
    /// does not hide the others.
    pub fn list(&self) -> std::io::Result<Vec<Record>> {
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
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            match self.load(id) {
                Ok(record) => records.push(record),
                Err(error) => tracing::warn!(
                    file = %path.display(),
                    kind = %error.kind(),
                    "skipped a native session record that could not be read"
                ),
            }
        }
        Ok(records)
    }
}
