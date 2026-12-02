//! The team gallery's models.

use chrono::{DateTime, Utc};
use models_permissions::share_permission::access_level::AccessLevel;

use crate::domain::models::VersionNumber;

/// Whether an artifact is listed in its team's gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GalleryListing {
    /// It is listed.
    pub listed: bool,
    /// Listing it shared it with the owner's team; unlisting removes that
    /// share. Never set while it is not listed.
    pub shared_by_listing: bool,
}

/// The owner's team's explicit share of an artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamShare {
    /// The owner's team, when the owner is on one.
    pub team_id: Option<uuid::Uuid>,
    /// The level the team holds by explicit share, if any; a share through
    /// a folder does not count.
    pub level: Option<AccessLevel>,
}

/// One artifact in a team's gallery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryEntry {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// Its owner.
    pub owner_id: String,
    /// The version it serves.
    pub current_version: VersionNumber,
    /// When that version was saved.
    pub updated_at: DateTime<Utc>,
    /// How many artifacts were remixed from it.
    pub remix_count: u32,
}
