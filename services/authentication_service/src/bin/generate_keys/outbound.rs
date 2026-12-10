//! Filesystem adapter implementing [`KeyOutputStore`].

#[cfg(test)]
mod test;

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write as _};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rootcause::report;

use crate::core::{
    GeneratedKeyBundle, KeyOutputStore, OutputDir, OutputFilePaths, StoreError, TargetInspection,
};

#[cfg(unix)]
const PRIVATE_KEY_FILE_MODE: u32 = 0o600;
#[cfg(unix)]
const PUBLIC_ARTIFACT_FILE_MODE: u32 = 0o644;

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Local filesystem implementation of [`KeyOutputStore`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FsKeyOutputStore;

impl KeyOutputStore for FsKeyOutputStore {
    fn inspect(&self, output_dir: &OutputDir) -> Result<TargetInspection, StoreError> {
        let dir = output_dir.as_path();

        match fs::metadata(dir) {
            Ok(meta) if !meta.is_dir() => {
                return Err(StoreError::Io(report!(
                    "output path {} exists and is not a directory",
                    dir.display()
                )));
            }
            Ok(_) => {}
            Err(err) if err.kind() == ErrorKind::NotFound => {
                return Ok(TargetInspection::default());
            }
            Err(err) => {
                return Err(StoreError::Io(report!(
                    "unable to inspect output directory {}: {err}",
                    dir.display()
                )));
            }
        }

        inspect_target_paths(&output_dir.target_paths())
    }

    fn write_bundle(
        &self,
        output_dir: &OutputDir,
        bundle: &GeneratedKeyBundle,
        overwrite: bool,
    ) -> Result<OutputFilePaths, StoreError> {
        let dir = output_dir.as_path();
        fs::create_dir_all(dir).map_err(|err| {
            StoreError::Io(report!(
                "unable to create output directory {}: {err}",
                dir.display()
            ))
        })?;

        let paths = output_dir.target_paths();
        let inspection = inspect_target_paths(&paths)?;

        if !inspection.symlink_targets.is_empty() {
            return Err(StoreError::SymlinkTargets(inspection.symlink_targets));
        }

        if !inspection.existing_files.is_empty() && !overwrite {
            return Err(StoreError::ExistingFiles(inspection.existing_files));
        }

        for target in paths.all() {
            match fs::symlink_metadata(target) {
                Ok(meta) if meta.is_dir() => {
                    return Err(StoreError::Io(report!(
                        "target path {} is a directory",
                        target.display()
                    )));
                }
                Ok(_) | Err(_) => {}
            }
        }

        if overwrite {
            write_bundle_overwrite(dir, &paths, bundle)?;
        } else {
            write_bundle_fresh(&paths, bundle)?;
        }

        Ok(paths)
    }
}

fn inspect_target_paths(paths: &OutputFilePaths) -> Result<TargetInspection, StoreError> {
    let mut inspection = TargetInspection::default();

    for path in paths.all() {
        match fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                inspection.symlink_targets.push(path.to_path_buf());
            }
            Ok(_) => {
                inspection.existing_files.push(path.to_path_buf());
            }
            Err(err) if err.kind() == ErrorKind::NotFound => {}
            Err(err) => {
                return Err(StoreError::Io(report!(
                    "unable to inspect target path {}: {err}",
                    path.display()
                )));
            }
        }
    }

    Ok(inspection)
}

fn write_bundle_fresh(
    paths: &OutputFilePaths,
    bundle: &GeneratedKeyBundle,
) -> Result<(), StoreError> {
    let mut created = Vec::with_capacity(3);

    let files: [(&Path, &[u8], bool); 3] = [
        (&paths.private_key, bundle.private_pem.as_bytes(), true),
        (&paths.public_key, bundle.public_pem.as_bytes(), false),
        (&paths.jwks, bundle.jwks_json.as_bytes(), false),
    ];

    for (path, bytes, is_private) in files {
        match create_new_file(path, bytes, is_private) {
            Ok(()) => created.push(path),
            Err(err) => {
                for created_path in created {
                    let _ = fs::remove_file(created_path);
                }
                return Err(err);
            }
        }
    }

    Ok(())
}

fn write_bundle_overwrite(
    dir: &Path,
    paths: &OutputFilePaths,
    bundle: &GeneratedKeyBundle,
) -> Result<(), StoreError> {
    let mut staged: Vec<(PathBuf, &Path)> = Vec::with_capacity(3);

    let files: [(&str, &Path, &[u8], bool); 3] = [
        (
            "private.pem",
            &paths.private_key,
            bundle.private_pem.as_bytes(),
            true,
        ),
        (
            "public.pem",
            &paths.public_key,
            bundle.public_pem.as_bytes(),
            false,
        ),
        ("jwks.json", &paths.jwks, bundle.jwks_json.as_bytes(), false),
    ];

    // Stage all three files with final permissions before replacing any target so
    // private.pem is created with 0600 from creation even when replacing a looser file.
    for (label, target, bytes, is_private) in files {
        let temp_path = unique_temp_path(dir, label);
        match create_new_file(&temp_path, bytes, is_private) {
            Ok(()) => staged.push((temp_path, target)),
            Err(err) => {
                cleanup_staged(&staged);
                return Err(err);
            }
        }
    }

    // Re-check symlinks right before replacing targets so no symlink is followed or replaced.
    let recheck = match inspect_target_paths(paths) {
        Ok(inspection) => inspection,
        Err(err) => {
            cleanup_staged(&staged);
            return Err(err);
        }
    };
    if !recheck.symlink_targets.is_empty() {
        cleanup_staged(&staged);
        return Err(StoreError::SymlinkTargets(recheck.symlink_targets));
    }

    for (index, (temp_path, target)) in staged.iter().enumerate() {
        if let Err(err) = fs::rename(temp_path, target) {
            for (remaining_temp, _) in staged.iter().skip(index) {
                let _ = fs::remove_file(remaining_temp);
            }
            return Err(StoreError::Io(report!(
                "unable to move generated file into {}: {err}",
                target.display()
            )));
        }
    }

    Ok(())
}

fn create_new_file(path: &Path, bytes: &[u8], is_private: bool) -> Result<(), StoreError> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);

    #[cfg(unix)]
    {
        let mode = if is_private {
            PRIVATE_KEY_FILE_MODE
        } else {
            PUBLIC_ARTIFACT_FILE_MODE
        };
        options.mode(mode);
    }

    #[cfg(not(unix))]
    let _ = is_private;

    let mut file = match options.open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {
            if let Ok(meta) = fs::symlink_metadata(path)
                && meta.file_type().is_symlink()
            {
                return Err(StoreError::SymlinkTargets(vec![path.to_path_buf()]));
            }
            return Err(StoreError::ExistingFiles(vec![path.to_path_buf()]));
        }
        Err(err) => {
            return Err(StoreError::Io(report!(
                "unable to create {}: {err}",
                path.display()
            )));
        }
    };

    if let Err(err) = file.write_all(bytes).and_then(|()| file.flush()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(StoreError::Io(report!(
            "unable to write {}: {err}",
            path.display()
        )));
    }

    Ok(())
}

fn unique_temp_path(dir: &Path, label: &str) -> PathBuf {
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    dir.join(format!(".{label}.tmp-{pid}-{seq}"))
}

fn cleanup_staged(staged: &[(PathBuf, &Path)]) {
    for (temp_path, _) in staged {
        let _ = fs::remove_file(temp_path);
    }
}
