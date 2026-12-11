//! Arguments of the unified search across every entity index.

use std::collections::HashSet;

use search_cursor_types::SearchCursorOption;

use super::{
    calendar_events::OrganizerCalendars,
    call_records::CallRecordSearchMode,
    documents::{DocumentSearchMode, DocumentTermMatching, PropertyFilterArg},
    emails::{EmailLabelCondition, EmailSenderCondition, EmailTextCondition, NarrowedSender},
};
use crate::OpenSearchEntityType;

/// Arguments of one unified search across every entity index.
#[derive(Debug, Default, Clone)]
pub struct UnifiedSearchArgs {
    /// Authorized folded-agent-session search.
    pub agent_session_search_args: super::agent_sessions::AgentSessionSearchArgs,
    /// The searching user; hits are limited to what they can read.
    pub user_id: String,
    /// Page number, starting at 0.
    pub page: u32,
    /// Hits per page.
    pub page_size: u32,
    /// `exact`, `partial` or `regexp`.
    pub match_type: String,
    /// Whether to keep a single hit per entity.
    pub collapse: bool,
    /// The cursor to use
    pub cursor: SearchCursorOption,
    /// The indices to search over
    pub search_indices: HashSet<OpenSearchEntityType>,
    /// Words and phrases a minus left out of the query. Every index leaves
    /// out each item that would match one of them as a term, where that
    /// index matches its terms in the search's mode; email leaves out mail
    /// holding one in any part, as a Mail search does.
    pub excluded_terms: Vec<String>,
    /// The document search args
    pub document_search_args: UnifiedDocumentSearchArgs,
    /// The email search args. If None, we do not search emails
    pub email_search_args: UnifiedEmailSearchArgs,
    /// The channel message search args. If None, we do not search channel messages
    pub channel_message_search_args: UnifiedChannelMessageSearchArgs,
    /// The chat search args. If None, we do not search chats
    pub chat_search_args: UnifiedChatSearchArgs,
    /// The call record search args. If None, we do not search call records
    pub call_record_search_args: UnifiedCallRecordSearchArgs,
    /// The project search args. If None, we do not search projects
    pub project_search_args: UnifiedProjectSearchArgs,
    /// The calendar event search args. If None, we do not search calendar events
    pub calendar_event_search_args: UnifiedCalendarEventSearchArgs,
}

/// Chat arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedChatSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Chats searched besides the user's own, or, with `ids_only`, the only ones.
    pub chat_ids: Vec<String>,
    /// Restricts hits to messages with these roles when non-empty.
    pub role: Vec<String>,
    /// Search only `chat_ids`, not the user's own chats.
    pub ids_only: bool,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
}

/// Document arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedDocumentSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Documents searched besides the user's own, or, with `ids_only`, the only ones.
    pub document_ids: Vec<String>,
    /// Search only `document_ids`, not the user's own documents.
    pub ids_only: bool,
    /// Restricts hits to these document sub types when non-empty.
    pub sub_types: Vec<String>,
    /// Sub types left out, such as tasks for a search of documents alone.
    pub excluded_sub_types: Vec<String>,
    /// `Some(true)` keeps only email attachments, `Some(false)` leaves them
    /// out, `None` doesn't filter on it.
    pub is_email_attachment: Option<bool>,
    /// Which fields the terms match.
    pub mode: DocumentSearchMode,
    /// Property filters every hit must pass.
    pub property_filters: Vec<PropertyFilterArg>,
    /// Property filters a hit must meet none of, such as the tasks assigned
    /// to someone a minus left out.
    pub excluded_property_filters: Vec<PropertyFilterArg>,
    /// Owners whose documents and tasks are left out.
    pub excluded_owner_ids: Vec<String>,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
    /// How multi-term content queries combine their terms.
    pub term_matching: DocumentTermMatching,
}

/// Email arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedEmailSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// The inboxes the caller reads, by link id: their own and those
    /// delegated to them. Mail matches by the inbox holding it, not by its
    /// owner, whose other inboxes may not be delegated.
    pub inbox_link_ids: Vec<String>,
    /// Threads reachable besides the `inbox_link_ids` inboxes, or, with
    /// `ids_only`, the only threads searched.
    pub thread_ids: Vec<String>,
    /// Search only `thread_ids`, not the `inbox_link_ids` inboxes.
    pub ids_only: bool,
    /// When non-empty, every hit's thread must be one of these, on top of
    /// the access filter.
    pub required_thread_ids: Vec<String>,
    /// Restricts hits to these inbox links when non-empty.
    pub link_ids: Vec<String>,
    /// Links no hit may come from, whatever else matches it.
    pub exclude_link_ids: Vec<String>,
    /// Restricts hits to these senders when non-empty.
    pub sender: Vec<String>,
    /// Restricts hits to these cc addresses when non-empty.
    pub cc: Vec<String>,
    /// Restricts hits to these bcc addresses when non-empty.
    pub bcc: Vec<String>,
    /// Restricts hits to these recipients when non-empty.
    pub recipients: Vec<String>,
    /// The inboxes whose labels the caller may read: their own and the ones
    /// they manage. Labels match, and come back on a hit, only in these.
    pub label_link_ids: Vec<String>,
    /// Restricts hits to messages with any of these labels when non-empty.
    pub include_labels: Vec<String>,
    /// Drops hits on messages with any of these labels.
    pub exclude_labels: Vec<String>,
    /// `Some(true)` keeps only important messages, `Some(false)` only the others.
    pub importance: Option<bool>,
    /// Match the terms against the subject only.
    pub subject_only: bool,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
    /// Words or phrases every hit must, or must not, match in one part of
    /// the message.
    pub text_conditions: Vec<EmailTextCondition>,
    /// Tags or provider labels every hit's thread must, or must not, carry.
    pub label_conditions: Vec<EmailLabelCondition>,
    /// The senders every hit must, or must not, be from.
    pub sender_condition: Option<EmailSenderCondition>,
    /// The one `from:` sender whose mail is narrowed to its newest threads.
    pub narrowed_sender: Option<NarrowedSender>,
    /// Threads no hit may belong to.
    pub exclude_thread_ids: Vec<String>,
    /// Only messages sent at or after this time, in epoch milliseconds.
    pub sent_after_millis: Option<i64>,
    /// Only messages sent before this time, in epoch milliseconds.
    pub sent_before_millis: Option<i64>,
}

/// Channel message arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedChannelMessageSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Channels to search; access comes from this list.
    pub channel_ids: Vec<String>,
    /// Restricts hits to these threads when non-empty.
    pub thread_ids: Vec<String>,
    /// Restricts hits to messages mentioning these ids when non-empty.
    pub mentions: Vec<String>,
    /// Restricts hits to these senders when non-empty.
    pub sender_ids: Vec<String>,
    /// Senders whose messages are left out.
    pub excluded_sender_ids: Vec<String>,
}

/// Call record arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedCallRecordSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Calls searched besides the user's own, or, with `ids_only`, the only ones.
    pub call_ids: Vec<String>,
    /// Restricts hits to calls in these channels when non-empty.
    pub channel_ids: Vec<String>,
    /// Restricts hits to segments by these speakers when non-empty.
    pub speaker_ids: Vec<String>,
    /// Speakers whose segments are left out.
    pub excluded_speaker_ids: Vec<String>,
    /// Search only `call_ids`, not the user's own calls.
    pub ids_only: bool,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
    /// Which fields the terms match.
    pub mode: CallRecordSearchMode,
}

/// Calendar event arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedCalendarEventSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Events searched besides the user's own, or, with `ids_only`, the only ones.
    pub calendar_event_ids: Vec<String>,
    /// Inbox links the caller reads through delegation.
    pub link_ids: Vec<String>,
    /// Restricts hits to events with these statuses when non-empty.
    pub statuses: Vec<String>,
    /// Restricts hits to events organized by these addresses when non-empty.
    pub organizer_emails: Vec<String>,
    /// Calendars whose events count as organized by whoever made them there.
    pub organizer_calendars: OrganizerCalendars,
    /// Organizers whose events are left out.
    pub excluded_organizer_emails: Vec<String>,
    /// Calendars whose events made there by one of their creators are left
    /// out too.
    pub excluded_organizer_calendars: OrganizerCalendars,
    /// Restricts hits to events with these attendees when non-empty.
    pub attendee_emails: Vec<String>,
    /// Search only `calendar_event_ids`, not the user's own events.
    pub ids_only: bool,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
}

/// Project arguments of a unified search.
#[derive(Debug, Default, Clone)]
pub struct UnifiedProjectSearchArgs {
    /// Terms to match.
    pub terms: Vec<String>,
    /// Projects searched besides the user's own, or, with `ids_only`, the only ones.
    pub project_ids: Vec<String>,
    /// Search only `project_ids`, not the user's own projects.
    pub ids_only: bool,
    /// Tag groups every hit must meet, each by any one of its option ids.
    pub tag_groups: Vec<Vec<String>>,
}
