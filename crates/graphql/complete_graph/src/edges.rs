use std::{collections::HashMap, future::Future, marker::PhantomData, pin::Pin, sync::Arc};

use async_graphql::{Context, ID, Json, Object, SimpleObject, dataloader::DataLoader};
use graphql_activity::{
    ActivityEdgeKey, GraphqlActivityEvent, SoupActivityEdgeReader, load_entity_activity,
    parse_activity_edge_limit,
};
use graphql_crm::{CrmRecord, GraphqlCrmPipelineEntry, load_pipeline_entries};
use graphql_email::{
    EmailContentKey, EmailThreadMailProjectionDataLoader, EmailThreadMetadataDataLoader,
    GraphqlEmailThreadFocus, GraphqlSoupEmailMessage, SoupEmailEdgeReader,
    email_message_selection_requires_full_payload, load_email_messages, load_email_thread_focus,
    load_email_thread_mail_projection, load_email_thread_metadata, load_latest_email_message,
};
use graphql_favorite::{EntityFavoriteEdgeReader, load_entity_favorite};
use graphql_notification::{
    GraphqlNotification, GraphqlNotificationFilter, SoupNotificationEdgeReader,
    load_entity_notifications,
};
use graphql_permission::{
    EntityPermissionDataLoader, EntityPermissionEdgeReader, GraphqlEntityPermission,
    load_entity_permission,
};
use graphql_properties::{
    EntityPropertiesDataLoader, EntityPropertyReader, GraphqlProperty, load_entity_properties,
};
use graphql_soup::SoupEntityEdges;
use graphql_time_tracking::{GraphqlTimeEntryPage, load_time_entries};
use predicate_index::{RecordKey, utc_timestamp_micros};
use soup_filter_projection::{
    MailCacheProjectionFacts, SoupCacheProjectionSupplement, encode_cache_projection_supplement,
};
use tracing::Instrument;
use uuid::Uuid;
use {
    agent_session_core::model::AgentSessionId, agent_session_core::model::SessionBot,
    agent_session_core::model::StoredAgentSessionLog,
    agent_session_core::ports::AgentSessionLogRepo, agent_session_core::ports::AgentSessionRepo,
};
use {bots_core::models::BotId, bots_core::models::BotProfile, bots_core::ports::BotRepo};

/// The item field read through the permission loader.
const VIEWER_PERMISSION_FIELD: &str = "viewerPermission";
/// The item field read through the properties loader.
const PROPERTIES_FIELD: &str = "properties";
/// The task item field read through the dependency loader.
const TASK_DEPENDENCIES_FIELD: &str = "taskDependencies";
/// Email-thread fields read through the Mail projection loader: the cache
/// projection and the Mail draft and preview fields resolved below. A field
/// added there that reads the loader belongs here.
const MAIL_PROJECTION_FIELDS: [&str; 5] = [
    "cacheProjection",
    "mailDraftState",
    "mailAllPreview",
    "mailDraftPreview",
    "mailSentPreview",
];
/// Email-thread fields read through the metadata loader: link, timestamps
/// and reminder fields resolved below.
const METADATA_FIELDS: [&str; 6] = [
    "linkId",
    "latestInboundMessageTs",
    "hasReceivedMail",
    "reminderReturnedAt",
    "latestOutboundMessageTs",
    "latestNonSpamMessageTs",
];

/// The types of the edge readers for soup
type EdgeReaders<NR, PR, ER, FR, AR, AcR> = PhantomData<fn() -> (NR, PR, ER, FR, AR, AcR)>;

/// Notification, property, email-content, favorite, permission, and activity
/// fields attached to Soup entities.
///
/// This concrete edge shape lives in the composition crate so `graphql_soup`
/// does not know which cross-domain fields are attached to its objects.
pub struct SoupEdges<NR, PR, ER, FR, AR, AcR> {
    /// Entity whose cross-domain fields are being resolved.
    entity: entity_kind::Entity<'static>,
    /// Entity whose access determines the viewer permission for this object.
    permission_entity: entity_kind::Entity<'static>,
    /// Associates the edge with its configured reader types.
    _readers: EdgeReaders<NR, PR, ER, FR, AR, AcR>,
}

impl<NR, PR, ER, FR, AR, AcR> Clone for SoupEdges<NR, PR, ER, FR, AR, AcR> {
    fn clone(&self) -> Self {
        Self {
            entity: self.entity.clone(),
            permission_entity: self.permission_entity.clone(),
            _readers: PhantomData,
        }
    }
}

impl<NR, PR, ER, FR, AR, AcR> SoupEntityEdges for SoupEdges<NR, PR, ER, FR, AR, AcR>
where
    NR: SoupNotificationEdgeReader,
    PR: EntityPropertyReader,
    ER: SoupEmailEdgeReader,
    FR: EntityFavoriteEdgeReader,
    AR: EntityPermissionEdgeReader,
    AcR: SoupActivityEdgeReader,
{
    type Property = GraphqlProperty;
    type Notification = GraphqlNotification;
    type NotificationFilter = GraphqlNotificationFilter;
    type ActivityEvent = GraphqlActivityEvent;
    type EmailThreadEdges = SoupEmailThreadEdges<ER>;
    type AgentSessionEdges = SoupAgentSessionEdges;
    type InitiativeEdges = SoupInitiativeEdges;
    type CrmRecordEdges = SoupCrmRecordEdges;
    type DocumentEdges = SoupDocumentEdges;
    type TaskDependencyState = graphql_properties::GraphqlTaskDependencyState;

    async fn resolve_task_dependencies(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> async_graphql::Result<Option<Self::TaskDependencyState>> {
        graphql_properties::load_task_dependencies(ctx, task_id).await
    }

    async fn resolve_dependent_tasks(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> async_graphql::Result<Vec<Self::TaskDependencyState>> {
        graphql_properties::load_dependent_tasks(ctx, task_id).await
    }

    async fn resolve_blocker_tasks(
        ctx: &Context<'_>,
        task_id: Uuid,
    ) -> async_graphql::Result<Vec<Self::TaskDependencyState>> {
        graphql_properties::load_blocker_tasks(ctx, task_id).await
    }

    fn from_entity(entity: entity_kind::Entity<'static>) -> Self {
        Self {
            permission_entity: entity.clone(),
            entity,
            _readers: PhantomData,
        }
    }

    fn from_channel_message(message_id: Uuid, channel_id: Uuid) -> Self {
        Self {
            entity: entity_kind::EntityType::ChannelMessage
                .with_entity_string(message_id.to_string()),
            permission_entity: entity_kind::EntityType::Channel
                .with_entity_string(channel_id.to_string()),
            _readers: PhantomData,
        }
    }

    fn email_thread_edges(thread_id: Uuid) -> Self::EmailThreadEdges {
        SoupEmailThreadEdges {
            thread_id,
            _reader: PhantomData,
        }
    }

    async fn resolve_email_cache_projection(
        &self,
        ctx: &Context<'_>,
        thread_id: Uuid,
    ) -> async_graphql::Result<Option<String>> {
        let projection = load_email_thread_mail_projection::<ER>(ctx, thread_id).await?;
        let facts = &projection.cache_facts;
        let record_key = RecordKey::new(format!("GraphqlSoupEmailThread:{thread_id}"))?;
        let build_supplement = if ctx
            .data_opt::<crate::MailCacheProfile>()
            .copied()
            .unwrap_or_default()
            .is_current()
        {
            SoupCacheProjectionSupplement::mail
        } else {
            SoupCacheProjectionSupplement::mail_legacy_v2
        };
        let supplement = build_supplement(
            record_key,
            MailCacheProjectionFacts::new(
                facts.latest_non_spam_message_ts.map(utc_timestamp_micros),
                facts.latest_outbound_message_ts.map(utc_timestamp_micros),
                facts.has_calendar_attachment,
                facts.has_thread_share,
            ),
        );
        Ok(Some(encode_cache_projection_supplement(&supplement)?))
    }

    async fn prefetch_page(
        ctx: &Context<'_>,
        edges: Vec<Self>,
        thread_ids: Vec<Uuid>,
        task_ids: Vec<Uuid>,
    ) {
        // What the page's items select decides which loaders it fills; the
        // fields and their loaders are resolved below, in this crate.
        let items = ctx.look_ahead().field("items");
        let selects = |fields: &[&str]| fields.iter().any(|field| items.field(field).exists());
        // A batch that fails is not cached: the fields load again and report
        // the failure. Unavailable threads come back as values.
        let permissions = async {
            if selects(&[VIEWER_PERMISSION_FIELD])
                && let Ok(loader) = ctx.data::<EntityPermissionDataLoader<AR>>()
            {
                let _ =
                    loader
                        .load_many(edges.iter().map(|edge| {
                            entity_kind::OwnedEntity::from(edge.permission_entity.clone())
                        }))
                        .await;
            }
        };
        let properties = async {
            if selects(&[PROPERTIES_FIELD])
                && let Ok(loader) = ctx.data::<EntityPropertiesDataLoader<PR>>()
            {
                let _ = loader
                    .load_many(
                        edges
                            .iter()
                            .map(|edge| entity_kind::OwnedEntity::from(edge.entity.clone())),
                    )
                    .await;
            }
        };
        let projections = async {
            if !thread_ids.is_empty()
                && selects(&MAIL_PROJECTION_FIELDS)
                && let Ok(loader) = ctx.data::<EmailThreadMailProjectionDataLoader<ER>>()
            {
                let _ = loader.load_many(thread_ids.iter().copied()).await;
            }
        };
        let metadata = async {
            if !thread_ids.is_empty()
                && selects(&METADATA_FIELDS)
                && let Ok(loader) = ctx.data::<EmailThreadMetadataDataLoader<ER>>()
            {
                let _ = loader.load_many(thread_ids.iter().copied()).await;
            }
        };
        // A page's task states load in one batch instead of a few per item;
        // their property reads then hit the properties loaded above.
        let dependencies = async {
            if selects(&[TASK_DEPENDENCIES_FIELD]) {
                graphql_properties::prefetch_task_dependencies(ctx, task_ids).await;
            }
        };
        tokio::join!(permissions, properties, projections, metadata, dependencies);
    }

    fn initiative_edges(initiative_id: Uuid) -> Self::InitiativeEdges {
        SoupInitiativeEdges { initiative_id }
    }

    fn document_edges(document_id: Uuid, is_task: bool) -> Self::DocumentEdges {
        SoupDocumentEdges {
            document_id,
            is_task,
        }
    }

    fn crm_record_edges(record: entity_kind::Entity<'static>) -> Self::CrmRecordEdges {
        let id = record.entity_id.parse().ok();
        SoupCrmRecordEdges {
            record: match record.entity_type {
                entity_kind::EntityType::CrmCompany => id.map(CrmRecord::Company),
                entity_kind::EntityType::CrmContact => id.map(CrmRecord::Contact),
                _ => None,
            },
        }
    }

    fn agent_session_edges(session_id: Uuid, bot_id: Uuid) -> Self::AgentSessionEdges {
        SoupAgentSessionEdges {
            session_id: AgentSessionId::new_from_uuid(session_id),
            bot_id: BotId::new_from_uuid(bot_id),
        }
    }

    async fn resolve_properties(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<Self::Property>> {
        load_entity_properties::<PR>(ctx, self.entity.clone()).await
    }

    async fn resolve_notifications(
        &self,
        ctx: &Context<'_>,
        filter: Option<GraphqlNotificationFilter>,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<Self::Notification>> {
        load_entity_notifications::<NR>(ctx, self.entity.clone(), filter, limit).await
    }

    async fn resolve_is_favorited(&self, ctx: &Context<'_>) -> async_graphql::Result<bool> {
        load_entity_favorite::<FR>(ctx, self.entity.clone()).await
    }

    async fn resolve_viewer_permission(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlEntityPermission>> {
        load_entity_permission::<AR>(ctx, self.permission_entity.clone()).await
    }

    async fn resolve_share_provenance(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_soup::GraphqlShareProvenance>> {
        graphql_soup::load_share_provenance(ctx, &self.entity).await
    }

    async fn resolve_activity(
        &self,
        ctx: &Context<'_>,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlActivityEvent>> {
        let limit = parse_activity_edge_limit(limit)?;
        load_entity_activity::<AcR>(
            ctx,
            ActivityEdgeKey {
                entity: self.entity.clone(),
                limit,
            },
        )
        .await
    }
}

/// Bot fields presented through an agent-session edge.
#[derive(Clone, SimpleObject)]
pub struct GraphqlSessionBot {
    /// Stable global bot identity.
    id: ID,
    /// Bot display name.
    name: String,
    /// Optional bot avatar URL.
    avatar_url: Option<String>,
}

impl From<BotProfile> for GraphqlSessionBot {
    fn from(profile: BotProfile) -> Self {
        Self {
            id: ID(profile.id.to_string()),
            name: profile.name,
            avatar_url: profile.avatar_url,
        }
    }
}

/// Owned future returned by the erased bot-profile batch reader.
type BotProfileBatchFuture = Pin<
    Box<
        dyn Future<Output = Result<HashMap<BotId, BotProfile>, Arc<anyhow::Error>>>
            + Send
            + 'static,
    >,
>;

/// Type-erased batch reader kept in the concrete GraphQL DataLoader.
type BotProfileBatchReader = dyn Fn(Vec<BotId>) -> BotProfileBatchFuture + Send + Sync + 'static;

/// DataLoader implementation for bot profiles referenced by agent sessions.
pub struct AgentSessionBotLoader {
    /// Erased bots-domain repository call.
    load_batch: Arc<BotProfileBatchReader>,
}

impl async_graphql::dataloader::Loader<BotId> for AgentSessionBotLoader {
    type Value = BotProfile;
    type Error = Arc<anyhow::Error>;

    async fn load(&self, keys: &[BotId]) -> Result<HashMap<BotId, Self::Value>, Self::Error> {
        (self.load_batch)(keys.to_vec()).await
    }
}

/// Concrete request-scoped DataLoader for agent-session bot edges.
pub type AgentSessionBotDataLoader = DataLoader<AgentSessionBotLoader>;

/// Build a request-scoped DataLoader backed by the bots domain repository.
pub fn agent_session_bot_loader<R>(repo: R) -> AgentSessionBotDataLoader
where
    R: BotRepo + Clone,
{
    let load_batch = move |bot_ids: Vec<BotId>| {
        let repo = repo.clone();
        Box::pin(async move {
            repo.get_bot_profiles(&bot_ids)
                .await
                .map_err(|error| Arc::new(error.into()))
        }) as BotProfileBatchFuture
    };
    DataLoader::new(
        AgentSessionBotLoader {
            load_batch: Arc::new(load_batch),
        },
        |batch| tokio::spawn(batch.in_current_span()),
    )
}

/// Agent-session-specific fields composed from the bots and agent-session domains.
#[derive(Clone)]
pub struct SoupAgentSessionEdges {
    /// The session itself, for its log.
    session_id: AgentSessionId,
    /// Bot referenced by the session.
    bot_id: BotId,
}

/// Bot and log fields attached only to a Soup agent session.
#[Object]
impl SoupAgentSessionEdges {
    /// The bot running this session, when its profile still exists.
    async fn bot(&self, ctx: &Context<'_>) -> async_graphql::Result<Option<GraphqlSessionBot>> {
        let loader = ctx.data::<AgentSessionBotDataLoader>()?;
        let profile = loader
            .load_one(self.bot_id)
            .await
            .map_err(|error| async_graphql::Error::new(error.to_string()))?;
        Ok(profile.map(Into::into))
    }

    /// The session's raw protocol log: what the client folds into messages.
    /// Served whole, in log order, the same rows the harness's REST log
    /// endpoint serves.
    async fn log(&self, ctx: &Context<'_>) -> async_graphql::Result<GraphqlAgentSessionLog> {
        let loader = ctx.data::<AgentSessionLogDataLoader>()?;
        loader
            .load_one(self.session_id)
            .await
            .map_err(|error| async_graphql::Error::new(error.to_string()))?
            .ok_or_else(|| async_graphql::Error::new("agent session log is unavailable"))
    }
}

/// One session's raw protocol log and the agent whose messages it derives.
#[derive(Clone, SimpleObject)]
pub struct GraphqlAgentSessionLog {
    /// The bot the session runs as: the sender of every agent message.
    bot: GraphqlAgentSessionLogBot,
    /// Effective history in ascending `(createdAt, id)` order. The first row
    /// is the inclusive history boundary; a reader reconciles overlap by id.
    entries: Vec<GraphqlAgentSessionLogEntry>,
}

/// The bot as the log's reader needs it, handle included.
#[derive(Clone, SimpleObject)]
pub struct GraphqlAgentSessionLogBot {
    /// The bot's id. A message it sent has `"bot|{id}"` as its sender.
    id: ID,
    /// Display name.
    name: String,
    /// Stable `@` handle, without a leading `@`.
    handle: String,
    /// Avatar, when it has one.
    avatar_url: Option<String>,
}

impl From<SessionBot> for GraphqlAgentSessionLogBot {
    fn from(bot: SessionBot) -> Self {
        Self {
            id: ID(bot.id.to_string()),
            name: bot.name,
            handle: bot.handle,
            avatar_url: bot.avatar_url,
        }
    }
}

/// One logged frame, in the shape the fold reads: the transport row's
/// identity and time beside the frame's own `direction` and `content`.
#[derive(Clone, SimpleObject)]
pub struct GraphqlAgentSessionLogEntry {
    /// Durable transport row identity; with `createdAt`, its order cursor.
    id: ID,
    /// When the log recorded the frame.
    created_at: String,
    /// The user whose action produced the frame, absent when no user did.
    user_id: Option<String>,
    /// Which way the frame travelled: `to_server` or `to_runtime`.
    direction: String,
    /// The protocol envelope, verbatim.
    content: Json<serde_json::Value>,
}

impl TryFrom<StoredAgentSessionLog> for GraphqlAgentSessionLogEntry {
    type Error = anyhow::Error;

    fn try_from(stored: StoredAgentSessionLog) -> Result<Self, Self::Error> {
        // Serialized by the fold's own log type so the wire shape cannot
        // drift from what the fold reads back; split into the two fields
        // the schema names.
        let serde_json::Value::Object(mut frame) = serde_json::to_value(&stored.entry.content)?
        else {
            anyhow::bail!("a logged frame did not serialize to an object");
        };
        let direction = match frame.remove("direction") {
            Some(serde_json::Value::String(direction)) => direction,
            _ => anyhow::bail!("a logged frame has no direction"),
        };
        let content = frame
            .remove("content")
            .ok_or_else(|| anyhow::anyhow!("a logged frame has no content"))?;
        Ok(Self {
            id: ID(stored.id.to_string()),
            created_at: stored
                .created_at
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
            user_id: stored.entry.user_id.map(|user| user.to_string()),
            direction,
            content: Json(content),
        })
    }
}

/// Owned future returned by the erased session-log batch reader.
type AgentSessionLogBatchFuture = Pin<
    Box<
        dyn Future<
                Output = Result<
                    HashMap<AgentSessionId, GraphqlAgentSessionLog>,
                    Arc<anyhow::Error>,
                >,
            > + Send
            + 'static,
    >,
>;

/// Type-erased batch reader kept in the concrete GraphQL DataLoader.
type AgentSessionLogBatchReader =
    dyn Fn(Vec<AgentSessionId>) -> AgentSessionLogBatchFuture + Send + Sync + 'static;

/// DataLoader implementation for agent-session logs.
pub struct AgentSessionLogLoader {
    /// Erased agent-session repository call.
    load_batch: Arc<AgentSessionLogBatchReader>,
}

impl async_graphql::dataloader::Loader<AgentSessionId> for AgentSessionLogLoader {
    type Value = GraphqlAgentSessionLog;
    type Error = Arc<anyhow::Error>;

    async fn load(
        &self,
        keys: &[AgentSessionId],
    ) -> Result<HashMap<AgentSessionId, Self::Value>, Self::Error> {
        (self.load_batch)(keys.to_vec()).await
    }
}

/// Concrete request-scoped DataLoader for agent-session logs.
pub type AgentSessionLogDataLoader = DataLoader<AgentSessionLogLoader>;

/// Build a request-scoped DataLoader over the agent-session repository. One
/// request rarely asks for more than one log, so the batch is a loop; the
/// loader is for request-scoped memoization, not for batching.
pub fn agent_session_log_loader<R>(repo: R) -> AgentSessionLogDataLoader
where
    R: AgentSessionRepo + AgentSessionLogRepo + Clone,
{
    let load_batch = move |session_ids: Vec<AgentSessionId>| {
        let repo = repo.clone();
        Box::pin(async move {
            let mut logs = HashMap::with_capacity(session_ids.len());
            for session_id in session_ids {
                let session = AgentSessionRepo::get(&repo, session_id)
                    .await
                    .map_err(|error| Arc::new(anyhow::Error::new(error)))?;
                let bot = repo
                    .session_bot(session.bot_id)
                    .await
                    .map_err(|error| Arc::new(anyhow::Error::new(error)))?;
                let entries = AgentSessionLogRepo::list_by_session(&repo, session_id)
                    .await
                    .map_err(|error| Arc::new(anyhow::Error::new(error)))?
                    .into_iter()
                    .map(GraphqlAgentSessionLogEntry::try_from)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(Arc::new)?;
                logs.insert(
                    session_id,
                    GraphqlAgentSessionLog {
                        bot: bot.into(),
                        entries,
                    },
                );
            }
            Ok(logs)
        }) as AgentSessionLogBatchFuture
    };
    DataLoader::new(
        AgentSessionLogLoader {
            load_batch: Arc::new(load_batch),
        },
        |batch| tokio::spawn(batch.in_current_span()),
    )
}

/// Cross-domain fields attached to a property-bearing Soup entity.
#[Object(name = "SoupEdges")]
impl<NR, PR, ER, FR, AR, AcR> SoupEdges<NR, PR, ER, FR, AR, AcR>
where
    NR: SoupNotificationEdgeReader,
    PR: EntityPropertyReader,
    ER: SoupEmailEdgeReader,
    FR: EntityFavoriteEdgeReader,
    AR: EntityPermissionEdgeReader,
    AcR: SoupActivityEdgeReader,
{
    /// Properties assigned to this entity that the authenticated user may view.
    async fn properties(&self, ctx: &Context<'_>) -> async_graphql::Result<Vec<GraphqlProperty>> {
        self.resolve_properties(ctx).await
    }

    /// Notifications associated with this entity for the authenticated user.
    async fn notifications(
        &self,
        ctx: &Context<'_>,
        filter: Option<GraphqlNotificationFilter>,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlNotification>> {
        self.resolve_notifications(ctx, filter, limit).await
    }

    /// Whether the authenticated viewer has favorited this entity.
    async fn is_favorited(&self, ctx: &Context<'_>) -> async_graphql::Result<bool> {
        self.resolve_is_favorited(ctx).await
    }

    /// The authenticated viewer's effective permission for this entity.
    async fn viewer_permission(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlEntityPermission>> {
        self.resolve_viewer_permission(ctx).await
    }

    /// The newest activity on this entity, newest first. Loaded lazily and
    /// batched across entities; an activity outage degrades to an empty
    /// timeline. Deeper history belongs to the viewer's activity feed.
    async fn activity(
        &self,
        ctx: &Context<'_>,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlActivityEvent>> {
        self.resolve_activity(ctx, limit).await
    }

    /// How this entity reached the authenticated viewer: the most direct of
    /// their grants on it, by name first (an owner's grant counts), then a
    /// direct message, a channel, a team. `null` when no grant of the
    /// viewer's own reaches it. Read only when selected, in one lookup per
    /// batch of entities.
    async fn share_provenance(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_soup::GraphqlShareProvenance>> {
        self.resolve_share_provenance(ctx).await
    }
}

/// default limit of messages if none is provided
/// REST-compatible default number of email messages returned per page.
const DEFAULT_EMAIL_MESSAGE_LIMIT: i32 = 5;
/// max possible limit of messages
/// Maximum number of email messages one field may request.
const MAX_EMAIL_MESSAGE_LIMIT: i32 = 100;

/// parses the incoming optional limits into the actual range
/// Validate email-message pagination and apply REST-compatible defaults.
fn parse_email_message_pagination(
    offset: Option<i32>,
    limit: Option<i32>,
) -> async_graphql::Result<(u32, u32)> {
    let offset = u32::try_from(offset.unwrap_or(0))
        .map_err(|_| async_graphql::Error::new("offset must be non-negative"))?;
    let limit =
        graphql_common::parse_limit(limit, DEFAULT_EMAIL_MESSAGE_LIMIT, MAX_EMAIL_MESSAGE_LIMIT)?;
    Ok((offset, limit))
}

/// Email-content fields attached only to Soup email-thread entities.
pub struct SoupEmailThreadEdges<ER> {
    /// The uuid of the email thread
    thread_id: Uuid,
    /// marker for the reader type
    _reader: PhantomData<fn() -> ER>,
}

impl<ER> Clone for SoupEmailThreadEdges<ER> {
    fn clone(&self) -> Self {
        Self {
            thread_id: self.thread_id,
            _reader: PhantomData,
        }
    }
}

/// Email-content fields attached to a Soup email thread.
#[Object]
impl<ER> SoupEmailThreadEdges<ER>
where
    ER: SoupEmailEdgeReader,
{
    /// The canonical identifier of the email link that owns this thread.
    async fn link_id(&self, ctx: &Context<'_>) -> async_graphql::Result<ID> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(ID(metadata.link_id.to_string()))
    }

    /// Timestamp of the latest inbound message, in RFC 3339 format.
    async fn latest_inbound_message_ts(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<String>> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(metadata
            .latest_inbound_message_ts
            .map(|timestamp| timestamp.to_rfc3339()))
    }

    /// Whether any message was received rather than drafted or sent. Only
    /// threads with received mail can return to the inbox.
    async fn has_received_mail(&self, ctx: &Context<'_>) -> async_graphql::Result<bool> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(metadata.has_received_mail)
    }

    /// Most recent explicit return from an email reminder.
    async fn reminder_returned_at(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<String>> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(metadata
            .reminder_returned_at
            .map(|timestamp| timestamp.to_rfc3339()))
    }

    /// The thread's Focus classification: whether it belongs in Focus, why,
    /// and how important it is. `null` until the thread is classified, and
    /// for threads in inboxes the viewer does not own.
    async fn focus(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlEmailThreadFocus>> {
        load_email_thread_focus(ctx, self.thread_id).await
    }

    /// Timestamp of the latest outbound message, in RFC 3339 format: the SENT
    /// view's sort key.
    async fn latest_outbound_message_ts(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<String>> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(metadata
            .latest_outbound_message_ts
            .map(|timestamp| timestamp.to_rfc3339()))
    }

    /// Timestamp of the latest message that is not spam, in RFC 3339 format:
    /// the sort key of every mail view except INBOX and SENT.
    async fn latest_non_spam_message_ts(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<String>> {
        let metadata = load_email_thread_metadata::<ER>(ctx, self.thread_id).await?;
        Ok(metadata
            .latest_non_spam_message_ts
            .map(|timestamp| timestamp.to_rfc3339()))
    }

    /// Complete body-free metadata for local draft edits and discards.
    async fn mail_draft_state(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_email::GraphqlMailDraftState>> {
        Ok(load_email_thread_mail_projection::<ER>(ctx, self.thread_id)
            .await?
            .draft_state
            .clone()
            .map(Into::into))
    }

    /// Latest eligible message for ALL, INBOX, Calendar and Shared, without bodies.
    async fn mail_all_preview(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_email::GraphqlMailPreviewMessage>> {
        Ok(load_email_thread_mail_projection::<ER>(ctx, self.thread_id)
            .await?
            .previews
            .all
            .clone()
            .map(Into::into))
    }

    /// Latest eligible draft, even when a newer non-draft exists in the thread.
    async fn mail_draft_preview(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_email::GraphqlMailPreviewMessage>> {
        Ok(load_email_thread_mail_projection::<ER>(ctx, self.thread_id)
            .await?
            .previews
            .draft
            .clone()
            .map(Into::into))
    }

    /// Latest eligible sent message, without bodies.
    async fn mail_sent_preview(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_email::GraphqlMailPreviewMessage>> {
        Ok(load_email_thread_mail_projection::<ER>(ctx, self.thread_id)
            .await?
            .previews
            .sent
            .clone()
            .map(Into::into))
    }

    /// A page of messages in this thread, newest first.
    async fn messages(
        &self,
        ctx: &Context<'_>,
        offset: Option<i32>,
        limit: Option<i32>,
    ) -> async_graphql::Result<Vec<GraphqlSoupEmailMessage>> {
        let (offset, limit) = parse_email_message_pagination(offset, limit)?;
        let key = if email_message_selection_requires_full_payload(ctx) {
            EmailContentKey::page_full(self.thread_id, offset, limit)
        } else {
            EmailContentKey::page(self.thread_id, offset, limit)
        };
        load_email_messages::<ER>(ctx, key).await
    }

    /// The newest non-draft content message in this thread.
    async fn latest_content_message(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<GraphqlSoupEmailMessage>> {
        load_latest_email_message::<ER>(ctx, self.thread_id).await
    }
}

/// Initiative detail fields composed onto the canonical Soup entity.
#[derive(Clone)]
pub struct SoupInitiativeEdges {
    /// Initiative whose domain-authorized details are requested.
    initiative_id: Uuid,
}

#[Object]
impl SoupInitiativeEdges {
    /// Collaborators, independent of assignees.
    async fn member_ids(&self, ctx: &Context<'_>) -> async_graphql::Result<Vec<String>> {
        let detail = graphql_initiative::load_initiative_detail(ctx, self.initiative_id).await?;
        Ok(detail.member_ids.iter().map(ToString::to_string).collect())
    }

    /// Associated task identifiers visible to this viewer.
    async fn task_ids(&self, ctx: &Context<'_>) -> async_graphql::Result<Vec<ID>> {
        let detail = graphql_initiative::load_initiative_detail(ctx, self.initiative_id).await?;
        Ok(detail.task_ids.iter().cloned().map(ID).collect())
    }

    /// Current sharing state.
    async fn share_permission(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<graphql_initiative::GraphqlInitiativeSharePermission> {
        let detail = graphql_initiative::load_initiative_detail(ctx, self.initiative_id).await?;
        Ok(detail.share_permission.clone().into())
    }

    /// Number of associated tasks this viewer can see.
    async fn task_count(&self, ctx: &Context<'_>) -> async_graphql::Result<u32> {
        Ok(
            graphql_initiative::load_initiative_summary(ctx, self.initiative_id)
                .await?
                .task_count,
        )
    }

    /// Number of completed associated tasks this viewer can see.
    async fn completed_task_count(&self, ctx: &Context<'_>) -> async_graphql::Result<u32> {
        Ok(
            graphql_initiative::load_initiative_summary(ctx, self.initiative_id)
                .await?
                .completed_task_count,
        )
    }

    /// Rows of databases the viewer can read whose cells name this project,
    /// by database name, then table and row order; at most 200.
    async fn referencing_database_rows(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<graphql_databases::GraphqlDatabaseRowReference>> {
        graphql_databases::load_project_row_references(ctx, self.initiative_id).await
    }

    /// Rows of pipelines the viewer can open whose cells name this project,
    /// by pipeline name, then row order; at most 200.
    async fn referencing_pipeline_rows(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<graphql_crm::GraphqlCrmPipelineRowReference>> {
        graphql_crm::load_project_pipeline_rows(ctx, self.initiative_id).await
    }
}

/// Document fields from other domains, composed onto Soup documents.
#[derive(Clone)]
pub struct SoupDocumentEdges {
    /// The document whose fields are requested.
    document_id: Uuid,
    /// Whether the document is a task; only tasks have time logged.
    is_task: bool,
}

#[Object]
impl SoupDocumentEdges {
    /// A page of the time logged on this task, newest day first, `limit`
    /// entries at a time (50 by default, at most 200), continuing `after` a
    /// cursor a previous page returned. A document that is not a task has none.
    async fn time_entries(
        &self,
        ctx: &Context<'_>,
        limit: Option<i32>,
        after: Option<String>,
    ) -> async_graphql::Result<GraphqlTimeEntryPage> {
        if !self.is_task {
            return Ok(GraphqlTimeEntryPage::default());
        }
        load_time_entries(ctx, self.document_id, limit, after).await
    }
}

/// CRM fields composed onto Soup company and contact entities.
#[derive(Clone)]
pub struct SoupCrmRecordEdges {
    /// The company or contact, when its identity parses.
    record: Option<CrmRecord>,
}

#[Object]
impl SoupCrmRecordEdges {
    /// Rows of the viewer's live pipelines that reference this record, grouped
    /// by pipeline in each one's row order.
    async fn pipeline_entries(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<GraphqlCrmPipelineEntry>> {
        match self.record {
            Some(record) => load_pipeline_entries(ctx, record).await,
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod test;
