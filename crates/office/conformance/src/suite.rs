//! Core conformance verifiers for any [`opc_core::OfficeEngine`]:
//! no-op round-trip byte identity, surgical edit isolation, and multi-peer CRDT convergence.

use std::fmt::Debug;

use loro::{ExportMode, LoroDoc};
use opc_core::{OfficeEngine, OpcPackage, PartPath};
use serde::{Deserialize, Serialize};

use crate::error::ConformanceError;
use crate::fake_asset_store::FakeAssetStore;
use crate::invariants::{
    PartDiff, assert_byte_identical_parts, check_package_invariants, diff_packages,
};

/// Summary returned by [`verify_noop_roundtrip`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundtripReport {
    /// Total OPC parts verified (including `[Content_Types].xml`).
    pub part_count: usize,
    /// Number of parts confirmed byte-for-byte identical.
    pub identical_parts: usize,
    /// Number of `AssetStore::put_asset` calls during import.
    pub asset_puts: usize,
    /// Number of `AssetStore::get_asset` calls during export.
    pub asset_gets: usize,
}

/// Summary returned by [`verify_surgical_edit`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurgicalEditReport {
    /// Parts reported as touched by [`OfficeEngine::apply_edit`].
    pub touched_parts: Vec<PartPath>,
    /// Parts whose uncompressed bytes actually changed between input and export.
    pub changed_parts: Vec<PartPath>,
    /// Count of untouched parts confirmed byte-for-byte identical.
    pub untouched_identical_parts: usize,
}

/// Summary returned by [`verify_crdt_convergence`] and [`verify_multi_peer_convergence`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvergenceReport {
    /// Number of concurrent peers simulated.
    pub peer_count: usize,
    /// Number of merge schedules verified for exact convergence.
    pub schedules_tested: usize,
    /// Part count in the converged exported OPC archive.
    pub converged_part_count: usize,
}

/// Verifies that importing and immediately exporting `package_bytes` preserves
/// every OPC part byte-for-byte and satisfies all ECMA-376 invariants.
pub fn verify_noop_roundtrip<E: OfficeEngine>(
    engine: &E,
    package_bytes: &[u8],
) -> Result<RoundtripReport, ConformanceError> {
    let (report, _) = verify_noop_roundtrip_with_bytes(engine, package_bytes)?;
    Ok(report)
}

/// Variant of [`verify_noop_roundtrip`] that also returns the exported archive bytes
/// (used by the corpus runner to feed optional visual-diff hooks).
pub fn verify_noop_roundtrip_with_bytes<E: OfficeEngine>(
    engine: &E,
    package_bytes: &[u8],
) -> Result<(RoundtripReport, Vec<u8>), ConformanceError> {
    let before = check_package_invariants(package_bytes, "noop_roundtrip.input")?;
    let mut assets = FakeAssetStore::new();

    let doc =
        engine
            .import(package_bytes, &mut assets)
            .map_err(|err| ConformanceError::Engine {
                stage: "noop_roundtrip.import",
                message: err.to_string(),
            })?;
    let exported = engine
        .export(&doc, &assets)
        .map_err(|err| ConformanceError::Engine {
            stage: "noop_roundtrip.export",
            message: err.to_string(),
        })?;

    let after = check_package_invariants(&exported, "noop_roundtrip.export")?;
    if let Err(diffs) = assert_byte_identical_parts(&before, &after, &[]) {
        return Err(ConformanceError::UnexpectedPartDiffs {
            stage: "noop_roundtrip",
            diffs,
        });
    }

    let part_count = count_all_parts(&after);
    let report = RoundtripReport {
        part_count,
        identical_parts: part_count,
        asset_puts: assets.put_count(),
        asset_gets: assets.get_count(),
    };
    Ok((report, exported))
}

/// Verifies that applying `edit_op` modifies ONLY parts listed in `expected_dirty_parts`
/// while every untouched part remains byte-for-byte identical and all OPC invariants hold.
pub fn verify_surgical_edit<E: OfficeEngine>(
    engine: &E,
    package_bytes: &[u8],
    edit_op: &E::EditOp,
    expected_dirty_parts: &[PartPath],
) -> Result<SurgicalEditReport, ConformanceError> {
    let before = check_package_invariants(package_bytes, "surgical_edit.input")?;
    let mut assets = FakeAssetStore::new();

    let doc =
        engine
            .import(package_bytes, &mut assets)
            .map_err(|err| ConformanceError::Engine {
                stage: "surgical_edit.import",
                message: err.to_string(),
            })?;
    let summary = engine
        .apply_edit(&doc, edit_op, &mut assets)
        .map_err(|err| ConformanceError::Engine {
            stage: "surgical_edit.apply_edit",
            message: err.to_string(),
        })?;
    let exported = engine
        .export(&doc, &assets)
        .map_err(|err| ConformanceError::Engine {
            stage: "surgical_edit.export",
            message: err.to_string(),
        })?;

    let after = check_package_invariants(&exported, "surgical_edit.export")?;
    if let Err(diffs) = assert_byte_identical_parts(&before, &after, expected_dirty_parts) {
        return Err(ConformanceError::UnexpectedPartDiffs {
            stage: "surgical_edit",
            diffs,
        });
    }

    let all_diffs = diff_packages(&before, &after);
    if !expected_dirty_parts.is_empty() && all_diffs.is_empty() {
        return Err(ConformanceError::SurgicalEditNoOp {
            expected_dirty_parts: expected_dirty_parts.to_vec(),
        });
    }
    let changed_parts: Vec<PartPath> = all_diffs.iter().map(|d| d.path().clone()).collect();
    let total_parts = count_all_parts(&after);
    // Removed parts are already absent from `after`, so subtract only diffs present in `after`.
    let changed_in_after = all_diffs
        .iter()
        .filter(|d| !matches!(d, PartDiff::Removed { .. }))
        .count();
    let untouched_identical_parts = total_parts.saturating_sub(changed_in_after);

    Ok(SurgicalEditReport {
        touched_parts: summary.touched_parts,
        changed_parts,
        untouched_identical_parts,
    })
}

/// Verifies exact CRDT convergence for two concurrent peers applying `peer_a_ops` and
/// `peer_b_ops` starting from the same imported snapshot, across multiple merge orders.
pub fn verify_crdt_convergence<E>(
    engine: &E,
    package_bytes: &[u8],
    peer_a_ops: &[E::EditOp],
    peer_b_ops: &[E::EditOp],
) -> Result<ConvergenceReport, ConformanceError>
where
    E: OfficeEngine,
    E::Projection: PartialEq + Debug,
{
    verify_multi_peer_convergence(engine, package_bytes, &[peer_a_ops, peer_b_ops])
}

/// Generalized multi-peer convergence verifier for `2..N` concurrent peers.
///
/// Spawns one independent [`LoroDoc`] per peer (each with a distinct peer id) from the
/// same imported snapshot, applies each peer's ops independently, then merges updates in
/// multiple distinct delivery orders (forward, reverse, round-robin interleaved, and
/// reverse-interleaved) and verifies exact Loro value, projection, OPC invariant, and
/// byte-identical exported-part convergence across all schedules.
pub fn verify_multi_peer_convergence<E>(
    engine: &E,
    package_bytes: &[u8],
    peer_ops: &[&[E::EditOp]],
) -> Result<ConvergenceReport, ConformanceError>
where
    E: OfficeEngine,
    E::Projection: PartialEq + Debug,
{
    let _ = check_package_invariants(package_bytes, "crdt_convergence.input")?;
    let mut shared_assets = FakeAssetStore::new();

    let base_doc = engine
        .import(package_bytes, &mut shared_assets)
        .map_err(|err| ConformanceError::Engine {
            stage: "crdt_convergence.import",
            message: err.to_string(),
        })?;
    let base_snapshot =
        base_doc
            .export(ExportMode::Snapshot)
            .map_err(|err| ConformanceError::Loro {
                stage: "crdt_convergence.export_base_snapshot",
                message: err.to_string(),
            })?;

    // Each peer forks from the identical base snapshot with a unique peer id and collects
    // per-operation Loro delta updates alongside any assets created during its edits.
    let mut peer_deltas: Vec<Vec<Vec<u8>>> = Vec::with_capacity(peer_ops.len());
    let mut peer_full_updates: Vec<Vec<u8>> = Vec::with_capacity(peer_ops.len());

    for (peer_idx, ops) in peer_ops.iter().enumerate() {
        let peer_doc = fork_peer(&base_snapshot, (peer_idx as u64) + 1)?;
        let mut peer_assets = shared_assets.clone();
        let initial_vv = peer_doc.oplog_vv();
        let mut deltas = Vec::with_capacity(ops.len());

        for op in *ops {
            let before_vv = peer_doc.oplog_vv();
            engine
                .apply_edit(&peer_doc, op, &mut peer_assets)
                .map_err(|err| ConformanceError::Engine {
                    stage: "crdt_convergence.apply_edit",
                    message: err.to_string(),
                })?;
            let delta = peer_doc
                .export(ExportMode::updates(&before_vv))
                .map_err(|err| ConformanceError::Loro {
                    stage: "crdt_convergence.export_delta",
                    message: err.to_string(),
                })?;
            deltas.push(delta);
        }

        let full = peer_doc
            .export(ExportMode::updates(&initial_vv))
            .map_err(|err| ConformanceError::Loro {
                stage: "crdt_convergence.export_peer_full",
                message: err.to_string(),
            })?;
        shared_assets.merge_from(&peer_assets);
        peer_deltas.push(deltas);
        peer_full_updates.push(full);
    }

    // Build distinct delivery schedules over the collected updates.
    let schedules = build_merge_schedules(&peer_full_updates, &peer_deltas);
    let mut reference: Option<(String, loro::LoroValue, E::Projection, OpcPackage)> = None;

    for (schedule_idx, (schedule_name, updates)) in schedules.iter().enumerate() {
        let observer = fork_peer(&base_snapshot, 10_000 + (schedule_idx as u64))?;
        for update in updates {
            observer
                .import(update)
                .map_err(|err| ConformanceError::Loro {
                    stage: "crdt_convergence.import_update",
                    message: err.to_string(),
                })?;
        }

        let deep_val = observer.get_deep_value();
        let projection = engine
            .project(&observer)
            .map_err(|err| ConformanceError::Engine {
                stage: "crdt_convergence.project",
                message: err.to_string(),
            })?;
        let exported =
            engine
                .export(&observer, &shared_assets)
                .map_err(|err| ConformanceError::Engine {
                    stage: "crdt_convergence.export",
                    message: err.to_string(),
                })?;
        let exported_pkg = check_package_invariants(&exported, "crdt_convergence.export")?;

        match &reference {
            None => {
                reference = Some((schedule_name.clone(), deep_val, projection, exported_pkg));
            }
            Some((ref_name, ref_val, ref_proj, ref_pkg)) => {
                if &deep_val != ref_val {
                    return Err(ConformanceError::ConvergenceMismatch {
                        schedule: schedule_name.clone(),
                        detail: format!("Loro deep value diverged from schedule `{ref_name}`"),
                    });
                }
                if &projection != ref_proj {
                    return Err(ConformanceError::ConvergenceMismatch {
                        schedule: schedule_name.clone(),
                        detail: format!(
                            "engine projection diverged from schedule `{ref_name}`: \
                             expected {ref_proj:?}, got {projection:?}"
                        ),
                    });
                }
                if let Err(diffs) = assert_byte_identical_parts(ref_pkg, &exported_pkg, &[]) {
                    return Err(ConformanceError::ConvergenceMismatch {
                        schedule: schedule_name.clone(),
                        detail: format!(
                            "exported OPC parts diverged from schedule `{ref_name}` ({} diffs)",
                            diffs.len()
                        ),
                    });
                }
            }
        }
    }

    let converged_part_count = reference
        .as_ref()
        .map_or(0, |(_, _, _, pkg)| count_all_parts(pkg));

    Ok(ConvergenceReport {
        peer_count: peer_ops.len(),
        schedules_tested: schedules.len(),
        converged_part_count,
    })
}

fn fork_peer(snapshot: &[u8], peer_id: u64) -> Result<LoroDoc, ConformanceError> {
    let doc = LoroDoc::new();
    doc.set_peer_id(peer_id)
        .map_err(|err| ConformanceError::Loro {
            stage: "crdt_convergence.set_peer_id",
            message: err.to_string(),
        })?;
    doc.import(snapshot).map_err(|err| ConformanceError::Loro {
        stage: "crdt_convergence.import_snapshot",
        message: err.to_string(),
    })?;
    Ok(doc)
}

fn build_merge_schedules<'a>(
    peer_full_updates: &'a [Vec<u8>],
    peer_deltas: &'a [Vec<Vec<u8>>],
) -> Vec<(String, Vec<&'a [u8]>)> {
    let mut schedules = Vec::new();

    // 1. Forward batch order: Peer 0, Peer 1, ..., Peer N-1.
    schedules.push((
        "forward_batch".to_owned(),
        peer_full_updates.iter().map(Vec::as_slice).collect(),
    ));

    // 2. Reverse batch order: Peer N-1, ..., Peer 1, Peer 0.
    schedules.push((
        "reverse_batch".to_owned(),
        peer_full_updates.iter().rev().map(Vec::as_slice).collect(),
    ));

    // 3. Round-robin op-by-op interleaving (0..N).
    let max_ops = peer_deltas.iter().map(Vec::len).max().unwrap_or(0);
    let mut interleaved_fwd = Vec::new();
    for step in 0..max_ops {
        for peer in peer_deltas {
            if let Some(delta) = peer.get(step) {
                interleaved_fwd.push(delta.as_slice());
            }
        }
    }
    schedules.push(("interleaved_forward".to_owned(), interleaved_fwd));

    // 4. Reverse round-robin op-by-op interleaving (N-1..0).
    let mut interleaved_rev = Vec::new();
    for step in 0..max_ops {
        for peer in peer_deltas.iter().rev() {
            if let Some(delta) = peer.get(step) {
                interleaved_rev.push(delta.as_slice());
            }
        }
    }
    schedules.push(("interleaved_reverse".to_owned(), interleaved_rev));

    schedules
}

fn count_all_parts(package: &OpcPackage) -> usize {
    let ct = PartPath::content_types();
    let has_ct_entry = package.has_part(&ct);
    package.part_paths().count() + usize::from(!has_ct_entry)
}

#[cfg(test)]
mod test;
