//! Thin filesystem walker that executes a pure [`TranscriptSearchPlan`] from
//! [`macrod_core::adapter::HarnessAdapter`].
//!
//! Contains zero harness-specific branching: every path pattern and first-line
//! `cwd` parser lives inside the adapter in `macrod_core`.

use std::collections::HashSet;
use std::io::BufRead as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use macrod_core::adapter::{HarnessAdapter, TranscriptSearchPlan, adapter_for};
use macrod_core::domain::{HarnessKind, NativeSessionId};

/// Discover a native transcript path for `kind` under `home` when one was not
/// provided explicitly.
pub(crate) fn locate_transcript(
    kind: HarnessKind,
    home: &Path,
    cwd: &Path,
    native_session_id: Option<&NativeSessionId>,
    started: SystemTime,
    claimed: &HashSet<PathBuf>,
) -> Option<PathBuf> {
    let adapter = adapter_for(kind);
    let plan = adapter.transcript_search_plan(home, cwd, native_session_id);
    execute_search_plan(adapter, &plan, cwd, started, claimed)
}

fn execute_search_plan(
    adapter: &dyn HarnessAdapter,
    plan: &TranscriptSearchPlan,
    cwd: &Path,
    started: SystemTime,
    claimed: &HashSet<PathBuf>,
) -> Option<PathBuf> {
    match plan {
        TranscriptSearchPlan::ExactThenScan {
            preferred,
            scan_root,
            filename,
        } => {
            if preferred.is_file() {
                return Some(preferred.clone());
            }
            std::fs::read_dir(scan_root)
                .ok()?
                .filter_map(Result::ok)
                .map(|entry| entry.path().join(filename))
                .find(|path| path.is_file())
        }
        TranscriptSearchPlan::RecursiveSuffixOrNewest {
            root,
            prefix,
            required_suffix,
            fallback_newest_in_cwd,
        } => {
            let files = collect_matching_files(root, prefix, ".jsonl");
            if let Some(suffix) = required_suffix
                && let Some(found) = files.iter().find(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.ends_with(suffix))
                })
            {
                return Some(found.clone());
            }
            if !fallback_newest_in_cwd {
                return None;
            }
            let since = started
                .checked_sub(Duration::from_secs(2))
                .unwrap_or(SystemTime::UNIX_EPOCH);
            files
                .into_iter()
                .filter(|path| !claimed.contains(path))
                .filter_map(|path| {
                    let modified = std::fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()?;
                    (modified >= since).then_some((modified, path))
                })
                .filter(|(_, path)| {
                    read_first_line(path)
                        .and_then(|line| adapter.parse_transcript_cwd(&line))
                        .is_some_and(|dir| dir == cwd)
                })
                .max_by_key(|(modified, _)| *modified)
                .map(|(_, path)| path)
        }
        TranscriptSearchPlan::None => None,
    }
}

fn collect_matching_files(root: &Path, prefix: &str, ext_suffix: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            // `entry.file_type()` uses `lstat` (does not follow symlinks), so
            // symlink cycles or links outside `root` cannot loop or escape.
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            let path = entry.path();
            if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(prefix) && name.ends_with(ext_suffix))
            {
                found.push(path);
            }
        }
    }
    found
}

fn read_first_line(path: &Path) -> Option<String> {
    let mut first = String::new();
    std::io::BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut first)
        .ok()?;
    Some(first)
}

/// When `transcript` was last written, as RFC 3339, or `None` when unreadable.
pub(crate) fn last_written(transcript: &Path) -> Option<String> {
    let modified = std::fs::metadata(transcript).ok()?.modified().ok()?;
    Some(
        chrono::DateTime::<chrono::Utc>::from(modified)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    )
}

#[cfg(all(test, unix))]
mod test {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn collect_matching_files_skips_symlink_cycles_and_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sessions");
        let nested = root.join("2026").join("01");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        let real = nested.join("rollout-real.jsonl");
        std::fs::write(&real, "{}\n").unwrap();
        let escaped = outside.join("rollout-escaped.jsonl");
        std::fs::write(&escaped, "{}\n").unwrap();

        // Self-referential symlink cycle + symlink to outside directory + file symlink.
        symlink(&root, nested.join("loop")).unwrap();
        symlink(&outside, root.join("escape-dir")).unwrap();
        symlink(&escaped, root.join("rollout-link.jsonl")).unwrap();

        let found = collect_matching_files(&root, "rollout-", ".jsonl");
        assert_eq!(found, vec![real]);
    }
}
