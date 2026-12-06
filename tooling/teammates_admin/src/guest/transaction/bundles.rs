//! The transaction's own files, root's, in their on-disk formats:
//!
//! - under the bundles directory: `<version>/` (a staged bundle, read-only,
//!   with its `identity`), `current` (the selection: a symlink to a version,
//!   absent while none is installed), `transaction.json` (the journal),
//!   `image-system` (the system the selection was made on), `lock`, and
//!   `.stage.*` (a bundle being staged);
//! - under the control directory: `fence` (the token, readable by the
//!   agent's group), `replay-schedules`, the agent's `receipts/`, and
//!   `inspection.git` (a bare view of the agent's refs and objects).

use std::collections::HashSet;
use std::fmt;
use std::fs::{File, OpenOptions, Permissions};
use std::io::Write as _;
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Commit;

const SELECTION: &str = "current";
const NEXT_SELECTION: &str = ".current";
const JOURNAL: &str = "transaction.json";
const IMAGE_MARKER: &str = "image-system";
const LOCK: &str = "lock";
const STAGE_PREFIX: &str = ".stage.";
const IDENTITY: &str = "identity";
const FENCE: &str = "fence";
const REPLAY_SCHEDULES: &str = "replay-schedules";
const RECEIPTS: &str = "receipts";
const GIT_METADATA: &str = "inspection.git";
const RECOVERED: &str = "guest-recovered";
/// What no selection is called in the journal.
const NONE: &str = "none";

/// The selected runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) enum Selection {
    /// No runtime is installed: the image carries none, so the agent
    /// doesn't start until `runtime.install` selects one.
    None,
    /// A staged bundle.
    Bundle(Commit),
}

/// A selection that names neither.
#[derive(Debug, thiserror::Error)]
#[error("a runtime selection is `none` or a bundle version")]
pub(crate) struct InvalidSelection;

impl TryFrom<String> for Selection {
    type Error = InvalidSelection;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value == NONE {
            return Ok(Self::None);
        }
        Commit::parse(&value)
            .map(Self::Bundle)
            .ok_or(InvalidSelection)
    }
}

impl From<Selection> for String {
    fn from(selection: Selection) -> Self {
        selection.to_string()
    }
}

impl fmt::Display for Selection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str(NONE),
            Self::Bundle(version) => f.write_str(version.as_str()),
        }
    }
}

/// How far an owned transaction got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum JournalPhase {
    /// Fenced, waiting for the drain or checking before the switch: the
    /// agent still runs the previous runtime.
    Draining,
    /// The selection may have moved.
    Swapping,
}

/// The journal of an owned transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Journal {
    pub previous: Selection,
    pub head: String,
    pub invocation: String,
    pub token: String,
    pub phase: JournalPhase,
}

/// A bundle being staged, removed when dropped (what was staged has moved
/// out by then).
pub(crate) struct Stage(PathBuf);

impl Stage {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(error = %error, "a staged bundle could not be removed");
        }
    }
}

fn ignore_missing(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Write `contents` to `path` through a sibling, renamed into place.
fn replace_file(path: &Path, contents: &[u8], mode: u32) -> std::io::Result<()> {
    let mut next = path.as_os_str().to_owned();
    next.push(".new");
    let next = PathBuf::from(next);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(&next)?;
    file.write_all(contents)?;
    file.set_permissions(Permissions::from_mode(mode))?;
    file.sync_all()?;
    std::fs::rename(&next, path)
}

/// Flush the file system `path` is on, as `sync -f` does.
pub(crate) fn sync(path: &Path) -> std::io::Result<()> {
    let directory = File::open(path)?;
    rustix::fs::syncfs(&directory)?;
    Ok(())
}

/// The bundles and control directories.
#[derive(Debug, Clone)]
pub(crate) struct Bundles {
    root: PathBuf,
    control: PathBuf,
}

impl Bundles {
    pub fn new(root: PathBuf, control: PathBuf) -> Self {
        Self { root, control }
    }

    /// The transaction lock, or `None` while another holds it. Released
    /// when the file closes.
    pub fn lock(&self) -> std::io::Result<Option<File>> {
        lock_file(&self.root.join(LOCK))
    }

    /// The restart lock agent restarts take, or `None` while one holds it.
    pub fn lock_restarts(&self, path: &Path) -> std::io::Result<Option<File>> {
        lock_file(path)
    }

    /// Remove what an interrupted staging left.
    pub fn remove_stages(&self) {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            let staged = entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(STAGE_PREFIX));
            if staged && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                drop(Stage(entry.path()));
            }
        }
    }

    /// The selection: `current`'s target, or none without one.
    pub fn selection(&self) -> Result<Selection, InvalidSelection> {
        match std::fs::read_link(self.root.join(SELECTION)) {
            Ok(target) => target
                .to_str()
                .and_then(Commit::parse)
                .map(Selection::Bundle)
                .ok_or(InvalidSelection),
            Err(_) => Ok(Selection::None),
        }
    }

    /// Select `selection` atomically, and flush it.
    pub fn select(&self, selection: &Selection) -> std::io::Result<()> {
        match selection {
            Selection::None => ignore_missing(std::fs::remove_file(self.root.join(SELECTION)))?,
            Selection::Bundle(version) => {
                let next = self.root.join(NEXT_SELECTION);
                ignore_missing(std::fs::remove_file(&next))?;
                std::os::unix::fs::symlink(version.as_str(), &next)?;
                std::fs::rename(&next, self.root.join(SELECTION))?;
            }
        }
        sync(&self.root)
    }

    /// The staged bundle's `<version>:<digest>`; no selection has none.
    pub fn identity(&self, selection: &Selection) -> std::io::Result<String> {
        match selection {
            Selection::None => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no runtime is selected",
            )),
            Selection::Bundle(version) => {
                let identity =
                    std::fs::read_to_string(self.root.join(version.as_str()).join(IDENTITY))?;
                Ok(identity.trim_end_matches('\n').to_owned())
            }
        }
    }

    pub fn staged(&self, version: &Commit) -> bool {
        self.root.join(version.as_str()).is_dir()
    }

    /// A new, private staging directory.
    pub fn stage(&self) -> std::io::Result<Stage> {
        let path = self
            .root
            .join(format!("{STAGE_PREFIX}{}", uuid::Uuid::now_v7().simple()));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Stage(path))
    }

    /// Move an extracted bundle, its contents sealed, into place as
    /// `version`'s, and seal its directory too.
    pub fn install_stage(&self, runtime: &Path, version: &Commit) -> std::io::Result<()> {
        sync(runtime)?;
        let staged = self.root.join(version.as_str());
        std::fs::rename(runtime, &staged)?;
        std::fs::set_permissions(&staged, Permissions::from_mode(0o555))?;
        sync(&self.root)
    }

    pub fn journal(&self) -> Result<Option<Journal>, rootcause::Report> {
        let text = match std::fs::read(self.root.join(JOURNAL)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            text => text?,
        };
        Ok(Some(serde_json::from_slice(&text)?))
    }

    pub fn record(&self, journal: &Journal) -> std::io::Result<()> {
        let text = serde_json::to_vec(journal).map_err(std::io::Error::other)?;
        replace_file(&self.root.join(JOURNAL), &text, 0o600)?;
        sync(&self.root)
    }

    /// Commit the outcome before releasing queued work: if this process dies
    /// in between, recovery removes the orphaned fence.
    pub fn clear(&self) -> std::io::Result<()> {
        ignore_missing(std::fs::remove_file(self.root.join(JOURNAL)))?;
        sync(&self.root)?;
        ignore_missing(std::fs::remove_file(self.control.join(FENCE)))
    }

    /// Raise the fence: the agent takes no new work until it restarts. Only
    /// the agent's group (its receipts directory's) may read it.
    pub fn raise_fence(&self, token: &str) -> std::io::Result<()> {
        let group = std::fs::metadata(self.control.join(RECEIPTS))?.gid();
        let fence = self.control.join(FENCE);
        let next = self.control.join(format!("{FENCE}.new"));
        ignore_missing(std::fs::remove_file(&next))?;
        std::fs::write(&next, format!("{token}\n"))?;
        std::os::unix::fs::chown(&next, None, Some(group))?;
        std::fs::set_permissions(&next, Permissions::from_mode(0o440))?;
        std::fs::rename(&next, fence)
    }

    pub fn fence_exists(&self) -> bool {
        self.control.join(FENCE).exists()
    }

    pub fn remove_fence(&self) {
        if let Err(error) = ignore_missing(std::fs::remove_file(self.control.join(FENCE))) {
            tracing::error!(error = %error, "the fence could not be removed");
        }
    }

    /// The token whose schedules the agent replays once at its next start.
    pub fn write_replay_schedules(&self, token: &str) -> std::io::Result<()> {
        let path = self.control.join(REPLAY_SCHEDULES);
        std::fs::write(&path, format!("{token}\n"))?;
        std::fs::set_permissions(&path, Permissions::from_mode(0o644))
    }

    pub fn ready_receipt(&self) -> PathBuf {
        self.control.join(RECEIPTS).join("ready")
    }

    pub fn drain_receipt(&self) -> PathBuf {
        self.control.join(RECEIPTS).join("drained")
    }

    /// Whether this is the first recovery since the guest booted: the
    /// control directory is on `/run`, which a boot empties.
    pub fn first_recovery_since_boot(&self) -> std::io::Result<bool> {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.control.join(RECOVERED))
        {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Where the inspection's git metadata is.
    pub fn git_metadata(control: &Path) -> PathBuf {
        control.join(GIT_METADATA)
    }

    /// A system other than the one the selection was made on retires it:
    /// the new image may need a newer runtime, so the agent stays down until
    /// the harness installs the desired one (`runtime.install`, sent when
    /// the hello reports none). Whether it changed.
    pub fn initialize_image(&self, system: &Path) -> std::io::Result<bool> {
        let image = std::fs::canonicalize(system)?;
        let image = format!("{}\n", image.display());
        let marker = self.root.join(IMAGE_MARKER);
        if std::fs::read_to_string(&marker).is_ok_and(|previous| previous == image) {
            return Ok(false);
        }
        self.select(&Selection::None)?;
        self.clear()?;
        replace_file(&marker, image.as_bytes(), 0o600)?;
        sync(&self.root)?;
        Ok(true)
    }

    /// The bare view of the agent's refs, objects and index the inspection
    /// runs git in: git never opens the checkout's configuration or hooks.
    pub fn prepare_inspection(&self, workspace: &Path) -> std::io::Result<()> {
        let metadata = Self::git_metadata(&self.control);
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(&metadata)?;
        std::fs::set_permissions(&metadata, Permissions::from_mode(0o755))?;
        let head = metadata.join("HEAD");
        std::fs::write(&head, "ref: refs/heads/runtime-inspection\n")?;
        std::fs::set_permissions(&head, Permissions::from_mode(0o644))?;
        for entry in ["refs", "packed-refs", "objects"] {
            let link = metadata.join(entry);
            ignore_missing(std::fs::remove_file(&link))?;
            std::os::unix::fs::symlink(workspace.join(".git").join(entry), link)?;
        }
        Ok(())
    }

    /// Remove every staged bundle but the selected one, a journaled
    /// transaction's previous one, and those a process in the agent's
    /// cgroup still runs from: the agent's unit restarts only its main
    /// process, so an earlier runtime's children can outlive it. The
    /// processes are read under `proc`. Nothing is removed if the selection,
    /// the journal or a process can't be read.
    pub fn prune(&self, agent_cgroup: &Path, proc: &Path) -> Result<Pruned, rootcause::Report> {
        let mut keep = HashSet::new();
        if let Selection::Bundle(version) = self.selection()? {
            keep.insert(version);
        }
        if let Some(Journal {
            previous: Selection::Bundle(version),
            ..
        }) = self.journal()?
        {
            keep.insert(version);
        }
        let in_use = self.bundles_in_use(agent_cgroup, proc)?;

        let mut pruned = Pruned::default();
        for entry in std::fs::read_dir(&self.root)?.flatten() {
            let Some(version) = entry.file_name().to_str().and_then(Commit::parse) else {
                continue;
            };
            let directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if !directory || keep.contains(&version) {
                continue;
            }
            if in_use.contains(&version) {
                pruned.in_use += 1;
                continue;
            }
            match std::fs::remove_dir_all(entry.path()) {
                Ok(()) => pruned.removed += 1,
                Err(error) => {
                    tracing::warn!(error = %error, "a retired bundle could not be removed");
                    pruned.failed += 1;
                }
            }
        }
        Ok(pruned)
    }

    /// The bundles a process in `agent_cgroup` (or a cgroup below it) runs
    /// from: its executable, working directory or a file it maps is in one.
    /// A process that exits while it is read uses none.
    fn bundles_in_use(&self, agent_cgroup: &Path, proc: &Path) -> std::io::Result<HashSet<Commit>> {
        // `/proc` names resolved paths: the bundles directory's own too.
        let roots = [self.root.clone(), std::fs::canonicalize(&self.root)?];
        let mut pids = Vec::new();
        cgroup_processes(agent_cgroup, &mut pids)?;

        let mut in_use = HashSet::new();
        for pid in pids {
            let process = proc.join(pid.to_string());
            let mut paths = Vec::new();
            for link in ["exe", "cwd"] {
                match std::fs::read_link(process.join(link)) {
                    Ok(path) => paths.push(path),
                    Err(error) if exited(&error) => {}
                    Err(error) => return Err(error),
                }
            }
            match std::fs::read_to_string(process.join("maps")) {
                Ok(maps) => paths.extend(maps.lines().filter_map(mapped_path)),
                Err(error) if exited(&error) => {}
                Err(error) => return Err(error),
            }

            for path in &paths {
                for root in &roots {
                    let version = path
                        .strip_prefix(root)
                        .ok()
                        .and_then(|inside| inside.components().next())
                        .and_then(|first| first.as_os_str().to_str())
                        .and_then(Commit::parse);
                    in_use.extend(version);
                }
            }
        }
        Ok(in_use)
    }
}

/// What a prune did with the retired bundles.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pruned {
    pub removed: u32,
    /// Kept: a process in the agent's cgroup runs from it.
    pub in_use: u32,
    /// Kept: its removal failed.
    pub failed: u32,
}

/// The processes in `cgroup` and every cgroup below it. A cgroup that
/// doesn't exist (systemd removes a stopped unit's) has none.
fn cgroup_processes(cgroup: &Path, pids: &mut Vec<u32>) -> std::io::Result<()> {
    let procs = match std::fs::read_to_string(cgroup.join("cgroup.procs")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        procs => procs?,
    };
    for line in procs.lines() {
        pids.push(line.trim().parse().map_err(std::io::Error::other)?);
    }
    let entries = match std::fs::read_dir(cgroup) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            cgroup_processes(&entry.path(), pids)?;
        }
    }
    Ok(())
}

/// Whether reading a process's `/proc` entry failed because it exited.
fn exited(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::SRCH.raw_os_error())
}

/// The file a `/proc/<pid>/maps` line maps, if any: its path is the first
/// `/` on the line (the address, permissions, offset, device and inode
/// before it hold none), marked ` (deleted)` once unlinked.
fn mapped_path(line: &str) -> Option<PathBuf> {
    let path = &line[line.find('/')?..];
    Some(PathBuf::from(
        path.strip_suffix(" (deleted)").unwrap_or(path),
    ))
}

/// An exclusive `flock` on `path`, or `None` while another holds it.
fn lock_file(path: &Path) -> std::io::Result<Option<File>> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}
