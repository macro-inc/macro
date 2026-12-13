//! Presentation (`.pptx`) workflows for AI tools: describing a deck as text
//! and applying edit operations to its live collaborative copy.
//!
//! The PPTX engine runs in-process. A deck is read from its live room
//! ([`LivePresentationStore`]) when it has one, and otherwise from the
//! uploaded file ([`PresentationFiles`], read-only). Edits always go through
//! the live room, which is created from the uploaded file on the first edit.

mod describe;
mod render;

pub use describe::describe;
pub use render::{MAX_IMAGES, MAX_PNG_BYTES, MAX_RENDER_SLIDES, SlideImage, plan_images};

use super::rendered_images::{NoRenderedImages, RenderedImageStore};
use crate::ports::{LivePresentationError, LivePresentationStore};
use anyhow::Context;
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use pptx_engine::font::FontDb;
use pptx_engine::{EditOp, EditResult, Presentation};
use schemars::JsonSchema;
use serde::Serialize;
use std::sync::Arc;

/// Most operations one edit may apply.
pub const MAX_OPERATIONS: usize = 100;

/// A stored version of a presentation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPresentation {
    /// The file.
    pub bytes: Vec<u8>,
    /// Its document version id.
    pub version: i64,
}

/// Reads the uploaded file of a presentation document that has no live room
/// yet. Never written: edits go to the live room.
#[async_trait::async_trait]
pub trait PresentationFiles: Send + Sync + 'static {
    /// The latest stored version of the document.
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation>;
}

/// Used where no file store is wired: every call fails with a clear message.
pub struct NoPresentationFiles;

#[async_trait::async_trait]
impl PresentationFiles for NoPresentationFiles {
    async fn read(&self, _document_id: &str) -> anyhow::Result<StoredPresentation> {
        anyhow::bail!("presentations cannot be opened from this host")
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
    /// The deck kept being changed by others while the edit was saved.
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

/// Reads and edits presentations after the caller obtained an access receipt.
pub struct PresentationService {
    files: Arc<dyn PresentationFiles>,
    live: Arc<dyn LivePresentationStore>,
    images: Arc<dyn RenderedImageStore>,
}

impl PresentationService {
    /// Compose the service over the live rooms and the uploaded files decks
    /// without a room are read from. Rendering fails until images have a
    /// store ([`Self::with_images`]).
    pub fn new(files: Arc<dyn PresentationFiles>, live: Arc<dyn LivePresentationStore>) -> Self {
        Self {
            files,
            live,
            images: Arc::new(NoRenderedImages),
        }
    }

    /// Keep slide renders in `images`.
    pub fn with_images(mut self, images: Arc<dyn RenderedImageStore>) -> Self {
        self.images = images;
        self
    }

    /// The deck's current bytes: its live room exported when it has one,
    /// otherwise the uploaded file.
    #[tracing::instrument(
        name = "presentation.read_bytes",
        skip_all,
        err,
        fields(document_id = %receipt.entity().entity_id, live = tracing::field::Empty)
    )]
    async fn read_bytes(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> anyhow::Result<Vec<u8>> {
        let live = self
            .live
            .export_pptx(receipt)
            .await
            .context("exporting the live presentation")?;
        tracing::Span::current().record("live", live.is_some());
        match live {
            Some(bytes) => Ok(bytes),
            None => Ok(self
                .files
                .read(&receipt.entity().entity_id)
                .await
                .context("reading the presentation file")?
                .bytes),
        }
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
        let bytes = self.read_bytes(&receipt).await?;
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
        let bytes = self.read_bytes(&receipt).await?;
        let slides = slides.map(<[usize]>::to_vec);
        // Parsing and describing a large deck is CPU work.
        tokio::task::spawn_blocking(move || describe(&mut open(bytes)?, slides.as_deref()))
            .await
            .context("describing the presentation")?
    }

    /// Applies `ops` atomically to the deck's live room.
    pub async fn edit(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        ops: &[EditOp],
    ) -> anyhow::Result<PresentationEditOutcome> {
        Ok(self
            .edit_with_preview(receipt, ops, EditPreview::None)
            .await?
            .outcome)
    }

    /// Applies `ops` atomically to the deck's live room; with a preview, also
    /// renders the slides it changed, from the edited deck, after the write.
    /// The edit never depends on the preview: one that cannot be rendered or
    /// stored only leaves the result without images.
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
        let saved = self.apply_live(&receipt, ops).await?;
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

    /// Applies `ops` inside the live room's write loop and describes what
    /// they changed in the deck as written.
    async fn apply_live(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        ops: &[EditOp],
    ) -> anyhow::Result<LiveEdit> {
        let applied = self
            .live
            .edit(receipt, ops.to_vec())
            .await
            .map_err(live_edit_error)?;
        let document_id = receipt.entity().entity_id.clone();
        let span = tracing::Span::current();
        // Describing the changed slides of a large deck is CPU work.
        tokio::task::spawn_blocking(move || {
            let _entered = span.enter();
            let mut presentation = applied.presentation;
            let (outcome, changed) = edit_outcome(document_id, &mut presentation, &applied.result)?;
            anyhow::Ok(LiveEdit {
                presentation,
                outcome,
                changed,
            })
        })
        .await
        .context("describing the presentation edit")?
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
        let bytes = self.read_bytes(&receipt).await?;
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

/// A batch applied to the live room, and what it changed.
struct LiveEdit {
    /// The deck as written.
    presentation: Presentation,
    outcome: PresentationEditOutcome,
    /// 1-based numbers of the slides the batch changed, in deck order.
    changed: Vec<usize>,
}

/// The live store's refusals as the caller sees them; the rest stay ours.
fn live_edit_error(error: anyhow::Error) -> anyhow::Error {
    match error.downcast::<LivePresentationError>() {
        Ok(LivePresentationError::Rejected(message)) => PresentationError::Rejected(message).into(),
        Ok(LivePresentationError::Busy) => PresentationError::Busy.into(),
        Err(error) => error.context("editing the presentation"),
    }
}

/// A batch applied to a copy of a deck, not yet stored.
struct Applied {
    bytes: Vec<u8>,
    outcome: PresentationEditOutcome,
}

/// Images of the slides an edit changed.
struct PreviewImages {
    images: Vec<SlideImage>,
    omitted: Vec<u32>,
}

/// Images of the `changed` slides of the edited deck, and its slide count.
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
fn preview_failed(step: &'static str, error: &anyhow::Error) {
    tracing::Span::current().record("preview_failed", true);
    tracing::warn!(step, error = %error, "the presentation edit was saved without a preview");
}

/// Applies a batch to a copy of a deck; returns the copy's file and what
/// changed.
fn apply(document_id: String, bytes: Vec<u8>, ops: &[EditOp]) -> anyhow::Result<Applied> {
    let mut pres = open(bytes)?;
    let result = pres
        .apply(ops, embedded_fonts())
        .map_err(|e| PresentationError::Rejected(e.to_string()))?;
    let saved = pres.save().context("serializing the presentation")?;
    let (outcome, _) = edit_outcome(document_id, &mut pres, &result)?;
    Ok(Applied {
        bytes: saved,
        outcome,
    })
}

/// What an applied batch did, named for `document_id`, and the 1-based
/// numbers of the slides it changed, in deck order.
fn edit_outcome(
    document_id: String,
    pres: &mut Presentation,
    result: &EditResult,
) -> anyhow::Result<(PresentationEditOutcome, Vec<usize>)> {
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
        describe(pres, Some(&numbers))?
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
    Ok((outcome, numbers))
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
