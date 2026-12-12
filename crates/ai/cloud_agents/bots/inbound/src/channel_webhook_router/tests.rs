use super::*;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use bots_core::models::{
    Agent, AuthenticatedBot, Bot, BotChannel, BotChannelListCaller, BotKind, BotOwner,
    BotOwnerProfile, BotToken, CreateAgentRequest, CreateBotRequest, CreateBotTokenRequest,
    CreateBotTokenResponse, PatchAgentRequest, PatchBotRequest, UpdateAgentRequest,
};
use channels_core::models::Sender;
use entity_access_core::models::TeamRole;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use rootcause::Report;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
    entity_access_core::models::MemberParticipantRole,
    entity_access_core::models::ParticipantRole as EntityParticipantRole,
    entity_access_core::models::RequiredPermission, entity_access_core::models::UserTeamInfo,
    entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::models::BotActingUserClaims as AuthorizationBotActingUserClaims,
    macro_authorization_core::models::BotAuthentication,
    macro_authorization_core::models::BotScope,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::BotAuthorizer, macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::UserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::BOT_FOR_FUSIONAUTH_USER_ID_HEADER,
    macro_authorization_inbound::BOT_FOR_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::BOT_FOR_ORGANIZATION_ID_HEADER,
    macro_authorization_inbound::BOT_SCOPE_HEADER, macro_authorization_inbound::BOT_TOKEN_HEADER,
    macro_authorization_inbound::MacroAuthorizationState,
};

const DEFAULT_BEARER_TOKEN: &str = "macro|bot-admin@example.com";

#[derive(Clone)]
enum TestCreateMode {
    Ok(CreateChannelScopedBotResponse),
    Unauthorized,
}

#[derive(Clone)]
enum TestLegacyAuthMode {
    Ok {
        expected_channel_id: Uuid,
        expected_token: String,
        bot_id: BotId,
    },
    Unauthorized,
}

#[derive(Clone)]
enum TestMembershipMode {
    Ok {
        expected_channel_id: Uuid,
        expected_bot_id: BotId,
    },
    Unauthorized,
}

#[derive(Debug, Clone)]
struct CreateCall {
    caller: MacroUserIdStr<'static>,
    channel_id: Uuid,
}

#[derive(Debug, Clone)]
struct AuthCall {
    channel_id: Uuid,
    token: String,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
struct MembershipCall {
    channel_id: Uuid,
    bot_id: BotId,
}

#[derive(Clone)]
struct TestBotService {
    create_mode: TestCreateMode,
    legacy_auth_mode: TestLegacyAuthMode,
    membership_mode: TestMembershipMode,
    create_calls: Arc<AtomicUsize>,
    auth_calls: Arc<AtomicUsize>,
    membership_calls: Arc<AtomicUsize>,
    last_create: Arc<Mutex<Option<CreateCall>>>,
    last_auth: Arc<Mutex<Option<AuthCall>>>,
    last_membership: Arc<Mutex<Option<MembershipCall>>>,
}

impl TestBotService {
    fn for_create(response: CreateChannelScopedBotResponse) -> Self {
        Self::new(
            TestCreateMode::Ok(response),
            TestLegacyAuthMode::Unauthorized,
            TestMembershipMode::Unauthorized,
        )
    }

    fn for_webhook(channel_id: Uuid, token: &str, bot_id: BotId) -> Self {
        Self::new(
            TestCreateMode::Unauthorized,
            TestLegacyAuthMode::Ok {
                expected_channel_id: channel_id,
                expected_token: token.to_string(),
                bot_id,
            },
            TestMembershipMode::Ok {
                expected_channel_id: channel_id,
                expected_bot_id: bot_id,
            },
        )
    }

    fn for_preferred_webhook(channel_id: Uuid, bot_id: BotId) -> Self {
        Self::new(
            TestCreateMode::Unauthorized,
            TestLegacyAuthMode::Unauthorized,
            TestMembershipMode::Ok {
                expected_channel_id: channel_id,
                expected_bot_id: bot_id,
            },
        )
    }

    fn unauthorized_webhook() -> Self {
        Self::new(
            TestCreateMode::Unauthorized,
            TestLegacyAuthMode::Unauthorized,
            TestMembershipMode::Unauthorized,
        )
    }

    fn new(
        create_mode: TestCreateMode,
        legacy_auth_mode: TestLegacyAuthMode,
        membership_mode: TestMembershipMode,
    ) -> Self {
        Self {
            create_mode,
            legacy_auth_mode,
            membership_mode,
            create_calls: Arc::new(AtomicUsize::new(0)),
            auth_calls: Arc::new(AtomicUsize::new(0)),
            membership_calls: Arc::new(AtomicUsize::new(0)),
            last_create: Arc::new(Mutex::new(None)),
            last_auth: Arc::new(Mutex::new(None)),
            last_membership: Arc::new(Mutex::new(None)),
        }
    }
}

impl BotService for TestBotService {
    async fn create_agent(
        &self,
        _caller: MacroUserIdStr<'static>,
        _req: CreateAgentRequest,
    ) -> Result<Agent, BotError> {
        Err(BotError::NotFound("reached the service".into()))
    }

    async fn update_agent(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
        _req: UpdateAgentRequest,
    ) -> Result<Agent, BotError> {
        Err(BotError::NotFound("reached the service".into()))
    }

    async fn manageable_agent(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> Result<Agent, BotError> {
        unimplemented!()
    }

    async fn patch_agent(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
        _req: PatchAgentRequest,
    ) -> Result<Agent, BotError> {
        Err(BotError::NotFound("reached the service".into()))
    }

    async fn list_agents(&self, _caller: MacroUserIdStr<'static>) -> Result<Vec<Agent>, BotError> {
        unimplemented!()
    }

    async fn create_bot(
        &self,
        _caller: MacroUserIdStr<'static>,
        _req: CreateBotRequest,
    ) -> Result<Bot, BotError> {
        Err(BotError::NotFound("reached the service".into()))
    }

    async fn create_channel_scoped_bot(
        &self,
        caller: MacroUserIdStr<'static>,
        channel_id: Uuid,
        _req: CreateChannelScopedBotRequest,
    ) -> Result<CreateChannelScopedBotResponse, BotError> {
        self.create_calls.fetch_add(1, Ordering::SeqCst);
        *self.last_create.lock().expect("create call mutex poisoned") =
            Some(CreateCall { caller, channel_id });

        match &self.create_mode {
            TestCreateMode::Ok(response) => Ok(response.clone()),
            TestCreateMode::Unauthorized => Err(BotError::Unauthorized),
        }
    }

    async fn list_bots(&self, _caller: MacroUserIdStr<'static>) -> Result<Vec<Bot>, BotError> {
        unimplemented!()
    }

    async fn get_bot(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> Result<Bot, BotError> {
        unimplemented!()
    }

    async fn get_owner_profiles(&self, _ids: &[BotId]) -> Result<Vec<BotOwnerProfile>, BotError> {
        Ok(Vec::new())
    }

    async fn get_self(&self, _bot_id: BotId) -> Result<Bot, BotError> {
        unimplemented!()
    }

    async fn patch_bot(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
        _req: PatchBotRequest,
    ) -> Result<Bot, BotError> {
        unimplemented!()
    }

    async fn delete_bot(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> Result<(), BotError> {
        unimplemented!()
    }

    async fn add_bot_to_channel(
        &self,
        _access: EntityAccessReceipt<MemberParticipantRole>,
        _bot_id: BotId,
    ) -> Result<(), BotError> {
        unimplemented!()
    }

    async fn remove_bot_from_channel(
        &self,
        _caller: MacroUserIdStr<'static>,
        _channel_id: Uuid,
        _bot_id: BotId,
    ) -> Result<(), BotError> {
        unimplemented!()
    }

    async fn list_bot_channels(
        &self,
        _caller: BotChannelListCaller,
        _bot_id: BotId,
    ) -> Result<Vec<BotChannel>, BotError> {
        unimplemented!()
    }

    async fn list_channel_bots(&self, _channel_id: Uuid) -> Result<Vec<Bot>, BotError> {
        unimplemented!()
    }

    async fn create_token(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
        _req: CreateBotTokenRequest,
    ) -> Result<CreateBotTokenResponse, BotError> {
        unimplemented!()
    }

    async fn list_tokens(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> Result<Vec<BotToken>, BotError> {
        unimplemented!()
    }

    async fn revoke_token(
        &self,
        _caller: MacroUserIdStr<'static>,
        _bot_id: BotId,
        _token_id: Uuid,
    ) -> Result<(), BotError> {
        unimplemented!()
    }

    async fn ensure_bot_in_channel(&self, bot_id: BotId, channel_id: Uuid) -> Result<(), BotError> {
        self.membership_calls.fetch_add(1, Ordering::SeqCst);
        *self
            .last_membership
            .lock()
            .expect("membership call mutex poisoned") = Some(MembershipCall { channel_id, bot_id });

        match self.membership_mode {
            TestMembershipMode::Ok {
                expected_channel_id,
                expected_bot_id,
            } if channel_id == expected_channel_id && bot_id == expected_bot_id => Ok(()),
            TestMembershipMode::Ok { .. } | TestMembershipMode::Unauthorized => {
                Err(BotError::Unauthorized)
            }
        }
    }

    async fn channel_message_access(
        &self,
        bot_id: BotId,
        channel_id: Uuid,
    ) -> Result<EntityAccessReceipt<messages_core::service::MessageWrite>, BotError> {
        self.ensure_bot_in_channel(bot_id, channel_id).await?;
        EntityAccessReceipt::try_new_bot(
            bot_id.into_storage_id(),
            entity_access_core::models::BotReceiptScope::Channel { channel_id },
            entity_access_core::models::Entity {
                entity_id: channel_id.to_string(),
                entity_type: EntityType::Channel,
            },
            EntityPermission::ChannelRole {
                role: EntityParticipantRole::Member,
            },
        )
        .map_err(|_| BotError::Unauthorized)
    }

    async fn authenticate_token(&self, _token: &str) -> Result<AuthenticatedBot, BotError> {
        unimplemented!()
    }

    async fn authenticate_channel_token(
        &self,
        channel_id: Uuid,
        token: &str,
    ) -> Result<AuthenticatedBot, BotError> {
        self.auth_calls.fetch_add(1, Ordering::SeqCst);
        *self.last_auth.lock().expect("auth call mutex poisoned") = Some(AuthCall {
            channel_id,
            token: token.to_string(),
        });

        match &self.legacy_auth_mode {
            TestLegacyAuthMode::Ok {
                expected_channel_id,
                expected_token,
                bot_id,
            } if channel_id == *expected_channel_id && token == expected_token => {
                Ok(AuthenticatedBot {
                    bot_id: *bot_id,
                    kind: BotKind::Owned,
                })
            }
            _ => Err(BotError::Unauthorized),
        }
    }
}

#[derive(Clone, Copy)]
struct TestAccessService {
    role: EntityParticipantRole,
}

impl TestAccessService {
    const fn new(role: EntityParticipantRole) -> Self {
        Self { role }
    }
}

impl EntityAccessService for TestAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!()
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!()
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        unimplemented!()
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!()
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        unimplemented!()
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Ok(EntityPermission::ChannelRole { role: self.role })
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, uuid::Uuid, TeamRole), AccessError> {
        unimplemented!("channel webhook router tests do not support CRM entity access")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        unimplemented!()
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!()
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        unimplemented!()
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        unimplemented!()
    }
}

/// The post as the shared message service received it.
#[derive(Debug, Clone)]
struct PostedRequest {
    content: String,
    mentions: Vec<messages_core::models::SimpleMention>,
    thread_id: Option<Uuid>,
    attachments: Vec<messages_core::models::NewAttachment>,
    nonce: Option<String>,
    triggered_by: Option<String>,
    notification_policy: messages_core::models::PostMessageNotificationPolicy,
}

#[derive(Debug, Clone)]
struct PostedMessage {
    actor: Sender,
    channel_id: Uuid,
    req: PostedRequest,
}

#[derive(Clone, Copy)]
enum TestPostMode {
    Ok,
}

#[derive(Clone)]
struct TestChannelPoster {
    mode: TestPostMode,
    calls: Arc<Mutex<Vec<PostedMessage>>>,
}

impl TestChannelPoster {
    fn new() -> Self {
        Self {
            mode: TestPostMode::Ok,
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

#[async_trait::async_trait]
impl messages_core::api::MessageCommands for TestChannelPoster {
    async fn post_from_event(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: messages_core::models::PostMessage,
    ) -> Result<messages_core::models::Message, messages_core::ports::MessageError> {
        unimplemented!("channel webhooks do not post broker events")
    }

    async fn post(
        &self,
        access: EntityAccessReceipt<messages_core::service::MessageWrite>,
        input: messages_core::models::PostMessage,
    ) -> Result<messages_core::models::Message, messages_core::ports::MessageError> {
        let actor = match access.auth() {
            entity_access_core::models::EntityAccessAuth::Bot(bot) => {
                Sender::new_from_bot(bot.bot_id())
            }
            _ => panic!("webhook posts are always bot authored"),
        };
        let channel_id: Uuid = access.entity().entity_id.parse().unwrap();
        let triggered_by = access
            .acting_user_id()
            .map(|user| user.as_ref().to_string());
        self.calls
            .lock()
            .expect("posted message mutex poisoned")
            .push(PostedMessage {
                actor: actor.clone(),
                channel_id,
                req: PostedRequest {
                    content: input.content.clone(),
                    mentions: input.mentions.clone(),
                    thread_id: input.thread_id,
                    attachments: input.attachments.clone(),
                    nonce: input.nonce.clone(),
                    triggered_by: triggered_by.clone(),
                    notification_policy: input.notification_policy,
                },
            });
        match self.mode {
            TestPostMode::Ok => Ok(messages_core::models::Message {
                kind: messages_core::models::MessageKind::Message,
                id: Uuid::new_v4(),
                parent: messages_core::models::MessageParent::Channel(channel_id),
                thread_id: input.thread_id,
                sender_id: actor,
                guest_name: None,
                imported_author: None,
                bot_profile: None,
                mentions: Vec::new(),
                triggered_via: None,
                triggered_by,
                content: input.content,
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
                edited_at: None,
                deleted_at: None,
                attachments: Vec::new(),
                reactions: Vec::new(),
            }),
        }
    }
    async fn patch(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: messages_core::ports::MessagePatch,
    ) -> Result<messages_core::models::Message, messages_core::ports::MessageError> {
        unimplemented!()
    }
    async fn delete(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: Option<String>,
    ) -> Result<messages_core::models::Message, messages_core::ports::MessageError> {
        unimplemented!()
    }
    async fn react(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: String,
        _: bool,
        _: Option<String>,
    ) -> Result<messages_core::models::Message, messages_core::ports::MessageError> {
        unimplemented!()
    }
    async fn typing(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Option<Uuid>,
        _: bool,
        _: Option<String>,
    ) -> Result<(), messages_core::ports::MessageError> {
        unimplemented!()
    }
    async fn patch_thread(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: messages_core::models::ThreadPatch,
    ) -> Result<messages_core::models::ThreadState, messages_core::ports::MessageError> {
        unimplemented!()
    }
    async fn delete_thread(
        &self,
        _: EntityAccessReceipt<messages_core::service::MessageWrite>,
        _: Uuid,
        _: Option<String>,
    ) -> Result<messages_core::models::ThreadState, messages_core::ports::MessageError> {
        unimplemented!()
    }
}

#[derive(Clone)]
enum TestBotAuthorizationMode {
    Ok {
        expected_token: String,
        expected_claims: Option<AuthorizationBotActingUserClaims>,
        authentication: Box<BotAuthentication>,
    },
    Reject(MacroAuthorizationError),
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct BotAuthorizationCall {
    token: String,
    bot_scope: BotScope,
    claims: Option<AuthorizationBotActingUserClaims>,
}

#[derive(Clone)]
struct TestBotAuthorizer {
    mode: TestBotAuthorizationMode,
    calls: Arc<Mutex<Vec<BotAuthorizationCall>>>,
}

impl TestBotAuthorizer {
    fn authorized(
        token: &str,
        claims: Option<AuthorizationBotActingUserClaims>,
        authentication: BotAuthentication,
    ) -> Self {
        Self {
            mode: TestBotAuthorizationMode::Ok {
                expected_token: token.to_string(),
                expected_claims: claims,
                authentication: Box::new(authentication),
            },
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn rejecting(error: MacroAuthorizationError) -> Self {
        Self {
            mode: TestBotAuthorizationMode::Reject(error),
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn call_count(&self) -> usize {
        self.calls
            .lock()
            .expect("bot authorization calls mutex poisoned")
            .len()
    }
}

impl BotAuthorizer for TestBotAuthorizer {
    async fn authorize_bot(
        &self,
        bot_token: &str,
        bot_scope: BotScope,
        acting_user: Option<AuthorizationBotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("bot authorization calls mutex poisoned")
            .push(BotAuthorizationCall {
                token: bot_token.to_string(),
                bot_scope,
                claims: acting_user.clone(),
            });

        match &self.mode {
            TestBotAuthorizationMode::Ok {
                expected_token,
                expected_claims,
                authentication,
            } if bot_token == expected_token && acting_user == *expected_claims => {
                let mut authentication = authentication.as_ref().clone();
                authentication.bot_scope = bot_scope;
                Ok(authentication)
            }
            TestBotAuthorizationMode::Ok { .. } => {
                Err(Report::new(MacroAuthorizationError::InvalidCredentials))
            }
            TestBotAuthorizationMode::Reject(error) => Err(Report::new(*error)),
        }
    }
}

#[derive(Clone, Default)]
struct FakeJwtValidator;

impl JwtValidator for FakeJwtValidator {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: jwt.to_string(),
                fusion_user_id: "fusion-user".to_string(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

type TestAuthorizationService = MacroAuthorizationServiceImpl<FakeJwtValidator>;

/// An account manager's key for [`DEFAULT_BEARER_TOKEN`]'s account.
const MANAGER_KEY: &str = "mak_manager";
/// [`DEFAULT_BEARER_TOKEN`]'s own API key.
const OWN_KEY: &str = "mak_own";

/// Admits [`MANAGER_KEY`] and [`OWN_KEY`], both acting as
/// [`DEFAULT_BEARER_TOKEN`].
#[derive(Clone)]
struct TestUserApiKeyAuthorizer;

impl UserApiKeyAuthorizer for TestUserApiKeyAuthorizer {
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
                manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com").unwrap(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: model_user::UserContext {
                user_id: DEFAULT_BEARER_TOKEN.to_owned(),
                fusion_user_id: "fusion-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
            account_manager,
        })
    }
}

fn authorization_state(
    bot_authorizer: TestBotAuthorizer,
) -> MacroAuthorizationState<TestAuthorizationService> {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".to_string(),
            default_user_id: None,
        },
        bot_authorizer,
        TestUserApiKeyAuthorizer,
    );
    MacroAuthorizationState::new(Arc::new(service))
}

async fn attach_default_bearer(mut request: Request<Body>) -> Request<Body> {
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {DEFAULT_BEARER_TOKEN}").parse().unwrap(),
    );
    request
}

fn router(
    service: TestBotService,
    poster: TestChannelPoster,
    role: EntityParticipantRole,
) -> Router {
    channel_scoped_bot_router(ChannelBotWebhookRouterState::new(
        service,
        Arc::new(poster),
        TestAccessService::new(role),
        authorization_state(TestBotAuthorizer::rejecting(
            MacroAuthorizationError::InvalidCredentials,
        )),
    ))
    .layer(axum::middleware::map_request(attach_default_bearer))
}

fn webhook_router(service: TestBotService, poster: TestChannelPoster) -> Router {
    webhook_router_with_authorizer(service, poster, rejecting_bot_authorizer())
}

fn webhook_router_with_authorizer(
    service: TestBotService,
    poster: TestChannelPoster,
    bot_authorizer: TestBotAuthorizer,
) -> Router {
    channel_bot_webhook_router(ChannelBotWebhookRouterState::new(
        service,
        Arc::new(poster),
        TestAccessService::new(EntityParticipantRole::Member),
        authorization_state(bot_authorizer),
    ))
}

fn rejecting_bot_authorizer() -> TestBotAuthorizer {
    TestBotAuthorizer::rejecting(MacroAuthorizationError::InvalidCredentials)
}

fn bot_authentication(bot_id: BotId) -> BotAuthentication {
    BotAuthentication {
        bot_id,
        token_id: Uuid::new_v4(),
        bot_scope: BotScope::User,
        team_id: None,
        acting_user: None,
    }
}

fn bot_authentication_with_acting_user(bot_id: BotId) -> BotAuthentication {
    BotAuthentication {
        bot_id,
        token_id: Uuid::new_v4(),
        bot_scope: BotScope::User,
        team_id: None,
        acting_user: Some(MacroUserAuthentication {
            origin: macro_authorization_core::models::CredentialOrigin::Bot,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: MacroUserIdStr::parse_from_str("macro|acting-bot@example.com").unwrap(),
            user_context: Default::default(),
        }),
    }
}

fn webhook_request(channel_id: Uuid) -> axum::http::request::Builder {
    Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "application/json")
}

fn scoped_bot_response(bot_id: BotId) -> CreateChannelScopedBotResponse {
    let now = chrono::Utc::now();
    let bot_token = "mbot_test_1234".to_string();

    CreateChannelScopedBotResponse {
        bot: Bot {
            id: bot_id,
            kind: BotKind::Owned,
            owner: Some(BotOwner::User {
                user_id: "macro|bot-admin@example.com".to_string(),
            }),
            name: "Datadog Alerts".to_string(),
            handle: "datadog-alerts".to_string(),
            description: Some("Posts alarm notifications".to_string()),
            avatar_url: None,
            created_by: Some("macro|bot-admin@example.com".to_string()),
            created_at: now,
            updated_at: now,
            deleted_at: None,
            has_agent: false,
        },
        token: BotToken {
            id: Uuid::new_v4(),
            bot_id,
            token_prefix: "mbot_test".to_string(),
            label: Some("webhook".to_string()),
            last_used_at: None,
            expires_at: None,
            revoked_at: None,
            created_at: now,
        },
        bot_token,
    }
}

fn scoped_bot_request_body() -> Body {
    Body::from(
        serde_json::json!({
            "team_id": null,
            "name": "Datadog Alerts",
            "handle": "datadog-alerts",
            "description": "Posts alarm notifications",
            "avatar_url": null,
            "token_label": "webhook",
            "token_expires_at": null,
        })
        .to_string(),
    )
}

#[tokio::test]
async fn channel_webhook_router_admin_can_create_scoped_bot() {
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let service = TestBotService::for_create(scoped_bot_response(bot_id));
    let poster = TestChannelPoster::new();
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/bots/scoped"))
        .header("content-type", "application/json")
        .body(scoped_bot_request_body())
        .unwrap();

    let response = router(service.clone(), poster, EntityParticipantRole::Admin)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(service.create_calls.load(Ordering::SeqCst), 1);

    let call = service
        .last_create
        .lock()
        .expect("create call mutex poisoned")
        .clone()
        .expect("create call recorded");
    assert_eq!(call.caller.as_ref(), "macro|bot-admin@example.com");
    assert_eq!(call.channel_id, channel_id);
}

#[tokio::test]
async fn an_agents_program_cannot_create_a_scoped_bot_with_its_token() {
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let service = TestBotService::for_create(scoped_bot_response(bot_id));
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/bots/scoped"))
        .header("content-type", "application/json")
        .header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1")
        .body(scoped_bot_request_body())
        .unwrap();

    let response = router(
        service.clone(),
        TestChannelPoster::new(),
        EntityParticipantRole::Admin,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(service.create_calls.load(Ordering::SeqCst), 0);
}

/// An account manager's credential authenticates as the channel admin, but
/// another account's agent holds it: the minted token's secret would reach
/// it, so the mint is refused, as `/bots/{id}/tokens` refuses it.
#[tokio::test]
async fn an_account_manager_cannot_create_a_scoped_bot() {
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let service = TestBotService::for_create(scoped_bot_response(bot_id));
    let channel_id = Uuid::new_v4();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/bots/scoped"))
        .header("content-type", "application/json")
        .header(
            macro_authorization_inbound::USER_API_KEY_HEADER,
            MANAGER_KEY,
        )
        .body(scoped_bot_request_body())
        .unwrap();

    // No default bearer: the manager's key is the request's only credential.
    let response = channel_scoped_bot_router(ChannelBotWebhookRouterState::new(
        service.clone(),
        Arc::new(TestChannelPoster::new()),
        TestAccessService::new(EntityParticipantRole::Admin),
        authorization_state(TestBotAuthorizer::rejecting(
            MacroAuthorizationError::InvalidCredentials,
        )),
    ))
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(service.create_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn channel_webhook_router_preferred_token_posts_as_bot() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_preferred";
    let service = TestBotService::for_preferred_webhook(channel_id, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(token, None, bot_authentication(bot_id));
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            serde_json::json!({ "content": "hello preferred" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(authorizer.call_count(), 1);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *service
            .last_membership
            .lock()
            .expect("membership call mutex poisoned"),
        Some(MembershipCall { channel_id, bot_id })
    );

    let calls = poster.calls.lock().expect("posted message mutex poisoned");
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.actor, Sender::new_from_bot(bot_id));
    assert_eq!(call.channel_id, channel_id);
    assert_eq!(call.req.content, "hello preferred");
    assert!(call.req.triggered_by.is_none());
    assert_eq!(
        call.req.notification_policy,
        messages_core::models::PostMessageNotificationPolicy::Default
    );
}

#[tokio::test]
async fn channel_webhook_router_posts_a_silent_message_silently() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_silent";
    let service = TestBotService::for_preferred_webhook(channel_id, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(token, None, bot_authentication(bot_id));
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            serde_json::json!({ "content": "nightly sync done", "notification_policy": "Silent" })
                .to_string(),
        ))
        .unwrap();

    let response = webhook_router_with_authorizer(service, poster.clone(), authorizer)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let calls = poster.calls.lock().expect("posted message mutex poisoned");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].req.content, "nightly sync done");
    assert_eq!(
        calls[0].req.notification_policy,
        messages_core::models::PostMessageNotificationPolicy::Silent
    );
}

#[tokio::test]
async fn channel_webhook_router_refuses_an_unknown_notification_policy() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_bad_policy";
    let service = TestBotService::for_preferred_webhook(channel_id, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(token, None, bot_authentication(bot_id));
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            serde_json::json!({ "content": "nightly sync done", "notification_policy": "silent" })
                .to_string(),
        ))
        .unwrap();

    let response = webhook_router_with_authorizer(service, poster.clone(), authorizer)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_refuses_malformed_json_that_names_a_policy() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_malformed_policy";
    let service = TestBotService::for_preferred_webhook(channel_id, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(token, None, bot_authentication(bot_id));
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            r#"{"content":"nightly sync done","notification_policy":"Silent",}"#,
        ))
        .unwrap();

    let response = webhook_router_with_authorizer(service, poster.clone(), authorizer)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_verified_acting_user_is_not_used_for_attribution() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_acting_user";
    let claims = AuthorizationBotActingUserClaims {
        user_id: Some("macro|acting-bot@example.com".to_string()),
        fusion_user_id: Some("fusion-acting-bot".to_string()),
        organization_id: Some(42),
    };
    let service = TestBotService::for_preferred_webhook(channel_id, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(
        token,
        Some(claims.clone()),
        bot_authentication_with_acting_user(bot_id),
    );
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .header(
            BOT_FOR_MACRO_USER_ID_HEADER,
            claims.user_id.as_deref().unwrap(),
        )
        .header(
            BOT_FOR_FUSIONAUTH_USER_ID_HEADER,
            claims.fusion_user_id.as_deref().unwrap(),
        )
        .header(
            BOT_FOR_ORGANIZATION_ID_HEADER,
            claims.organization_id.unwrap(),
        )
        .body(Body::from(
            serde_json::json!({ "content": "verified user" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        authorizer
            .calls
            .lock()
            .expect("bot authorization calls mutex poisoned")
            .as_slice(),
        &[BotAuthorizationCall {
            token: token.to_string(),
            bot_scope: BotScope::User,
            claims: Some(claims),
        }]
    );
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 1);
    let calls = poster.calls.lock().expect("posted message mutex poisoned");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].actor, Sender::new_from_bot(bot_id));
    assert!(calls[0].req.triggered_by.is_none());
}

#[tokio::test]
async fn channel_webhook_router_cookie_only_user_is_forbidden_without_posting() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = rejecting_bot_authorizer();
    let request = webhook_request(channel_id)
        .header("cookie", "macro-access-token=macro|cookie-user@example.com")
        .body(Body::from(
            serde_json::json!({ "content": "user request" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let error: ErrorResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.message, "forbidden");
    assert_eq!(authorizer.call_count(), 0);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_bot_token_and_user_are_ambiguous_without_posting() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = rejecting_bot_authorizer();
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, "mbot_test_preferred")
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .header(
            header::AUTHORIZATION,
            "Bearer macro|explicit-user@example.com",
        )
        .body(Body::from(
            serde_json::json!({ "content": "ambiguous" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let error: ErrorResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.message, "conflicting_credentials");
    assert_eq!(authorizer.call_count(), 0);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_both_bot_headers_are_ambiguous_before_validation() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let legacy_token = "mbot_test_legacy";
    let service = TestBotService::for_webhook(channel_id, legacy_token, bot_id);
    let poster = TestChannelPoster::new();
    let authorizer = rejecting_bot_authorizer();
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, "mbot_test_invalid_preferred")
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .header(CHANNEL_BOT_TOKEN_HEADER, legacy_token)
        .body(Body::from(
            serde_json::json!({ "content": "ambiguous" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let error: ErrorResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(error.message, "ambiguous credentials");
    assert_eq!(authorizer.call_count(), 0);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_invalid_preferred_token_does_not_fall_back_to_legacy() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = rejecting_bot_authorizer();
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, "mbot_test_invalid_preferred")
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            serde_json::json!({ "content": "invalid preferred" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(authorizer.call_count(), 1);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_preferred_bot_outside_channel_is_unauthorized() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_outside_channel";
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::authorized(token, None, bot_authentication(bot_id));
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .body(Body::from(
            serde_json::json!({ "content": "outside channel" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(authorizer.call_count(), 1);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 1);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_rejected_acting_user_is_forbidden_without_posting() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = TestBotAuthorizer::rejecting(MacroAuthorizationError::ActingUserNotAuthorized);
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, "mbot_test_forbidden_claims")
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .header(BOT_FOR_MACRO_USER_ID_HEADER, "macro|forbidden@example.com")
        .body(Body::from(
            serde_json::json!({ "content": "forbidden" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(authorizer.call_count(), 1);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert_eq!(service.membership_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_legacy_valid_json_posts_as_bot() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_valid";
    let service = TestBotService::for_webhook(channel_id, token, bot_id);
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "application/json")
        .header(CHANNEL_BOT_TOKEN_HEADER, token)
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 1);

    let auth_call = service
        .last_auth
        .lock()
        .expect("auth call mutex poisoned")
        .clone()
        .expect("auth call recorded");
    assert_eq!(auth_call.channel_id, channel_id);
    assert_eq!(auth_call.token, token);

    let calls = poster.calls.lock().expect("posted message mutex poisoned");
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.actor, Sender::new_from_bot(bot_id));
    assert_eq!(call.channel_id, channel_id);
    assert_eq!(call.req.content, "hello");
    assert!(call.req.mentions.is_empty());
    assert!(call.req.attachments.is_empty());
    assert!(call.req.thread_id.is_none());
    assert!(call.req.nonce.is_none());
    assert!(call.req.triggered_by.is_none());
}

#[tokio::test]
async fn channel_webhook_router_raw_body_starting_with_brace_posts_as_bot() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_valid";
    let content = "{raw alert payload";
    let service = TestBotService::for_webhook(channel_id, token, bot_id);
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "text/plain")
        .header(CHANNEL_BOT_TOKEN_HEADER, token)
        .body(Body::from(content))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 1);

    let calls = poster.calls.lock().expect("posted message mutex poisoned");
    assert_eq!(calls.len(), 1);
    let call = &calls[0];
    assert_eq!(call.actor, Sender::new_from_bot(bot_id));
    assert_eq!(call.channel_id, channel_id);
    assert_eq!(call.req.content, content);
}

#[tokio::test]
async fn channel_webhook_router_invalid_token_returns_unauthorized_without_posting() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let service = TestBotService::for_webhook(channel_id, "mbot_test_valid", bot_id);
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "application/json")
        .header(CHANNEL_BOT_TOKEN_HEADER, "mbot_test_invalid")
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 1);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_missing_token_header_returns_unauthorized_without_posting() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let authorizer = rejecting_bot_authorizer();
    let request = webhook_request(channel_id)
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();

    let response =
        webhook_router_with_authorizer(service.clone(), poster.clone(), authorizer.clone())
            .oneshot(request)
            .await
            .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(authorizer.call_count(), 0);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_wrong_channel_returns_unauthorized_without_posting() {
    let expected_channel_id = Uuid::new_v4();
    let requested_channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_valid";
    let service = TestBotService::for_webhook(expected_channel_id, token, bot_id);
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{requested_channel_id}/webhook"))
        .header("content-type", "application/json")
        .header(CHANNEL_BOT_TOKEN_HEADER, token)
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 1);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_revoked_token_auth_failure_returns_unauthorized() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "application/json")
        .header(CHANNEL_BOT_TOKEN_HEADER, "mbot_test_revoked")
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 1);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

#[tokio::test]
async fn channel_webhook_router_empty_content_returns_bad_request_without_authenticating() {
    let channel_id = Uuid::new_v4();
    let service = TestBotService::unauthorized_webhook();
    let poster = TestChannelPoster::new();
    let request = Request::builder()
        .method("POST")
        .uri(format!("/channels/{channel_id}/webhook"))
        .header("content-type", "application/json")
        .header(CHANNEL_BOT_TOKEN_HEADER, "mbot_test_valid")
        .body(Body::from(
            serde_json::json!({ "content": "  \n\t" }).to_string(),
        ))
        .unwrap();

    let response = webhook_router(service.clone(), poster.clone())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(service.auth_calls.load(Ordering::SeqCst), 0);
    assert!(
        poster
            .calls
            .lock()
            .expect("posted message mutex poisoned")
            .is_empty()
    );
}

/// The scoped-bot mint without the default bearer, so a request can carry a
/// user API key instead.
fn keyed_router(service: TestBotService) -> Router {
    channel_scoped_bot_router(ChannelBotWebhookRouterState::new(
        service,
        Arc::new(TestChannelPoster::new()),
        TestAccessService::new(EntityParticipantRole::Admin),
        authorization_state(rejecting_bot_authorizer()),
    ))
}

/// The scoped mint returns a lasting bot token: an account manager's key may
/// not mint one, while the person's own key and session still do.
#[tokio::test]
async fn an_account_managers_key_cannot_create_a_scoped_bot() {
    let channel_id = Uuid::new_v4();
    let scoped = |key: &str| {
        Request::builder()
            .method("POST")
            .uri(format!("/channels/{channel_id}/bots/scoped"))
            .header("content-type", "application/json")
            .header("x-macro-user-api-key", key)
            .body(scoped_bot_request_body())
            .unwrap()
    };

    let service =
        TestBotService::for_create(scoped_bot_response(BotId::new_from_uuid(Uuid::new_v4())));
    let response = keyed_router(service.clone())
        .oneshot(scoped(MANAGER_KEY))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    assert!(
        String::from_utf8_lossy(&body)
            .contains(macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL)
    );
    assert_eq!(service.create_calls.load(Ordering::SeqCst), 0);

    let response = keyed_router(service.clone())
        .oneshot(scoped(OWN_KEY))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(service.create_calls.load(Ordering::SeqCst), 1);
}

/// Bots and agent definitions (MCP servers, the computer, auto-accepted
/// permissions) outlast the manager's access: its key is refused on create
/// and edit, while the person's own key and session reach the service.
#[tokio::test]
async fn an_account_managers_key_cannot_create_or_edit_bots_and_agents() {
    let agent_id = Uuid::new_v4();
    let agent = serde_json::json!({
        "team_id": null,
        "name": "Helper",
        "handle": "helper",
        "description": null,
        "avatar_url": null,
        "instructions": "Help.",
        "harness": "claude",
        "default_model": "model",
        "channel_scope": "all",
        "is_coding": false,
    });
    let routes = [
        ("POST", "/agents".to_owned(), agent.clone()),
        ("PUT", format!("/agents/{agent_id}"), agent),
        (
            "PATCH",
            format!("/agents/{agent_id}"),
            serde_json::json!({}),
        ),
        (
            "POST",
            "/bots".to_owned(),
            serde_json::json!({"team_id": null, "name": "Bot", "handle": "bot"}),
        ),
    ];
    let router = crate::axum_router::bots_router(crate::axum_router::BotsRouterState::new(
        TestBotService::for_create(scoped_bot_response(BotId::new_from_uuid(Uuid::new_v4()))),
        TestAccessService::new(EntityParticipantRole::Admin),
        authorization_state(rejecting_bot_authorizer()),
    ));
    for (method, uri, body) in routes {
        for (header, value, status) in [
            (
                "x-macro-user-api-key",
                MANAGER_KEY.to_owned(),
                StatusCode::FORBIDDEN,
            ),
            (
                "x-macro-user-api-key",
                OWN_KEY.to_owned(),
                StatusCode::NOT_FOUND,
            ),
            (
                "authorization",
                format!("Bearer {DEFAULT_BEARER_TOKEN}"),
                StatusCode::NOT_FOUND,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(&uri)
                        .header("content-type", "application/json")
                        .header(header, &value)
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{method} {uri} {header}");
        }
    }
}

/// Captures formatted events and closed spans (with their fields) while alive.
struct CapturedTelemetry {
    output: Arc<Mutex<Vec<u8>>>,
    _guard: tracing::subscriber::DefaultGuard,
}

impl CapturedTelemetry {
    fn start() -> Self {
        let output = Arc::new(Mutex::new(Vec::new()));
        let writer = output.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::TRACE)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .with_writer(move || CaptureWriter(writer.clone()))
            .finish();
        // Callsites cache their interest globally, from whichever thread
        // reaches them first: a parallel test with no subscriber would turn
        // them off for good. A global subscriber that wants everything keeps
        // them on; each test still captures only its own thread.
        static GLOBAL: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        GLOBAL.get_or_init(|| {
            let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
        });
        let guard = tracing::subscriber::set_default(subscriber);
        Self {
            output,
            _guard: guard,
        }
    }

    fn text(&self) -> String {
        String::from_utf8(self.output.lock().expect("capture mutex poisoned").clone())
            .expect("captured telemetry is UTF-8")
    }
}

struct CaptureWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CaptureWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("capture mutex poisoned")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn channel_webhook_router_invalid_token_is_an_outcome_not_an_error_log() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let service = TestBotService::for_webhook(channel_id, "mbot_test_valid", bot_id);
    let request = webhook_request(channel_id)
        .header(CHANNEL_BOT_TOKEN_HEADER, "mbot_test_invalid")
        .body(Body::from(
            serde_json::json!({ "content": "hello" }).to_string(),
        ))
        .unwrap();
    let telemetry = CapturedTelemetry::start();

    let response = webhook_router(service, TestChannelPoster::new())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let text = telemetry.text();
    assert!(
        !text.contains("ERROR"),
        "a refused caller logged an error: {text}"
    );
    assert!(text.contains("outcome=\"unauthorized\""), "{text}");
}

#[tokio::test]
async fn channel_webhook_router_span_never_records_the_acting_users_email() {
    let channel_id = Uuid::new_v4();
    let bot_id = BotId::new_from_uuid(Uuid::new_v4());
    let token = "mbot_test_acting_user";
    let claims = AuthorizationBotActingUserClaims {
        user_id: Some("macro|acting-bot@example.com".to_string()),
        fusion_user_id: Some("fusion-acting-bot".to_string()),
        organization_id: Some(42),
    };
    let authorizer = TestBotAuthorizer::authorized(
        token,
        Some(claims.clone()),
        bot_authentication_with_acting_user(bot_id),
    );
    let request = webhook_request(channel_id)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
        .header(
            BOT_FOR_MACRO_USER_ID_HEADER,
            claims.user_id.as_deref().unwrap(),
        )
        .header(
            BOT_FOR_FUSIONAUTH_USER_ID_HEADER,
            claims.fusion_user_id.as_deref().unwrap(),
        )
        .header(
            BOT_FOR_ORGANIZATION_ID_HEADER,
            claims.organization_id.unwrap(),
        )
        .body(Body::from(
            serde_json::json!({ "content": "verified user" }).to_string(),
        ))
        .unwrap();
    let telemetry = CapturedTelemetry::start();

    let response = webhook_router_with_authorizer(
        TestBotService::for_preferred_webhook(channel_id, bot_id),
        TestChannelPoster::new(),
        authorizer,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let text = telemetry.text();
    // Only this handler's span: the authorization service's spans are its own.
    let handler_span = text
        .lines()
        .find(|line| line.contains("post_channel_webhook_handler{"))
        .unwrap_or_else(|| panic!("no webhook handler span: {text}"));
    assert!(
        handler_span.contains("outcome=\"posted\""),
        "{handler_span}"
    );
    assert!(
        handler_span.contains(&format!("bot_id={bot_id}")),
        "{handler_span}"
    );
    assert!(
        !handler_span.contains("acting-bot@example.com"),
        "{handler_span}"
    );
}
