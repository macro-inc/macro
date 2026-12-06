//! Presentation (`.pptx`) workflows for AI tools: describing a deck as text
//! and applying edit operations as a new version of the document.
//!
//! The PPTX engine runs in-process; the stored file is read and written
//! through [`PresentationFiles`].

mod describe;

pub use describe::describe;

use anyhow::Context;
use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use pptx_engine::font::FontDb;
use pptx_engine::{EditOp, Presentation};
use schemars::JsonSchema;
use serde::Serialize;
use std::sync::Arc;

/// Most operations one edit may apply.
pub const MAX_OPERATIONS: usize = 100;

/// Times an edit is re-read and re-applied when the deck was saved by
/// someone else between its read and its write.
pub const MAX_EDIT_ATTEMPTS: u32 = 3;

/// A stored version of a presentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPresentation {
    /// The file.
    pub bytes: Vec<u8>,
    /// Its document version id.
    pub version: i64,
}

/// What became of a write conditioned on the version it was based on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentationWrite {
    /// Stored as the new latest version.
    Saved {
        /// The new version's id.
        version: i64,
    },
    /// Another version was stored after the expected one; nothing was
    /// written.
    Conflict {
        /// The latest version's id.
        latest: i64,
    },
}

/// Reads and writes the stored file of a presentation document.
#[async_trait::async_trait]
pub trait PresentationFiles: Send + Sync + 'static {
    /// The latest stored version of the document.
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation>;
    /// Stores `bytes` as the document's newest version if `expected` is
    /// still the latest one, atomically.
    async fn write(
        &self,
        document_id: &str,
        bytes: Vec<u8>,
        expected: i64,
    ) -> anyhow::Result<PresentationWrite>;
}

/// Used where no file store is wired: every call fails with a clear message.
pub struct NoPresentationFiles;

#[async_trait::async_trait]
impl PresentationFiles for NoPresentationFiles {
    async fn read(&self, _document_id: &str) -> anyhow::Result<StoredPresentation> {
        anyhow::bail!("presentations cannot be opened from this host")
    }

    async fn write(
        &self,
        _document_id: &str,
        _bytes: Vec<u8>,
        _expected: i64,
    ) -> anyhow::Result<PresentationWrite> {
        anyhow::bail!("presentations cannot be edited from this host")
    }
}

/// A slide or shape an edit created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreatedItem {
    /// Slide id.
    pub slide: u32,
    /// Shape id, for created shapes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<u32>,
    /// Section id, for created sections.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

/// What an edit did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PresentationEditOutcome {
    /// The edited document (clients reload open editors of it).
    pub document_id: String,
    /// Slides and shapes the operations created, in order.
    pub created: Vec<CreatedItem>,
    /// Whether slides were added, removed, or reordered, or the slide size
    /// or sections changed.
    pub structure_changed: bool,
    /// The changed slides as they now read (after a structure change, the
    /// deck summary and sections too).
    pub changed_slides: String,
}

/// Errors the caller can act on (as opposed to infrastructure failures).
#[derive(Debug, thiserror::Error)]
pub enum PresentationError {
    /// The file is not a readable presentation.
    #[error("the document is not a readable PowerPoint file: {0}")]
    Unreadable(String),
    /// An operation was rejected; nothing was saved.
    #[error("{0} (no changes were saved)")]
    Rejected(String),
    /// Too many or too few operations.
    #[error("send between 1 and {MAX_OPERATIONS} operations")]
    BatchSize,
    /// The deck kept being saved by others while the edit was saved.
    #[error(
        "the presentation kept changing while this edit was being saved; read it again and retry (no changes were saved)"
    )]
    Busy,
}

/// An edit as it was saved: the deck with the operations applied, its new
/// version, and what changed.
pub struct SavedEdit {
    /// The edited deck, as saved.
    pub presentation: Presentation,
    /// The version it was saved as.
    pub version: i64,
    /// What the operations did.
    pub outcome: PresentationEditOutcome,
}

/// Reads and edits presentations after the caller obtained an access receipt.
pub struct PresentationService {
    files: Arc<dyn PresentationFiles>,
}

impl PresentationService {
    /// Compose the service over a file store.
    pub fn new(files: Arc<dyn PresentationFiles>) -> Self {
        Self { files }
    }

    /// Describes the deck (or the given 1-based slides) as text.
    pub async fn read(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        slides: Option<&[usize]>,
    ) -> anyhow::Result<String> {
        let bytes = self
            .files
            .read(&receipt.entity().entity_id)
            .await
            .context("reading the presentation file")?
            .bytes;
        let slides = slides.map(<[usize]>::to_vec);
        // Parsing and describing a large deck is CPU work.
        tokio::task::spawn_blocking(move || describe(&mut open(bytes)?, slides.as_deref()))
            .await
            .context("describing the presentation")?
    }

    /// Applies `ops` atomically and saves the result as a new version.
    pub async fn edit(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        ops: &[EditOp],
    ) -> anyhow::Result<PresentationEditOutcome> {
        if ops.is_empty() || ops.len() > MAX_OPERATIONS {
            return Err(PresentationError::BatchSize.into());
        }
        let saved = self
            .apply_and_save(&receipt.entity().entity_id, ops)
            .await?;
        Ok(saved.outcome)
    }

    /// Reads the latest version, applies `ops` and saves the result on the
    /// condition that nobody saved another version in between; when someone
    /// did, the edit is applied again to theirs, so neither is lost. Returns
    /// the attempt that was saved.
    #[tracing::instrument(
        name = "presentation.apply_and_save",
        skip_all,
        fields(document_id = %document_id, operations = ops.len(), attempts = tracing::field::Empty),
        err
    )]
    async fn apply_and_save(&self, document_id: &str, ops: &[EditOp]) -> anyhow::Result<SavedEdit> {
        let mut attempts = 0;
        let saved = loop {
            if attempts == MAX_EDIT_ATTEMPTS {
                break None;
            }
            attempts += 1;
            if let Some(saved) = self.attempt_edit(document_id, ops).await? {
                break Some(saved);
            }
        };
        tracing::Span::current().record("attempts", attempts);
        saved.ok_or_else(|| PresentationError::Busy.into())
    }

    /// One read → apply → conditional write; `None` when another version
    /// was saved after the read, so nothing was written.
    async fn attempt_edit(
        &self,
        document_id: &str,
        ops: &[EditOp],
    ) -> anyhow::Result<Option<SavedEdit>> {
        let stored = self
            .files
            .read(document_id)
            .await
            .context("reading the presentation file")?;
        let batch = ops.to_vec();
        let id = document_id.to_owned();
        let applied = tokio::task::spawn_blocking(move || apply(id, stored.bytes, &batch))
            .await
            .context("editing the presentation")??;
        // The write runs to completion even if this request is dropped, so a
        // version is never recorded without its file.
        let files = self.files.clone();
        let id = document_id.to_owned();
        let expected = stored.version;
        let bytes = applied.bytes;
        let written = tokio::spawn(async move { files.write(&id, bytes, expected).await })
            .await
            .context("saving the presentation")?
            .context("saving the presentation")?;
        Ok(match written {
            PresentationWrite::Saved { version } => Some(SavedEdit {
                presentation: applied.presentation,
                version,
                outcome: applied.outcome,
            }),
            PresentationWrite::Conflict { latest } => {
                tracing::info!(
                    expected,
                    latest,
                    "presentation saved elsewhere meanwhile; applying the edit again"
                );
                None
            }
        })
    }

    /// Stores `bytes` (the whole deck, as an editor saves it) as a new
    /// version if `expected` is still the latest version.
    #[tracing::instrument(
        name = "presentation.save",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            bytes = bytes.len(),
            expected,
            outcome = tracing::field::Empty
        ),
        err
    )]
    pub async fn save(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        bytes: Vec<u8>,
        expected: i64,
    ) -> anyhow::Result<PresentationWrite> {
        let files = self.files.clone();
        let id = receipt.entity().entity_id.clone();
        // As in `apply_and_save`: never a version without its file.
        let written = tokio::spawn(async move { files.write(&id, bytes, expected).await })
            .await
            .context("saving the presentation")?
            .context("saving the presentation")?;
        tracing::Span::current().record(
            "outcome",
            match written {
                PresentationWrite::Saved { .. } => "saved",
                PresentationWrite::Conflict { .. } => "conflict",
            },
        );
        Ok(written)
    }

    /// Applies `ops` (possibly none) to a copy of the deck and returns the
    /// copy's bytes; the original is left as it is. The outcome names
    /// `document_id`, the document the caller stores the copy as.
    pub async fn edited_copy(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        ops: &[EditOp],
    ) -> anyhow::Result<(Vec<u8>, PresentationEditOutcome)> {
        if ops.len() > MAX_OPERATIONS {
            return Err(PresentationError::BatchSize.into());
        }
        let bytes = self
            .files
            .read(&receipt.entity().entity_id)
            .await
            .context("reading the presentation file")?
            .bytes;
        if ops.is_empty() {
            // A plain copy: keep the original bytes exactly.
            open(bytes.clone())?;
            return Ok((
                bytes,
                PresentationEditOutcome {
                    document_id: String::new(),
                    created: Vec::new(),
                    structure_changed: false,
                    changed_slides: String::new(),
                },
            ));
        }
        let ops = ops.to_vec();
        let applied = tokio::task::spawn_blocking(move || apply(String::new(), bytes, &ops))
            .await
            .context("editing the presentation")??;
        Ok((applied.bytes, applied.outcome))
    }
}

fn open(bytes: Vec<u8>) -> anyhow::Result<Presentation> {
    Presentation::open(bytes).map_err(|e| PresentationError::Unreadable(e.to_string()).into())
}

/// A batch applied to a deck, not yet saved.
struct Applied {
    presentation: Presentation,
    bytes: Vec<u8>,
    outcome: PresentationEditOutcome,
}

/// Applies a batch to a deck; returns the edited deck, its file and what
/// changed.
fn apply(document_id: String, bytes: Vec<u8>, ops: &[EditOp]) -> anyhow::Result<Applied> {
    let mut pres = open(bytes)?;
    let result = pres
        .apply(ops, embedded_fonts())
        .map_err(|e| PresentationError::Rejected(e.to_string()))?;
    let saved = pres.save().context("serializing the presentation")?;
    let numbers: Vec<usize> = result
        .changed_slides
        .iter()
        .filter_map(|id| {
            pres.slides()
                .iter()
                .position(|s| s.id == *id)
                .map(|i| i + 1)
        })
        .collect();
    // A structure change (deleted slides, sections, slide size) shows in the
    // deck summary even when no remaining slide changed.
    let changed_slides = if numbers.is_empty() && !result.structure_changed {
        String::new()
    } else {
        describe(&mut pres, Some(&numbers))?
    };
    let outcome = PresentationEditOutcome {
        document_id,
        created: result
            .created
            .iter()
            .map(|c| CreatedItem {
                slide: c.slide,
                shape: c.shape,
                section: c.section.clone(),
            })
            .collect(),
        structure_changed: result.structure_changed,
        changed_slides,
    };
    Ok(Applied {
        presentation: pres,
        bytes: saved,
        outcome,
    })
}

/// The engine's bundled, metric-compatible fonts (for text fitting).
fn embedded_fonts() -> &'static FontDb {
    FontDb::global()
}

#[cfg(test)]
mod test;
