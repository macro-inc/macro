//! Storage the private link service needs.

use super::models::{NewPrivateLink, PrivateLinkError, PrivateLinkTarget, PrivateLinkToken};
use entity_access::domain::{models::AccessError, ports::AccessBeyondPublicLink};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use std::future::Future;

/// Stored private links.
pub trait PrivateLinkRepository: Clone + Send + Sync + 'static {
    /// The token of the stored link for `target`, if there is one.
    fn find_token(
        &self,
        target: &PrivateLinkTarget,
    ) -> impl Future<Output = Result<Option<PrivateLinkToken>, PrivateLinkError>> + Send;

    /// How many links point at one item, whatever their paths.
    fn count_for_item(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> impl Future<Output = Result<u64, PrivateLinkError>> + Send;

    /// Store `link`; `None` when a link for its target was stored first.
    fn insert(
        &self,
        link: &NewPrivateLink,
    ) -> impl Future<Output = Result<Option<PrivateLinkToken>, PrivateLinkError>> + Send;

    /// What the link points at, if it exists.
    fn find(
        &self,
        token: &PrivateLinkToken,
    ) -> impl Future<Output = Result<Option<PrivateLinkTarget>, PrivateLinkError>> + Send;
}

/// The access check private links rely on: access through Macro's own
/// permissions, never a link share; see [`AccessBeyondPublicLink`].
pub trait ItemAccess: Clone + Send + Sync + 'static {
    /// Whether the user can see the item without any link share.
    fn has_access_beyond_public_link(
        &self,
        user: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<bool, AccessError>> + Send;
}

impl<T> ItemAccess for T
where
    T: AccessBeyondPublicLink,
{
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
