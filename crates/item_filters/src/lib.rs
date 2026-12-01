#![deny(missing_docs)]
//! This crate contains all filters for various item types to be used in soup/search.

use non_empty::IsEmpty;
pub use notification_state::NotificationState;
use serde::{Deserialize, Serialize};
use strum::{Display, EnumString};

pub mod ast;

/// Fields that can be searched on in search queries
#[derive(Serialize, Deserialize, Debug, Copy, Clone, EnumString, Display, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum SearchOn {
    /// Search on the name/title field only
    Name,
    /// Search on the content field only (default)
    #[default]
    Content,
    /// Search on both name and content fields
    NameContent,
}

/// Notification-level filters that apply to an entity type.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NotificationFilters {
    /// Include entities with a non-deleted notification in any of these exact states.
    /// Empty means no notification restriction. Active means `[unseen, seen]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<NotificationState>,
}

impl NotificationFilters {
    /// Whether no notification constraint is requested.
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    pub(crate) fn into_unique_states(self) -> Vec<NotificationState> {
        let mut unique = Vec::with_capacity(3);
        for state in self.states {
            if !unique.contains(&state) {
                unique.push(state);
            }
        }
        unique
    }
}

impl IsEmpty for NotificationFilters {
    fn is_empty(&self) -> bool {
        self.states.is_empty()
    }
}

/// Task-only filters nested under document filters.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct TaskFilters {
    /// Include tasks that are created by me, assigned to me, and not completed,
    /// even when they do not match other document filters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_cbm_atm_nc: Option<bool>,
}

impl IsEmpty for TaskFilters {
    fn is_empty(&self) -> bool {
        // false is equivalent to "disabled" and should not affect filtering.
        self.include_cbm_atm_nc != Some(true)
    }
}

/// The document filters used to filter down what documents you search over.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct DocumentFilters {
    /// Document file types to search. Examples: ['pdf'], ['md', 'txt']. Empty to search all file types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_types: Vec<String>,

    /// Document ids to search over. Examples: ['doc1'], ['doc1', 'doc2']. Empty to search all accessible documents.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub document_ids: Vec<String>,

    /// A list of project ids to search within. Examples: ['project1'].
    /// filtering. Empty to ignore project filtering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,

    /// Filter by document owner principal — a user ('macro|user@example.com'), a bot
    /// ('bot|<uuid>'), or a team (a bare hyphenated uuid). Examples:
    /// ['macro|user@example.com'], ['macro|user@example.com', 'bot|0199...']. Empty to
    /// search all owners.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,

    /// Filter by document importance. None to ignore, true to pass through (no clause), false to short-circuit and return nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<bool>,

    /// Filter by document notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,

    /// Task-specific filters that only apply to task subtype documents.
    #[serde(default, skip_serializing_if = "TaskFilters::is_empty")]
    pub task_filters: TaskFilters,

    /// Filter by document sub type. Examples: ['task']. Empty to search all sub types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_types: Vec<String>,

    /// Filter by email attachment status. true = only email attachments, false = only non-email attachments, None = both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_email_attachment: Option<bool>,
}

impl IsEmpty for DocumentFilters {
    fn is_empty(&self) -> bool {
        let DocumentFilters {
            file_types,
            document_ids,
            project_ids,
            owners,
            importance,
            notification_filters,
            task_filters,
            sub_types,
            is_email_attachment,
        } = self;
        file_types.is_empty()
            && document_ids.is_empty()
            && project_ids.is_empty()
            && owners.is_empty()
            && importance.is_none()
            && notification_filters.is_empty()
            && task_filters.is_empty()
            && sub_types.is_empty()
            && is_email_attachment.is_none()
    }
}

/// The chat filters used to filter down what chats you search over.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct ChatFilters {
    /// Chat message roles to search. Examples: ['user'], ['assistant']. Empty to search all roles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub role: Vec<String>,

    /// Chat ids to search over. Examples: ['chat1'], ['chat1', 'chat2']. When provided, chat search will only match results on these chats. Empty to search all accessible chats.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chat_ids: Vec<String>,

    /// A list of project ids to search within. Examples: ['project1']. Empty to ignore project filtering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,

    /// Filter by chat owner principal — a user ('macro|user@example.com'), a bot
    /// ('bot|<uuid>'), or a team (a bare hyphenated uuid). Examples:
    /// ['macro|user@example.com'], ['macro|user@example.com', 'bot|0199...']. Empty to
    /// search all owners.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,

    /// Filter by chat importance. None to ignore, true to pass through (no clause), false to short-circuit and return nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<bool>,

    /// Filter by chat notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,
}

impl IsEmpty for ChatFilters {
    fn is_empty(&self) -> bool {
        let ChatFilters {
            role,
            chat_ids,
            project_ids,
            owners,
            importance,
            notification_filters,
        } = self;
        role.is_empty()
            && chat_ids.is_empty()
            && project_ids.is_empty()
            && owners.is_empty()
            && importance.is_none()
            && notification_filters.is_empty()
    }
}

/// Controls whether shared email threads are included in results.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum SharedEmailFilter {
    /// Only show the user's own threads (default)
    #[default]
    Exclude,
    /// Show both own and shared threads
    Include,
    /// Show only threads shared with the user
    Only,
}

impl SharedEmailFilter {
    /// Returns true if this is the default (Exclude) variant.
    pub fn is_default(&self) -> bool {
        matches!(self, SharedEmailFilter::Exclude)
    }
}

/// A mailbox view the Email list scopes a search to, as its tabs do.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum EmailSearchView {
    /// Threads with a message the mailbox sent, as the Sent view lists.
    Sent,
    /// Threads with a draft, as the Drafts view lists.
    Drafts,
    /// Threads with a calendar invitation, as the Calendar tab lists; the
    /// same threads as `calendar_only`.
    Calendar,
}

/// The part of an email message a search condition matches.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum EmailTextPart {
    /// Every part a search word matches: the subject, the body, and every
    /// address and name on the message.
    Any,
    /// The subject.
    Subject,
    /// The sender's name or address.
    From,
    /// The name or address of anyone the message was sent to: To, Cc and Bcc.
    To,
    /// A Cc recipient's name or address.
    Cc,
    /// A Bcc recipient's name or address.
    Bcc,
}

/// A word or phrase that must, or must not, appear in one part of a message.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct EmailTextMatch {
    /// The part of the message matched.
    pub part: EmailTextPart,
    /// One word, matched as a search word is (a prefix unless the search is
    /// exact), or several words, matched as an adjacent phrase.
    pub text: String,
    /// Leave out the messages that match instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude: bool,
}

/// A tag or provider label that an email thread must, or must not, carry,
/// named by its label.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct EmailLabelMatch {
    /// The label of one of the caller's tags, or the name of a label in one
    /// of the caller's inboxes, ignoring case.
    pub name: String,
    /// Leave out the threads that carry it instead.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude: bool,
}

/// The email filters used to filter down what emails you search over.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct EmailFilters {
    /// Email sender addresses to filter by. Examples: ['user@example.com']. Empty to search all senders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub senders: Vec<String>,
    /// Email CC addresses to filter by. Examples: ['user@example.com']. Empty if not filtering by CC.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<String>,
    /// Email BCC addresses to filter by. Examples: ['user@example.com']. Empty if not filtering by BCC.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<String>,
    /// Email Recipient addresses to filter by. Examples: ['user@example.com']. Empty if not filtering by Recipient.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recipients: Vec<String>,

    /// Email thread IDs to filter by. Examples: ['thread-uuid-1']. Empty to search all threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub email_thread_ids: Vec<String>,

    /// Restrict to specific inboxes by email_links.id. Empty means "any inbox the
    /// caller can access" (soup expands to the full set at the router edge).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub link_ids: Vec<String>,

    /// Drive folder (project) ids to search within: threads filed in any of
    /// these folders. Besides the caller's own threads, it reaches every
    /// thread in a folder shared with the caller, whoever's inbox holds it,
    /// as the folder's list does. Search takes at most 50 folders and
    /// rejects more with a 400, and matches the query against at most 10,000
    /// of their threads in all; threads past that are not searched, unless
    /// `email_thread_ids` names them, and at most 10,000 named threads are
    /// searched in all. Empty to ignore project filtering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,

    /// Filter by email importance. None to not filter. True to show only important emails
    /// (drafts, personal, sent, or uncategorized). False to show only unimportant emails
    /// (those categorized as promotions, social, updates, or forums).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<bool>,

    /// Filter by the email thread's read flag, independently of notification state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_read: Option<bool>,

    /// Filter by email notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,

    /// Filter by whether the thread is done: true for threads out of the
    /// inbox (archived), false for threads still in it. This is the mailbox
    /// state the Email view's Done filter uses, independent of notifications.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,

    /// Only include emails that have at least one of these labels. Supports both Gmail system labels (e.g. "INBOX", "CATEGORY_PROMOTIONS") and user-created labels (e.g. "github"). Empty to not filter by included labels.
    /// Note: SPAM and TRASH emails are not indexed in OpenSearch, so they will never appear in results regardless of this filter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include_labels: Vec<String>,

    /// Exclude emails that have any of these labels. Supports both Gmail system labels (e.g. "CATEGORY_PROMOTIONS") and user-created labels. Empty to not exclude any labels.
    /// Note: SPAM and TRASH emails are not indexed in OpenSearch, so they are already excluded by default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude_labels: Vec<String>,

    /// Controls whether shared email threads are included in results.
    /// Defaults to "exclude" (only the user's own threads).
    #[serde(default, skip_serializing_if = "SharedEmailFilter::is_default")]
    pub shared: SharedEmailFilter,

    /// CRM-scoped domain filter. When non-empty, expands visibility to every
    /// teammate's mailbox and restricts to threads involving any of these
    /// domains (in any of sender/cc/bcc/recipient). Each domain is authorized
    /// against `crm_domains` + `crm_companies` (must exist for the caller's
    /// team, company must not be hidden, `email_sync` must be true).
    /// Mutually exclusive with `crm_addresses`. Listing email only: search
    /// rejects a request that sets it with a 400.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crm_domains: Vec<String>,

    /// CRM-scoped address filter. When non-empty, expands visibility to every
    /// teammate's mailbox and restricts to threads involving any of these
    /// fully-qualified addresses. Each address is authorized against
    /// `crm_contacts` + `crm_companies` (contact must not be hidden, company
    /// must not be hidden, `email_sync` must be true).
    /// Mutually exclusive with `crm_domains`. Listing email only: search
    /// rejects a request that sets it with a 400.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crm_addresses: Vec<String>,

    /// When `Some(true)`, only include threads that have at least one message
    /// with an iCalendar attachment (`.ics` filename or `application/ics` mime
    /// type). `Some(false)` and `None` apply no constraint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_only: Option<bool>,

    /// Only threads with at least one attachment of one of these kinds, by
    /// MIME type, on any of their messages. Empty applies no constraint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::ast::email::AttachmentKind>,

    /// Only threads in this mailbox view. Search only: listing email takes
    /// its view as a parameter of its own, so expanding this into a list
    /// filter is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<EmailSearchView>,

    /// Leave out the threads in these mailbox views. Search only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude_views: Vec<EmailSearchView>,

    /// Words or phrases each message must contain, or must not, in one part
    /// of it, as typing `subject:`, `from:`, `to:`, `cc:`, `bcc:` or a minus
    /// into the search does. Search only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub text_matches: Vec<EmailTextMatch>,

    /// Tags or labels each thread must carry, or must not, by name, as typing
    /// `label:` or `in:<name>` into the search does. A name matches the
    /// caller's tags with that label and the labels with that name in the
    /// caller's inboxes, ignoring case; a name that is neither matches
    /// nothing. Search only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub label_names: Vec<EmailLabelMatch>,

    /// True for the caller's favorite threads only, false to leave them out.
    /// Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,

    /// True for threads with an attachment on any message, false for threads
    /// with none. Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_attachment: Option<bool>,

    /// Only messages sent at or after this instant. Mail with no sent time
    /// never matches. Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_after: Option<chrono::DateTime<chrono::Utc>>,

    /// Only messages sent before this instant. Mail with no sent time never
    /// matches. Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_before: Option<chrono::DateTime<chrono::Utc>>,
}

impl EmailFilters {
    /// The name of the first filter set here that only search applies, if any.
    pub fn search_only_filter(&self) -> Option<&'static str> {
        [
            ("view", self.view.is_some()),
            ("exclude_views", !self.exclude_views.is_empty()),
            ("text_matches", !self.text_matches.is_empty()),
            ("label_names", !self.label_names.is_empty()),
            ("favorite", self.favorite.is_some()),
            ("has_attachment", self.has_attachment.is_some()),
            ("sent_after", self.sent_after.is_some()),
            ("sent_before", self.sent_before.is_some()),
        ]
        .into_iter()
        .find_map(|(name, set)| set.then_some(name))
    }
}

impl IsEmpty for EmailFilters {
    fn is_empty(&self) -> bool {
        let EmailFilters {
            senders,
            cc,
            bcc,
            recipients,
            email_thread_ids,
            link_ids,
            project_ids,
            importance,
            is_read,
            notification_filters,
            done,
            include_labels,
            exclude_labels,
            shared,
            crm_domains,
            crm_addresses,
            calendar_only,
            attachments,
            view,
            exclude_views,
            text_matches,
            label_names,
            favorite,
            has_attachment,
            sent_after,
            sent_before,
        } = self;
        senders.is_empty()
            && cc.is_empty()
            && bcc.is_empty()
            && recipients.is_empty()
            && email_thread_ids.is_empty()
            && link_ids.is_empty()
            && project_ids.is_empty()
            && importance.is_none()
            && is_read.is_none()
            && notification_filters.is_empty()
            && done.is_none()
            && include_labels.is_empty()
            && exclude_labels.is_empty()
            && shared.is_default()
            && crm_domains.is_empty()
            && crm_addresses.is_empty()
            && !calendar_only.unwrap_or(false)
            && attachments.is_empty()
            && view.is_none()
            && exclude_views.is_empty()
            && text_matches.is_empty()
            && label_names.is_empty()
            && favorite.is_none()
            && has_attachment.is_none()
            && sent_after.is_none()
            && sent_before.is_none()
    }
}

/// Viewer-relative attendance status for a call record.
/// Serializes as `ATTENDED`, `MISSED`, or `UNATTENDED`.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum CallStatus {
    /// The viewer is a call participant.
    Attended,
    /// The viewer is not a call participant and is in the call's channel.
    Missed,
    /// The viewer is not a call participant and is not in the call's channel.
    Unattended,
}

/// Filters for call records.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct CallFilters {
    /// Call record IDs to filter by. Empty to include all calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub call_ids: Vec<String>,
    /// Channel IDs to filter calls by. Empty to include all calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_ids: Vec<String>,
    /// Speaker macro user ids. Empty to include all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speaker_ids: Vec<String>,
    /// Filter by the requesting user's viewer-relative call status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<CallStatus>,
    /// Legacy filter by whether the requesting user attended the call.
    /// Prefer [`CallFilters::status`] for new callers.
    /// `None` = no filter, `Some(true)` = only calls the user joined,
    /// `Some(false)` = only calls the user did not join.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attended: Option<bool>,
}

impl IsEmpty for CallFilters {
    fn is_empty(&self) -> bool {
        let CallFilters {
            call_ids,
            channel_ids,
            speaker_ids,
            status,
            attended,
        } = self;
        call_ids.is_empty()
            && channel_ids.is_empty()
            && speaker_ids.is_empty()
            && status.is_none()
            && attended.is_none()
    }
}

/// Filters for canonical calendar-event entities.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct CalendarEventFilters {
    /// Canonical event ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calendar_event_ids: Vec<String>,
    /// Event statuses such as `confirmed`, `tentative`, or `cancelled`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub statuses: Vec<String>,
    /// Include master events starting before this instant. Listing only:
    /// search ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_before: Option<chrono::DateTime<chrono::Utc>>,
    /// Include master events ending after this instant. Listing only: search
    /// ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_after: Option<chrono::DateTime<chrono::Utc>>,
    /// Attendee email addresses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attendees: Vec<String>,
    /// Organizer email addresses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub organizers: Vec<String>,
}

impl IsEmpty for CalendarEventFilters {
    fn is_empty(&self) -> bool {
        self.calendar_event_ids.is_empty()
            && self.statuses.is_empty()
            && self.starts_before.is_none()
            && self.ends_after.is_none()
            && self.attendees.is_empty()
            && self.organizers.is_empty()
    }
}

/// Filters for initiatives.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct InitiativeFilters {
    /// Opt this query into initiatives at all. Initiatives are off by
    /// default — see [`crate::ast::initiative::InitiativeLiteral::Include`].
    /// Asking for specific `initiative_ids`, `owners` or `notification_filters`
    /// also opts in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include: bool,
    /// Initiative ids to filter by. Empty to include all accessible initiatives.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initiative_ids: Vec<String>,
    /// Filter by initiative owner principal — a user ('macro|user@example.com'), a
    /// bot ('bot|<uuid>'), or a team (a bare hyphenated uuid). Empty to include
    /// every owner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
    /// Case-insensitive name substring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Inclusive upper due-date bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_before: Option<chrono::DateTime<chrono::Utc>>,
    /// Inclusive lower due-date bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_after: Option<chrono::DateTime<chrono::Utc>>,
    /// Filter by initiative notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,
}

impl IsEmpty for InitiativeFilters {
    fn is_empty(&self) -> bool {
        let InitiativeFilters {
            include,
            initiative_ids,
            owners,
            name,
            due_before,
            due_after,
            notification_filters,
        } = self;
        !include
            && initiative_ids.is_empty()
            && owners.is_empty()
            && name.is_none()
            && due_before.is_none()
            && due_after.is_none()
            && notification_filters.is_empty()
    }
}

/// Filters for agent sessions.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct AgentSessionFilters {
    /// Opt this query into agent sessions at all. Agent sessions are off by
    /// default — see [`crate::ast::agent_session::AgentSessionLiteral::Include`].
    /// Asking for specific `ids` or `owners` also opts in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include: bool,
    /// Agent session ids to filter by. Empty to include all accessible sessions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// Filter by session owner principal — a user ('macro|user@example.com'), a bot
    /// ('bot|<uuid>'), or a team (a bare hyphenated uuid). Empty to include every
    /// owner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,
}

impl IsEmpty for AgentSessionFilters {
    fn is_empty(&self) -> bool {
        let AgentSessionFilters {
            include,
            ids,
            owners,
        } = self;
        !include && ids.is_empty() && owners.is_empty()
    }
}

/// Filters for foreign entity records.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct ForeignEntityFilters {
    /// Internal foreign entity record IDs to filter by. Empty to include all records.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// External entity identifiers to filter by. Empty to include all external IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign_entity_ids: Vec<String>,
    /// External source names to filter by. Empty to include all sources.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub foreign_entity_sources: Vec<String>,
    /// When true, only return foreign entities whose metadata lists the requesting user as a
    /// participant (GitHub `involves:me` semantics for `github_pull_request` records). False or
    /// absent applies no filter. Serialized in filter ASTs as the `"me"` literal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub includes_me: bool,

    /// Filter by the notification state of the foreign entity (e.g. whether the requesting user's
    /// GitHub PR notification is done/seen).
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,
}

impl IsEmpty for ForeignEntityFilters {
    fn is_empty(&self) -> bool {
        let ForeignEntityFilters {
            ids,
            foreign_entity_ids,
            foreign_entity_sources,
            includes_me,
            notification_filters,
        } = self;
        ids.is_empty()
            && foreign_entity_ids.is_empty()
            && foreign_entity_sources.is_empty()
            && !*includes_me
            && notification_filters.is_empty()
    }
}

/// The channel message filters used to filter down what channel messages you search over.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct ChannelFilters {
    /// Thread ids to search within: the id of each thread's root message,
    /// which matches the root and every reply. Examples:
    /// ['0199...']. Empty to search all threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thread_ids: Vec<String>,
    /// Only messages that @-mention one of these users, by Macro user id.
    /// Examples: ['macro|user@example.com']. Empty if not filtering by
    /// mentions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// Channel organization ID to search within. Empty to ignore organization filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org_id: Option<i64>,
    /// Channel team ID to search within. Empty to ignore team filtering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    /// Channel IDs to search within. Examples: ['general']. Empty to search all accessible channels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_ids: Vec<String>,
    /// Only messages sent by one of these users, by Macro user id. Examples:
    /// ['macro|user@example.com']. Empty to search every sender.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sender_ids: Vec<String>,

    /// Channel types to filter by, for channel names and messages alike.
    /// Examples: ['public'], ['direct_message', 'private']. Empty to search all
    /// channel types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_types: Vec<String>,

    /// Filter by channel importance. None to ignore, true to pass through (no clause), false to short-circuit and return nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<bool>,

    /// Filter by whether the requesting user is an active participant of the channel.
    /// Presence of this filter also widens the candidate set to team channels of the
    /// user's teams that they have not joined, so `false` matches those channels,
    /// and, when the filter admits only channels it names by id, to public
    /// channels too. Soup listings apply the filter and its widening; channel
    /// search (`/search`) reads only the channels the user joined and ignores it.
    /// None to ignore (participant channels only, today's default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_participant: Option<bool>,

    /// Filter by channel notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,

    /// Only messages sent at or after this instant. Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_after: Option<chrono::DateTime<chrono::Utc>>,

    /// Only messages sent before this instant. Search only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_before: Option<chrono::DateTime<chrono::Utc>>,
}

impl ChannelFilters {
    /// The name of the first filter set here that only search applies, if any.
    pub fn search_only_filter(&self) -> Option<&'static str> {
        [
            ("created_after", self.created_after.is_some()),
            ("created_before", self.created_before.is_some()),
        ]
        .into_iter()
        .find_map(|(name, set)| set.then_some(name))
    }

    /// Whether a filter here chooses messages by something besides their
    /// words and channel: their sender, a mention, their thread or when they
    /// were sent. Such a search can list messages with no word to match, and
    /// a channel's name says nothing about any of them.
    pub fn narrows_messages(&self) -> bool {
        !self.sender_ids.is_empty()
            || !self.mentions.is_empty()
            || !self.thread_ids.is_empty()
            || self.created_after.is_some()
            || self.created_before.is_some()
    }
}

impl IsEmpty for ChannelFilters {
    fn is_empty(&self) -> bool {
        let ChannelFilters {
            thread_ids,
            mentions,
            org_id,
            team_id,
            channel_ids,
            sender_ids,
            channel_types,
            importance,
            is_participant,
            notification_filters,
            created_after,
            created_before,
        } = self;
        thread_ids.is_empty()
            && mentions.is_empty()
            && org_id.is_none()
            && team_id.is_none()
            && channel_ids.is_empty()
            && sender_ids.is_empty()
            && channel_types.is_empty()
            && importance.is_none()
            && is_participant.is_none()
            && notification_filters.is_empty()
            && created_after.is_none()
            && created_before.is_none()
    }
}

/// The channel thread filters used to filter down channel-thread entities.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct ChannelThreadFilters {
    /// Channel thread parent message IDs to include. Empty to include all accessible threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub thread_ids: Vec<String>,

    /// Channel IDs containing the thread. Empty to include threads from all accessible channels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_ids: Vec<String>,

    /// Sender IDs for the root thread message. Empty to include all root senders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub root_sender_ids: Vec<String>,

    /// Thread participant user IDs. A participant is the root message sender, anyone
    /// who replied in the thread, or anyone @-mentioned in the thread (group mentions
    /// like @here count through their per-user expansion at send time). Empty to
    /// include threads regardless of participants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participant_ids: Vec<String>,
}

impl IsEmpty for ChannelThreadFilters {
    fn is_empty(&self) -> bool {
        let ChannelThreadFilters {
            thread_ids,
            channel_ids,
            root_sender_ids,
            participant_ids,
        } = self;
        thread_ids.is_empty()
            && channel_ids.is_empty()
            && root_sender_ids.is_empty()
            && participant_ids.is_empty()
    }
}

/// A single property-based filter condition.
///
/// Each filter targets a specific property definition on entities of a given type,
/// matching against select option UUIDs or entity reference IDs.
/// Multiple values within a single filter are OR'd together.
/// Multiple filters are AND'd together.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct PropertyFilter {
    /// The UUID of the property definition to filter on.
    pub property_definition_id: String,
    /// The entity type for the property lookup (e.g., "TASK", "DOCUMENT", "PROJECT").
    /// When None, matches across all entity types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
    /// Select option UUIDs to match. Multiple values are OR'd together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub option_ids: Vec<String>,
    /// Entity reference IDs to match. Multiple values are OR'd together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entity_ids: Vec<String>,
    /// UTC range for Soup/search: inclusive start, exclusive end; both open matches any date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_range: Option<ast::properties::DateRange>,
    /// Flat Soup/search presence filter: true expands to an open date range, false to its negation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_date: Option<bool>,
}

impl IsEmpty for PropertyFilter {
    fn is_empty(&self) -> bool {
        self.option_ids.is_empty()
            && self.entity_ids.is_empty()
            && self.date_range.is_none()
            && self.has_date.is_none()
    }
}

/// The crm company filters used to narrow which CRM companies appear in soup.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct CrmCompanyFilters {
    /// CRM company ids to filter by. Examples: ['11111111-...']. Empty to
    /// include all of the team's visible CRM companies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub company_ids: Vec<String>,
    /// Optional `crm_companies.hidden` filter. `None` = visible only
    /// (default for back-compat with non-admin callers). `Some(false)` =
    /// visible only (explicit). `Some(true)` = hidden only — requires
    /// admin/owner team role; enforced by the CRM service from the
    /// caller's team receipt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
}

impl IsEmpty for CrmCompanyFilters {
    fn is_empty(&self) -> bool {
        let CrmCompanyFilters {
            company_ids,
            hidden,
        } = self;
        company_ids.is_empty() && hidden.is_none()
    }
}

/// The project filters used to filter down what projects you search over.
#[derive(Debug, Serialize, Deserialize, Default, PartialEq, Clone)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct ProjectFilters {
    /// Project IDs to search within. Examples: ['project1']. Empty to search all accessible projects.
    /// By default matches children of these projects; set `include_root` to also match the projects themselves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,

    /// When true, `project_ids` also matches the projects themselves in addition to their children.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_root: bool,

    /// Filter by project owner principal — a user ('macro|user@example.com'), a bot
    /// ('bot|<uuid>'), or a team (a bare hyphenated uuid). Examples:
    /// ['macro|user@example.com'], ['macro|user@example.com', 'bot|0199...']. Empty to
    /// search all owners.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<String>,

    /// Filter by project importance. None to ignore, true to pass through (no clause), false to short-circuit and return nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub importance: Option<bool>,

    /// Filter by project notification state.
    #[serde(default, skip_serializing_if = "NotificationFilters::is_empty")]
    pub notification_filters: NotificationFilters,
}

impl IsEmpty for ProjectFilters {
    fn is_empty(&self) -> bool {
        let ProjectFilters {
            project_ids,
            include_root: _,
            owners,
            importance,
            notification_filters,
        } = self;
        project_ids.is_empty()
            && owners.is_empty()
            && importance.is_none()
            && notification_filters.is_empty()
    }
}

/// How multiple `tag_option_ids` combine when filtering.
#[derive(Debug, Copy, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub enum TagFilterMode {
    /// Match entities holding at least one of the selected tags (default).
    #[default]
    Any,
    /// Match entities holding every selected tag.
    All,
}

/// a bundle of all of the filters for each entity type
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema, schemars::JsonSchema))]
pub struct EntityFilters {
    /// Restrict results to the authenticated viewer's favorites when true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorites_only: Option<bool>,
    /// the bundled [CalendarEventFilters]
    #[serde(default)]
    pub calendar_event_filters: CalendarEventFilters,
    /// the bundled [ProjectFilters]
    #[serde(default)]
    pub project_filters: ProjectFilters,
    /// the bundled [DocumentFilters]
    #[serde(default)]
    pub document_filters: DocumentFilters,
    /// the bundled [ChatFilters]
    #[serde(default)]
    pub chat_filters: ChatFilters,
    /// the bundled [ChannelFilters]
    #[serde(default)]
    pub channel_filters: ChannelFilters,
    /// the bundled [ChannelThreadFilters]
    #[serde(default)]
    pub channel_thread_filters: ChannelThreadFilters,
    /// the bundled [CallFilters]
    #[serde(default)]
    pub call_filters: CallFilters,
    /// the bundled [EmailFilters]
    #[serde(default)]
    pub email_filters: EmailFilters,
    /// the bundled [CrmCompanyFilters]
    #[serde(default)]
    pub crm_company_filters: CrmCompanyFilters,
    /// the bundled [ForeignEntityFilters]
    #[serde(default)]
    pub foreign_entity_filters: ForeignEntityFilters,
    /// Initiative filters. Initiatives are opt-in.
    #[serde(default)]
    pub initiative_filters: InitiativeFilters,
    /// the bundled [AgentSessionFilters]
    #[serde(default)]
    pub agent_session_filters: AgentSessionFilters,
    /// property-based filters applied across entity types
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub property_filters: Vec<PropertyFilter>,
    /// tag option ids matched against `properties.values`, OR'd together across
    /// all tag definitions. Option ids are globally unique, so the match ignores
    /// the owning definition id (personal and team tags combine into one OR).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_option_ids: Vec<String>,
    /// How the `tag_option_ids` combine: `any` (default) matches entities
    /// holding at least one selected tag, `all` requires every selected tag.
    #[serde(default)]
    pub tag_filter_mode: TagFilterMode,
}

impl IsEmpty for EntityFilters {
    fn is_empty(&self) -> bool {
        let EntityFilters {
            favorites_only,
            calendar_event_filters,
            project_filters,
            document_filters,
            chat_filters,
            channel_filters,
            channel_thread_filters,
            call_filters,
            email_filters,
            crm_company_filters,
            foreign_entity_filters,
            agent_session_filters,
            initiative_filters,
            property_filters,
            tag_option_ids,
            // Mode is a modifier on tag_option_ids, not a filter by itself.
            tag_filter_mode: _,
        } = self;
        favorites_only != &Some(true)
            && calendar_event_filters.is_empty()
            && project_filters.is_empty()
            && document_filters.is_empty()
            && chat_filters.is_empty()
            && channel_filters.is_empty()
            && channel_thread_filters.is_empty()
            && call_filters.is_empty()
            && email_filters.is_empty()
            && crm_company_filters.is_empty()
            && foreign_entity_filters.is_empty()
            && agent_session_filters.is_empty()
            && initiative_filters.is_empty()
            && property_filters.iter().all(IsEmpty::is_empty)
            && tag_option_ids.is_empty()
    }
}
