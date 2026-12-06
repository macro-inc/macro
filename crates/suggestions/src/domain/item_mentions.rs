//! The items a suggestion is about, as the mention chips the app attaches to
//! a chat message: a prompt that says "the attached thread" names an item the
//! agent can then read, whether the person opens it in the composer or runs
//! it in the background. The web app builds the same chips for the composer
//! (`apps/web/src/features/suggestions/suggestion-actions.ts`).

use mention_utils::serialize::{
    ChannelMentionParams, EmailMentionParams, channel_mention, email_mention, item_mention,
};
use model_entity::EntityType;

use super::model::Target;

/// Mention chips for every item in `about` the app has a chip for, in order,
/// separated by spaces; empty when there are none.
pub fn item_mentions(about: &[Target]) -> String {
    about
        .iter()
        .filter_map(|target| {
            mention(target)?
                .inspect_err(|error| {
                    tracing::warn!(
                        error = ?error,
                        entity_type = %target.entity_type,
                        "suggestion item mention failed"
                    );
                })
                .ok()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `target` as a chip, or `None` for a kind the app has no chip for. Names are
/// left empty: the app shows each item's live name, and the agent reads it.
fn mention(target: &Target) -> Option<Result<String, serde_json::Error>> {
    let id = target.entity_id.as_str();
    let block = match target.entity_type {
        EntityType::Channel => {
            return Some(channel_mention(
                id,
                "",
                ChannelMentionParams {
                    channel_message_id: target.part_id.as_deref(),
                    channel_thread_id: None,
                },
            ));
        }
        EntityType::EmailThread => {
            return Some(email_mention(
                id,
                "",
                EmailMentionParams {
                    email_message_id: target.part_id.as_deref(),
                },
            ));
        }
        // A suggestion doesn't know a document's file type; the agent reads
        // any document by id, as it does the chips it writes itself.
        EntityType::Document => "md",
        EntityType::CalendarEvent => "calendar",
        EntityType::Initiative => "initiative",
        // `project` is a Drive folder.
        EntityType::Project => "project",
        EntityType::Chat => "chat",
        EntityType::Call => "call",
        EntityType::ScheduledAction => "routine",
        EntityType::CrmCompany => "company",
        EntityType::CrmContact => "contact",
        EntityType::CrmPipeline => "pipeline",
        EntityType::Database => "database",
        EntityType::Form => "form",
        EntityType::Skill => "skill",
        EntityType::User
        | EntityType::Team
        | EntityType::ChannelMessage
        | EntityType::ForeignEntity
        | EntityType::StaticFile
        | EntityType::Reminder
        | EntityType::Harness
        | EntityType::AgentSession
        | EntityType::DatabaseRow
        | EntityType::ExternalChat => return None,
    };
    Some(item_mention(id, "", block))
}

#[cfg(test)]
mod test;
