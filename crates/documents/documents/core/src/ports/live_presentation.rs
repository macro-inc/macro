//! The live collaborative copy of a `.pptx` presentation, kept by `office_runtime`.
//!
//! Object-safe, with boxed futures, so [`crate::presentation::PresentationService`] can hold an
//! `Arc<dyn LivePresentationStore>` without `documents_core` depending on `office_runtime_core`.

use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use pptx_engine::{EditOp, EditResult, Presentation};

/// Boxed future returned by [`LivePresentationStore`].
pub type BoxedPresentationFuture<'a, T> =
    std::pin::Pin<Box<dyn Future<Output = anyhow::Result<T>> + Send + 'a>>;

/// Reads and edits a presentation's live collaborative room.
pub trait LivePresentationStore: Send + Sync + 'static {
    /// The live `.pptx` exported from the room, or `None` when the document has no room yet
    /// (the caller then reads the immutable uploaded file, read-only).
    fn export_pptx<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedPresentationFuture<'a, Option<Vec<u8>>>;

    /// Applies `ops` atomically to the room, upgrading an uploaded deck into one first, and
    /// returns the deck as edited.
    ///
    /// Fails with [`LivePresentationError`] when an operation is rejected or the room kept
    /// changing; nothing is written then.
    fn edit<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<EditAccessLevel>,
        ops: Vec<EditOp>,
    ) -> BoxedPresentationFuture<'a, LivePresentationEdit>;
}

/// A batch applied to the live room.
pub struct LivePresentationEdit {
    /// The deck with the batch applied, as written to the room.
    pub presentation: Presentation,
    /// What the batch did.
    pub result: EditResult,
}

/// An edit of the live room the caller can act on. Nothing was written.
#[derive(Debug, thiserror::Error)]
pub enum LivePresentationError {
    /// An operation was rejected, or the deck cannot be edited yet.
    #[error("{0}")]
    Rejected(String),
    /// Others kept changing the room while the edit was written.
    #[error("the presentation kept changing while this edit was being saved")]
    Busy,
}

/// Used where no live store is wired: no deck has a room, and edits fail with a clear message.
pub struct NoLivePresentations;

impl LivePresentationStore for NoLivePresentations {
    fn export_pptx<'a>(
        &'a self,
        _access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedPresentationFuture<'a, Option<Vec<u8>>> {
        Box::pin(async { Ok(None) })
    }

    fn edit<'a>(
        &'a self,
        _access: &'a EntityAccessReceipt<EditAccessLevel>,
        _ops: Vec<EditOp>,
    ) -> BoxedPresentationFuture<'a, LivePresentationEdit> {
        Box::pin(async { anyhow::bail!("presentations cannot be edited from this host") })
    }
}
