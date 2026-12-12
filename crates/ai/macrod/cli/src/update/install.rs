//! Staging a downloaded release next to the running executable, swapping it
//! in, and re-executing.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

#[cfg(all(test, unix))]
mod test;

/// The binary's name inside a release archive.
const EXECUTABLE_NAME: &str = if cfg!(windows) {
    "macrod.exe"
} else {
    "macrod"
};

/// Why a downloaded archive could not be staged.
#[derive(Debug, thiserror::Error)]
pub enum StageError {
    #[error("the checksum file holds no SHA-256 digest")]
    MalformedChecksum,
    #[error("checksum mismatch: published {published}, downloaded {downloaded}")]
    ChecksumMismatch {
        published: String,
        downloaded: String,
    },
    #[error("the archive holds no {EXECUTABLE_NAME}")]
    MissingExecutable,
    #[cfg(windows)]
    #[error("could not read the zip archive")]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Where the running executable lives, and where the updater puts a new
/// one: beside it on Unix, so the swap is a rename on one filesystem; in the
/// installation's `versions` folder on Windows ([`super::versions`]).
#[derive(Debug, Clone)]
pub struct Installation {
    executable: PathBuf,
}

impl Installation {
    /// The running executable, with symlinks resolved so the swap replaces
    /// the real file rather than the link to it.
    pub fn current() -> std::io::Result<Self> {
        Ok(Self::at(std::env::current_exe()?.canonicalize()?))
    }

    pub(super) fn at(executable: PathBuf) -> Self {
        Self { executable }
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// The verified new binary, waiting to be swapped in.
    #[cfg(not(windows))]
    fn staged_path(&self, _tag: &str) -> PathBuf {
        self.executable.with_file_name(".macrod.new")
    }

    #[cfg(windows)]
    fn staged_path(&self, tag: &str) -> PathBuf {
        super::versions::Versions::of_executable(&self.executable).staging_executable(tag)
    }

    /// Remove a staged binary an earlier run never swapped in. Best effort.
    pub fn remove_leftovers(&self) {
        #[cfg(not(windows))]
        {
            let leftover = self.staged_path("");
            if let Err(error) = std::fs::remove_file(&leftover)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::debug!(error = ?error, path = %leftover.display(), "could not remove an updater leftover");
            }
        }
    }

    /// Verify `archive` against the published `checksum` file, then write
    /// its executable to the staged path for `tag`. Nothing is left behind
    /// on failure.
    pub fn stage(&self, archive: &[u8], checksum: &str, tag: &str) -> Result<PathBuf, StageError> {
        verify_checksum(archive, checksum)?;
        let binary = extract_executable(archive)?;
        let staged = self.staged_path(tag);
        if let Some(parent) = staged.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_executable(&staged, &binary).inspect_err(|_| {
            let _ = std::fs::remove_file(&staged);
        })?;
        Ok(staged)
    }

    /// Put the staged binary where the running one is. The rename replaces
    /// it atomically while the running process keeps its open inode.
    #[cfg(not(windows))]
    pub fn swap(&self, staged: &Path) -> std::io::Result<()> {
        std::fs::rename(staged, &self.executable)
    }

    /// Make the staged version the one the launcher starts next.
    #[cfg(windows)]
    pub fn commit(&self, tag: &str) -> std::io::Result<PathBuf> {
        super::versions::Versions::of_executable(&self.executable).commit(tag)
    }
}

/// The checksum file is `sha256sum` output: the hex digest, then the name.
fn verify_checksum(archive: &[u8], checksum: &str) -> Result<(), StageError> {
    let published = checksum
        .split_whitespace()
        .next()
        .filter(|digest| lazy_regex::regex_is_match!(r"^[0-9a-fA-F]{64}$", digest))
        .ok_or(StageError::MalformedChecksum)?
        .to_ascii_lowercase();
    let downloaded = hex::encode(Sha256::digest(archive));
    if published == downloaded {
        Ok(())
    } else {
        Err(StageError::ChecksumMismatch {
            published,
            downloaded,
        })
    }
}

#[cfg(not(windows))]
fn extract_executable(archive: &[u8]) -> Result<Vec<u8>, StageError> {
    let mut entries = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in entries.entries()? {
        let mut entry = entry?;
        if entry.path()?.as_ref() == Path::new(EXECUTABLE_NAME) {
            let mut binary = Vec::new();
            entry.read_to_end(&mut binary)?;
            return Ok(binary);
        }
    }
    Err(StageError::MissingExecutable)
}

#[cfg(windows)]
fn extract_executable(archive: &[u8]) -> Result<Vec<u8>, StageError> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive))?;
    let mut entry = match archive.by_name(EXECUTABLE_NAME) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Err(StageError::MissingExecutable),
        Err(error) => return Err(error.into()),
    };
    let mut binary = Vec::new();
    entry.read_to_end(&mut binary)?;
    Ok(binary)
}

fn write_executable(path: &Path, binary: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;

    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        return Err(error);
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o755);
    }
    let mut file = options.open(path)?;
    file.write_all(binary)?;
    file.sync_all()
}

#[cfg(unix)]
macro_env_var::maybe_env_var! {
    struct MacrodApplyReceiptFd;
}

#[cfg(unix)]
pub(crate) const APPLY_RECEIPT_FD: &str = "MACROD_APPLY_RECEIPT_FD";

use super::ReleaseTag;
use crate::telemetry::operational::{
    OperationalApplyMethod, OperationalLogs, Record, UpdateResult,
};

/// A sealed-format receipt carried to the next image without exposing harness
/// attribution to child processes. The next image checks its version and pairing.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RestartReceipt {
    harness_id: harness_id::HarnessId,
    from: Option<ReleaseTag>,
    to: ReleaseTag,
    method: OperationalApplyMethod,
    active_prompts: u16,
    expected_handoff: bool,
}

impl RestartReceipt {
    pub(super) fn new(
        logs: &OperationalLogs,
        tag: &str,
        method: OperationalApplyMethod,
        active_prompts: usize,
        expected_handoff: bool,
    ) -> Option<Self> {
        Some(Self {
            harness_id: logs.harness_id()?,
            from: ReleaseTag::parse(super::VERSION),
            to: ReleaseTag::parse(tag)?,
            method,
            active_prompts: u16::try_from(active_prompts.min(10_000)).unwrap_or_default(),
            expected_handoff,
        })
    }

    pub(super) fn record(self, logs: &OperationalLogs, result: UpdateResult) {
        logs.record(Record::UpdateApply {
            from: self.from,
            to: self.to,
            method: self.method,
            active_prompts: self.active_prompts,
            result,
        });
    }

    fn matches(&self, logs: &OperationalLogs, running: &str) -> bool {
        ReleaseTag::parse(running) == Some(self.to) && logs.harness_id() == Some(self.harness_id)
    }

    pub(crate) fn confirm(self, logs: &OperationalLogs, from_handoff: bool, running: &str) {
        if !self.matches(logs, running) {
            return;
        }
        #[cfg(unix)]
        let mut receipt = self;
        #[cfg(unix)]
        if receipt.expected_handoff && !from_handoff {
            receipt.method = OperationalApplyMethod::FreshAgentFallback;
        }
        #[cfg(windows)]
        let receipt = {
            let _ = from_handoff;
            self
        };
        receipt.record(logs, UpdateResult::Restarted);
    }

    fn read(mut reader: impl std::io::Read) -> Option<Self> {
        let mut bytes = Vec::new();
        reader.by_ref().take(513).read_to_end(&mut bytes).ok()?;
        if bytes.len() > 512 {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }
}

#[cfg(unix)]
pub(crate) fn take_restart_receipt() -> Option<RestartReceipt> {
    use std::os::fd::{BorrowedFd, FromRawFd as _, OwnedFd, RawFd};

    let value = MacrodApplyReceiptFd::new()?;
    let raw = value.value()?.parse::<RawFd>().ok().filter(|fd| *fd > 2)?;
    // SAFETY: probe the descriptor number before claiming the unlinked receipt.
    let fd = unsafe { BorrowedFd::borrow_raw(raw) };
    let stat = rustix::fs::fstat(fd).ok()?;
    if rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::RegularFile
        || stat.st_nlink != 0
    {
        return None;
    }
    // SAFETY: this private descriptor belongs to the previous image's receipt.
    let file = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(raw) });
    RestartReceipt::read(file)
}

#[cfg(any(windows, test))]
pub(super) fn write_restart_marker(core: &Path, receipt: &RestartReceipt) -> std::io::Result<()> {
    let path = restart_marker(core, receipt.harness_id);
    // The new version lives in the current user's installation directory.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    serde_json::to_writer(&mut file, receipt).map_err(std::io::Error::other)?;
    file.sync_all()
}

#[cfg(windows)]
pub(super) fn take_restart_marker(logs: &OperationalLogs) -> Option<RestartReceipt> {
    read_restart_marker(&std::env::current_exe().ok()?, logs, super::VERSION)
}

#[cfg(any(windows, test))]
fn read_restart_marker(
    core: &Path,
    logs: &OperationalLogs,
    running: &str,
) -> Option<RestartReceipt> {
    let path = restart_marker(core, logs.harness_id()?);
    let receipt = RestartReceipt::read(std::fs::File::open(&path).ok()?)?;
    if !receipt.matches(logs, running) {
        return None;
    }
    std::fs::remove_file(path).ok()?;
    Some(receipt)
}

#[cfg(any(windows, test))]
fn restart_marker(core: &Path, harness_id: harness_id::HarnessId) -> std::path::PathBuf {
    core.with_file_name(format!(".operational-apply-{harness_id}.json"))
}

/// Replace this process with `executable`, running `arguments` (`argv`,
/// starting with `argv[0]`) in the same environment, handing it `agent` when
/// there is one. Returns only on failure, and then the agent is stopped.
///
/// Takes the path recorded before the swap: once the running file is
/// replaced, Linux reports this process's executable as deleted.
#[cfg(unix)]
pub async fn relaunch(
    executable: &Path,
    tag: &str,
    arguments: &[std::ffi::OsString],
    agent: Option<crate::handoff::HandedOffAgent>,
    logs: &crate::telemetry::operational::OperationalLogs,
) -> std::io::Error {
    use std::os::unix::process::CommandExt as _;

    use super::log::{self, ApplyMethod, UpdateEvent};

    logs.flush().await;
    let mut args = arguments.iter();
    let mut command = std::process::Command::new(executable);
    if let Some(arg0) = args.next() {
        command.arg0(arg0);
    }
    command
        .args(args)
        .env_remove(crate::handoff::HANDOFF_ENV)
        .env_remove(APPLY_RECEIPT_FD);
    // Held open until `exec`: the new image reads the state from it.
    let mut agent_state = None;
    let mut method = ApplyMethod::FreshAgentFallback;
    let active_prompts = agent
        .as_ref()
        .map_or(0, crate::handoff::HandedOffAgent::active_prompt_count);
    if let Some(agent) = &agent {
        match agent.prepare_exec() {
            Ok((state, number)) => {
                method = ApplyMethod::ExecveHandoff;
                command.env(crate::handoff::HANDOFF_ENV, number);
                agent_state = Some(state);
            }
            Err(error) => {
                method = ApplyMethod::FreshAgentFallback;
                tracing::warn!(error = %error, "could not hand the agent over; it restarts with macrod");
            }
        }
    }
    let applied = |result: String| {
        log::record(UpdateEvent::Apply {
            from: Some(super::VERSION.to_owned()),
            to: tag.to_owned(),
            method,
            active_prompts,
            result,
        });
    };
    let receipt = RestartReceipt::new(
        logs,
        tag,
        if method == ApplyMethod::ExecveHandoff || agent.is_none() {
            OperationalApplyMethod::ExecveHandoff
        } else {
            OperationalApplyMethod::FreshAgentFallback
        },
        active_prompts,
        agent_state.is_some(),
    );
    let receipt_fd = receipt.as_ref().and_then(|receipt| {
        let value = serde_json::to_vec(receipt).ok()?;
        let (fd, number) = crate::handoff::inherited_file(&value).ok()?;
        command.env(APPLY_RECEIPT_FD, number);
        Some(fd)
    });
    applied("restarting".to_owned());
    tracing::info!(to = tag, method = ?method, "restarting into the updated macrod");
    let error = command.exec();
    drop(receipt_fd);
    drop(agent_state);
    applied(format!("restart failed: {error}"));
    if let Some(receipt) = receipt {
        receipt.record(
            logs,
            crate::telemetry::operational::UpdateResult::RestartFailed,
        );
    }
    drop(agent);
    logs.flush().await;
    error
}
