//! Reference sharing policy, independent of persistence and transport.

use super::models::ReferencedShareItemType;
use entity_access::domain::models::AccessLevel;
use model_file_type::FileType;

/// Only owners may share session references, and automatic sharing grants view
/// access. Sending a reference never grants control of an agent session, and a
/// direct agent conversation's sessions, private to their owner, are never
/// shared this way: the share adapter skips them before asking.
///
/// A calendar event is shareable only by someone holding it on their own
/// calendar: its owner or a linked account. A member who sees the event only
/// through an earlier channel share holds view access and cannot pass it on.
///
/// A PDF grants comment access so channel members can annotate it, capped at
/// the sharer's own access. `file_type` is the referenced document's file type.
///
/// Posting a form lets the channel respond to it: anyone who can see the form
/// grants View, whatever their own level. Edit is never granted by posting.
///
/// An external chat is shared read-only by its owner's mention; someone it was
/// only shared with cannot pass it on.
#[cfg_attr(
    not(feature = "outbound"),
    allow(dead_code, reason = "only the outbound share adapter grants access")
)]
pub(crate) fn grant_level(
    item_type: ReferencedShareItemType,
    file_type: Option<FileType>,
    access: Option<AccessLevel>,
) -> Option<AccessLevel> {
    match (item_type, access) {
        (
            ReferencedShareItemType::AgentSession | ReferencedShareItemType::ExternalChat,
            Some(AccessLevel::Owner),
        ) => Some(AccessLevel::View),
        (ReferencedShareItemType::CalendarEvent, Some(level)) if level >= AccessLevel::Edit => {
            Some(AccessLevel::View)
        }
        (ReferencedShareItemType::Form, Some(_)) => Some(AccessLevel::View),
        (
            ReferencedShareItemType::AgentSession
            | ReferencedShareItemType::CalendarEvent
            | ReferencedShareItemType::ExternalChat,
            _,
        )
        | (_, None) => None,
        (ReferencedShareItemType::Document, Some(level)) if file_type == Some(FileType::Pdf) => {
            Some(level.min(AccessLevel::Comment))
        }
        (_, Some(_)) => Some(AccessLevel::View),
    }
}

/// Whether linking an item in a posted or edited channel message shares it
/// with the channel. An email thread never is: posting one, as a card,
/// mention, or attachment, leaves the channel without access. Sharing a thread
/// stays an explicit act (`POST /channels/{channel_id}/shares`).
pub(crate) fn shared_by_posting(item_type: ReferencedShareItemType) -> bool {
    match item_type {
        ReferencedShareItemType::EmailThread => false,
        ReferencedShareItemType::AgentSession
        | ReferencedShareItemType::Database
        | ReferencedShareItemType::Document
        | ReferencedShareItemType::Chat
        | ReferencedShareItemType::Project
        | ReferencedShareItemType::Call
        | ReferencedShareItemType::CalendarEvent
        | ReferencedShareItemType::Form
        | ReferencedShareItemType::ExternalChat => true,
    }
}

#[cfg(test)]
mod test;
