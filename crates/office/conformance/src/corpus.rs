//! Pure in-memory corpus runner with optional visual-diff and scorecard callbacks.

use opc_core::{OfficeEngine, OpcInvariantViolation};
use serde::{Deserialize, Serialize};

use crate::error::ConformanceError;
use crate::scorecard::{ScorecardHook, VisualDiffHook, VisualDiffScore};
use crate::suite::{RoundtripReport, verify_noop_roundtrip_with_bytes};

/// A single corpus input archive loaded into memory by the caller.
#[derive(Clone, Debug)]
pub struct CorpusEntry {
    /// Stable identifier for reporting (for example a relative fixture filename).
    pub id: String,
    /// Raw OPC archive bytes.
    pub bytes: Vec<u8>,
}

/// Conformance outcome for one [`CorpusEntry`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CorpusEntryResult {
    /// Corpus entry identifier.
    pub id: String,
    /// Whether round-trip, invariant, and optional visual-diff checks passed.
    pub passed: bool,
    /// Round-trip byte-identity and asset metrics when round-trip succeeded.
    pub roundtrip: Option<RoundtripReport>,
    /// Visual similarity score when a [`VisualDiffHook`] was provided and succeeded.
    pub visual_score: Option<VisualDiffScore>,
    /// Failure description when `passed` is `false`.
    pub error: Option<String>,
    /// Structural OPC invariant violations recorded during the check, if any.
    pub invariant_violations: Vec<String>,
}

/// Aggregate conformance report across a corpus of OPC fixtures.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CorpusReport {
    /// Format identifier reported by [`OfficeEngine::format_id`].
    pub format_id: String,
    /// Total entries evaluated.
    pub total: usize,
    /// Number of passing entries.
    pub passed: usize,
    /// Number of failing entries.
    pub failed: usize,
    /// Per-entry results in input order.
    pub entries: Vec<CorpusEntryResult>,
}

impl CorpusReport {
    /// Returns `true` when every entry passed and at least one entry was evaluated.
    pub fn all_passed(&self) -> bool {
        self.total > 0 && self.failed == 0
    }
}

/// Runs the no-op round-trip and invariant conformance check across `entries`,
/// invoking optional `visual_hook` and `scorecard_hook` callbacks without doing disk I/O.
pub fn run_corpus<E: OfficeEngine>(
    engine: &E,
    entries: &[CorpusEntry],
    visual_hook: Option<&dyn VisualDiffHook>,
    mut scorecard_hook: Option<&mut dyn ScorecardHook>,
) -> CorpusReport {
    let mut results = Vec::with_capacity(entries.len());
    let mut passed_count = 0usize;

    for entry in entries {
        let result = run_single_entry(engine, entry, visual_hook);
        if result.passed {
            passed_count += 1;
        }
        if let Some(hook) = scorecard_hook.as_deref_mut() {
            hook.record(&result);
        }
        results.push(result);
    }

    let total = results.len();
    CorpusReport {
        format_id: engine.format_id().to_owned(),
        total,
        passed: passed_count,
        failed: total - passed_count,
        entries: results,
    }
}

fn run_single_entry<E: OfficeEngine>(
    engine: &E,
    entry: &CorpusEntry,
    visual_hook: Option<&dyn VisualDiffHook>,
) -> CorpusEntryResult {
    match verify_noop_roundtrip_with_bytes(engine, &entry.bytes) {
        Ok((roundtrip, exported_bytes)) => {
            if let Some(hook) = visual_hook {
                match hook.compare(&entry.id, &entry.bytes, &exported_bytes) {
                    Ok(score) => CorpusEntryResult {
                        id: entry.id.clone(),
                        passed: true,
                        roundtrip: Some(roundtrip),
                        visual_score: Some(score),
                        error: None,
                        invariant_violations: Vec::new(),
                    },
                    Err(err) => CorpusEntryResult {
                        id: entry.id.clone(),
                        passed: false,
                        roundtrip: Some(roundtrip),
                        visual_score: None,
                        error: Some(format!("visual diff hook failed: {err}")),
                        invariant_violations: Vec::new(),
                    },
                }
            } else {
                CorpusEntryResult {
                    id: entry.id.clone(),
                    passed: true,
                    roundtrip: Some(roundtrip),
                    visual_score: None,
                    error: None,
                    invariant_violations: Vec::new(),
                }
            }
        }
        Err(err) => {
            let invariant_violations = match &err {
                ConformanceError::InvariantViolations { violations, .. } => violations
                    .iter()
                    .map(OpcInvariantViolation::to_string)
                    .collect(),
                _ => Vec::new(),
            };
            CorpusEntryResult {
                id: entry.id.clone(),
                passed: false,
                roundtrip: None,
                visual_score: None,
                error: Some(err.to_string()),
                invariant_violations,
            }
        }
    }
}

#[cfg(test)]
mod test;
