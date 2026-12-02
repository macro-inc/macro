//! Parent-independent parsing of message mention identities.

use super::events::MessagePostedMetadata;
use super::models::SimpleMention;
use bot_id::{BotId, BotIdStr};
use std::collections::HashSet;

#[cfg(test)]
mod test;

/// Entity type used by message mentions that target a bot.
pub const BOT_MENTION_ENTITY_TYPE: &str = "bot";

/// Collect the bot ids mentioned in a message.
///
/// Bot mentions normally arrive tagged `bot`, but Macro AI is surfaced through
/// the user-mention UI, so a `user` mention whose id is exactly the Macro AI
/// bot is recognized as a bot mention too.
///
/// Ids must be in the canonical `bot|<uuid>` principal form; bare UUIDs are
/// rejected (historical bare-UUID content is normalized by migration).
///
/// Shared by message consumers that resolve agent mentions.
pub fn bot_mention_ids(mentions: &[SimpleMention]) -> Vec<BotId> {
    let mut seen = HashSet::new();
    mentions
        .iter()
        .filter_map(|mention| match mention.entity_type.as_str() {
            BOT_MENTION_ENTITY_TYPE => BotIdStr::parse_from_str(&mention.entity_id)
                .ok()
                .map(|id| id.bot_id()),
            "user" => BotIdStr::parse_from_str(&mention.entity_id)
                .ok()
                .map(|id| id.bot_id())
                .filter(|id| *id == bot_id::MACRO_AI_BOT_ID),
            _ => None,
        })
        .filter(|id| seen.insert(*id))
        .collect()
}

/// Whether a post's plain-text `@handle`s are read.
///
/// A direct post is read: a person's, or one a bot made for a person
/// (a routine, a code-mode program, an MCP client). An agent session's
/// finished reply is not, so an agent that tells someone to "mention
/// @build" starts nothing; it reaches another agent only through a chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextHandles {
    /// Read the post's typed handles.
    Read,
    /// Count only its chips.
    Skip,
}

/// First-party bots a post names by a plain-text `@handle`
/// ([`bot_id::system_bot_by_text_handle`]), so `@build`, or the former
/// `@cursor`, typed without picking the mention chip reaches Grok Build.
///
/// Empty for [`TextHandles::Skip`] and for a post nobody invoked (an
/// unattributed bot post). Never the sending bot itself.
pub fn text_mentioned_bot_ids(
    posted: &MessagePostedMetadata,
    text_handles: TextHandles,
) -> Vec<BotId> {
    if text_handles == TextHandles::Skip || posted.invoking_user().is_none() {
        return Vec::new();
    }

    let sender = posted.sender.as_bot().map(|bot| bot.bot_id());
    let mut seen = HashSet::new();
    mention_utils::text_handles::plain_text_handles(&posted.content)
        .into_iter()
        .filter_map(|handle| bot_id::system_bot_by_text_handle(&handle))
        .map(|bot| bot.id)
        .filter(|id| Some(*id) != sender && seen.insert(*id))
        .collect()
}

/// Every bot a post reaches: its chips, then the bots it names as text
/// ([`text_mentioned_bot_ids`]).
pub fn mentioned_bot_ids(posted: &MessagePostedMetadata, text_handles: TextHandles) -> Vec<BotId> {
    let mut seen = HashSet::new();
    bot_mention_ids(&posted.mentions)
        .into_iter()
        .chain(text_mentioned_bot_ids(posted, text_handles))
        .filter(|id| seen.insert(*id))
        .collect()
}

/// Parsed message reference vocabulary; recognizing a kind never grants access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageReferenceKind {
    /// A human principal, or the special Macro AI user mention.
    User,
    /// A canonical bot principal.
    Bot,
    /// A document.
    Document,
    /// A form; access to the form does not grant access to its response table.
    Form,
    /// A channel.
    Channel,
    /// An email thread (editors serialize this as `thread`).
    EmailThread,
    /// A call.
    Call,
    /// A calendar event.
    CalendarEvent,
    /// An AI chat.
    Chat,
    /// An AI coding agent session.
    AgentSession,
    /// A project.
    Project,
    /// Static image attachment.
    StaticImage,
    /// Static video attachment.
    StaticVideo,
    /// Static audio attachment: a recorded voice memo.
    StaticAudio,
    /// Authored channel group; recipients are resolved separately.
    Group,
    /// A CRM company.
    CrmCompany,
    /// A CRM contact.
    CrmContact,
    /// An automation reference; recognized separately from message authorization support.
    Automation,
    /// An external chat added to Macro.
    ExternalChat,
}
impl MessageReferenceKind {
    /// Normalize reference aliases from editors and Markdown extractors.
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "user" => Self::User,
            "bot" => Self::Bot,
            "document" => Self::Document,
            "form" => Self::Form,
            "channel" => Self::Channel,
            "thread" | "email_thread" | "email" => Self::EmailThread,
            "call" => Self::Call,
            "calendar_event" => Self::CalendarEvent,
            "chat" => Self::Chat,
            "agent_session" => Self::AgentSession,
            "project" => Self::Project,
            "static/image" => Self::StaticImage,
            "static/video" => Self::StaticVideo,
            "static/audio" => Self::StaticAudio,
            "group" => Self::Group,
            "crm_company" => Self::CrmCompany,
            "crm_contact" => Self::CrmContact,
            "automation" => Self::Automation,
            "external_chat" => Self::ExternalChat,
            _ => return None,
        })
    }
}
