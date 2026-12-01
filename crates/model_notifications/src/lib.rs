use chrono::DateTime;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::report;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hasher};
use utoipa::ToSchema;
mod device;
pub mod digest_state;
mod metadata;
mod unsubscribe;
pub use device::DeviceType;
pub use metadata::{
    AgentProvider, AgentSessionMentionedMetadata, AgentSessionNotificationRef,
    AgentSessionOriginParent, AgentSessionSettledMetadata, AgentSessionWaitingForInputMetadata,
    AgentSignInExpiryMetadata, AgentSignInExpiryStage, AiResponseMetadata,
    CalendarEventJoinRequestMetadata, CalendarEventReminderMetadata, CallStartedMetadata,
    ChannelAccessRequestedMetadata, ChannelInviteMetadata, ChannelMentionMetadata,
    ChannelMessageReactionMetadata, ChannelMessageSendMetadata, ChannelReplyMetadata, ChannelType,
    ColleagueJoinedMacro, CommentedOnDocumentMetadata, CommonChannelMetadata, ComputerSetupAgent,
    ComputerSetupMetadata, ComputerSetupOutcome, CrmDiscussionMetadata, CrmDiscussionReason,
    CrmEmailSharingChangeReason, CrmEmailSharingChangedMetadata, DocumentMentionMetadata,
    EntityAccessGrantedMetadata, EntityAccessRequestedMetadata, ExternalChatMessageMetadata,
    GithubPrCheckRun, GithubPrCheckRunState, GithubPrComment, GithubPrCommentKind,
    GithubPrEventAction, GithubPrEventStatus, GithubPrMention, GithubPrMentionLocation,
    GithubPrNotificationCommon, GithubPrReview, GithubPrReviewState, GithubPrStatusChanged,
    GithubReviewRequested, InboxReauthRequiredMetadata, InitiativeDiscussionMetadata,
    InitiativeDiscussionReason, InviteToTeamMetadata, InviteePlan, ItemSharedMetadata,
    MentionedInDocumentCommentMetadata, NewEmailMetadata, NotificationDocumentSubType,
    NotificationTitle, PasswordAccessRequestedMetadata, PingAgent, PingMessage, PingMetadata,
    ReminderMetadata, RepliedToDocumentCommentThreadMetadata, RequestedAccessLevel,
    RoutineRunFinishedMetadata, RoutineRunOutcome, RuntimeAccessRemovedMetadata, StoppedAgent,
    TaskAssignedMetadata, TeammateRuntimeUpdateFailedMetadata, TeammateRuntimeUpdateFailure,
};
pub use unsubscribe::UserUnsubscribe;
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct ChannelMessageDocumentMetadata(pub DocumentMentionMetadata);

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct NotificationTemporalData {
    pub created_at: Option<DateTime<chrono::Utc>>,
    pub viewed_at: Option<DateTime<chrono::Utc>>,
    pub updated_at: Option<DateTime<chrono::Utc>>,
    pub deleted_at: Option<DateTime<chrono::Utc>>,
}

/// used to build up the data to construct a [HashedCollapseKey]
pub struct NotifCollapseKey(DefaultHasher);

/// contains the string representation of a notification collapse key
/// this is used to uniquely identify notifications delivered to an ios device
#[derive(Debug, Clone)]
pub struct HashedCollapseKey(String);

impl AsRef<str> for HashedCollapseKey {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl HashedCollapseKey {
    pub fn from_hashed(s: String) -> Self {
        Self(s)
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl NotifCollapseKey {
    pub fn new(s: &str) -> Self {
        let mut hasher = DefaultHasher::new();
        hasher.write(s.as_bytes());
        NotifCollapseKey(hasher)
    }

    pub fn append(mut self, s: &str) -> Self {
        self.0.write(s.as_bytes());
        self
    }

    pub fn into_hashed(self) -> HashedCollapseKey {
        let bytes = self.0.finish();
        HashedCollapseKey::from_hashed(format!("{bytes:x}"))
    }
}

#[derive(Debug, Clone)]
pub enum DeviceEndpoint {
    Android(String),
    Ios(String),
}

impl DeviceEndpoint {
    pub fn arn(&self) -> &str {
        match self {
            DeviceEndpoint::Android(a) => a.as_ref(),
            DeviceEndpoint::Ios(i) => i.as_ref(),
        }
    }
}

/// Defines a notification event enum with compile-time safety guarantees.
///
/// The `tag` field in the database row is the `Notification::TYPE_NAME` of the
/// metadata that was stored. When we deserialize that row back into this enum,
/// serde matches the `tag` value against the `snake_case` of the variant name.
/// If those two strings ever diverge, deserialization fails at runtime.
/// This macro prevents that by asserting the invariant at compile time.
///
/// Accepts a standard enum definition and emits it unchanged with an
/// `EVENT_TYPES` list of every variant's `TYPE_NAME`, then generates `const`
/// assertions that verify two properties for every `Variant(MetadataType)`:
///
/// 1. `MetadataType` implements [`Notification`](::notification::domain::models::Notification).
/// 2. `MetadataType::TYPE_NAME` equals the variant name converted to `snake_case`
///    (via [`paste`]), which is also the serde tag produced by `rename_all = "snake_case"`.
///
/// Because the enum and the assertions share the same variant list, adding a new
/// variant without a matching `Notification` impl — or with a mismatched
/// `TYPE_NAME` — is a compile error.
macro_rules! define_notif_event {
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $Name:ident {
            $(
                $(#[$variant_meta:meta])*
                $Variant:ident($(#[$field_meta:meta])* $Ty:ty),
            )+
        }
    ) => {
        $(#[$enum_meta])*
        $vis enum $Name {
            $(
                $(#[$variant_meta])*
                $Variant($(#[$field_meta])* $Ty),
            )+
        }

        impl $Name {
            /// The event type name of every variant, as stored on its notifications.
            pub const EVENT_TYPES: &'static [&'static str] = &[
                $(<$Ty as ::notification::domain::models::Notification>::TYPE_NAME,)+
            ];
        }

        // Compile-time assertions:
        // 1. Every inner type implements Notification.
        // 2. TYPE_NAME matches the snake_case of the variant name.
        paste::paste! {
            const _: () = {
                const fn str_eq(a: &[u8], b: &[u8]) -> bool {
                    if a.len() != b.len() { return false; }
                    let mut i = 0;
                    while i < a.len() {
                        if a[i] != b[i] { return false; }
                        i += 1;
                    }
                    true
                }

                $(
                    const _: () = assert!(
                        str_eq(
                            <$Ty as ::notification::domain::models::Notification>::TYPE_NAME.as_bytes(),
                            stringify!([< $Variant:snake >]).as_bytes(),
                        ),
                        concat!(
                            stringify!($Name), "::", stringify!($Variant),
                            " snake_case does not match Notification::TYPE_NAME for ", stringify!($Ty),
                        ),
                    );
                )+
            };
        }
    };
}

define_notif_event!(
    /// Mirrors [`model_notifications::NotificationEvent`] but uses `tag` / `content`
    /// as the serde adjacently-tagged field names so it can be deserialized from the
    /// shape produced by [`UserNotificationRow::into_tagged`] +
    /// [`UserNotificationRow::into_json`].
    ///
    /// Only includes variants whose metadata types implement the `Notification` trait.
    #[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
    #[serde(tag = "tag", content = "content", rename_all = "snake_case")]
    pub enum NotifEvent {
        /// Someone mentioned you in a channel.
        ChannelMention(ChannelMentionMetadata),

        /// Someone mentioned a document in a channel.
        DocumentMention(DocumentMentionMetadata),

        /// User was mentioned in a comment in a document
        MentionedInDocumentComment(MentionedInDocumentCommentMetadata),

        /// Someone replied to a document comment thread the user participated in.
        RepliedToDocumentCommentThread(RepliedToDocumentCommentThreadMetadata),

        /// Someone commented on a document the user owns.
        CommentedOnDocument(CommentedOnDocumentMetadata),

        /// Someone requested more access to a shared entity.
        EntityAccessRequested(EntityAccessRequestedMetadata),
        /// An owner granted requested access.
        EntityAccessGranted(EntityAccessGrantedMetadata),

        /// Someone commented, replied, or mentioned the recipient on a project.
        InitiativeDiscussion(InitiativeDiscussionMetadata),

        /// Someone commented, replied, or mentioned the recipient on a CRM company or contact.
        CrmDiscussion(CrmDiscussionMetadata),

        /// The user was invited to a channel.
        ChannelInvite(ChannelInviteMetadata),

        /// A user sent a message in a channel.
        ChannelMessageSend(ChannelMessageSendMetadata),

        /// Someone replied to a thread in a channel that the user is part of.
        ChannelMessageReply(ChannelReplyMetadata),

        /// A call has started in a channel the user is a member of.
        ///
        /// The `call-started` alias keeps rows persisted before the type name
        /// was normalized to snake_case (`call_started`) deserializable.
        #[serde(alias = "call-started")]
        CallStarted(CallStartedMetadata),

        /// A new email has been sent to the user.
        NewEmail(NewEmailMetadata),

        /// A linked inbox's grant died and must be reconnected.
        InboxReauthRequired(InboxReauthRequiredMetadata),

        /// A teammate's action changed the user's CRM email sharing rules.
        CrmEmailSharingChanged(CrmEmailSharingChangedMetadata),

        /// A user was invited to a team.
        InviteToTeam(InviteToTeamMetadata),

        /// A user was assigned to a task.
        TaskAssigned(TaskAssignedMetadata),

        /// A reminder the user set for themselves came due.
        Reminder(ReminderMetadata),

        /// A live message in a shared external chat.
        ExternalChatMessage(ExternalChatMessageMetadata),

        /// A calendar event alarm came due.
        CalendarEventReminder(CalendarEventReminderMetadata),

        /// An AI assistant responded to a chat.
        AiResponse(AiResponseMetadata),

        /// A GitHub pull request changed lifecycle state.
        ///
        /// The `github_pr_event` alias keeps rows and queue messages persisted
        /// before the rename deserializable.
        #[serde(alias = "github_pr_event")]
        GithubPrStatusChanged(GithubPrStatusChanged),

        /// A GitHub pull request check run completed.
        GithubPrCheckRun(GithubPrCheckRun),

        /// The user's review was requested on a GitHub pull request.
        GithubReviewRequested(GithubReviewRequested),

        /// A GitHub pull request was commented on.
        GithubPrComment(GithubPrComment),

        /// The user was mentioned on a GitHub pull request.
        GithubPrMention(GithubPrMention),

        /// A review was submitted on the user's GitHub pull request.
        GithubPrReview(GithubPrReview),

        /// An agent finished a turn with nothing queued behind it.
        AgentSessionSettled(AgentSessionSettledMetadata),

        /// An agent is blocked on a question for the session's owner.
        AgentSessionWaitingForInput(AgentSessionWaitingForInputMetadata),

        /// The user was named in a prompt to an agent session.
        AgentSessionMentioned(AgentSessionMentionedMetadata),

        /// Someone reacted to one of the user's channel messages.
        ChannelMessageReaction(ChannelMessageReactionMetadata),

        /// A channel member asked to be added as a guest of an event the
        /// user shared with the channel.
        CalendarEventJoinRequest(CalendarEventJoinRequestMetadata),

        /// Someone asked to join a channel the user participates in.
        ChannelAccessRequested(ChannelAccessRequestedMetadata),
        /// An agent asked for access to a vault item the user manages.
        PasswordAccessRequested(PasswordAccessRequestedMetadata),
        /// One of the user's routines finished a run, successfully or not.
        RoutineRunFinished(RoutineRunFinishedMetadata),

        /// An agent's sign-in on one of the team's Macro computers is about
        /// to expire, expired, or was rejected.
        AgentSignInExpiry(AgentSignInExpiryMetadata),
        /// A Macro computer the user bought finished first-time setup, or
        /// could not be set up.
        ComputerSetup(ComputerSetupMetadata),

        /// Someone, usually agent code through the SDK, sent the user a
        /// notification they wrote.
        Ping(PingMetadata),
        /// A runtime's owner removed the user's access to it, and agents of
        /// theirs living there stopped.
        RuntimeAccessRemoved(RuntimeAccessRemovedMetadata),
        /// A release rollout could not update an agent teammate the user
        /// invited: the update rolled back, failed to roll back, or is held.
        TeammateRuntimeUpdateFailed(TeammateRuntimeUpdateFailedMetadata),
    }
);

impl NotificationTitle for NotifEvent {
    fn format_title(
        &self,
        sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        match self {
            NotifEvent::ChannelMention(channel_mention_metadata) => {
                channel_mention_metadata.format_title(sender_id)
            }
            NotifEvent::DocumentMention(document_mention_metadata) => {
                document_mention_metadata.format_title(sender_id)
            }
            NotifEvent::MentionedInDocumentComment(mentioned_in_document_comment_metadata) => {
                mentioned_in_document_comment_metadata.format_title(sender_id)
            }
            NotifEvent::RepliedToDocumentCommentThread(m) => m.format_title(sender_id),
            NotifEvent::CommentedOnDocument(m) => m.format_title(sender_id),
            NotifEvent::EntityAccessRequested(m) => m.format_title(sender_id),
            NotifEvent::EntityAccessGranted(m) => m.format_title(sender_id),
            NotifEvent::InitiativeDiscussion(m) => m.format_title(sender_id),
            NotifEvent::CrmDiscussion(m) => m.format_title(sender_id),
            NotifEvent::ChannelInvite(m) => m.format_title(sender_id),
            NotifEvent::ChannelAccessRequested(m) => m.format_title(sender_id),
            NotifEvent::ChannelMessageSend(channel_message_send_metadata) => {
                channel_message_send_metadata.format_title(sender_id)
            }
            NotifEvent::ChannelMessageReaction(m) => m.format_title(sender_id),
            NotifEvent::CalendarEventJoinRequest(m) => m.format_title(sender_id),
            NotifEvent::PasswordAccessRequested(m) => m.format_title(sender_id),
            NotifEvent::ChannelMessageReply(channel_reply_metadata) => {
                channel_reply_metadata.format_title(sender_id)
            }
            NotifEvent::CallStarted(call_started_metadata) => {
                call_started_metadata.format_title(sender_id)
            }
            NotifEvent::NewEmail(new_email_metadata) => new_email_metadata.format_title(sender_id),
            NotifEvent::InboxReauthRequired(m) => m.format_title(sender_id),
            NotifEvent::CrmEmailSharingChanged(m) => m.format_title(sender_id),
            NotifEvent::InviteToTeam(_) => Err(report!("not implemented")),
            NotifEvent::TaskAssigned(task_assigned_metadata) => {
                task_assigned_metadata.format_title(sender_id)
            }
            NotifEvent::Reminder(reminder_metadata) => reminder_metadata.format_title(sender_id),
            NotifEvent::ExternalChatMessage(metadata) => metadata.format_title(sender_id),
            NotifEvent::CalendarEventReminder(calendar_event_reminder_metadata) => {
                calendar_event_reminder_metadata.format_title(sender_id)
            }
            NotifEvent::AiResponse(ai_response_metadata) => {
                ai_response_metadata.format_title(sender_id)
            }
            NotifEvent::GithubPrStatusChanged(github_pr_status_changed) => {
                github_pr_status_changed.format_title(sender_id)
            }
            NotifEvent::GithubPrCheckRun(github_pr_check_run) => {
                github_pr_check_run.format_title(sender_id)
            }
            NotifEvent::GithubReviewRequested(github_review_requested) => {
                github_review_requested.format_title(sender_id)
            }
            NotifEvent::GithubPrComment(github_pr_comment) => {
                github_pr_comment.format_title(sender_id)
            }
            NotifEvent::GithubPrMention(github_pr_mention) => {
                github_pr_mention.format_title(sender_id)
            }
            NotifEvent::GithubPrReview(github_pr_review) => {
                github_pr_review.format_title(sender_id)
            }
            NotifEvent::AgentSessionSettled(m) => m.format_title(sender_id),
            NotifEvent::RoutineRunFinished(m) => m.format_title(sender_id),
            NotifEvent::AgentSignInExpiry(m) => m.format_title(sender_id),
            NotifEvent::ComputerSetup(m) => m.format_title(sender_id),
            NotifEvent::Ping(m) => m.format_title(sender_id),
            NotifEvent::RuntimeAccessRemoved(m) => m.format_title(sender_id),
            NotifEvent::TeammateRuntimeUpdateFailed(m) => m.format_title(sender_id),
            NotifEvent::AgentSessionWaitingForInput(m) => m.format_title(sender_id),
            NotifEvent::AgentSessionMentioned(m) => m.format_title(sender_id),
        }
    }

    fn format_body(
        &self,
        sender_id: Option<MacroUserIdStr<'_>>,
    ) -> Result<String, rootcause::Report> {
        match self {
            NotifEvent::ChannelMention(channel_mention_metadata) => {
                channel_mention_metadata.format_body(sender_id)
            }
            NotifEvent::DocumentMention(document_mention_metadata) => {
                document_mention_metadata.format_body(sender_id)
            }
            NotifEvent::MentionedInDocumentComment(mentioned_in_document_comment_metadata) => {
                mentioned_in_document_comment_metadata.format_body(sender_id)
            }
            NotifEvent::RepliedToDocumentCommentThread(m) => m.format_body(sender_id),
            NotifEvent::CommentedOnDocument(m) => m.format_body(sender_id),
            NotifEvent::EntityAccessRequested(m) => m.format_body(sender_id),
            NotifEvent::EntityAccessGranted(m) => m.format_body(sender_id),
            NotifEvent::InitiativeDiscussion(m) => m.format_body(sender_id),
            NotifEvent::CrmDiscussion(m) => m.format_body(sender_id),
            NotifEvent::ChannelInvite(m) => m.format_body(sender_id),
            NotifEvent::ChannelAccessRequested(m) => m.format_body(sender_id),
            NotifEvent::ChannelMessageSend(channel_message_send_metadata) => {
                channel_message_send_metadata.format_body(sender_id)
            }
            NotifEvent::ChannelMessageReaction(m) => m.format_body(sender_id),
            NotifEvent::CalendarEventJoinRequest(m) => m.format_body(sender_id),
            NotifEvent::PasswordAccessRequested(m) => m.format_body(sender_id),
            NotifEvent::ChannelMessageReply(channel_reply_metadata) => {
                channel_reply_metadata.format_body(sender_id)
            }
            NotifEvent::CallStarted(call_started_metadata) => {
                call_started_metadata.format_body(sender_id)
            }
            NotifEvent::NewEmail(new_email_metadata) => new_email_metadata.format_body(sender_id),
            NotifEvent::InboxReauthRequired(m) => m.format_body(sender_id),
            NotifEvent::CrmEmailSharingChanged(m) => m.format_body(sender_id),
            NotifEvent::InviteToTeam(_) => Err(report!("not implemented")),
            NotifEvent::TaskAssigned(task_assigned_metadata) => {
                task_assigned_metadata.format_body(sender_id)
            }
            NotifEvent::Reminder(reminder_metadata) => reminder_metadata.format_body(sender_id),
            NotifEvent::ExternalChatMessage(metadata) => metadata.format_body(sender_id),
            NotifEvent::CalendarEventReminder(calendar_event_reminder_metadata) => {
                calendar_event_reminder_metadata.format_body(sender_id)
            }
            NotifEvent::AiResponse(ai_response_metadata) => {
                ai_response_metadata.format_body(sender_id)
            }
            NotifEvent::GithubPrStatusChanged(github_pr_status_changed) => {
                github_pr_status_changed.format_body(sender_id)
            }
            NotifEvent::GithubPrCheckRun(github_pr_check_run) => {
                github_pr_check_run.format_body(sender_id)
            }
            NotifEvent::GithubReviewRequested(github_review_requested) => {
                github_review_requested.format_body(sender_id)
            }
            NotifEvent::GithubPrComment(github_pr_comment) => {
                github_pr_comment.format_body(sender_id)
            }
            NotifEvent::GithubPrMention(github_pr_mention) => {
                github_pr_mention.format_body(sender_id)
            }
            NotifEvent::GithubPrReview(github_pr_review) => github_pr_review.format_body(sender_id),
            NotifEvent::AgentSessionSettled(m) => m.format_body(sender_id),
            NotifEvent::RoutineRunFinished(m) => m.format_body(sender_id),
            NotifEvent::AgentSignInExpiry(m) => m.format_body(sender_id),
            NotifEvent::ComputerSetup(m) => m.format_body(sender_id),
            NotifEvent::Ping(m) => m.format_body(sender_id),
            NotifEvent::RuntimeAccessRemoved(m) => m.format_body(sender_id),
            NotifEvent::TeammateRuntimeUpdateFailed(m) => m.format_body(sender_id),
            NotifEvent::AgentSessionWaitingForInput(m) => m.format_body(sender_id),
            NotifEvent::AgentSessionMentioned(m) => m.format_body(sender_id),
        }
    }
}
