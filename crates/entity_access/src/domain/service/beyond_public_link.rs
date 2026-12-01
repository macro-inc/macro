//! Access that does not depend on an entity's public link.

use crate::domain::{
    models::{AccessError, AccessLevel, EntityType},
    ports::{AccessBeyondPublicLink, AccessRepository, EntityAccessService, SourceGrantRepository},
    service::EntityAccessServiceImpl,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use tracing::Level;
use uuid::Uuid;

/// What the two access levels alone settle about access beyond a public link.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LevelsVerdict {
    /// The user has no access at all.
    NoAccess,
    /// Some path other than the public link gives the user their level: there
    /// is no public link, or the user's level is above it.
    BeyondPublicLink,
    /// The public link alone gives the user's level; only a grant of the
    /// user's own can show another path.
    NeedsGrant,
}

/// The access levels' verdict. The user's level is the highest of every path
/// they have, the public link included, so a level above the link's comes
/// from somewhere else.
pub(crate) fn levels_verdict(
    user_level: Option<AccessLevel>,
    public_level: Option<AccessLevel>,
) -> LevelsVerdict {
    let Some(user_level) = user_level else {
        return LevelsVerdict::NoAccess;
    };

    match public_level {
        Some(public_level) if user_level <= public_level => LevelsVerdict::NeedsGrant,
        _ => LevelsVerdict::BeyondPublicLink,
    }
}

impl<R> AccessBeyondPublicLink for EntityAccessServiceImpl<R>
where
    R: AccessRepository + SourceGrantRepository,
{
    #[tracing::instrument(err(level = Level::DEBUG), skip(self, user_id))]
    async fn has_access_beyond_public_link(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<bool, AccessError> {
        let user_level = self
            .get_access_level(Some(user_id), entity_id, entity_type)
            .await?;
        if user_level.is_none() {
            return Ok(false);
        }

        // A signed-out viewer reaches exactly what the public link opens.
        let public_level = self.get_access_level(None, entity_id, entity_type).await?;

        match levels_verdict(user_level, public_level) {
            LevelsVerdict::NoAccess => Ok(false),
            LevelsVerdict::BeyondPublicLink => Ok(true),
            LevelsVerdict::NeedsGrant => {
                // Ids that are not UUIDs can hold no grant.
                let Ok(entity_uuid) = Uuid::parse_str(entity_id) else {
                    return Ok(false);
                };
                self.repo
                    .has_source_grant(&entity_uuid, entity_type, user_id)
                    .await
            }
        }
    }
}

#[cfg(test)]
mod test;
