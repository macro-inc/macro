//! Owner-only files replaced whole: a reader, or a crash mid-write, sees the
//! old contents or the new ones, never a truncated file.

use std::io::Write as _;
use std::path::Path;

#[cfg(test)]
mod test;

/// Replace `path` with `contents`, readable only by this user on Unix.
///
/// The new contents go to a temporary file beside the destination and are
/// renamed over it. A symlink to an existing file is written through: its
/// target is replaced and the link kept. On Windows the rename fails while
/// another process holds the file open without delete sharing.
pub(crate) fn write(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let destination = match std::fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => path.to_owned(),
        Err(error) => return Err(error),
    };
    let directory = destination
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // `tempfile` creates the file 0600 on Unix and removes it if this fails.
    let mut pending = tempfile::NamedTempFile::new_in(directory)?;
    pending.write_all(contents)?;
    pending.as_file().sync_all()?;
    pending.persist(&destination).map_err(|error| error.error)?;
    Ok(())
}
