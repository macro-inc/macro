//! What the daemon keeps in the agent's home for the harness: the screen's
//! drive files (`screen.take`, `screen.release`) and harness id
//! (`screen.identify`), the clipboard's secret
//! marks (`clipboard.check`) and the Home Manager rebuild (`home.rebuild`).
//!
//! The agent runs as macro and can write its home, so every path below the
//! agent's home is opened without following a symlink (one `openat` per
//! component with `O_NOFOLLOW`, from the home, which the agent can't
//! replace; never `openat2`, which the unit's `RestrictSUIDSGID` filter
//! answers with `ENOSYS`), a file the agent may have placed is read only when it is
//! a regular file, and a file is replaced by a staged file created anew
//! (`O_EXCL`) and renamed over it. Files the agent reads are macro's, as
//! the harness's exec wrote them before.

mod clipboard;
mod home_manager;
mod screen;
#[cfg(test)]
pub(super) mod test;

use std::io::{Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rustix::fs::{AtFlags, CWD, FileType, Gid, Mode, OFlags, Uid};
use serde::Deserialize;
use teammate_guest_protocol::command::{
    ClipboardOutcome, HomeOutcome, ScreenCommand, ScreenOutcome,
};

pub(crate) use home_manager::{HomeManagerUnit, SystemctlHomeManager, status as home_status};

/// What `_agent.nix` gives the daemon (`--agent-home`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgentHomeConfig {
    /// The agent's home (`/home/macro/agent`).
    pub home: PathBuf,
    /// Its state directory, below `home` (`state`): the drive files and
    /// the harness id.
    pub state: PathBuf,
    /// Where the clipboard's secret marks are, below `state`
    /// (`shared/clipboard-secrets`).
    pub clipboard_marks: PathBuf,
    /// The Home Manager status, below `home`
    /// (`.local/state/macro-home/status`).
    pub home_status: PathBuf,
    /// The display gate's directory, out of the agent's view
    /// (`/run/macro-agent-screen`): its `driver` file shuts the gates.
    pub display_gate: PathBuf,
    /// The unit that rebuilds the Home Manager configuration
    /// (`macro-home-rebuild.service`).
    pub home_rebuild_unit: String,
    /// macro's user and group, which own the files the agent reads.
    pub user: u32,
    pub group: u32,
}

impl AgentHomeConfig {
    pub fn load(path: &Path) -> Result<Self, rootcause::Report> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
}

/// The agent's home, as the screen, clipboard and home commands use it.
pub(crate) struct AgentHome {
    config: AgentHomeConfig,
    home_manager: Box<dyn HomeManagerUnit>,
    /// One screen command at a time: they share staged names.
    screen: Mutex<()>,
}

impl AgentHome {
    pub fn new(config: AgentHomeConfig, home_manager: Box<dyn HomeManagerUnit>) -> Self {
        Self {
            config,
            home_manager,
            screen: Mutex::new(()),
        }
    }

    /// Run a screen command to its outcome, blocking: call it off the
    /// runtime.
    pub fn screen(&self, command: &ScreenCommand) -> ScreenOutcome {
        let _held = self
            .screen
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        screen::run(&self.config, command)
    }

    /// Whether a vault secret is marked on the agent's clipboard, blocking.
    pub fn clipboard(&self) -> ClipboardOutcome {
        clipboard::check(&self.config, clipboard::now())
    }

    /// Rebuild the Home Manager configuration, blocking (up to the unit's
    /// timeout). It records on the current span, which declares
    /// `status_before` and `status_after`.
    pub fn rebuild(&self) -> HomeOutcome {
        home_manager::rebuild(&self.config, self.home_manager.as_ref())
    }
}

/// The agent's home.
fn open_home(config: &AgentHomeConfig) -> std::io::Result<OwnedFd> {
    Ok(rustix::fs::openat(
        CWD,
        &config.home,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )?)
}

/// The directory `relative` below `directory`, through no symlink and never
/// above it: one `openat` per component, each `O_NOFOLLOW`. Not `openat2`
/// with `RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH`: systemd's
/// `RestrictSUIDSGID` can't inspect its flags, so it refuses it with
/// `ENOSYS`.
fn open_beneath(directory: &OwnedFd, relative: &Path) -> std::io::Result<OwnedFd> {
    let mut current: Option<OwnedFd> = None;
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "a path below the agent's home names only plain components",
            ));
        };
        let next = rustix::fs::openat(
            current.as_ref().unwrap_or(directory),
            name,
            OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        current = Some(next);
    }
    current.ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a path below the agent's home names a directory",
        )
    })
}

/// A directory out of the agent's reach, such as the display gate's.
fn open_directory(path: &Path) -> std::io::Result<OwnedFd> {
    Ok(rustix::fs::openat(
        CWD,
        path,
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW,
        Mode::empty(),
    )?)
}

/// At most `max` bytes of `name` in `directory`: `None` when it is missing,
/// or not a regular file (a symlink, a FIFO), which is refused unread.
/// `O_NONBLOCK` opens a FIFO without waiting for a writer, so a planted one
/// never blocks the read.
fn read_small(directory: &OwnedFd, name: &str, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    let file = match rustix::fs::openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK,
        Mode::empty(),
    ) {
        Ok(file) => file,
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(rustix::io::Errno::LOOP) => {
            tracing::warn!("a symlink in the agent's home was refused");
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    if FileType::from_raw_mode(rustix::fs::fstat(&file)?.st_mode) != FileType::RegularFile {
        tracing::warn!("a file in the agent's home that is not a regular file was refused");
        return Ok(None);
    }
    let mut contents = Vec::new();
    std::fs::File::from(file)
        .take(max)
        .read_to_end(&mut contents)?;
    Ok(Some(contents))
}

/// Replace `name` in `directory` with `contents`, macro's and 0644: a
/// staged file created anew, renamed over it.
fn replace(
    directory: &OwnedFd,
    name: &str,
    contents: &[u8],
    config: &AgentHomeConfig,
) -> std::io::Result<()> {
    let staged = format!("{name}.guest-staged");
    remove(directory, &staged)?;
    let written = (|| {
        let file = rustix::fs::openat(
            directory,
            staged.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::from_raw_mode(0o644),
        )?;
        owned_by_macro(&file, config)?;
        std::fs::File::from(file).write_all(contents)?;
        rustix::fs::renameat(directory, staged.as_str(), directory, name)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = remove(directory, &staged);
    }
    written
}

/// Make `name` in `directory` exist, macro's and 0644, empty if it is new.
fn touch(directory: &OwnedFd, name: &str, config: &AgentHomeConfig) -> std::io::Result<()> {
    let file = rustix::fs::openat(
        directory,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::from_raw_mode(0o644),
    )?;
    owned_by_macro(&file, config)
}

/// macro's and 0644 whatever the daemon's umask.
fn owned_by_macro(file: &OwnedFd, config: &AgentHomeConfig) -> std::io::Result<()> {
    rustix::fs::fchown(
        file,
        Some(Uid::from_raw(config.user)),
        Some(Gid::from_raw(config.group)),
    )?;
    rustix::fs::fchmod(file, Mode::from_raw_mode(0o644))?;
    Ok(())
}

/// Remove `name` from `directory`, if it is there.
fn remove(directory: &OwnedFd, name: &str) -> std::io::Result<()> {
    match rustix::fs::unlinkat(directory, name, AtFlags::empty()) {
        Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
