//! Making and opening private links.

#[cfg(test)]
mod test;

use super::{
    models::{
        AppPath, CreatePrivateLink, NewPrivateLink, PrivateLinkError, PrivateLinkTarget,
        PrivateLinkToken, supports_private_link,
    },
    ports::{ItemAccess, PrivateLinkRepository},
};
use macro_user_id::user_id::MacroUserIdStr;
use entity_access::domain::models::AccessError;
use std::str::FromStr;
use tracing::Level;

/// An access check's failure: a refusal is [`PrivateLinkError::Forbidden`],
/// an outage or bug [`PrivateLinkError::Internal`].
fn access_error(error: AccessError) -> PrivateLinkError {
    match error {
        AccessError::Unauthorized
        | AccessError::UnauthorizedWithMessage(_)
        | AccessError::BadRequest(_)
        | AccessError::NotFound(_) => PrivateLinkError::Forbidden,
        AccessError::Unavailable(_) | AccessError::Internal(_) => {
            PrivateLinkError::Internal(rootcause::report!(error).into())
        }
    }
}

/// Most links one item may have, across all of its paths.
pub const MAX_LINKS_PER_ITEM: u64 = 200;

/// Makes private links and opens them for viewers with access.
#[derive(Clone)]
pub struct PrivateLinkService<R, A> {
    repo: R,
    access: A,
}

impl<R, A> PrivateLinkService<R, A>
where
    R: PrivateLinkRepository,
    A: ItemAccess,
{
    /// A service over this storage and access check.
    pub fn new(repo: R, access: A) -> Self {
        Self { repo, access }
    }

    /// The token of a private link to an item the caller can see. The same
    /// item and path always get the same token.
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user, request), fields(entity_type = %request.entity_type, entity_id = %request.entity_id))]
    pub async fn create(
        &self,
        user: MacroUserIdStr<'static>,
        request: CreatePrivateLink,
    ) -> Result<PrivateLinkToken, PrivateLinkError> {
        if !supports_private_link(request.entity_type) {
            return Err(PrivateLinkError::BadRequest(
                "This kind of item can't have a private link",
            ));
        }
        let path = AppPath::parse(&request.path, &request.entity_id)?;

        // Only someone who could open the link may make it. A public link
        // isn't enough: the same item shares one token, so making it would
        // tell an outsider which item a token they found points at.
        let has_access = self
            .access
            .has_access_beyond_public_link(&user, &request.entity_id, request.entity_type)
            .await
            .map_err(access_error)?;
        if !has_access {
            return Err(PrivateLinkError::Forbidden);
        }

        let target = PrivateLinkTarget {
            entity_type: request.entity_type,
            entity_id: request.entity_id,
            path,
        };
        if let Some(token) = self.repo.find_token(&target).await? {
            return Ok(token);
        }

        // Paths vary (a query names a message), so each item may have a few
        // links; the cap keeps one person from filling the table with them.
        let existing = self
            .repo
            .count_for_item(target.entity_type, &target.entity_id)
            .await?;
        if existing >= MAX_LINKS_PER_ITEM {
            return Err(PrivateLinkError::BadRequest(
                "This item has too many private links",
            ));
        }

        let link = NewPrivateLink {
            token: PrivateLinkToken::generate(),
            target,
            created_by: user,
        };
        if let Some(token) = self.repo.insert(&link).await? {
            return Ok(token);
        }

        // Someone stored a link for the same target in the meantime.
        self.repo
            .find_token(&link.target)
            .await?
            .ok_or(PrivateLinkError::NotFound)
    }

    /// The path a private link opens, for a viewer who can see its item
    /// through Macro's own permissions. A public link on the item does not
    /// count: holding this link must never be what lets someone in. A missing
    /// link and a viewer without access both answer
    /// [`PrivateLinkError::NotFound`].
    #[tracing::instrument(err(level = Level::DEBUG), skip_all, fields(entity_type = tracing::field::Empty, entity_id = tracing::field::Empty, has_access = tracing::field::Empty))]
    pub async fn resolve(
        &self,
        user: MacroUserIdStr<'static>,
        token: &str,
    ) -> Result<AppPath, PrivateLinkError> {
        let token = PrivateLinkToken::from_str(token)?;
        let target = self
            .repo
            .find(&token)
            .await?
            .ok_or(PrivateLinkError::NotFound)?;

        let span = tracing::Span::current();
        span.record("entity_type", target.entity_type.as_ref());
        span.record("entity_id", target.entity_id.as_str());

        let has_access = self
            .access
            .has_access_beyond_public_link(&user, &target.entity_id, target.entity_type)
            .await
            // A refusal of any kind reads as no access, so the answer for a
            // stored link never differs from a missing one's.
            .map_err(|error| match access_error(error) {
                PrivateLinkError::Forbidden => PrivateLinkError::NotFound,
                other => other,
            })?;
        span.record("has_access", has_access);
        if !has_access {
            return Err(PrivateLinkError::NotFound);
        }

        Ok(target.path)
    }
}
