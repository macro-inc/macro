//! What previews are made of.

use chrono::{DateTime, Utc};

use crate::domain::models::VersionNumber;

/// The largest preview image stored. A 640×400 WebP is far smaller; anything
/// bigger is not a picture of a page.
pub const MAX_PREVIEW_BYTES: usize = 512 * 1024;

/// A stored preview: the picture of one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewImage {
    /// The version pictured.
    pub version: VersionNumber,
    /// The WebP image.
    pub bytes: bytes::Bytes,
}

/// An artifact whose preview is due, claimed by one renderer until
/// `lease_until`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuePreview {
    /// The artifact.
    pub document_id: String,
    /// When the claim lapses and another renderer may take it. Finishing
    /// clears the due time only while it still holds this lease, so a save
    /// made during the render asks for another.
    pub lease_until: DateTime<Utc>,
    /// Renders claimed since the last success or new request, this one
    /// included.
    pub attempts: u8,
    /// The artifact's own database, which the page may read.
    pub own_database_id: Option<uuid::Uuid>,
}

/// What a render pictures: the artifact's current version, as its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewSubject {
    /// The person who owns it; `None` when a team does, and the page then
    /// gets nothing but its files.
    pub owner: Option<macro_user_id::user_id::MacroUserIdStr<'static>>,
    /// Its current version.
    pub version: VersionNumber,
}

/// What the renderer opens: one version's page in Macro's frame, as the
/// owner, held to the page's own database and shared reads.
#[derive(Clone, PartialEq, Eq)]
pub struct RenderRequest {
    /// The artifact.
    pub document_id: String,
    /// The version pictured.
    pub version: VersionNumber,
    /// The frame document's URL, with the page and its content token in the
    /// fragment. Never logged.
    pub frame_url: String,
    /// A read credential for the page's requests, or `None` for an artifact
    /// no person owns, whose page then gets nothing but its files. Never
    /// logged.
    pub credential: Option<String>,
    /// The artifact's own database, which the page may read.
    pub own_database_id: Option<uuid::Uuid>,
}

impl std::fmt::Debug for RenderRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderRequest")
            .field("document_id", &self.document_id)
            .field("version", &self.version)
            .field("frame_url", &"[redacted]")
            .field(
                "credential",
                &self.credential.as_ref().map(|_| "[redacted]"),
            )
            .field("own_database_id", &self.own_database_id)
            .finish()
    }
}

/// Why a render produced no picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderFailure {
    /// The page never said it was ready.
    PageNotReady,
    /// The renderer was busy or unreachable; try again later.
    Unavailable,
    /// The renderer answered with something that is not a preview.
    BadImage,
}

impl RenderFailure {
    /// Its name in spans.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PageNotReady => "page_not_ready",
            Self::Unavailable => "unavailable",
            Self::BadImage => "bad_image",
        }
    }
}

/// How a claimed render ended, for its span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderOutcome {
    /// Stored.
    Rendered,
    /// The artifact is gone or in the trash: nothing to picture.
    Gone,
    /// Failed; tried again after the lease unless attempts ran out.
    Failed,
    /// Out of attempts: not tried again until something asks.
    GaveUp,
}

impl RenderOutcome {
    /// Its name in spans.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rendered => "rendered",
            Self::Gone => "gone",
            Self::Failed => "failed",
            Self::GaveUp => "gave_up",
        }
    }
}
