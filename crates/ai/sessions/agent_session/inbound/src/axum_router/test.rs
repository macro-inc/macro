use super::*;
use agent_session_core::model::{SessionStatus, session_owner_user};
use axum::body::Body;
use axum::http::{Request, header};
use bot_id::BotId;
use chrono::Utc;
use rootcause::Report;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use {
    macro_authorization_core::models::BotActingUserClaims,
    macro_authorization_core::models::BotAuthentication,
    macro_authorization_core::models::BotScope,
    macro_authorization_core::models::HarnessAuthentication,
    macro_authorization_core::models::HarnessAuthorizationOwner,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::BotAuthorizer,
    macro_authorization_core::ports::HarnessAuthorizer,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::BOT_FOR_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::BOT_SCOPE_HEADER, macro_authorization_inbound::BOT_TOKEN_HEADER,
    macro_authorization_inbound::HARNESS_FOR_MACRO_USER_ID_HEADER,
    macro_authorization_inbound::HARNESS_TOKEN_HEADER,
};

#[tokio::test]
async fn admission_maps_to_shared_public_http_contract_on_create_and_control() {
    use {ai_billing_core::AiAdmissionError, ai_billing_core::DenyReason};
    for (error, status) in [
        (
            AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
            StatusCode::PAYMENT_REQUIRED,
        ),
        (
            AiAdmissionError::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
        ),
    ] {
        let responses = [
            AgentSessionApiError::Domain(error.into()).into_response(),
            CreateSessionApiError::Domain(error.into()).into_response(),
            AgentSessionApiError::Domain(AgentSessionError::from(
                rootcause::report!(error).into_dynamic(),
            ))
            .into_response(),
        ];
        for response in responses {
            assert_eq!(response.status(), status);
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(
                value,
                serde_json::json!({"error": error.to_string(), "code": error.code()})
            );
        }
    }
}

#[test]
fn openapi_documents_session_admission_failures() {
    #[derive(utoipa::OpenApi)]
    #[openapi(paths(create_agent_session_handler, control_agent_session_handler))]
    struct ApiDoc;

    let schema = serde_json::to_value(<ApiDoc as utoipa::OpenApi>::openapi()).unwrap();
    for path in ["/agent-sessions", "/agent-sessions/{session_id}/control"] {
        let responses = &schema["paths"][path]["post"]["responses"];
        for status in ["402", "503"] {
            assert_eq!(
                responses[status]["content"]["application/json"]["schema"]["$ref"],
                "#/components/schemas/AiAdmissionErrorBody"
            );
        }
    }
    assert_eq!(
        schema["paths"]["/agent-sessions/{session_id}/control"]["post"]["responses"]["503"]["content"]
            ["text/plain"]["schema"]["type"],
        "string"
    );
    assert!(schema["components"]["schemas"]["AiAdmissionErrorBody"].is_object());
}

/// A read answers "not yours" and "not there" differently, and says so in the
/// contract: a client that cannot tell them apart has no way to know a
/// refusal of a session it has only just created is worth trying again.
#[test]
fn openapi_separates_a_missing_session_from_a_refused_one() {
    #[derive(utoipa::OpenApi)]
    #[openapi(paths(get_agent_session_handler))]
    struct ApiDoc;

    let schema = serde_json::to_value(<ApiDoc as utoipa::OpenApi>::openapi()).unwrap();
    let responses = &schema["paths"]["/agent-sessions/{session_id}"]["get"]["responses"];
    assert!(responses["401"].is_object());
    assert!(responses["404"].is_object());
}

const BOT_TOKEN: &str = "mbot_self_test";
const HARNESS_TOKEN: &str = "mhns_self_test";
const OWNER: &str = "macro|owner@example.com";
const STRANGER: &str = "macro|stranger@example.com";
const TEAM_ID: Uuid = Uuid::from_u128(0x7EA3);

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

/// Accepts exactly [`BOT_TOKEN`] as [`BotId::TEST_A`].
#[derive(Clone)]
struct SelfBotAuthorizer;

impl BotAuthorizer for SelfBotAuthorizer {
    async fn authorize_bot(
        &self,
        bot_token: &str,
        bot_scope: BotScope,
        acting_user: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        if bot_token != BOT_TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        let acting_user = match acting_user.and_then(|claims| claims.user_id) {
            Some(user_id) => {
                let macro_user_id = MacroUserIdStr::try_from(user_id.clone())
                    .map_err(|_| Report::new(MacroAuthorizationError::ActingUserNotAuthorized))?;
                Some(MacroUserAuthentication {
                    origin: macro_authorization_core::models::CredentialOrigin::Bot,
                    agent_id: None,
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    macro_user_id,
                    user_context: model_user::UserContext {
                        user_id,
                        fusion_user_id: "fusion-owner".to_owned(),
                        permissions: None,
                        organization_id: None,
                    },
                })
            }
            None => None,
        };
        Ok(BotAuthentication {
            bot_id: BotId::TEST_A,
            token_id: Uuid::new_v4(),
            bot_scope,
            team_id: Some(TEAM_ID),
            acting_user,
        })
    }
}

/// Accepts exactly [`HARNESS_TOKEN`] as [`harness_id::HarnessId::TEST_A`],
/// acting for [`OWNER`].
#[derive(Clone)]
struct SelfHarnessAuthorizer;

impl HarnessAuthorizer for SelfHarnessAuthorizer {
    async fn authorize_harness(
        &self,
        harness_token: &str,
        acting_user_claim: Option<String>,
    ) -> Result<HarnessAuthentication, Report<MacroAuthorizationError>> {
        if harness_token != HARNESS_TOKEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        let macro_user_id =
            MacroUserIdStr::try_from(acting_user_claim.unwrap_or_else(|| OWNER.to_owned()))
                .map_err(|_| Report::new(MacroAuthorizationError::ActingUserNotAuthorized))?;
        let user_id = macro_user_id.as_ref().to_owned();
        Ok(HarnessAuthentication {
            harness_id: harness_id::HarnessId::TEST_A,
            token_id: Uuid::new_v4(),
            owner: HarnessAuthorizationOwner::User {
                user_id: user_id.clone(),
            },
            acting_user: MacroUserAuthentication {
                origin: macro_authorization_core::models::CredentialOrigin::Harness,
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                macro_user_id,
                user_context: model_user::UserContext {
                    user_id,
                    fusion_user_id: "fusion-owner".to_owned(),
                    permissions: None,
                    organization_id: None,
                },
            },
        })
    }
}

/// Records opens and answers with a canned session row.
#[derive(Default)]
struct RecordingOpener {
    opened: Mutex<Vec<OpenExternalAgentSession>>,
    managed: Mutex<Vec<OpenManagedSession>>,
    /// What a managed open is refused with, when set.
    refusal: Option<ai_billing_core::AiAdmissionError>,
}

impl SessionOpener for RecordingOpener {
    async fn warm_session(
        &self,
        _owner: model_owner::Owner,
        _id: AgentSessionId,
    ) -> agent_session_core::error::Result<Option<agent_session_core::model::AgentSession>> {
        Ok(None)
    }

    async fn open_external_session(
        &self,
        request: OpenExternalAgentSession,
    ) -> agent_session_core::error::Result<AgentSession> {
        session_owner_user(&request.owner)?;
        let session = AgentSession {
            origin: Default::default(),
            repo_branch: None,
            pull_request_url: None,
            task_id: None,
            id: AgentSessionId::TEST_A,
            name: request.name.clone().unwrap_or_else(|| {
                agent_session_core::model::DEFAULT_AGENT_SESSION_NAME.to_owned()
            }),
            archived: None,
            owner_id: request.owner.clone(),
            thread_id: request.thread.as_ref().map(|thread| thread.thread_id),
            thread_parent: request.thread.as_ref().map(|thread| thread.parent.clone()),
            originating_message_id: request.thread.as_ref().map(|thread| thread.message_id),
            bot_id: request.bot_id,
            model: "claude".to_owned(),
            harness: "opencode".to_owned(),
            repo_url: request.repo_url.clone(),
            workspace: request.workspace.clone(),
            sandbox_size: agent_session_core::model::SandboxSize::Default,
            instructions: request.instructions.clone(),
            mcp_servers: Default::default(),
            acp_session_id: request.acp_session_id.clone(),
            external: None,
            status: SessionStatus::NoMessages,
            runtime_credential_stale: false,
            parent_session_id: None,
            created_at: Utc::now(),
            modified_at: Utc::now(),
            source: agent_session_core::model::SessionSource::User,
            visibility: agent_session_core::model::SessionVisibility::Listed,
        };
        self.opened.lock().unwrap().push(request);
        Ok(session)
    }

    async fn open_managed_session(
        &self,
        request: OpenManagedSession,
    ) -> agent_session_core::error::Result<AgentSession> {
        if let Some(refusal) = self.refusal {
            return Err(refusal.into());
        }
        session_owner_user(&request.owner)?;
        let bot_id = request
            .profile
            .as_ref()
            .map_or(BotId::TEST_B, |selected| selected.bot_id);
        let session = AgentSession {
            origin: Default::default(),
            repo_branch: None,
            pull_request_url: None,
            task_id: None,
            id: AgentSessionId::TEST_A,
            name: agent_session_core::model::DEFAULT_AGENT_SESSION_NAME.to_owned(),
            archived: None,
            owner_id: request.owner.clone(),
            thread_id: None,
            thread_parent: None,
            originating_message_id: None,
            bot_id,
            model: "claude".to_owned(),
            harness: "opencode".to_owned(),
            repo_url: Some("https://github.com/macro-inc/macro".to_owned()),
            workspace: agent_session_core::MANAGED_CONTAINER_WORKSPACE.to_owned(),
            sandbox_size: agent_session_core::model::SandboxSize::Default,
            instructions: request.instructions.clone(),
            mcp_servers: Default::default(),
            acp_session_id: None,
            external: None,
            status: SessionStatus::NoMessages,
            runtime_credential_stale: false,
            parent_session_id: None,
            created_at: Utc::now(),
            modified_at: Utc::now(),
            source: agent_session_core::model::SessionSource::User,
            visibility: agent_session_core::model::SessionVisibility::Listed,
        };
        self.managed.lock().unwrap().push(request);
        Ok(session)
    }

    async fn find_thread_session(
        &self,
        _thread_id: Uuid,
        _bot_id: BotId,
    ) -> agent_session_core::error::Result<Option<AgentSessionId>> {
        Ok(None)
    }
}

/// Serves one canned bot: [`BotId::TEST_A`], an external agent bot owned by
/// [`OWNER`]. Every other id is unknown.
struct OneBotDirectory {
    facts: BotFacts,
    shares_channel_with: Vec<&'static str>,
    default_bot_resolutions: Arc<Mutex<Vec<(harness_id::HarnessId, String)>>>,
    default_bot_forbidden: bool,
}

impl OneBotDirectory {
    fn external_agent() -> Self {
        Self {
            shares_channel_with: Vec::new(),
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: true,
                is_managed: false,
                is_system: false,
                owner_user_id: Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()),
                owner_team_id: None,
                harness_id: Some(harness_id::HarnessId::TEST_A),
                on_team_agent_computer: false,
                managed_profile: None,
                selected_channels: false,
            },
        }
    }

    /// A saved agent bound to the owner's paired macrod runtime.
    fn macrod_agent() -> Self {
        Self {
            shares_channel_with: Vec::new(),
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: true,
                is_managed: false,
                is_system: false,
                owner_user_id: Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()),
                owner_team_id: None,
                harness_id: Some(harness_id::HarnessId::TEST_A),
                on_team_agent_computer: false,
                managed_profile: Some(agent_session_core::ports::ManagedAgentProfile {
                    model: "persona-model".to_owned(),
                    harness: "macrod".to_owned(),
                    instructions: "persona instructions".to_owned(),
                    mcp_servers: Default::default(),
                }),
                selected_channels: false,
            },
        }
    }

    fn managed_agent() -> Self {
        Self {
            shares_channel_with: Vec::new(),
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: true,
                is_managed: true,
                is_system: false,
                owner_user_id: Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()),
                owner_team_id: None,
                harness_id: None,
                on_team_agent_computer: false,
                managed_profile: Some(agent_session_core::ports::ManagedAgentProfile {
                    model: "persona-model".to_owned(),
                    harness: "in-memory".to_owned(),
                    instructions: "persona instructions".to_owned(),
                    mcp_servers: Default::default(),
                }),
                selected_channels: false,
            },
        }
    }

    fn managed_selected_channel_agent() -> Self {
        Self {
            shares_channel_with: vec![STRANGER],
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: true,
                is_managed: true,
                is_system: false,
                owner_user_id: Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()),
                owner_team_id: None,
                harness_id: None,
                on_team_agent_computer: false,
                managed_profile: Some(agent_session_core::ports::ManagedAgentProfile {
                    model: "persona-model".to_owned(),
                    harness: "in-memory".to_owned(),
                    instructions: "persona instructions".to_owned(),
                    mcp_servers: Default::default(),
                }),
                selected_channels: true,
            },
        }
    }

    fn plain_bot() -> Self {
        Self {
            shares_channel_with: Vec::new(),
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: false,
                is_managed: false,
                is_system: false,
                owner_user_id: Some(MacroUserIdStr::try_from(OWNER.to_owned()).unwrap()),
                owner_team_id: None,
                harness_id: None,
                on_team_agent_computer: false,
                managed_profile: None,
                selected_channels: false,
            },
        }
    }

    /// A fixed first-party coder such as the Cursor bot: managed, owned by
    /// nobody, and with no persisted profile of its own.
    fn system_coder() -> Self {
        Self {
            shares_channel_with: Vec::new(),
            default_bot_resolutions: Arc::new(Mutex::new(Vec::new())),
            default_bot_forbidden: false,
            facts: BotFacts {
                has_agent: true,
                is_managed: true,
                is_system: true,
                owner_user_id: None,
                owner_team_id: None,
                harness_id: None,
                on_team_agent_computer: false,
                managed_profile: None,
                selected_channels: false,
            },
        }
    }
}

impl BotDirectory for OneBotDirectory {
    async fn bot_facts(&self, bot: BotId) -> agent_session_core::error::Result<Option<BotFacts>> {
        Ok((bot == BotId::TEST_A).then(|| self.facts.clone()))
    }

    async fn user_has_team(
        &self,
        _user: MacroUserIdStr<'static>,
        _team_id: Uuid,
    ) -> agent_session_core::error::Result<bool> {
        Ok(false)
    }

    async fn user_shares_channel_with_bot(
        &self,
        user: MacroUserIdStr<'static>,
        _bot_id: BotId,
    ) -> agent_session_core::error::Result<bool> {
        Ok(self.shares_channel_with.contains(&user.as_ref()))
    }

    async fn resolve_or_create_harness_default_bot(
        &self,
        harness: harness_id::HarnessId,
        owner: MacroUserIdStr<'static>,
    ) -> agent_session_core::error::Result<BotId> {
        self.default_bot_resolutions
            .lock()
            .unwrap()
            .push((harness, owner.as_ref().to_owned()));
        if self.default_bot_forbidden {
            return Err(AgentSessionError::Forbidden);
        }
        Ok(BotId::TEST_A)
    }
}

/// What a requester says when no runtime creates the session.
const RUNTIME_UNAVAILABLE_REASON: &str =
    "this agent's machine did not open the session; make sure macrod is running and up to date";

/// Stands in for the bot's runtime: records what was asked and answers with
/// a session under the requested id, as macrod would have created it.
#[derive(Default)]
struct RecordingRequester {
    requested: Mutex<Vec<RequestedExternalSession>>,
    /// No runtime answers, as when the operator's macrod is not running.
    unavailable: bool,
    /// The id already names someone else's session.
    foreign: bool,
}

impl RecordingRequester {
    /// A requester whose runtime never creates the session.
    fn unavailable() -> Self {
        Self {
            requested: Mutex::default(),
            unavailable: true,
            foreign: false,
        }
    }
}

impl ExternalSessionRequester for RecordingRequester {
    async fn request(
        &self,
        request: RequestedExternalSession,
    ) -> agent_session_core::error::Result<AgentSession> {
        if self.unavailable {
            self.requested.lock().unwrap().push(request);
            return Err(
                agent_session_core::error::AgentSessionError::RuntimeUnavailable(
                    RUNTIME_UNAVAILABLE_REASON,
                ),
            );
        }
        let session = AgentSession {
            origin: Default::default(),
            repo_branch: None,
            pull_request_url: None,
            task_id: None,
            id: request.session_id,
            name: agent_session_core::model::DEFAULT_AGENT_SESSION_NAME.to_owned(),
            archived: None,
            owner_id: if self.foreign {
                Owner::User(MacroUserIdStr::try_from(STRANGER.to_owned()).unwrap())
            } else {
                Owner::User(request.owner.clone())
            },
            thread_id: None,
            thread_parent: None,
            originating_message_id: None,
            bot_id: request.bot_id,
            model: request
                .model
                .clone()
                .unwrap_or_else(|| "persona-model".to_owned()),
            harness: "macrod".to_owned(),
            repo_url: None,
            workspace: "/home/operator/code".to_owned(),
            sandbox_size: agent_session_core::model::SandboxSize::Default,
            instructions: None,
            mcp_servers: Default::default(),
            acp_session_id: None,
            external: None,
            status: SessionStatus::NoMessages,
            runtime_credential_stale: false,
            parent_session_id: None,
            created_at: Utc::now(),
            modified_at: Utc::now(),
            source: agent_session_core::model::SessionSource::User,
            visibility: agent_session_core::model::SessionVisibility::Listed,
        };
        self.requested.lock().unwrap().push(request);
        Ok(session)
    }
}

fn router_for(opener: Arc<RecordingOpener>, bots: OneBotDirectory) -> Router {
    router_with_requests(opener, bots, Arc::new(RecordingRequester::default()))
}

fn router_with_requests(
    opener: Arc<RecordingOpener>,
    bots: OneBotDirectory,
    requests: Arc<RecordingRequester>,
) -> Router {
    router_with_gate(opener, bots, requests, NonUserOwners::Disabled)
}

/// Stands in for the harness's control path: records each first prompt
/// delivered to a session an operator's runtime opened.
#[derive(Default)]
struct RecordingControls {
    events: Mutex<Vec<(AgentSessionId, ControlEvent)>>,
    /// The runtime refuses the prompt, as when the prompter lost access.
    refuse: bool,
}

impl AgentSessionNotificationRecipient for RecordingControls {
    async fn control_event(
        &self,
        id: AgentSessionId,
        event: ControlEvent,
    ) -> agent_session_core::error::Result<agent_session_core::ports::AcceptedControl> {
        let action_id = event
            .action_id
            .expect("the handler names the first prompt's id");
        self.events.lock().unwrap().push((id, event));
        if self.refuse {
            return Err(AgentSessionError::NoRuntimeAccess("no access".to_owned()));
        }
        Ok(agent_session_core::ports::AcceptedControl {
            action_id,
            disposition: agent_session_core::ports::ControlDisposition::Sent,
        })
    }
    async fn queued_controls(
        &self,
        _: AgentSessionId,
    ) -> agent_session_core::error::Result<Vec<agent_session_core::ports::QueuedControl>> {
        unreachable!()
    }
    async fn edit_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: String,
        _: Option<MacroUserIdStr<'static>>,
        _: agent_session_core::model::PrompterKind,
    ) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn remove_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn steer_queued_control(
        &self,
        _: AgentSessionId,
        _: AgentActionId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn set_sandbox_size(
        &self,
        _: AgentSessionId,
        _: agent_session_core::model::SandboxSize,
    ) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn session_harness(
        &self,
        _: AgentSessionId,
    ) -> agent_session_core::error::Result<Option<harness_id::HarnessId>> {
        unreachable!()
    }
    async fn delete_user_sessions(
        &self,
        _: MacroUserIdStr<'static>,
    ) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn session_deleted(&self, _: AgentSessionId) -> agent_session_core::error::Result<()> {
        unreachable!()
    }
    async fn purge_owned_session(
        &self,
        _: AgentSessionId,
        _: &Owner,
    ) -> agent_session_core::error::Result<shared_entity_registry::OwnedPurgeOutcome> {
        unreachable!()
    }
}

fn router_with_gate(
    opener: Arc<RecordingOpener>,
    bots: OneBotDirectory,
    requests: Arc<RecordingRequester>,
    non_user_owners: NonUserOwners,
) -> Router {
    router_with_controls(
        opener,
        bots,
        requests,
        Arc::new(RecordingControls::default()),
        non_user_owners,
    )
}

fn router_with_controls(
    opener: Arc<RecordingOpener>,
    bots: OneBotDirectory,
    requests: Arc<RecordingRequester>,
    controls: Arc<RecordingControls>,
    non_user_owners: NonUserOwners,
) -> Router {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".to_string(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )
    .with_harness_authorizer(SelfHarnessAuthorizer);
    agent_session_create_router(CreateSessionState::new(
        opener,
        Arc::new(bots),
        requests,
        controls,
        MacroAuthorizationState::new(Arc::new(service)),
        non_user_owners,
    ))
}

fn router(opener: Arc<RecordingOpener>) -> Router {
    router_for(opener, OneBotDirectory::external_agent())
}

fn body(bot_id: Option<Uuid>, workspace: &str, owner: Option<&str>) -> String {
    serde_json::json!({
        "botId": bot_id,
        "workspace": workspace,
        "owner": owner,
        "thread": {
            "parent": {"type": "channel", "id": "00000000-0000-0000-0000-000000000001"},
            "messageId": "00000000-0000-0000-0000-000000000002",
            "content": "fix the flaky test",
        },
    })
    .to_string()
}

fn as_bot(request_body: String) -> Request<Body> {
    as_bot_for("user", None, request_body)
}

fn as_bot_for(scope: &str, acting_user: Option<&str>, request_body: String) -> Request<Body> {
    let mut builder = Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .header(BOT_TOKEN_HEADER, BOT_TOKEN)
        .header(BOT_SCOPE_HEADER, scope);
    if let Some(acting_user) = acting_user {
        builder = builder.header(BOT_FOR_MACRO_USER_ID_HEADER, acting_user);
    }
    builder.body(Body::from(request_body)).unwrap()
}

fn as_harness(request_body: String) -> Request<Body> {
    Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .header(HARNESS_TOKEN_HEADER, HARNESS_TOKEN)
        .body(Body::from(request_body))
        .unwrap()
}

/// A harness request that forwards a verified acting-user claim, the way the
/// daemon does for the user who mentioned the agent.
fn as_harness_for(user: &str, request_body: String) -> Request<Body> {
    Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .header(HARNESS_TOKEN_HEADER, HARNESS_TOKEN)
        .header(HARNESS_FOR_MACRO_USER_ID_HEADER, user)
        .body(Body::from(request_body))
        .unwrap()
}

fn as_user(user: &str, request_body: String) -> Request<Body> {
    Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {user}"))
        .body(Body::from(request_body))
        .unwrap()
}

#[tokio::test]
async fn a_bot_opens_an_external_session_for_itself() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(None, "/home/wolf/code", Some(OWNER)));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(payload["session"]["workspace"], "/home/wolf/code");

    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].bot_id, BotId::TEST_A);
    assert_eq!(opened[0].workspace, "/home/wolf/code");
    // A top-level mention roots its own thread.
    let thread = opened[0].thread.as_ref().expect("thread linkage was given");
    assert_eq!(thread.thread_id, thread.message_id);
    assert_eq!(thread.content, "fix the flaky test");
}

#[tokio::test]
async fn a_session_may_have_no_thread_at_all() {
    let opener = Arc::new(RecordingOpener::default());
    let request =
        as_bot(serde_json::json!({ "workspace": "/srv/agent", "owner": OWNER }).to_string());

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(opener.opened.lock().unwrap()[0].thread.is_none());
}

#[tokio::test]
async fn the_owner_opens_a_session_for_their_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        body(Some(BotId::TEST_A.as_uuid()), "/srv/agent", None),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    // The caller owns their own session; no claimed owner needed.
    let opened = opener.opened.lock().unwrap();
    assert!(matches!(&opened[0].owner, Owner::User(user) if user.as_ref() == OWNER));
}

#[tokio::test]
async fn an_external_session_receives_the_saved_agent_profile() {
    let opener = Arc::new(RecordingOpener::default());
    let mut bots = OneBotDirectory::external_agent();
    bots.facts.managed_profile = Some(agent_session_core::ports::ManagedAgentProfile {
        model: "gpt-5.6-luna".into(),
        harness: harness_id::MACROD_HARNESS_SLUG.into(),
        instructions: String::new(),
        mcp_servers: agent_session_core::model::AgentMcpServers::OwnerConnections,
    });
    let request = as_harness_for(
        OWNER,
        body(Some(BotId::TEST_A.as_uuid()), "/srv/agent", None),
    );
    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    let profile = opened[0]
        .profile
        .as_ref()
        .expect("saved profile is forwarded");
    assert_eq!(profile.model, "gpt-5.6-luna");
    assert_eq!(profile.harness, harness_id::MACROD_HARNESS_SLUG);
}

#[tokio::test]
async fn a_stranger_may_not_open_sessions_for_someone_elses_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        STRANGER,
        body(Some(BotId::TEST_A.as_uuid()), "/srv/agent", None),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bot_may_not_name_another_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(
        Some(BotId::TEST_B.as_uuid()),
        "/srv/agent",
        Some(OWNER),
    ));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_harness_session_is_owned_by_its_verified_acting_user() {
    let opener = Arc::new(RecordingOpener::default());
    // The daemon forwards the mention sender as a verified acting-user claim;
    // that user - not the token's default owner - owns the session.
    let request = as_harness_for(
        STRANGER,
        body(Some(BotId::TEST_A.as_uuid()), "/srv/agent", None),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened[0].bot_id, BotId::TEST_A);
    assert!(matches!(&opened[0].owner, Owner::User(user) if user.as_ref() == STRANGER));
}

#[tokio::test]
async fn a_harness_may_not_own_a_session_by_an_unverified_body_claim() {
    let opener = Arc::new(RecordingOpener::default());
    // No forwarded claim, so the harness acts as its verified default owner.
    // The body's `owner` is a claim the harness cannot verify and must be
    // ignored - otherwise a daemon could plant sessions in any account.
    let request = as_harness(body(
        Some(BotId::TEST_A.as_uuid()),
        "/srv/agent",
        Some(STRANGER),
    ));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened[0].bot_id, BotId::TEST_A);
    assert!(matches!(&opened[0].owner, Owner::User(user) if user.as_ref() == OWNER));
}

#[tokio::test]
async fn a_harness_may_not_open_sessions_for_an_unbound_agent() {
    // The one bot the directory serves is bound to a different harness.
    let opener = Arc::new(RecordingOpener::default());
    let mut bots = OneBotDirectory::external_agent();
    bots.facts.harness_id = Some(harness_id::HarnessId::TEST_B);
    let request = as_harness(body(
        Some(BotId::TEST_A.as_uuid()),
        "/srv/agent",
        Some(OWNER),
    ));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn no_session_opens_on_an_agent_teammates_computer() {
    let opener = Arc::new(RecordingOpener::default());
    let mut bots = OneBotDirectory::external_agent();
    bots.facts.on_team_agent_computer = true;
    let request = as_harness(body(
        Some(BotId::TEST_A.as_uuid()),
        "/srv/agent",
        Some(OWNER),
    ));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_harness_caller_omitting_bot_id_resolves_its_default_personal_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let bots = OneBotDirectory::external_agent();
    let resolutions = Arc::clone(&bots.default_bot_resolutions);
    let request = as_harness(body(None, "/srv/agent", Some(OWNER)));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        *resolutions.lock().unwrap(),
        vec![(harness_id::HarnessId::TEST_A, OWNER.to_owned())]
    );
    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].bot_id, BotId::TEST_A);
}

#[tokio::test]
async fn a_harness_passing_an_unbound_bot_id_does_not_auto_provision() {
    let opener = Arc::new(RecordingOpener::default());
    let mut bots = OneBotDirectory::external_agent();
    bots.facts.harness_id = Some(harness_id::HarnessId::TEST_B);
    let resolutions = Arc::clone(&bots.default_bot_resolutions);
    let request = as_harness(body(
        Some(BotId::TEST_A.as_uuid()),
        "/srv/agent",
        Some(OWNER),
    ));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(resolutions.lock().unwrap().is_empty());
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invalid_workspace_or_thread_rejects_before_resolving_harness_default_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let bots = OneBotDirectory::external_agent();
    let resolutions = Arc::clone(&bots.default_bot_resolutions);
    let request = as_harness(body(None, "relative/path", Some(OWNER)));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        resolutions.lock().unwrap().is_empty(),
        "invalid workspace must never trigger default bot provisioning"
    );
    assert!(opener.opened.lock().unwrap().is_empty());

    let bots = OneBotDirectory::external_agent();
    let resolutions = Arc::clone(&bots.default_bot_resolutions);
    let invalid_thread = serde_json::json!({
        "workspace": "/srv/agent",
        "owner": OWNER,
        "thread": {
            "messageId": Uuid::new_v4(),
            "content": "hello"
        }
    })
    .to_string();
    let response = router_for(opener.clone(), bots)
        .oneshot(as_harness(invalid_thread))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        resolutions.lock().unwrap().is_empty(),
        "invalid thread must never trigger default bot provisioning"
    );
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn forbidden_harness_default_bot_returns_harness_error_not_repository_error() {
    let opener = Arc::new(RecordingOpener::default());
    let mut bots = OneBotDirectory::external_agent();
    bots.default_bot_forbidden = true;
    let request = as_harness(body(None, "/srv/agent", Some(OWNER)));

    let response = router_for(opener.clone(), bots)
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        bytes.as_ref(),
        b"this harness is not authorized to open sessions"
    );
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_user_caller_must_name_a_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(OWNER, body(None, "/srv/agent", None));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bot_caller_must_claim_an_owner() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(None, "/srv/agent", None));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bot_acting_for_a_verified_user_owns_the_session_for_that_user() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot_for(
        "user",
        Some(STRANGER),
        body(None, "/srv/agent", Some(OWNER)),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    assert!(matches!(&opened[0].owner, Owner::User(user) if user.as_ref() == STRANGER));
}

#[tokio::test]
async fn a_team_bot_may_still_claim_a_user_owner() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot_for("team", None, body(None, "/srv/agent", Some(OWNER)));

    let response = router_with_gate(
        opener.clone(),
        OneBotDirectory::external_agent(),
        Arc::new(RecordingRequester::default()),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    assert!(matches!(&opened[0].owner, Owner::User(user) if user.as_ref() == OWNER));
}

#[tokio::test]
async fn a_team_bot_without_a_claim_needs_an_owner_while_the_gate_is_off() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot_for("team", None, body(None, "/srv/agent", None));

    let response = router_with_gate(
        opener.clone(),
        OneBotDirectory::external_agent(),
        Arc::new(RecordingRequester::default()),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), b"owner is required for bot callers");
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_team_bot_without_a_claim_resolves_to_a_bot_owner_when_the_gate_is_on() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot_for("team", None, body(None, "/srv/agent", None));

    let response = router_with_gate(
        opener.clone(),
        OneBotDirectory::external_agent(),
        Arc::new(RecordingRequester::default()),
        NonUserOwners::Enabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        bytes.as_ref(),
        b"a session cannot be owned by a bot; sessions run as a user"
    );
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_team_bot_selecting_a_persona_is_refused_as_a_bot_owner() {
    let opener = Arc::new(RecordingOpener::default());
    let requests = Arc::new(RecordingRequester::default());
    let request = as_bot_for(
        "team",
        None,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_with_gate(
        opener.clone(),
        OneBotDirectory::managed_agent(),
        requests.clone(),
        NonUserOwners::Enabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        bytes.as_ref(),
        b"a session cannot be owned by a bot; sessions run as a user"
    );
    assert!(opener.opened.lock().unwrap().is_empty());
    assert!(opener.managed.lock().unwrap().is_empty());
    assert!(requests.requested.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bot_owner_is_refused_with_an_explicit_message() {
    let response =
        CreateSessionApiError::Domain(AgentSessionError::OwnerNotUser(model_owner::OwnerType::Bot))
            .into_response();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        bytes.as_ref(),
        b"a session cannot be owned by a bot; sessions run as a user"
    );
}

#[tokio::test]
async fn a_taken_id_says_the_id_is_taken() {
    let response =
        CreateSessionApiError::Domain(AgentSessionError::SessionIdTaken(AgentSessionId::TEST_A))
            .into_response();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), b"this id is already taken");
}

#[tokio::test]
async fn an_unknown_owner_is_a_422() {
    let response = CreateSessionApiError::Domain(AgentSessionError::UnknownOwner).into_response();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(bytes.as_ref(), b"owner is not a known user");
}

#[tokio::test]
async fn a_relative_workspace_is_rejected() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(None, "code/agent", Some(OWNER)));

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_managed_bots_sessions_are_not_openable_here() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(None, "/srv/agent", Some(OWNER)));

    let response = router_for(opener.clone(), OneBotDirectory::managed_agent())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bot_without_an_agent_is_rejected() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_bot(body(None, "/srv/agent", Some(OWNER)));

    let response = router_for(opener.clone(), OneBotDirectory::plain_bot())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unauthenticated_request_is_rejected() {
    let opener = Arc::new(RecordingOpener::default());
    let request = Request::post("/")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body(None, "/srv/agent", Some(OWNER))))
        .unwrap();

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_bot_is_a_404() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        body(Some(BotId::TEST_B.as_uuid()), "/srv/agent", None),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_session_whose_runtime_is_gone_is_a_409() {
    let error =
        AgentSessionApiError::Domain(AgentSessionError::Disconnected(AgentSessionId::new()));

    let response = error.into_response();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        body.as_ref(),
        b"the agent's runtime is not connected to this session"
    );
}

#[test]
fn other_domain_failures_stay_500() {
    let error = AgentSessionApiError::Domain(AgentSessionError::UnknownOwner);

    let response = error.into_response();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

/// Instructions on a managed open reach the opener verbatim.
#[tokio::test]
async fn a_managed_open_carries_its_instructions() {
    const INSTRUCTIONS: &str = "Answer in one sentence.";

    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({ "prompt": "fix it", "instructions": INSTRUCTIONS }).to_string(),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    assert_eq!(
        managed
            .iter()
            .map(|open| open.instructions.as_deref())
            .collect::<Vec<_>>(),
        vec![Some(INSTRUCTIONS)]
    );
}

/// The first prompt keeps the id the caller already shows it under and the
/// files attached to it, so creating and prompting take one round trip.
#[tokio::test]
async fn a_managed_open_carries_its_first_prompts_id_and_attachments() {
    let action_id = AgentActionId::mint();
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({
            "prompt": "summarize this",
            "promptActionId": action_id,
            "promptAttachments": [{ "uri": "macro://sfs/report.pdf", "name": "report.pdf" }],
        })
        .to_string(),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let [open] = managed.as_slice() else {
        panic!("expected one managed open, got {managed:?}");
    };
    let prompt = open.prompt.as_ref().expect("the first prompt is carried");
    assert_eq!(prompt.action_id, Some(action_id));
    assert_eq!(prompt.prompt, "summarize this");
    assert_eq!(
        prompt
            .attachments
            .iter()
            .map(|attachment| attachment.name.as_str())
            .collect::<Vec<_>>(),
        vec!["report.pdf"]
    );
}

/// A prompt's id, files or tab mean nothing without the prompt, and dropping
/// them would leave the caller showing a prompt nobody sent.
#[tokio::test]
async fn a_first_prompts_details_without_a_prompt_are_refused() {
    for details in [
        serde_json::json!({ "promptActionId": AgentActionId::mint() }),
        serde_json::json!({ "promptClientId": Uuid::from_u128(0xc1) }),
    ] {
        let opener = Arc::new(RecordingOpener::default());
        let request = as_user(OWNER, details.to_string());

        let response = router(opener.clone()).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(opener.managed.lock().unwrap().is_empty());
    }
}

/// A first prompt typed in a tab names it on the create, as a control prompt
/// does, so what the first turn opens reaches that tab.
#[tokio::test]
async fn a_person_names_the_tab_they_typed_the_first_prompt_in() {
    let tab = Uuid::from_u128(0xc1);
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({ "prompt": "open the plan", "promptClientId": tab }).to_string(),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let [open] = managed.as_slice() else {
        panic!("expected one managed open, got {managed:?}");
    };
    let prompt = open.prompt.as_ref().expect("the first prompt is carried");
    assert_eq!(
        prompt.client,
        Some(agent_session_core::model::UiClientId::from_uuid(tab))
    );
}

/// A bot or a harness forwarding a prompt for a person has no tab of its own,
/// so naming one on the create is refused, as it is on the control endpoint.
#[tokio::test]
async fn a_runtime_cannot_name_a_tab_on_the_create() {
    let body = serde_json::json!({
        "prompt": "open the plan",
        "promptClientId": Uuid::from_u128(0xc1),
    })
    .to_string();

    for request in [
        as_bot_for("user", Some(OWNER), body.clone()),
        as_harness_for(OWNER, body.clone()),
    ] {
        let opener = Arc::new(RecordingOpener::default());

        let response = router(opener.clone()).oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(body, PROMPT_CLIENT_FROM_RUNTIME_MESSAGE.as_bytes());
        assert!(opener.managed.lock().unwrap().is_empty());
    }
}

/// An agent's program using a person's credential still creates the session
/// as that person, but the tab it names is not kept.
#[tokio::test]
async fn a_program_using_a_persons_credential_has_its_tab_dropped_on_the_create() {
    let opener = Arc::new(RecordingOpener::default());
    let mut request = as_user(
        OWNER,
        serde_json::json!({
            "prompt": "open the plan",
            "promptClientId": Uuid::from_u128(0xc1),
        })
        .to_string(),
    );
    request.headers_mut().insert(
        macro_authorization_inbound::CODE_EXECUTION_HEADER,
        axum::http::HeaderValue::from_static("1"),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let [open] = managed.as_slice() else {
        panic!("expected one managed open, got {managed:?}");
    };
    let prompt = open.prompt.as_ref().expect("the first prompt is carried");
    assert_eq!(prompt.prompt, "open the plan");
    assert_eq!(prompt.client, None);
}

#[tokio::test]
async fn an_owner_can_select_a_managed_persona() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({
            "botId": BotId::TEST_A.as_uuid(),
            "prompt": "fix it"
        })
        .to_string(),
    );

    let response = router_for(opener.clone(), OneBotDirectory::managed_agent())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let selected = managed[0].profile.as_ref().expect("selected persona");
    assert_eq!(selected.bot_id, BotId::TEST_A);
    let profile = selected.profile.as_ref().expect("persisted profile");
    assert_eq!(profile.model, "persona-model");
    assert_eq!(profile.instructions, "persona instructions");
}

/// The deployment's own coders are everybody's: a user who could mention the
/// Cursor bot in a channel can pick it here too. Having no persisted profile,
/// it is passed through for the harness to stamp with its per-bot defaults.
#[tokio::test]
async fn anyone_can_select_a_managed_system_bot() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        STRANGER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid(), "prompt": "fix it" }).to_string(),
    );

    let response = router_for(opener.clone(), OneBotDirectory::system_coder())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let selected = managed[0].profile.as_ref().expect("selected persona");
    assert_eq!(selected.bot_id, BotId::TEST_A);
    assert!(selected.profile.is_none());
}

/// The composer sends the managed shape for every persona it lists, and
/// mints the id it has already opened a surface on. A bot whose runtime its
/// operator runs is not opened here: the request is handed to that runtime
/// under that id, and the session it creates is what the caller gets back.
/// No prompt travels with it - the caller sends its own through the session
/// once this answers.
#[tokio::test]
async fn an_owner_starts_their_macrod_agent_from_the_composer() {
    let opener = Arc::new(RecordingOpener::default());
    let requests = Arc::new(RecordingRequester::default());
    let minted = macro_uuid::generate_uuid_v7();
    let request = as_user(
        OWNER,
        serde_json::json!({
            "id": minted,
            "botId": BotId::TEST_A.as_uuid(),
            "model": "claude-opus-5",
            "repoUrl": "https://github.com/org/project",
            "repoBranch": "main",
        })
        .to_string(),
    );

    let response = router_with_requests(
        opener.clone(),
        OneBotDirectory::macrod_agent(),
        requests.clone(),
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(opener.managed.lock().unwrap().is_empty());
    assert!(opener.opened.lock().unwrap().is_empty());
    {
        let requested = requests.requested.lock().unwrap();
        assert_eq!(requested.len(), 1);
        assert_eq!(requested[0].bot_id, BotId::TEST_A);
        assert_eq!(
            requested[0].repo_url.as_deref(),
            Some("https://github.com/org/project")
        );
        assert_eq!(requested[0].owner.as_ref(), OWNER);
        assert_eq!(requested[0].session_id.as_uuid(), minted);
        assert_eq!(requested[0].model.as_deref(), Some("claude-opus-5"));
    }

    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(payload["session"]["id"], minted.to_string());
    assert_eq!(payload["session"]["model"], "claude-opus-5");
}

/// A program starting its operator-run agent with a prompt, as
/// `macro.agentSessions.createManaged` does: the runtime opens the session,
/// then the prompt goes to it through the session's control path, as the
/// owner's, under the id the caller named.
#[tokio::test]
async fn a_macrod_agent_gets_the_first_prompt_once_its_runtime_opens_the_session() {
    let requests = Arc::new(RecordingRequester::default());
    let controls = Arc::new(RecordingControls::default());
    let minted = macro_uuid::generate_uuid_v7();
    let action = AgentActionId::mint();
    let request = as_user(
        OWNER,
        serde_json::json!({
            "id": minted,
            "botId": BotId::TEST_A.as_uuid(),
            "prompt": "fix it",
            "promptActionId": action,
        })
        .to_string(),
    );

    let response = router_with_controls(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        requests.clone(),
        controls.clone(),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(requests.requested.lock().unwrap().len(), 1);
    let events = controls.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    let (session_id, event) = &events[0];
    assert_eq!(session_id.as_uuid(), minted);
    assert_eq!(event.action, AgentAction::prompt("fix it"));
    assert_eq!(event.action_id, Some(action));
    assert_eq!(
        event.actor.as_ref().map(|actor| actor.as_ref()),
        Some(OWNER)
    );
    assert!(event.context.is_none());
    assert!(event.client.is_none());
}

/// Without a prompt nothing is sent: the composer delivers its own through
/// the control endpoint once the create answers.
#[tokio::test]
async fn a_macrod_agent_opened_without_a_prompt_is_not_prompted() {
    let controls = Arc::new(RecordingControls::default());
    let request = as_user(
        OWNER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_with_controls(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        Arc::new(RecordingRequester::default()),
        controls.clone(),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(controls.events.lock().unwrap().is_empty());
}

/// A prompt the runtime refuses fails the create the way a control prompt
/// would, so the caller learns it never ran.
#[tokio::test]
async fn a_refused_first_prompt_fails_the_create() {
    let controls = Arc::new(RecordingControls {
        events: Mutex::default(),
        refuse: true,
    });
    let request = as_user(
        OWNER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid(), "prompt": "fix it" }).to_string(),
    );

    let response = router_with_controls(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        Arc::new(RecordingRequester::default()),
        controls.clone(),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(controls.events.lock().unwrap().len(), 1);
}

/// The id is the caller's to name, so it may already be another person's
/// session. The prompt must never reach it.
#[tokio::test]
async fn a_first_prompt_never_reaches_someone_elses_session() {
    let controls = Arc::new(RecordingControls::default());
    let request = as_user(
        OWNER,
        serde_json::json!({
            "id": macro_uuid::generate_uuid_v7(),
            "botId": BotId::TEST_A.as_uuid(),
            "prompt": "fix it",
        })
        .to_string(),
    );

    let response = router_with_controls(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        Arc::new(RecordingRequester {
            requested: Mutex::default(),
            unavailable: false,
            foreign: true,
        }),
        controls.clone(),
        NonUserOwners::Disabled,
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(controls.events.lock().unwrap().is_empty());
}

/// A runtime that never creates the session is a conflict the operator can
/// act on, not a server fault: the message says what to fix.
#[tokio::test]
async fn a_macrod_agent_whose_runtime_never_answers_is_a_conflict() {
    let requests = Arc::new(RecordingRequester::unavailable());
    let request = as_user(
        OWNER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_with_requests(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        requests.clone(),
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(requests.requested.lock().unwrap().len(), 1);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8(bytes.to_vec()).unwrap(),
        RUNTIME_UNAVAILABLE_REASON
    );
}

#[tokio::test]
async fn a_stranger_cannot_start_someone_elses_macrod_agent() {
    let requests = Arc::new(RecordingRequester::default());
    let request = as_user(
        STRANGER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_with_requests(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        requests.clone(),
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(requests.requested.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_managed_persona_is_a_404() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({ "botId": BotId::TEST_B.as_uuid(), "prompt": "fix it" }).to_string(),
    );

    let response = router_for(opener.clone(), OneBotDirectory::managed_agent())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(opener.managed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_stranger_cannot_select_someone_elses_managed_persona() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        STRANGER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_for(opener.clone(), OneBotDirectory::managed_agent())
        .oneshot(request)
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(opener.managed.lock().unwrap().is_empty());
}

/// A selected-channel persona is mentionable in the channels it is installed
/// in. A co-member who could `@` it there can start a managed session as it
/// from the composer too.
#[tokio::test]
async fn a_channel_co_member_can_select_a_shared_managed_persona() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        STRANGER,
        serde_json::json!({ "botId": BotId::TEST_A.as_uuid() }).to_string(),
    );

    let response = router_for(
        opener.clone(),
        OneBotDirectory::managed_selected_channel_agent(),
    )
    .oneshot(request)
    .await
    .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    let selected = managed[0].profile.as_ref().expect("selected persona");
    assert_eq!(selected.bot_id, BotId::TEST_A);
}

/// Whitespace-only instructions are absence stated clumsily, and are
/// normalized away rather than stored as a section a runtime would splice in
/// empty.
#[tokio::test]
async fn blank_instructions_are_normalized_to_none() {
    let opener = Arc::new(RecordingOpener::default());
    let request = as_user(
        OWNER,
        serde_json::json!({ "prompt": "fix it", "instructions": "   \n  " }).to_string(),
    );

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(opener.managed.lock().unwrap()[0].instructions, None);
}

/// An external open records instructions too. Nothing on that side reads them
/// yet, but the row is the durable statement of what the session was opened
/// with, so dropping them here would lose the fact rather than defer it.
#[tokio::test]
async fn an_external_open_carries_its_instructions() {
    const INSTRUCTIONS: &str = "Never force-push.";

    let opener = Arc::new(RecordingOpener::default());
    let mut request_body: serde_json::Value =
        serde_json::from_str(&body(None, "/home/wolf/code", Some(OWNER))).unwrap();
    request_body["instructions"] = serde_json::json!(INSTRUCTIONS);
    let request = as_bot(request_body.to_string());

    let response = router(opener.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(
        opener.opened.lock().unwrap()[0].instructions.as_deref(),
        Some(INSTRUCTIONS)
    );
}

mod agent_defaults;
mod coding_preferences;
mod log_credentials;
mod owned_purge;
mod read;
mod subagents;
mod task;
mod updates;
mod user_cleanup;
mod workspace;

/// The client speculates under an id it mints and sends it alongside the
/// action's own flattened fields, which are tagged under `type`.
#[test]
fn a_control_request_carries_the_callers_action_id() {
    let action_id = AgentActionId::mint();
    let request: ControlRequest = serde_json::from_value(serde_json::json!({
        "type": "prompt",
        "prompt": "hello",
        "actionId": action_id,
    }))
    .expect("a control request with an action id parses");

    assert_eq!(request.action_id, Some(action_id));
    assert_eq!(request.action, AgentAction::prompt("hello"));
}

#[test]
fn a_control_request_without_an_action_id_names_none() {
    let request: ControlRequest = serde_json::from_value(serde_json::json!({
        "type": "compact",
    }))
    .expect("a control request without an action id parses");

    assert_eq!(request.action_id, None);
    assert_eq!(request.action, AgentAction::Compact);
}

/// A caller that names no id must not put `actionId: null` on the wire: the
/// field is absent, so an older reader sees exactly what it saw before.
#[test]
fn an_unnamed_control_request_omits_the_field() {
    let body = serde_json::to_value(ControlRequest {
        action_id: None,
        action: AgentAction::Stop,
        context: None,
        client_id: None,
    })
    .expect("a control request serializes");

    assert_eq!(body, serde_json::json!({ "type": "stop" }));
}

/// A client that speculates an action sends the id it speculated under. The
/// action's own fields are flattened in beside it, so this pins that the
/// named id survives that flatten rather than being swallowed by the enum.
#[test]
fn a_control_request_keeps_the_client_minted_action_id() {
    let body =
        r#"{"type":"prompt","prompt":"hi","actionId":"01a0acab-5eff-72d6-91ca-16997a26d13a"}"#;
    let request: ControlRequest = serde_json::from_str(body).expect("the body parses");
    assert_eq!(
        request.action_id.map(|id| id.to_string()).as_deref(),
        Some("01a0acab-5eff-72d6-91ca-16997a26d13a")
    );
}

#[tokio::test]
async fn managed_repository_and_branch_reach_the_domain() {
    let opener = Arc::new(RecordingOpener::default());
    let response = router_for(opener.clone(), OneBotDirectory::system_coder())
        .oneshot(as_user(
            OWNER,
            serde_json::json!({
                "botId": BotId::TEST_A.as_uuid(),
                "repoUrl": "https://github.com/macro-inc/macro",
                "repoBranch": "feature/home"
            })
            .to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let managed = opener.managed.lock().unwrap();
    assert_eq!(
        managed[0].repo_url.as_deref(),
        Some("https://github.com/macro-inc/macro")
    );
    assert_eq!(
        managed[0]
            .repo_branch
            .as_ref()
            .map(|branch| branch.as_str()),
        Some("feature/home")
    );
}

#[tokio::test]
async fn invalid_repository_branch_is_rejected_before_opening() {
    let opener = Arc::new(RecordingOpener::default());
    let response = router_for(opener.clone(), OneBotDirectory::system_coder())
        .oneshot(as_user(
            OWNER,
            serde_json::json!({
                "botId": BotId::TEST_A.as_uuid(),
                "repoUrl": "https://github.com/macro-inc/macro",
                "repoBranch": "../invalid"
            })
            .to_string(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.managed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn macrod_rejects_an_unsupported_base_before_dispatch() {
    let requests = Arc::new(RecordingRequester::default());
    let response = router_with_requests(
        Arc::new(RecordingOpener::default()),
        OneBotDirectory::macrod_agent(),
        requests.clone(),
    )
    .oneshot(as_user(
        OWNER,
        serde_json::json!({
            "botId": BotId::TEST_A.as_uuid(),
            "repoUrl": "https://github.com/org/project",
            "repoBranch": "feature/other"
        })
        .to_string(),
    ))
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(requests.requested.lock().unwrap().is_empty());
}

mod tool_actions;

#[tokio::test]
async fn internal_notifications_use_the_session_mount_once() {
    use crate::notifications::{NotificationRouterState, notification_router};
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        FakeJwtValidator,
        InternalAuthConfig {
            api_key: "test-internal-key".into(),
            default_user_id: None,
        },
        SelfBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )));
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://user:password@localhost/macrodb")
        .unwrap();
    let service = Arc::new(agent_session_core::notifications::NotificationService(
        Arc::new(agent_session_outbound::notifications::PgNotificationStore(
            pool,
        )),
    ));
    let app = Router::new().nest(
        "/agent-sessions",
        notification_router(NotificationRouterState {
            authorization,
            service,
        }),
    );
    let bearer = format!("Bearer {OWNER}");
    for (method, credential, expected) in [
        ("POST", None, StatusCode::UNAUTHORIZED),
        ("GET", None, StatusCode::UNAUTHORIZED),
        ("GET", Some(bearer.as_str()), StatusCode::FORBIDDEN),
    ] {
        let mut request = Request::builder()
            .method(method)
            .uri("/agent-sessions/internal/notifications");
        if let Some(credential) = credential {
            request = request.header("authorization", credential);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{method} {credential:?}");
    }
}

/// An agent's program using a person's credential is a `Program`, which may
/// not name an app tab; the app itself, on a session or a bearer token, is the
/// `User`.
#[test]
fn an_agents_program_is_not_a_user_principal() {
    use agent_session_core::control::ControlPrincipal;
    use {
        macro_authorization_core::models::CredentialOrigin,
        macro_authorization_inbound::CODE_EXECUTION_HEADER,
    };

    let user = |origin: CredentialOrigin, agent: bool| {
        UserBotOrHarnessAuthorization::User(MacroUserAuthentication {
            origin,
            agent_id: agent.then_some(BotId::TEST_A),
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: MacroUserIdStr::try_from_email("owner@example.com").unwrap(),
            user_context: model_user::UserContext {
                user_id: "macro|owner@example.com".to_owned(),
                fusion_user_id: "fusion-owner".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    };
    let plain = axum::http::HeaderMap::new();
    let mut program = axum::http::HeaderMap::new();
    program.insert(CODE_EXECUTION_HEADER, "1".parse().unwrap());

    for origin in [CredentialOrigin::Session, CredentialOrigin::MacroApiJwt] {
        assert!(matches!(
            control_principal(&user(origin, false), &plain),
            ControlPrincipal::User
        ));
    }
    for (caller, headers) in [
        (user(CredentialOrigin::Session, false), &program),
        (user(CredentialOrigin::MacroApiJwt, false), &program),
        (user(CredentialOrigin::MacroApiJwt, true), &plain),
    ] {
        assert!(matches!(
            control_principal(&caller, headers),
            ControlPrincipal::Program
        ));
    }
    // A routine code step running as its owner signs `routine_id` and no
    // `agent_id`; the token alone makes it a program.
    let UserBotOrHarnessAuthorization::User(owner) = user(CredentialOrigin::MacroApiJwt, false)
    else {
        unreachable!()
    };
    let routine_step = UserBotOrHarnessAuthorization::User(MacroUserAuthentication {
        routine_id: Some(macro_uuid::Uuid::from_u128(0x7001)),
        artifact_id: None,
        ..owner
    });
    assert!(matches!(
        control_principal(&routine_step, &plain),
        ControlPrincipal::Program
    ));
}

/// A create the owner's allowance refuses is an answer the caller gets (402),
/// not a fault: the create handler's span is left without error status. A
/// create the billing check could not decide (503) still marks it.
#[tokio::test]
async fn an_allowance_refusal_leaves_the_create_span_without_error_status() {
    use ai_billing_core::{AiAdmissionError, DenyReason};
    use opentelemetry::trace::{Status, TracerProvider as _};
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing_subscriber::layer::SubscriberExt as _;

    for (refusal, status, is_error) in [
        (
            AiAdmissionError::Denied(DenyReason::AllowanceExhausted),
            StatusCode::PAYMENT_REQUIRED,
            false,
        ),
        (
            AiAdmissionError::Unavailable,
            StatusCode::SERVICE_UNAVAILABLE,
            true,
        ),
    ] {
        let exporter = InMemorySpanExporter::default();
        let provider = SdkTracerProvider::builder()
            .with_simple_exporter(exporter.clone())
            .build();
        let layer = tracing_opentelemetry::layer().with_tracer(provider.tracer("test"));
        // The test runtime runs on this thread alone, so the handler runs
        // under this subscriber.
        let _guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
        tracing::callsite::rebuild_interest_cache();
        let opener = Arc::new(RecordingOpener {
            refusal: Some(refusal),
            ..RecordingOpener::default()
        });

        let response = router(opener)
            .oneshot(as_user(
                OWNER,
                serde_json::json!({ "prompt": "fix it" }).to_string(),
            ))
            .await
            .unwrap();

        assert_eq!(response.status(), status, "{refusal:?}");
        provider.force_flush().expect("flush");
        let spans = exporter.get_finished_spans().expect("finished spans");
        let span = spans
            .iter()
            .find(|span| span.name == "create_agent_session_handler")
            .expect("the create handler's span");
        assert_eq!(
            matches!(span.status, Status::Error { .. }),
            is_error,
            "{refusal:?}: {:?}",
            span.status
        );
    }
}

#[tokio::test]
async fn a_harness_adopts_an_external_session_with_acp_session_id_and_name() {
    let opener = Arc::new(RecordingOpener::default());
    let payload = serde_json::json!({
        "workspace": "/srv/agent",
        "acpSessionId": "  adopted:local-123  ",
        "name": "  Fix auth bug  ",
    })
    .to_string();

    let response = router(opener.clone())
        .oneshot(as_harness(payload))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let created: CreateAgentSessionResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        created.session.acp_session_id.as_deref(),
        Some("adopted:local-123")
    );
    assert_eq!(created.session.name, "Fix auth bug");

    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened.len(), 1);
    assert_eq!(
        opened[0].acp_session_id.as_ref().map(ToString::to_string),
        Some("adopted:local-123".to_owned())
    );
    assert_eq!(opened[0].name.as_deref(), Some("Fix auth bug"));
}

/// An adopted session runs as an agent bound to the machine adopting it, so
/// the machine access gate always has that machine's binding to check. One
/// whose agent is bound nowhere, or to another machine, is never adopted.
#[tokio::test]
async fn a_harness_adopts_only_as_an_agent_bound_to_itself() {
    for (named, binding) in [
        (None, None),
        (None, Some(harness_id::HarnessId::TEST_B)),
        (Some(BotId::TEST_A.as_uuid()), None),
        (
            Some(BotId::TEST_A.as_uuid()),
            Some(harness_id::HarnessId::TEST_B),
        ),
    ] {
        let opener = Arc::new(RecordingOpener::default());
        let mut bots = OneBotDirectory::external_agent();
        bots.facts.harness_id = binding;
        let payload = serde_json::json!({
            "botId": named,
            "workspace": "/srv/agent",
            "acpSessionId": "adopted:local-789",
        })
        .to_string();

        let response = router_for(opener.clone(), bots)
            .oneshot(as_harness(payload))
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            StatusCode::FORBIDDEN,
            "named {named:?}, bound to {binding:?}"
        );
        assert!(opener.opened.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn blank_initial_name_on_adopt_is_ignored() {
    let opener = Arc::new(RecordingOpener::default());
    let payload = serde_json::json!({
        "workspace": "/srv/agent",
        "acpSessionId": "adopted:local-456",
        "name": "   ",
    })
    .to_string();

    let response = router(opener.clone())
        .oneshot(as_harness(payload))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let opened = opener.opened.lock().unwrap();
    assert_eq!(opened[0].name, None);
}

#[tokio::test]
async fn user_and_bot_callers_cannot_supply_acp_session_id() {
    let payload = serde_json::json!({
        "botId": BotId::TEST_A.as_uuid(),
        "workspace": "/srv/agent",
        "acpSessionId": "adopted:local-1",
    })
    .to_string();

    let opener = Arc::new(RecordingOpener::default());
    let user_response = router(opener.clone())
        .oneshot(as_user(OWNER, payload.clone()))
        .await
        .unwrap();
    assert_eq!(user_response.status(), StatusCode::BAD_REQUEST);

    let bot_response = router(opener.clone())
        .oneshot(as_bot(payload))
        .await
        .unwrap();
    assert_eq!(bot_response.status(), StatusCode::BAD_REQUEST);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn managed_session_cannot_supply_acp_session_id_or_name() {
    let opener = Arc::new(RecordingOpener::default());
    let with_acp = serde_json::json!({
        "acpSessionId": "adopted:local-1",
    })
    .to_string();
    let response = router(opener.clone())
        .oneshot(as_harness(with_acp))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let with_name = serde_json::json!({
        "name": "Managed session",
    })
    .to_string();
    let response = router(opener.clone())
        .oneshot(as_user(OWNER, with_name))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(opener.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn invalid_acp_session_id_or_name_is_rejected_with_bad_request() {
    let opener = Arc::new(RecordingOpener::default());
    let too_long_acp = "a".repeat(agent_session_core::model::MAX_ACP_SESSION_ID_BYTES + 1);
    for bad_acp in [
        "",
        "   ",
        "adopted:line\nbreak",
        "adopted:nul\0char",
        &too_long_acp,
    ] {
        let payload = serde_json::json!({
            "workspace": "/srv/agent",
            "acpSessionId": bad_acp,
        })
        .to_string();
        let response = router(opener.clone())
            .oneshot(as_harness(payload))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 for acpSessionId={bad_acp:?}"
        );
    }

    let too_long_name = "x".repeat(agent_session_core::model::MAX_AGENT_SESSION_NAME_CHARS + 1);
    for bad_name in [
        agent_session_core::model::DEFAULT_AGENT_SESSION_NAME,
        too_long_name.as_str(),
    ] {
        let payload = serde_json::json!({
            "workspace": "/srv/agent",
            "acpSessionId": "adopted:valid",
            "name": bad_name,
        })
        .to_string();
        let response = router(opener.clone())
            .oneshot(as_harness(payload))
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 for name={bad_name:?}"
        );
    }
    assert!(opener.opened.lock().unwrap().is_empty());
}
