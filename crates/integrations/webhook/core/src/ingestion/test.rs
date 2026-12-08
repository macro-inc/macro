use super::*;
use crate::mcp::ports::McpSubscriptionError;
use crate::{
    events::{
        WebhookCreatedMetadata, WebhookDeletedMetadata, WebhookTopicEvent, WebhookUpdatedMetadata,
        WebhookValidatedMetadata,
    },
    models::{
        CreateWebhookOutcome, CreateWebhookRequest, PatchWebhookRequest, Webhook,
        WebhookEventQueueMessage, WebhookStatus,
    },
    ports::{WebhookEventEnqueuer, WebhookRepo},
};
use call_core::notification_events::{CallNotificationEvent, CallNotificationMetadata};
use channel_sender::ChannelSender;
use channels_core::{
    broker_events::{
        ChannelCreatedMetadata, ChannelDeletedMetadata, ChannelMessagePostedMetadata,
        ChannelParticipantAddedMetadata, ChannelParticipantRemovedMetadata, ChannelUpdatedMetadata,
    },
    models::ChannelType,
};
use chrono::{DateTime, Utc};
use documents_core::events::{
    DocumentCopiedMetadata, DocumentCreatedMetadata, DocumentDeletedMetadata,
    DocumentPurgedMetadata, DocumentUpdatedMetadata, EmailAttachmentsReleasedMetadata,
};
use entity_access_core::models::{
    AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityAccessReceipt, EntityPermission,
    RequiredPermission, TeamRole, UserTeamInfo,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use messages_core::events::{
    MessageAttachmentCreatedMetadata, MessageAttachmentRemovedMetadata, MessageDeletedMetadata,
    MessageMentionedMetadata, MessagePatchedMetadata, MessagePostedMetadata,
    MessageReactionAddedMetadata, MessageReactionRemovedMetadata,
};
use messages_core::models::{MessageParent, SimpleMention};
use model_owner::Owner;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use uuid::Uuid;

const DOCUMENT_ENTITY_TYPE: &str = "document";
const CHANNEL_ENTITY_TYPE: &str = "channel";
const WEBHOOK_ENTITY_TYPE: &str = "webhook";

const DOCUMENT_ID: &str = "11111111-1111-1111-1111-111111111111";
const COPIED_DOCUMENT_ID: &str = "22222222-2222-2222-2222-222222222222";
const PERSONAL_WORKSPACE_ID: &str = "macro|reader@example.com";
const BOT_PRINCIPAL_ID: &str = "bot|66666666-6666-6666-6666-666666666666";
const TEAM_WORKSPACE_ID: &str = "33333333-3333-3333-3333-333333333333";
const CALL_ID: &str = "0198a1b2-c3d4-7e5f-8061-728394a5b6c7";

#[tokio::test]
async fn private_call_invitation_reaches_only_the_recipient_workspace() {
    let call_id = Uuid::parse_str(CALL_ID).unwrap();
    let mut metadata = CallNotificationMetadata::new(call_id, None);
    metadata.recipient_user_id = Some(PERSONAL_WORKSPACE_ID.to_string());
    metadata.invited_by = Some("macro|sender@example.com".to_string());
    let event = Event::new(CallNotificationEvent::Invited(metadata));
    let access = MockAccessService::with_users(Vec::new());
    let repository = MockRepository::new(vec![webhook("wh_recipient", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();

    service(access.clone(), repository.clone(), enqueuer.clone())
        .ingest_call_notification_event(event)
        .await
        .unwrap();

    assert!(lock(&access.calls).is_empty());
    let state = lock(&repository.state);
    assert_eq!(
        state.match_calls[0].workspace_ids,
        vec![PERSONAL_WORKSPACE_ID.to_string()]
    );
    drop(state);
    let messages = lock(&enqueuer.state);
    let delivered = &messages.attempted_messages[0].event;
    assert_eq!(delivered.event_name, "call.invited");
    assert_eq!(delivered.entity_id, CALL_ID);
    assert!(
        delivered.broker_envelope["metadata"]
            .get("recipient_user_id")
            .is_none()
    );
}

#[tokio::test]
async fn private_call_event_without_recipient_is_never_fanned_out() {
    let call_id = Uuid::parse_str(CALL_ID).unwrap();
    let event = Event::new(CallNotificationEvent::Invited(
        CallNotificationMetadata::new(call_id, None),
    ));
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_member", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();

    let result = service(access, repository.clone(), enqueuer.clone())
        .ingest_call_notification_event(event)
        .await;

    assert!(matches!(
        result,
        Err(WebhookEventIngestionError::MissingCallRecipient)
    ));
    assert!(lock(&repository.state).match_calls.is_empty());
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

#[tokio::test]
async fn public_call_event_resolves_current_call_accessors() {
    let call_id = Uuid::parse_str(CALL_ID).unwrap();
    let event = Event::new(CallNotificationEvent::Ended(CallNotificationMetadata::new(
        call_id, None,
    )));
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_member", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();

    service(access.clone(), repository.clone(), enqueuer)
        .ingest_call_notification_event(event)
        .await
        .unwrap();

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(CALL_ID.to_string(), EntityType::Call)]
    );
    assert_eq!(
        lock(&access.team_calls).as_slice(),
        &[(CALL_ID.to_string(), EntityType::Call, None)]
    );
    assert_eq!(lock(&repository.state).match_calls.len(), 1);
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("test mutex is not poisoned")
}

fn user_id(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_string()).expect("valid user id")
}

fn sender(id: &str) -> ChannelSender<'static> {
    ChannelSender::try_from(id.to_string()).expect("valid channel sender")
}

fn timestamp() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-01-02T03:04:05Z")
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

#[derive(Debug, Clone, Copy)]
enum AccessFailure {
    Internal,
}

#[derive(Clone)]
struct MockAccessService {
    users: Vec<MacroUserIdStr<'static>>,
    failure: Option<AccessFailure>,
    calls: Arc<Mutex<Vec<(String, EntityType)>>>,
    /// Access levels by user id, for access-floor audiences.
    levels: Arc<Mutex<std::collections::HashMap<String, AccessLevel>>>,
    /// What a stale cached listing would still say.
    stale_users: Option<Vec<MacroUserIdStr<'static>>>,
    /// Teams holding access to the entity themselves.
    teams: Arc<Mutex<Vec<Uuid>>>,
    /// Who may see a CRM record through a team; everyone asked when unset.
    crm_viewers: Arc<Mutex<Option<Vec<String>>>>,
    team_calls: Arc<Mutex<Vec<(String, EntityType, Option<AccessLevel>)>>>,
}

impl MockAccessService {
    fn with_users(users: Vec<MacroUserIdStr<'static>>) -> Self {
        Self {
            users,
            failure: None,
            calls: Arc::default(),
            levels: Arc::default(),
            stale_users: None,
            teams: Arc::default(),
            crm_viewers: Arc::default(),
            team_calls: Arc::default(),
        }
    }

    fn with_teams(self, teams: Vec<Uuid>) -> Self {
        *lock(&self.teams) = teams;
        self
    }
}

impl EntityTeamAccess for MockAccessService {
    async fn get_teams_by_entity(
        &self,
        entity_id: &str,
        entity_type: EntityType,
        min_level: Option<AccessLevel>,
    ) -> Result<Vec<Uuid>, AccessError> {
        lock(&self.team_calls).push((entity_id.to_string(), entity_type, min_level));
        match self.failure {
            Some(AccessFailure::Internal) => Err(AccessError::internal("mock access failure")),
            None => Ok(lock(&self.teams).clone()),
        }
    }

    async fn get_team_crm_viewers(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _team_id: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(match lock(&self.crm_viewers).as_ref() {
            Some(viewers) => users
                .iter()
                .filter(|user| viewers.iter().any(|viewer| viewer == user.as_ref()))
                .cloned()
                .collect(),
            None => users.to_vec(),
        })
    }
}

/// A team directory with fixed members per team.
#[derive(Default)]
struct Members {
    teams: Mutex<std::collections::HashMap<Uuid, Vec<MacroUserIdStr<'static>>>>,
}

impl Members {
    fn of(team: &str, members: &[&str]) -> Arc<Self> {
        let directory = Self::default();
        lock(&directory.teams).insert(
            Uuid::parse_str(team).unwrap(),
            members.iter().map(|member| user_id(member)).collect(),
        );
        Arc::new(directory)
    }
}

impl event_stream_core::ports::TeamDirectory for Members {
    async fn members(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<(MacroUserIdStr<'static>, event_stream_core::ports::TeamRole)>, rootcause::Report>
    {
        Ok(lock(&self.teams)
            .get(&team_id)
            .into_iter()
            .flatten()
            .map(|member| (member.clone(), event_stream_core::ports::TeamRole::Member))
            .collect())
    }

    async fn teams_of(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<(Uuid, event_stream_core::ports::TeamRole)>, rootcause::Report> {
        Ok(Vec::new())
    }
}

/// The service under test, with team membership from `members`.
fn service_with_members(
    access: MockAccessService,
    repository: MockRepository,
    enqueuer: MockEnqueuer,
    members: Arc<Members>,
) -> TestService {
    WebhookEventIngestionServiceImpl::new(Arc::new(access), repository, enqueuer)
        .with_audience_directories(members, Arc::new(Unconfigured))
}

impl EntityAccessService for MockAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_access_level(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        let user_id = user_id
            .map(|user| user.as_ref().to_string())
            .unwrap_or_default();
        Ok(lock(&self.levels).get(&user_id).copied())
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    /// The cached listing: answers with `stale_users` when set, as the
    /// adapter's 10 s cache would after a grant change. Ingestion must not
    /// use it.
    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(self
            .stale_users
            .clone()
            .unwrap_or_else(|| self.users.clone()))
    }

    async fn get_users_by_entity_uncached(
        &self,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        lock(&self.calls).push((entity_id.to_string(), entity_type));
        match self.failure {
            Some(AccessFailure::Internal) => Err(AccessError::internal("mock access failure")),
            None => Ok(self.users.clone()),
        }
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unimplemented!("not used by webhook event ingestion")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct MatchCall {
    workspace_ids: Vec<String>,
    event_name: String,
    entity_id: String,
}

struct MockRepositoryState {
    matching_webhooks: Vec<Webhook>,
    fail_matching: bool,
    match_calls: Vec<MatchCall>,
}

#[derive(Clone)]
struct MockRepository {
    state: Arc<Mutex<MockRepositoryState>>,
}

impl MockRepository {
    fn new(matching_webhooks: Vec<Webhook>) -> Self {
        Self {
            state: Arc::new(Mutex::new(MockRepositoryState {
                matching_webhooks,
                fail_matching: false,
                match_calls: Vec::new(),
            })),
        }
    }
}

impl WebhookRepo for MockRepository {
    type Err = anyhow::Error;

    async fn create_webhook(
        &self,
        _created_by_user_id: MacroUserIdStr<'static>,
        _workspace_id: String,
        _request: CreateWebhookRequest,
        _signing_secret: String,
        _headers: Value,
    ) -> Result<CreateWebhookOutcome, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_webhook(&self, _webhook_id: String) -> Result<Option<Webhook>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn list_webhooks_for_workspaces(
        &self,
        _workspace_ids: Vec<String>,
    ) -> Result<Vec<Webhook>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn list_active_webhooks_matching_event(
        &self,
        workspace_ids: Vec<String>,
        event_name: String,
        entity_id: String,
    ) -> Result<Vec<Webhook>, Self::Err> {
        let mut state = lock(&self.state);
        state.match_calls.push(MatchCall {
            workspace_ids,
            event_name,
            entity_id,
        });
        if state.fail_matching {
            anyhow::bail!("webhook repository unavailable");
        }
        Ok(state.matching_webhooks.clone())
    }

    async fn patch_webhook(
        &self,
        _webhook_id: String,
        _request: PatchWebhookRequest,
    ) -> Result<Option<Webhook>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn delete_webhook(&self, _webhook_id: String) -> Result<Option<Webhook>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn set_webhook_validity(
        &self,
        _webhook_id: String,
        _is_valid: bool,
    ) -> Result<Option<Webhook>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }

    async fn get_user_team_workspace_id(
        &self,
        _user_id: MacroUserIdStr<'static>,
    ) -> Result<Option<String>, Self::Err> {
        unimplemented!("not used by webhook event ingestion")
    }
}

#[derive(Default)]
struct MockEnqueuerState {
    attempted_messages: Vec<WebhookEventQueueMessage>,
    completed_webhook_ids: Vec<String>,
    failing_webhook_id: Option<String>,
    delayed_webhook_id: Option<String>,
}

#[derive(Clone, Default)]
struct MockEnqueuer {
    state: Arc<Mutex<MockEnqueuerState>>,
}

impl WebhookEventEnqueuer for MockEnqueuer {
    type Err = anyhow::Error;

    async fn enqueue(&self, message: WebhookEventQueueMessage) -> Result<(), Self::Err> {
        let (should_fail, should_delay) = {
            let mut state = lock(&self.state);
            let should_fail = state.failing_webhook_id.as_ref() == Some(&message.webhook_id);
            let should_delay = state.delayed_webhook_id.as_ref() == Some(&message.webhook_id);
            state.attempted_messages.push(message.clone());
            (should_fail, should_delay)
        };

        if should_delay {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        lock(&self.state)
            .completed_webhook_ids
            .push(message.webhook_id.clone());

        if should_fail {
            anyhow::bail!("queue unavailable");
        }
        Ok(())
    }
}

type TestService = WebhookEventIngestionServiceImpl<
    MockAccessService,
    MockRepository,
    MockEnqueuer,
    NoPreview,
    Members,
    Unconfigured,
>;

/// The service under test, with a team directory where no team has members:
/// team workspace webhooks need [`service_with_members`].
fn service(
    access: MockAccessService,
    repository: MockRepository,
    enqueuer: MockEnqueuer,
) -> TestService {
    service_with_members(access, repository, enqueuer, Arc::default())
}

fn webhook(id: &str, workspace_id: &str) -> Webhook {
    Webhook {
        id: id.to_string(),
        workspace_id: workspace_id.to_string(),
        namespace: id.to_string(),
        name: id.to_string(),
        endpoint_url: "https://example.com/webhook".to_string(),
        signing_secret: "not-queued".to_string(),
        headers: BTreeMap::from([("X-Custom".to_string(), "not-queued".to_string())]),
        status: WebhookStatus::Active,
        is_valid: true,
        created_by_user_id: PERSONAL_WORKSPACE_ID.to_string(),
        created_at: timestamp(),
        updated_at: timestamp(),
        deleted_at: None,
        filters: Vec::new(),
    }
}

#[derive(Clone)]
enum TestBrokerEvent {
    Document(Event<DocumentTopicEvent>),
    Channel(Event<ChannelTopicEvent>),
    Message(Event<MessageTopicEvent>),
}

impl TestBrokerEvent {
    async fn ingest(&self, service: &TestService) -> Result<(), WebhookEventIngestionError> {
        match self {
            Self::Document(event) => service.ingest_document_event(event.clone()).await,
            Self::Channel(event) => service.ingest_channel_event(event.clone()).await,
            Self::Message(event) => service.ingest_message_event(event.clone()).await,
        }
    }

    fn envelope(&self) -> Value {
        match self {
            Self::Document(event) => serde_json::to_value(event).expect("serializable event"),
            Self::Channel(event) => serde_json::to_value(event).expect("serializable event"),
            Self::Message(event) => serde_json::to_value(event).expect("serializable event"),
        }
    }

    fn event_id(&self) -> Uuid {
        match self {
            Self::Document(event) => event.event_id,
            Self::Channel(event) => event.event_id,
            Self::Message(event) => event.event_id,
        }
    }

    fn schema_version(&self) -> u8 {
        match self {
            Self::Document(event) => event.schema_version,
            Self::Message(event) => event.schema_version,
            Self::Channel(event) => event.schema_version,
        }
    }
}

struct EventCase {
    event: TestBrokerEvent,
    event_name: &'static str,
    entity_type: EntityType,
    normalized_entity_type: &'static str,
    entity_id: String,
}

impl EventCase {
    fn new(
        event: TestBrokerEvent,
        event_name: &'static str,
        entity_type: EntityType,
        normalized_entity_type: &'static str,
        entity_id: String,
    ) -> Self {
        Self {
            event,
            event_name,
            entity_type,
            normalized_entity_type,
            entity_id,
        }
    }
}

fn document_event_cases() -> Vec<EventCase> {
    vec![
        EventCase::new(
            TestBrokerEvent::Document(Event::with_schema_version(
                DocumentTopicEvent::Created(DocumentCreatedMetadata {
                    document_id: DOCUMENT_ID.to_string(),
                    owner: Owner::User(user_id("macro|owner@example.com")),
                    actor: None,
                    on_behalf_of: None,
                    document_name: "notes".to_string(),
                    file_type: None,
                    project_id: None,
                    sub_type: None,
                    created_at: Some(timestamp()),
                }),
                2,
            )),
            "document.created",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            DOCUMENT_ID.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Document(Event::with_schema_version(
                DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
                    is_task: None,
                    appearance_change: None,
                    document_id: DOCUMENT_ID.to_string(),
                    owner: Owner::User(user_id("macro|owner@example.com")),
                    actor_user_id: Some(user_id("macro|editor@example.com")),
                    actor: None,
                    on_behalf_of: None,
                    document_name: Some("renamed".to_string()),
                    previous_project_id: None,
                    project_id: None,
                    file_type: None,
                    share_permission_updated: false,
                    lost_access: Vec::new(),
                }),
                2,
            )),
            "document.updated",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            DOCUMENT_ID.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Document(Event::with_schema_version(
                DocumentTopicEvent::Deleted(DocumentDeletedMetadata {
                    sub_type: None,
                    document_id: DOCUMENT_ID.to_string(),
                    actor_user_id: Some(user_id("macro|owner@example.com")),
                    actor: None,
                    on_behalf_of: None,
                    project_id: None,
                }),
                2,
            )),
            "document.deleted",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            DOCUMENT_ID.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Document(Event::with_schema_version(
                DocumentTopicEvent::Copied(DocumentCopiedMetadata {
                    document_id: COPIED_DOCUMENT_ID.to_string(),
                    source_document_id: DOCUMENT_ID.to_string(),
                    source_version_id: None,
                    owner: Owner::User(user_id("macro|owner@example.com")),
                    actor: None,
                    on_behalf_of: None,
                    document_name: "notes (copy)".to_string(),
                    file_type: None,
                    project_id: None,
                    sub_type: None,
                }),
                2,
            )),
            "document.copied",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            COPIED_DOCUMENT_ID.to_string(),
        ),
    ]
}

/// Document events that stay internal: the content events became preview
/// public events (`document.content_changed`), a purge has no audience left,
/// and a system release of mail's attachments is delivered no more than the
/// documents of a trashed folder are.
fn internal_document_event_cases() -> Vec<(&'static str, Event<DocumentTopicEvent>)> {
    vec![
        (
            "document.purged",
            Event::new(DocumentTopicEvent::Purged(DocumentPurgedMetadata {
                document_id: DOCUMENT_ID.to_string(),
            })),
        ),
        (
            "document.email_attachments_released",
            Event::new(DocumentTopicEvent::EmailAttachmentsReleased(
                EmailAttachmentsReleasedMetadata {
                    trashed_document_ids: vec![DOCUMENT_ID.to_string()],
                    kept_document_ids: Vec::new(),
                },
            )),
        ),
    ]
}

fn channel_event_cases() -> Vec<EventCase> {
    let channel_id = Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap();
    let owner = "macro|owner@example.com";
    let member = "macro|member@example.com";

    vec![
        EventCase::new(
            TestBrokerEvent::Channel(Event::with_schema_version(
                ChannelTopicEvent::Created(ChannelCreatedMetadata {
                    channel_id,
                    actor: sender(owner),
                    on_behalf_of: None,
                    channel_type: ChannelType::Team,
                    channel_name: Some("general".to_string()),
                    participant_user_ids: vec![user_id(owner)],
                }),
                3,
            )),
            "channel.created",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Channel(Event::with_schema_version(
                ChannelTopicEvent::Updated(ChannelUpdatedMetadata {
                    channel_id,
                    actor: user_id(owner),
                    previous_name: Some("general".to_string()),
                    channel_name: Some("announcements".to_string()),
                }),
                3,
            )),
            "channel.updated",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Channel(Event::with_schema_version(
                ChannelTopicEvent::Deleted(ChannelDeletedMetadata {
                    channel_id,
                    actor: sender(owner),
                    participant_user_ids: Vec::new(),
                }),
                3,
            )),
            "channel.deleted",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Channel(Event::with_schema_version(
                ChannelTopicEvent::ParticipantAdded(ChannelParticipantAddedMetadata {
                    channel_id,
                    channel_type: ChannelType::Team,
                    added_by: sender(owner),
                    added_user_ids: vec![user_id(member)],
                }),
                3,
            )),
            "channel.participant_added",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Channel(Event::with_schema_version(
                ChannelTopicEvent::ParticipantRemoved(ChannelParticipantRemovedMetadata {
                    channel_id,
                    channel_type: ChannelType::Team,
                    removed_by: user_id(owner),
                    removed_user_ids: vec![user_id(member)],
                }),
                3,
            )),
            "channel.participant_removed",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
    ]
}

fn message_event_cases() -> Vec<EventCase> {
    let channel_id = Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap();
    let message_id = Uuid::parse_str("55555555-5555-5555-5555-555555555555").unwrap();
    let member = "macro|member@example.com";
    let channel = MessageParent::Channel(channel_id);
    let document = MessageParent::parse("document", DOCUMENT_ID).unwrap();
    let posted = |parent: MessageParent| MessagePostedMetadata {
        silent: false,
        parent,
        message_id,
        thread_id: None,
        root_id: message_id,
        sender: sender(member),
        triggered_by: None,
        content: "hello".to_string(),
        mentions: vec![],
        attachments: vec![],
        created_at: timestamp(),
    };

    vec![
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::Posted(posted(channel.clone())),
                1,
            )),
            "message.posted",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        // A document discussion resolves access on the document.
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::Posted(posted(document.clone())),
                1,
            )),
            "message.posted",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            DOCUMENT_ID.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::Patched(MessagePatchedMetadata {
                    completed_reply: None,
                    parent: channel.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    content: "hello (edited)".to_string(),
                    edited_at: Some(timestamp()),
                    updated_at: timestamp(),
                }),
                1,
            )),
            "message.patched",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::Deleted(MessageDeletedMetadata {
                    parent: channel.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    deleted_at: Some(timestamp()),
                }),
                1,
            )),
            "message.deleted",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::AttachmentCreated(MessageAttachmentCreatedMetadata {
                    triggered_by: None,
                    parent: channel.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    attachments: vec![],
                }),
                1,
            )),
            "message.attachment_created",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::AttachmentRemoved(MessageAttachmentRemovedMetadata {
                    parent: channel.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    attachments: vec![],
                }),
                1,
            )),
            "message.attachment_removed",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::ReactionAdded(MessageReactionAddedMetadata {
                    parent: channel.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    emoji: "1️⃣".to_string(),
                    added_at: timestamp(),
                }),
                1,
            )),
            "message.reaction_added",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
        // A reaction on a document comment resolves access on the document.
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::ReactionRemoved(MessageReactionRemovedMetadata {
                    parent: document.clone(),
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    actor: sender(member),
                    emoji: "1️⃣".to_string(),
                    removed_at: timestamp(),
                }),
                1,
            )),
            "message.reaction_removed",
            EntityType::Document,
            DOCUMENT_ENTITY_TYPE,
            DOCUMENT_ID.to_string(),
        ),
        // Like every message event, mentions match and resolve access on the
        // parent; the mentioned entity is payload for consumers to filter on.
        EventCase::new(
            TestBrokerEvent::Message(Event::with_schema_version(
                MessageTopicEvent::Mentioned(MessageMentionedMetadata {
                    parent: channel,
                    message_id,
                    thread_id: None,
                    root_id: message_id,
                    sender: sender(member),
                    triggered_by: None,
                    content: "hello bot".to_string(),
                    mentioned: SimpleMention {
                        entity_type: "bot".to_string(),
                        entity_id: BOT_PRINCIPAL_ID.to_string(),
                    },
                    created_at: timestamp(),
                }),
                1,
            )),
            "message.mentioned",
            EntityType::Channel,
            CHANNEL_ENTITY_TYPE,
            channel_id.to_string(),
        ),
    ]
}

struct WebhookEventCase {
    event: Event<WebhookTopicEvent>,
    event_name: &'static str,
    webhook_id: &'static str,
    workspace_id: &'static str,
}

fn webhook_event_cases() -> Vec<WebhookEventCase> {
    vec![
        WebhookEventCase {
            event: Event::with_event_id_and_schema_version(
                Uuid::parse_str("01998a30-1a2b-7c3d-9e4f-5a6b7c8d9e0f").unwrap(),
                2,
                WebhookTopicEvent::Created(WebhookCreatedMetadata {
                    webhook_id: "wh_created".to_string(),
                    workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
                    namespace: "created-webhook".to_string(),
                    created_by_user_id: user_id("macro|creator@example.com"),
                    name: "Created webhook".to_string(),
                    endpoint_url: "https://example.com/created".to_string(),
                    status: WebhookStatus::Active,
                    is_valid: false,
                    filters: vec![],
                    header_names: vec!["X-Customer".to_string()],
                    created_at: timestamp(),
                }),
            ),
            event_name: "webhook.created",
            webhook_id: "wh_created",
            workspace_id: PERSONAL_WORKSPACE_ID,
        },
        WebhookEventCase {
            event: Event::with_event_id_and_schema_version(
                Uuid::parse_str("01998a30-2b3c-7d4e-8f50-6b7c8d9e0f1a").unwrap(),
                3,
                WebhookTopicEvent::Updated(WebhookUpdatedMetadata {
                    webhook_id: "wh_updated".to_string(),
                    workspace_id: TEAM_WORKSPACE_ID.to_string(),
                    actor_user_id: user_id("macro|editor@example.com"),
                    name: Some("Updated webhook".to_string()),
                    endpoint_url: None,
                    filters: None,
                    headers_updated: true,
                    status: Some(WebhookStatus::Paused),
                    previous_status: Some(WebhookStatus::Active),
                    is_valid: false,
                    updated_at: timestamp(),
                }),
            ),
            event_name: "webhook.updated",
            webhook_id: "wh_updated",
            workspace_id: TEAM_WORKSPACE_ID,
        },
        WebhookEventCase {
            event: Event::with_event_id_and_schema_version(
                Uuid::parse_str("01998a30-3c4d-7e5f-8051-7c8d9e0f1a2b").unwrap(),
                4,
                WebhookTopicEvent::Deleted(WebhookDeletedMetadata {
                    webhook_id: "wh_deleted".to_string(),
                    workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
                    actor_user_id: user_id("macro|deleter@example.com"),
                }),
            ),
            event_name: "webhook.deleted",
            webhook_id: "wh_deleted",
            workspace_id: PERSONAL_WORKSPACE_ID,
        },
        WebhookEventCase {
            event: Event::with_event_id_and_schema_version(
                Uuid::parse_str("01998a30-4d5e-7f60-8152-8d9e0f1a2b3c").unwrap(),
                5,
                WebhookTopicEvent::Validated(WebhookValidatedMetadata {
                    webhook_id: "wh_validated".to_string(),
                    workspace_id: TEAM_WORKSPACE_ID.to_string(),
                    actor_user_id: user_id("macro|validator@example.com"),
                    is_valid: true,
                    response_status: Some(204),
                    message: None,
                }),
            ),
            event_name: "webhook.validated",
            webhook_id: "wh_validated",
            workspace_id: TEAM_WORKSPACE_ID,
        },
    ]
}

#[tokio::test]
async fn normalizes_and_matches_all_eighteen_event_variants() {
    let event_cases = document_event_cases()
        .into_iter()
        .chain(channel_event_cases())
        .chain(message_event_cases())
        .collect::<Vec<_>>();
    assert_eq!(event_cases.len(), 18);

    for event_case in event_cases {
        let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
        let repository = MockRepository::new(vec![webhook("wh_match", PERSONAL_WORKSPACE_ID)]);
        let enqueuer = MockEnqueuer::default();
        let service = service(access.clone(), repository.clone(), enqueuer.clone());
        let expected_envelope = event_case.event.envelope();
        let before_ingestion = Utc::now();

        event_case
            .event
            .ingest(&service)
            .await
            .unwrap_or_else(|error| {
                panic!("{} should be ingested: {error}", event_case.event_name)
            });
        let after_ingestion = Utc::now();

        assert_eq!(
            lock(&access.calls).as_slice(),
            &[(event_case.entity_id.clone(), event_case.entity_type)],
            "entity access mapping for {}",
            event_case.event_name
        );
        let repository_state = lock(&repository.state);
        assert_eq!(
            repository_state.match_calls.as_slice(),
            &[MatchCall {
                workspace_ids: vec![PERSONAL_WORKSPACE_ID.to_string()],
                event_name: event_case.event_name.to_string(),
                entity_id: event_case.entity_id.clone(),
            }],
            "repository matching for {}",
            event_case.event_name
        );
        drop(repository_state);

        let enqueuer_state = lock(&enqueuer.state);
        assert_eq!(enqueuer_state.attempted_messages.len(), 1);
        let message = &enqueuer_state.attempted_messages[0];
        assert_eq!(message.webhook_id, "wh_match");
        assert_eq!(
            message.event.event_id,
            event_case.event.event_id().to_string()
        );
        assert_eq!(
            message.event.schema_version,
            event_case.event.schema_version()
        );
        assert_eq!(message.event.event_name, event_case.event_name);
        assert_eq!(message.event.entity_type, event_case.normalized_entity_type);
        assert_eq!(message.event.entity_id, event_case.entity_id);
        assert_eq!(message.event.ordering_key, event_case.entity_id);
        assert_eq!(message.event.broker_envelope, expected_envelope);
        assert_eq!(
            message.event.broker_envelope["event_type"],
            event_case.event_name
        );
        assert!(message.event.occurred_at >= before_ingestion);
        assert!(message.event.occurred_at <= after_ingestion);
    }
}

#[tokio::test]
async fn internal_document_events_skip_webhook_delivery() {
    let access = MockAccessService {
        users: vec![user_id(PERSONAL_WORKSPACE_ID)],
        failure: Some(AccessFailure::Internal),
        calls: Arc::default(),
        levels: Arc::default(),
        stale_users: None,
        teams: Arc::default(),
        crm_viewers: Arc::default(),
        team_calls: Arc::default(),
    };
    let repository = MockRepository::new(vec![webhook("wh_match", PERSONAL_WORKSPACE_ID)]);
    {
        let mut state = lock(&repository.state);
        state.fail_matching = true;
    }
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    for (event_name, event) in internal_document_event_cases() {
        assert!(
            normalize(&event)
                .unwrap_or_else(|error| panic!("{event_name} normalization failed: {error}"))
                .is_none(),
            "{event_name} should not normalize to a public webhook event"
        );
        service
            .ingest_document_event(event)
            .await
            .unwrap_or_else(|error| panic!("{event_name} ingestion failed: {error}"));
    }

    assert!(lock(&access.calls).is_empty());
    let repository_state = lock(&repository.state);
    assert!(repository_state.match_calls.is_empty());
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

#[tokio::test]
async fn normalizes_all_webhook_variants_with_direct_workspace_ownership() {
    for event_case in webhook_event_cases() {
        let access = MockAccessService {
            users: vec![user_id("macro|unrelated@example.com")],
            failure: Some(AccessFailure::Internal),
            calls: Arc::default(),
            levels: Arc::default(),
            stale_users: None,
            teams: Arc::default(),
            crm_viewers: Arc::default(),
            team_calls: Arc::default(),
        };
        let repository = MockRepository::new(vec![webhook("wh_match", event_case.workspace_id)]);
        let enqueuer = MockEnqueuer::default();
        let service = service_with_members(
            access.clone(),
            repository.clone(),
            enqueuer.clone(),
            Members::of(TEAM_WORKSPACE_ID, &[PERSONAL_WORKSPACE_ID]),
        );
        let expected_envelope = serde_json::to_value(&event_case.event).unwrap();
        let before_ingestion = Utc::now();

        service
            .ingest_webhook_event(event_case.event.clone())
            .await
            .unwrap_or_else(|error| {
                panic!("{} should be ingested: {error}", event_case.event_name)
            });
        let after_ingestion = Utc::now();

        assert!(
            lock(&access.calls).is_empty(),
            "entity access must not be called for {}",
            event_case.event_name
        );
        let repository_state = lock(&repository.state);
        assert_eq!(
            repository_state.match_calls,
            vec![MatchCall {
                workspace_ids: vec![event_case.workspace_id.to_string()],
                event_name: event_case.event_name.to_string(),
                entity_id: event_case.webhook_id.to_string(),
            }],
            "strict workspace matching for {}",
            event_case.event_name
        );
        drop(repository_state);

        let enqueuer_state = lock(&enqueuer.state);
        assert_eq!(enqueuer_state.attempted_messages.len(), 1);
        let message = &enqueuer_state.attempted_messages[0];
        assert_eq!(message.webhook_id, "wh_match");
        assert_eq!(
            message.event.event_id,
            event_case.event.event_id.to_string()
        );
        assert_eq!(
            message.event.schema_version,
            event_case.event.schema_version
        );
        assert_eq!(message.event.event_name, event_case.event_name);
        assert_eq!(message.event.entity_type, WEBHOOK_ENTITY_TYPE);
        assert_eq!(message.event.entity_id, event_case.webhook_id);
        assert_eq!(message.event.ordering_key, event_case.webhook_id);
        assert_eq!(message.event.broker_envelope, expected_envelope);
        assert_eq!(
            message.event.broker_envelope["event_type"],
            event_case.event_name
        );
        assert!(message.event.occurred_at >= before_ingestion);
        assert!(message.event.occurred_at <= after_ingestion);
    }
}

#[tokio::test]
async fn webhook_event_fans_out_complete_envelope_to_every_match() {
    let event_case = webhook_event_cases().remove(1);
    let expected_envelope = serde_json::to_value(&event_case.event).unwrap();
    let access = MockAccessService::with_users(Vec::new());
    let repository = MockRepository::new(vec![
        webhook("wh_first_match", event_case.workspace_id),
        webhook("wh_second_match", event_case.workspace_id),
    ]);
    let enqueuer = MockEnqueuer::default();
    let service = service_with_members(
        access.clone(),
        repository.clone(),
        enqueuer.clone(),
        Members::of(TEAM_WORKSPACE_ID, &[PERSONAL_WORKSPACE_ID]),
    );

    service
        .ingest_webhook_event(event_case.event)
        .await
        .expect("webhook fan-out succeeds");

    assert!(lock(&access.calls).is_empty());
    let repository_state = lock(&repository.state);
    assert_eq!(
        repository_state.match_calls,
        vec![MatchCall {
            workspace_ids: vec![TEAM_WORKSPACE_ID.to_string()],
            event_name: "webhook.updated".to_string(),
            entity_id: "wh_updated".to_string(),
        }]
    );
    drop(repository_state);

    let enqueuer_state = lock(&enqueuer.state);
    let mut webhook_ids = enqueuer_state
        .attempted_messages
        .iter()
        .map(|message| message.webhook_id.as_str())
        .collect::<Vec<_>>();
    webhook_ids.sort_unstable();
    assert_eq!(webhook_ids, vec!["wh_first_match", "wh_second_match"]);
    assert_eq!(enqueuer_state.completed_webhook_ids.len(), 2);
    for message in &enqueuer_state.attempted_messages {
        assert_eq!(message.event.broker_envelope, expected_envelope);
    }
}

#[tokio::test]
async fn malformed_webhook_ids_are_permanent_and_skip_all_resolution() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_match", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    for invalid_id in ["", "webhook_without_prefix"] {
        let event = Event::new(WebhookTopicEvent::Deleted(WebhookDeletedMetadata {
            webhook_id: invalid_id.to_string(),
            workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
            actor_user_id: user_id("macro|deleter@example.com"),
        }));

        let error = service
            .ingest_webhook_event(event)
            .await
            .expect_err("malformed webhook ids are rejected");

        assert!(matches!(
            &error,
            WebhookEventIngestionError::InvalidEntityId {
                entity_type: WEBHOOK_ENTITY_TYPE,
                entity_id,
            } if entity_id == invalid_id
        ));
        assert!(!error.is_transient());
    }

    assert!(lock(&access.calls).is_empty());
    let repository_state = lock(&repository.state);
    assert!(repository_state.match_calls.is_empty());
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

#[tokio::test]
async fn no_accessors_resolves_no_workspaces_and_enqueues_nothing() {
    let access = MockAccessService::with_users(Vec::new());
    let repository = MockRepository::new(Vec::new());
    let enqueuer = MockEnqueuer::default();
    let service = service(access, repository.clone(), enqueuer.clone());
    let event = document_event_cases().remove(0).event;

    event.ingest(&service).await.expect("no access is a no-op");

    let repository_state = lock(&repository.state);
    assert_eq!(
        repository_state.match_calls,
        vec![MatchCall {
            workspace_ids: Vec::new(),
            event_name: "document.created".to_string(),
            entity_id: DOCUMENT_ID.to_string(),
        }]
    );
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

#[tokio::test]
async fn no_matching_webhooks_enqueues_nothing_after_workspace_expansion() {
    let reader = user_id(PERSONAL_WORKSPACE_ID);
    let access = MockAccessService::with_users(vec![reader.clone()]);
    let repository = MockRepository::new(Vec::new());
    let enqueuer = MockEnqueuer::default();
    let service = service(access, repository.clone(), enqueuer.clone());
    let event = document_event_cases().remove(0).event;

    event.ingest(&service).await.expect("no matches is a no-op");

    let repository_state = lock(&repository.state);
    assert_eq!(
        repository_state.match_calls[0].workspace_ids,
        vec![reader.to_string()],
        "a reader's access reaches their personal workspace, not their teams'"
    );
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

#[tokio::test]
async fn fans_out_exact_envelope_once_per_personal_and_team_webhook() {
    let event = document_event_cases().remove(3).event;
    let expected_envelope = event.envelope();
    let reader = user_id(PERSONAL_WORKSPACE_ID);
    let access = MockAccessService::with_users(vec![reader])
        .with_teams(vec![Uuid::parse_str(TEAM_WORKSPACE_ID).unwrap()]);
    let repository = MockRepository::new(vec![
        webhook("wh_personal", PERSONAL_WORKSPACE_ID),
        webhook("wh_team", TEAM_WORKSPACE_ID),
    ]);
    let enqueuer = MockEnqueuer::default();
    let service = service_with_members(
        access,
        repository.clone(),
        enqueuer.clone(),
        Members::of(TEAM_WORKSPACE_ID, &[PERSONAL_WORKSPACE_ID]),
    );

    event.ingest(&service).await.expect("fan-out succeeds");

    let repository_state = lock(&repository.state);
    assert_eq!(
        repository_state.match_calls,
        vec![MatchCall {
            workspace_ids: vec![
                PERSONAL_WORKSPACE_ID.to_string(),
                TEAM_WORKSPACE_ID.to_string(),
            ],
            event_name: "document.copied".to_string(),
            entity_id: COPIED_DOCUMENT_ID.to_string(),
        }]
    );
    drop(repository_state);

    let enqueuer_state = lock(&enqueuer.state);
    let mut webhook_ids = enqueuer_state
        .attempted_messages
        .iter()
        .map(|message| message.webhook_id.as_str())
        .collect::<Vec<_>>();
    webhook_ids.sort_unstable();
    assert_eq!(webhook_ids, vec!["wh_personal", "wh_team"]);
    for message in &enqueuer_state.attempted_messages {
        assert_eq!(message.event.broker_envelope, expected_envelope);
        assert_eq!(message.event.entity_id, COPIED_DOCUMENT_ID);
    }
}

#[tokio::test]
async fn an_unshared_document_update_does_not_tell_subscribers_who_was_left_out() {
    let event = Event::new(DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        is_task: None,
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        owner: Owner::User(user_id("macro|owner@example.com")),
        actor_user_id: Some(user_id("macro|owner@example.com")),
        actor: None,
        on_behalf_of: None,
        document_name: None,
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: true,
        lost_access: vec![user_id("macro|former@example.com")],
    }));
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_personal", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();

    service(access, repository, enqueuer.clone())
        .ingest_document_event(event)
        .await
        .expect("fan-out succeeds");

    let messages = lock(&enqueuer.state);
    let metadata = &messages.attempted_messages[0].event.broker_envelope["metadata"];
    assert_eq!(metadata["share_permission_updated"], true);
    assert!(metadata.get("lost_access").is_none());
}

#[tokio::test]
async fn enqueue_failure_is_transient_after_every_send_completes() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![
        webhook("wh_fail", PERSONAL_WORKSPACE_ID),
        webhook("wh_slow", PERSONAL_WORKSPACE_ID),
    ]);
    let enqueuer = MockEnqueuer::default();
    {
        let mut state = lock(&enqueuer.state);
        state.failing_webhook_id = Some("wh_fail".to_string());
        state.delayed_webhook_id = Some("wh_slow".to_string());
    }
    let service = service(access, repository, enqueuer.clone());
    let event = document_event_cases().remove(0).event;

    let error = event
        .ingest(&service)
        .await
        .expect_err("one failed send fails ingestion");

    assert!(matches!(error, WebhookEventIngestionError::Enqueue(_)));
    assert!(error.is_transient());
    let mut completed_webhook_ids = lock(&enqueuer.state).completed_webhook_ids.clone();
    completed_webhook_ids.sort_unstable();
    assert_eq!(completed_webhook_ids, vec!["wh_fail", "wh_slow"]);
}

#[tokio::test]
async fn malformed_document_id_is_permanent_and_skips_access_resolution() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(Vec::new());
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository, enqueuer);
    let event = Event::new(DocumentTopicEvent::Deleted(DocumentDeletedMetadata {
        sub_type: None,
        document_id: "not-a-uuid".to_string(),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        project_id: None,
    }));

    let error = service
        .ingest_document_event(event)
        .await
        .expect_err("malformed ids are rejected");

    assert!(matches!(
        error,
        WebhookEventIngestionError::InvalidEntityId { .. }
    ));
    assert!(!error.is_transient());
    assert!(lock(&access.calls).is_empty());
}

#[test]
fn classifies_adapter_and_contract_errors() {
    let transient_db_error = WebhookEventIngestionError::EntityAccess(AccessError::Unavailable(
        rootcause::report!("pool timed out").into_dynamic(),
    ));
    assert!(transient_db_error.is_transient());
    let permanent_db_error = WebhookEventIngestionError::EntityAccess(AccessError::Internal(
        rootcause::report!("row not found").into_dynamic(),
    ));
    assert!(!permanent_db_error.is_transient());
    assert!(!WebhookEventIngestionError::EntityAccess(AccessError::internal("bug")).is_transient());
    assert!(!WebhookEventIngestionError::EntityAccess(AccessError::Unauthorized).is_transient());

    let serialization_error = serde_json::from_str::<Value>("{").expect_err("invalid json");
    assert!(!WebhookEventIngestionError::Serialization(serialization_error).is_transient());
    assert!(WebhookEventIngestionError::WorkspaceResolution(anyhow::anyhow!("db")).is_transient());
    assert!(WebhookEventIngestionError::Repository(anyhow::anyhow!("db")).is_transient());
    assert!(WebhookEventIngestionError::Enqueue(anyhow::anyhow!("queue")).is_transient());
}

#[tokio::test]
async fn entity_access_internal_error_is_not_transient() {
    let access = MockAccessService {
        users: Vec::new(),
        failure: Some(AccessFailure::Internal),
        calls: Arc::default(),
        levels: Arc::default(),
        stale_users: None,
        teams: Arc::default(),
        crm_viewers: Arc::default(),
        team_calls: Arc::default(),
    };
    let repository = MockRepository::new(Vec::new());
    let enqueuer = MockEnqueuer::default();
    let service = service(access, repository, enqueuer);
    let event = document_event_cases().remove(0).event;

    let error = event
        .ingest(&service)
        .await
        .expect_err("access adapter fails");

    assert!(matches!(
        error,
        WebhookEventIngestionError::EntityAccess(AccessError::Internal(_))
    ));
    assert!(!error.is_transient());
}

fn agent_trigger_new_event() -> Event<agent_trigger_core::broker_events::AgentTriggerTopicEvent> {
    use agent_trigger_core::broker_events::{
        AgentBotMentionedEvent, AgentTriggerTopicEvent, NewAgentSessionEvent,
    };

    Event::new(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::TopLevelMentioned(AgentBotMentionedEvent {
            bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)),
            message: ChannelMessagePostedMetadata {
                channel_id: uuid::Uuid::from_u128(1),
                message_id: uuid::Uuid::from_u128(2),
                thread_id: None,
                sender: sender("macro|asker@example.com"),
                triggered_by: None,
                channel_type: ChannelType::Public,
                content: "fix the flaky test".to_owned(),
                mentions: vec![],
                attachments: vec![],
                created_at: timestamp(),
            },
            context: None,
        }),
    ))
}

fn agent_trigger_requested_event()
-> Event<agent_trigger_core::broker_events::AgentTriggerTopicEvent> {
    use agent_trigger_core::broker_events::{
        AgentSessionRequestedEvent, AgentTriggerTopicEvent, NewAgentSessionEvent,
    };

    Event::new(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::Requested(AgentSessionRequestedEvent {
            origin: trigger_context::TriggerOrigin::Unknown,
            repo_url: None,
            bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)),
            session_id: agent_session_core::model::AgentSessionId::new_from_uuid(
                uuid::Uuid::from_u128(0x5E55),
            ),
            owner: "macro|asker@example.com".to_owned(),
            context: None,
            runtime_user: None,
        }),
    ))
}

fn agent_trigger_document_event() -> Event<agent_trigger_core::broker_events::AgentTriggerTopicEvent>
{
    use agent_trigger_core::broker_events::{
        AgentMentionedEvent, AgentTriggerTopicEvent, NewAgentSessionEvent,
    };

    Event::new(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
            bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)),
            message: messages_core::events::MessagePostedMetadata {
                silent: false,
                parent: messages_core::models::MessageParent::parse("document", "doc-1").unwrap(),
                message_id: uuid::Uuid::from_u128(2),
                thread_id: None,
                root_id: uuid::Uuid::from_u128(2),
                sender: sender("macro|asker@example.com"),
                triggered_by: None,
                content: "summarize this".to_owned(),
                mentions: vec![],
                attachments: vec![],
                created_at: timestamp(),
            },
            context: None,
        }),
    ))
}

fn agent_trigger_existing_event() -> Event<agent_trigger_core::broker_events::AgentTriggerTopicEvent>
{
    use agent_trigger_core::broker_events::{
        AgentTriggerTopicEvent, ChannelEventMetadata, ExistingAgentSessionEvent,
    };

    Event::new(AgentTriggerTopicEvent::Existing(
        ExistingAgentSessionEvent::Channel(ChannelEventMetadata {
            bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)),
            session_id: agent_session_core::model::AgentSessionId::TEST_A,
            kind: agent_trigger_core::broker_events::ThreadMessageKind::MentionThread,
            message: ChannelMessagePostedMetadata {
                channel_id: uuid::Uuid::from_u128(1),
                message_id: uuid::Uuid::from_u128(2),
                thread_id: None,
                sender: sender("macro|asker@example.com"),
                triggered_by: None,
                channel_type: ChannelType::Public,
                content: "and now the other one".to_owned(),
                mentions: vec![],
                attachments: vec![],
                created_at: timestamp(),
            },
            context: None,
        }),
    ))
}

/// A document trigger is gated by who may read the document.
#[tokio::test]
async fn a_document_trigger_is_gated_by_its_document() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let service = service(access.clone(), repository.clone(), MockEnqueuer::default());

    service
        .ingest_agent_trigger_event(agent_trigger_document_event())
        .await
        .expect("document agent trigger events are ingested");

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[("doc-1".to_owned(), EntityType::Document)],
    );
}

fn agent_trigger_task_assignment_event() -> Event<AgentTriggerTopicEvent> {
    use agent_trigger_core::broker_events::{AgentAssignedToTaskEvent, NewAgentSessionEvent};

    Event::new(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::AssignedToTask(AgentAssignedToTaskEvent {
            origin: trigger_context::TriggerOrigin::Unknown,
            bot_id: bot_id::BotId::TEST_A,
            parent: messages_core::models::MessageParent::parse("document", DOCUMENT_ID).unwrap(),
            discussion_id: uuid::Uuid::from_u128(2),
            actor: user_id("macro|asker@example.com"),
            prompt: "Complete the assigned task".to_owned(),
            context: None,
        }),
    ))
}

#[tokio::test]
async fn a_task_assignment_is_gated_by_the_task_and_delivered_under_the_bot() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());
    let event = agent_trigger_task_assignment_event();

    service
        .ingest_agent_trigger_event(event.clone())
        .await
        .expect("task assignments are ingested");

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(DOCUMENT_ID.to_owned(), EntityType::Document)],
    );
    let repository_state = lock(&repository.state);
    assert_eq!(repository_state.match_calls.len(), 1);
    assert_eq!(
        repository_state.match_calls[0].workspace_ids,
        vec![PERSONAL_WORKSPACE_ID.to_string()],
    );
    assert_eq!(
        repository_state.match_calls[0].entity_id,
        bot_id::BotId::TEST_A.to_string(),
    );
    assert_eq!(
        repository_state.match_calls[0].event_name,
        "agent_trigger.new"
    );
    drop(repository_state);
    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    assert_eq!(
        enqueuer_state.attempted_messages[0].event.broker_envelope,
        serde_json::to_value(event).expect("serialize assignment envelope"),
    );
}

#[tokio::test]
async fn a_task_assignment_does_not_grant_the_assigner_access_to_the_trigger() {
    let access = MockAccessService::with_users(vec![]);
    let repository = MockRepository::new(vec![]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    service
        .ingest_agent_trigger_event(agent_trigger_task_assignment_event())
        .await
        .expect("an assignment without any readers is ingested");

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(DOCUMENT_ID.to_owned(), EntityType::Document)],
    );
    let repository_state = lock(&repository.state);
    assert!(repository_state.match_calls[0].workspace_ids.is_empty());
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

/// An existing session does not grant a webhook access to a new message parent.
#[tokio::test]
async fn an_existing_session_trigger_is_gated_by_its_message_parent() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let service = service(access.clone(), repository.clone(), MockEnqueuer::default());

    service
        .ingest_agent_trigger_event(agent_trigger_existing_event())
        .await
        .expect("agent trigger events are ingested");

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(uuid::Uuid::from_u128(1).to_string(), EntityType::Channel)],
    );
}

/// A session asked for from the composer was posted nowhere, so there is no
/// parent whose readers decide who sees it: the requester alone does, and
/// their workspaces are where the bot's runtime subscribes from.
#[tokio::test]
async fn a_requested_session_is_scoped_to_its_requester_and_named_by_the_bot() {
    let access = MockAccessService::with_users(vec![]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());
    let event = agent_trigger_requested_event();

    service
        .ingest_agent_trigger_event(event.clone())
        .await
        .expect("requested sessions are ingested");

    // Nobody's access was consulted: the requester is the audience.
    assert!(lock(&access.calls).is_empty());
    let bot_id = bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)).to_string();
    let repository_state = lock(&repository.state);
    assert_eq!(repository_state.match_calls.len(), 1);
    assert_eq!(repository_state.match_calls[0].entity_id, bot_id);
    assert_eq!(
        repository_state.match_calls[0].event_name,
        "agent_trigger.new"
    );
    drop(repository_state);
    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    assert_eq!(
        enqueuer_state.attempted_messages[0].event.broker_envelope,
        serde_json::to_value(&event).expect("a serializable envelope"),
    );
}

#[tokio::test]
async fn agent_trigger_events_are_scoped_by_the_channel_but_named_by_the_bot() {
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());
    let event = agent_trigger_new_event();

    service
        .ingest_agent_trigger_event(event.clone())
        .await
        .expect("agent trigger events are ingested");

    let bot_id = bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)).to_string();
    // Who may see it is decided by the channel the mention sits in - the same
    // question a channel event asks - not by the bot.
    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(uuid::Uuid::from_u128(1).to_string(), EntityType::Channel)],
    );
    let repository_state = lock(&repository.state);
    // ...but the entity matched on is the bot, so a filter's `ids` scopes a
    // subscriber to exactly one bot's triggers.
    assert_eq!(repository_state.match_calls.len(), 1);
    assert_eq!(repository_state.match_calls[0].entity_id, bot_id);
    assert_eq!(
        repository_state.match_calls[0].event_name,
        "agent_trigger.new"
    );
    assert_eq!(
        repository_state.match_calls[0].workspace_ids,
        vec![PERSONAL_WORKSPACE_ID.to_string()]
    );
    drop(repository_state);

    // The delivered body is the broker envelope, verbatim: exactly what the
    // daemon on the other end decodes.
    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    let normalized = &enqueuer_state.attempted_messages[0].event;
    assert_eq!(normalized.event_name, "agent_trigger.new");
    assert_eq!(normalized.entity_type, "bot");
    assert_eq!(normalized.entity_id, bot_id);
    assert_eq!(normalized.ordering_key, bot_id);
    assert_eq!(
        normalized.broker_envelope,
        serde_json::to_value(&event).expect("a serializable envelope"),
    );
}

fn agent_session_lifecycle_event(
    event: fn(
        agent_session_core::events::SessionIdentity,
    ) -> agent_session_core::events::AgentSessionLifecycleEvent,
) -> Event<agent_session_core::events::AgentSessionLifecycleEvent> {
    use agent_session_core::events::{SessionIdentity, ThreadOrigin};
    use macro_user_id::cowlike::CowLike as _;

    Event::new(event(SessionIdentity {
        session_id: agent_session_core::model::AgentSessionId::TEST_A,
        session_name: "Fix the flaky test".to_owned(),
        bot_id: bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07)),
        bot_name: "Macro Coder".to_owned(),
        owner_id: macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|asker@example.com")
            .expect("valid user id")
            .into_owned(),
        origin: Some(ThreadOrigin::new(
            messages_core::models::MessageParent::Channel(uuid::Uuid::from_u128(1)),
            uuid::Uuid::from_u128(2),
            uuid::Uuid::from_u128(3),
        )),
        audience: Vec::new(),
        source: agent_session_core::model::SessionSource::User,
    }))
}

/// A lifecycle fact is about one session: the session is the entity, the
/// ordering key, and whose grants gate it - not the bot, unlike a trigger.
#[tokio::test]
async fn agent_session_lifecycle_events_are_scoped_and_named_by_the_session() {
    use agent_session_core::events::{
        AgentSessionLifecycleEvent, SessionSettledMetadata, TurnSummary,
    };

    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());
    let event = agent_session_lifecycle_event(|identity| {
        AgentSessionLifecycleEvent::Settled(SessionSettledMetadata {
            identity,
            last_turn: Some(TurnSummary {
                turn: agent_fold_core::model::TurnId(0),
                action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
                actor: None,
                announcement_message_id: None,
                stop_reason: "end_turn".to_owned(),
                excerpt: Some("Done.".to_owned()),
            }),
        })
    });
    let session_id = agent_session_core::model::AgentSessionId::TEST_A.to_string();

    service
        .ingest_agent_session_lifecycle_event(event.clone())
        .await
        .expect("lifecycle events are ingested");

    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(session_id.clone(), EntityType::AgentSession)],
    );
    let repository_state = lock(&repository.state);
    assert_eq!(repository_state.match_calls.len(), 1);
    assert_eq!(repository_state.match_calls[0].entity_id, session_id);
    assert_eq!(
        repository_state.match_calls[0].event_name,
        "agent_session.settled"
    );
    drop(repository_state);

    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    let normalized = &enqueuer_state.attempted_messages[0].event;
    assert_eq!(normalized.event_name, "agent_session.settled");
    assert_eq!(normalized.entity_type, "agent_session");
    assert_eq!(normalized.entity_id, session_id);
    assert_eq!(normalized.ordering_key, session_id);
    assert_eq!(
        normalized.broker_envelope,
        serde_json::to_value(&event).expect("a serializable envelope"),
    );
}

#[tokio::test]
async fn every_agent_session_lifecycle_variant_is_named_by_its_wire_tag() {
    use agent_session_core::events::{
        AgentSessionLifecycleEvent, SessionDeletedMetadata, WaitingForInputMetadata,
    };

    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let service = service(access, repository.clone(), MockEnqueuer::default());

    service
        .ingest_agent_session_lifecycle_event(agent_session_lifecycle_event(|identity| {
            AgentSessionLifecycleEvent::WaitingForInput(WaitingForInputMetadata {
                identity,
                turn: agent_fold_core::model::TurnId(1),
                action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
                announcement_message_id: None,
                question: "Which approach?".to_owned(),
            })
        }))
        .await
        .expect("lifecycle events are ingested");
    service
        .ingest_agent_session_lifecycle_event(agent_session_lifecycle_event(|identity| {
            AgentSessionLifecycleEvent::Deleted(SessionDeletedMetadata { identity })
        }))
        .await
        .expect("lifecycle events are ingested");

    let names: Vec<String> = lock(&repository.state)
        .match_calls
        .iter()
        .map(|call| call.event_name.clone())
        .collect();
    assert_eq!(
        names,
        ["agent_session.waiting_for_input", "agent_session.deleted"]
    );
}

/// A deleted session has no access rows left to ask, so its audience comes
/// from the event: the owner, plus the channel it was opened from.
#[tokio::test]
async fn a_deleted_session_is_delivered_to_its_owner_and_origin_channel() {
    use agent_session_core::events::{AgentSessionLifecycleEvent, SessionDeletedMetadata};

    let access = MockAccessService::with_users(vec![user_id("macro|teammate@example.com")]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    service
        .ingest_agent_session_lifecycle_event(agent_session_lifecycle_event(|identity| {
            AgentSessionLifecycleEvent::Deleted(SessionDeletedMetadata { identity })
        }))
        .await
        .expect("lifecycle events are ingested");

    // The session is never asked about; the origin channel is.
    assert_eq!(
        lock(&access.calls).as_slice(),
        &[(uuid::Uuid::from_u128(1).to_string(), EntityType::Channel)],
    );
    let repository_state = lock(&repository.state);
    assert_eq!(repository_state.match_calls.len(), 1);
    assert_eq!(
        repository_state.match_calls[0].event_name,
        "agent_session.deleted"
    );
    assert_eq!(
        repository_state.match_calls[0].workspace_ids.len(),
        2,
        "the owner's and the channel member's personal workspaces"
    );
}

#[tokio::test]
async fn a_deleted_session_without_an_origin_is_its_owners_alone() {
    use agent_session_core::events::{AgentSessionLifecycleEvent, SessionDeletedMetadata};

    let access = MockAccessService::with_users(vec![user_id("macro|teammate@example.com")]);
    let repository = MockRepository::new(vec![webhook("wh_agent_feed", PERSONAL_WORKSPACE_ID)]);
    let service = service(access.clone(), repository.clone(), MockEnqueuer::default());

    let mut event = agent_session_lifecycle_event(|identity| {
        AgentSessionLifecycleEvent::Deleted(SessionDeletedMetadata { identity })
    });
    if let AgentSessionLifecycleEvent::Deleted(deleted) = &mut event.event {
        deleted.identity.origin = None;
    }

    service
        .ingest_agent_session_lifecycle_event(event)
        .await
        .expect("lifecycle events are ingested");

    assert!(lock(&access.calls).is_empty(), "nothing is looked up");
    assert_eq!(
        lock(&repository.state).match_calls[0].workspace_ids,
        vec!["macro|asker@example.com".to_string()],
        "the owner's personal workspace only"
    );
}

#[tokio::test]
async fn user_picture_changed_reaches_only_the_changed_users_personal_workspace() {
    let user = "macro|owner@example.com";
    let event = Event::new(user_events::UserTopicEvent::PictureChanged(
        user_events::UserPictureChangedMetadata {
            user_id: user_id(user),
            file_id: Some("file_1".to_string()),
            url: Some("https://example.com/picture.png".to_string()),
        },
    ));
    let expected_envelope = serde_json::to_value(&event).unwrap();
    let access = MockAccessService::with_users(vec![user_id("macro|contact@example.com")]);
    let repository = MockRepository::new(vec![webhook("wh_match", user)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    service
        .ingest_user_event(event.clone())
        .await
        .expect("user event is ingested");

    assert!(lock(&access.calls).is_empty());
    let repository_state = lock(&repository.state);
    assert_eq!(
        repository_state.match_calls,
        vec![MatchCall {
            // Never the user's team workspaces: their teams are not the audience.
            workspace_ids: vec![user.to_string()],
            event_name: "user.picture_changed".to_string(),
            entity_id: user.to_string(),
        }]
    );
    drop(repository_state);

    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    let message = &enqueuer_state.attempted_messages[0];
    assert_eq!(message.webhook_id, "wh_match");
    assert_eq!(message.event.event_id, event.event_id.to_string());
    assert_eq!(message.event.event_name, "user.picture_changed");
    assert_eq!(message.event.entity_type, "user");
    assert_eq!(message.event.entity_id, user);
    assert_eq!(message.event.ordering_key, user);
    assert_eq!(message.event.broker_envelope, expected_envelope);
    assert_eq!(
        message.event.broker_envelope["event_type"],
        "user.picture_changed"
    );
}

#[tokio::test]
async fn user_event_matching_failure_is_transient() {
    let event = Event::new(user_events::UserTopicEvent::PictureChanged(
        user_events::UserPictureChangedMetadata {
            user_id: user_id("macro|owner@example.com"),
            file_id: None,
            url: None,
        },
    ));
    let repository = MockRepository::new(Vec::new());
    lock(&repository.state).fail_matching = true;
    let service = service(
        MockAccessService::with_users(Vec::new()),
        repository,
        MockEnqueuer::default(),
    );

    let error = service
        .ingest_user_event(event)
        .await
        .expect_err("matching failure surfaces");

    assert!(error.is_transient());
}

/// The envelope the webhook system delivered before declared access existed: the
/// complete broker envelope, minus a call's private routing field. Kept here
/// as the reference the access-driven normalization must reproduce.
fn legacy_envelope<E: serde::Serialize>(event: &Event<E>) -> String {
    let mut envelope = serde_json::to_value(event).unwrap();
    if let Some(metadata) = envelope
        .get_mut("metadata")
        .and_then(serde_json::Value::as_object_mut)
    {
        metadata.remove("recipient_user_id");
    }
    serde_json::to_string(&envelope).unwrap()
}

/// The delivered body, byte for byte, as the HTTP worker and SSE send it.
fn delivered_envelope<E: TopicEvent>(event: &Event<E>) -> (NormalizedWebhookEvent, String) {
    let (normalized, _) = normalize(event)
        .unwrap_or_else(|error| panic!("normalization failed: {error}"))
        .expect("delivered event is public");
    let body = serde_json::to_string(&normalized.broker_envelope).unwrap();
    (normalized, body)
}

fn assert_wire_unchanged<E: TopicEvent>(event: &Event<E>) {
    let (normalized, body) = delivered_envelope(event);
    assert_eq!(body, legacy_envelope(event), "{}", normalized.event_name);
    assert_eq!(
        normalized.broker_envelope["event_type"], normalized.event_name,
        "the public name is the payload tag"
    );
}

fn call_events() -> Vec<Event<CallNotificationEvent>> {
    let call_id = Uuid::parse_str(CALL_ID).unwrap();
    let public = || {
        let mut metadata = CallNotificationMetadata::new(call_id, Some(Uuid::from_u128(9)));
        metadata.created_by = Some("macro|creator@example.com".to_string());
        metadata.identity = Some("room-identity".to_string());
        metadata.user_id = Some("macro|joiner@example.com".to_string());
        metadata
    };
    let private = || {
        let mut metadata = public();
        metadata.meeting_id = Some(Uuid::from_u128(10));
        metadata.invited_by = Some("macro|sender@example.com".to_string());
        metadata.recipient_user_id = Some(PERSONAL_WORKSPACE_ID.to_string());
        metadata
    };
    [
        CallNotificationEvent::Started(public()),
        CallNotificationEvent::Ended(public()),
        CallNotificationEvent::ParticipantJoined(public()),
        CallNotificationEvent::ParticipantLeft(public()),
        CallNotificationEvent::RecordingReady(public()),
        CallNotificationEvent::Summarized(public()),
        CallNotificationEvent::Ringing(private()),
        CallNotificationEvent::Answered(private()),
        CallNotificationEvent::Declined(private()),
        CallNotificationEvent::Invited(private()),
    ]
    .into_iter()
    .map(Event::new)
    .collect()
}

/// Every delivered event keeps today's wire shape exactly: same keys, same
/// order, same values, with only a call's routing field stripped.
#[test]
fn delivered_envelopes_are_byte_identical_to_the_legacy_envelope() {
    for case in document_event_cases()
        .into_iter()
        .chain(channel_event_cases())
        .chain(message_event_cases())
    {
        match &case.event {
            TestBrokerEvent::Document(event) => assert_wire_unchanged(event),
            TestBrokerEvent::Channel(event) => assert_wire_unchanged(event),
            TestBrokerEvent::Message(event) => assert_wire_unchanged(event),
        }
    }
    for case in webhook_event_cases() {
        assert_wire_unchanged(&case.event);
    }
    for event in call_events() {
        assert_wire_unchanged(&event);
    }
    for event in [
        agent_trigger_new_event(),
        agent_trigger_requested_event(),
        agent_trigger_document_event(),
        agent_trigger_existing_event(),
        agent_trigger_task_assignment_event(),
    ] {
        assert_wire_unchanged(&event);
    }
    {
        use agent_session_core::events::{AgentSessionLifecycleEvent, SessionDeletedMetadata};
        assert_wire_unchanged(&agent_session_lifecycle_event(|identity| {
            AgentSessionLifecycleEvent::Deleted(SessionDeletedMetadata { identity })
        }));
    }
    assert_wire_unchanged(&Event::new(user_events::UserTopicEvent::PictureChanged(
        user_events::UserPictureChangedMetadata {
            user_id: user_id("macro|owner@example.com"),
            file_id: Some("file_1".to_string()),
            url: Some("https://example.com/picture.png".to_string()),
        },
    )));
}

/// Optional envelope fields survive in place when present.
#[test]
fn delivered_envelopes_keep_correlation_fields() {
    let mut event = Event::with_event_id(
        Uuid::from_u128(0x0198_0000_0000_7000_8000_0000_0000_0001),
        DocumentTopicEvent::Deleted(DocumentDeletedMetadata {
            sub_type: None,
            document_id: DOCUMENT_ID.to_string(),
            actor_user_id: Some(user_id("macro|owner@example.com")),
            actor: None,
            on_behalf_of: None,
            project_id: None,
        }),
    );
    event.agent_correlation_id = Some(Uuid::from_u128(5));
    event.routine_id = Some(Uuid::from_u128(6));
    event.agent_verb = Some("future-verb".to_string());

    assert_wire_unchanged(&event);
}

/// A literal of today's private call payload: the recipient routes the event
/// and is never delivered.
#[test]
fn call_invitation_wire_shape_is_unchanged() {
    let mut metadata = CallNotificationMetadata::new(Uuid::parse_str(CALL_ID).unwrap(), None);
    metadata.recipient_user_id = Some(PERSONAL_WORKSPACE_ID.to_string());
    metadata.invited_by = Some("macro|sender@example.com".to_string());
    let event = Event::with_event_id(
        Uuid::from_u128(0x0198_0000_0000_7000_8000_0000_0000_0002),
        CallNotificationEvent::Invited(metadata),
    );

    let (normalized, body) = delivered_envelope(&event);

    assert_eq!(normalized.event_name, "call.invited");
    assert_eq!(normalized.entity_type, "call");
    assert_eq!(normalized.entity_id, CALL_ID);
    assert_eq!(
        body,
        r#"{"event_id":"01980000-0000-7000-8000-000000000002","schema_version":1,"event_type":"call.invited","metadata":{"call_id":"0198a1b2-c3d4-7e5f-8061-728394a5b6c7","invited_by":"macro|sender@example.com"}}"#
    );
}

/// A literal of today's user picture payload.
#[test]
fn user_picture_changed_wire_shape_is_unchanged() {
    let event = Event::with_event_id(
        Uuid::from_u128(0x0198_0000_0000_7000_8000_0000_0000_0003),
        user_events::UserTopicEvent::PictureChanged(user_events::UserPictureChangedMetadata {
            user_id: user_id("macro|owner@example.com"),
            file_id: None,
            url: None,
        }),
    );

    let (normalized, body) = delivered_envelope(&event);

    assert_eq!(normalized.entity_type, "user");
    assert_eq!(normalized.entity_id, "macro|owner@example.com");
    assert_eq!(
        body,
        r#"{"event_id":"01980000-0000-7000-8000-000000000003","schema_version":1,"event_type":"user.picture_changed","metadata":{"user_id":"macro|owner@example.com","file_id":null,"url":null}}"#
    );
}

/// An agent conversation message was never delivered (it has no mention or
/// request to route); it is now declared internal instead of failing.
#[test]
fn agent_conversation_messages_stay_undelivered() {
    use agent_trigger_core::broker_events::{
        AgentConversationMessageEvent, AgentTriggerTopicEvent, NewAgentSessionEvent,
    };

    let AgentTriggerTopicEvent::New(NewAgentSessionEvent::Mentioned(mentioned)) =
        agent_trigger_document_event().event
    else {
        panic!("the document trigger fixture is a mention");
    };
    let event = Event::new(AgentTriggerTopicEvent::New(
        NewAgentSessionEvent::ConversationMessage(AgentConversationMessageEvent {
            bot_id: mentioned.bot_id,
            session_id: agent_session_core::model::AgentSessionId::TEST_A,
            message: mentioned.message,
            context: None,
        }),
    ));

    assert!(normalize(&event).unwrap().is_none());
}

mod preview_and_wildcards {
    use super::*;
    use crate::models::WebhookFilter;
    use event_stream_core::ports::PreviewFlag;
    use macro_event_broker_core::access::Stage;

    const FLAGGED: &str = "macro|flagged@example.com";

    #[derive(Clone, Copy)]
    struct OnlyFlagged;

    impl PreviewFlag for OnlyFlagged {
        async fn enabled_for(&self, user: &MacroUserIdStr<'static>) -> bool {
            user.as_ref() == FLAGGED
        }
    }

    fn webhook_with(
        id: &str,
        owner: &str,
        events: &[&str],
        entity_types: Option<&[&str]>,
    ) -> Webhook {
        let mut webhook = webhook(id, owner);
        webhook.created_by_user_id = owner.to_string();
        webhook.filters = vec![WebhookFilter {
            events: events.iter().map(|event| (*event).to_string()).collect(),
            ids: None,
            entity_types: entity_types
                .map(|types| types.iter().map(|kind| (*kind).to_string()).collect()),
        }];
        webhook
    }

    fn document_updated() -> NormalizedWebhookEvent {
        NormalizedWebhookEvent {
            event_id: "0193b3a0-0000-7000-8000-000000000001".to_string(),
            schema_version: 1,
            event_name: "document.updated".to_string(),
            entity_type: "document".to_string(),
            entity_id: "0193b3a0-0000-7000-8000-00000000d0c1".to_string(),
            ordering_key: "0193b3a0-0000-7000-8000-00000000d0c1".to_string(),
            occurred_at: timestamp(),
            broker_envelope: Value::Null,
        }
    }

    fn ids(webhooks: &[Webhook]) -> Vec<&str> {
        webhooks.iter().map(|webhook| webhook.id.as_str()).collect()
    }

    fn flagged_service() -> WebhookEventIngestionServiceImpl<
        MockAccessService,
        MockRepository,
        MockEnqueuer,
        OnlyFlagged,
        Members,
        Unconfigured,
    > {
        service(
            MockAccessService::with_users(Vec::new()),
            MockRepository::new(Vec::new()),
            MockEnqueuer::default(),
        )
        .with_preview_flag(Arc::new(OnlyFlagged))
    }

    #[tokio::test]
    async fn a_wildcard_matches_only_for_a_flagged_creator() {
        let candidates = vec![
            webhook_with("wh_flagged", FLAGGED, &["document.*"], None),
            webhook_with("wh_unflagged", PERSONAL_WORKSPACE_ID, &["document.*"], None),
            webhook_with(
                "wh_exact",
                PERSONAL_WORKSPACE_ID,
                &["document.updated"],
                None,
            ),
        ];

        let admitted = flagged_service()
            .admitted_webhooks(candidates, &document_updated(), Stage::Stable)
            .await;

        assert_eq!(ids(&admitted), vec!["wh_flagged", "wh_exact"]);
    }

    #[tokio::test]
    async fn a_preview_event_reaches_only_flagged_creators() {
        let candidates = vec![
            webhook_with("wh_flagged", FLAGGED, &["document.updated"], None),
            webhook_with(
                "wh_unflagged",
                PERSONAL_WORKSPACE_ID,
                &["document.updated"],
                None,
            ),
        ];

        let admitted = flagged_service()
            .admitted_webhooks(candidates, &document_updated(), Stage::Preview)
            .await;

        assert_eq!(ids(&admitted), vec!["wh_flagged"]);
    }

    #[tokio::test]
    async fn with_the_flag_off_for_everyone_preview_events_and_wildcards_never_match() {
        let candidates = vec![
            webhook_with("wh_star", FLAGGED, &["*"], None),
            webhook_with("wh_exact", FLAGGED, &["document.updated"], None),
        ];
        let unflagged = service(
            MockAccessService::with_users(Vec::new()),
            MockRepository::new(Vec::new()),
            MockEnqueuer::default(),
        );

        let stable = unflagged
            .admitted_webhooks(candidates.clone(), &document_updated(), Stage::Stable)
            .await;
        let preview = unflagged
            .admitted_webhooks(candidates, &document_updated(), Stage::Preview)
            .await;

        assert_eq!(ids(&stable), vec!["wh_exact"]);
        assert!(preview.is_empty());
    }

    #[tokio::test]
    async fn entity_types_narrow_a_match() {
        let candidates = vec![
            webhook_with(
                "wh_document",
                PERSONAL_WORKSPACE_ID,
                &["document.updated"],
                Some(&["document"]),
            ),
            webhook_with(
                "wh_channel",
                PERSONAL_WORKSPACE_ID,
                &["document.updated"],
                Some(&["channel"]),
            ),
        ];

        let admitted = flagged_service()
            .admitted_webhooks(candidates, &document_updated(), Stage::Stable)
            .await;

        assert_eq!(ids(&admitted), vec!["wh_document"]);
    }
}

/// Form responses go to editors: explicit accessors at Edit or above.
#[tokio::test]
async fn an_access_floor_audience_reaches_only_accessors_at_that_level() {
    let editor = "macro|editor@example.com";
    let viewer = "macro|viewer@example.com";
    let access = MockAccessService::with_users(vec![user_id(editor), user_id(viewer)]);
    let team_calls = access.team_calls.clone();
    lock(&access.levels).insert(editor.to_string(), AccessLevel::Edit);
    lock(&access.levels).insert(viewer.to_string(), AccessLevel::View);
    let repository = MockRepository::new(Vec::new());
    let service = service(access, repository.clone(), MockEnqueuer::default());
    let event = NormalizedWebhookEvent {
        event_id: "0193b3a0-0000-7000-8000-000000000001".to_string(),
        schema_version: 1,
        event_name: "form.response_submitted".to_string(),
        entity_type: "form".to_string(),
        entity_id: "0193b3a0-0000-7000-8000-0000000f0f00".to_string(),
        ordering_key: "0193b3a0-0000-7000-8000-0000000f0f00".to_string(),
        occurred_at: timestamp(),
        broker_envelope: Value::Null,
    };

    service
        .resolve_audience_and_enqueue(
            event,
            macro_event_broker_core::access::Stage::Stable,
            &Audience::EntityAtLeast {
                entity_type: EntityType::Form,
                entity_id: "0193b3a0-0000-7000-8000-0000000f0f00".to_string(),
                min_level: macro_event_broker_core::access::MinAccessLevel::Edit,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        lock(&repository.state).match_calls[0].workspace_ids,
        vec![editor.to_string()]
    );
    assert_eq!(
        lock(&team_calls).as_slice(),
        &[(
            "0193b3a0-0000-7000-8000-0000000f0f00".to_string(),
            EntityType::Form,
            Some(AccessLevel::Edit)
        )],
        "team workspaces are asked at the same floor"
    );
}

mod team_and_installation_audiences {
    use super::*;
    use event_stream_core::ports::{GithubClaims, InstallationOwners, TeamDirectory, TeamRole};
    use macro_event_broker_core::access::{MinTeamRole, Stage};

    const TEAM: uuid::Uuid = uuid::Uuid::from_u128(0x7ea);
    const ADMIN: &str = "macro|admin@example.com";
    const MEMBER: &str = "macro|member@example.com";
    const CLAIMANT: &str = "macro|claimant@example.com";
    const INSTALLATION: &str = "4242";

    #[derive(Default)]
    struct Directories {
        members: Mutex<Vec<(MacroUserIdStr<'static>, TeamRole)>>,
        claimants: Mutex<Vec<String>>,
        personal_owner: Option<MacroUserIdStr<'static>>,
    }

    impl TeamDirectory for Directories {
        async fn members(
            &self,
            team_id: uuid::Uuid,
        ) -> Result<Vec<(MacroUserIdStr<'static>, TeamRole)>, rootcause::Report> {
            assert_eq!(team_id, TEAM);
            Ok(lock(&self.members).clone())
        }

        async fn teams_of(
            &self,
            _user: &MacroUserIdStr<'static>,
        ) -> Result<Vec<(uuid::Uuid, TeamRole)>, rootcause::Report> {
            Ok(Vec::new())
        }
    }

    impl GithubClaims for Directories {
        async fn claimants(
            &self,
            users: &[MacroUserIdStr<'static>],
            installation_id: &str,
        ) -> Result<Vec<MacroUserIdStr<'static>>, rootcause::Report> {
            let claimants = lock(&self.claimants).clone();
            Ok(users
                .iter()
                .filter(|user| {
                    installation_id == INSTALLATION
                        && claimants.iter().any(|claimant| claimant == user.as_ref())
                })
                .cloned()
                .collect())
        }

        async fn installation_owners(
            &self,
            _installation_id: &str,
        ) -> Result<InstallationOwners, rootcause::Report> {
            Ok(InstallationOwners {
                users: self.personal_owner.iter().cloned().collect(),
                teams: vec![TEAM],
            })
        }

        async fn has_claim(
            &self,
            user: &MacroUserIdStr<'static>,
            installation_id: &str,
        ) -> Result<bool, rootcause::Report> {
            Ok(installation_id == INSTALLATION
                && lock(&self.claimants)
                    .iter()
                    .any(|claimant| claimant == user.as_ref()))
        }
    }

    fn event(name: &str) -> NormalizedWebhookEvent {
        NormalizedWebhookEvent {
            event_id: "0193b3a0-0000-7000-8000-000000000001".to_string(),
            schema_version: 1,
            event_name: name.to_string(),
            entity_type: "team".to_string(),
            entity_id: TEAM.to_string(),
            ordering_key: TEAM.to_string(),
            occurred_at: timestamp(),
            broker_envelope: Value::Null,
        }
    }

    async fn matched_workspaces(directories: &Arc<Directories>, audience: Audience) -> Vec<String> {
        let repository = MockRepository::new(Vec::new());
        let service = service(
            MockAccessService::with_users(Vec::new()),
            repository.clone(),
            MockEnqueuer::default(),
        )
        .with_audience_directories(directories.clone(), directories.clone());
        service
            .resolve_audience_and_enqueue(event("team.invite_created"), Stage::Stable, &audience)
            .await
            .unwrap();
        let mut workspaces = lock(&repository.state)
            .match_calls
            .last()
            .map(|call| call.workspace_ids.clone())
            .unwrap_or_default();
        workspaces.sort();
        workspaces
    }

    #[tokio::test]
    async fn admin_only_team_events_reach_admins_personal_workspaces_only() {
        let directories = Arc::new(Directories::default());
        *lock(&directories.members) = vec![
            (user_id(ADMIN), TeamRole::Admin),
            (user_id(MEMBER), TeamRole::Member),
        ];
        let admins_only = Audience::Team {
            team_id: TEAM,
            min_role: MinTeamRole::Admin,
        };

        assert_eq!(
            matched_workspaces(&directories, admins_only.clone()).await,
            vec![ADMIN.to_string()],
            "never the team workspace, never a plain member"
        );

        // Demoted: they stop receiving.
        *lock(&directories.members) = vec![
            (user_id(ADMIN), TeamRole::Member),
            (user_id(MEMBER), TeamRole::Member),
        ];
        assert!(
            matched_workspaces(&directories, admins_only)
                .await
                .is_empty()
        );
    }

    #[tokio::test]
    async fn installation_events_reach_claimants_and_owning_teams_only() {
        let directories = Arc::new(Directories {
            personal_owner: Some(user_id(CLAIMANT)),
            ..Directories::default()
        });
        *lock(&directories.members) = vec![(user_id(MEMBER), TeamRole::Member)];
        *lock(&directories.claimants) = vec![CLAIMANT.to_string()];
        let installation = Audience::GithubInstallation {
            installation_id: INSTALLATION.to_string(),
        };

        // The member has no linked GitHub account: no claim, no delivery.
        assert_eq!(
            matched_workspaces(&directories, installation.clone()).await,
            vec![TEAM.to_string(), CLAIMANT.to_string()]
        );

        // The claimant unlinks GitHub: they stop receiving.
        lock(&directories.claimants).clear();
        assert_eq!(
            matched_workspaces(&directories, installation).await,
            vec![TEAM.to_string()]
        );
    }

    /// A team webhook gets an installation's events only if its creator holds
    /// a claim (as on the stream), not merely because the team owns it.
    #[tokio::test]
    async fn an_owning_teams_webhook_needs_a_claimant_creator() {
        let directories = Arc::new(Directories::default());
        *lock(&directories.members) = vec![
            (user_id(CLAIMANT), TeamRole::Member),
            (user_id(MEMBER), TeamRole::Member),
        ];
        *lock(&directories.claimants) = vec![CLAIMANT.to_string()];
        let mut by_claimant = webhook("wh_by_claimant", &TEAM.to_string());
        by_claimant.created_by_user_id = CLAIMANT.to_string();
        let mut by_member = webhook("wh_by_member", &TEAM.to_string());
        by_member.created_by_user_id = MEMBER.to_string();
        let repository = MockRepository::new(vec![by_claimant, by_member]);
        let enqueuer = MockEnqueuer::default();
        let service = service(
            MockAccessService::with_users(Vec::new()),
            repository,
            enqueuer.clone(),
        )
        .with_audience_directories(directories.clone(), directories.clone());

        service
            .resolve_audience_and_enqueue(
                event("github_webhook.received"),
                Stage::Stable,
                &Audience::GithubInstallation {
                    installation_id: INSTALLATION.to_string(),
                },
            )
            .await
            .unwrap();

        let enqueued: Vec<String> = lock(&enqueuer.state)
            .attempted_messages
            .iter()
            .map(|message| message.webhook_id.clone())
            .collect();
        assert_eq!(enqueued, vec!["wh_by_claimant".to_string()]);
    }

    #[tokio::test]
    async fn without_directories_these_audiences_stay_unsupported() {
        let service = WebhookEventIngestionServiceImpl::new(
            Arc::new(MockAccessService::with_users(Vec::new())),
            MockRepository::new(Vec::new()),
            MockEnqueuer::default(),
        );

        let result = service
            .resolve_audience_and_enqueue(
                event("team.invite_created"),
                Stage::Stable,
                &Audience::Team {
                    team_id: TEAM,
                    min_role: MinTeamRole::Admin,
                },
            )
            .await;

        assert!(matches!(
            result,
            Err(WebhookEventIngestionError::UnsupportedAudience(_))
        ));
    }

    /// Without a team directory no creator's membership can be confirmed, so
    /// team workspace webhooks receive nothing.
    #[tokio::test]
    async fn without_a_team_directory_team_webhooks_get_nothing() {
        let enqueuer = MockEnqueuer::default();
        let service = WebhookEventIngestionServiceImpl::new(
            Arc::new(MockAccessService::with_users(Vec::new())),
            MockRepository::new(vec![
                super::webhook("wh_team", &TEAM.to_string()),
                super::webhook("wh_personal", PERSONAL_WORKSPACE_ID),
            ]),
            enqueuer.clone(),
        );

        service
            .resolve_audience_and_enqueue(
                event("team.updated"),
                Stage::Stable,
                &Audience::Team {
                    team_id: TEAM,
                    min_role: MinTeamRole::Member,
                },
            )
            .await
            .unwrap();

        let enqueued: Vec<String> = lock(&enqueuer.state)
            .attempted_messages
            .iter()
            .map(|message| message.webhook_id.clone())
            .collect();
        assert_eq!(enqueued, vec!["wh_personal".to_string()]);
    }
}

/// A revocation just before an event excludes the user at once: matching
/// reads current access, never the adapter's 10 s cached listing.
#[tokio::test]
async fn a_revocation_just_before_an_event_excludes_the_user_from_matching() {
    let kept = "macro|kept@example.com";
    let revoked = "macro|revoked@example.com";
    let mut access = MockAccessService::with_users(vec![user_id(kept)]);
    access.stale_users = Some(vec![user_id(kept), user_id(revoked)]);
    let repository = MockRepository::new(Vec::new());
    let service = service(access, repository.clone(), MockEnqueuer::default());
    let event = Event::new(DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        is_task: None,
        owner: Owner::User(user_id(kept)),
        actor_user_id: Some(user_id(kept)),
        actor: None,
        on_behalf_of: None,
        document_name: Some("renamed".to_string()),
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: true,
        lost_access: Vec::new(),
    }));

    service.ingest_document_event(event).await.unwrap();

    assert_eq!(
        lock(&repository.state).match_calls[0].workspace_ids,
        vec![kept.to_string()]
    );
}

/// An event no webhook's filters name skips audience resolution entirely.
#[tokio::test]
async fn an_event_no_webhook_names_resolves_no_audience() {
    struct NobodyWants;
    impl crate::ports::WebhookInterest for NobodyWants {
        type Err = std::convert::Infallible;
        async fn any_webhook_names(&self, event_name: &str) -> Result<bool, Self::Err> {
            assert_eq!(event_name, "document.updated");
            Ok(false)
        }
    }
    let access = MockAccessService::with_users(vec![user_id("macro|reader@example.com")]);
    let repository = MockRepository::new(Vec::new());
    let service = service(access.clone(), repository.clone(), MockEnqueuer::default())
        .with_interest(Arc::new(NobodyWants));
    let event = Event::new(DocumentTopicEvent::Updated(DocumentUpdatedMetadata {
        appearance_change: None,
        document_id: DOCUMENT_ID.to_string(),
        is_task: None,
        owner: Owner::User(user_id("macro|reader@example.com")),
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
        document_name: Some("renamed".to_string()),
        previous_project_id: None,
        project_id: None,
        file_type: None,
        share_permission_updated: false,
        lost_access: Vec::new(),
    }));

    service.ingest_document_event(event).await.unwrap();

    assert!(lock(&access.calls).is_empty(), "no accessor lookup");
    assert!(lock(&repository.state).match_calls.is_empty());
}

/// An event no webhook names is still matched when an MCP Events
/// subscription may want it, and fans out to the audience.
#[tokio::test]
async fn an_event_no_webhook_names_still_fans_out_to_mcp_events() {
    struct NobodyWants;
    impl crate::ports::WebhookInterest for NobodyWants {
        type Err = std::convert::Infallible;
        async fn any_webhook_names(&self, _event_name: &str) -> Result<bool, Self::Err> {
            Ok(false)
        }
    }
    let TestBrokerEvent::Document(document_event) = document_event_cases().remove(3).event else {
        panic!("a document case");
    };
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let mcp = RecordingMcpFanout::default();
    let service = service(
        access,
        MockRepository::new(Vec::new()),
        MockEnqueuer::default(),
    )
    .with_interest(Arc::new(NobodyWants))
    .with_mcp_fanout(mcp.clone());

    service.ingest_document_event(document_event).await.unwrap();

    let calls = lock(&mcp.calls);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "document.copied");
    assert!(calls[0].1.contains(&PERSONAL_WORKSPACE_ID.to_string()));
}

/// A team workspace receives an entity's events only while the team itself
/// holds access to the entity; a member's own access reaches only that
/// member's personal workspace.
mod team_workspaces {
    use super::*;

    const MEMBER: &str = "macro|member@example.com";
    const OUTSIDER: &str = "macro|outsider@example.com";

    fn team() -> Uuid {
        Uuid::parse_str(TEAM_WORKSPACE_ID).unwrap()
    }

    fn workspaces(repository: &MockRepository) -> Vec<Vec<String>> {
        lock(&repository.state)
            .match_calls
            .iter()
            .map(|call| call.workspace_ids.clone())
            .collect()
    }

    /// A member's private DM: both participants can read it, the team has no
    /// access to it, so its messages reach no team webhook.
    #[tokio::test]
    async fn a_members_private_dm_message_reaches_no_team_webhook() {
        let access = MockAccessService::with_users(vec![user_id(MEMBER), user_id(OUTSIDER)]);
        let repository = MockRepository::new(vec![webhook("wh_team", TEAM_WORKSPACE_ID)]);
        let service = service(access.clone(), repository.clone(), MockEnqueuer::default());
        let posted = message_event_cases().remove(0);
        assert_eq!(posted.event_name, "message.posted");

        posted.event.ingest(&service).await.unwrap();

        assert_eq!(
            workspaces(&repository),
            vec![vec![MEMBER.to_string(), OUTSIDER.to_string()]]
        );
        assert_eq!(
            lock(&access.team_calls)[0].1,
            EntityType::Channel,
            "the channel's teams were asked"
        );
    }

    /// A document granted to the team reaches the team webhook; once the
    /// grant is revoked, the next event no longer does.
    #[tokio::test]
    async fn a_team_grant_reaches_the_team_webhook_until_it_is_revoked() {
        let access = MockAccessService::with_users(vec![user_id(MEMBER)]).with_teams(vec![team()]);
        let repository = MockRepository::new(vec![webhook("wh_team", TEAM_WORKSPACE_ID)]);
        let service = service(access.clone(), repository.clone(), MockEnqueuer::default());

        document_event_cases()
            .remove(1)
            .event
            .ingest(&service)
            .await
            .unwrap();
        lock(&access.teams).clear();
        document_event_cases()
            .remove(1)
            .event
            .ingest(&service)
            .await
            .unwrap();

        assert_eq!(
            workspaces(&repository),
            vec![
                vec![MEMBER.to_string(), TEAM_WORKSPACE_ID.to_string()],
                vec![MEMBER.to_string()],
            ]
        );
        assert_eq!(
            lock(&access.team_calls)
                .iter()
                .map(|(id, entity_type, floor)| (id.as_str(), *entity_type, *floor))
                .collect::<Vec<_>>(),
            vec![
                (DOCUMENT_ID, EntityType::Document, None),
                (DOCUMENT_ID, EntityType::Document, None),
            ],
            "every event asks current access"
        );
    }

    fn delivered(enqueuer: &MockEnqueuer) -> Vec<String> {
        lock(&enqueuer.state)
            .attempted_messages
            .iter()
            .map(|message| message.webhook_id.clone())
            .collect()
    }

    /// A team webhook delivers to its creator's endpoint, so it stops the
    /// moment the creator leaves the team, on a stable topic too.
    #[tokio::test]
    async fn a_team_webhook_stops_when_its_creator_leaves_the_team() {
        let access = MockAccessService::with_users(vec![user_id(MEMBER)]).with_teams(vec![team()]);
        let mut team_webhook = webhook("wh_team", TEAM_WORKSPACE_ID);
        team_webhook.created_by_user_id = MEMBER.to_string();
        let repository = MockRepository::new(vec![team_webhook]);
        let enqueuer = MockEnqueuer::default();
        let members = Members::of(TEAM_WORKSPACE_ID, &[MEMBER]);
        let service = service_with_members(access, repository, enqueuer.clone(), members.clone());
        let updated = document_event_cases().remove(1);
        assert_eq!(updated.event_name, "document.updated");

        updated.event.ingest(&service).await.unwrap();
        assert_eq!(delivered(&enqueuer), vec!["wh_team".to_string()]);

        lock(&members.teams).insert(team(), Vec::new());
        updated.event.ingest(&service).await.unwrap();
        assert_eq!(
            delivered(&enqueuer),
            vec!["wh_team".to_string()],
            "the removed creator's webhook matches nothing"
        );
    }

    fn crm_note() -> TestBrokerEvent {
        let company = Uuid::parse_str("66666666-6666-6666-6666-666666666666").unwrap();
        let message_id = Uuid::parse_str("55555555-5555-5555-5555-555555555555").unwrap();
        TestBrokerEvent::Message(Event::with_schema_version(
            MessageTopicEvent::Posted(MessagePostedMetadata {
                silent: false,
                parent: MessageParent::parse("crm_company", &company.to_string()).unwrap(),
                message_id,
                thread_id: None,
                root_id: message_id,
                sender: sender(MEMBER),
                triggered_by: None,
                content: "a note".to_string(),
                mentions: vec![],
                attachments: vec![],
                created_at: timestamp(),
            }),
            1,
        ))
    }

    /// A note on a team CRM record reaches a team webhook only while its
    /// creator has CRM access in that team.
    #[tokio::test]
    async fn a_crm_note_reaches_a_team_webhook_only_with_the_creators_crm_access() {
        for (crm_access, expected) in [(false, vec![]), (true, vec!["wh_team".to_string()])] {
            let access = MockAccessService::with_users(Vec::new()).with_teams(vec![team()]);
            *lock(&access.crm_viewers) = Some(if crm_access {
                vec![MEMBER.to_string()]
            } else {
                Vec::new()
            });
            let mut team_webhook = webhook("wh_team", TEAM_WORKSPACE_ID);
            team_webhook.created_by_user_id = MEMBER.to_string();
            let enqueuer = MockEnqueuer::default();
            let service = service_with_members(
                access,
                MockRepository::new(vec![team_webhook]),
                enqueuer.clone(),
                Members::of(TEAM_WORKSPACE_ID, &[MEMBER]),
            );

            crm_note().ingest(&service).await.unwrap();

            assert_eq!(delivered(&enqueuer), expected, "crm_access = {crm_access}");
        }
    }

    /// An owner audience names a person, not their teams.
    #[tokio::test]
    async fn an_owner_audience_reaches_only_the_owners_personal_workspace() {
        let owner = user_id(MEMBER);
        let repository = MockRepository::new(Vec::new());
        let service = service(
            MockAccessService::with_users(Vec::new()).with_teams(vec![team()]),
            repository.clone(),
            MockEnqueuer::default(),
        );
        let event = NormalizedWebhookEvent {
            event_id: "0193b3a0-0000-7000-8000-000000000002".to_string(),
            schema_version: 1,
            event_name: "project.permanently_deleted".to_string(),
            entity_type: "project".to_string(),
            entity_id: "0193b3a0-0000-7000-8000-00000000a0a0".to_string(),
            ordering_key: "0193b3a0-0000-7000-8000-00000000a0a0".to_string(),
            occurred_at: timestamp(),
            broker_envelope: Value::Null,
        };

        service
            .resolve_audience_and_enqueue(
                event,
                macro_event_broker_core::access::Stage::Stable,
                &Audience::Owner { user_id: owner },
            )
            .await
            .unwrap();

        assert_eq!(workspaces(&repository), vec![vec![MEMBER.to_string()]]);
    }
}

/// A resolved agent access request is a private hint for the requesting
/// agent: only that account's personal workspace matches, no entity access is
/// resolved, and the delivered payload carries exactly the four agreed fields.
#[tokio::test]
async fn a_resolved_password_request_reaches_only_the_requesting_agent() {
    use password_events::{
        AccessRequestResolution, AccessRequestResolvedMetadata, PasswordTopicEvent,
    };

    let agent = "macro|agent@example.com";
    let item = Uuid::from_u128(2);
    let event = Event::new(PasswordTopicEvent::AccessRequestResolved(
        AccessRequestResolvedMetadata {
            recipient_user_id: user_id(agent),
            team_id: Uuid::from_u128(1),
            item_id: item,
            request_id: Uuid::from_u128(3),
            status: AccessRequestResolution::Approved,
        },
    ));
    let access = MockAccessService::with_users(vec![user_id("macro|teammate@example.com")])
        .with_teams(vec![Uuid::parse_str(TEAM_WORKSPACE_ID).unwrap()]);
    let repository = MockRepository::new(vec![webhook("wh_agent", agent)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    service
        .ingest_public_event(event)
        .await
        .expect("the resolution is ingested");

    assert!(lock(&access.calls).is_empty());
    assert!(lock(&access.team_calls).is_empty());
    assert_eq!(
        lock(&repository.state).match_calls,
        vec![MatchCall {
            workspace_ids: vec![agent.to_string()],
            event_name: "passwords.access_request.resolved".to_string(),
            entity_id: item.to_string(),
        }]
    );
    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    let delivered = &enqueuer_state.attempted_messages[0].event;
    assert_eq!(delivered.entity_type, "password_item");
    assert_eq!(
        delivered.broker_envelope["metadata"],
        serde_json::json!({
            "teamId": "00000000-0000-0000-0000-000000000001",
            "itemId": "00000000-0000-0000-0000-000000000002",
            "requestId": "00000000-0000-0000-0000-000000000003",
            "status": "approved",
        }),
    );
}

/// Each fan-out call: the event id and the audience.
type FanoutCalls = Arc<Mutex<Vec<(String, Vec<String>)>>>;

#[derive(Clone, Default)]
struct RecordingMcpFanout {
    calls: FanoutCalls,
    fail: bool,
}

impl McpEventFanout for RecordingMcpFanout {
    async fn fan_out(
        &self,
        event: &NormalizedWebhookEvent,
        audience: &[String],
    ) -> Result<usize, McpSubscriptionError> {
        lock(&self.calls).push((event.event_name.clone(), audience.to_vec()));
        if self.fail {
            return Err(McpSubscriptionError::NotFound);
        }
        Ok(audience.len())
    }

    fn may_want(&self, _event_name: &str) -> bool {
        true
    }
}

#[tokio::test]
async fn mcp_fan_out_gets_the_webhook_audience_after_webhooks_are_queued() {
    let event = document_event_cases().remove(3).event;
    let TestBrokerEvent::Document(document_event) = event else {
        panic!("a document case");
    };
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_personal", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let mcp = RecordingMcpFanout::default();
    let service =
        service(access, repository.clone(), enqueuer.clone()).with_mcp_fanout(mcp.clone());

    service
        .ingest_document_event(document_event)
        .await
        .expect("fan-out succeeds");

    assert_eq!(lock(&enqueuer.state).attempted_messages.len(), 1);
    let webhook_audience = lock(&repository.state).match_calls[0].workspace_ids.clone();
    assert_eq!(
        *lock(&mcp.calls),
        vec![("document.copied".to_owned(), webhook_audience)]
    );
}

#[tokio::test(start_paused = true)]
async fn a_failing_mcp_fan_out_is_retried_then_dropped_without_failing_ingestion() {
    let TestBrokerEvent::Document(document_event) = document_event_cases().remove(3).event else {
        panic!("a document case");
    };
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_personal", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let mcp = RecordingMcpFanout {
        fail: true,
        ..RecordingMcpFanout::default()
    };
    let service = service(access, repository, enqueuer.clone()).with_mcp_fanout(mcp.clone());

    service
        .ingest_document_event(document_event)
        .await
        .expect("an MCP Events failure does not fail ingestion");

    assert_eq!(lock(&mcp.calls).len(), 3, "tried three times");
    assert_eq!(
        lock(&enqueuer.state).attempted_messages.len(),
        1,
        "the webhook was queued once"
    );
}

#[tokio::test(start_paused = true)]
async fn a_fan_out_past_its_budget_is_dropped_without_failing_ingestion() {
    let TestBrokerEvent::Document(document_event) = document_event_cases().remove(3).event else {
        panic!("a document case");
    };
    let access = MockAccessService::with_users(vec![user_id(PERSONAL_WORKSPACE_ID)]);
    let repository = MockRepository::new(vec![webhook("wh_personal", PERSONAL_WORKSPACE_ID)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access, repository, enqueuer.clone()).with_mcp_fanout(StalledMcpFanout);

    service
        .ingest_document_event(document_event)
        .await
        .expect("a stalled MCP Events fan-out does not fail ingestion");

    assert_eq!(lock(&enqueuer.state).attempted_messages.len(), 1);
}

/// A fan-out that never finishes.
#[derive(Clone)]
struct StalledMcpFanout;

impl McpEventFanout for StalledMcpFanout {
    async fn fan_out(
        &self,
        _event: &NormalizedWebhookEvent,
        _audience: &[String],
    ) -> Result<usize, McpSubscriptionError> {
        std::future::pending().await
    }

    fn may_want(&self, _event_name: &str) -> bool {
        true
    }
}

/// Received agent mail is a private wake-up for the addressed agent: durable
/// webhooks match only the agent's own workspace, and the delivered payload
/// drops the routing field but keeps the `traceparent` the agent uses to join
/// the delivery's trace. (The stream half, `Recipient`, is checked with the
/// event's access in `agent_mail_events`.)
#[tokio::test]
async fn received_agent_mail_reaches_only_the_addressed_agent() {
    use agent_mail_events::{AgentMailTopicEvent, InjectionRisk, MailReceivedMetadata};

    let agent = "macro|agent@example.com";
    let traceparent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let event = Event::new(AgentMailTopicEvent::Received(MailReceivedMetadata {
        recipient_user_id: user_id(agent),
        message_id: "msg-1".to_owned(),
        received_at: "2026-12-01T10:00:00Z".parse().expect("valid timestamp"),
        injection_risk: InjectionRisk::Medium,
        expected_from_domain: None,
        traceparent: Some(traceparent.to_owned()),
    }));
    let access = MockAccessService::with_users(vec![user_id("macro|teammate@example.com")])
        .with_teams(vec![Uuid::parse_str(TEAM_WORKSPACE_ID).unwrap()]);
    let repository = MockRepository::new(vec![webhook("wh_agent", agent)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access.clone(), repository.clone(), enqueuer.clone());

    service
        .ingest_public_event(event)
        .await
        .expect("received mail is ingested");

    // No entity access is resolved, so teammates' workspaces are never consulted.
    assert!(lock(&access.calls).is_empty());
    assert!(lock(&access.team_calls).is_empty());
    assert_eq!(
        lock(&repository.state).match_calls,
        vec![MatchCall {
            workspace_ids: vec![agent.to_string()],
            event_name: "mail.received".to_string(),
            entity_id: "msg-1".to_string(),
        }]
    );
    let enqueuer_state = lock(&enqueuer.state);
    assert_eq!(enqueuer_state.attempted_messages.len(), 1);
    let delivered = &enqueuer_state.attempted_messages[0].event;
    assert_eq!(delivered.event_name, "mail.received");
    assert_eq!(delivered.entity_type, "agent_mail_message");
    assert_eq!(delivered.entity_id, "msg-1");
    assert_eq!(
        delivered.broker_envelope["metadata"],
        serde_json::json!({
            "messageId": "msg-1",
            "receivedAt": "2026-12-01T10:00:00Z",
            "injectionRisk": "medium",
            "traceparent": traceparent,
        }),
    );
}

/// A `mail.changed` hint is for the web app's live mailbox view: it matches
/// no webhook. (Its stream half, `Internal`, is checked with the event's
/// access in `agent_mail_events`.)
#[tokio::test]
async fn a_mail_change_hint_reaches_no_webhook() {
    use agent_mail_events::{AgentMailTopicEvent, MailChangedMetadata};

    let agent = "macro|agent@example.com";
    let event = Event::new(AgentMailTopicEvent::Changed(MailChangedMetadata {
        recipient_user_id: user_id(agent),
        message_ids: vec!["msg-1".to_owned()],
    }));
    let access = MockAccessService::with_users(vec![]);
    let repository = MockRepository::new(vec![webhook("wh_agent", agent)]);
    let enqueuer = MockEnqueuer::default();
    let service = service(access, repository.clone(), enqueuer.clone());

    service
        .ingest_public_event(event)
        .await
        .expect("the hint is skipped");

    assert!(lock(&repository.state).match_calls.is_empty());
    assert!(lock(&enqueuer.state).attempted_messages.is_empty());
}

/// Webhooks naming events, by exact name, for topic-level interest tests.
struct Names(&'static [&'static str]);

impl crate::ports::WebhookInterest for Names {
    type Err = std::convert::Infallible;
    async fn any_webhook_names(&self, event_name: &str) -> Result<bool, Self::Err> {
        Ok(self.0.contains(&event_name))
    }
}

/// A public topic nobody's webhooks name an event of is not wanted, so its
/// records can be skipped before decoding; one named event makes it wanted.
#[tokio::test]
async fn a_public_topic_is_wanted_only_when_a_webhook_names_one_of_its_events() {
    let unwanted = service(
        MockAccessService::with_users(Vec::new()),
        MockRepository::new(Vec::new()),
        MockEnqueuer::default(),
    )
    .with_interest(Arc::new(Names(&["document.updated"])));
    assert!(!unwanted.wants_public_topic("macro.email").await.unwrap());

    let wanted = service(
        MockAccessService::with_users(Vec::new()),
        MockRepository::new(Vec::new()),
        MockEnqueuer::default(),
    )
    .with_interest(Arc::new(Names(&["email.link_connected"])));
    assert!(wanted.wants_public_topic("macro.email").await.unwrap());
}

/// A topic with no registered public events is always wanted: it can't be
/// judged by name.
#[tokio::test]
async fn a_topic_without_registered_public_events_is_always_wanted() {
    let service = service(
        MockAccessService::with_users(Vec::new()),
        MockRepository::new(Vec::new()),
        MockEnqueuer::default(),
    )
    .with_interest(Arc::new(Names(&[])));
    assert!(
        service
            .wants_public_topic("macro.not_a_topic")
            .await
            .unwrap()
    );
}

/// A topic no webhook names an event of is still wanted while an MCP Events
/// subscription may want one of its events, so its records are not skipped;
/// a topic none of whose events it may want is still skipped.
#[tokio::test]
async fn a_public_topic_an_mcp_subscription_may_want_is_wanted_without_a_webhook() {
    #[derive(Clone)]
    struct MayWant(&'static str);
    impl McpEventFanout for MayWant {
        async fn fan_out(
            &self,
            _event: &NormalizedWebhookEvent,
            _audience: &[String],
        ) -> Result<usize, McpSubscriptionError> {
            Ok(0)
        }
        fn may_want(&self, event_name: &str) -> bool {
            event_name == self.0
        }
    }
    let service = service(
        MockAccessService::with_users(Vec::new()),
        MockRepository::new(Vec::new()),
        MockEnqueuer::default(),
    )
    .with_interest(Arc::new(Names(&[])))
    .with_mcp_fanout(MayWant("passwords.access_request.resolved"));
    assert!(service.wants_public_topic("macro.passwords").await.unwrap());
    assert!(!service.wants_public_topic("macro.email").await.unwrap());
}
