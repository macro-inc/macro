//! Thread-level conditions a search applies the way the Email list does.

use crate::attachments::ThreadAttachmentKind;

/// Thread-level conditions, each meaning what the Email list query's literal
/// of the same name means. `None` and empty fields impose nothing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ThreadStateFilter {
    /// `email_threads.is_read` must equal this.
    pub is_read: Option<bool>,
    /// `email_threads.inbox_visible` must equal this (false is "done").
    pub inbox_visible: Option<bool>,
    /// The thread must carry `has_calendar_attachment`.
    pub calendar_only: bool,
    /// The viewer must hold a live notification on the thread in one of
    /// these `notification_state` values.
    pub notification_states: Vec<String>,
    /// The thread must hold a sent message that is present and out of the
    /// trash, which is what `latest_outbound_message_ts` records and what the
    /// Sent view lists.
    pub sent: bool,
    /// The thread must hold a draft that is present and out of the trash, as
    /// the Drafts view lists.
    pub has_draft: bool,
    /// Some message of the thread must carry an attachment of one of these
    /// kinds. The Email view's attachment filters read every attachment of
    /// the thread, so neither presence nor trash is checked.
    pub attachment_kinds: Vec<ThreadAttachmentKind>,
}
