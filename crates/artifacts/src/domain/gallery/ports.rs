//! What the team gallery needs from the outside.

use std::collections::HashSet;
use std::future::Future;

use entity_access::domain::models::EntityAccessReceipt;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{AccessLevel, OwnerAccessLevel};

use crate::domain::error::ArtifactError;
use crate::domain::gallery::models::{GalleryEntry, GalleryListing, TeamShare};

/// Listings, in the `artifacts` table, and the team share they make.
pub trait GalleryListings: Send + Sync + 'static {
    /// Whether `document_id` is listed; not listed when it has no record.
    fn listing(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<GalleryListing, ArtifactError>> + Send;

    /// Store `document_id`'s listing.
    fn set_listing(
        &self,
        document_id: &str,
        listing: GalleryListing,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The owner's team's explicit share of `document_id`.
    fn team_share(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<TeamShare, ArtifactError>> + Send;

    /// The artifacts listed in `team_id`'s gallery whose owner is still on
    /// it and that are not in the trash, most recently saved first, at most
    /// `limit`.
    fn listed_in_team(
        &self,
        team_id: uuid::Uuid,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<GalleryEntry>, ArtifactError>> + Send;
}

/// Sharing with the owner's team, and who can open what, through the
/// documents domain.
pub trait GalleryShares: Send + Sync + 'static {
    /// Set the owner's team's explicit share of the receipt's artifact to
    /// `level`, or remove it, as its recorded owner, the receipt's caller,
    /// would in the share dialog.
    fn set_team_share(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        level: Option<AccessLevel>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Which of `document_ids` `user` can open.
    fn openable(
        &self,
        user: &MacroUserIdStr<'static>,
        document_ids: &[String],
    ) -> impl Future<Output = Result<HashSet<String>, ArtifactError>> + Send;
}
