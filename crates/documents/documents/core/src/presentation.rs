//! Presentation (`.pptx`) workflows for AI tools: describing a deck as text
//! and applying edit operations as a new version of the document.
//!
//! The PPTX engine runs in-process; the stored file is read and written
//! through [`PresentationFiles`].

mod describe;
mod render;
mod structure;

pub use describe::describe;
pub use render::{MAX_IMAGES, MAX_PNG_BYTES, MAX_RENDER_SLIDES, SlideImage, plan_images};
pub use structure::{
    ChartSeriesStructure, ChartStructure, HeaderFooterStructure, LayoutStructure,
    MAX_STRUCTURE_BYTES, ParagraphStructure, PlaceholderStructure, PresentationStructure,
    ShapeKind, ShapeStructure, SlideStructure, TableStructure, ThemeColorStructure, ThemeStructure,
};

use super::rendered_images::{NoRenderedImages, RenderedImageStore};
use anyhow::Context;
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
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
    /// A slide number outside the deck.
    #[error("there is no slide {slide}; the presentation has {slide_count} slides")]
    NoSuchSlide {
        /// The 1-based slide asked for.
        slide: usize,
        /// Slides in the deck.
        slide_count: usize,
    },
    /// The structure of the slides asked for is too large to return at once.
    #[error(
        "the presentation's structure is too large to read at once; read these slides in separate calls: {}",
        ranges.join(", ")
    )]
    StructureTooLarge {
        /// Runs of slides (`1-12`, `13`) that each fit in one read.
        ranges: Vec<String>,
    },
    /// The deck was saved after the version an edit required; nothing was saved.
    #[error(
        "the presentation changed since version {expected} (now {latest}); read it again and rebuild the edit (no changes were saved)"
    )]
    Changed {
        /// The version the edit required.
        expected: i64,
        /// The latest version.
        latest: i64,
    },
    /// An image of these slides is too large to show even at reduced size.
    #[error("the image of slides {slides:?} is too large to show; render fewer slides at a time")]
    ImageTooLarge {
        /// The 1-based slides in the image.
        slides: Vec<u32>,
    },
}

/// A stored image of one or more slides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedImage {
    /// Storage id of the PNG, readable through the presentation's render route.
    pub file_id: String,
    /// 1-based slides it shows, left to right, top to bottom.
    pub slides: Vec<u32>,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The PNG bytes, for a model to see now.
    pub png: Vec<u8>,
}

/// Slides rendered as images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedSlides {
    /// Slides in the deck.
    pub slide_count: u32,
    /// At most two images, in slide order.
    pub images: Vec<RenderedImage>,
    /// 1-based slides asked for (or changed) but not shown, over the limit.
    pub omitted: Vec<u32>,
}

/// Whether an edit renders the slides it changed.
#[derive(Debug, Clone)]
pub enum EditPreview {
    /// No images.
    None,
    /// Render the changed slides and keep the images as `owner`'s files.
    ChangedSlides {
        /// Who the stored images belong to.
        owner: MacroUserIdStr<'static>,
    },
}

/// An applied edit and, when asked for, images of the slides it changed.
#[derive(Debug, Clone)]
pub struct PresentationEdit {
    /// What the edit did.
    pub outcome: PresentationEditOutcome,
    /// The changed slides as images; `None` when no preview was asked for or
    /// no remaining slide changed.
    pub preview: Option<RenderedSlides>,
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
    /// 1-based numbers of the slides the operations changed, in deck order.
    pub changed: Vec<usize>,
}

/// One read → apply → conditional write.
enum Attempt {
    /// Saved as the new latest version.
    Saved(Box<SavedEdit>),
    /// Another version was saved after the one read; nothing was written.
    Raced {
        /// The latest version.
        latest: i64,
    },
}

/// Reads and edits presentations after the caller obtained an access receipt.
pub struct PresentationService {
    files: Arc<dyn PresentationFiles>,
    images: Arc<dyn RenderedImageStore>,
}

impl PresentationService {
    /// Compose the service over a file store. Rendering fails until images
    /// have a store ([`Self::with_images`]).
    pub fn new(files: Arc<dyn PresentationFiles>) -> Self {
        Self {
            files,
            images: Arc::new(NoRenderedImages),
        }
    }

    /// Keep slide renders in `images`.
    pub fn with_images(mut self, images: Arc<dyn RenderedImageStore>) -> Self {
        self.images = images;
        self
    }

    /// Renders the given 1-based slides (or the first ones) as at most two
    /// PNGs and keeps them as `owner`'s files.
    #[tracing::instrument(
        name = "presentation.render",
        skip_all,
        err,
        fields(
            document_id = %receipt.entity().entity_id,
            slides_requested = slides.map(<[usize]>::len),
            slides_rendered = tracing::field::Empty,
            images = tracing::field::Empty,
            png_bytes = tracing::field::Empty,
        )
    )]
    pub async fn render(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        owner: &MacroUserIdStr<'static>,
        slides: Option<&[usize]>,
    ) -> anyhow::Result<RenderedSlides> {
        let document_id = receipt.entity().entity_id.clone();
        let bytes = self
            .files
            .read(&document_id)
            .await
            .context("reading the presentation file")?
            .bytes;
        let slides = slides.map(<[usize]>::to_vec);
        let span = tracing::Span::current();
        let (slide_count, images, omitted) = tokio::task::spawn_blocking(move || {
            let _entered = span.enter();
            let mut pres = open(bytes)?;
            let slide_count = pres.slides().len();
            let selection = render::select_slides(slides.as_deref(), slide_count)?;
            let images = render::render_images(&mut pres, &selection.shown, embedded_fonts())?;
            anyhow::Ok((slide_count, images, selection.omitted))
        })
        .await
        .context("rendering the presentation")??;
        self.store(&document_id, owner, slide_count, images, omitted)
            .await
    }

    /// Keeps rendered images as `owner`'s files.
    async fn store(
        &self,
        document_id: &str,
        owner: &MacroUserIdStr<'static>,
        slide_count: usize,
        images: Vec<SlideImage>,
        omitted: Vec<u32>,
    ) -> anyhow::Result<RenderedSlides> {
        let span = tracing::Span::current();
        span.record(
            "slides_rendered",
            images.iter().map(|image| image.slides.len()).sum::<usize>(),
        );
        span.record("images", images.len());
        span.record(
            "png_bytes",
            images.iter().map(|image| image.png.len()).sum::<usize>(),
        );
        let stored = futures::future::try_join_all(images.into_iter().map(|image| async move {
            let name = format!(
                "{}slides-{}.png",
                render_name_prefix(document_id),
                slide_list(&image.slides)
            );
            let stored = self
                .images
                .save_png(owner, &name, image.png.clone())
                .await
                .context("storing the slide image")?;
            anyhow::Ok(RenderedImage {
                file_id: stored.file_id,
                slides: image.slides,
                width: image.width,
                height: image.height,
                png: image.png,
            })
        }))
        .await?;
        Ok(RenderedSlides {
            slide_count: u32::try_from(slide_count).unwrap_or(u32::MAX),
            images: stored,
            omitted,
        })
    }

    /// The bytes of a stored render of the receipt's presentation, or `None`
    /// when `file_id` is not one.
    pub async fn rendered_image(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        file_id: &str,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        if !is_file_id(file_id) {
            return Ok(None);
        }
        self.images
            .read_png(file_id, &render_name_prefix(&receipt.entity().entity_id))
            .await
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
        Ok(self.edit_versioned(receipt, ops, None).await?.0)
    }

    /// The deck (or the given 1-based slides) as structured data, with the
    /// version read.
    #[tracing::instrument(
        name = "presentation.structure",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            slides_requested = slides.map(<[usize]>::len),
            slide_count = tracing::field::Empty,
            shapes = tracing::field::Empty,
        )
    )]
    pub async fn structure(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        slides: Option<&[usize]>,
    ) -> anyhow::Result<PresentationStructure> {
        self.read_structure(receipt, slides)
            .await
            .inspect_err(|error| log_failure("reading the structure", error))
    }

    async fn read_structure(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        slides: Option<&[usize]>,
    ) -> anyhow::Result<PresentationStructure> {
        let stored = self
            .files
            .read(&receipt.entity().entity_id)
            .await
            .context("reading the presentation file")?;
        let slides = slides.map(<[usize]>::to_vec);
        let span = tracing::Span::current();
        // Parsing and outlining a large deck is CPU work.
        let read = tokio::task::spawn_blocking(move || {
            let _entered = span.enter();
            let deck = open(stored.bytes)?
                .outline()
                .map_err(|e| PresentationError::Unreadable(e.to_string()))?;
            anyhow::Ok(structure::structure(
                &deck,
                stored.version,
                slides.as_deref(),
            )?)
        })
        .await
        .context("reading the presentation's structure")??;
        let span = tracing::Span::current();
        span.record("slide_count", read.slide_count);
        span.record(
            "shapes",
            read.slides.iter().map(|s| s.shapes.len()).sum::<usize>(),
        );
        Ok(read)
    }

    /// Applies `ops` atomically and saves the result as a new version,
    /// returning what they did and that version. With `expected`, the edit
    /// applies only to that version and fails with
    /// [`PresentationError::Changed`] once another was saved; without it, an
    /// edit raced by another save is applied again to the newer version.
    #[tracing::instrument(
        name = "presentation.edit_versioned",
        skip_all,
        fields(
            document_id = %receipt.entity().entity_id,
            operations = ops.len(),
            expected,
            version = tracing::field::Empty,
        )
    )]
    pub async fn edit_versioned(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        ops: &[EditOp],
        expected: Option<i64>,
    ) -> anyhow::Result<(PresentationEditOutcome, i64)> {
        if ops.is_empty() || ops.len() > MAX_OPERATIONS {
            return Err(PresentationError::BatchSize.into());
        }
        let document_id = &receipt.entity().entity_id;
        let saved = match expected {
            None => self.apply_and_save(document_id, ops).await,
            Some(expected) => self.apply_at(document_id, ops, expected).await,
        }
        .inspect_err(|error| log_failure("editing", error))?;
        tracing::Span::current().record("version", saved.version);
        Ok((saved.outcome, saved.version))
    }

    /// Applies `ops` atomically and saves the result as a new version; with
    /// a preview, also renders the slides it changed, from the saved deck,
    /// after the write. The edit never depends on the preview: one that
    /// cannot be rendered or stored only leaves the result without images.
    #[tracing::instrument(
        name = "presentation.edit",
        skip_all,
        err,
        fields(
            document_id = %receipt.entity().entity_id,
            operations = ops.len(),
            slides_rendered = tracing::field::Empty,
            images = tracing::field::Empty,
            png_bytes = tracing::field::Empty,
            preview_failed = tracing::field::Empty,
        )
    )]
    pub async fn edit_with_preview(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        ops: &[EditOp],
        preview: EditPreview,
    ) -> anyhow::Result<PresentationEdit> {
        if ops.is_empty() || ops.len() > MAX_OPERATIONS {
            return Err(PresentationError::BatchSize.into());
        }
        let document_id = receipt.entity().entity_id.clone();
        let saved = self.apply_and_save(&document_id, ops).await?;
        let preview = match preview {
            EditPreview::ChangedSlides { owner } if !saved.changed.is_empty() => {
                let (presentation, changed) = (saved.presentation, saved.changed);
                let span = tracing::Span::current();
                let rendered = tokio::task::spawn_blocking(move || {
                    let _entered = span.enter();
                    render_changed(presentation, &changed)
                })
                .await
                .context("rendering the changed slides")
                .and_then(|rendered| rendered);
                match rendered {
                    Ok((slide_count, images)) => self
                        .store(
                            &document_id,
                            &owner,
                            slide_count,
                            images.images,
                            images.omitted,
                        )
                        .await
                        .inspect_err(|error| preview_failed("storing", error))
                        .ok(),
                    Err(error) => {
                        preview_failed("rendering", &error);
                        None
                    }
                }
            }
            _ => None,
        };
        Ok(PresentationEdit {
            outcome: saved.outcome,
            preview,
        })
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
            if let Attempt::Saved(saved) = self.attempt_edit(document_id, ops, None).await? {
                break Some(*saved);
            }
        };
        tracing::Span::current().record("attempts", attempts);
        saved.ok_or_else(|| PresentationError::Busy.into())
    }

    /// Applies `ops` to version `expected` and saves the result only if it
    /// is still the latest version.
    #[tracing::instrument(
        name = "presentation.apply_at",
        skip_all,
        fields(document_id = %document_id, operations = ops.len(), expected)
    )]
    async fn apply_at(
        &self,
        document_id: &str,
        ops: &[EditOp],
        expected: i64,
    ) -> anyhow::Result<SavedEdit> {
        match self.attempt_edit(document_id, ops, Some(expected)).await? {
            Attempt::Saved(saved) => Ok(*saved),
            Attempt::Raced { latest } if latest < expected => Err(PresentationError::Rejected(
                format!("there is no version {expected}; the latest is {latest}"),
            )
            .into()),
            Attempt::Raced { latest } => {
                Err(PresentationError::Changed { expected, latest }.into())
            }
        }
    }

    /// One read → apply → conditional write. With `expected`, a read of
    /// another version writes nothing. [`Attempt::Raced`] when another
    /// version was saved, so nothing was written.
    async fn attempt_edit(
        &self,
        document_id: &str,
        ops: &[EditOp],
        expected: Option<i64>,
    ) -> anyhow::Result<Attempt> {
        let stored = self
            .files
            .read(document_id)
            .await
            .context("reading the presentation file")?;
        if let Some(expected) = expected
            && stored.version != expected
        {
            return Ok(Attempt::Raced {
                latest: stored.version,
            });
        }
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
            PresentationWrite::Saved { version } => Attempt::Saved(Box::new(SavedEdit {
                presentation: applied.presentation,
                version,
                outcome: applied.outcome,
                changed: applied.changed,
            })),
            PresentationWrite::Conflict { latest } => {
                tracing::info!(expected, latest, "presentation saved elsewhere meanwhile");
                Attempt::Raced { latest }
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

/// The bytes of a new, empty presentation: 16:9, the Office theme, the
/// standard eleven layouts and one empty Title Slide. Every call returns the
/// same bytes.
pub fn blank_deck() -> anyhow::Result<Vec<u8>> {
    pptx_engine::blank::blank_deck().context("making a blank presentation")
}

fn open(bytes: Vec<u8>) -> anyhow::Result<Presentation> {
    Presentation::open(bytes).map_err(|e| PresentationError::Unreadable(e.to_string()).into())
}

/// A batch applied to a deck, not yet saved.
struct Applied {
    presentation: Presentation,
    bytes: Vec<u8>,
    outcome: PresentationEditOutcome,
    /// 1-based numbers of the slides the batch changed, in deck order.
    changed: Vec<usize>,
}

/// Images of the slides an edit changed.
struct PreviewImages {
    images: Vec<SlideImage>,
    omitted: Vec<u32>,
}

/// Images of the `changed` slides of the saved deck, and its slide count.
fn render_changed(
    mut pres: Presentation,
    changed: &[usize],
) -> anyhow::Result<(usize, PreviewImages)> {
    let slide_count = pres.slides().len();
    let selection = render::select_slides(Some(changed), slide_count)?;
    Ok((
        slide_count,
        PreviewImages {
            images: render::render_images(&mut pres, &selection.shown, embedded_fonts())?,
            omitted: selection.omitted,
        },
    ))
}

/// Records on the edit's span that its preview failed. The error names no
/// slide content, only what failed.
/// Logs a failed read or edit by its kind alone: the error's text can quote
/// the deck's content (a parse error, a rejected operation).
fn log_failure(step: &'static str, error: &anyhow::Error) {
    let kind = match error.downcast_ref::<PresentationError>() {
        Some(PresentationError::Unreadable(_)) => "unreadable",
        Some(PresentationError::Rejected(_)) => "rejected",
        Some(PresentationError::BatchSize) => "batch_size",
        Some(PresentationError::Busy) => "busy",
        Some(PresentationError::NoSuchSlide { .. }) => "no_such_slide",
        Some(PresentationError::StructureTooLarge { .. }) => "structure_too_large",
        Some(PresentationError::Changed { .. }) => "changed",
        Some(PresentationError::ImageTooLarge { .. }) => "image_too_large",
        None => "internal",
    };
    tracing::error!(step, error_kind = kind, "presentation request failed");
}

fn preview_failed(step: &'static str, error: &anyhow::Error) {
    tracing::Span::current().record("preview_failed", true);
    tracing::warn!(step, error = %error, "the presentation edit was saved without a preview");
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
        changed: numbers,
    })
}

/// Longest static file id.
const MAX_FILE_ID_LEN: usize = 128;

/// Whether `id` has the shape of a static file id (a single path segment).
fn is_file_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_FILE_ID_LEN
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// How the file names of a presentation's renders start; reads checked for
/// one presentation ask only for these names.
fn render_name_prefix(document_id: &str) -> String {
    format!("presentation-{document_id}-")
}

/// "3-4-5" for slides 3, 4 and 5.
fn slide_list(slides: &[u32]) -> String {
    slides
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join("-")
}

/// The engine's bundled, metric-compatible fonts (for text fitting).
fn embedded_fonts() -> &'static FontDb {
    FontDb::global()
}

#[cfg(test)]
mod test;
