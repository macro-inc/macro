//! Root-scoped symlink-refusing, atomic, permission-preserving filesystem
//! helpers shared by `mcp_setup` and `service_unit`.

use std::io::Write as _;
use std::path::Path;

/// Verify that every path component strictly beneath `trusted_root` leading to
/// `target` is free of symlinks and `..` traversal components.
///
/// Ancestors above `trusted_root` are intentionally NOT checked so systems
/// where `/var -> /private/var` (macOS) or `$HOME` itself traverses a symlink
/// continue to work safely.
pub(crate) fn ensure_no_symlink_components_under(
    trusted_root: &Path,
    target: &Path,
) -> std::io::Result<()> {
    let relative = target.strip_prefix(trusted_root).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "path {} is outside trusted root {}",
                target.display(),
                trusted_root.display()
            ),
        )
    })?;

    let mut current = trusted_root.to_path_buf();
    let components: Vec<_> = relative.components().collect();
    for (index, component) in components.iter().enumerate() {
        match component {
            std::path::Component::Normal(segment) => {
                current.push(segment);
            }
            std::path::Component::CurDir => continue,
            std::path::Component::ParentDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing unsafe path component in {}", target.display()),
                ));
            }
        }
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("refusing to traverse symlink at {}", current.display()),
                    ));
                }
                let is_intermediate = index + 1 < components.len();
                if is_intermediate && !meta.is_dir() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("expected real directory at {}", current.display()),
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Create `dir` and any missing ancestors strictly beneath `trusted_root`,
/// rejecting symlinks at every step. When `private_mode` is true on Unix, newly
/// created directories are restricted to `0700`.
pub(crate) fn ensure_dir_no_symlinks_under(
    trusted_root: &Path,
    dir: &Path,
    private_mode: bool,
) -> std::io::Result<()> {
    let relative = dir.strip_prefix(trusted_root).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "directory {} is outside trusted root {}",
                dir.display(),
                trusted_root.display()
            ),
        )
    })?;
    if !trusted_root.exists() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        if private_mode {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(trusted_root)?;
    }

    let mut current = trusted_root.to_path_buf();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(segment) => current.push(segment),
            std::path::Component::CurDir => continue,
            std::path::Component::ParentDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing unsafe directory component in {}", dir.display()),
                ));
            }
        }
        match std::fs::symlink_metadata(&current) {
            Ok(meta) => {
                if meta.file_type().is_symlink() || !meta.is_dir() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!(
                            "refusing to traverse symlink or non-directory at {}",
                            current.display()
                        ),
                    ));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut builder = std::fs::DirBuilder::new();
                #[cfg(unix)]
                if private_mode {
                    use std::os::unix::fs::DirBuilderExt as _;
                    builder.mode(0o700);
                }
                builder.create(&current)?;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Read `path` under `trusted_root` if it exists as a regular file, refusing
/// symlinks on both parent directories under `trusted_root` and the leaf file.
pub(crate) fn read_regular_file_if_exists_under(
    trusted_root: &Path,
    path: &Path,
) -> std::io::Result<Option<String>> {
    ensure_no_symlink_components_under(trusted_root, path)?;

    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags};
        use std::io::Read as _;

        let fd = match rustix::fs::open(
            path,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        ) {
            Ok(fd) => fd,
            Err(errno) if errno == rustix::io::Errno::NOENT => return Ok(None),
            Err(errno) if errno == rustix::io::Errno::LOOP => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing to follow symlink at {}", path.display()),
                ));
            }
            Err(errno) => return Err(std::io::Error::from(errno)),
        };
        let mut file = std::fs::File::from(fd);
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("path is not a regular file: {}", path.display()),
            ));
        }
        let mut contents = String::new();
        file.read_to_string(&mut contents)?;
        Ok(Some(contents))
    }

    #[cfg(not(unix))]
    {
        match std::fs::symlink_metadata(path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("refusing to follow symlink at {}", path.display()),
                    ));
                }
                if !meta.is_file() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("path is not a regular file: {}", path.display()),
                    ));
                }
                std::fs::read_to_string(path).map(Some)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// Atomically write `contents` to `path` beneath `trusted_root` via
/// temp-file-and-rename, refusing symlinks on both parent directories and the
/// target file, and preserving existing file permissions on Unix (or `0600` for
/// newly created files).
pub(crate) fn write_preserving_permissions_under(
    trusted_root: &Path,
    path: &Path,
    contents: &[u8],
    private_dirs: bool,
) -> std::io::Result<()> {
    ensure_no_symlink_components_under(trusted_root, path)?;

    let existing_perms = match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("refusing to overwrite symlink at {}", path.display()),
                ));
            }
            if !meta.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "refusing to overwrite non-regular file at {}",
                        path.display()
                    ),
                ));
            }
            Some(meta.permissions())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };

    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(trusted_root);
    ensure_dir_no_symlinks_under(trusted_root, parent, private_dirs)?;

    // `NamedTempFile::new_in` creates the temp file with mode 0600 on Unix.
    let mut pending = tempfile::NamedTempFile::new_in(parent)?;
    pending.write_all(contents)?;
    pending.as_file().sync_all()?;

    #[cfg(unix)]
    if let Some(perms) = existing_perms {
        pending.as_file().set_permissions(perms)?;
    }
    #[cfg(not(unix))]
    let _ = existing_perms;

    pending.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Remove `path` beneath `trusted_root` only when neither `path` nor any
/// ancestor beneath `trusted_root` is a symlink.
pub(crate) fn remove_regular_file_under(trusted_root: &Path, path: &Path) -> std::io::Result<bool> {
    ensure_no_symlink_components_under(trusted_root, path)?;
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "refusing to remove symlink or non-regular file at {}",
                        path.display()
                    ),
                ));
            }
            std::fs::remove_file(path)?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
