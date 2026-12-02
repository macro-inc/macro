//! The team gallery's use cases.

use std::future::Future;

use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use models_permissions::share_permission::access_level::OwnerAccessLevel;

use crate::domain::error::ArtifactError;
use crate::domain::gallery::models::GalleryEntry;

/// List artifacts in their team's gallery, and read the gallery.
pub trait GalleryApi: Send + Sync + 'static {
    /// Whether the receipt's artifact is listed, for its owner's share
    /// dialog.
    fn listed(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// List or unlist the receipt's artifact, for its recorded owner.
    /// Listing shares it with the owner's team at View when the team had no
    /// share of it; unlisting removes a share listing made. Returns whether
    /// it is listed now.
    fn set_listed(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        listed: bool,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;

    /// The receipt's team's gallery: its listed artifacts the caller can
    /// open, most recently saved first.
    fn gallery(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<Vec<GalleryEntry>, ArtifactError>> + Send;
}
