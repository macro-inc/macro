//! ListEntities tool for browsing workspace items.

use ai_toolset::{AsyncTool, RequestContext, ServiceContext, ToolCallError, ToolResult};
use ai_toolset::{ToolAnnotated, ToolAnnotations};
use async_trait::async_trait;
use filter_ast::Expr;
use item_filters::{
    SharedEmailFilter,
    ast::{
        EntityFilterAst, LiteralTree,
        agent_session::AgentSessionLiteral,
        calendar_event::CalendarEventLiteral,
        call::CallLiteral,
        channel::{ChannelLiteral, ChannelThreadLiteral},
        chat::ChatLiteral,
        crm_company::CrmCompanyLiteral,
        document::DocumentLiteral,
        email::EmailLiteral,
        foreign_entity::ForeignEntityLiteral,
        project::ProjectLiteral,
        properties::{PropertiesLiteral, PropertyMatchValue},
    },
};
use pagination_types::{SimpleSortMethod, TypeEraseCursor};
use properties_types::DataType;
use properties_types::service::property_value::PropertyValue;
use properties_types::service::tag_sets::{AppliedTag, CallerTagSets, TagFilter, TagMatch};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use soup_core::{
    models::{
        EnrichedSoupItem, SoupPropertiesField, SoupQuery, SoupRequest, SoupSortDirection, SoupType,
    },
    ports::SoupService,
};
use soup_types::{
    SoupProperty, agent_session::AgentSessionArchiveCause, document::SoupDocumentSubType,
    item::SoupItem,
};
use uuid::Uuid;
use {email_core::models::PreviewView, email_core::ports::EmailService};

use cowlike::CowLike;
use std::collections::HashMap;
use std::sync::Arc;

use super::SoupToolContext;

/// Internal limit for results - not exposed to agents
const RESULT_LIMIT: u16 = 50;
const MAX_RESULT_LIMIT: u16 = 500;

/// Sort order for the list entities AI tool.
#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SortBy {
    /// Sort by most recently viewed.
    RecentlyViewed,
    /// Sort by most recently updated.
    #[default]
    RecentlyUpdated,
    /// Sort by most recently created.
    RecentlyCreated,
}

impl From<SortBy> for SimpleSortMethod {
    fn from(sort: SortBy) -> Self {
        match sort {
            SortBy::RecentlyViewed => SimpleSortMethod::ViewedAt,
            SortBy::RecentlyUpdated => SimpleSortMethod::UpdatedAt,
            SortBy::RecentlyCreated => SimpleSortMethod::CreatedAt,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EmailPreset {
    Signal,
}

impl EmailPreset {
    fn filter(self) -> Expr<EmailLiteral> {
        match self {
            EmailPreset::Signal => Expr::and(
                Expr::val(EmailLiteral::Importance(true)),
                Expr::val(EmailLiteral::Shared(SharedEmailFilter::Exclude)),
            ),
        }
    }
}

/// Entity types that can be returned by the list entities AI tool.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    /// Calendar event.
    CalendarEvent,
    /// Macro document.
    Document,
    /// Agent session conversation.
    AgentSession,
    /// Macro project.
    Project,
    /// Email thread.
    Email,
    /// Chat channel.
    Channel,
    /// Chat channel thread.
    ChannelThread,
    /// Call record.
    Call,
    /// Foreign entity record.
    ForeignEntity,
}

/// Who or what archived an agent session.
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SessionArchiveCause {
    /// A person archived it.
    User,
    /// Its pull requests merged.
    PullRequestMerged,
    /// Its runtime session was closed.
    RuntimeClosed,
}

impl From<AgentSessionArchiveCause> for SessionArchiveCause {
    fn from(cause: AgentSessionArchiveCause) -> Self {
        match cause {
            AgentSessionArchiveCause::User => Self::User,
            AgentSessionArchiveCause::PullRequestMerged => Self::PullRequestMerged,
            AgentSessionArchiveCause::RuntimeClosed => Self::RuntimeClosed,
        }
    }
}

/// Item returned by the list entities AI tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum EntityItem {
    /// Canonical calendar event item.
    #[serde(rename_all = "camelCase")]
    CalendarEvent {
        /// Calendar event id.
        id: Uuid,
        /// Event title.
        title: String,
        /// Event status.
        status: String,
        /// Optional location.
        location: Option<String>,
        /// Optional conference join URL.
        conference_url: Option<String>,
        /// Which conferencing system backs the join URL.
        conference_provider: Option<String>,
        /// Canonical timed or all-day span.
        time: serde_json::Value,
        /// Tags on the event visible to the user.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<AppliedTag>,
    },
    /// Macro document item.
    #[serde(rename_all = "camelCase")]
    Document {
        /// Document id.
        id: Uuid,
        /// Document name.
        name: String,
        /// The document's file type (e.g. md, pdf, docx), when known.
        #[serde(skip_serializing_if = "Option::is_none")]
        file_type: Option<String>,
        /// The document's sub type: "task" for Macro tasks, "snippet" for snippets,
        /// "skill" for skills, "initiative_description" for an initiative's description.
        #[serde(skip_serializing_if = "Option::is_none")]
        sub_type: Option<String>,
        /// Tags on the document visible to the user.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<AppliedTag>,
    },
    /// Agent session, including its current runtime state.
    #[serde(rename_all = "camelCase")]
    AgentSession {
        /// Session id for ReadAgentSession and session actions.
        id: Uuid,
        /// Session title.
        name: String,
        /// Owner's principal id.
        owner_id: String,
        /// Agent persona id.
        bot_id: Uuid,
        /// Who or what archived the session; absent while it is active.
        #[serde(skip_serializing_if = "Option::is_none")]
        archived_by: Option<SessionArchiveCause>,
        /// Runtime connection status.
        status: String,
        /// Latest turn state, when available.
        turn_state: Option<String>,
        /// Selected repository, when present.
        repo_url: Option<String>,
    },
    /// Project item.
    #[serde(rename_all = "camelCase")]
    Project {
        /// Project id.
        id: Uuid,
        /// Project name.
        name: String,
        /// Tags on the project visible to the user.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<AppliedTag>,
    },
    /// Email thread item.
    #[serde(rename_all = "camelCase")]
    Email {
        /// Email thread id.
        id: Uuid,
        /// Email subject, when present.
        subject: Option<String>,
        /// Preview text from the thread's latest relevant message.
        snippet: Option<String>,
        /// Sender display name, when present.
        sender_name: Option<String>,
        /// Sender email address, when present.
        sender_email: Option<String>,
        /// Whether the thread currently belongs in the inbox.
        inbox_visible: bool,
        /// Whether the thread has been read.
        is_read: bool,
        /// Whether the thread contains a draft.
        is_draft: bool,
        /// Tags on the thread visible to the user.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<AppliedTag>,
    },
    /// Channel item.
    #[serde(rename_all = "camelCase")]
    Channel {
        /// Channel id.
        id: Uuid,
        /// Channel name, when present.
        name: Option<String>,
    },
    /// Channel thread item.
    #[serde(rename_all = "camelCase")]
    ChannelThread {
        /// Parent message id for the thread.
        id: Uuid,
        /// Channel id containing the thread.
        channel_id: Uuid,
    },
    /// Call record item.
    #[serde(rename_all = "camelCase")]
    Call {
        /// Call id.
        id: Uuid,
        /// User or actor that created the call.
        created_by: String,
        /// Tags on the call visible to the user.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tags: Vec<AppliedTag>,
    },
    /// Foreign entity item.
    #[serde(rename_all = "camelCase")]
    ForeignEntity {
        /// Foreign entity row id.
        id: Uuid,
        /// Provider-specific foreign entity id.
        foreign_entity_id: String,
        /// Provider/source name for the foreign entity.
        foreign_entity_source: String,
        /// Foreign entity metadata.
        metadata: serde_json::Value,
    },
}

impl EntityItem {
    pub(super) fn from_soup_item(
        item: SoupItem<SoupPropertiesField>,
        tag_map: &HashMap<Uuid, AppliedTag>,
    ) -> Self {
        match item {
            SoupItem::CalendarEvent(event) => EntityItem::CalendarEvent {
                id: event.id,
                title: event.title,
                status: event.status,
                location: event.location,
                conference_url: event.conference_url,
                conference_provider: event.conference_provider,
                time: serde_json::to_value(event.time).unwrap_or(serde_json::Value::Null),
                tags: resolve_applied_tags(&event.extra.properties, tag_map),
            },
            SoupItem::Document(doc) => EntityItem::Document {
                id: doc.id,
                sub_type: doc.sub_type.as_ref().map(|sub_type| {
                    match sub_type {
                        SoupDocumentSubType::Task { .. } => "task",
                        SoupDocumentSubType::Snippet {} => "snippet",
                        SoupDocumentSubType::Skill {} => "skill",
                        SoupDocumentSubType::InitiativeDescription {} => "initiative_description",
                    }
                    .to_string()
                }),
                file_type: doc.file_type,
                name: doc.name,
                tags: resolve_applied_tags(&doc.extra.properties, tag_map),
            },
            SoupItem::AgentSession(session) => EntityItem::AgentSession {
                id: session.id,
                name: session.name,
                owner_id: session.owner_id.to_string(),
                bot_id: session.bot_id,
                archived_by: session.archived_by.map(Into::into),
                status: session.status,
                turn_state: session.turn_state,
                repo_url: session.repo_url,
            },
            SoupItem::Project(project) => EntityItem::Project {
                id: project.id,
                name: project.name,
                tags: resolve_applied_tags(&project.extra.properties, tag_map),
            },
            SoupItem::EmailThread(thread) => EntityItem::Email {
                id: thread.thread.id,
                subject: thread.thread.name,
                snippet: thread.thread.snippet,
                sender_name: thread.thread.sender_name,
                sender_email: thread.thread.sender_email,
                inbox_visible: thread.thread.inbox_visible,
                is_read: thread.thread.is_read,
                is_draft: thread.thread.is_draft,
                tags: resolve_applied_tags(&thread.extra.properties, tag_map),
            },
            SoupItem::Channel(channel) => EntityItem::Channel {
                id: channel.channel.channel.id.0,
                name: channel.channel.channel.name.clone(),
            },
            SoupItem::ChannelThread(thread) => EntityItem::ChannelThread {
                id: thread.id,
                channel_id: thread.channel_id,
            },
            SoupItem::Call(record) => EntityItem::Call {
                id: record.call_id,
                created_by: record.created_by,
                tags: resolve_applied_tags(&record.extra.properties, tag_map),
            },
            // `entity_filter_ast` force-filters CrmCompany out —
            // kept loud here so a contract break is obvious, not silent.
            SoupItem::CrmContact(_) | SoupItem::CrmCompany(_) => {
                unreachable!("ListEntities tool does not surface CrmCompany rows")
            }
            SoupItem::Initiative(_) => {
                unreachable!("ListEntities tool does not surface Initiative rows")
            }
            SoupItem::Chat(_) => unreachable!("legacy chats are excluded from agent tools"),
            SoupItem::DatabaseRow(_) | SoupItem::Database(_) | SoupItem::Form(_) => {
                unreachable!("ListEntities tool does not surface databases, forms or their rows")
            }
            SoupItem::Harness(_) => {
                unreachable!("ListEntities tool does not surface runtimes")
            }
            SoupItem::Team(_) => {
                unreachable!("ListEntities tool does not surface teams")
            }
            SoupItem::ForeignEntity(foreign_entity) => EntityItem::ForeignEntity {
                id: foreign_entity.id,
                foreign_entity_id: foreign_entity.foreign_entity_id,
                foreign_entity_source: foreign_entity.foreign_entity_source,
                metadata: foreign_entity.metadata,
            },
        }
    }
}

/// Resolve an item's tag properties to labels via the caller's tag sets.
/// Option ids outside the caller's sets are dropped.
fn resolve_applied_tags(
    properties: &[SoupProperty],
    tag_map: &HashMap<Uuid, AppliedTag>,
) -> Vec<AppliedTag> {
    let mut tags: Vec<AppliedTag> = Vec::new();
    for property in properties {
        if property.definition.data_type != DataType::Tag {
            continue;
        }
        let Some(PropertyValue::SelectOption(option_ids)) = &property.value else {
            continue;
        };
        for option_id in option_ids {
            if let Some(tag) = tag_map.get(option_id)
                && !tags.contains(tag)
            {
                tags.push(tag.clone());
            }
        }
    }
    tags
}

/// True when any item carries a tag property that would need label resolution.
fn any_item_has_tags(items: &[EnrichedSoupItem]) -> bool {
    items.iter().any(|EnrichedSoupItem { item, .. }| {
        let properties = match item {
            SoupItem::Document(doc) => &doc.extra.properties,
            SoupItem::Chat(chat) => &chat.extra.properties,
            SoupItem::Project(project) => &project.extra.properties,
            SoupItem::Initiative(initiative) => &initiative.extra.properties,
            SoupItem::EmailThread(thread) => &thread.extra.properties,
            SoupItem::CalendarEvent(event) => &event.extra.properties,
            SoupItem::CrmCompany(company) => &company.extra.properties,
            SoupItem::Channel(_)
            | SoupItem::ChannelThread(_)
            | SoupItem::Call(_)
            | SoupItem::CrmContact(_)
            | SoupItem::ForeignEntity(_)
            | SoupItem::AgentSession(_)
            | SoupItem::DatabaseRow(_)
            | SoupItem::Database(_)
            | SoupItem::Form(_)
            | SoupItem::Harness(_)
            | SoupItem::Team(_) => return false,
        };
        properties
            .iter()
            .any(|p| p.definition.data_type == DataType::Tag)
    })
}

/// Response returned by the list entities AI tool.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ListEntitiesResponse {
    /// Items returned for the request.
    pub items: Vec<EntityItem>,
    /// Human-readable summary of the returned items.
    pub summary: String,
}

/// AI tool request for browsing workspace entities through soup.
#[derive(Debug, Deserialize, JsonSchema, Clone, Default)]
#[serde(rename_all = "camelCase")]
#[schemars(
    title = "ListEntities",
    description = "Browse the user's Macro workspace to see recent items they have access to. Returns Macro documents, agent sessions, projects, emails, chat channels, call records, and foreign entities. Use this to get an overview of what the user has been working on or to find items by type. Start here for activity-summary questions such as \"what happened today\", \"what's going on\", \"catch me up\", or \"what happened in standup today\"; apply precise time, type, channel, or mailbox filters when the user gives that scope. For Macro task requests such as \"list my tasks\", \"tasks assigned to me\", or \"tasks I completed yesterday\", prefer this tool over external task trackers such as Linear unless the user explicitly asks for Linear. Macro tasks are document items with df subtype {\"l\":{\"dst\":\"task\"}} and includeTypes [\"document\"]. Filter task Status and Assignees through propf using entity_type TASK: Status property 00000001-0000-0000-0000-000000000002, filtered by status group (backlog, unstarted, started, completed, canceled) so every status in the group matches, built-in or custom; Assignees property 00000001-0000-0000-0000-000000000001. The current user's assignee entity id is their Macro user id, usually macro|<their email address from context>. For \"completed yesterday\", combine status group completed, assigned-to-me, and a df updatedAt yesterday window with ua gte/lt ISO timestamps. Returned documents, projects, emails, and call records include the tags visible to the user as {label, scope} pairs. To filter by tag (e.g. \"my items tagged bug-report\"), pass the tag labels in the tags argument — ListTags shows which tags exist. For finding specific items by name or content, use the search tool instead."
)]
pub struct ListEntities {
    /// Filter returned items to specific item types.
    #[schemars(
        description = "Filter returned items to specific item types. If not provided, returns all types. Example: [\"document\", \"email\"] returns only documents and emails. Macro tasks are returned as document items, so use includeTypes=[\"document\"] with df subtype task for task requests. This is folded into the AST and applied as part of cursor-level filtering."
    )]
    #[serde(default)]
    pub include_types: Option<Vec<ItemType>>,

    /// Restrict results to the user's favorites.
    #[schemars(
        description = "Only return items the user has favorited (starred). Use for requests like \"my favorites\" or \"what have I starred\". Combine with includeTypes and the other filters as usual. Favorite or unfavorite an item with SetFavorite."
    )]
    #[serde(default)]
    pub favorites_only: bool,

    /// Sort order for returned items.
    #[schemars(
        description = "How to sort results: recently_viewed, recently_updated (default to this), or recently_created. Use recently_updated for updated_at-style soup results."
    )]
    #[serde(default)]
    pub sort_by: SortBy,

    /// Document entity AST filter.
    #[schemars(
        description = "Full soup AST document filter (df). Use the same shape as /items/soup/ast, e.g. {\"l\":{\"id\":\"...\"}}. For Macro tasks, use {\"l\":{\"dst\":\"task\"}}; for skills, {\"l\":{\"dst\":\"skill\"}}. For \"completed yesterday\", AND the task subtype with updatedAt bounds, e.g. {\"&\":[{\"l\":{\"dst\":\"task\"}},{\"&\":[{\"l\":{\"ua\":{\"gte\":\"<start>\"}}},{\"l\":{\"ua\":{\"lt\":\"<end>\"}}}]}]} using ISO timestamps. A range may also be one literal: {\"l\":{\"ua\":{\"gte\":\"<start>\",\"lt\":\"<end>\"}}}; ca (createdAt) and ua take gt/gte/lt/lte.",
        with = "Option<serde_json::Value>"
    )]
    #[serde(
        default,
        rename = "df",
        deserialize_with = "item_filters::ast::date::deserialize_date_range_tree"
    )]
    pub document_filter: LiteralTree<DocumentLiteral>,

    /// Project entity AST filter.
    #[schemars(
        description = "Full soup AST project filter (pf). Filter by createdAt (ca) or updatedAt (ua) with gt/gte/lt/lte ISO timestamps, e.g. {\"l\":{\"ua\":{\"gte\":\"<start>\",\"lt\":\"<end>\"}}}.",
        with = "Option<serde_json::Value>"
    )]
    #[serde(
        default,
        rename = "pf",
        deserialize_with = "item_filters::ast::date::deserialize_date_range_tree"
    )]
    pub project_filter: LiteralTree<ProjectLiteral>,

    /// Agent-session AST filter; omit to include accessible standalone sessions.
    #[schemars(
        description = "Agent-session filter (asf): use {\"l\":{\"id\":\"<session UUID>\"}} for a session, or {\"l\":{\"o\":\"macro|email@example.com\"}} for an owner.",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "asf")]
    pub agent_session_filter: LiteralTree<AgentSessionLiteral>,

    /// High-level email filter preset.
    #[schemars(
        description = "High-level email filter preset. Use \"signal\" for signal emails. Signal emails and important emails are synonymous: if the user asks for important emails, use emailPreset=\"signal\". This expands to the email AST {\"&\":[{\"l\":{\"Importance\":true}},{\"l\":{\"Shared\":\"exclude\"}}]} and defaults results to emails if includeTypes is omitted."
    )]
    #[serde(default)]
    pub email_preset: Option<EmailPreset>,

    /// Email entity AST filter.
    #[schemars(
        description = "Advanced full soup AST email filter (ef). Prefer emailPreset=\"signal\" for common requests. Signal emails and important emails are synonymous; they use {\"&\":[{\"l\":{\"Importance\":true}},{\"l\":{\"Shared\":\"exclude\"}}]}. Supports filtering by thread timestamp: {\"l\":{\"ca\":{\"gte\":\"<start>\"}}} matches created_at, {\"l\":{\"ua\":{\"gte\":\"<start>\",\"lt\":\"<end>\"}}} matches updated_at, using ISO timestamps with gt/lt/gte/lte comparators. For \"emails from the last 7 days\", AND a ua (or ca) gte bound set to 7 days before now, e.g. {\"l\":{\"ua\":{\"gte\":\"<7-days-ago-ISO>\"}}}.",
        with = "Option<serde_json::Value>"
    )]
    #[serde(
        default,
        rename = "ef",
        deserialize_with = "item_filters::ast::date::deserialize_date_range_tree"
    )]
    pub email_filter: LiteralTree<EmailLiteral>,

    /// Channel entity AST filter.
    #[schemars(
        description = "Full soup AST channel filter (chanf).",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "chanf")]
    pub channel_filter: LiteralTree<ChannelLiteral>,

    /// Channel thread entity AST filter.
    #[schemars(
        description = "Full soup AST channel thread filter (cthf).",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "cthf")]
    pub channel_thread_filter: LiteralTree<ChannelThreadLiteral>,

    /// Call entity AST filter.
    #[schemars(
        description = "Full soup AST call filter (callf).",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "callf")]
    pub call_filter: LiteralTree<CallLiteral>,

    /// Foreign entity AST filter.
    #[schemars(
        description = "Full soup AST foreign entity filter (fef).",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "fef")]
    pub foreign_entity_filter: LiteralTree<ForeignEntityLiteral>,

    /// Entity property AST filter.
    #[schemars(
        description = "Full soup AST property filter (propf). Use this for Macro task Status, Assignees, Priority, and other entity properties. For completed tasks, filter the Status group: {\"l\":{\"pd\":\"00000001-0000-0000-0000-000000000002\",\"et\":\"TASK\",\"v\":{\"og\":\"completed\"}}}; groups are backlog, unstarted, started, completed and canceled, and match every status in them. {\"so\":<option id>} matches one option. For tasks assigned to the current user: {\"l\":{\"pd\":\"00000001-0000-0000-0000-000000000001\",\"et\":\"TASK\",\"v\":{\"er\":\"macro|user@example.com\"}}}. Combine both with &: {\"&\":[statusCompleted, assignedToMe]}. Prefer this over Linear tools for unqualified task requests.",
        with = "Option<serde_json::Value>"
    )]
    #[serde(default, rename = "propf")]
    pub properties_filter: LiteralTree<PropertiesLiteral>,

    /// Mailbox view used to hydrate email previews.
    #[schemars(description = "\
Which mailbox view to hydrate previews from for email results. Valid values: inbox \
(default), sent, drafts, starred, all, important, other, or user:<label>.\n\
\n\
When the user asks about signal or important emails, use emailView=\"inbox\" together \
with emailPreset=\"signal\" — do not set emailView=\"important\" in that case. Only \
override the default when the user explicitly asks for a specific mailbox or label view \
(e.g. \"sent\", \"drafts\", \"my Foo label\").")]
    #[serde(default, rename = "emailView")]
    pub email_view: Option<String>,

    /// Restrict email results to a single connected inbox.
    #[schemars(description = "\
Restrict email results to a single connected inbox, given as that inbox's email address. Omit \
to span every inbox the user can access (their own plus any delegated to them). Only set this \
when the user scopes the request to a specific mailbox (e.g. \"my work inbox\", \"the shared \
inbox\"); call ListInboxes first to get the exact address. Only affects email results.")]
    #[serde(default)]
    pub inbox: Option<String>,

    /// Filter results to items carrying these tags.
    #[schemars(description = "\
Filter results to items carrying the given tags — any of them by default, every one of them \
with tagsMatch=\"all\". Each entry names a tag by its label, matched case-insensitively \
against the user's own tags; only set scope (\"personal\" or \"team\") when the user \
distinguishes between their personal and team tags. An unknown label fails with the list of \
available tags — call ListTags first when unsure what tags exist. Only taggable items \
(documents, tasks, projects, emails, call records) can match a tag filter. Prefer \
this over hand-building a propf filter for tags.")]
    #[serde(default)]
    pub tags: Option<Vec<TagFilter>>,

    /// How multiple entries in `tags` combine.
    #[schemars(description = "\
How multiple entries in tags combine: \"any\" (the default) returns items carrying at least \
one of the tags, \"all\" returns only items carrying every one of them. With \"all\", a label \
that exists in both the personal and team sets is ambiguous — set scope on that entry to pick \
one. Ignored unless tags is set.")]
    #[serde(default)]
    pub tags_match: TagMatch,

    /// Maximum number of items to return.
    #[schemars(description = "Maximum number of items to return. Defaults to 50; max 500.")]
    #[serde(default)]
    pub limit: Option<u16>,
}

impl ListEntities {
    pub(super) fn entity_filter_ast(
        &self,
        tag_filter: Option<Expr<PropertiesLiteral>>,
    ) -> EntityFilterAst {
        // A resolved tag filter ANDs with any explicit propf tree.
        let properties_filter = match (self.properties_filter.clone(), tag_filter) {
            (Some(existing), Some(tags)) => Some(Arc::new(Expr::and((*existing).clone(), tags))),
            (None, Some(tags)) => Some(Arc::new(tags)),
            (existing, None) => existing,
        };

        let ast = EntityFilterAst {
            favorites_only: self.favorites_only.then_some(true),
            crm_association: None,
            calendar_event_filter: None,
            document_filter: self.document_filter.clone(),
            project_filter: self.project_filter.clone(),
            chat_filter: Some(Arc::new(Expr::val(ChatLiteral::ChatId(Uuid::nil())))),
            // Toolset doesn't (yet) expose CRM scope; the tool surface stays
            // per-link unless we add explicit fields for it.
            email_filter: item_filters::ast::EmailFilterAst {
                tree: match self.email_preset {
                    Some(preset) => Some(Arc::new(preset.filter())),
                    None => self.email_filter.clone(),
                },
                crm_scope: None,
            },
            channel_filter: self.channel_filter.clone(),
            channel_thread_filter: self.channel_thread_filter.clone(),
            call_filter: self.call_filter.clone(),
            // CrmCompany not in the tool surface — force-filter so the
            // AI never sees one.
            crm_company_filter: Some(Arc::new(Expr::val(CrmCompanyLiteral::Id(Uuid::nil())))),
            crm_contact_filter: None,
            foreign_entity_filter: self.foreign_entity_filter.clone(),
            github_pull_request_filter: None,
            agent_session_filter: self
                .agent_session_filter
                .clone()
                .or_else(|| Some(Arc::new(Expr::val(AgentSessionLiteral::Include)))),
            initiative_filter: None,
            // Database rows are opt-in as well; the tool never names a table.
            database_row_filter: None,
            database_filter: None,
            form_filter: None,
            properties_filter,
        };

        self.apply_include_types_to_ast(ast)
    }

    fn tag_filters(&self) -> &[TagFilter] {
        self.tags.as_deref().unwrap_or_default()
    }

    fn apply_include_types_to_ast(&self, ast: EntityFilterAst) -> EntityFilterAst {
        let Some(include_types) = self
            .effective_include_types()
            .filter(|types| !types.is_empty())
        else {
            return ast;
        };

        EntityFilterAst {
            favorites_only: ast.favorites_only,
            crm_association: ast.crm_association,
            calendar_event_filter: if include_types.contains(&ItemType::CalendarEvent) {
                ast.calendar_event_filter
            } else {
                Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil()))))
            },
            document_filter: if include_types.contains(&ItemType::Document) {
                ast.document_filter
            } else {
                Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil()))))
            },
            project_filter: if include_types.contains(&ItemType::Project) {
                ast.project_filter
            } else {
                Some(Arc::new(Expr::val(ProjectLiteral::ProjectId(Uuid::nil()))))
            },
            chat_filter: ast.chat_filter,
            email_filter: if include_types.contains(&ItemType::Email) {
                ast.email_filter
            } else {
                item_filters::ast::EmailFilterAst {
                    tree: Some(Arc::new(Expr::val(EmailLiteral::ThreadId(Uuid::nil())))),
                    crm_scope: None,
                }
            },
            channel_filter: if include_types.contains(&ItemType::Channel) {
                ast.channel_filter
            } else {
                Some(Arc::new(Expr::val(ChannelLiteral::ChannelId(Uuid::nil()))))
            },
            channel_thread_filter: if include_types.contains(&ItemType::ChannelThread) {
                ast.channel_thread_filter
            } else {
                Some(Arc::new(Expr::val(ChannelThreadLiteral::ThreadId(
                    Uuid::nil(),
                ))))
            },
            call_filter: if include_types.contains(&ItemType::Call) {
                ast.call_filter
            } else {
                Some(Arc::new(Expr::val(CallLiteral::CallId(Uuid::nil()))))
            },
            // Preserve the upstream nil filter — no ItemType::CrmCompany
            // to toggle against.
            crm_company_filter: ast.crm_company_filter,
            crm_contact_filter: None,
            foreign_entity_filter: if include_types.contains(&ItemType::ForeignEntity) {
                ast.foreign_entity_filter
            } else {
                Some(Arc::new(Expr::val(ForeignEntityLiteral::Id(Uuid::nil()))))
            },
            github_pull_request_filter: None,
            agent_session_filter: if include_types.contains(&ItemType::AgentSession) {
                ast.agent_session_filter
            } else {
                None
            },
            initiative_filter: None,
            database_row_filter: None,
            database_filter: None,
            form_filter: None,
            properties_filter: ast.properties_filter,
        }
    }

    pub(super) fn email_view(&self) -> ToolResult<PreviewView> {
        self.email_view
            .as_deref()
            .map(|view| view.parse::<PreviewView>())
            .transpose()
            .map(|view| view.unwrap_or_default())
            .map_err(|e| ToolCallError {
                description: format!("Invalid emailView: {e}"),
                internal_error: anyhow::anyhow!(e),
            })
    }

    pub(super) fn effective_include_types(&self) -> Option<Vec<ItemType>> {
        self.include_types
            .clone()
            .or_else(|| self.email_preset.is_some().then_some(vec![ItemType::Email]))
    }
}

impl ToolAnnotated for ListEntities {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Browse workspace");
}

#[async_trait]
impl<T, E> AsyncTool<SoupToolContext<T, E>> for ListEntities
where
    T: SoupService,
    E: EmailService,
{
    type Output = ListEntitiesResponse;

    #[tracing::instrument(skip_all, fields(user_id=?request_context.user_id), err)]
    async fn call(
        &self,
        service_context: ServiceContext<SoupToolContext<T, E>>,
        request_context: RequestContext,
    ) -> ToolResult<Self::Output> {
        tracing::info!(params=?self, "List entities");

        let sort_method = SimpleSortMethod::from(self.sort_by);

        // Resolve tag filters against the caller's tag sets before querying,
        // so an unknown label fails loudly with the available tags.
        let mut tag_sets: Option<CallerTagSets> = None;
        let tag_filter_expr = if self.tag_filters().is_empty() {
            None
        } else {
            let sets = fetch_caller_tag_sets(&service_context, &request_context).await?;
            // In all mode every filter must name exactly one tag — expanding
            // an unscoped label across scopes would AND both variants in.
            let resolved = match self.tags_match {
                TagMatch::Any => {
                    sets.resolve_filters(self.tag_filters())
                        .map_err(|e| ToolCallError {
                            description: e.to_string(),
                            internal_error: anyhow::anyhow!(e),
                        })?
                }
                TagMatch::All => sets
                    .resolve_filters_unique(self.tag_filters())
                    .map_err(|e| ToolCallError {
                        description: e.to_string(),
                        internal_error: anyhow::anyhow!(e),
                    })?,
            };
            // Each resolved option becomes its own literal; the match mode
            // picks how they combine (any = OR, all = AND across the item's
            // tag properties, which may span definitions).
            let combine = match self.tags_match {
                TagMatch::Any => Expr::or,
                TagMatch::All => Expr::and,
            };
            let expr = resolved
                .into_iter()
                .map(|option| {
                    Expr::val(PropertiesLiteral {
                        property_definition_id: option.definition_id,
                        entity_type: None,
                        value: PropertyMatchValue::SelectOption(option.option_id),
                    })
                })
                .reduce(combine);
            tag_sets = Some(sets);
            expr
        };

        let filters = self.entity_filter_ast(tag_filter_expr);
        let email_preview_view = self.email_view()?;
        let limit = self
            .limit
            .unwrap_or(RESULT_LIMIT)
            .clamp(1, MAX_RESULT_LIMIT);

        let inboxes = service_context
            .email_service
            .get_inboxes_for_macro_id(request_context.user_id.copied())
            .await
            .map_err(|e| ToolCallError {
                description: format!("Failed to resolve email links: {e}"),
                internal_error: e.into(),
            })?;

        // An explicit inbox selector narrows to that one link; it's resolved
        // against the accessible set so a caller can't scope to an inbox they
        // don't have (soup trusts link_ids without an independent check).
        let link_ids: Vec<uuid::Uuid> = match self
            .inbox
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(inbox) => {
                let caller_macro_id = request_context.user_id.to_string();
                let link = email_inbound::toolset::resolve_inbox_selector(
                    &inboxes,
                    &caller_macro_id,
                    Some(inbox),
                )?;
                vec![link.id]
            }
            None => inboxes.iter().map(|link| link.id).collect(),
        };

        let result = service_context
            .service
            .get_user_soup_with_properties(
                SoupRequest {
                    soup_type: SoupType::Expanded,
                    limit,
                    cursor: SoupQuery::new_sort_simple(sort_method, filters),
                    // The tool has no ascending mode; newest first as before.
                    sort_direction: SoupSortDirection::default(),
                    user: request_context.user_id.clone(),
                    email_preview_view,
                    link_ids,
                },
                None,
            )
            .await
            .map_err(|e| ToolCallError {
                description: format!("Failed to list entities: {e}"),
                internal_error: e.into(),
            })?;

        let paginated = result.type_erase();
        let has_more = paginated.next_cursor.is_some();

        // Fetch tag sets lazily: only when a returned item actually carries a
        // tag property and the filter path didn't already fetch them.
        if tag_sets.is_none() && any_item_has_tags(&paginated.items) {
            tag_sets = Some(fetch_caller_tag_sets(&service_context, &request_context).await?);
        }
        let tag_map = tag_sets
            .map(|sets| sets.applied_tag_by_option_id())
            .unwrap_or_default();

        let items: Vec<EntityItem> = paginated
            .items
            .into_iter()
            .map(|EnrichedSoupItem { item, .. }| EntityItem::from_soup_item(item, &tag_map))
            .collect();

        // Build summary
        let summary = build_summary(&items, has_more, &self.effective_include_types());

        Ok(ListEntitiesResponse { items, summary })
    }
}

async fn fetch_caller_tag_sets<T, E>(
    service_context: &ServiceContext<SoupToolContext<T, E>>,
    request_context: &RequestContext,
) -> ToolResult<CallerTagSets>
where
    T: SoupService,
    E: EmailService,
{
    let definitions = service_context
        .service
        .caller_tag_sets(request_context.user_id.copied())
        .await
        .map_err(|e| ToolCallError {
            description: format!("Failed to resolve the user's tags: {e}"),
            internal_error: e.into(),
        })?;
    Ok(CallerTagSets::new(definitions))
}

pub(super) fn build_summary(
    items: &[EntityItem],
    has_more: bool,
    filter: &Option<Vec<ItemType>>,
) -> String {
    if items.is_empty() {
        return match filter {
            Some(types) if !types.is_empty() => {
                "No items found matching the specified types.".to_string()
            }
            _ => "No items found in workspace.".to_string(),
        };
    }

    // Count by type
    let mut docs = 0;
    let mut sessions = 0;
    let mut projects = 0;
    let mut emails = 0;
    let mut channels = 0;
    let mut channel_threads = 0;
    let mut call_records = 0;
    let mut calendar_events = 0;
    let mut foreign_entities = 0;

    for item in items {
        match item {
            EntityItem::Document { .. } => docs += 1,
            EntityItem::AgentSession { .. } => sessions += 1,
            EntityItem::Project { .. } => projects += 1,
            EntityItem::Email { .. } => emails += 1,
            EntityItem::Channel { .. } => channels += 1,
            EntityItem::ChannelThread { .. } => channel_threads += 1,
            EntityItem::Call { .. } => call_records += 1,
            EntityItem::CalendarEvent { .. } => calendar_events += 1,
            EntityItem::ForeignEntity { .. } => foreign_entities += 1,
        }
    }

    let mut parts = Vec::new();
    if docs > 0 {
        parts.push(format!(
            "{docs} document{}",
            if docs == 1 { "" } else { "s" }
        ));
    }
    if sessions > 0 {
        parts.push(format!(
            "{sessions} agent session{}",
            if sessions == 1 { "" } else { "s" }
        ));
    }
    if projects > 0 {
        parts.push(format!(
            "{projects} project{}",
            if projects == 1 { "" } else { "s" }
        ));
    }
    if emails > 0 {
        parts.push(format!(
            "{emails} email{}",
            if emails == 1 { "" } else { "s" }
        ));
    }
    if channels > 0 {
        parts.push(format!(
            "{channels} channel{}",
            if channels == 1 { "" } else { "s" }
        ));
    }
    if channel_threads > 0 {
        parts.push(format!(
            "{channel_threads} channel thread{}",
            if channel_threads == 1 { "" } else { "s" }
        ));
    }
    if call_records > 0 {
        parts.push(format!(
            "{call_records} call record{}",
            if call_records == 1 { "" } else { "s" }
        ));
    }
    if calendar_events > 0 {
        parts.push(format!(
            "{calendar_events} calendar event{}",
            if calendar_events == 1 { "" } else { "s" }
        ));
    }
    if foreign_entities > 0 {
        let label = if foreign_entities == 1 {
            "foreign entity"
        } else {
            "foreign entities"
        };
        parts.push(format!("{foreign_entities} {label}"));
    }

    let counts = parts.join(", ");
    if has_more {
        format!("Showing {counts}. More items available in workspace.")
    } else {
        format!("Found {counts}.")
    }
}
