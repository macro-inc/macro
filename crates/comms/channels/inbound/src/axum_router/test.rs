use super::*;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use channel_id::ChannelId;
use channels_core::models::{
    Activity, ActivityType, ChannelAttachment, ChannelParticipant, CreateChannelType,
    GetOrCreateChannelResponse, GetOrCreateDmRequest, GetOrCreatePrivateRequest, ParticipantRole,
    PatchChannelRequest, ReferenceShareOutcome, ReferenceShareResult, ReferencedShareItem,
    ReferencedShareItemType, RemoveParticipantsRequest, Sender,
};
use channels_core::ports::{
    ChannelAttachmentsPage, ChannelMessagesErr, ChannelMutationErr, ChannelPictureAccess,
    ChannelService,
};
use entity_access_core::models::TeamRole;
use entity_access_core::{
    models::{
        AccessError, AccessLevel, BotAccessScope, BotId, Entity, EntityAccessReceipt,
        EntityPermission, EntityType, MemberParticipantRole,
        ParticipantRole as EntityParticipantRole, RequiredPermission, UserTeamInfo,
    },
    ports::EntityAccessService,
};
use http_body_util::BodyExt;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use pagination_types::{CreatedAt, PaginateOn, Query};
use rootcause::Report;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tower::util::ServiceExt;
#[allow(deprecated)]
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_ORGANIZATION_ID_HEADER,
    macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::LEGACY_DSS_INTERNAL_API_KEY_HEADER,
    macro_authorization_inbound::LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::MacroAuthorizationState,
};

const TEST_USER_ID: &str = "macro|test@example.com";
const INTERNAL_USER_ID: &str = "macro|internal@example.com";
const VALID_BEARER_TOKEN: &str = "valid";
const ORGANIZATION_BEARER_TOKEN: &str = "valid-with-organization";
const VALID_INTERNAL_KEY: &str = "valid-internal-key";
const TEST_ORGANIZATION_ID: i32 = 42;

// --- Access service implementations for tests ---

#[derive(Clone, Copy)]
enum AccessMode {
    Allow,
    Deny,
    NotFound,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PermissionCall {
    user_id: Option<String>,
    entity_id: String,
    entity_type: EntityType,
    organization_id: Option<i64>,
}

#[derive(Clone)]
struct TestAccessService {
    mode: AccessMode,
    channel_view_only: bool,
    channel_role: EntityParticipantRole,
    permission_calls: Arc<Mutex<Vec<PermissionCall>>>,
}

impl TestAccessService {
    fn allow() -> Self {
        Self::new(AccessMode::Allow)
    }

    fn channel_view_only() -> Self {
        Self {
            channel_view_only: true,
            ..Self::allow()
        }
    }

    fn deny() -> Self {
        Self::new(AccessMode::Deny)
    }

    fn not_found() -> Self {
        Self::new(AccessMode::NotFound)
    }

    fn new(mode: AccessMode) -> Self {
        Self {
            mode,
            channel_view_only: false,
            channel_role: EntityParticipantRole::Member,
            permission_calls: Arc::default(),
        }
    }

    fn permission_calls(&self) -> Vec<PermissionCall> {
        self.permission_calls.lock().unwrap().clone()
    }

    fn access_err(&self) -> AccessError {
        match self.mode {
            AccessMode::Allow => AccessError::internal("test access failure"),
            AccessMode::Deny => AccessError::Unauthorized,
            AccessMode::NotFound => AccessError::NotFound("Channel not found"),
        }
    }
}

impl EntityAccessService for TestAccessService {
    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        unimplemented!()
    }

    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        if !matches!(self.mode, AccessMode::Allow) {
            return Err(self.access_err());
        }
        EntityAccessReceipt::try_new_authenticated_user(
            MacroUserIdStr::parse_from_str(user_id.as_ref())
                .unwrap()
                .into_owned(),
            Entity {
                entity_id: entity_id.to_string(),
                entity_type,
            },
            EntityPermission::ChannelRole {
                role: self.channel_role,
            },
        )
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        Err(self.access_err())
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Ok(match self.mode {
            AccessMode::Allow => Some(AccessLevel::View),
            AccessMode::Deny | AccessMode::NotFound => None,
        })
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        match self.mode {
            AccessMode::Allow => Ok(AccessLevel::View),
            AccessMode::Deny => Err(AccessError::Unauthorized),
            AccessMode::NotFound => Err(AccessError::NotFound("Channel not found")),
        }
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        match self.mode {
            AccessMode::Allow => Ok(AccessLevel::View),
            AccessMode::Deny => Err(AccessError::Unauthorized),
            AccessMode::NotFound => Err(AccessError::NotFound("Channel not found")),
        }
    }

    async fn get_entity_permission(
        &self,
        user_id: Option<&MacroUserId<Lowercase<'_>>>,
        entity_id: &str,
        entity_type: EntityType,
        user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        self.permission_calls.lock().unwrap().push(PermissionCall {
            user_id: user_id.map(|user_id| user_id.as_ref().to_string()),
            entity_id: entity_id.to_string(),
            entity_type,
            organization_id: user_org_id,
        });

        if self.channel_view_only && entity_type == EntityType::Channel {
            return Ok(EntityPermission::ChannelViewOnly);
        }

        match self.mode {
            AccessMode::Allow => match entity_type {
                EntityType::Channel => Ok(EntityPermission::ChannelRole {
                    role: self.channel_role,
                }),
                _ => Ok(EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                }),
            },
            AccessMode::Deny => Err(AccessError::Unauthorized),
            AccessMode::NotFound => Err(AccessError::NotFound("Channel not found")),
        }
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, uuid::Uuid, TeamRole), AccessError> {
        unimplemented!("channels test mock does not support CRM entity access")
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<entity_access_core::models::CallChannelInfo>, AccessError> {
        unimplemented!()
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<entity_access_core::models::CallChannelInfo>, AccessError> {
        unimplemented!()
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unimplemented!()
    }
}

// --- Mock services (business logic only, no auth concerns) ---

struct MockService;

impl ChannelService for MockService {
    async fn set_channel_picture(
        &self,
        _access: channels_core::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels_core::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<channels_core::models::ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        Ok(Vec::<ChannelAttachment>::new()
            .into_iter()
            .paginate_on(50, CreatedAt)
            .filter_on(())
            .into_page())
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        Ok(vec![])
    }

    async fn get_attachment_references(
        &self,
        entity_type: String,
        entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        let now = chrono::Utc::now();
        Ok(vec![
            channels_core::models::AttachmentEntityReference::Channel(
                channels_core::models::AttachmentChannelReference {
                    channel_id: Uuid::new_v4(),
                    channel_name: Some("test-channel".to_string()),
                    message_id: Uuid::new_v4(),
                    thread_id: None,
                    sender_id: "macro|user@example.com".to_string(),
                    message_content: "look at this".to_string(),
                    message_created_at: now,
                    attachment_created_at: now,
                },
            ),
            channels_core::models::AttachmentEntityReference::Comment(
                channels_core::models::AttachmentCommentReference {
                    parent_entity_type: "initiative".to_string(),
                    parent_entity_id: "00000000-0000-0000-0000-0000000000a1".to_string(),
                    message_id: Uuid::new_v4(),
                    thread_id: None,
                    sender_id: "macro|user@example.com".to_string(),
                    message_content: "discussed here".to_string(),
                    message_created_at: now,
                    attachment_created_at: now,
                },
            ),
            channels_core::models::AttachmentEntityReference::Generic(
                channels_core::models::AttachmentGenericReference {
                    source_entity_type: "doc".to_string(),
                    source_entity_id: "src-doc".to_string(),
                    entity_type,
                    entity_id,
                    user_id: None,
                    created_at: now,
                },
            ),
        ])
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }
}

struct ErrorService;

impl ChannelService for ErrorService {
    async fn set_channel_picture(
        &self,
        _access: channels_core::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels_core::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<channels_core::models::ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        Err(ChannelMessagesErr::Repo(anyhow::anyhow!("database error")))
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        Err(ChannelMessagesErr::Repo(anyhow::anyhow!("database error")))
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        Err(ChannelMessagesErr::Repo(anyhow::anyhow!("database error")))
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }
}

struct ParticipantsService;

impl ChannelService for ParticipantsService {
    async fn set_channel_picture(
        &self,
        _access: channels_core::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels_core::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<channels_core::models::ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        Ok(Vec::<ChannelAttachment>::new()
            .into_iter()
            .paginate_on(50, CreatedAt)
            .filter_on(())
            .into_page())
    }

    async fn get_channel_participants(
        &self,
        channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        let channel_id = channel_id.0;
        Ok(vec![
            ChannelParticipant {
                channel_id,
                user_id: "macro|user1@example.com".into(),
                role: ParticipantRole::Owner,
                joined_at: chrono::Utc::now(),
                left_at: None,
            },
            ChannelParticipant {
                channel_id,
                user_id: "macro|user2@example.com".into(),
                role: ParticipantRole::Member,
                joined_at: chrono::Utc::now(),
                left_at: None,
            },
        ])
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        Ok(vec![])
    }
}

#[derive(Clone)]
struct JoinLinkService {
    join_code: Uuid,
    private_channel_id: Uuid,
    forbidden_channel_ids: Arc<Vec<Uuid>>,
    requested_channel_ids: Arc<Mutex<Vec<Uuid>>>,
    joined_users: Arc<Mutex<Vec<Sender>>>,
}

impl JoinLinkService {
    fn new(private_channel_id: Uuid, join_code: Uuid, forbidden_channel_ids: Vec<Uuid>) -> Self {
        Self {
            join_code,
            private_channel_id,
            forbidden_channel_ids: Arc::new(forbidden_channel_ids),
            requested_channel_ids: Arc::default(),
            joined_users: Arc::default(),
        }
    }
}

impl ChannelService for JoinLinkService {
    async fn set_channel_picture(
        &self,
        _access: channels_core::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels_core::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        unimplemented!()
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        unimplemented!()
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        unimplemented!()
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }

    async fn get_channel_join_code(
        &self,
        channel_id: ChannelId,
    ) -> Result<ChannelJoinCodeResponse, ChannelMutationErr> {
        let channel_id = channel_id.0;
        self.requested_channel_ids.lock().unwrap().push(channel_id);
        if self.forbidden_channel_ids.contains(&channel_id) {
            return Err(ChannelMutationErr::Forbidden(
                "join links are only available for private channels".to_string(),
            ));
        }
        if channel_id != self.private_channel_id {
            return Err(ChannelMutationErr::NotFound(
                "channel not found".to_string(),
            ));
        }
        Ok(ChannelJoinCodeResponse {
            join_code: self.join_code,
        })
    }

    async fn join_channel_by_code(
        &self,
        actor: Sender,
        join_code: Uuid,
    ) -> Result<(), ChannelMutationErr> {
        if join_code != self.join_code {
            return Err(ChannelMutationErr::NotFound(
                "channel join code not found".to_string(),
            ));
        }
        self.joined_users.lock().unwrap().push(actor);
        Ok(())
    }
}

#[derive(Clone, Default)]
struct RecordingMutationService {
    pictures: Arc<Mutex<Vec<(String, Option<Uuid>)>>>,
    joins: Arc<Mutex<Vec<(Sender, Uuid)>>>,
    shares: Arc<Mutex<Vec<(String, Uuid, Vec<ReferencedShareItem>)>>>,
    share_outcome: Option<ReferenceShareOutcome>,
    creates: Arc<Mutex<Vec<CreateChannelRequest>>>,
}

impl ChannelService for RecordingMutationService {
    async fn share_referenced_items_with_channel(
        &self,
        actor: MacroUserIdStr<'static>,
        channel_id: ChannelId,
        items: Vec<ReferencedShareItem>,
    ) -> Result<Vec<ReferenceShareResult>, ChannelMutationErr> {
        let channel_id = channel_id.0;
        let outcome = self.share_outcome.unwrap_or(ReferenceShareOutcome::Shared);
        let results = items
            .iter()
            .map(|item| ReferenceShareResult {
                entity_id: item.entity_id().to_string(),
                entity_type: item.entity_type(),
                outcome,
            })
            .collect();
        self.shares
            .lock()
            .unwrap()
            .push((actor.as_ref().to_string(), channel_id, items));
        Ok(results)
    }

    async fn set_channel_picture(
        &self,
        access: ChannelPictureAccess,
        picture_id: Option<Uuid>,
    ) -> Result<(), ChannelMutationErr> {
        self.pictures
            .lock()
            .unwrap()
            .push((access.entity().entity_id.clone(), picture_id));
        Ok(())
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: pagination_types::Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        Ok(Vec::<ChannelAttachment>::new()
            .into_iter()
            .paginate_on(50, CreatedAt)
            .filter_on(())
            .into_page())
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        Ok(vec![])
    }

    async fn create_channel(
        &self,
        _actor: Sender,
        _actor_org_id: Option<i64>,
        req: CreateChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        self.creates.lock().unwrap().push(req);
        Ok(CreateChannelResponse {
            id: Uuid::new_v4().to_string(),
        })
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }

    async fn get_or_create_dm(
        &self,
        _actor: Sender,
        _req: GetOrCreateDmRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        Err(ChannelMutationErr::NotFound("unused".to_string()))
    }

    async fn get_or_create_private(
        &self,
        _actor: Sender,
        _req: GetOrCreatePrivateRequest,
    ) -> Result<GetOrCreateChannelResponse, ChannelMutationErr> {
        Err(ChannelMutationErr::NotFound("unused".to_string()))
    }

    async fn patch_channel(
        &self,
        _access: EntityAccessReceipt<MemberParticipantRole>,
        _req: PatchChannelRequest,
    ) -> Result<(), ChannelMutationErr> {
        Ok(())
    }

    async fn delete_channel(
        &self,
        _actor: Sender,
        _channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        Ok(())
    }

    async fn add_participants(
        &self,
        _actor: Sender,
        _channel_id: ChannelId,
        _req: AddParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        Ok(())
    }

    async fn remove_participants(
        &self,
        _actor: Sender,
        _channel_id: ChannelId,
        _req: RemoveParticipantsRequest,
    ) -> Result<(), ChannelMutationErr> {
        Ok(())
    }

    async fn join_channel(
        &self,
        actor: Sender,
        channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        let channel_id = channel_id.0;
        self.joins.lock().unwrap().push((actor, channel_id));
        Ok(())
    }

    async fn leave_channel(
        &self,
        _actor: Sender,
        _channel_id: ChannelId,
    ) -> Result<(), ChannelMutationErr> {
        Ok(())
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        Ok(vec![])
    }
}

#[derive(Clone, Default)]
struct FakeJwtValidator {
    validation_count: Arc<AtomicUsize>,
}

impl FakeJwtValidator {
    fn validation_count(&self) -> usize {
        self.validation_count.load(Ordering::SeqCst)
    }
}

impl JwtValidator for FakeJwtValidator {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.validation_count.fetch_add(1, Ordering::SeqCst);

        let organization_id = match jwt {
            VALID_BEARER_TOKEN => None,
            ORGANIZATION_BEARER_TOKEN => Some(TEST_ORGANIZATION_ID),
            "expired" => return Err(Report::new(MacroAuthorizationError::CredentialsExpired)),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };

        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: TEST_USER_ID.to_string(),
                fusion_user_id: "test-fusion-user".to_string(),
                organization_id,
                permissions: None,
            },
        })
    }
}

type TestAuthorizationService = MacroAuthorizationServiceImpl<FakeJwtValidator>;

fn authorization_state_with_default(
    default_user_id: Option<&str>,
) -> (
    MacroAuthorizationState<TestAuthorizationService>,
    FakeJwtValidator,
) {
    let validator = FakeJwtValidator::default();
    let service = MacroAuthorizationServiceImpl::new(
        validator.clone(),
        InternalAuthConfig {
            api_key: VALID_INTERNAL_KEY.to_string(),
            default_user_id: default_user_id.map(str::to_string),
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    );
    (MacroAuthorizationState::new(Arc::new(service)), validator)
}

fn authorization_state() -> MacroAuthorizationState<TestAuthorizationService> {
    authorization_state_with_default(None).0
}

async fn attach_bearer(mut request: Request<Body>) -> Request<Body> {
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {VALID_BEARER_TOKEN}").parse().unwrap(),
    );
    request
}

fn mock_router() -> Router {
    channels_router(ChannelsRouterState::new(
        MockService,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer))
}

fn error_router() -> Router {
    channels_router(ChannelsRouterState::new(
        ErrorService,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer))
}

fn denied_router() -> Router {
    channels_router(ChannelsRouterState::new(
        MockService,
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer))
}

fn not_found_router() -> Router {
    channels_router(ChannelsRouterState::new(
        MockService,
        TestAccessService::not_found(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer))
}

fn join_by_code_router(
    default_user_id: Option<&str>,
) -> (Router, Uuid, Arc<Mutex<Vec<Sender>>>, FakeJwtValidator) {
    let join_code = Uuid::new_v4();
    let service = JoinLinkService::new(Uuid::new_v4(), join_code, vec![]);
    let joined_users = service.joined_users.clone();
    let (authorization_state, validator) = authorization_state_with_default(default_user_id);
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::deny(),
        authorization_state,
    ));
    (router, join_code, joined_users, validator)
}

fn join_by_code_request(join_code: Uuid) -> axum::http::request::Builder {
    Request::post(format!("/join/{join_code}"))
}

#[tokio::test]
async fn valid_bearer_authenticates_user() {
    let (router, join_code, joined_users, validator) = join_by_code_router(None);
    let request = join_by_code_request(join_code)
        .header(
            header::AUTHORIZATION,
            format!("Bearer {VALID_BEARER_TOKEN}"),
        )
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(validator.validation_count(), 1);
    let joined_users = joined_users.lock().unwrap();
    assert_eq!(joined_users.len(), 1);
    assert_eq!(joined_users[0].as_ref(), TEST_USER_ID);
}

#[tokio::test]
async fn missing_credentials_are_rejected_before_service_invocation() {
    let (router, join_code, joined_users, validator) = join_by_code_router(None);
    let request = join_by_code_request(join_code).body(Body::empty()).unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(validator.validation_count(), 0);
    assert!(joined_users.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invalid_credentials_are_rejected_before_service_invocation() {
    let (router, join_code, joined_users, validator) = join_by_code_router(None);
    let request = join_by_code_request(join_code)
        .header(header::AUTHORIZATION, "Bearer invalid")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(validator.validation_count(), 1);
    assert!(joined_users.lock().unwrap().is_empty());
}

#[tokio::test]
async fn expired_credentials_are_rejected_before_service_invocation() {
    let (router, join_code, joined_users, validator) = join_by_code_router(None);
    let request = join_by_code_request(join_code)
        .header(header::AUTHORIZATION, "Bearer expired")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(validator.validation_count(), 1);
    assert!(joined_users.lock().unwrap().is_empty());
}

#[tokio::test]
async fn standard_internal_headers_propagate_organization_to_entity_access() {
    let channel_id = Uuid::new_v4();
    let access_service = TestAccessService::allow();
    let router = channels_router(ChannelsRouterState::new(
        MockService,
        access_service.clone(),
        authorization_state(),
    ));
    let request = Request::get(format!("/{channel_id}/attachments"))
        .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
        .header(INTERNAL_MACRO_USER_ID_HEADER, INTERNAL_USER_ID)
        .header(INTERNAL_MACRO_ORGANIZATION_ID_HEADER, "73")
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        access_service.permission_calls(),
        [PermissionCall {
            user_id: Some(INTERNAL_USER_ID.to_string()),
            entity_id: channel_id.to_string(),
            entity_type: EntityType::Channel,
            organization_id: Some(73),
        }]
    );
}

#[allow(deprecated)]
#[tokio::test]
async fn legacy_internal_headers_authenticate_acting_user() {
    let (router, join_code, joined_users, validator) = join_by_code_router(None);
    let request = join_by_code_request(join_code)
        .header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
        .header(LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER, INTERNAL_USER_ID)
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(validator.validation_count(), 0);
    let joined_users = joined_users.lock().unwrap();
    assert_eq!(joined_users.len(), 1);
    assert_eq!(joined_users[0].as_ref(), INTERNAL_USER_ID);
}

#[tokio::test]
async fn internal_headers_use_dss_style_default_identity() {
    let (router, join_code, joined_users, validator) = join_by_code_router(Some(TEST_USER_ID));
    let request = join_by_code_request(join_code)
        .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(validator.validation_count(), 0);
    let joined_users = joined_users.lock().unwrap();
    assert_eq!(joined_users.len(), 1);
    assert_eq!(joined_users[0].as_ref(), TEST_USER_ID);
}

#[tokio::test]
async fn bearer_organization_is_propagated_to_entity_access() {
    let channel_id = Uuid::new_v4();
    let access_service = TestAccessService::allow();
    let (authorization_state, validator) = authorization_state_with_default(None);
    let router = channels_router(ChannelsRouterState::new(
        MockService,
        access_service.clone(),
        authorization_state,
    ));
    let request = Request::get(format!("/{channel_id}/attachments"))
        .header(
            header::AUTHORIZATION,
            format!("Bearer {ORGANIZATION_BEARER_TOKEN}"),
        )
        .body(Body::empty())
        .unwrap();

    let response = router.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(validator.validation_count(), 1);
    assert_eq!(
        access_service.permission_calls(),
        [PermissionCall {
            user_id: Some(TEST_USER_ID.to_string()),
            entity_id: channel_id.to_string(),
            entity_type: EntityType::Channel,
            organization_id: Some(i64::from(TEST_ORGANIZATION_ID)),
        }]
    );
}

#[tokio::test]
async fn active_participant_can_get_persisted_channel_join_code() {
    let channel_id = Uuid::new_v4();
    let join_code = Uuid::new_v4();
    let service = JoinLinkService::new(channel_id, join_code, vec![]);
    let requested_channel_ids = service.requested_channel_ids.clone();
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::builder()
                .uri(format!("/{channel_id}/join-link"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "join_code": join_code })
    );
    assert_eq!(*requested_channel_ids.lock().unwrap(), vec![channel_id]);
}

#[tokio::test]
async fn non_participant_cannot_get_channel_join_code() {
    let channel_id = Uuid::new_v4();
    let service = JoinLinkService::new(channel_id, Uuid::new_v4(), vec![]);
    let requested_channel_ids = service.requested_channel_ids.clone();
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::builder()
                .uri(format!("/{channel_id}/join-link"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(requested_channel_ids.lock().unwrap().is_empty());
}

#[tokio::test]
async fn non_private_channels_cannot_get_join_codes() {
    let non_private_channels = [
        ("public", Uuid::new_v4()),
        ("direct_message", Uuid::new_v4()),
        ("team", Uuid::new_v4()),
    ];
    let service = JoinLinkService::new(
        Uuid::new_v4(),
        Uuid::new_v4(),
        non_private_channels.iter().map(|(_, id)| *id).collect(),
    );
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    for (channel_type, channel_id) in non_private_channels {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/{channel_id}/join-link"))
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "expected {channel_type} channel to be forbidden"
        );
    }
}

#[tokio::test]
async fn join_channel_by_code_handles_malformed_and_unknown_codes() {
    let service = JoinLinkService::new(Uuid::new_v4(), Uuid::new_v4(), vec![]);
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let malformed_response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/join/not-a-uuid")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(malformed_response.status(), StatusCode::BAD_REQUEST);

    let unknown_response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/join/{}", Uuid::new_v4()))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown_response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn authenticated_user_can_join_by_code_without_channel_access() {
    let join_code = Uuid::new_v4();
    let service = JoinLinkService::new(Uuid::new_v4(), join_code, vec![]);
    let joined_users = service.joined_users.clone();
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/join/{join_code}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .len(),
        0
    );
    let users = joined_users.lock().unwrap();
    assert_eq!(users.len(), 1);
    assert_eq!(users[0].as_ref(), "macro|test@example.com");
}

#[tokio::test]
async fn channel_view_only_user_can_join_channel_by_id() {
    let channel_id = Uuid::new_v4();
    let mutation_service = RecordingMutationService::default();
    let joins = mutation_service.joins.clone();
    let access_service = TestAccessService::channel_view_only();
    let router = channels_router(ChannelsRouterState::new(
        mutation_service,
        access_service.clone(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::post(format!("/{channel_id}/join"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        access_service.permission_calls(),
        [PermissionCall {
            user_id: Some(TEST_USER_ID.to_string()),
            entity_id: channel_id.to_string(),
            entity_type: EntityType::Channel,
            organization_id: None,
        }]
    );
    let joins = joins.lock().unwrap();
    assert_eq!(joins.len(), 1);
    assert_eq!(joins[0].0.as_ref(), TEST_USER_ID);
    assert_eq!(joins[0].1, channel_id);
}

#[tokio::test]
async fn user_without_channel_access_cannot_join_channel_by_id() {
    let channel_id = Uuid::new_v4();
    let mutation_service = RecordingMutationService::default();
    let joins = mutation_service.joins.clone();
    let router = channels_router(ChannelsRouterState::new(
        mutation_service,
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::post(format!("/{channel_id}/join"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(joins.lock().unwrap().is_empty());
}

#[tokio::test]
async fn malformed_channel_id_does_not_invoke_join_service() {
    let mutation_service = RecordingMutationService::default();
    let joins = mutation_service.joins.clone();
    let access_service = TestAccessService::channel_view_only();
    let router = channels_router(ChannelsRouterState::new(
        mutation_service,
        access_service.clone(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = router
        .oneshot(
            Request::post("/not-a-uuid/join")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        access_service.permission_calls(),
        [PermissionCall {
            user_id: Some(TEST_USER_ID.to_string()),
            entity_id: "not-a-uuid".to_string(),
            entity_type: EntityType::Channel,
            organization_id: None,
        }]
    );
    assert!(joins.lock().unwrap().is_empty());
}

#[tokio::test]
async fn attachments_returns_empty_page() {
    let router = mock_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/attachments"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["items"], serde_json::json!([]));
    assert!(json["next_cursor"].is_null());
}

#[tokio::test]
async fn attachments_returns_500_on_service_error() {
    let router = error_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/attachments"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn participants_returns_empty_list() {
    let router = mock_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/participants"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json, serde_json::json!([]));
}

#[tokio::test]
async fn participants_returns_data_with_correct_shape() {
    let router = channels_router(ChannelsRouterState::new(
        ParticipantsService,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/participants"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let arr = json.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["role"], "owner");
    assert_eq!(arr[1]["role"], "member");
    assert_eq!(arr[0]["user_id"], "macro|user1@example.com");
}

#[tokio::test]
async fn participants_returns_500_on_service_error() {
    let router = error_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/participants"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["message"], "An internal server error occurred");
}

// --- POST /messages filter tests ---

#[tokio::test]
async fn attachment_references_returns_tagged_references() {
    let router = mock_router();
    let request = Request::builder()
        .uri("/attachments/document/doc1/references")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let references = json["references"].as_array().unwrap();
    assert_eq!(references.len(), 3);
    assert_eq!(references[0]["reference_type"], "channel");
    assert_eq!(references[0]["message_content"], "look at this");
    assert_eq!(references[1]["reference_type"], "comment");
    assert_eq!(references[1]["parent_entity_type"], "initiative");
    assert_eq!(
        references[1]["parent_entity_id"],
        "00000000-0000-0000-0000-0000000000a1"
    );
    assert_eq!(references[1]["message_content"], "discussed here");
    assert_eq!(references[2]["reference_type"], "generic");
    assert_eq!(references[2]["entity_id"], "doc1");
    assert_eq!(references[2]["source_entity_type"], "doc");
}

// --- Access control tests ---

#[tokio::test]
async fn non_member_cannot_access_attachments() {
    let router = denied_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/attachments"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn non_member_cannot_access_participants() {
    let router = denied_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/participants"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn missing_channel_returns_404() {
    let router = not_found_router();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .uri(format!("/{channel_id}/messages"))
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

// --- Activity endpoint tests ---

#[derive(Default)]
struct ActivityService {
    posts: Arc<Mutex<Vec<(String, Uuid, ActivityType)>>>,
}

impl ChannelService for ActivityService {
    async fn set_channel_picture(
        &self,
        _access: channels_core::ports::ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), channels_core::ports::ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<channels_core::models::ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        Ok(Vec::<ChannelAttachment>::new()
            .into_iter()
            .paginate_on(50, CreatedAt)
            .filter_on(())
            .into_page())
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        Ok(vec![])
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        Ok(vec![])
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        Ok(std::collections::HashMap::new())
    }

    async fn get_activities(&self, user_id: String) -> Result<Vec<Activity>, ChannelMessagesErr> {
        Ok(vec![Activity {
            id: Uuid::nil(),
            user_id,
            channel_id: Uuid::nil(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            viewed_at: None,
            interacted_at: None,
        }])
    }

    async fn post_activity(
        &self,
        access: EntityAccessReceipt<MemberParticipantRole>,
        activity_type: ActivityType,
    ) -> Result<Activity, ChannelMutationErr> {
        let actor = access.get_authenticated_user().unwrap().to_string();
        let channel_id = Uuid::parse_str(&access.entity().entity_id).unwrap();
        self.posts
            .lock()
            .unwrap()
            .push((actor.clone(), channel_id, activity_type));
        Ok(Activity {
            id: Uuid::nil(),
            user_id: actor,
            channel_id,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            viewed_at: None,
            interacted_at: None,
        })
    }
}

#[tokio::test]
async fn get_activity_returns_user_activities() {
    let router = channels_router(ChannelsRouterState::new(
        ActivityService::default(),
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));
    let request = Request::builder()
        .uri("/activity")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(json.is_array());
    assert_eq!(json[0]["user_id"], "macro|test@example.com");
}

#[tokio::test]
async fn post_activity_records_and_returns_activity() {
    let service = ActivityService::default();
    let posts = service.posts.clone();
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .method("POST")
        .uri("/activity")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::json!({
                "channel_id": channel_id.to_string(),
                "activity_type": "view"
            })
            .to_string(),
        ))
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["channel_id"], channel_id.to_string());

    let posts = posts.lock().unwrap();
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].0, "macro|test@example.com");
    assert_eq!(posts[0].1, channel_id);
    assert!(matches!(posts[0].2, ActivityType::View));
}

#[tokio::test]
async fn post_activity_rejects_non_members() {
    let router = channels_router(ChannelsRouterState::new(
        ActivityService::default(),
        TestAccessService::deny(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));
    let request = Request::builder()
        .method("POST")
        .uri("/activity")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::json!({
                "channel_id": Uuid::new_v4().to_string(),
                "activity_type": "view"
            })
            .to_string(),
        ))
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn post_activity_rejects_invalid_channel_id() {
    let router = channels_router(ChannelsRouterState::new(
        ActivityService::default(),
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));
    let request = Request::builder()
        .method("POST")
        .uri("/activity")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            serde_json::json!({
                "channel_id": "not-a-uuid",
                "activity_type": "interact"
            })
            .to_string(),
        ))
        .unwrap();

    let res = router.oneshot(request).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn picture_endpoint_accepts_any_participant_and_passes_the_verified_channel() {
    for role in [
        EntityParticipantRole::Member,
        EntityParticipantRole::Admin,
        EntityParticipantRole::Owner,
    ] {
        let service = RecordingMutationService::default();
        let pictures = service.pictures.clone();
        let mut access = TestAccessService::allow();
        access.channel_role = role;
        let app = channels_router(ChannelsRouterState::new(
            service,
            access,
            authorization_state(),
        ));
        let channel_id = Uuid::new_v4();
        let picture_id = Uuid::new_v4();
        let response = app
            .oneshot(
                Request::put(format!("/{channel_id}/profile_picture"))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {VALID_BEARER_TOKEN}"),
                    )
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({"profile_picture_id": picture_id}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            *pictures.lock().unwrap(),
            vec![(channel_id.to_string(), Some(picture_id))]
        );
    }
}

#[tokio::test]
async fn picture_endpoint_rejects_a_viewer_who_is_not_a_participant() {
    let service = RecordingMutationService::default();
    let pictures = service.pictures.clone();
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::channel_view_only(),
        authorization_state(),
    ));
    let response = app
        .oneshot(
            Request::put(format!("/{}/profile_picture", Uuid::new_v4()))
                .header(
                    header::AUTHORIZATION,
                    format!("Bearer {VALID_BEARER_TOKEN}"),
                )
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({"profile_picture_id": Uuid::new_v4()}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(pictures.lock().unwrap().is_empty());
}

fn share_request(channel_id: Uuid, body: serde_json::Value) -> Request<Body> {
    Request::post(format!("/{channel_id}/shares"))
        .header(
            header::AUTHORIZATION,
            format!("Bearer {VALID_BEARER_TOKEN}"),
        )
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn share_endpoint_grants_a_calendar_event_to_the_verified_channel() {
    let service = RecordingMutationService::default();
    let shares = service.shares.clone();
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ));
    let channel_id = Uuid::new_v4();
    let event_id = Uuid::new_v4();

    let response = app
        .oneshot(share_request(
            channel_id,
            serde_json::json!({"entityType": "calendar_event", "entityId": event_id}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        *shares.lock().unwrap(),
        vec![(
            TEST_USER_ID.to_string(),
            channel_id,
            vec![ReferencedShareItem::new(
                event_id.to_string(),
                ReferencedShareItemType::CalendarEvent,
            )],
        )]
    );
}

#[tokio::test]
async fn share_endpoint_refuses_an_item_the_caller_cannot_share() {
    let service = RecordingMutationService {
        share_outcome: Some(ReferenceShareOutcome::NotPermitted),
        ..RecordingMutationService::default()
    };
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ));

    let response = app
        .oneshot(share_request(
            Uuid::new_v4(),
            serde_json::json!({"entityType": "calendar_event", "entityId": Uuid::new_v4()}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json,
        serde_json::json!({"message": "you can only share a calendar event you hold on your own calendar, and private or confidential events are not shared"})
    );
}

#[tokio::test]
async fn share_endpoint_requires_channel_participation() {
    let service = RecordingMutationService::default();
    let shares = service.shares.clone();
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::channel_view_only(),
        authorization_state(),
    ));

    let response = app
        .oneshot(share_request(
            Uuid::new_v4(),
            serde_json::json!({"entityType": "document", "entityId": Uuid::new_v4()}),
        ))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(shares.lock().unwrap().is_empty());
}

fn create_channel_request(channel_type: &str) -> Request<Body> {
    Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({
                "name": "general",
                "channel_type": channel_type,
                "participants": [],
            })
            .to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn create_channel_rejects_public_channels() {
    let service = RecordingMutationService::default();
    let creates = service.creates.clone();
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = app.oneshot(create_channel_request("public")).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(creates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_channel_accepts_private_channels() {
    let service = RecordingMutationService::default();
    let creates = service.creates.clone();
    let app = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let response = app
        .oneshot(create_channel_request("private"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let creates = creates.lock().unwrap();
    assert_eq!(creates.len(), 1);
    assert_eq!(creates[0].channel_type, CreateChannelType::Private);
}

/// An account manager's key for [`TEST_USER_ID`]'s account.
const MANAGER_KEY: &str = "mak_manager";
/// [`TEST_USER_ID`]'s own API key.
const OWN_KEY: &str = "mak_own";

/// Admits [`MANAGER_KEY`] and [`OWN_KEY`], both acting as [`TEST_USER_ID`].
#[derive(Clone)]
struct Keys;

impl macro_authorization_core::ports::UserApiKeyAuthorizer for Keys {
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        Report<MacroAuthorizationError>,
    > {
        let account_manager = match api_key {
            OWN_KEY => None,
            MANAGER_KEY => Some(macro_authorization_core::models::AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com").unwrap(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: model_user::UserContext {
                user_id: TEST_USER_ID.to_owned(),
                fusion_user_id: "test-fusion-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
            account_manager,
        })
    }
}

/// A router whose authorization admits the session bearer and both API keys.
fn keyed_router<S: ChannelService>(service: S) -> Router {
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        FakeJwtValidator::default(),
        InternalAuthConfig {
            api_key: VALID_INTERNAL_KEY.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        Keys,
    )));
    channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization,
    ))
}

/// The three credentials that act as [`TEST_USER_ID`], and the status each
/// should get on a route an account manager may not use.
fn refusal_cases() -> [(&'static str, &'static str, String, StatusCode); 3] {
    [
        (
            "manager key",
            macro_authorization_inbound::USER_API_KEY_HEADER,
            MANAGER_KEY.to_owned(),
            StatusCode::FORBIDDEN,
        ),
        (
            "own key",
            macro_authorization_inbound::USER_API_KEY_HEADER,
            OWN_KEY.to_owned(),
            StatusCode::OK,
        ),
        (
            "session",
            header::AUTHORIZATION.as_str(),
            format!("Bearer {VALID_BEARER_TOKEN}"),
            StatusCode::OK,
        ),
    ]
}

/// A join code is a bearer link to the channel that outlasts an account
/// manager's revocation, so a manager's key may not fetch it; the person's
/// session and own key may.
#[tokio::test]
async fn an_account_manager_cannot_get_a_channel_join_code() {
    for (credential, name, value, expected) in refusal_cases() {
        let channel_id = Uuid::new_v4();
        let service = JoinLinkService::new(channel_id, Uuid::new_v4(), vec![]);
        let requested_channel_ids = service.requested_channel_ids.clone();
        let response = keyed_router(service)
            .oneshot(
                Request::get(format!("/{channel_id}/join-link"))
                    .header(name, &value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), expected, "{credential}");
        let requested = requested_channel_ids.lock().unwrap().clone();
        if expected == StatusCode::FORBIDDEN {
            assert!(requested.is_empty(), "{credential}: {requested:?}");
        } else {
            assert_eq!(requested, vec![channel_id], "{credential}");
        }
    }
}

/// A participant an account manager adds keeps the channel and its history
/// after the manager's revocation, so a manager's key may not add anyone;
/// the person's session and own key may.
#[tokio::test]
async fn an_account_manager_cannot_add_channel_participants() {
    for (credential, name, value, expected) in refusal_cases() {
        let response = keyed_router(RecordingMutationService::default())
            .oneshot(
                Request::post(format!("/{}/participants", Uuid::new_v4()))
                    .header(name, &value)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({ "participants": ["macro|outsider@example.com"] })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), expected, "{credential}");
    }
}

// --- Batch preview tests ---

/// Records the size of each preview batch it is asked for.
#[derive(Default)]
struct PreviewService {
    batches: Arc<Mutex<Vec<usize>>>,
}

impl ChannelService for PreviewService {
    async fn set_channel_picture(
        &self,
        _access: ChannelPictureAccess,
        _picture_id: Option<uuid::Uuid>,
    ) -> Result<(), ChannelMutationErr> {
        unimplemented!("picture mutation is not used by this fixture")
    }

    async fn get_channel_attachments(
        &self,
        _channel_id: ChannelId,
        _query: Query<Uuid, CreatedAt, ()>,
        _limit: u16,
        _attachment_type: Option<channels_core::models::ChannelAttachmentType>,
    ) -> Result<ChannelAttachmentsPage, ChannelMessagesErr> {
        unimplemented!("attachments are not used by this fixture")
    }

    async fn get_channel_participants(
        &self,
        _channel_id: ChannelId,
    ) -> Result<Vec<ChannelParticipant>, ChannelMessagesErr> {
        unimplemented!("participants are not used by this fixture")
    }

    async fn get_attachment_references(
        &self,
        _entity_type: String,
        _entity_id: String,
        _user_id: String,
    ) -> Result<Vec<channels_core::models::AttachmentEntityReference>, ChannelMessagesErr> {
        unimplemented!("attachment references are not used by this fixture")
    }

    async fn get_user_display_names(
        &self,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<std::collections::HashMap<MacroUserIdStr<'static>, String>, ChannelMessagesErr>
    {
        unimplemented!("display names are not used by this fixture")
    }

    async fn batch_get_channel_previews(
        &self,
        _viewer_user_id: MacroUserIdStr<'static>,
        _org_id: Option<i64>,
        channel_ids: Vec<String>,
    ) -> Result<Vec<ChannelPreview>, ChannelMessagesErr> {
        self.batches.lock().unwrap().push(channel_ids.len());
        Ok(vec![])
    }
}

fn preview_request(count: usize) -> Request<Body> {
    let channel_ids: Vec<String> = (0..count).map(|_| Uuid::new_v4().to_string()).collect();
    Request::post("/preview")
        .header("content-type", "application/json")
        .body(Body::from(
            serde_json::json!({ "channel_ids": channel_ids }).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn batch_preview_refuses_more_than_the_cap_before_any_lookup() {
    let service = PreviewService::default();
    let batches = service.batches.clone();
    let router = channels_router(ChannelsRouterState::new(
        service,
        TestAccessService::allow(),
        authorization_state(),
    ))
    .layer(axum::middleware::map_request(attach_bearer));

    let at_cap = router
        .clone()
        .oneshot(preview_request(MAX_BATCH_CHANNEL_IDS))
        .await
        .unwrap();
    assert_eq!(at_cap.status(), StatusCode::OK);

    let over_cap = router
        .oneshot(preview_request(MAX_BATCH_CHANNEL_IDS + 1))
        .await
        .unwrap();
    assert_eq!(over_cap.status(), StatusCode::BAD_REQUEST);
    assert_eq!(*batches.lock().unwrap(), vec![MAX_BATCH_CHANNEL_IDS]);
}
