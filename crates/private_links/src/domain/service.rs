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
use std::str::FromStr;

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
    #[tracing::instrument(err, skip(self, user, request), fields(entity_type = %request.entity_type, entity_id = %request.entity_id))]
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

        // Anyone who can see the item may link to it; the link itself grants
        // nothing, since every viewer is checked when they open it.
        let can_view = self
            .access
            .can_view(&user, &request.entity_id, request.entity_type)
            .await
            .map_err(|error| PrivateLinkError::Internal(rootcause::report!(error).into()))?;
        if !can_view {
            return Err(PrivateLinkError::Forbidden);
        }

        self.repo
            .get_or_create(&NewPrivateLink {
                token: PrivateLinkToken::generate(),
                target: PrivateLinkTarget {
                    entity_type: request.entity_type,
                    entity_id: request.entity_id,
                    path,
                },
                created_by: user,
            })
            .await
    }

    /// The path a private link opens, for a viewer who can see its item
    /// through Macro's own permissions. A public link on the item does not
    /// count: holding this link must never be what lets someone in. A missing
    /// link and a viewer without access both answer
    /// [`PrivateLinkError::NotFound`].
    #[tracing::instrument(err, skip_all, fields(entity_type = tracing::field::Empty, entity_id = tracing::field::Empty, has_access = tracing::field::Empty))]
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
            .map_err(|error| PrivateLinkError::Internal(rootcause::report!(error).into()))?;
        span.record("has_access", has_access);
        if !has_access {
            return Err(PrivateLinkError::NotFound);
        }

        Ok(target.path)
    }
}
