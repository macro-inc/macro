//! The team gallery's models.

use chrono::{DateTime, Utc};
use models_permissions::share_permission::access_level::AccessLevel;

use crate::domain::models::VersionNumber;

/// Whether an artifact is listed in its team's gallery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GalleryListing {
    /// Not listed.
    #[default]
    Unlisted,
    /// Listed in `team_id`'s gallery.
    Listed {
        /// The owner's team when it was listed, whose gallery shows it while
        /// the owner is still on it.
        team_id: uuid::Uuid,
        /// Listing shared it with that team; unlisting removes that share.
        shared_by_listing: bool,
    },
}

impl GalleryListing {
    /// Whether it is listed.
    pub fn is_listed(self) -> bool {
        matches!(self, Self::Listed { .. })
    }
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
