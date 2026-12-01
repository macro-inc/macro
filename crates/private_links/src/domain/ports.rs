//! Storage the private link service needs.

use super::models::{NewPrivateLink, PrivateLinkError, PrivateLinkTarget, PrivateLinkToken};
use entity_access::domain::{
    models::AccessError,
    ports::{AccessBeyondPublicLink, EntityAccessService},
};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use std::future::Future;

/// Stored private links.
pub trait PrivateLinkRepository: Clone + Send + Sync + 'static {
    /// The token of the link for `link.target`, storing `link` when there is
    /// none yet. Repeating a request returns the same token.
    fn get_or_create(
        &self,
        link: &NewPrivateLink,
    ) -> impl Future<Output = Result<PrivateLinkToken, PrivateLinkError>> + Send;

    /// What the link points at, if it exists.
    fn find(
        &self,
        token: &PrivateLinkToken,
    ) -> impl Future<Output = Result<Option<PrivateLinkTarget>, PrivateLinkError>> + Send;
}

/// The access checks private links rely on.
pub trait ItemAccess: Clone + Send + Sync + 'static {
    /// Whether the user can see the item at all, public link included.
    fn can_view(
        &self,
        user: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;

    /// Whether the user can see the item through Macro's own permissions,
    /// without its public link; see [`AccessBeyondPublicLink`].
    fn has_access_beyond_public_link(
        &self,
        user: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;
}

impl<T> ItemAccess for T
where
    T: EntityAccessService + AccessBeyondPublicLink,
{
    async fn can_view(
        &self,
        user: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        let level =
            EntityAccessService::get_access_level(self, Some(&user.0), entity_id, entity_type)
                .await?;
        Ok(level.is_some())
    }

    async fn has_access_beyond_public_link(
        &self,
        user: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        AccessBeyondPublicLink::has_access_beyond_public_link(self, &user.0, entity_id, entity_type)
            .await
    }
}
