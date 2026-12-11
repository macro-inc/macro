//! Pluggable visual-diff and scorecard reporting hooks for format engines.
//!
//! Keeping visual rendering behind traits avoids coupling `office_conformance`
//! to any rasterizer or rendering crate while allowing `.docx`/`.pptx`/`.xlsx`
//! engines to attach SSIM and regression scorecards.

use serde::{Deserialize, Serialize};

use crate::corpus::CorpusEntryResult;

/// Visual comparison score between a baseline archive and a round-tripped archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisualDiffScore {
    /// Structural similarity index in `[0.0, 1.0]` (`1.0` = pixel-identical).
    pub ssim: f64,
    /// Maximum per-channel pixel delta observed (`0` = pixel-identical).
    pub max_pixel_delta: u8,
    /// Optional human-readable notes (e.g. per-page or per-slide summary).
    pub notes: Option<String>,
}

/// Optional callback invoked during corpus runs to visually score round-tripped output.
pub trait VisualDiffHook {
    /// Compares `before_bytes` against `after_bytes` for corpus entry `entry_id`.
    fn compare(
        &self,
        entry_id: &str,
        before_bytes: &[u8],
        after_bytes: &[u8],
    ) -> Result<VisualDiffScore, String>;
}

/// Optional sink that receives each [`CorpusEntryResult`] as a corpus run progresses.
pub trait ScorecardHook {
    /// Records the result of one corpus entry.
    fn record(&mut self, result: &CorpusEntryResult);
}

/// Default [`ScorecardHook`] that discards recorded entries.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopScorecardHook;

impl ScorecardHook for NoopScorecardHook {
    fn record(&mut self, _result: &CorpusEntryResult) {}
}
