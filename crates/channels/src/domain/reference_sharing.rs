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
/// An artifact grants the poster's own level up to Comment, which an artifact
/// shows as "Can use": someone who can only view passes on view, and nobody
/// passes on Edit (changing its code) by posting. An artifact that shares data
/// through a live shared read will be passed on only by its owner's post; that
/// rule needs the shared-read grants and belongs beside this arm when they
/// exist.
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
        (ReferencedShareItemType::Document, Some(level))
            if matches!(file_type, Some(FileType::Pdf | FileType::Artifact)) =>
        {
            Some(level.min(AccessLevel::Comment))
        }
        (_, Some(_)) => Some(AccessLevel::View),
    }
}

#[cfg(test)]
mod test;
