//! A bundle's archive: its digest, and its bounded extraction
//! (`runtime.tar.zst`: plain files, directories and symlinks that stay
//! inside it, at most 2 GiB unpacked), as Python's tarfile `data` filter
//! would extract it, and dropping what it wrote from the page cache.
//! Blocking.

use std::io::Read;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Component, Path};

use sha2::Digest as _;
use teammate_guest_protocol::runtime::RuntimeRefusal;

/// The most a bundle unpacks to, archive and entries alike.
const UNPACKED_LIMIT: u64 = 2 * 1024 * 1024 * 1024;

/// Why an archive was not extracted.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ArchiveError {
    #[error("the archive could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("the archive unpacks past its size limit")]
    TooLarge,
    #[error("the archive has an entry a runtime may not: {0}")]
    Entry(&'static str),
}

impl ArchiveError {
    /// The refusal it is.
    pub fn refusal(&self) -> RuntimeRefusal {
        match self {
            Self::Io(_) => RuntimeRefusal::ArchiveUnreadable,
            Self::TooLarge => RuntimeRefusal::ArchiveTooLarge,
            Self::Entry(_) => RuntimeRefusal::ArchiveEntryRefused,
        }
    }
}

/// Whether the file's SHA-256 is `digest` (lowercase hex).
pub(crate) fn digest_matches(path: &Path, digest: &str) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()) == digest)
}

/// A reader that fails once more than its limit was read.
struct Limited<Inner> {
    inner: Inner,
    remaining: u64,
}

impl<Inner: Read> Read for Limited<Inner> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buffer)?;
        self.remaining = self
            .remaining
            .checked_sub(read as u64)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::FileTooLarge, "too large"))?;
        Ok(read)
    }
}

/// Whether `path` (relative, no `..`) stays inside the archive.
fn contained(path: &Path) -> bool {
    path.components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

/// Whether any already-extracted parent of `path` under `destination` is a
/// symlink.
fn through_symlink(destination: &Path, path: &Path) -> bool {
    path.ancestors().skip(1).any(|parent| {
        !parent.as_os_str().is_empty()
            && std::fs::symlink_metadata(destination.join(parent))
                .is_ok_and(|metadata| metadata.file_type().is_symlink())
    })
}

/// Whether a symlink at `path` to `target` points inside the archive.
fn link_contained(path: &Path, target: &Path) -> bool {
    let mut depth: usize = path.parent().map_or(0, |parent| {
        parent
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
    });
    for component in target.components() {
        match component {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir => match depth.checked_sub(1) {
                Some(up) => depth = up,
                None => return false,
            },
            Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

/// Unpack the zstd tar `archive` into `destination` (made here).
pub(crate) fn extract(archive: &Path, destination: &Path) -> Result<(), ArchiveError> {
    std::fs::create_dir(destination)?;
    let decoder = zstd::Decoder::new(std::fs::File::open(archive)?)?;
    let mut tar = tar::Archive::new(Limited {
        inner: decoder,
        remaining: UNPACKED_LIMIT,
    });
    tar.set_preserve_permissions(false);
    tar.set_preserve_ownerships(false);
    tar.set_unpack_xattrs(false);

    let mut remaining = UNPACKED_LIMIT;
    for entry in tar.entries().map_err(too_large)? {
        let mut entry = entry.map_err(too_large)?;
        let header = entry.header();
        let kind = header.entry_type();
        let allowed = kind.is_file() || kind.is_contiguous() || kind.is_dir() || kind.is_symlink();
        if !allowed {
            return Err(ArchiveError::Entry("not a file, directory or symlink"));
        }
        if header.mode()? & 0o6000 != 0 {
            return Err(ArchiveError::Entry("a setuid or setgid mode"));
        }
        remaining = remaining
            .checked_sub(header.size()?)
            .ok_or(ArchiveError::TooLarge)?;
        let path = entry.path()?.into_owned();
        // Python's filter strips a leading `/`; nothing may climb out.
        let relative = path.strip_prefix("/").unwrap_or(&path);
        if !contained(relative) {
            return Err(ArchiveError::Entry("a path outside the archive"));
        }
        // An entry under a symlink the archive made could land (or point)
        // anywhere that symlink leads: the link checks below count depth
        // as written.
        if through_symlink(destination, relative) {
            return Err(ArchiveError::Entry("a path through a symlink"));
        }
        if kind.is_symlink() {
            let target = entry
                .link_name()?
                .ok_or(ArchiveError::Entry("a symlink without a target"))?;
            if !link_contained(relative, &target) {
                return Err(ArchiveError::Entry("a symlink outside the archive"));
            }
        }
        if !entry.unpack_in(destination).map_err(too_large)? {
            return Err(ArchiveError::Entry("a path outside the archive"));
        }
    }
    Ok(())
}

/// The limited reader's error is the size limit, not corruption.
fn too_large(error: std::io::Error) -> ArchiveError {
    if error.kind() == std::io::ErrorKind::FileTooLarge {
        ArchiveError::TooLarge
    } else {
        ArchiveError::Io(error)
    }
}

/// Make a bundle's contents read-only for everyone, as `chmod -R a+rX,a-w`
/// does: readable, executable where it was for anyone, and writable by no
/// one. Its own directory stays writable until it has moved into place
/// (moving a directory rewrites its `..`).
pub(crate) fn seal_contents(directory: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        seal(&entry?.path())?;
    }
    Ok(())
}

fn seal(path: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    let mode = metadata.permissions().mode() & 0o777;
    // Directories, and files executable by anyone, are executable by all.
    let sealed = if metadata.is_dir() || mode & 0o111 != 0 {
        (mode | 0o555) & !0o222
    } else {
        (mode | 0o444) & !0o222
    };
    if metadata.is_dir() {
        seal_contents(path)?;
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(sealed))
}

/// Write every regular file under `directory` back to disk and drop its
/// pages from the page cache, returning how many files it dropped. A
/// computer's cached pages stay charged to its VM (only freed guest pages
/// go back to the host), and a bundle the agent hasn't read yet need not
/// hold any; what the agent reads is cached again.
pub(crate) fn drop_from_cache(directory: &Path) -> std::io::Result<u64> {
    let mut dropped = 0;
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            dropped += drop_from_cache(&entry.path())?;
        } else if kind.is_file() {
            // Only clean pages can be dropped: write them back first.
            let file = std::fs::File::open(entry.path())?;
            file.sync_data()?;
            rustix::fs::fadvise(&file, 0, None, rustix::fs::Advice::DontNeed)?;
            dropped += 1;
        }
    }
    Ok(dropped)
}
