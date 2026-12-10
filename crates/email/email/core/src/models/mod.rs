pub mod attachment;
pub mod calendar_invitation;
pub mod contact;
pub mod draft;
pub mod draft_attachment_manifest;
pub mod email_filter;
pub mod error;
pub mod label;
pub mod link;
pub mod mail_projection;
pub mod mailbox_action;
pub mod mailbox_operation;
pub mod message;
pub mod parsed_message;
pub mod preview;
pub mod sender_name;
pub mod sender_policy;
pub mod thread;

#[cfg(test)]
mod tests;

pub use attachment::{
    Attachment, AttachmentDraft, AttachmentForwarded, MAX_DRAFT_ATTACHMENTS_BYTES,
    MessageAttachment, SourcedAttachment,
};
pub use contact::{
    Contact, ContactInfo, DEFAULT_EMAIL_RECIPIENT_SCORE_LIMIT,
    EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET, EmailRecipientScore,
    MAX_EMAIL_RECIPIENT_SCORE_INBOXES, MAX_EMAIL_RECIPIENT_SCORE_LIMIT, RawEmailRecipientScore,
    RecipientType,
};
pub use draft::{
    CreateDraftInput, CreatedDraft, DeletedUserDraft, DraftDeletion, MessageTimestamps,
    ParsedAddresses, ResolvedDraftInput, SavedUserDraft, SettledDraftIds, SimpleMessageInfo,
    UpsertedContacts, UpsertedRecipient,
};
pub use email_filter::{EmailFilter, EmailFilterWrite, UpsertEmailFilterInput};
pub use error::EmailErr;
pub use label::{
    Label, LabelListVisibility, LabelType, LinkLabel, MAX_BULK_ARCHIVE_THREADS, MessageLabel,
    MessageListVisibility, SetThreadsArchivedResult, StagedGmailLabelWrite, StagedLabelChange,
    UpdateThreadLabelsResult,
};
pub use link::{
    EmailBackfillStatus, EmailInboxDetails, EmailSyncStatus, Link, ResolvedSendingInbox,
    SendingInboxRequest, UserEmailAliasSignature, UserEmailLink, UserEmailLinkSettings,
    UserProvider,
};
pub use mail_projection::{
    EmailDraftAggregate, EmailDraftEntry, EmailPreview, EmailThreadDraftState,
    EmailThreadMailCacheFacts, EmailThreadMailPreviews, EmailThreadMailProjection,
};
pub use message::{Message, MessageRow, ScheduledSend, ScheduledSendStatus, SimpleMessage};
pub use parsed_message::{ParsedLabel, ParsedMessage, ParsedThread};
pub use preview::{
    EmailThreadPreview, EnrichedEmailThreadPreview, GetEmailsRequest, MAX_PREVIEW_PAGE,
    PreviewCursorPage, PreviewCursorQuery, PreviewView, PreviewViewStandardLabel,
};
pub use sender_name::{SenderDisplayName, SenderNameChange};
pub use sender_policy::SenderPolicy;
pub use thread::{EmailThreadMetadata, Thread, ThreadRow};
