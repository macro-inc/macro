//! Access that does not depend on any link share.

use crate::domain::{
    models::{AccessError, EntityType},
    ports::{AccessBeyondPublicLink, AccessRepository, EntityAccessService, SourceGrantRepository},
    service::EntityAccessServiceImpl,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use tracing::Level;
use uuid::Uuid;

/// Whether some of a kind's access can come from a link share: its own
/// (`SharePermission.linkShare`, public or team) or one it inherits (an agent
/// session from its call, an attachment from the document it hangs on, a
/// database from a form). For these kinds only a grant to one of the user's
/// sources proves access the link isn't needed for. The other kinds have no
/// link to share, so any access is Macro's own.
fn reachable_through_a_link(entity_type: EntityType) -> bool {
    match entity_type {
        EntityType::Document
        | EntityType::Chat
        | EntityType::Project
        | EntityType::Call
        | EntityType::AgentSession
        | EntityType::Initiative
        | EntityType::EmailThread
        | EntityType::Form
        | EntityType::Database
        | EntityType::DatabaseRow
        | EntityType::ExternalChat
        | EntityType::ForeignEntity
        | EntityType::StaticFile
        | EntityType::Skill
        | EntityType::ChannelMessage => true,
        EntityType::Channel
        | EntityType::CalendarEvent
        | EntityType::CrmCompany
        | EntityType::CrmContact
        | EntityType::CrmPipeline
        | EntityType::ScheduledAction
        | EntityType::Reminder
        | EntityType::Harness
        | EntityType::Team
        | EntityType::User => false,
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
        if !reachable_through_a_link(entity_type) {
            return Ok(true);
        }

        // Owners, shares, team and channel shares and project membership are
        // all `entity_access` grants. Ids that are not UUIDs hold none.
        let Ok(entity_uuid) = Uuid::parse_str(entity_id) else {
            return Ok(false);
        };
        self.repo
            .has_source_grant(&entity_uuid, entity_type, user_id)
            .await
    }
}
