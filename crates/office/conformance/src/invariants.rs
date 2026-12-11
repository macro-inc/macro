//! OPC package structural invariant checks and byte-exact part diffing.

use std::collections::{BTreeMap, HashSet};

use opc_core::{OpcPackage, PartPath, Sha256Hex};
use serde::{Deserialize, Serialize};

use crate::error::ConformanceError;

/// A part-level difference between two [`OpcPackage`] archives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartDiff {
    /// Part appeared in the `after` package but not in `before`.
    Added {
        /// Path of the added part.
        path: PartPath,
        /// Uncompressed byte length in `after`.
        after_len: usize,
    },
    /// Part existed in `before` but was absent from `after`.
    Removed {
        /// Path of the removed part.
        path: PartPath,
        /// Uncompressed byte length in `before`.
        before_len: usize,
    },
    /// Part existed in both packages but its uncompressed bytes differed.
    Modified {
        /// Canonical path of the modified part.
        path: PartPath,
        /// SHA-256 digest in `before`.
        before_sha256: Sha256Hex,
        /// SHA-256 digest in `after`.
        after_sha256: Sha256Hex,
        /// Uncompressed byte length in `before`.
        before_len: usize,
        /// Uncompressed byte length in `after`.
        after_len: usize,
    },
    /// Reading a part failed while comparing packages.
    ReadError {
        /// Path of the unreadable part.
        path: PartPath,
        /// Diagnostic message from reading the part.
        reason: String,
    },
}

impl PartDiff {
    /// Returns the [`PartPath`] affected by this diff.
    pub fn path(&self) -> &PartPath {
        match self {
            Self::Added { path, .. }
            | Self::Removed { path, .. }
            | Self::Modified { path, .. }
            | Self::ReadError { path, .. } => path,
        }
    }
}

/// Opens `bytes` as an [`OpcPackage`] and enforces all ECMA-376 structural invariants.
pub fn check_package_invariants(
    bytes: &[u8],
    stage: &'static str,
) -> Result<OpcPackage, ConformanceError> {
    let package = OpcPackage::open(bytes)?;
    if let Err(violations) = package.validate_invariants() {
        return Err(ConformanceError::InvariantViolations { stage, violations });
    }
    Ok(package)
}

/// Computes every uncompressed-byte difference between `before` and `after`,
/// matching parts case-insensitively via [`PartPath::opc_key`] and including
/// `/[Content_Types].xml`.
pub fn diff_packages(before: &OpcPackage, after: &OpcPackage) -> Vec<PartDiff> {
    let before_map = collect_parts(before);
    let after_map = collect_parts(after);
    let mut diffs = Vec::new();

    for (key, before_path) in &before_map {
        match after_map.get(key) {
            None => match before.read_part(before_path) {
                Ok(b) => diffs.push(PartDiff::Removed {
                    path: before_path.clone(),
                    before_len: b.len(),
                }),
                Err(err) => diffs.push(PartDiff::ReadError {
                    path: before_path.clone(),
                    reason: err.to_string(),
                }),
            },
            Some(after_path) => {
                let before_bytes = match before.read_part(before_path) {
                    Ok(b) => b,
                    Err(err) => {
                        diffs.push(PartDiff::ReadError {
                            path: before_path.clone(),
                            reason: err.to_string(),
                        });
                        continue;
                    }
                };
                let after_bytes = match after.read_part(after_path) {
                    Ok(b) => b,
                    Err(err) => {
                        diffs.push(PartDiff::ReadError {
                            path: after_path.clone(),
                            reason: err.to_string(),
                        });
                        continue;
                    }
                };
                if before_bytes.as_ref() != after_bytes.as_ref() {
                    diffs.push(PartDiff::Modified {
                        path: before_path.clone(),
                        before_sha256: Sha256Hex::digest(before_bytes.as_ref()),
                        after_sha256: Sha256Hex::digest(after_bytes.as_ref()),
                        before_len: before_bytes.len(),
                        after_len: after_bytes.len(),
                    });
                }
            }
        }
    }

    for (key, after_path) in &after_map {
        if !before_map.contains_key(key) {
            match after.read_part(after_path) {
                Ok(b) => diffs.push(PartDiff::Added {
                    path: after_path.clone(),
                    after_len: b.len(),
                }),
                Err(err) => diffs.push(PartDiff::ReadError {
                    path: after_path.clone(),
                    reason: err.to_string(),
                }),
            }
        }
    }

    diffs
}

/// Verifies that every part in `before` and `after` is byte-for-byte identical,
/// except for paths listed in `allowed_dirty` (matched case-insensitively).
pub fn assert_byte_identical_parts(
    before: &OpcPackage,
    after: &OpcPackage,
    allowed_dirty: &[PartPath],
) -> Result<(), Vec<PartDiff>> {
    let allowed: HashSet<String> = allowed_dirty.iter().map(PartPath::opc_key).collect();
    let unexpected: Vec<PartDiff> = diff_packages(before, after)
        .into_iter()
        .filter(|diff| !allowed.contains(&diff.path().opc_key()))
        .collect();
    if unexpected.is_empty() {
        Ok(())
    } else {
        Err(unexpected)
    }
}

fn collect_parts(package: &OpcPackage) -> BTreeMap<String, PartPath> {
    let mut map: BTreeMap<String, PartPath> = package
        .part_paths()
        .map(|p| (p.opc_key(), p.clone()))
        .collect();
    let ct = PartPath::content_types();
    map.entry(ct.opc_key()).or_insert(ct);
    map
}

#[cfg(test)]
mod test;
