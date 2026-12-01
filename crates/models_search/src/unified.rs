use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::calendar_event::CalendarEventSearchScope;
use crate::call_record::CallRecordSearchResponseItemWithMetadata;
use crate::channel::{ChannelMessageSearchResponseItem, ChannelNameSearchResponseItem};
use crate::chat::ChatSearchResponseItemWithMetadata;
use crate::document::DocumentSearchResponseItemWithMetadata;
use crate::email::EmailSearchResponseItemWithMetadata;
use crate::project::ProjectSearchResponseItemWithMetadata;
use crate::{
    MatchType, SearchOn, TermMatching, call_record::SimpleCallRecordSearchResponseBaseItem,
    channel::SimpleChannelSearchReponseBaseItem, chat::SimpleChatSearchResponseBaseItem,
    document::SimpleDocumentSearchResponseBaseItem, email::SimpleEmailSearchResponseBaseItem,
    project::SimpleProjectSearchResponseBaseItem,
};
use item_filters::{
    CalendarEventFilters, CallFilters, ChannelFilters, ChatFilters, DocumentFilters, EmailFilters,
    EntityFilters, ProjectFilters, ast::document::resolve_file_types,
};
use model_file_type::{FileAssociation, FileType};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Serialize, Deserialize, Clone, ToSchema, JsonSchema, Eq, PartialEq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum UnifiedSearchIndex {
    #[serde(rename = "agent_sessions")]
    AgentSessions,
    Documents,
    Chats,
    Emails,
    Channels,
    Projects,
    #[serde(rename = "call_records")]
    CallRecords,
    #[serde(rename = "calendar_events")]
    CalendarEvents,
}

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

/// Build an [EntityFilters] from a list of [UnifiedSearchIndex] to include.
/// Entity types not in the list are excluded via NIL UUID.
/// If the list is empty, all entity types are included.
pub fn entity_filters_from_include(
    include: Vec<UnifiedSearchIndex>,
    base: EntityFilters,
) -> EntityFilters {
    let mut filters = base;
    if include.is_empty() {
        filters.agent_session_filters.include = true;
        return filters;
    }

    let exclude = vec![NIL_UUID.to_string()];
    if include.contains(&UnifiedSearchIndex::AgentSessions) {
        filters.agent_session_filters.include = true;
    } else {
        filters.agent_session_filters.ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::Documents) {
        filters.document_filters.document_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::Chats) {
        filters.chat_filters.chat_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::Emails) {
        filters.email_filters.email_thread_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::Channels) {
        filters.channel_filters.channel_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::Projects) {
        filters.project_filters.project_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::CallRecords) {
        filters.call_filters.channel_ids = exclude.clone();
    }
    if !include.contains(&UnifiedSearchIndex::CalendarEvents) {
        filters.calendar_event_filters.calendar_event_ids = exclude;
    }
    filters
}

// TODO: query, match_type are common to all requests. consolidate.
#[derive(Debug, Serialize, Deserialize, ToSchema, Clone, JsonSchema)]
pub struct UnifiedSearchRequest {
    /// The search query string; one character is enough. It may be empty
    /// only when the filters alone can list what the search reaches: channel
    /// messages narrowed by `channel_filters` sender, mention, thread or date
    /// filters or by a `from:` sender, calls by a `from:` sender, calendar
    /// events by a `from:` or `author:` organizer, and email narrowed by an
    /// email filter or operator, whatever `search_on` says; any other empty
    /// query is refused with a 400. Results come newest first by last
    /// update, never by relevance. It reads operators that choose what to
    /// search, each narrowing the
    /// search to the kinds it applies to: `type:` `doc`, `task`, `email`,
    /// `channel`, `call`, `folder`, `agent` or `calendar` (their plurals,
    /// `documents` and `mail` too), or a file type narrowing to documents of
    /// it (`pdf`, `md`, `docx`, `canvas`, `spreadsheet`, `code`, `image`,
    /// `video`, `snippet`, `skill`, `other`); `status:` a task's
    /// (`not_started`, `in_progress`, `in_review`, `completed`, `canceled`,
    /// or the shown name, `"in progress"`, and `done`, `todo`, `open`) or a
    /// call's (`missed`, `attended`, `unattended`); `priority:` (`low`,
    /// `medium`, `high`, `urgent`); `assignee:` and `author:` (who created a
    /// task) `me`, an address, or a name (any of the people in the caller's
    /// contacts and team it names by word starts, up to 20; a name naming
    /// nobody matches nothing); `tag:` a tag name; `inbox:` an inbox
    /// address; `in:#` a channel name; and in a search that reaches
    /// channels or calls, `in:` a channel name without the `#` (that channel
    /// and the Mail label of the name) and `from:` `me`, an address or a
    /// name: who sent it, the channel messages and call segments of those
    /// people and mail from them (`from:me` is mail from any of the caller's
    /// own inboxes; a name matches mail by its sender's name). `OR` (in any case) between two of the same operator joins
    /// them (`tag:a OR tag:b`); repeated without it, each must hold (`tag:a
    /// OR tag:b tag:c` finds items tagged c and either a or b), except
    /// `type:`, `status:` and `priority:`, whose repeated values are
    /// alternatives. A value with a space is quoted (`tag:"team offsite"`).
    /// Two `from:` beside a `type:` naming calls, a file type beside a
    /// `type:` of tasks, snippets or skills without `type:doc` (which keeps
    /// every document), and more than five distinct names across `from:`,
    /// `assignee:` and `author:` are refused with a 400. A minus before a word or
    /// quoted phrase (`-draft`, `-"team lunch"`) leaves out every
    /// item that word would match as a search term, in each kind the search
    /// reaches (mail holding it in any part); a minus inside a word
    /// (`e-mail`) or doubled (`--force`) is part of the word. A minus before
    /// `from:`, `author:` or `assignee:` (`-from:me`) leaves out what that
    /// operator would match in each kind it applies to: the people's channel
    /// messages, call segments (a call still matches by what others said),
    /// mail, documents and tasks they created, tasks assigned to them, and
    /// events they organized; repeated or joined by `OR`, each person is left
    /// out. A minus before any other operator leaves out a word. Operators or
    /// minus words with no word beside them run under the rule an empty
    /// query does (`type:channel from:me` lists the caller's messages), and
    /// a `from:`, with or without a minus, also lists the call segments and
    /// calendar events it keeps, newest first; any other is refused with a
    /// 400.
    /// When the search reaches email it also reads Gmail's operators:
    /// `subject:`, `from:`, `to:`, `cc:`, `bcc:`, `in:` a Mail view (`inbox`,
    /// `signal`, `noise`, `archived`, `sent`, `drafts`, `calendar`, `shared`,
    /// `favorites`) or a tag or label name, `label:`, `is:unread`, `is:read`,
    /// `is:starred`, `is:shared`, `has:attachment`, `after:`/`before:` a day
    /// (`2017/06/01`), `newer_than:`/`older_than:` a span (`3d`, `2w`, `1m`,
    /// `1y`), and a minus before an operator to leave matching mail out. A
    /// query that types one of these Gmail operators searches email only.
    pub query: String,

    /// How to match the search terms. 'exact' for precise case-sensitive phrase matches, 'partial' for prefix/partial matches. REQUIRED field.
    pub match_type: MatchType,

    /// Entity filters in the same shape as soup. Entity types with a NIL UUID in their primary ID field are excluded from search.
    #[serde(default)]
    pub filters: EntityFilters,

    /// Fields to search on (Name, Content, NameContent). Defaults to Content
    #[serde(default)]
    pub search_on: SearchOn,

    /// Opt in to searching the caller's team CRM companies (name/domain).
    /// Off by default: CRM results are only included when this is true and
    /// the caller has a qualifying team membership. CRM has no content
    /// index, so it is searched only under Name / NameContent.
    #[serde(default)]
    pub include_crm: bool,

    /// Which calendar events to search. Defaults to `own`: events on the
    /// caller's own and delegated calendars. `shared_with_you` searches only
    /// events shared with a channel the caller belongs to that are on none of
    /// their calendars.
    #[serde(default)]
    pub calendar_event_scope: CalendarEventSearchScope,

    /// How a query of several terms matches document content. Defaults to
    /// `all`, the strict AND that AI tools and the SDK rely on; the web
    /// app's Search view asks for `dynamic`.
    #[serde(default)]
    #[schemars(skip)]
    pub term_matching: TermMatching,

    #[schemars(skip)]
    pub collapse: Option<bool>,

    /// The IANA time zone (such as `America/New_York`) the query's typed
    /// dates are read in: `after:2017/06/01` starts at that day's midnight
    /// there, and `newer_than:1m` counts a month back on its calendar.
    /// Defaults to UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

/// Whether a [FileAssociation] is indexed by the search processing service.
pub fn is_searchable_association(assoc: &FileAssociation) -> bool {
    matches!(
        assoc,
        FileAssociation::Pdf(_)
            | FileAssociation::Write(_)
            | FileAssociation::Code(_)
            | FileAssociation::Canvas(_)
            | FileAssociation::Md(_)
    )
}

/// Whether documents of a file type have their content indexed by the search
/// processing service: the searchable associations, and the design files the
/// native engines read - Figma designs, Photoshop documents, and Illustrator
/// documents - while other vector files are not.
pub fn is_searchable_file_type(file_type: &FileType) -> bool {
    matches!(
        file_type,
        FileType::Fig | FileType::Psd | FileType::Psb | FileType::Ai
    ) || is_searchable_association(&file_type.macro_app_path())
}

/// Converted entity filters for the search service.
/// Determines which entity types to include based on NIL UUID exclusion
/// and expands file association prefixes (e.g. `assoc:code`) to concrete extensions.
#[derive(Debug, Clone)]
pub struct SearchEntityFilters {
    /// Whether to include folded agent sessions.
    pub should_include_agent_sessions: bool,
    /// Agent-session filters.
    pub agent_session_filters: item_filters::AgentSessionFilters,
    /// Whether to include documents in search results
    pub should_include_documents: bool,
    /// Whether to include chats in search results
    pub should_include_chats: bool,
    /// Whether to include emails in search results
    pub should_include_emails: bool,
    /// Whether to include channels in search results
    pub should_include_channels: bool,
    /// Whether to include projects in search results
    pub should_include_projects: bool,
    /// Whether to include call records in search results
    pub should_include_call_records: bool,
    /// Whether to include calendar events in search results
    pub should_include_calendar_events: bool,
    /// Document filters with file associations expanded
    pub document_filters: DocumentFilters,
    /// Chat filters
    pub chat_filters: ChatFilters,
    /// Email filters
    pub email_filters: EmailFilters,
    /// Channel filters
    pub channel_filters: ChannelFilters,
    /// Project filters
    pub project_filters: ProjectFilters,
    /// Call filters
    pub call_filters: CallFilters,
    /// Calendar event filters
    pub calendar_event_filters: CalendarEventFilters,
}

fn contains_nil_uuid(ids: &[String]) -> bool {
    ids.iter().any(|id| id == NIL_UUID)
}

fn strip_nil_uuids(ids: &mut Vec<String>) {
    ids.retain(|id| id != NIL_UUID);
}

/// Resolve file type strings to concrete extensions for search, dropping
/// non-searchable types. Handles both plain extensions (`"md"`) and `assoc:*`
/// prefixes (`"assoc:code"`).
fn expand_file_types_for_search(file_types: Vec<String>) -> Vec<String> {
    file_types
        .iter()
        .flat_map(|ft| resolve_file_types(ft))
        .filter(is_searchable_file_type)
        .map(|ty| ty.as_str().to_string())
        .collect()
}

impl From<EntityFilters> for SearchEntityFilters {
    fn from(filters: EntityFilters) -> Self {
        let mut agent_session_filters = filters.agent_session_filters;
        let should_include_agent_sessions = (agent_session_filters.include
            || !agent_session_filters.ids.is_empty()
            || !agent_session_filters.owners.is_empty())
            && !contains_nil_uuid(&agent_session_filters.ids);
        strip_nil_uuids(&mut agent_session_filters.ids);
        let mut document_filters = filters.document_filters;
        let mut chat_filters = filters.chat_filters;
        let mut email_filters = filters.email_filters;
        let mut channel_filters = filters.channel_filters;
        let mut project_filters = filters.project_filters;
        let mut call_filters = filters.call_filters;
        let mut calendar_event_filters = filters.calendar_event_filters;

        let should_include_documents = !contains_nil_uuid(&document_filters.document_ids);
        let should_include_chats = !contains_nil_uuid(&chat_filters.chat_ids);
        let should_include_emails = !contains_nil_uuid(&email_filters.email_thread_ids);
        let should_include_channels = !contains_nil_uuid(&channel_filters.channel_ids);
        let should_include_projects = !contains_nil_uuid(&project_filters.project_ids);
        // Either id list holding the nil id excludes calls; the web app's shared
        // filters mark calls with `call_ids`, older callers with `channel_ids`.
        let should_include_call_records = !contains_nil_uuid(&call_filters.channel_ids)
            && !contains_nil_uuid(&call_filters.call_ids);
        let should_include_calendar_events =
            !contains_nil_uuid(&calendar_event_filters.calendar_event_ids);

        strip_nil_uuids(&mut document_filters.document_ids);
        strip_nil_uuids(&mut chat_filters.chat_ids);
        strip_nil_uuids(&mut email_filters.email_thread_ids);
        strip_nil_uuids(&mut email_filters.recipients);
        strip_nil_uuids(&mut channel_filters.channel_ids);
        strip_nil_uuids(&mut project_filters.project_ids);
        strip_nil_uuids(&mut call_filters.channel_ids);
        strip_nil_uuids(&mut call_filters.call_ids);
        strip_nil_uuids(&mut calendar_event_filters.calendar_event_ids);

        document_filters.file_types = expand_file_types_for_search(document_filters.file_types);

        Self {
            should_include_agent_sessions,
            agent_session_filters,
            should_include_documents,
            should_include_chats,
            should_include_emails,
            should_include_channels,
            should_include_projects,
            should_include_call_records,
            should_include_calendar_events,
            document_filters,
            chat_filters,
            email_filters,
            channel_filters,
            project_filters,
            call_filters,
            calendar_event_filters,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum UnifiedSearchResponseItem {
    Document(DocumentSearchResponseItemWithMetadata),
    Chat(ChatSearchResponseItemWithMetadata),
    Email(EmailSearchResponseItemWithMetadata),
    ChannelMessage(ChannelMessageSearchResponseItem),
    Channel(ChannelNameSearchResponseItem),
    Project(ProjectSearchResponseItemWithMetadata),
    Call(CallRecordSearchResponseItemWithMetadata),
    Company(crate::crm_company::CrmCompanySearchResponseItem),
    CalendarEvent(crate::calendar_event::CalendarEventSearchResponseItemWithMetadata),
    AgentSession(crate::agent_session::AgentSessionSearchResponseItem),
}

impl UnifiedSearchResponseItem {
    pub fn entity_id(&self) -> Uuid {
        match self {
            Self::AgentSession(item) => item.id,
            Self::Document(item) => item.extra.id,
            Self::Chat(item) => item.extra.id,
            Self::Email(item) => item.extra.id,
            Self::ChannelMessage(item) => item.channel_id,
            Self::Channel(item) => item.channel_id,
            Self::Project(item) => item.extra.id,
            Self::Call(item) => item.extra.id,
            Self::Company(item) => item.id,
            Self::CalendarEvent(item) => item.extra.id,
        }
    }
    /// Get the updated_at timestamp for each item
    pub fn updated_at(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::AgentSession(item) => Some(item.updated_at),
            Self::Document(item) => item.metadata.as_ref().map(|m| m.updated_at),
            Self::Chat(item) => item.metadata.as_ref().map(|m| m.updated_at),
            Self::Email(item) => Some(item.updated_at),
            Self::ChannelMessage(item) => Some(item.updated_at),
            Self::Channel(item) => item.metadata.as_ref().map(|metadata| metadata.updated_at),
            Self::Project(item) => item.metadata.as_ref().map(|m| m.updated_at),
            Self::Call(item) => item.metadata.as_ref().map(|m| m.updated_at),
            Self::Company(item) => Some(item.updated_at),
            Self::CalendarEvent(item) => item.metadata.as_ref().map(|m| m.updated_at),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema, Default)]
pub struct UnifiedSearchResponse {
    /// The search results
    pub results: Vec<UnifiedSearchResponseItem>,
    /// The next cursor to use for paginating results
    pub next_cursor: Option<String>,
    /// The email filters the query's typed operators (`subject:`, `in:`,
    /// `after:` and the rest) became, each date as the instant it bounds.
    /// Absent when the query typed none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_filters: Option<item_filters::EmailFilters>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum SimpleUnifiedSearchResponseBaseItem<T> {
    Document(SimpleDocumentSearchResponseBaseItem<T>),
    Chat(SimpleChatSearchResponseBaseItem<T>),
    Email(SimpleEmailSearchResponseBaseItem<T>),
    Channel(SimpleChannelSearchReponseBaseItem<T>),
    Project(SimpleProjectSearchResponseBaseItem<T>),
    Call(SimpleCallRecordSearchResponseBaseItem<T>),
    CalendarEvent(crate::calendar_event::SimpleCalendarEventSearchResponseBaseItem<T>),
}

pub type SimpleUnifiedSearchResponseItem =
    SimpleUnifiedSearchResponseBaseItem<crate::HumanReadableTimestamp>;

#[derive(Debug, Serialize, Deserialize, ToSchema, Default)]
pub struct SimpleUnifiedSearchBaseResponse<T> {
    pub results: Vec<SimpleUnifiedSearchResponseBaseItem<T>>,
}

pub type SimpleUnifiedSearchResponse =
    SimpleUnifiedSearchBaseResponse<crate::HumanReadableTimestamp>;

#[cfg(test)]
mod test;
