use async_graphql::{
    Context, ID, InputType, InputValueError, InputValueResult, Interface, Json, Object, ObjectType,
    OutputType, Scalar, ScalarType, SimpleObject, Union, Value as GraphqlValue,
};
use entity_kind::Entity;
use graphql_common::{
    GraphqlCacheDeletion, GraphqlEntity, GraphqlOwnerType, GraphqlSoupEntityType,
};
use graphql_email::GraphqlEmailLabel;
use graphql_permission::GraphqlEntityPermission;

use crate::share_provenance::GraphqlShareProvenance;
use macro_user_id::user_id::MacroUserIdStr;
use pagination_types::PaginatedOpaqueCursor;
use predicate_index::RecordKey;
use serde_json::Value;
use soup_filter_projection::{encode_cache_projection_supplement, project_soup_cache_supplement};
use soup_types::{
    agent_session::{AgentPullRequestState, AgentSessionArchiveCause, SoupAgentSession},
    calendar_event::SoupCalendarEvent,
    call_record::{SoupCallRecord, SoupCallRecordGuest, SoupCallRecordParticipant},
    chat::SoupChat,
    comms::{
        ChannelBotParticipant, ChannelMessage, ChannelParticipant, ChannelType, SoupAgentDmProfile,
        SoupChannel, SoupChannelOutsideMember, SoupChannelThread,
    },
    crm_company::SoupCrmCompany,
    database::SoupDatabase,
    database_row::SoupDatabaseRow,
    document::{SoupDocument, SoupDocumentSubType},
    email_thread::{
        SoupAttachment, SoupContact, SoupEnrichedEmailThreadPreview, SoupLabelListVisibility,
        SoupLabelType, SoupMessageListVisibility,
    },
    foreign_entity::SoupForeignEntity,
    form::{Audience, FormStatus, SoupForm},
    harness::SoupHarness,
    initiative::SoupInitiative,
    item::SoupItem,
    project::SoupProject,
    team::SoupTeam,
};
use uuid::Uuid;
use {
    soup_core::models::EnrichedSoupItem, soup_core::models::SoupProjectionHydration,
    soup_core::models::grouping::GroupedResponse,
};

use crate::loaders::SoupItemDataLoader;

/// Request data marking that the request's loaders cache their values, so a
/// Soup page may load its items' per-item data up front
/// ([`SoupEntityEdges::prefetch_page`]). Inserted for streamed sync pages,
/// which are query-only.
#[derive(Clone, Copy, Debug, Default)]
pub struct SoupPagePrefetch;

/// Opaque, version-framed server-fact supplement selected only by cache-aware
/// Soup operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoupCacheProjection(String);

/// Opaque versioned supplement containing authoritative server-only facts.
#[Scalar(name = "SoupCacheProjection")]
impl ScalarType for SoupCacheProjection {
    fn parse(value: GraphqlValue) -> InputValueResult<Self> {
        match value {
            GraphqlValue::String(value) => Ok(Self(value)),
            value => Err(InputValueError::expected_type(value)),
        }
    }

    fn to_value(&self) -> GraphqlValue {
        GraphqlValue::String(self.0.clone())
    }
}

/// Extension fields attached to every top-level Soup entity.
///
/// The concrete edge object is supplied by the schema composition crate and
/// flattened into each Soup entity's GraphQL fields.
pub trait SoupEntityEdges: ObjectType + Clone + Send + Sync + 'static {
    /// GraphQL property object supplied by the property adapter.
    type Property: OutputType;

    /// GraphQL notification object supplied by the notification adapter.
    type Notification: OutputType;

    /// Optional notification filtering input supplied by the notification adapter.
    type NotificationFilter: InputType;

    /// GraphQL activity event object supplied by the activity adapter.
    type ActivityEvent: OutputType;

    /// Task-only dependency facts supplied by the properties adapter.
    type TaskDependencyState: OutputType;

    /// Resolve batched dependency facts for one task document.
    fn resolve_task_dependencies(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> impl Future<Output = async_graphql::Result<Option<Self::TaskDependencyState>>> + Send;

    /// Resolve one authorized hop of dependents for a task document.
    fn resolve_dependent_tasks(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> impl Future<Output = async_graphql::Result<Vec<Self::TaskDependencyState>>> + Send;

    /// Resolve the states of a task document's prerequisites the viewer may see.
    fn resolve_blocker_tasks(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> impl Future<Output = async_graphql::Result<Vec<Self::TaskDependencyState>>> + Send;

    /// Construct the common/global edge object for a Soup entity.
    /// This is for edges that apply to all soup entities, e.g. notifications
    fn from_entity(entity: entity_kind::Entity<'static>) -> Self;

    /// Construct common/global edges for a channel message whose viewer
    /// permission is inherited from its parent channel.
    fn from_channel_message(message_id: Uuid, channel_id: Uuid) -> Self {
        let _ = channel_id;
        Self::from_entity(
            entity_kind::EntityType::ChannelMessage.with_entity_string(message_id.to_string()),
        )
    }

    /// Additional fields attached only to email-thread entities.
    type EmailThreadEdges: ObjectType + Clone + Send + Sync + 'static;

    /// Construct the email-thread-specific edge object.
    fn email_thread_edges(email_thread_id: Uuid) -> Self::EmailThreadEdges;

    /// Resolve the encoded server-only Mail projection supplement.
    fn resolve_email_cache_projection(
        &self,
        ctx: &Context<'_>,
        email_thread_id: Uuid,
    ) -> impl Future<Output = async_graphql::Result<Option<String>>> + Send;

    /// Loads what a page's items read per item, for all of them in one batch
    /// per loader, into the request's loaders: `ctx` is the `soup` field's
    /// context, whose `items` selection says what is read; `edges` are the
    /// items' edges, `email_thread_ids` the page's threads and `task_ids` its
    /// task documents. Each item's
    /// fields then read the loaders' cache, instead of batching whatever few
    /// keys reach a loader within its delay. Called only when the request's
    /// loaders cache ([`SoupPagePrefetch`]); the default loads nothing.
    fn prefetch_page(
        ctx: &Context<'_>,
        edges: Vec<Self>,
        email_thread_ids: Vec<Uuid>,
        task_ids: Vec<Uuid>,
    ) -> impl Future<Output = ()> + Send {
        let _ = (ctx, edges, email_thread_ids, task_ids);
        async {}
    }

    /// Additional fields attached only to initiative entities.
    type InitiativeEdges: ObjectType + Clone + Send + Sync + 'static;

    /// Construct initiative-specific detail fields without loading them.
    fn initiative_edges(initiative_id: Uuid) -> Self::InitiativeEdges;

    /// Additional fields attached only to document entities, tasks included.
    type DocumentEdges: ObjectType + Clone + Send + Sync + 'static;

    /// Construct document-specific fields without loading them; `is_task`
    /// says whether the document is a task, so task-only fields of any other
    /// document can answer without a read.
    fn document_edges(document_id: Uuid, is_task: bool) -> Self::DocumentEdges;

    /// Additional fields attached only to agent-session entities.
    type AgentSessionEdges: ObjectType + Clone + Send + Sync + 'static;

    /// Construct the agent-session-specific edge object.
    fn agent_session_edges(session_id: Uuid, bot_id: Uuid) -> Self::AgentSessionEdges;

    /// Additional fields attached only to CRM company and contact entities.
    type CrmRecordEdges: ObjectType + Clone + Send + Sync + 'static;

    /// Construct the CRM-record edge object for a company or contact.
    fn crm_record_edges(record: entity_kind::Entity<'static>) -> Self::CrmRecordEdges;

    /// Resolve properties assigned to this entity.
    fn resolve_properties(
        &self,
        ctx: &Context<'_>,
    ) -> impl Future<Output = async_graphql::Result<Vec<Self::Property>>> + Send;

    /// Resolve notifications associated with this entity.
    fn resolve_notifications(
        &self,
        ctx: &Context<'_>,
        filter: Option<Self::NotificationFilter>,
        limit: Option<i32>,
    ) -> impl Future<Output = async_graphql::Result<Vec<Self::Notification>>> + Send;

    /// Resolve whether the authenticated viewer has favorited this entity.
    fn resolve_is_favorited(
        &self,
        ctx: &Context<'_>,
    ) -> impl Future<Output = async_graphql::Result<bool>> + Send;

    /// Resolve the authenticated viewer's effective permission.
    fn resolve_viewer_permission(
        &self,
        ctx: &Context<'_>,
    ) -> impl Future<Output = async_graphql::Result<Option<GraphqlEntityPermission>>> + Send;

    /// Resolve the newest activity on this entity, newest first.
    fn resolve_activity(
        &self,
        ctx: &Context<'_>,
        limit: Option<i32>,
    ) -> impl Future<Output = async_graphql::Result<Vec<Self::ActivityEvent>>> + Send;

    /// Resolve how this entity reached the authenticated viewer.
    fn resolve_share_provenance(
        &self,
        ctx: &Context<'_>,
    ) -> impl Future<Output = async_graphql::Result<Option<GraphqlShareProvenance>>> + Send;
}

/// Page returned by `Query.soup`.
#[derive(SimpleObject)]
pub struct SoupPage<E: SoupEntityEdges> {
    /// Items in the current page.
    items: Vec<GraphqlSoupEntity<E>>,
    /// The page's ordering timestamps, one per stamped item: set on
    /// `TOUCHED_BY_ME` and `NOTIFIED_AT` pages, empty on every other sort.
    /// They belong to this page's ordering, not to the entity, so they are
    /// kept apart from the items.
    stamps: Vec<GraphqlSoupItemStamp>,
    /// Opaque cursor for the next page, if one exists.
    next_cursor: Option<String>,
}

/// The ordering timestamp of one item on a `TOUCHED_BY_ME` or `NOTIFIED_AT`
/// page. It has no `id` field, so caches keep it inside the page.
#[derive(SimpleObject, Debug, Clone, PartialEq, Eq)]
#[graphql(name = "SoupItemStamp")]
pub struct GraphqlSoupItemStamp {
    /// The stamped item's GraphQL type name.
    entity_typename: String,
    /// The stamped item's `id`.
    entity_id: ID,
    /// The caller's latest own change to the item, in RFC 3339 form; set on
    /// `TOUCHED_BY_ME` pages.
    touched_at: Option<String>,
    /// When the caller was last notified about the item, in RFC 3339 form;
    /// set on `NOTIFIED_AT` pages.
    notified_at: Option<String>,
}

impl<E: SoupEntityEdges> SoupPage<E> {
    /// Construct a GraphQL page from authoritative item/server-fact hydration.
    /// Its items carry no stamps: only `TOUCHED_BY_ME` and `NOTIFIED_AT`
    /// pages have them, and those are built from enriched items.
    pub fn new_with_projection(page: PaginatedOpaqueCursor<SoupProjectionHydration>) -> Self {
        Self {
            items: page
                .items
                .into_iter()
                .map(GraphqlSoupEntity::new_with_projection)
                .collect(),
            stamps: Vec::new(),
            next_cursor: page.next_cursor,
        }
    }

    /// The edges of the page's items, in page order.
    pub(crate) fn edges(&self) -> Vec<E> {
        self.items.iter().map(|item| item.edges().clone()).collect()
    }

    /// The page's task documents, in page order.
    pub(crate) fn task_ids(&self) -> Vec<Uuid> {
        self.items
            .iter()
            .filter_map(|item| match item {
                GraphqlSoupEntity::Document(document)
                    if matches!(document.0.sub_type, Some(SoupDocumentSubType::Task { .. })) =>
                {
                    Some(document.0.id)
                }
                _ => None,
            })
            .collect()
    }

    /// The page's email threads, in page order.
    pub(crate) fn email_thread_ids(&self) -> Vec<Uuid> {
        self.items
            .iter()
            .filter_map(|item| match item {
                GraphqlSoupEntity::EmailThread(thread) => Some(thread.0.thread.id),
                _ => None,
            })
            .collect()
    }

    /// Construct a GraphQL page from server-fact hydration carrying frecency
    /// and the page's stamps.
    pub fn new_from_enriched_with_projection(
        page: PaginatedOpaqueCursor<SoupProjectionHydration<EnrichedSoupItem>>,
    ) -> Self {
        let stamps = page
            .items
            .iter()
            .filter_map(|hydration| GraphqlSoupItemStamp::new::<E>(&hydration.item))
            .collect();
        Self {
            items: page
                .items
                .into_iter()
                .map(GraphqlSoupEntity::new_from_enriched_with_projection)
                .collect(),
            stamps,
            next_cursor: page.next_cursor,
        }
    }
}

impl GraphqlSoupItemStamp {
    /// The item's stamp, or `None` when it has neither timestamp or no
    /// GraphQL type.
    fn new<E: SoupEntityEdges>(item: &EnrichedSoupItem) -> Option<Self> {
        if item.touched_at.is_none() && item.notified_at.is_none() {
            return None;
        }
        let entity = item.item.entity();
        Some(Self {
            entity_typename: GraphqlSoupEntity::<E>::graphql_type_name_for(entity.entity_type)?,
            entity_id: ID(entity.entity_id.to_string()),
            touched_at: item.touched_at.map(|at| at.to_rfc3339()),
            notified_at: item.notified_at.map(|at| at.to_rfc3339()),
        })
    }
}

/// GraphQL representation of grouped Soup items.
#[derive(SimpleObject)]
pub struct GroupedSoup<E: SoupEntityEdges> {
    /// Bins containing the grouped Soup items.
    bins: Vec<GraphqlSoupBin<E>>,
}

impl<E: SoupEntityEdges> GroupedSoup<E> {
    /// Construct GraphQL bins from the shared grouped response and cursor policy.
    pub fn from_response(response: GroupedResponse) -> Self {
        Self {
            bins: response
                .groups
                .into_iter()
                .map(|group| GraphqlSoupBin {
                    label: (group.label != group.key).then_some(group.label),
                    key: group.key,
                    total_count: group.total_count as usize,
                    display_order: group.display_order,
                    next_cursor: group.next_cursor,
                    items: group
                        .item_ids
                        .iter()
                        .filter_map(|id| response.items.get(id).map(|item| (id, item)))
                        .map(|(id, item)| {
                            GraphqlSoupEntity::new_from_enriched_with_projection(
                                SoupProjectionHydration {
                                    item: item.clone(),
                                    document_server_facts: response
                                        .document_server_facts
                                        .get(id)
                                        .cloned(),
                                    sort_key: None,
                                },
                            )
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

/// GraphQL representation of a Soup group bin.
#[derive(SimpleObject)]
pub struct GraphqlSoupBin<E: SoupEntityEdges> {
    /// The grouping key.
    key: String,
    /// Display text for a group whose key alone does not identify it client
    /// side, limited to what the viewer can read. Null when the client labels
    /// the key itself or the viewer cannot read the entity behind it.
    label: Option<String>,
    /// Total number of items in this group across all pages.
    total_count: usize,
    /// Stored option order or calendar bucket order, when available.
    display_order: Option<i32>,
    /// Opaque cursor for the next page in this bin, if one exists.
    next_cursor: Option<String>,
    /// Items in this bin, ordered by their index within the group.
    items: Vec<GraphqlSoupEntity<E>>,
}

impl<E: SoupEntityEdges> GraphqlSoupEntity<E> {
    /// Construct a GraphQL entity from authoritative server-fact hydration
    /// carrying a frecency-enriched item.
    pub fn new_from_enriched_with_projection(
        hydration: SoupProjectionHydration<EnrichedSoupItem>,
    ) -> Self {
        let score = hydration
            .item
            .frecency_score
            .as_ref()
            .map(|f| f.data.frecency_score);
        let hydration = hydration.map(|item| item.item.map_extra(|_| ()));
        Self::new_with_projection(hydration).with_frecency(score)
    }

    /// Attach the viewer's frecency score for this entity.
    fn with_frecency(mut self, score: Option<f64>) -> Self {
        match &mut self {
            Self::Document(entity) => entity.2 = score,
            Self::Chat(entity) => entity.2 = score,
            Self::Project(entity) => entity.2 = score,
            Self::Initiative(entity) => entity.2 = score,
            Self::EmailThread(entity) => entity.2 = score,
            Self::Channel(entity) => entity.2 = score,
            Self::ChannelMessage(entity) => entity.2 = score,
            Self::Call(entity) => entity.2 = score,
            Self::CrmCompany(entity) => entity.2 = score,
            Self::CrmContact(entity) => entity.2 = score,
            Self::ForeignEntity(entity) => entity.2 = score,
            // Calendar events carry no frecency slot; scores never target them.
            Self::CalendarEvent(_) => {}
            Self::AgentSession(entity) => entity.2 = score,
            Self::DatabaseRow(entity) => entity.2 = score,
            Self::Database(entity) => entity.2 = score,
            Self::Form(entity) => entity.2 = score,
            Self::Harness(entity) => entity.2 = score,
            Self::Team(entity) => entity.2 = score,
            Self::Reminder(entity) => match entity.0 {},
        }
        self
    }

    /// Attach authoritative server-only facts to a document entity.
    fn with_cache_supplement(mut self, supplement: Option<SoupCacheProjection>) -> Self {
        match &mut self {
            Self::Document(entity) => entity.3 = supplement,
            Self::Chat(_)
            | Self::Project(_)
            | Self::Initiative(_)
            | Self::EmailThread(_)
            | Self::Channel(_)
            | Self::ChannelMessage(_)
            | Self::Call(_)
            | Self::CalendarEvent(_)
            | Self::CrmCompany(_)
            | Self::CrmContact(_)
            | Self::ForeignEntity(_)
            | Self::AgentSession(_)
            | Self::DatabaseRow(_)
            | Self::Database(_)
            | Self::Form(_)
            | Self::Harness(_)
            | Self::Team(_) => {}
            Self::Reminder(entity) => match entity.0 {},
        }
        self
    }
}

/// Construct a canonical GraphQL entity reference.
fn graphql_entity(
    entity_type: entity_kind::EntityType,
    entity_id: impl ToString,
) -> GraphqlEntity<'static> {
    GraphqlEntity(entity_type.with_entity_string(entity_id.to_string()))
}

/// Metadata shared by every canonical Soup entity.
#[derive(SimpleObject)]
pub struct GraphqlEntityMetadata {
    /// Owning principal, when applicable.
    owner_id: Option<String>,
    /// The kind of principal `ownerId` names. Null exactly when `ownerId`
    /// is, for the entities that have no owner of their own.
    owner_type: Option<GraphqlOwnerType>,
    /// Parent project, channel, or team, when applicable.
    parent: Option<GraphqlEntity<'static>>,
    /// Creation timestamp in RFC 3339 form.
    created_at: Option<String>,
    /// Last-update timestamp in RFC 3339 form.
    updated_at: Option<String>,
    /// Last-viewed timestamp in RFC 3339 form.
    viewed_at: Option<String>,
    /// Soft-deletion timestamp in RFC 3339 form.
    deleted_at: Option<String>,
}

/// Common GraphQL interface over canonical Soup entity variants.
#[expect(
    clippy::duplicated_attributes,
    reason = "async-graphql scopes each limit argument to its own field (notifications and activity)"
)]
#[derive(Interface)]
#[graphql(
    field(name = "id", ty = "ID", desc = "The canonical entity identifier."),
    field(
        name = "cacheProjection",
        method = "cache_projection",
        ty = "Option<SoupCacheProjection>",
        desc = "Opaque supplement containing authoritative server-only projection facts."
    ),
    field(
        name = "entity_type",
        ty = "GraphqlSoupEntityType",
        desc = "The canonical entity type."
    ),
    field(
        name = "display_name",
        ty = "Option<String>",
        desc = "The user-facing entity name, when available."
    ),
    field(
        name = "metadata",
        ty = "GraphqlEntityMetadata",
        desc = "Metadata shared across entity variants."
    ),
    field(
        name = "properties",
        method = "interface_properties",
        ty = "Vec<E::Property>",
        desc = "Properties assigned to this entity that the viewer may access."
    ),
    field(
        name = "notifications",
        method = "interface_notifications",
        ty = "Vec<E::Notification>",
        arg(name = "filter", ty = "Option<E::NotificationFilter>"),
        arg(name = "limit", ty = "Option<i32>"),
        desc = "Notifications associated with this entity for the current viewer."
    ),
    field(
        name = "isFavorited",
        method = "interface_is_favorited",
        ty = "bool",
        desc = "Whether the current viewer has favorited this entity."
    ),
    field(
        name = "viewerPermission",
        method = "interface_viewer_permission",
        ty = "Option<GraphqlEntityPermission>",
        desc = "The current viewer's effective permission for this entity."
    ),
    field(
        name = "frecencyScore",
        method = "frecency_score",
        ty = "Option<f64>",
        desc = "The viewer's frecency score for this entity, when loaded."
    ),
    field(
        name = "activity",
        method = "interface_activity",
        ty = "Vec<E::ActivityEvent>",
        arg(name = "limit", ty = "Option<i32>"),
        desc = "The newest activity on this entity, newest first."
    ),
    field(
        name = "shareProvenance",
        method = "interface_share_provenance",
        ty = "Option<GraphqlShareProvenance>",
        desc = "How this entity reached the current viewer: the most direct of their grants on it."
    )
)]
#[expect(
    clippy::large_enum_variant,
    reason = "a page holds a few hundred entities, resolved and dropped per request; boxing the channel variant would save little"
)]
pub enum GraphqlSoupEntity<E: SoupEntityEdges> {
    /// Document entity.
    Document(GraphqlSoupDocument<E>),
    /// Chat entity.
    Chat(GraphqlSoupChat<E>),
    /// Project entity.
    Project(GraphqlSoupProject<E>),
    /// Initiative entity, presented as a project in the frontend.
    Initiative(GraphqlSoupInitiative<E>),
    /// Email thread entity.
    EmailThread(GraphqlSoupEmailThread<E>),
    /// Channel entity.
    Channel(GraphqlSoupChannel<E>),
    /// Canonical channel-message entity.
    ChannelMessage(GraphqlSoupChannelMessage<E>),
    /// Call entity.
    Call(GraphqlSoupCall<E>),
    /// Calendar event entity.
    CalendarEvent(GraphqlSoupCalendarEvent<E>),
    /// CRM company entity.
    CrmCompany(GraphqlSoupCrmCompany<E>),
    /// Team-owned CRM contact.
    CrmContact(GraphqlSoupCrmContact<E>),
    /// Foreign entity.
    ForeignEntity(GraphqlSoupForeignEntity<E>),
    /// Agent session entity.
    AgentSession(GraphqlSoupAgentSession<E>),
    /// Database row entity.
    DatabaseRow(GraphqlSoupDatabaseRow<E>),
    /// Macro database entity.
    Database(GraphqlSoupDatabase<E>),
    /// Form entity.
    Form(GraphqlSoupForm<E>),
    /// Paired runtime, listed only by attention feeds.
    Harness(GraphqlSoupHarness<E>),
    /// Team, listed only by attention feeds.
    Team(GraphqlSoupTeam<E>),
    /// Removed reminder entity, never constructed.
    Reminder(GraphqlSoupReminder<E>),
}

impl<E> GraphqlSoupEntity<E>
where
    E: SoupEntityEdges,
{
    /// The edges this entity resolves its composed fields through.
    fn edges(&self) -> &E {
        match self {
            Self::Document(entity) => &entity.1,
            Self::Chat(entity) => &entity.1,
            Self::Project(entity) => &entity.1,
            Self::Initiative(entity) => &entity.1,
            Self::EmailThread(entity) => &entity.1,
            Self::Channel(entity) => &entity.1,
            Self::ChannelMessage(entity) => &entity.1,
            Self::Call(entity) => &entity.1,
            Self::CalendarEvent(entity) => &entity.1,
            Self::CrmCompany(entity) => &entity.1,
            Self::CrmContact(entity) => &entity.1,
            Self::ForeignEntity(entity) => &entity.1,
            Self::AgentSession(entity) => &entity.1,
            Self::DatabaseRow(entity) => &entity.1,
            Self::Database(entity) => &entity.1,
            Self::Form(entity) => &entity.1,
            Self::Harness(entity) => &entity.1,
            Self::Team(entity) => &entity.1,
            Self::Reminder(entity) => &entity.1,
        }
    }

    /// Return the concrete GraphQL object name associated with a Soup entity type.
    fn graphql_type_name_for(entity_type: entity_kind::EntityType) -> Option<String> {
        let entity_type = GraphqlSoupEntityType::try_new(entity_type)?;
        Some(
            match entity_type {
                GraphqlSoupEntityType::Document => GraphqlSoupDocument::<E>::type_name(),
                GraphqlSoupEntityType::Chat => GraphqlSoupChat::<E>::type_name(),
                GraphqlSoupEntityType::Project => GraphqlSoupProject::<E>::type_name(),
                GraphqlSoupEntityType::Initiative => GraphqlSoupInitiative::<E>::type_name(),
                GraphqlSoupEntityType::EmailThread => GraphqlSoupEmailThread::<E>::type_name(),
                GraphqlSoupEntityType::Channel => GraphqlSoupChannel::<E>::type_name(),
                GraphqlSoupEntityType::ChannelMessage => {
                    GraphqlSoupChannelMessage::<E>::type_name()
                }
                GraphqlSoupEntityType::Call => GraphqlSoupCall::<E>::type_name(),
                GraphqlSoupEntityType::CrmCompany => GraphqlSoupCrmCompany::<E>::type_name(),
                GraphqlSoupEntityType::CrmContact => GraphqlSoupCrmContact::<E>::type_name(),
                GraphqlSoupEntityType::ForeignEntity => GraphqlSoupForeignEntity::<E>::type_name(),
                GraphqlSoupEntityType::CalendarEvent => GraphqlSoupCalendarEvent::<E>::type_name(),
                GraphqlSoupEntityType::AgentSession => GraphqlSoupAgentSession::<E>::type_name(),
                GraphqlSoupEntityType::DatabaseRow => GraphqlSoupDatabaseRow::<E>::type_name(),
                GraphqlSoupEntityType::Database => GraphqlSoupDatabase::<E>::type_name(),
                GraphqlSoupEntityType::Form => GraphqlSoupForm::<E>::type_name(),
                GraphqlSoupEntityType::Harness => GraphqlSoupHarness::<E>::type_name(),
                GraphqlSoupEntityType::Team => GraphqlSoupTeam::<E>::type_name(),
                GraphqlSoupEntityType::OutsideSoup => return None,
            }
            .into_owned(),
        )
    }

    /// Construct a GraphQL entity and opaque server-fact supplement from one
    /// authoritative hydration value.
    pub fn new_with_projection(hydration: SoupProjectionHydration) -> Self {
        let entity = hydration.item.entity();
        let supplement = Self::graphql_type_name_for(entity.entity_type)
            .ok_or_else(|| "Soup item has no GraphQL entity type".to_owned())
            .and_then(|type_name| {
                RecordKey::new(format!("{type_name}:{}", entity.entity_id))
                    .map_err(|error| error.to_string())
            })
            .and_then(|record_key| {
                project_soup_cache_supplement(record_key, &hydration)
                    .map_err(|error| error.to_string())
            })
            .and_then(|supplement| {
                supplement
                    .map(|supplement| {
                        encode_cache_projection_supplement(&supplement)
                            .map(SoupCacheProjection)
                            .map_err(|error| error.to_string())
                    })
                    .transpose()
            })
            .inspect_err(|error| {
                tracing::error!(error = ?error, "failed to compile Soup cache projection supplement");
            })
            .ok()
            .flatten();
        Self::new(hydration.item).with_cache_supplement(supplement)
    }

    /// Construct a GraphQL entity from a plain Soup item.
    pub fn new(item: SoupItem<()>) -> Self {
        match item {
            SoupItem::Document(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Document.with_entity_string(item.id.to_string()),
                );
                Self::Document(GraphqlSoupDocument(item, edges, None, None))
            }
            SoupItem::Initiative(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Initiative.with_entity_string(item.id.to_string()),
                );
                Self::Initiative(GraphqlSoupInitiative(item, edges, None))
            }
            SoupItem::Chat(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Chat.with_entity_string(item.id.to_string()),
                );
                Self::Chat(GraphqlSoupChat(item, edges, None))
            }
            SoupItem::Project(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Project.with_entity_string(item.id.to_string()),
                );
                Self::Project(GraphqlSoupProject(item, edges, None))
            }
            SoupItem::EmailThread(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::EmailThread
                        .with_entity_string(item.thread.id.to_string()),
                );
                Self::EmailThread(GraphqlSoupEmailThread(item, edges, None))
            }
            SoupItem::Channel(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Channel
                        .with_entity_string(item.channel.channel.id.0.to_string()),
                );
                Self::Channel(GraphqlSoupChannel(*item, edges, None))
            }
            SoupItem::ChannelThread(item) => {
                let edges = E::from_channel_message(item.id, item.channel_id);
                Self::ChannelMessage(GraphqlSoupChannelMessage(item, edges, None))
            }
            SoupItem::Call(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Call.with_entity_string(item.call_id.to_string()),
                );
                Self::Call(GraphqlSoupCall(item, edges, None))
            }
            SoupItem::CalendarEvent(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::CalendarEvent.with_entity_string(item.id.to_string()),
                );
                Self::CalendarEvent(GraphqlSoupCalendarEvent(item, edges))
            }
            SoupItem::CrmContact(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::CrmContact.with_entity_string(item.id.to_string()),
                );
                Self::CrmContact(GraphqlSoupCrmContact(item, edges, None))
            }
            SoupItem::CrmCompany(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::CrmCompany.with_entity_string(item.id.to_string()),
                );
                Self::CrmCompany(GraphqlSoupCrmCompany(item, edges, None))
            }
            SoupItem::ForeignEntity(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::ForeignEntity.with_entity_string(item.id.to_string()),
                );
                Self::ForeignEntity(GraphqlSoupForeignEntity(item, edges, None))
            }
            SoupItem::AgentSession(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::AgentSession.with_entity_string(item.id.to_string()),
                );
                Self::AgentSession(GraphqlSoupAgentSession(item, edges, None))
            }
            SoupItem::DatabaseRow(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::DatabaseRow.with_entity_string(item.id.to_string()),
                );
                Self::DatabaseRow(GraphqlSoupDatabaseRow(item, edges, None))
            }
            SoupItem::Database(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Database.with_entity_string(item.id.to_string()),
                );
                Self::Database(GraphqlSoupDatabase(item, edges, None))
            }
            SoupItem::Form(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Form.with_entity_string(item.id.to_string()),
                );
                Self::Form(GraphqlSoupForm(item, edges, None))
            }
            SoupItem::Harness(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Harness.with_entity_string(item.id.to_string()),
                );
                Self::Harness(GraphqlSoupHarness(item, edges, None))
            }
            SoupItem::Team(item) => {
                let edges = E::from_entity(
                    entity_kind::EntityType::Team.with_entity_string(item.id.to_string()),
                );
                Self::Team(GraphqlSoupTeam(item, edges, None))
            }
        }
    }
}

/// GraphQL calendar event entity.
pub struct GraphqlSoupCalendarEvent<E: SoupEntityEdges>(SoupCalendarEvent<()>, E);

/// GraphQL representation of a canonical calendar event.
#[Object(name = "GraphqlSoupCalendarEvent")]
impl<E> GraphqlSoupCalendarEvent<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::CalendarEvent
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.title.clone())
    }

    /// Common calendar event metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.clone()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: None,
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The owning Macro user.
    async fn owner_id(&self) -> &str {
        &self.0.owner_id
    }

    /// The event title.
    async fn title(&self) -> &str {
        &self.0.title
    }

    /// The event description.
    async fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }

    /// The event location.
    async fn location(&self) -> Option<&str> {
        self.0.location.as_deref()
    }

    /// Canonical event status.
    async fn status(&self) -> &str {
        &self.0.status
    }

    /// Timed or all-day event span.
    async fn time(&self) -> Json<serde_json::Value> {
        Json(serde_json::to_value(&self.0.time).unwrap_or(serde_json::Value::Null))
    }

    /// Direct conference join URL.
    async fn conference_url(&self) -> Option<&str> {
        self.0.conference_url.as_deref()
    }

    /// Which conferencing system backs the join URL.
    async fn conference_provider(&self) -> Option<&str> {
        self.0.conference_provider.as_deref()
    }

    /// Whether the canonical source is read-only.
    async fn is_read_only(&self) -> bool {
        self.0.is_read_only
    }

    /// Creation timestamp.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// Update timestamp.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        None
    }

    #[graphql(flatten)]
    /// Common entity edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }
}

/// GraphQL document entity.
pub struct GraphqlSoupDocument<E: SoupEntityEdges>(
    SoupDocument<()>,
    E,
    Option<f64>,
    Option<SoupCacheProjection>,
);

/// GraphQL representation of the soup document.
#[Object(name = "GraphqlSoupDocument")]
impl<E> GraphqlSoupDocument<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Document
    }

    /// Opaque authoritative server-only projection facts.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        self.3.clone()
    }

    /// Entity-owned icon and color overrides.
    async fn appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.appearance.clone().map(Json)
    }

    /// Dependency facts for tasks; ordinary documents do not have dependency state.
    async fn task_dependencies(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<E::TaskDependencyState>> {
        if !matches!(self.0.sub_type, Some(SoupDocumentSubType::Task { .. })) {
            return Ok(None);
        }
        E::resolve_task_dependencies(ctx, self.0.id).await
    }

    /// One hop of authorized dependent states; ordinary documents return no states.
    async fn dependent_tasks(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<E::TaskDependencyState>> {
        if !matches!(self.0.sub_type, Some(SoupDocumentSubType::Task { .. })) {
            return Ok(vec![]);
        }
        E::resolve_dependent_tasks(ctx, self.0.id).await
    }

    /// States of the prerequisites in `taskDependencies.visibleBlockerIds`,
    /// each authorized as its own state; ordinary documents return no states.
    async fn blocker_tasks(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<E::TaskDependencyState>> {
        if !matches!(self.0.sub_type, Some(SoupDocumentSubType::Task { .. })) {
            return Ok(vec![]);
        }
        E::resolve_blocker_tasks(ctx, self.0.id).await
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common document metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .project_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: self.0.deleted_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The file type.
    async fn file_type(&self) -> Option<&str> {
        self.0.file_type.as_deref()
    }

    /// The identifier of the project.
    async fn project_id(&self) -> Option<ID> {
        self.0.project_id.map(|id| ID(id.to_string()))
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The deleted timestamp in RFC 3339 format.
    async fn deleted_at(&self) -> Option<String> {
        self.0.deleted_at.map(|ts| ts.to_rfc3339())
    }

    /// The sub type.
    async fn sub_type(&self) -> Option<GraphqlSoupDocumentSubType> {
        self.0
            .sub_type
            .as_ref()
            .map(GraphqlSoupDocumentSubType::new)
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// Document-specific fields supplied by the composition crate.
    #[graphql(flatten)]
    async fn document_edges(&self) -> E::DocumentEdges {
        E::document_edges(
            self.0.id,
            matches!(self.0.sub_type, Some(SoupDocumentSubType::Task { .. })),
        )
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// represents the task subtype fields
#[derive(SimpleObject)]
pub struct GraphqlTaskSubType {
    /// whether or not the task is complete
    is_completed: bool,
}

/// represents the snippet subtype fields
#[derive(SimpleObject)]
pub struct GraphqlSnippetSubType {
    /// this object has nothing as a field but we need at least 1 field
    nothing: bool,
}

/// represents the skill subtype fields
#[derive(SimpleObject)]
pub struct GraphqlSkillSubType {
    /// this object has nothing as a field but we need at least 1 field
    nothing: bool,
}

/// represents the initiative description subtype fields
#[derive(SimpleObject)]
pub struct GraphqlInitiativeDescriptionSubType {
    /// this object has nothing as a field but we need at least 1 field
    nothing: bool,
}

/// GraphQL representation of the soup document sub type.
#[derive(Union)]
pub enum GraphqlSoupDocumentSubType {
    /// the subtype is a task
    Task(GraphqlTaskSubType),
    /// the sub type is a snippet
    Snippet(GraphqlSnippetSubType),
    /// the sub type is a skill
    Skill(GraphqlSkillSubType),
    /// the sub type is an initiative description
    InitiativeDescription(GraphqlInitiativeDescriptionSubType),
}

impl GraphqlSoupDocumentSubType {
    /// Construct a GraphQL document subtype from the Soup model.
    pub fn new(value: &SoupDocumentSubType) -> Self {
        match value {
            SoupDocumentSubType::Task { is_completed } => Self::Task(GraphqlTaskSubType {
                is_completed: *is_completed,
            }),
            SoupDocumentSubType::Snippet {} => {
                Self::Snippet(GraphqlSnippetSubType { nothing: false })
            }
            SoupDocumentSubType::Skill {} => Self::Skill(GraphqlSkillSubType { nothing: false }),
            SoupDocumentSubType::InitiativeDescription {} => {
                Self::InitiativeDescription(GraphqlInitiativeDescriptionSubType { nothing: false })
            }
        }
    }
}

/// GraphQL chat entity.
pub struct GraphqlSoupChat<E: SoupEntityEdges>(SoupChat<()>, E, Option<f64>);

/// GraphQL representation of the soup chat.
#[Object(name = "GraphqlSoupChat")]
impl<E> GraphqlSoupChat<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Chat
    }

    /// Server-only projection facts are unavailable for chats.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common chat metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .project_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: self.0.deleted_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The last model selected for a sent message (`provider/model` id).
    async fn model(&self) -> Option<&str> {
        self.0.model.as_deref()
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The identifier of the project.
    async fn project_id(&self) -> Option<ID> {
        self.0.project_id.map(|id| ID(id.to_string()))
    }

    /// Whether the chat is persistent.
    async fn is_persistent(&self) -> bool {
        self.0.is_persistent
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The deleted timestamp in RFC 3339 format.
    async fn deleted_at(&self) -> Option<String> {
        self.0.deleted_at.map(|ts| ts.to_rfc3339())
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL initiative entity, presented as a project in the frontend.
pub struct GraphqlSoupInitiative<E: SoupEntityEdges>(SoupInitiative<()>, E, Option<f64>);

/// GraphQL representation of a Soup initiative.
#[Object(name = "GraphqlSoupInitiative")]
impl<E: SoupEntityEdges> GraphqlSoupInitiative<E> {
    /// The canonical initiative identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Initiative
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// Entity-owned icon and color overrides.
    async fn appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.appearance.clone().map(Json)
    }

    /// User-visible project name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common initiative metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .parent_folder_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: None,
        }
    }

    /// Backing Drive folder identifier storing files and subfolders for this project.
    async fn folder_id(&self) -> Option<ID> {
        self.0.folder_id.map(|id| ID(id.to_string()))
    }

    /// Immediate parent Drive folder identifier when this project is nested in Drive.
    async fn parent_folder_id(&self) -> Option<ID> {
        self.0.parent_folder_id.map(|id| ID(id.to_string()))
    }

    /// Always null: project descriptions are collaborative surfaces (#7193),
    /// keyed by the initiative id.
    #[graphql(
        deprecation = "Use ensureInitiativeDescriptionSurface; the description surface id is the initiative id. Remove after 2026-11-30."
    )]
    async fn description_document_id(&self) -> Option<ID> {
        None
    }

    /// Common entity edges, including properties and viewer permissions.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// Initiative-specific details supplied by the composition crate.
    #[graphql(flatten)]
    async fn initiative_edges(&self) -> E::InitiativeEdges {
        E::initiative_edges(self.0.id)
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL database row entity.
pub struct GraphqlSoupDatabaseRow<E: SoupEntityEdges>(SoupDatabaseRow<()>, E, Option<f64>);

/// A row of a Macro database table. Its cells are its `properties`, keyed
/// by the columns' property definitions.
#[Object(name = "GraphqlSoupDatabaseRow")]
impl<E: SoupEntityEdges> GraphqlSoupDatabaseRow<E> {
    /// The row identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::DatabaseRow
    }

    /// Server-only projection facts are unavailable for rows.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// Trimmed non-empty value from the table's first column, when set.
    async fn display_name(&self) -> Option<String> {
        self.0.title.clone()
    }

    /// Common row metadata; the owner is the database's.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: None,
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The table the row belongs to.
    async fn table_id(&self) -> ID {
        ID(self.0.table_id.to_string())
    }

    /// The database the table belongs to.
    async fn database_id(&self) -> ID {
        ID(self.0.database_id.to_string())
    }

    /// The display name of the table the row belongs to.
    async fn table_name(&self) -> Option<&str> {
        self.0.table_name.as_deref()
    }

    /// The display name of the database the row belongs to.
    async fn database_name(&self) -> Option<&str> {
        self.0.database_name.as_deref()
    }

    /// The parent database's icon and color overrides, when set.
    async fn database_appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.database_appearance.clone().map(Json)
    }

    /// Fractional index ordering the row within its table.
    async fn position(&self) -> &str {
        &self.0.position
    }

    /// The principal identifier of the owner: the database's owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// Who created the row, when they still exist. Named apart from other
    /// entities' non-null `createdBy` so one selection can hold both.
    async fn creator_id(&self) -> Option<&str> {
        self.0.created_by.as_deref()
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// Common entity edges, including properties and viewer permissions.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL Macro database entity.
pub struct GraphqlSoupDatabase<E: SoupEntityEdges>(SoupDatabase<()>, E, Option<f64>);

/// A Macro database: the tables, columns and rows a user builds. Listed
/// for the viewers who hold a grant on it, or reach it through a form over
/// it; a poll's backing database is listed only when the filter asks for
/// databases kept out of Drive.
#[Object(name = "GraphqlSoupDatabase")]
impl<E: SoupEntityEdges> GraphqlSoupDatabase<E> {
    /// The database identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Database
    }

    /// Server-only projection facts are unavailable for databases.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common database metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .project_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: self.0.trashed_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The database's name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The icon and color the owner chose, when set.
    async fn appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.appearance.clone().map(Json)
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The folder the database is filed in, when any.
    async fn project_id(&self) -> Option<ID> {
        self.0.project_id.map(|id| ID(id.to_string()))
    }

    /// Whether a form kept out of Drive, such as a channel poll, writes to
    /// this database.
    async fn is_hidden_in_drive(&self) -> bool {
        self.0.is_hidden_in_drive
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The trashed timestamp in RFC 3339 format, when trashed.
    async fn deleted_at(&self) -> Option<String> {
        self.0.trashed_at.map(|ts| ts.to_rfc3339())
    }

    /// Common entity edges, including properties and viewer permissions.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// Whether a form takes responses, as its owner set it.
#[derive(async_graphql::Enum, Clone, Copy, PartialEq, Eq, Debug)]
#[graphql(name = "GraphqlFormStatus")]
pub enum GraphqlFormStatus {
    /// Taking responses.
    Open,
    /// Closed by its owner.
    Closed,
}

impl From<FormStatus> for GraphqlFormStatus {
    fn from(value: FormStatus) -> Self {
        match value {
            FormStatus::Open => Self::Open,
            FormStatus::Closed => Self::Closed,
        }
    }
}

/// Who may respond to a form.
#[derive(async_graphql::Enum, Clone, Copy, PartialEq, Eq, Debug)]
#[graphql(name = "GraphqlFormAudience")]
pub enum GraphqlFormAudience {
    /// Signed-in Macro users the form is shared with.
    Members,
    /// Anyone with the link.
    Public,
}

impl From<Audience> for GraphqlFormAudience {
    fn from(value: Audience) -> Self {
        match value {
            Audience::Members => Self::Members,
            Audience::Public => Self::Public,
        }
    }
}

/// GraphQL form entity.
pub struct GraphqlSoupForm<E: SoupEntityEdges>(SoupForm<()>, E, Option<f64>);

/// A form over a Macro database table: each response becomes a row.
/// Listed for the viewers who hold a grant on it; a form kept out of Drive,
/// such as a channel poll, is listed only when the filter asks for it.
#[Object(name = "GraphqlSoupForm")]
impl<E: SoupEntityEdges> GraphqlSoupForm<E> {
    /// The form identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Form
    }

    /// Server-only projection facts are unavailable for forms.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common form metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .project_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: self.0.trashed_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The form's title.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The text shown under the title; empty when unset.
    async fn description(&self) -> &str {
        &self.0.description
    }

    /// The icon and color the owner chose, when set.
    async fn appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.appearance.clone().map(Json)
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The database the form writes responses to.
    async fn database_id(&self) -> ID {
        ID(self.0.database_id.to_string())
    }

    /// The table the form writes responses to.
    async fn table_id(&self) -> ID {
        ID(self.0.table_id.to_string())
    }

    /// Whether the form takes responses, as its owner set it.
    async fn status(&self) -> GraphqlFormStatus {
        self.0.status.into()
    }

    /// Who may respond.
    async fn audience(&self) -> GraphqlFormAudience {
        self.0.audience.into()
    }

    /// The folder the form is filed in, when any.
    async fn project_id(&self) -> Option<ID> {
        self.0.project_id.map(|id| ID(id.to_string()))
    }

    /// Whether the form is kept out of Drive, as a channel poll is.
    async fn is_hidden_in_drive(&self) -> bool {
        self.0.is_hidden_in_drive
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The trashed timestamp in RFC 3339 format, when trashed.
    async fn deleted_at(&self) -> Option<String> {
        self.0.trashed_at.map(|ts| ts.to_rfc3339())
    }

    /// Common entity edges, including properties and viewer permissions.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL paired runtime entity.
pub struct GraphqlSoupHarness<E: SoupEntityEdges>(SoupHarness, E, Option<f64>);

/// A paired runtime (a macrod machine). Only attention feeds list it, for
/// the access notifications filed under it; it opens in Settings → Machines.
#[Object(name = "GraphqlSoupHarness")]
impl<E: SoupEntityEdges> GraphqlSoupHarness<E> {
    /// The harness identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Harness
    }

    /// Server-only projection facts are unavailable for runtimes.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// The machine's name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common runtime metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: None,
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The machine's name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The principal identifier of the owner: a user or a team.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// Common entity edges.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL team entity.
pub struct GraphqlSoupTeam<E: SoupEntityEdges>(SoupTeam, E, Option<f64>);

/// A team. Only attention feeds list it, for team-scoped notifications filed
/// under it, such as a vault access request.
#[Object(name = "GraphqlSoupTeam")]
impl<E: SoupEntityEdges> GraphqlSoupTeam<E> {
    /// The team identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Team
    }

    /// Server-only projection facts are unavailable for teams.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// The team's name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common team metadata; teams record no timestamps.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.clone()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: None,
            created_at: None,
            updated_at: None,
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The team's name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The user who owns the team.
    async fn owner_id(&self) -> &str {
        &self.0.owner_id
    }

    /// Common entity edges.
    #[graphql(flatten)]
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL agent session entity.
pub struct GraphqlSoupAgentSession<E: SoupEntityEdges>(SoupAgentSession<()>, E, Option<f64>);

impl<E: SoupEntityEdges> GraphqlSoupAgentSession<E> {
    /// Whether the session is archived, for adapters that must not return archived sessions.
    pub fn archived(&self) -> bool {
        self.0.archived_by.is_some()
    }
}

/// Last synchronized state of a session's linked GitHub pull request.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
pub enum GraphqlAgentPullRequestState {
    /// The pull request accepts changes.
    Open,
    /// The pull request is still a draft.
    Draft,
    /// The pull request was closed without merging.
    Closed,
    /// The pull request was merged.
    Merged,
}

impl From<AgentPullRequestState> for GraphqlAgentPullRequestState {
    fn from(state: AgentPullRequestState) -> Self {
        match state {
            AgentPullRequestState::Open => Self::Open,
            AgentPullRequestState::Draft => Self::Draft,
            AgentPullRequestState::Closed => Self::Closed,
            AgentPullRequestState::Merged => Self::Merged,
        }
    }
}

/// Who or what archived an agent session.
#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
pub enum GraphqlAgentSessionArchiveCause {
    /// A person archived it.
    User,
    /// Every pull request linked to it closed, with at least one merged.
    PullRequestMerged,
    /// The runtime session backing it was deliberately closed.
    RuntimeClosed,
}

impl From<AgentSessionArchiveCause> for GraphqlAgentSessionArchiveCause {
    fn from(cause: AgentSessionArchiveCause) -> Self {
        match cause {
            AgentSessionArchiveCause::User => Self::User,
            AgentSessionArchiveCause::PullRequestMerged => Self::PullRequestMerged,
            AgentSessionArchiveCause::RuntimeClosed => Self::RuntimeClosed,
        }
    }
}

/// GraphQL representation of the soup agent session.
#[Object(name = "GraphqlSoupAgentSession")]
impl<E> GraphqlSoupAgentSession<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::AgentSession
    }

    /// Server-only projection facts are unavailable for agent sessions.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common agent session metadata.
    ///
    /// `parent` is absent: a session is reachable through the channel thread
    /// it was opened from, but it is not contained by it the way a chat is
    /// contained by its project.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: None,
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: None,
        }
    }

    /// The name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// Whether the session is archived and read-only.
    #[graphql(deprecation = "Use archivedBy. Remove after 2026-12-03.")]
    async fn is_archived(&self) -> bool {
        self.0.archived_by.is_some()
    }

    /// Who or what archived the session, or null while it is active. An archived session is
    /// read-only.
    async fn archived_by(&self) -> Option<GraphqlAgentSessionArchiveCause> {
        self.0.archived_by.map(Into::into)
    }

    /// When the session was archived, or null while it is active.
    async fn archived_at(&self) -> Option<String> {
        self.0.archived_at.map(|at| at.to_rfc3339())
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The bot running this session.
    async fn bot_id(&self) -> ID {
        ID(self.0.bot_id.to_string())
    }

    #[graphql(flatten)]
    /// Fields hydrated through the bot domain.
    async fn agent_session_edges(&self) -> E::AgentSessionEdges {
        E::agent_session_edges(self.0.id, self.0.bot_id)
    }

    /// The runtime snapshotted when the session was created.
    async fn harness(&self) -> &str {
        &self.0.harness
    }

    /// The repository the session works with, when one was selected.
    async fn repo_url(&self) -> Option<&str> {
        self.0.repo_url.as_deref()
    }

    /// The starting branch selected for this session, not its current branch.
    async fn repo_branch(&self) -> Option<&str> {
        self.0.repo_branch.as_deref()
    }

    /// The persisted pull request associated with the session.
    async fn pull_request_url(&self) -> Option<&str> {
        self.0.pull_request_url.as_deref()
    }

    /// Last captured working branch, when the runtime has reported one.
    async fn working_branch(&self) -> Option<&str> {
        self.0.working_branch.as_deref()
    }

    /// Last synchronized state of the linked pull request, when visible.
    async fn pull_request_state(&self) -> Option<GraphqlAgentPullRequestState> {
        self.0.pull_request_state.map(Into::into)
    }

    /// The linked pull request's Macro entity, when visible to the viewer.
    async fn pull_request_id(&self) -> Option<ID> {
        self.0.pull_request_id.map(|id| ID(id.to_string()))
    }

    /// Last persisted fold turn state. Absent until an older session next runs.
    async fn turn_state(&self) -> Option<&str> {
        self.0.turn_state.as_deref()
    }

    /// The channel thread the session was opened from, when any.
    async fn thread_id(&self) -> Option<ID> {
        self.0.thread_id.map(|id| ID(id.to_string()))
    }

    /// Who started the session.
    async fn source(&self) -> graphql_soup_filter_input::GraphqlAgentSessionSource {
        self.0.source.into()
    }

    /// Where the session is shown.
    async fn visibility(&self) -> graphql_soup_filter_input::GraphqlAgentSessionVisibility {
        self.0.visibility.into()
    }

    /// Whether the session's owner follows it: they prompted it from the
    /// session itself, which lists a hidden session for them.
    async fn owner_follows(&self) -> bool {
        self.0.owner_follows
    }

    /// The session's last known status: `no_messages`, `disconnected`, or the
    /// wire name of the most recent system event (for example `session/end`).
    async fn status(&self) -> &str {
        &self.0.status
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL project entity.
pub struct GraphqlSoupProject<E: SoupEntityEdges>(SoupProject<()>, E, Option<f64>);

/// GraphQL representation of the soup project.
#[Object(name = "GraphqlSoupProject")]
impl<E> GraphqlSoupProject<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Project
    }

    /// Server-only projection facts are unavailable for projects.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        Some(self.0.name.clone())
    }

    /// Common project metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.owner_id.principal_id()),
            owner_type: Some(self.0.owner_id.owner_type().into()),
            parent: self
                .0
                .parent_id
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: self.0.deleted_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The principal identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.owner_id.principal_id()
    }

    /// The kind of principal `ownerId` names.
    async fn owner_type(&self) -> GraphqlOwnerType {
        self.0.owner_id.owner_type().into()
    }

    /// The identifier of the parent.
    async fn parent_id(&self) -> Option<ID> {
        self.0.parent_id.map(|id| ID(id.to_string()))
    }

    /// Linked user-facing project (initiative) identifier when this folder backs a project.
    async fn initiative_id(&self) -> Option<ID> {
        self.0.initiative_id.map(|id| ID(id.to_string()))
    }

    /// Entity-owned icon and color overrides, populated from the linked project for backing folders.
    async fn appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.appearance.clone().map(Json)
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The deleted timestamp in RFC 3339 format.
    async fn deleted_at(&self) -> Option<String> {
        self.0.deleted_at.map(|ts| ts.to_rfc3339())
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// Legacy contact-keyed participant, retained for older clients during rollout.
#[derive(SimpleObject)]
pub struct GraphqlSoupEmailParticipant {
    /// The referenced address-book contact's identifier.
    id: ID,
    /// The message-specific sender fields exposed by the legacy participant.
    #[graphql(flatten)]
    sender: GraphqlSoupEmailSender,
}

impl GraphqlSoupEmailParticipant {
    /// Construct the legacy participant representation.
    pub fn new(value: &SoupContact) -> Self {
        Self {
            id: ID(value.id.to_string()),
            sender: GraphqlSoupEmailSender::new(value),
        }
    }
}

/// One page's row for an email thread, embedded in the thread per list.
///
/// An embedded value with no `id`: each list picks its own message, so
/// these fields must not overwrite the thread's shared preview fields.
#[derive(SimpleObject)]
pub struct GraphqlSoupEmailPagePreview {
    /// The page's sort timestamp, in RFC 3339 format.
    sort_ts: String,
    /// The subject of the message the page picks.
    subject: Option<String>,
    /// The snippet of the message the page picks, never a body.
    snippet: Option<String>,
    /// Whether the message the page picks is a draft.
    is_draft: bool,
    /// The sender email.
    sender_email: Option<String>,
    /// The sender name.
    sender_name: Option<String>,
    /// The sender photo url.
    sender_photo_url: Option<String>,
}

/// A thread-local sender with the display name from their message.
///
/// This is an embedded value: different messages from one contact can carry
/// different names, so the contact ID must not normalize them into one record.
#[derive(SimpleObject)]
pub struct GraphqlSoupEmailSender {
    /// The referenced address-book contact's identifier.
    contact_id: ID,
    /// The identifier of the link.
    link_id: ID,
    /// The name.
    name: Option<String>,
    /// The email.
    email: Option<String>,
    /// The sfs photo url.
    sfs_photo_url: Option<String>,
}

impl GraphqlSoupEmailSender {
    /// Construct a thread-local sender from the Soup model.
    pub fn new(value: &SoupContact) -> Self {
        Self {
            contact_id: ID(value.id.to_string()),
            link_id: ID(value.link_id.to_string()),
            name: value.name.clone(),
            email: value.email_address.clone(),
            sfs_photo_url: value.sfs_photo_url.clone(),
        }
    }
}

/// GraphQL representation of the soup email attachment.
#[derive(SimpleObject)]
pub struct GraphqlSoupEmailAttachment {
    /// The unique identifier.
    id: ID,
    /// The identifier of the message.
    message_id: ID,
    /// The identifier of the provider attachment.
    provider_attachment_id: Option<String>,
    /// The filename.
    filename: Option<String>,
    /// The mime type.
    mime_type: Option<String>,
    /// The size bytes.
    size_bytes: Option<i64>,
    /// The identifier of the content.
    content_id: Option<String>,
    /// The created timestamp in RFC 3339 format.
    created_at: String,
}

impl GraphqlSoupEmailAttachment {
    /// Construct a GraphQL email attachment from the Soup model.
    pub fn new(value: &SoupAttachment) -> Self {
        Self {
            id: ID(value.id.to_string()),
            message_id: ID(value.message_id.to_string()),
            provider_attachment_id: value.provider_attachment_id.clone(),
            filename: value.filename.clone(),
            mime_type: value.mime_type.clone(),
            size_bytes: value.size_bytes,
            content_id: value.content_id.clone(),
            created_at: value.created_at.to_rfc3339(),
        }
    }
}

/// GraphQL email thread entity.
pub struct GraphqlSoupEmailThread<E: SoupEntityEdges>(
    SoupEnrichedEmailThreadPreview<()>,
    E,
    Option<f64>,
);

/// GraphQL representation of the soup email thread.
#[Object(name = "GraphqlSoupEmailThread")]
impl<E> GraphqlSoupEmailThread<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.thread.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::EmailThread
    }

    /// Opaque server-only facts used by the offline Mail projection.
    async fn cache_projection(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<SoupCacheProjection>> {
        Ok(self
            .1
            .resolve_email_cache_projection(ctx, self.0.thread.id)
            .await?
            .map(SoupCacheProjection))
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        self.0.thread.name.clone()
    }

    /// Common email-thread metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.thread.owner_id.as_ref().to_owned()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: self
                .0
                .thread
                .project_id
                .as_ref()
                .map(|id| graphql_entity(entity_kind::EntityType::Project, id)),
            created_at: Some(self.0.thread.created_at.to_rfc3339()),
            updated_at: Some(self.0.thread.updated_at.to_rfc3339()),
            viewed_at: self.0.thread.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: None,
        }
    }

    /// The identifier of the provider.
    async fn provider_id(&self) -> Option<&str> {
        self.0.thread.provider_id.as_deref()
    }

    /// The identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.thread.owner_id.as_ref().to_owned()
    }

    /// Whether the thread should appear in the inbox.
    async fn inbox_visible(&self) -> bool {
        self.0.thread.inbox_visible
    }

    /// The name.
    async fn name(&self) -> Option<&str> {
        self.0.thread.name.as_deref()
    }

    /// The snippet.
    async fn snippet(&self) -> Option<&str> {
        self.0.thread.snippet.as_deref()
    }

    /// The sender email.
    async fn sender_email(&self) -> Option<&str> {
        self.0.thread.sender_email.as_deref()
    }

    /// The sender name.
    async fn sender_name(&self) -> Option<&str> {
        self.0.thread.sender_name.as_deref()
    }

    /// The sender photo url.
    async fn sender_photo_url(&self) -> Option<&str> {
        self.0.thread.sender_photo_url.as_deref()
    }

    /// Whether the thread has been read.
    async fn is_read(&self) -> bool {
        self.0.thread.is_read
    }

    /// Whether the thread contains a draft.
    async fn is_draft(&self) -> bool {
        self.0.thread.is_draft
    }

    /// Whether the thread is marked important.
    async fn is_important(&self) -> bool {
        self.0.thread.is_important
    }

    /// The denormalized `email_threads.is_signal` importance classification —
    /// the same flag the soup Importance filter evaluates, distinct from
    /// `is_important` (Gmail's IMPORTANT label).
    async fn is_signal(&self) -> bool {
        self.0.thread.is_signal
    }

    /// The identifier of the project.
    async fn project_id(&self) -> Option<ID> {
        self.0.thread.project_id.as_ref().map(|id| ID(id.clone()))
    }

    /// Timestamp used for email thread sorting, in RFC 3339 format.
    async fn sort_ts(&self) -> String {
        self.0.thread.sort_ts.to_rfc3339()
    }

    /// The row the page that returned this thread shows: its sort timestamp
    /// and the message its `emailView` and filters pick (for Spam and Trash,
    /// the newest matching message in the folder). The plain `name`,
    /// `snippet`, sender and `sortTs` fields carry the same values, but a
    /// client cache shares those across every view and the thread itself.
    /// Pass a key of the page's list (its view, filters and sort) as `page`
    /// to cache this row per list: `page` only keys the cache and never
    /// changes the value.
    async fn page_preview(
        &self,
        #[graphql(name = "page")] _page: String,
    ) -> GraphqlSoupEmailPagePreview {
        let thread = &self.0.thread;
        GraphqlSoupEmailPagePreview {
            sort_ts: thread.sort_ts.to_rfc3339(),
            subject: thread.name.clone(),
            snippet: thread.snippet.clone(),
            is_draft: thread.is_draft,
            sender_email: thread.sender_email.clone(),
            sender_name: thread.sender_name.clone(),
            sender_photo_url: thread.sender_photo_url.clone(),
        }
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.thread.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.thread.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.thread.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The attachment count.
    async fn attachment_count(&self) -> usize {
        self.0.attachments.len()
    }

    /// The participant count.
    async fn participant_count(&self) -> usize {
        self.0.participants.len()
    }

    /// Legacy contact-keyed participants. Use senders for message-specific names.
    #[graphql(deprecation = "Use senders to preserve message-specific display names.")]
    async fn participants(&self) -> Vec<GraphqlSoupEmailParticipant> {
        self.0
            .participants
            .iter()
            .map(GraphqlSoupEmailParticipant::new)
            .collect()
    }

    /// Senders with message-specific display names, embedded in this thread.
    async fn senders(&self) -> Vec<GraphqlSoupEmailSender> {
        self.0
            .participants
            .iter()
            .map(GraphqlSoupEmailSender::new)
            .collect()
    }

    /// The attachments.
    async fn attachments(&self) -> Vec<GraphqlSoupEmailAttachment> {
        self.0
            .attachments
            .iter()
            .map(GraphqlSoupEmailAttachment::new)
            .collect()
    }

    /// The labels.
    async fn labels(&self) -> Vec<GraphqlEmailLabel> {
        self.0
            .labels
            .iter()
            .map(|label| {
                GraphqlEmailLabel::new(
                    label.id,
                    label.link_id,
                    label.provider_label_id.clone(),
                    label.name.clone(),
                    label.created_at,
                    match label.message_list_visibility {
                        SoupMessageListVisibility::Show => {
                            email_core::models::MessageListVisibility::Show
                        }
                        SoupMessageListVisibility::Hide => {
                            email_core::models::MessageListVisibility::Hide
                        }
                    },
                    match label.label_list_visibility {
                        SoupLabelListVisibility::LabelShow => {
                            email_core::models::LabelListVisibility::LabelShow
                        }
                        SoupLabelListVisibility::LabelShowIfUnread => {
                            email_core::models::LabelListVisibility::LabelShowIfUnread
                        }
                        SoupLabelListVisibility::LabelHide => {
                            email_core::models::LabelListVisibility::LabelHide
                        }
                    },
                    match label.type_ {
                        SoupLabelType::System => email_core::models::LabelType::System,
                        SoupLabelType::User => email_core::models::LabelType::User,
                    },
                )
            })
            .collect()
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }

    /// the email thread edge
    #[graphql(flatten)]
    async fn email_thread_edges(&self) -> E::EmailThreadEdges {
        E::email_thread_edges(self.0.thread.id)
    }
}

/// GraphQL channel participant.
pub struct GraphqlSoupChannelParticipant(ChannelParticipant);

/// GraphQL representation of the soup channel participant.
#[Object]
impl GraphqlSoupChannelParticipant {
    /// The identifier of the channel.
    async fn channel_id(&self) -> ID {
        ID(self.0.channel_id.0.to_string())
    }

    /// The identifier of the user.
    async fn user_id(&self) -> String {
        self.0.user_id.as_ref().to_owned()
    }

    /// The role.
    async fn role(&self) -> &'static str {
        match self.0.role {
            soup_types::comms::ParticipantRole::Owner => "owner",
            soup_types::comms::ParticipantRole::Admin => "admin",
            soup_types::comms::ParticipantRole::Member => "member",
        }
    }

    /// The joined timestamp in RFC 3339 format.
    async fn joined_at(&self) -> String {
        self.0.joined_at.to_rfc3339()
    }

    /// The left timestamp in RFC 3339 format.
    async fn left_at(&self) -> Option<String> {
        self.0.left_at.map(|ts| ts.to_rfc3339())
    }
}

/// GraphQL channel bot participant.
pub struct GraphqlSoupChannelBotParticipant(ChannelBotParticipant);

/// A bot that participates in a soup channel.
#[Object]
impl GraphqlSoupChannelBotParticipant {
    /// The identifier of the channel.
    async fn channel_id(&self) -> ID {
        ID(self.0.channel_id.0.to_string())
    }

    /// The identifier of the bot.
    async fn bot_id(&self) -> ID {
        ID(self.0.bot_id.to_string())
    }

    /// The role.
    async fn role(&self) -> &'static str {
        match self.0.role {
            soup_types::comms::ParticipantRole::Owner => "owner",
            soup_types::comms::ParticipantRole::Admin => "admin",
            soup_types::comms::ParticipantRole::Member => "member",
        }
    }

    /// The joined timestamp in RFC 3339 format.
    async fn joined_at(&self) -> String {
        self.0.joined_at.to_rfc3339()
    }

    /// The left timestamp in RFC 3339 format.
    async fn left_at(&self) -> Option<String> {
        self.0.left_at.map(|ts| ts.to_rfc3339())
    }
}

/// Embedded, non-normalized channel-message preview.
///
/// This exposes `messageId`, not `id`, so partial preview data cannot
/// overwrite a canonical channel-message record in normalized caches.
pub struct GraphqlSoupChannelMessagePreview {
    /// Partial message projection returned with a channel.
    message: ChannelMessage,
    /// Parent channel identity omitted by the REST preview projection.
    channel_id: Uuid,
}

impl GraphqlSoupChannelMessagePreview {
    /// Construct an embedded preview with its parent channel identity.
    fn new(message: ChannelMessage, channel_id: Uuid) -> Self {
        Self {
            message,
            channel_id,
        }
    }
}

/// GraphQL representation of the soup channel message.
#[Object]
impl GraphqlSoupChannelMessagePreview {
    /// The projected message identifier.
    async fn message_id(&self) -> ID {
        ID(self.message.message_id.to_string())
    }

    /// The parent channel identifier.
    async fn channel_id(&self) -> ID {
        ID(self.channel_id.to_string())
    }

    /// The identifier of the thread.
    async fn thread_id(&self) -> Option<ID> {
        self.message.thread_id.map(|id| ID(id.to_string()))
    }

    /// The identifier of the sender.
    async fn sender_id(&self) -> &str {
        &self.message.sender_id
    }

    /// The content.
    async fn content(&self) -> &str {
        &self.message.content
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.message.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.message.updated_at.to_rfc3339()
    }

    /// The deleted timestamp in RFC 3339 format.
    async fn deleted_at(&self) -> Option<String> {
        self.message.deleted_at.map(|ts| ts.to_rfc3339())
    }

    /// The mentions.
    async fn mentions(&self) -> &[String] {
        &self.message.mentions
    }
}

/// Persona of the viewer's DM with an agent, embedded in its channel.
///
/// It has no `id`: `botId` refers to the persona rather than identifying this
/// value, and a viewer has at most one DM per persona.
pub struct GraphqlSoupChannelAgentDm(SoupAgentDmProfile);

/// The persona an agent DM shows, as the channel list reads it. Embedded in its
/// channel, with no `id`. The name is "Unavailable agent" when the persona has no
/// profile.
#[Object]
impl GraphqlSoupChannelAgentDm {
    /// The persona's bot identifier.
    async fn bot_id(&self) -> ID {
        ID(self.0.bot_id.to_string())
    }

    /// The persona's display name.
    async fn name(&self) -> &str {
        &self.0.name
    }

    /// The persona's avatar URL, when it has one.
    async fn avatar_url(&self) -> Option<&str> {
        self.0.avatar_url.as_deref()
    }
}

/// A member the viewer would not know a channel by, embedded in its channel
/// with no `id`.
pub struct GraphqlSoupChannelOutsideMember(SoupChannelOutsideMember);

/// A person outside the viewer's team and work domain who belongs to the
/// channel, as channel name search reads them. Embedded, with no `id`.
#[Object]
impl GraphqlSoupChannelOutsideMember {
    /// Display name, when the person has one.
    async fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }

    /// Address, lowercased.
    async fn email(&self) -> &str {
        &self.0.email
    }

    /// The address's work domain; null for a free-mail or other generic
    /// domain.
    async fn domain(&self) -> Option<&str> {
        self.0.work_domain.as_deref()
    }
}

/// GraphQL channel entity.
pub struct GraphqlSoupChannel<E: SoupEntityEdges>(SoupChannel, E, Option<f64>);

impl<E: SoupEntityEdges> GraphqlSoupChannel<E> {
    /// Return the stable GraphQL name for a channel type.
    fn channel_type_name(channel_type: ChannelType) -> &'static str {
        match channel_type {
            ChannelType::Public => "public",
            ChannelType::Private => "private",
            ChannelType::DirectMessage => "direct_message",
            ChannelType::Team => "team",
        }
    }
}

/// GraphQL representation of the soup channel.
#[Object(name = "GraphqlSoupChannel")]
impl<E> GraphqlSoupChannel<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.channel.channel.id.0.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Channel
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible display name.
    async fn display_name(&self) -> Option<String> {
        self.0.channel.channel.name.clone()
    }

    /// Common channel metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.channel.channel.owner_id.as_ref().to_owned()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: self
                .0
                .channel
                .channel
                .team_id
                .map(|id| graphql_entity(entity_kind::EntityType::Team, id)),
            created_at: Some(self.0.channel.channel.created_at.to_rfc3339()),
            updated_at: Some(self.0.channel.channel.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: None,
        }
    }

    /// The name the viewer sees: the stored name, or for an unnamed channel
    /// one derived for the viewer (a DM shows the other participant, a group
    /// its other participants). An agent DM shows its persona's name.
    async fn name(&self) -> Option<&str> {
        self.0.channel.channel.name.as_deref()
    }

    /// The channel type.
    async fn channel_type(&self) -> &'static str {
        Self::channel_type_name(self.0.channel.channel.channel_type)
    }

    /// The identifier of the owner.
    async fn owner_id(&self) -> String {
        self.0.channel.channel.owner_id.as_ref().to_owned()
    }

    /// The identifier of the organization.
    async fn organization_id(&self) -> Option<ID> {
        self.0
            .channel
            .channel
            .org_id
            .as_ref()
            .map(|id| ID(id.0.to_string()))
    }

    /// The identifier of the team.
    async fn team_id(&self) -> Option<ID> {
        self.0.channel.channel.team_id.map(|id| ID(id.to_string()))
    }

    /// Whether members of the channel's team join it automatically.
    async fn auto_join_team(&self) -> bool {
        self.0.channel.channel.auto_join_team
    }

    /// The persona, when this is the viewer's private conversation with an
    /// agent; null for every other channel.
    async fn agent_dm(&self) -> Option<GraphqlSoupChannelAgentDm> {
        self.0.agent_dm.clone().map(GraphqlSoupChannelAgentDm)
    }

    /// Up to 20 active members outside the viewer's team and work domain, so
    /// search finds a channel by the people it was made with. Empty unless
    /// the channel has a name and the viewer is a member.
    async fn outside_members(&self) -> Vec<GraphqlSoupChannelOutsideMember> {
        self.0
            .outside_members
            .iter()
            .cloned()
            .map(GraphqlSoupChannelOutsideMember)
            .collect()
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.channel.channel.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.channel.channel.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The interacted timestamp in RFC 3339 format.
    async fn interacted_at(&self) -> Option<String> {
        self.0.interacted_at.map(|ts| ts.to_rfc3339())
    }

    /// Whether the requesting user is an active participant of the channel.
    async fn is_participant(&self) -> bool {
        self.0.channel.is_participant
    }

    /// The participant count.
    async fn participant_count(&self) -> usize {
        self.0.channel.participants.len()
    }

    /// The identifiers of the participants.
    async fn participant_ids(&self) -> Vec<String> {
        self.0
            .channel
            .participants
            .iter()
            .map(|participant| participant.user_id.as_ref().to_owned())
            .collect()
    }

    /// The participants.
    async fn participants(&self) -> Vec<GraphqlSoupChannelParticipant> {
        self.0
            .channel
            .participants
            .iter()
            .cloned()
            .map(GraphqlSoupChannelParticipant)
            .collect()
    }

    /// The bots that participate in the channel. `participants` lists users only.
    async fn bot_participants(&self) -> Vec<GraphqlSoupChannelBotParticipant> {
        self.0
            .channel
            .bot_participants
            .iter()
            .cloned()
            .map(GraphqlSoupChannelBotParticipant)
            .collect()
    }

    /// The latest message.
    async fn latest_message(&self) -> Option<GraphqlSoupChannelMessagePreview> {
        let channel_id = self.0.channel.channel.id.0;
        self.0
            .latest_message
            .latest_message
            .clone()
            .map(|message| GraphqlSoupChannelMessagePreview::new(message, channel_id))
    }

    /// The latest non thread message.
    async fn latest_non_thread_message(&self) -> Option<GraphqlSoupChannelMessagePreview> {
        let channel_id = self.0.channel.channel.id.0;
        self.0
            .latest_message
            .latest_non_thread_message
            .clone()
            .map(|message| GraphqlSoupChannelMessagePreview::new(message, channel_id))
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// Canonical GraphQL channel-message entity represented by a top-level Soup
/// thread row.
pub struct GraphqlSoupChannelMessage<E: SoupEntityEdges>(SoupChannelThread, E, Option<f64>);

/// GraphQL representation of the soup channel thread.
#[Object(name = "GraphqlSoupChannelMessage")]
impl<E> GraphqlSoupChannelMessage<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::ChannelMessage
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// Channel messages do not have a separate display name.
    async fn display_name(&self) -> Option<String> {
        None
    }

    /// The message content.
    async fn content(&self) -> &str {
        &self.0.content
    }

    /// Common channel-message metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.sender_id.clone()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: Some(graphql_entity(
                entity_kind::EntityType::Channel,
                self.0.channel_id,
            )),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: self.0.deleted_at.map(|ts| ts.to_rfc3339()),
        }
    }

    /// The identifier of the channel.
    async fn channel_id(&self) -> ID {
        ID(self.0.channel_id.to_string())
    }

    /// The identifier of the sender.
    async fn sender_id(&self) -> &str {
        &self.0.sender_id
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The effective updated timestamp in RFC 3339 format.
    async fn effective_updated_at(&self) -> String {
        self.0.effective_updated_at().to_rfc3339()
    }

    /// The reply count.
    async fn reply_count(&self) -> i64 {
        self.0.thread.reply_count
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL representation of the soup call participant.
#[derive(SimpleObject)]
pub struct GraphqlSoupCallParticipant {
    /// The identifier of the user.
    user_id: String,
    /// The joined timestamp in RFC 3339 format.
    joined_at: String,
    /// The left timestamp in RFC 3339 format.
    left_at: Option<String>,
}

impl GraphqlSoupCallParticipant {
    /// Construct a GraphQL call participant from the Soup model.
    pub fn new(value: &SoupCallRecordParticipant) -> Self {
        Self {
            user_id: value.user_id.clone(),
            joined_at: value.joined_at.to_rfc3339(),
            left_at: value.left_at.map(|ts| ts.to_rfc3339()),
        }
    }
}

/// GraphQL representation of a non-account call guest.
#[derive(SimpleObject)]
pub struct GraphqlSoupCallGuest {
    /// Opaque guest identity; matches the guest's transcript speaker id.
    id: ID,
    /// Guest-provided display name.
    display_name: String,
    /// The joined timestamp in RFC 3339 format.
    joined_at: String,
    /// The left timestamp in RFC 3339 format.
    left_at: Option<String>,
}

impl GraphqlSoupCallGuest {
    /// Construct a GraphQL call guest from the Soup model.
    pub fn new(value: &SoupCallRecordGuest) -> Self {
        Self {
            id: ID(value.id.to_string()),
            display_name: value.display_name.clone(),
            joined_at: value.joined_at.to_rfc3339(),
            left_at: value.left_at.map(|ts| ts.to_rfc3339()),
        }
    }
}

/// GraphQL call entity.
pub struct GraphqlSoupCall<E: SoupEntityEdges>(SoupCallRecord<()>, E, Option<f64>);

/// GraphQL representation of the soup call.
#[Object(name = "GraphqlSoupCall")]
impl<E> GraphqlSoupCall<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.call_id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::Call
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible call name.
    async fn display_name(&self) -> Option<String> {
        self.0
            .custom_name
            .clone()
            .or_else(|| self.0.channel_name.clone())
    }

    /// Common call metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: Some(self.0.created_by.clone()),
            owner_type: Some(GraphqlOwnerType::User),
            parent: self
                .0
                .channel_id
                .map(|id| graphql_entity(entity_kind::EntityType::Channel, id)),
            created_at: Some(self.0.started_at.to_rfc3339()),
            updated_at: self.0.ended_at.map(|ts| ts.to_rfc3339()),
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The identifier of the channel.
    async fn channel_id(&self) -> Option<ID> {
        self.0.channel_id.map(|id| ID(id.to_string()))
    }

    /// The channel name.
    async fn channel_name(&self) -> Option<&str> {
        self.0.channel_name.as_deref()
    }

    /// The user who created the call.
    async fn created_by(&self) -> &str {
        &self.0.created_by
    }

    /// The custom name.
    async fn custom_name(&self) -> Option<&str> {
        self.0.custom_name.as_deref()
    }

    /// The name.
    async fn name(&self) -> Option<&str> {
        self.0
            .custom_name
            .as_deref()
            .or(self.0.channel_name.as_deref())
    }

    /// The summary.
    async fn summary(&self) -> Option<&str> {
        self.0.summary.as_deref()
    }

    /// The started timestamp in RFC 3339 format.
    async fn started_at(&self) -> String {
        self.0.started_at.to_rfc3339()
    }

    /// The ended timestamp in RFC 3339 format.
    async fn ended_at(&self) -> Option<String> {
        self.0.ended_at.map(|ts| ts.to_rfc3339())
    }

    /// The duration ms.
    async fn duration_ms(&self) -> Option<i64> {
        self.0.duration_ms
    }

    /// Whether the call is currently active.
    async fn is_active(&self) -> bool {
        self.0.is_active
    }

    /// The status.
    async fn status(&self) -> &'static str {
        match self.0.status {
            item_filters::CallStatus::Attended => "ATTENDED",
            item_filters::CallStatus::Missed => "MISSED",
            item_filters::CallStatus::Unattended => "UNATTENDED",
        }
    }

    /// Whether the requesting user attended this call.
    async fn attended(&self) -> bool {
        self.0.attended
    }

    /// The participant count.
    async fn participant_count(&self) -> usize {
        self.0.participants.len()
    }

    /// The identifiers of the participants.
    async fn participant_ids(&self) -> Vec<String> {
        self.0
            .participants
            .iter()
            .map(|participant| participant.user_id.clone())
            .collect()
    }

    /// The participants.
    async fn participants(&self) -> Vec<GraphqlSoupCallParticipant> {
        self.0
            .participants
            .iter()
            .map(GraphqlSoupCallParticipant::new)
            .collect()
    }

    /// Non-account guests who attended the call.
    async fn guests(&self) -> Vec<GraphqlSoupCallGuest> {
        self.0
            .guests
            .iter()
            .map(GraphqlSoupCallGuest::new)
            .collect()
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

pub use crm_contact::GraphqlSoupCrmContact;
mod crm_contact;
pub use reminder::{
    GraphqlReminderScheduleType, GraphqlSoupReminder, GraphqlSoupReminderReference,
};
mod reminder;

/// GraphQL CRM company entity.
pub struct GraphqlSoupCrmCompany<E: SoupEntityEdges>(SoupCrmCompany<()>, E, Option<f64>);

/// GraphQL representation of the soup crm company.
#[Object(name = "GraphqlSoupCrmCompany")]
impl<E> GraphqlSoupCrmCompany<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::CrmCompany
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// User-visible company name.
    async fn display_name(&self) -> Option<String> {
        self.0.name.clone()
    }

    /// Common CRM-company metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: None,
            owner_type: None,
            parent: Some(graphql_entity(
                entity_kind::EntityType::Team,
                self.0.team_id,
            )),
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: self.0.viewed_at.map(|ts| ts.to_rfc3339()),
            deleted_at: None,
        }
    }

    /// The identifier of the team.
    async fn team_id(&self) -> ID {
        ID(self.0.team_id.to_string())
    }

    /// The name.
    async fn name(&self) -> Option<&str> {
        self.0.name.as_deref()
    }

    /// The description.
    async fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }

    /// Effective logo URL: the custom static image, or the primary domain's resolved logo.
    async fn icon_url(&self) -> Option<&str> {
        self.0.icon_url.as_deref()
    }

    /// Custom static image id; absent when using the automatic domain logo.
    async fn custom_logo_file_id(&self) -> Option<async_graphql::ID> {
        self.0
            .custom_logo_file_id
            .map(|id| async_graphql::ID(id.to_string()))
    }

    /// Whether email sync is enabled for this company.
    async fn email_sync(&self) -> bool {
        self.0.email_sync
    }

    /// Whether the company is hidden from CRM listings.
    async fn hidden(&self) -> bool {
        self.0.hidden
    }

    /// Whether the company is private: only its owner, the viewer, sees it.
    async fn private(&self) -> bool {
        self.0.private
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    /// The viewed timestamp in RFC 3339 format.
    async fn viewed_at(&self) -> Option<String> {
        self.0.viewed_at.map(|ts| ts.to_rfc3339())
    }

    /// The domains.
    async fn domains(&self) -> Vec<String> {
        self.0
            .domains
            .iter()
            .map(|domain| domain.domain.clone())
            .collect()
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// CRM-record fields, such as the pipeline rows referencing the company.
    #[graphql(flatten)]
    async fn crm_record_edges(&self) -> E::CrmRecordEdges {
        E::crm_record_edges(
            entity_kind::EntityType::CrmCompany.with_entity_string(self.0.id.to_string()),
        )
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// GraphQL foreign entity.
pub struct GraphqlSoupForeignEntity<E: SoupEntityEdges>(SoupForeignEntity, E, Option<f64>);

/// GraphQL representation of the soup foreign entity.
#[Object(name = "GraphqlSoupForeignEntity")]
impl<E> GraphqlSoupForeignEntity<E>
where
    E: SoupEntityEdges,
{
    /// The unique identifier.
    async fn id(&self) -> ID {
        ID(self.0.id.to_string())
    }

    /// Canonical entity kind.
    async fn entity_type(&self) -> GraphqlSoupEntityType {
        GraphqlSoupEntityType::ForeignEntity
    }

    /// Opaque cache projection metadata, unavailable for this entity variant.
    async fn cache_projection(&self) -> Option<SoupCacheProjection> {
        None
    }

    /// Foreign entities do not expose a common display name.
    async fn display_name(&self) -> Option<String> {
        None
    }

    /// Common foreign-entity metadata.
    async fn metadata(&self) -> GraphqlEntityMetadata {
        GraphqlEntityMetadata {
            owner_id: None,
            owner_type: None,
            parent: None,
            created_at: Some(self.0.created_at.to_rfc3339()),
            updated_at: Some(self.0.updated_at.to_rfc3339()),
            viewed_at: None,
            deleted_at: None,
        }
    }

    /// The identifier of the foreign entity.
    async fn foreign_entity_id(&self) -> &str {
        &self.0.foreign_entity_id
    }

    /// The foreign entity source.
    async fn foreign_entity_source(&self) -> &str {
        &self.0.foreign_entity_source
    }

    /// The identifier of the stored for.
    async fn stored_for_id(&self) -> &str {
        &self.0.stored_for_id
    }

    /// The stored for auth entity.
    async fn stored_for_auth_entity(&self) -> &str {
        &self.0.stored_for_auth_entity
    }

    /// Source-specific metadata.
    async fn source_metadata(&self) -> Json<Value> {
        Json(self.0.metadata.clone())
    }

    /// The created timestamp in RFC 3339 format.
    async fn created_at(&self) -> String {
        self.0.created_at.to_rfc3339()
    }

    /// The updated timestamp in RFC 3339 format.
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }

    #[graphql(flatten)]
    /// The edges.
    async fn edges(&self) -> E {
        self.1.clone()
    }

    /// The viewer's frecency score for this entity, when loaded.
    async fn frecency_score(&self) -> Option<f64> {
        self.2
    }
}

/// Implement interface-only dispatch methods for fields whose concrete
/// GraphQL definitions are supplied by the flattened edge object.
macro_rules! impl_common_interface_edges {
    ($($entity:ident),+ $(,)?) => {
        $(
            impl<E: SoupEntityEdges> $entity<E> {
                /// Resolve shared properties through the composed edge adapter.
                async fn interface_properties(
                    &self,
                    ctx: &Context<'_>,
                ) -> async_graphql::Result<Vec<E::Property>> {
                    self.1.resolve_properties(ctx).await
                }

                /// Resolve shared notifications through the composed edge adapter.
                async fn interface_notifications(
                    &self,
                    ctx: &Context<'_>,
                    filter: Option<E::NotificationFilter>,
                    limit: Option<i32>,
                ) -> async_graphql::Result<Vec<E::Notification>> {
                    self.1.resolve_notifications(ctx, filter, limit).await
                }

                /// Resolve shared favorite state through the composed edge adapter.
                async fn interface_is_favorited(
                    &self,
                    ctx: &Context<'_>,
                ) -> async_graphql::Result<bool> {
                    self.1.resolve_is_favorited(ctx).await
                }

                /// Resolve shared viewer permission through the composed edge adapter.
                async fn interface_viewer_permission(
                    &self,
                    ctx: &Context<'_>,
                ) -> async_graphql::Result<Option<GraphqlEntityPermission>> {
                    self.1.resolve_viewer_permission(ctx).await
                }

                /// Resolve shared activity through the composed edge adapter.
                async fn interface_activity(
                    &self,
                    ctx: &Context<'_>,
                    limit: Option<i32>,
                ) -> async_graphql::Result<Vec<E::ActivityEvent>> {
                    self.1.resolve_activity(ctx, limit).await
                }

                /// Resolve shared share provenance through the composed edge adapter.
                async fn interface_share_provenance(
                    &self,
                    ctx: &Context<'_>,
                ) -> async_graphql::Result<Option<GraphqlShareProvenance>> {
                    self.1.resolve_share_provenance(ctx).await
                }
            }
        )+
    };
}

impl_common_interface_edges!(
    GraphqlSoupCalendarEvent,
    GraphqlSoupDocument,
    GraphqlSoupChat,
    GraphqlSoupProject,
    GraphqlSoupInitiative,
    GraphqlSoupEmailThread,
    GraphqlSoupChannel,
    GraphqlSoupChannelMessage,
    GraphqlSoupCall,
    GraphqlSoupCrmCompany,
    GraphqlSoupCrmContact,
    GraphqlSoupForeignEntity,
    GraphqlSoupAgentSession,
    GraphqlSoupDatabaseRow,
    GraphqlSoupDatabase,
    GraphqlSoupForm,
    GraphqlSoupHarness,
    GraphqlSoupTeam,
    GraphqlSoupReminder,
);

/// Realtime Soup patch represented as exactly one update or cache deletion.
#[derive(Union)]
pub enum SoupPatch<E: SoupEntityEdges> {
    /// An entity that was created or updated.
    Updated(SoupUpdated<E>),
    /// A normalized entity record that must be deleted.
    Deleted(GraphqlCacheDeletion),
}

impl<E: SoupEntityEdges> SoupPatch<E> {
    /// Construct an update only after its viewer-scoped item has been hydrated.
    pub fn updated(item: SoupProjectionHydration) -> Self {
        Self::Updated(SoupUpdated {
            item: Box::new(GraphqlSoupEntity::new_with_projection(item)),
        })
    }

    /// Construct a deletion patch for one normalized Soup entity.
    pub fn deleted(entity: Entity<'static>) -> async_graphql::Result<Self> {
        let entity_type = entity.entity_type;
        let graphql_type_name = GraphqlSoupEntity::<E>::graphql_type_name_for(entity_type)
            .ok_or_else(|| {
                async_graphql::Error::new(format!(
                    "{entity_type} cannot be represented as a Soup cache deletion"
                ))
            })?;
        Ok(Self::Deleted(GraphqlCacheDeletion::new(
            graphql_type_name,
            ID(entity.entity_id.into_owned()),
        )))
    }

    /// Hydrate an updated entity through the existing viewer-scoped Soup service.
    /// Missing items are logged and omitted; service failures remain errors.
    /// Neither outcome is interpreted as a deletion. Entity kinds Soup does not
    /// represent, such as users, have no record to patch and are omitted.
    pub async fn hydrate_updated(
        user_id: MacroUserIdStr<'static>,
        entity: Entity<'static>,
        loader: Option<&SoupItemDataLoader>,
    ) -> async_graphql::Result<Option<Self>> {
        if GraphqlSoupEntityType::try_new(entity.entity_type).is_none() {
            return Ok(None);
        }

        let loader = loader.ok_or_else(|| {
            async_graphql::Error::new("SoupItemDataLoader is required to hydrate Soup updates")
        })?;
        let item = loader
            .load_one((user_id.clone(), entity.clone()))
            .await
            .inspect_err(|error| {
                tracing::error!(
                    error = ?error,
                    user_id = %user_id,
                    entity_type = %entity.entity_type,
                    entity_id = %entity.entity_id,
                    "failed to hydrate Soup update"
                );
            })?;
        match item {
            Some(item) => Ok(Some(Self::updated(item))),
            None => {
                tracing::warn!(
                    user_id = %user_id,
                    entity_type = %entity.entity_type,
                    entity_id = %entity.entity_id,
                    "Soup update hydration returned no visible item"
                );
                Ok(None)
            }
        }
    }
}

/// Created or updated Soup entity with its current viewer-scoped data already hydrated.
pub struct SoupUpdated<E: SoupEntityEdges> {
    /// Canonical hydrated entity, never a nullable lookup result.
    item: Box<GraphqlSoupEntity<E>>,
}

/// GraphQL representation of a created or updated Soup entity.
#[Object]
impl<E: SoupEntityEdges> SoupUpdated<E> {
    /// The hydrated entity for this update.
    async fn item(&self) -> &GraphqlSoupEntity<E> {
        &self.item
    }
}
