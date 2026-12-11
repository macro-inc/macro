//! User intent and frozen targets, independent from provider label syntax.

use super::label::system_labels;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

/// Maximum frozen targets per command once action chunking is enabled.
/// Legacy writers and queues may still contain wider commands.
pub const MAX_MAILBOX_COMMAND_TARGETS: usize = 64;

/// Backend rollout key; missing or unreadable evaluations keep chunking off.
pub const MAILBOX_ACTION_CHUNKS_FLAG: feature_flags_core::Flag =
    feature_flags_core::flags::ENABLE_MAILBOX_ACTION_CHUNKS;
/// Shared service identity used by flag-aware organization-action writers.
pub const MAILBOX_ACTION_FLAGS_CONTEXT: &str = "email-mailbox-actions";

/// A composition-owned rollout snapshot, read once before an action is queued.
/// This changes persistence shape, never authorization.
#[derive(Clone, Default)]
pub struct MailboxActionChunking(Arc<AtomicBool>);

impl MailboxActionChunking {
    /// Whether new organization actions may use grouped, bounded commands.
    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Apply a successful or fail-closed flag read and return the prior value.
    pub fn set(&self, enabled: bool) -> bool {
        self.0.swap(enabled, Ordering::Relaxed)
    }
}

/// Desired organization state. Categories never stand in for folders or flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MailboxAction {
    /// Mark correspondence read or unread.
    Read(bool),
    /// Set the follow-up star.
    Flagged(bool),
    /// Archive inbox messages, or restore received correspondence to the inbox.
    Archived(bool),
    /// Move to recoverable trash, or restore correspondence to Inbox (drafts to Drafts).
    Trashed(bool),
    /// Move to junk, or restore to the inbox.
    Junk(bool),
    /// Add/remove a category while preserving other provider assignments.
    Category { name: String, present: bool },
}

/// Durable outcome of an accepted organization action.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct MailboxOperation {
    pub id: Uuid,
    pub action: MailboxAction,
    pub state: MailboxOperationState,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MailboxOperationState {
    Pending,
    Applied,
    Failed,
    Cancelled,
}

/// Snapshot used to choose targets before a command is persisted.
#[derive(Debug, Clone)]
pub struct MailboxActionMessage {
    pub id: Uuid,
    pub provider_id: Option<String>,
    /// Not yet sent: a draft, or a send still waiting on delivery.
    pub is_draft: bool,
    pub is_sent: bool,
    /// Sent mail addressed to its own sender, which counts toward the inbox
    /// like received mail.
    pub sent_to_self: bool,
    pub is_read: bool,
    pub in_inbox: bool,
    pub in_trash: bool,
    pub in_junk: bool,
    pub is_present: bool,
}

/// Pending state overlays observed provider facts until a command is confirmed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PendingMailboxState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_read: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_flagged: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_inbox: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_trash: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_junk: Option<bool>,
}

/// A stable Macro message and its provider identity at command acceptance.
#[derive(Debug, Clone)]
pub struct MailboxActionTarget {
    pub message_id: Uuid,
    pub provider_id: Option<String>,
    pub pending: PendingMailboxState,
}

impl MailboxAction {
    /// Freeze eligibility now: later arrivals in the conversation are unaffected.
    pub fn targets(&self, messages: &[MailboxActionMessage]) -> Vec<MailboxActionTarget> {
        messages
            .iter()
            .filter(|m| m.is_present)
            .filter_map(|m| {
                let mut pending = PendingMailboxState::default();
                match self {
                    Self::Read(value) if m.is_read != *value => pending.is_read = Some(*value),
                    Self::Read(_) => return None,
                    Self::Flagged(value) => pending.is_flagged = Some(*value),
                    Self::Archived(true) if m.in_inbox => pending.in_inbox = Some(false),
                    Self::Archived(false) if !m.is_draft && !m.in_trash && !m.in_junk => {
                        pending.in_inbox = Some(true)
                    }
                    Self::Archived(_) => return None,
                    Self::Trashed(value) if m.in_trash != *value => {
                        pending.in_trash = Some(*value);
                        pending.in_junk = Some(false);
                        pending.in_inbox = Some(!value && !m.is_draft);
                    }
                    Self::Junk(value) if m.in_junk != *value && (!m.is_draft || !value) => {
                        pending.in_junk = Some(*value);
                        pending.in_trash = Some(false);
                        pending.in_inbox = Some(!value && !m.is_draft);
                    }
                    Self::Trashed(_) | Self::Junk(_) => return None,
                    Self::Category { .. } => (),
                }
                Some(MailboxActionTarget {
                    message_id: m.id,
                    provider_id: m.provider_id.clone(),
                    pending,
                })
            })
            .collect()
    }
}

/// Trash or Report spam on a Gmail thread, or its undoing. Gmail has no
/// folders: the thread is filed under the folder's label, and it leaves or
/// rejoins the inbox through its own INBOX write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GmailFolderMove {
    Trash(bool),
    Spam(bool),
}

/// One label write of a [`GmailFolderMove`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GmailLabelWrite {
    pub provider_label_id: &'static str,
    pub add: bool,
}

impl GmailFolderMove {
    /// The folder's label: TRASH or SPAM.
    pub fn folder_label(self) -> &'static str {
        match self {
            Self::Trash(_) => system_labels::TRASH,
            Self::Spam(_) => system_labels::SPAM,
        }
    }

    /// The label writes that make the move, in order, decided from the
    /// thread's messages as read in the transaction that stages them. The one
    /// that keeps the thread where the user can try again goes last: moving in
    /// files the thread under the folder before it leaves the inbox, moving
    /// out puts it in the inbox before it leaves the folder.
    pub fn label_writes(self, messages: &[MailboxActionMessage]) -> Vec<GmailLabelWrite> {
        let (into, in_folder): (bool, fn(&MailboxActionMessage) -> bool) = match self {
            Self::Trash(into) => (into, |m| m.in_trash),
            Self::Spam(into) => (into, |m| m.in_junk),
        };
        let folder = GmailLabelWrite {
            provider_label_id: self.folder_label(),
            add: into,
        };
        let inbox = |add| GmailLabelWrite {
            provider_label_id: system_labels::INBOX,
            add,
        };
        let mut present = messages.iter().filter(|m| m.is_present);
        if into {
            let leaves_inbox = present.any(|m| m.in_inbox);
            return std::iter::once(folder)
                .chain(leaves_inbox.then(|| inbox(false)))
                .collect();
        }
        // Only mail that was in the folder and counts toward the inbox goes
        // back to it, received mail or mail the user sent to themselves, and
        // then the whole thread does, as Gmail's own Not spam and Restore move
        // the conversation: undoing a move the thread never made leaves an
        // archived thread archived, and the user's own sent mail to others in
        // the folder only leaves it.
        let back_to_inbox =
            present.any(|m| in_folder(m) && !m.is_draft && (!m.is_sent || m.sent_to_self));
        back_to_inbox
            .then(|| inbox(true))
            .into_iter()
            .chain(std::iter::once(folder))
            .collect()
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn archive_scope_preserves_sent_and_custom_folder_messages() {
        let inbox = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("inbox".into()),
            is_draft: false,
            is_sent: false,
            sent_to_self: false,
            is_read: false,
            in_inbox: true,
            in_trash: false,
            in_junk: false,
            is_present: true,
        };
        let sent = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("sent".into()),
            is_sent: true,
            in_inbox: false,
            ..inbox.clone()
        };
        let custom = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("custom".into()),
            in_inbox: false,
            ..inbox.clone()
        };
        let targets = MailboxAction::Archived(true).targets(&[inbox.clone(), sent, custom]);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].message_id, inbox.id);
        assert_eq!(targets[0].pending.in_inbox, Some(false));
    }

    #[test]
    fn gmail_folder_moves_send_the_inbox_write_only_where_the_thread_moves() {
        use system_labels::{INBOX, SPAM, TRASH};
        let write = |provider_label_id, add| GmailLabelWrite {
            provider_label_id,
            add,
        };
        let inbox = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("inbox".into()),
            is_draft: false,
            is_sent: false,
            sent_to_self: false,
            is_read: true,
            in_inbox: true,
            in_trash: false,
            in_junk: false,
            is_present: true,
        };
        let archived = MailboxActionMessage {
            in_inbox: false,
            ..inbox.clone()
        };
        let trashed = MailboxActionMessage {
            in_trash: true,
            ..archived.clone()
        };
        let sent = MailboxActionMessage {
            is_sent: true,
            ..trashed.clone()
        };

        assert_eq!(
            GmailFolderMove::Trash(true).label_writes(&[inbox]),
            [write(TRASH, true), write(INBOX, false)]
        );
        assert_eq!(
            GmailFolderMove::Spam(true).label_writes(&[archived]),
            [write(SPAM, true)]
        );
        assert_eq!(
            GmailFolderMove::Trash(false).label_writes(std::slice::from_ref(&trashed)),
            [write(INBOX, true), write(TRASH, false)]
        );
        assert_eq!(
            GmailFolderMove::Trash(false).label_writes(&[sent]),
            [write(TRASH, false)]
        );
        assert_eq!(
            GmailFolderMove::Spam(false).label_writes(&[trashed]),
            [write(SPAM, false)]
        );
    }

    #[test]
    fn gmail_folder_restores_bring_mail_sent_to_yourself_back_to_the_inbox() {
        use system_labels::{INBOX, SPAM, TRASH};
        let write = |provider_label_id, add| GmailLabelWrite {
            provider_label_id,
            add,
        };
        let to_others = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("to-others".into()),
            is_draft: false,
            is_sent: true,
            sent_to_self: false,
            is_read: true,
            in_inbox: false,
            in_trash: true,
            in_junk: false,
            is_present: true,
        };
        let to_self = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("to-self".into()),
            sent_to_self: true,
            ..to_others.clone()
        };
        let spam = |message: &MailboxActionMessage| MailboxActionMessage {
            in_trash: false,
            in_junk: true,
            ..message.clone()
        };
        let draft_to_self = MailboxActionMessage {
            is_draft: true,
            ..to_self.clone()
        };

        assert_eq!(
            GmailFolderMove::Trash(false).label_writes(std::slice::from_ref(&to_self)),
            [write(INBOX, true), write(TRASH, false)]
        );
        assert_eq!(
            GmailFolderMove::Spam(false).label_writes(&[spam(&to_self)]),
            [write(INBOX, true), write(SPAM, false)]
        );
        // A thread mixing both moves back whole, as at Gmail; the mail sent
        // to yourself keeps it in the inbox.
        assert_eq!(
            GmailFolderMove::Trash(false).label_writes(&[to_others.clone(), to_self.clone()]),
            [write(INBOX, true), write(TRASH, false)]
        );
        assert_eq!(
            GmailFolderMove::Spam(false).label_writes(&[spam(&to_others), spam(&to_self)]),
            [write(INBOX, true), write(SPAM, false)]
        );
        assert_eq!(
            GmailFolderMove::Trash(false).label_writes(&[to_others, draft_to_self]),
            [write(TRASH, false)]
        );
        // Mail sent to yourself that was never in the folder stays archived.
        assert_eq!(
            GmailFolderMove::Spam(false).label_writes(&[to_self]),
            [write(SPAM, false)]
        );
    }

    #[test]
    fn category_named_trash_changes_no_folder_state() {
        let message = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("opaque".into()),
            is_draft: false,
            is_sent: false,
            sent_to_self: false,
            is_read: false,
            in_inbox: true,
            in_trash: false,
            in_junk: false,
            is_present: true,
        };
        let targets = MailboxAction::Category {
            name: "TRASH".into(),
            present: true,
        }
        .targets(&[message]);
        assert_eq!(targets[0].pending.in_trash, None);
        assert_eq!(targets[0].pending.in_inbox, None);
    }

    #[test]
    fn read_state_targets_only_messages_that_change() {
        let unread = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("unread".into()),
            is_draft: false,
            is_sent: false,
            sent_to_self: false,
            is_read: false,
            in_inbox: true,
            in_trash: false,
            in_junk: false,
            is_present: true,
        };
        let read = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("read".into()),
            is_read: true,
            ..unread.clone()
        };
        let draft = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: None,
            is_draft: true,
            ..read.clone()
        };
        let messages = [unread.clone(), read.clone(), draft];
        let targets = MailboxAction::Read(true).targets(&messages);
        assert_eq!(
            targets.iter().map(|t| t.message_id).collect::<Vec<_>>(),
            vec![unread.id]
        );
        assert_eq!(targets[0].pending.is_read, Some(true));
        assert!(
            MailboxAction::Read(true)
                .targets(std::slice::from_ref(&read))
                .is_empty(),
            "opening an already-read thread queues no provider work"
        );
        assert_eq!(
            MailboxAction::Read(false).targets(&[unread, read.clone()])[0].message_id,
            read.id
        );
    }
}

#[cfg(test)]
mod restore_test {
    use super::*;
    #[test]
    fn junk_drafts_can_be_restored_but_clean_drafts_cannot_be_marked_junk() {
        let draft = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("junk-draft".into()),
            is_sent: false,
            is_draft: true,
            sent_to_self: false,
            is_read: true,
            in_inbox: false,
            in_trash: false,
            in_junk: true,
            is_present: true,
        };
        let targets = MailboxAction::Junk(false).targets(std::slice::from_ref(&draft));
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].pending.in_junk, Some(false));
        assert_eq!(targets[0].pending.in_inbox, Some(false));
        assert!(
            MailboxAction::Junk(true)
                .targets(&[MailboxActionMessage {
                    in_junk: false,
                    ..draft
                }])
                .is_empty()
        );
    }

    #[test]
    fn explicit_restore_targets_sent_correspondence_without_erasing_its_provenance() {
        let sent = MailboxActionMessage {
            id: Uuid::now_v7(),
            provider_id: Some("sent-to-self".into()),
            is_sent: true,
            is_draft: false,
            sent_to_self: true,
            is_read: true,
            in_inbox: false,
            in_trash: true,
            in_junk: false,
            is_present: true,
        };
        let targets = MailboxAction::Trashed(false).targets(std::slice::from_ref(&sent));
        assert_eq!(targets[0].pending.in_inbox, Some(true));
        assert_eq!(targets[0].pending.in_trash, Some(false));
        let archived = MailboxActionMessage {
            in_trash: false,
            ..sent
        };
        assert_eq!(
            MailboxAction::Archived(false).targets(&[archived])[0]
                .pending
                .in_inbox,
            Some(true)
        );
    }
}
