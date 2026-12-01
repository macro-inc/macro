//! What a run writes: which source rows to insert, update and delete, from
//! the rows the sync wrote before and what the source holds now.

#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use models_databases::{CellWrite, RowId};
use sha2::{Digest, Sha256};

/// SHA-256 of a row's rendered cells, to tell whether it changed.
pub type Fingerprint = [u8; 32];

/// A source row the sync wrote, and the table row holding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowMapping {
    /// The source's id for the row.
    pub external_id: String,
    /// The table row.
    pub row_id: RowId,
    /// What the row's cells were when last written; `None` while its insert
    /// is in flight, whose row may or may not exist.
    pub fingerprint: Option<Fingerprint>,
    /// When the table last refused the row's write; `None` once written.
    /// Such rows are retried after the others, least recently refused
    /// first, so they never hold the others back and none waits forever.
    pub refused_at: Option<DateTime<Utc>>,
    /// The source's revision of the row as last written.
    pub revision: Option<DateTime<Utc>>,
    /// The last scan that read the row.
    pub seen_generation: i64,
    /// Whether a run left the row's write untried after its batch's
    /// refusal budget ran out.
    pub deferred: bool,
}

/// A row as the source holds it now: every synced column's cell, cleared
/// where the source has no value.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceRow {
    /// The source's id for the row.
    pub external_id: String,
    /// Its cells, in column order.
    pub cells: Vec<CellWrite>,
    /// The source's revision of it (its edit time), when it has one.
    pub revision: Option<DateTime<Utc>>,
}

/// A source row to add to the table.
#[derive(Debug, Clone, PartialEq)]
pub struct RowInsert {
    /// The source's id for the row.
    pub external_id: String,
    /// The id an earlier, unfinished insert reserved, which this one reuses.
    pub row_id: Option<RowId>,
    /// Its cells.
    pub cells: Vec<CellWrite>,
    /// Their fingerprint.
    pub fingerprint: Fingerprint,
    /// The source's revision of it.
    pub revision: Option<DateTime<Utc>>,
}

/// A table row whose source row changed.
#[derive(Debug, Clone, PartialEq)]
pub struct RowUpdate {
    /// The source's id for the row.
    pub external_id: String,
    /// The table row.
    pub row_id: RowId,
    /// Its cells.
    pub cells: Vec<CellWrite>,
    /// Their fingerprint.
    pub fingerprint: Fingerprint,
    /// The source's revision of it.
    pub revision: Option<DateTime<Utc>>,
}

/// A row the table refused before, tried again.
#[derive(Debug, Clone, PartialEq)]
pub enum RowRetry {
    /// Its insert.
    Insert(RowInsert),
    /// Its update.
    Update(RowUpdate),
}

/// A source row that is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowDelete {
    /// The source's id for the row.
    pub external_id: String,
    /// The table row to remove; `None` when it is gone already.
    pub row_id: Option<RowId>,
}

/// Everything one run writes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SyncPlan {
    /// Rows to add.
    pub inserts: Vec<RowInsert>,
    /// Rows to rewrite.
    pub updates: Vec<RowUpdate>,
    /// Rows to remove.
    pub deletes: Vec<RowDelete>,
    /// Rows the table refused before, least recently refused first; a run
    /// tries them after everything else, and only some of them.
    pub retries: Vec<RowRetry>,
    /// Rows the table holds as the source has them whose ledger entry is
    /// behind: refused or deferred before, or read at a newer revision. The
    /// ledger settles them: no longer refused or deferred, revision forward.
    pub settled: Vec<(String, Option<DateTime<Utc>>)>,
}

/// The fingerprint of a row's cells.
pub fn fingerprint(cells: &[CellWrite]) -> Fingerprint {
    let mut hasher = Sha256::new();
    for cell in cells {
        hasher.update(cell.column.as_uuid().as_bytes());
        hasher.update(format!("{:?}", cell.value));
    }
    hasher.finalize().into()
}

/// Plan a run. `present` holds which mapped rows the table still has.
/// Rows mirror the source: a row someone deleted in Macro comes back. A row
/// the source lists twice counts once, at its newest revision, and a row
/// older than the one last written is left alone. Rows are deleted only by
/// the run that ends a clean scan, `ending_scan`: those neither this run nor
/// an earlier part of that scan read.
pub fn plan(
    mappings: &[RowMapping],
    present: &HashSet<RowId>,
    rows: Vec<SourceRow>,
    ending_scan: Option<i64>,
) -> SyncPlan {
    let by_external_id: HashMap<&str, &RowMapping> = mappings
        .iter()
        .map(|mapping| (mapping.external_id.as_str(), mapping))
        .collect();
    let seen: HashSet<String> = rows.iter().map(|row| row.external_id.clone()).collect();
    let mut planned = SyncPlan::default();
    let mut retries: Vec<(DateTime<Utc>, RowRetry)> = Vec::new();

    for row in newest(rows) {
        let row_fingerprint = fingerprint(&row.cells);
        let Some(mapping) = by_external_id.get(row.external_id.as_str()) else {
            planned.inserts.push(RowInsert {
                external_id: row.external_id,
                row_id: None,
                cells: row.cells,
                fingerprint: row_fingerprint,
                revision: row.revision,
            });
            continue;
        };
        if older(row.revision, mapping.revision) {
            continue;
        }

        let write = if present.contains(&mapping.row_id) {
            if mapping.fingerprint == Some(row_fingerprint) {
                let newer = row.revision.is_some_and(|revision| {
                    mapping.revision.is_none_or(|written| written < revision)
                });
                if newer || mapping.refused_at.is_some() || mapping.deferred {
                    planned.settled.push((row.external_id, row.revision));
                }
                continue;
            }
            RowRetry::Update(RowUpdate {
                external_id: row.external_id,
                row_id: mapping.row_id,
                cells: row.cells,
                fingerprint: row_fingerprint,
                revision: row.revision,
            })
        } else {
            // An unfinished insert retries under the id it reserved; a row
            // someone deleted comes back under a new one.
            RowRetry::Insert(RowInsert {
                external_id: row.external_id,
                row_id: mapping.fingerprint.is_none().then_some(mapping.row_id),
                cells: row.cells,
                fingerprint: row_fingerprint,
                revision: row.revision,
            })
        };
        match (mapping.refused_at, write) {
            (Some(refused_at), write) => retries.push((refused_at, write)),
            (None, RowRetry::Insert(insert)) => planned.inserts.push(insert),
            (None, RowRetry::Update(update)) => planned.updates.push(update),
        }
    }
    // Least recently refused first, so a run that tries only some of them
    // reaches the others on later runs.
    retries.sort_by(|(left_at, left), (right_at, right)| {
        left_at
            .cmp(right_at)
            .then_with(|| retry_external_id(left).cmp(retry_external_id(right)))
    });
    planned.retries = retries.into_iter().map(|(_, retry)| retry).collect();

    if let Some(generation) = ending_scan {
        planned.deletes = mappings
            .iter()
            .filter(|mapping| {
                !seen.contains(&mapping.external_id) && mapping.seen_generation != generation
            })
            .map(|mapping| RowDelete {
                external_id: mapping.external_id.clone(),
                row_id: present.contains(&mapping.row_id).then_some(mapping.row_id),
            })
            .collect();
    }

    planned
}

/// Whether a read at `revision` is older than the one last written.
fn older(revision: Option<DateTime<Utc>>, written: Option<DateTime<Utc>>) -> bool {
    matches!((revision, written), (Some(read), Some(written)) if read < written)
}

/// Each source row once, at its newest revision, in the order first listed.
fn newest(rows: Vec<SourceRow>) -> Vec<SourceRow> {
    let mut kept: Vec<SourceRow> = Vec::with_capacity(rows.len());
    let mut index: HashMap<String, usize> = HashMap::new();
    for row in rows {
        match index.get(&row.external_id) {
            Some(&at) => {
                if older(kept[at].revision, row.revision) {
                    kept[at] = row;
                }
            }
            None => {
                index.insert(row.external_id.clone(), kept.len());
                kept.push(row);
            }
        }
    }
    kept
}

fn retry_external_id(retry: &RowRetry) -> &str {
    match retry {
        RowRetry::Insert(insert) => &insert.external_id,
        RowRetry::Update(update) => &update.external_id,
    }
}
