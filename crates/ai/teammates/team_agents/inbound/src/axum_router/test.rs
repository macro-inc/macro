use super::*;
use crate::oversight_router::{TeamAgentOversightRouterState, team_agent_oversight_router};
use crate::own_costs_router::{TeamAgentOwnCostsRouterState, team_agent_own_costs_router};
use crate::owner_time_zone_router::{
    TeamAgentOwnerTimeZoneRouterState, team_agent_owner_time_zone_router,
};
use axum::{
    body::Body,
    http::{Request, header},
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use model_user::UserContext;
use rootcause::Report;
use std::sync::atomic::{AtomicUsize, Ordering};
use team_agents_core::own_costs::{TeamAgentOwnCostReads, TeamAgentOwnCosts};
use team_agents_core::owner_time_zone::{OwnerTimeZone, TeamAgentOwnerTimeZoneReads};
use team_agents_core::{
    models::{AgentPortrait, ComputerId, PortraitBackground, PortraitColour, TeamAgents},
    oversight::{
        CostMonth, MailPageRequest, TeamAgentCosts, TeamAgentMail, TeamAgentMailCursor,
        TeamAgentMailEntry, TeamAgentMailIndexPage, TeamAgentMailPage, TeamAgentMailbox,
        TeamAgentOversight,
    },
    voice::AgentVoice,
};
use tower::ServiceExt;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::AdminTeamRole, entity_access_core::models::BotAccessScope,
    entity_access_core::models::BotId, entity_access_core::models::CallChannelInfo,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo,
};
use {
    hosted_runtimes_core::agent::AgentEnrollment,
    hosted_runtimes_core::agent::AgentEnrollmentError,
    hosted_runtimes_core::enrollment::EnrollmentGeneration,
};
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
};

const USER_ID: &str = "macro|admin@example.com";
const INTERNAL_KEY: &str = "internal-key";
const TEAM_ID: uuid::Uuid = uuid::Uuid::from_u128(42);

/// Counts every call, and separately an agent's edit of itself, and answers
/// each with `NotFound`, so a request the route let through shows as 404.
/// Keeps each invite's receipt: its team and who it acts for.
#[derive(Default)]
struct Reached(AtomicUsize, AtomicUsize, std::sync::Mutex<Vec<String>>);

impl Reached {
    fn reached<T>(&self) -> Result<T, TeamAgentError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(TeamAgentError::NotFound)
    }
}

impl TeamAgentService for Reached {
    async fn create(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        _: CreateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        let acting = match receipt.auth() {
            entity_access_core::models::EntityAccessAuth::Authenticated(user) => user.as_ref(),
            _ => "not a person",
        };
        self.2
            .lock()
            .unwrap()
            .push(format!("{} as {acting}", receipt.entity().entity_id));
        self.reached()
    }
    async fn list(
        &self,
        _: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamAgents, TeamAgentError> {
        self.reached()
    }
    async fn delete(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.reached()
    }
    async fn finish_removal(
        &self,
        _: uuid::Uuid,
        _: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        self.reached()
    }
    async fn voice(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<AgentVoice, TeamAgentError> {
        self.reached()
    }
    async fn set_voice(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: AgentVoice,
    ) -> Result<AgentVoice, TeamAgentError> {
        self.reached()
    }
    async fn update(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: UpdateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        self.reached()
    }
    async fn update_own(
        &self,
        _: EntityAccessReceipt<MemberTeamRole>,
        _: UpdateTeamAgent,
    ) -> Result<TeamAgent, TeamAgentError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.reached()
    }
    async fn agent_online(
        &self,
        _: EntityAccessReceipt<MemberTeamRole>,
        _: Option<team_agents_core::models::AgentApiKey>,
    ) -> Result<(), TeamAgentError> {
        self.reached()
    }
    async fn browser_country(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<BrowserCountry, TeamAgentError> {
        self.reached()
    }
    async fn set_browser_country(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: BrowserCountry,
    ) -> Result<BrowserCountry, TeamAgentError> {
        self.reached()
    }
    async fn issue_enrollment(
        &self,
        _: ComputerId,
        _: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AgentEnrollmentError> {
        unreachable!("not a route")
    }
    async fn redeliver_enrollment(
        &self,
        _: ComputerId,
        _: EnrollmentGeneration,
    ) -> Result<Option<AgentEnrollment>, AgentEnrollmentError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(AgentEnrollmentError::NotFound)
    }
}

/// `valid` is a person's session; `agent` and `routine` stand for a Macro
/// API JWT signed for an agent or a routine run, as the same user.
#[derive(Clone, Default)]
struct FakeAuthorization;

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if matches!(jwt, "valid" | "agent" | "routine") {
            return Ok(UserContext {
                user_id: USER_ID.to_owned(),
                fusion_user_id: "fusion-user-id".to_owned(),
                organization_id: None,
                permissions: None,
            });
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        let context = self.authorize(jwt).await?;
        let mut credential =
            macro_authorization_core::models::ValidatedCredential::session(context);
        match jwt {
            "agent" => {
                credential.origin = macro_authorization_core::models::CredentialOrigin::MacroApiJwt;
                credential.identity.agent_id = Some(bot_id::MACRO_AI_BOT_ID);
            }
            "routine" => {
                credential.origin = macro_authorization_core::models::CredentialOrigin::MacroApiJwt;
                credential.identity.routine_id = Some(uuid::Uuid::nil());
            }
            _ => {}
        }
        Ok(credential)
    }

    async fn authorize_internal(
        &self,
        key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key == INTERNAL_KEY {
            return Ok(claims.user_id.map(|user_id| UserContext {
                user_id,
                fusion_user_id: String::new(),
                organization_id: None,
                permissions: None,
            }));
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

#[derive(Clone, Default)]
struct FakeEntityAccessService {
    membership: Option<(String, TeamRole)>,
}

impl FakeEntityAccessService {
    fn with_membership(user_id: &str, role: TeamRole) -> Self {
        Self {
            membership: Some((user_id.to_string(), role)),
        }
    }
}

impl EntityAccessService for FakeEntityAccessService {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_entity_access_receipt call")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        panic!("unexpected generate_bot_entity_access_receipt call")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        panic!("unexpected get_access_level call")
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_access call")
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        panic!("unexpected check_public_access call")
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        panic!("unexpected get_entity_permission call")
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, uuid::Uuid, TeamRole), AccessError> {
        panic!("unexpected get_crm_entity_permission_with_team call")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        panic!("unexpected get_users_by_entity call")
    }

    async fn get_call_channel(
        &self,
        _call_id: &uuid::Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel call")
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &uuid::Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        panic!("unexpected get_call_channel_by_channel_id call")
    }

    async fn get_user_team(
        &self,
        user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        let Some((member_id, role)) = &self.membership else {
            return Ok(None);
        };
        if member_id != user_id.as_ref() {
            return Ok(None);
        }
        Ok(Some(UserTeamInfo {
            team_id: TEAM_ID,
            role: *role,
        }))
    }
}

fn router(service: Arc<Reached>) -> axum::Router {
    router_as(service, TeamRole::Owner)
}

fn router_as(service: Arc<Reached>, role: TeamRole) -> axum::Router {
    team_agents_router(TeamAgentsRouterState {
        service,
        entity_access_service: Arc::new(FakeEntityAccessService::with_membership(USER_ID, role)),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

fn create(bearer: &str, code_execution: bool) -> Request<Body> {
    let mut request = Request::post("/")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json");
    if code_execution {
        request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
    }
    request
        .body(Body::from(
            r#"{"purchaseKey": "k", "name": "Ada", "jobDescription": "j", "personality": "p"}"#,
        ))
        .unwrap()
}

/// Creating an agent teammate adds a member to the team, mints its key and
/// buys a computer: only a person does that, whatever a program's
/// credential or the code-mode header says.
#[tokio::test]
async fn a_program_cannot_create_a_team_agent() {
    for (program, bearer, code_execution) in [
        ("an agent run", "agent", false),
        ("an owner-identity routine run", "routine", false),
        ("the code-mode runtime", "valid", true),
    ] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone())
            .oneshot(create(bearer, code_execution))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{program}");
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{program}");
    }
}

#[tokio::test]
async fn a_person_creates_a_team_agent() {
    let service = Arc::new(Reached::default());

    let response = router(service.clone())
        .oneshot(create("valid", false))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);
}

/// The operator's `agents create` sends the owner's invite with the
/// internal key acting as the owner: the route invites into the owner's
/// team, as the owner, exactly as their own session would; without an
/// acting user, or with another key, it reaches nothing.
#[tokio::test]
async fn an_internal_caller_acting_as_the_owner_invites_as_them() {
    let invite = |key: &str, owner: Option<&str>| {
        let mut request = Request::post("/")
            .header(macro_authorization_inbound::INTERNAL_API_KEY_HEADER, key)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(owner) = owner {
            request = request.header(
                macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
                owner,
            );
        }
        request
            .body(Body::from(
                r#"{"purchaseKey": "operator-1", "name": "Ada"}"#,
            ))
            .unwrap()
    };
    let service = Arc::new(Reached::default());

    let as_owner = router(service.clone())
        .oneshot(invite(INTERNAL_KEY, Some(USER_ID)))
        .await
        .unwrap();
    let as_nobody = router(service.clone())
        .oneshot(invite(INTERNAL_KEY, None))
        .await
        .unwrap();
    let wrong_key = router(service.clone())
        .oneshot(invite("another-key", Some(USER_ID)))
        .await
        .unwrap();
    let as_member = router_as(service.clone(), TeamRole::Member)
        .oneshot(invite(INTERNAL_KEY, Some(USER_ID)))
        .await
        .unwrap();

    assert_eq!(as_owner.status(), StatusCode::NOT_FOUND);
    assert_eq!(as_nobody.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_key.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(as_member.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        *service.2.lock().unwrap(),
        vec![format!("{TEAM_ID} as {USER_ID}")]
    );
}

/// An agent's computer is the one computer: a request naming a size is
/// refused before anything is bought.
#[tokio::test]
async fn an_invite_naming_a_size_is_refused() {
    let service = Arc::new(Reached::default());
    let request = Request::post("/")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"purchaseKey": "k", "name": "Ada", "jobDescription": "j", "personality": "p", "size": "xl"}"#,
        ))
        .unwrap();

    let response = router(service.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(service.0.load(Ordering::SeqCst), 0);
}

async fn error_body(error: TeamAgentError) -> (StatusCode, serde_json::Value) {
    let response = TeamAgentApiError(error).into_response();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn no_room_is_a_coded_conflict() {
    let (status, body) = error_body(TeamAgentError::NoRoom).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "no_room");
    assert!(body.get("size").is_none());
}

#[tokio::test]
async fn a_repeat_of_an_invite_in_flight_is_coded() {
    let (status, body) = error_body(TeamAgentError::InviteInProgress).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "invite_in_progress");
}

/// A removal whose computer a runtime update holds is a coded conflict to
/// retry, for Members and the operator alike, never an internal error.
#[tokio::test]
async fn a_removal_held_by_a_runtime_update_is_a_coded_conflict() {
    let (status, body) = error_body(TeamAgentError::ComputerBusy).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "computer_busy");
    assert_eq!(
        body["message"],
        "a runtime update or recovery is holding the agent's computer; try again shortly"
    );
}

/// A bad purchase key reaches the service, which refuses it before creating
/// anything, and answers a 400 with a message, not the extractor's 422.
#[tokio::test]
async fn an_invalid_purchase_key_is_a_bad_request_with_a_message() {
    let service = Arc::new(Reached::default());
    let request = Request::post("/")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"purchaseKey": "has space", "name": "Ada"}"#))
        .unwrap();

    let response = router(service.clone()).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);

    let (status, body) = error_body(TeamAgentError::InvalidPurchaseKey).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["message"],
        "the purchase key must be 1 to 128 printable ASCII characters"
    );
    assert!(body.get("code").is_none());
}

/// Counts every oversight read and answers it with `NotFound`, like
/// [`Reached`].
#[derive(Default)]
struct OversightReached(AtomicUsize);

impl OversightReached {
    fn reached<T>(&self) -> Result<T, TeamAgentError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(TeamAgentError::NotFound)
    }
}

impl TeamAgentOversight for OversightReached {
    async fn mailbox(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        self.reached()
    }
    async fn mail(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: MailPageRequest,
    ) -> Result<TeamAgentMailPage, TeamAgentError> {
        self.reached()
    }
    async fn mail_message(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: &str,
    ) -> Result<TeamAgentMail, TeamAgentError> {
        self.reached()
    }
    async fn mail_index(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        self.reached()
    }
    async fn mail_entry(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: &str,
    ) -> Result<TeamAgentMailEntry, TeamAgentError> {
        self.reached()
    }
    async fn costs(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<CostMonth>,
    ) -> Result<TeamAgentCosts, TeamAgentError> {
        self.reached()
    }
}

fn oversight_router(service: Arc<OversightReached>, role: TeamRole) -> axum::Router {
    team_agent_oversight_router(TeamAgentOversightRouterState {
        service,
        entity_access_service: Arc::new(FakeEntityAccessService::with_membership(USER_ID, role)),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
}

const OVERSIGHT_PATHS: [&str; 4] = [
    "/macro%7Cada%40agents.macro.invalid/mailbox",
    "/macro%7Cada%40agents.macro.invalid/mailbox/messages?limit=10",
    "/macro%7Cada%40agents.macro.invalid/mailbox/messages/msg-1",
    "/macro%7Cada%40agents.macro.invalid/costs?month=2026-11",
];

/// An agent's mail and costs are for its team's admins and owner: a member
/// is refused by the admin receipt before the service is asked.
#[tokio::test]
async fn a_team_member_cannot_read_an_agents_mail_or_costs() {
    for path in OVERSIGHT_PATHS {
        let service = Arc::new(OversightReached::default());

        let response = oversight_router(service.clone(), TeamRole::Member)
            .oneshot(
                Request::get(path)
                    .header(header::AUTHORIZATION, "Bearer valid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert!(response.status().is_client_error(), "{path}");
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{path}");
    }
}

#[tokio::test]
async fn a_team_admin_reaches_the_oversight_reads() {
    for path in OVERSIGHT_PATHS {
        let service = Arc::new(OversightReached::default());

        let response = oversight_router(service.clone(), TeamRole::Admin)
            .oneshot(
                Request::get(path)
                    .header(header::AUTHORIZATION, "Bearer valid")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{path}");
    }
}

#[tokio::test]
async fn a_malformed_month_is_a_bad_request_before_the_service() {
    let service = Arc::new(OversightReached::default());

    let response = oversight_router(service.clone(), TeamRole::Owner)
        .oneshot(
            Request::get("/macro%7Cada%40agents.macro.invalid/costs?month=2026-13")
                .header(header::AUTHORIZATION, "Bearer valid")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(service.0.load(Ordering::SeqCst), 0);
}

/// Finishing a removal is for operators only: a team owner's own credential
/// never reaches the service, the internal key does.
#[tokio::test]
async fn only_an_internal_caller_finishes_a_removal() {
    let service = Arc::new(Reached::default());
    let internal = agent_enrollment_router(AgentEnrollmentRouterState {
        service: service.clone(),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    });
    let path = format!(
        "/team_agent_removal/{TEAM_ID}/{}",
        "macro|ada-1@agents.macro.invalid"
            .replace('|', "%7C")
            .replace('@', "%40")
    );

    let as_owner = internal
        .clone()
        .oneshot(
            Request::delete(&path)
                .header(header::AUTHORIZATION, "Bearer valid")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(as_owner.status().is_client_error());
    assert_eq!(service.0.load(Ordering::SeqCst), 0);

    let as_internal = internal
        .oneshot(
            Request::delete(&path)
                .header(
                    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                    INTERNAL_KEY,
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    // Reached answers every call with not found.
    assert_eq!(as_internal.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);
}

/// Redelivering an agent's environment hands out fresh credentials: only the
/// internal key reaches the service.
#[tokio::test]
async fn only_an_internal_caller_redelivers_an_agents_enrollment() {
    let service = Arc::new(Reached::default());
    let internal = agent_enrollment_router(AgentEnrollmentRouterState {
        service: service.clone(),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    });
    let path = format!("/team_agent_enrollment/{TEAM_ID}/3/redeliver");

    let as_owner = internal
        .clone()
        .oneshot(
            Request::post(&path)
                .header(header::AUTHORIZATION, "Bearer valid")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(as_owner.status().is_client_error());
    assert_eq!(service.0.load(Ordering::SeqCst), 0);

    let as_internal = internal
        .oneshot(
            Request::post(&path)
                .header(
                    macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                    INTERNAL_KEY,
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(as_internal.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);
}

fn update(body: &str) -> Request<Body> {
    Request::patch("/macro%7Cada%40agents.macro.invalid")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

/// Editing an agent is for its team's admins and owner, as its voice is: a
/// member is refused by the admin receipt before the service is asked.
#[tokio::test]
async fn only_a_team_admin_or_owner_reaches_an_agents_edit() {
    for (role, reached) in [
        (TeamRole::Member, 0),
        (TeamRole::Admin, 1),
        (TeamRole::Owner, 1),
    ] {
        let service = Arc::new(Reached::default());
        let voice = router_as(service.clone(), role)
            .oneshot(
                Request::put("/macro%7Cada%40agents.macro.invalid/voice")
                    .header(header::AUTHORIZATION, "Bearer valid")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"model": "aura-2-thalia-en"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();

        let response = router_as(service.clone(), role)
            .oneshot(update(r#"{"name": "Ada"}"#))
            .await
            .unwrap();

        // The same answer as the voice route gives the same caller.
        assert_eq!(response.status(), voice.status(), "{role:?}");
        assert_eq!(service.0.load(Ordering::SeqCst), 2 * reached, "{role:?}");
    }
}

#[tokio::test]
async fn an_edit_takes_a_null_picture_and_refuses_unknown_fields() {
    let service = Arc::new(Reached::default());

    let removal = router(service.clone())
        .oneshot(update(r#"{"avatarUrl": null}"#))
        .await
        .unwrap();
    assert_eq!(removal.status(), StatusCode::NOT_FOUND);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);

    let unknown = router(service.clone())
        .oneshot(update(r#"{"personality": "Dry"}"#))
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn an_invalid_or_empty_edit_is_a_bad_request() {
    for error in [
        TeamAgentError::InvalidName,
        TeamAgentError::NothingToChange,
        TeamAgentError::PortraitWithoutPicture,
    ] {
        let (status, body) = error_body(error).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body["message"].is_string());
    }
}

#[test]
fn a_missing_picture_is_kept_and_a_null_one_removed() {
    let missing: UpdateTeamAgent = serde_json::from_str(r#"{"name": "Ada"}"#).unwrap();
    assert_eq!(missing.avatar_url, None);
    let removed: UpdateTeamAgent = serde_json::from_str(r#"{"avatarUrl": null}"#).unwrap();
    assert_eq!(removed.avatar_url, Some(None));
    let set: UpdateTeamAgent =
        serde_json::from_str(r#"{"avatarUrl": "https://static.example.com/ada.png"}"#).unwrap();
    assert_eq!(
        set.avatar_url,
        Some(Some("https://static.example.com/ada.png".to_owned()))
    );
}

#[test]
fn an_edit_reads_a_portrait_in_lowercase_and_a_null_one_as_none() {
    let drawn: UpdateTeamAgent = serde_json::from_str(
        r#"{"avatarUrl": "https://static.example.com/ada.png", "portrait": {"colour": "teal", "background": "dunes"}}"#,
    )
    .unwrap();
    assert_eq!(
        drawn.portrait,
        Some(Some(AgentPortrait {
            colour: PortraitColour::Teal,
            background: PortraitBackground::Dunes,
        }))
    );
    let cleared: UpdateTeamAgent = serde_json::from_str(
        r#"{"avatarUrl": "https://static.example.com/ada.png", "portrait": null}"#,
    )
    .unwrap();
    assert_eq!(cleared.portrait, Some(None));
    let left_out: UpdateTeamAgent = serde_json::from_str(r#"{"name": "Ada"}"#).unwrap();
    assert_eq!(left_out.portrait, None);
    assert!(
        serde_json::from_str::<UpdateTeamAgent>(
            r#"{"avatarUrl": "https://static.example.com/ada.png", "portrait": {"colour": "Teal", "background": "dunes"}}"#,
        )
        .is_err()
    );
}

fn update_own(body: &str) -> Request<Body> {
    Request::patch("/me")
        .header(header::AUTHORIZATION, "Bearer valid")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

/// An agent edits itself with its own credential, as a member of its team:
/// `/me` names no agent, so the service gets only the caller's receipt, and
/// is never routed to the admin edit of an agent called "me".
#[tokio::test]
async fn a_team_member_reaches_only_its_own_edit() {
    for role in [TeamRole::Member, TeamRole::Admin, TeamRole::Owner] {
        let service = Arc::new(Reached::default());

        let response = router_as(service.clone(), role)
            .oneshot(update_own(
                r#"{"avatarUrl": "https://static.example.com/ada.png", "portrait": {"colour": "teal", "background": "dunes"}}"#,
            ))
            .await
            .unwrap();

        // Reached answers every call with not found.
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{role:?}");
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{role:?}");
        assert_eq!(service.1.load(Ordering::SeqCst), 1, "{role:?}");
    }
}

#[tokio::test]
async fn an_own_edit_needs_a_team_and_refuses_unknown_fields() {
    let service = Arc::new(Reached::default());
    let no_team = team_agents_router(TeamAgentsRouterState {
        service: service.clone(),
        entity_access_service: Arc::new(FakeEntityAccessService::default()),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    });

    let without_team = no_team
        .oneshot(update_own(r#"{"name": "Ada"}"#))
        .await
        .unwrap();
    assert!(without_team.status().is_client_error());

    let unknown = router_as(service.clone(), TeamRole::Member)
        .oneshot(update_own(r#"{"personality": "Dry"}"#))
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::UNPROCESSABLE_ENTITY);

    assert_eq!(service.0.load(Ordering::SeqCst), 0);
}

/// Records the acting user of each own-costs read and answers with nothing
/// spent.
#[derive(Default)]
struct OwnCostsReached(std::sync::Mutex<Vec<String>>);

impl TeamAgentOwnCostReads for OwnCostsReached {
    async fn own_costs(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamAgentOwnCosts, TeamAgentError> {
        let caller = receipt
            .acting_user_id()
            .map(|user| user.as_ref().to_owned())
            .unwrap_or_default();
        self.0.lock().unwrap().push(caller);
        Ok(TeamAgentOwnCosts::ending(
            chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(),
            &[],
        ))
    }
}

/// The own-costs route beside the admins' oversight reads, as the auth
/// service nests them, so `/me/costs` is never an agent called "me".
fn own_costs_router(
    own: Arc<OwnCostsReached>,
    oversight: Arc<OversightReached>,
    entity_access_service: FakeEntityAccessService,
) -> axum::Router {
    let entity_access_service = Arc::new(entity_access_service);
    team_agent_own_costs_router(TeamAgentOwnCostsRouterState {
        service: own,
        entity_access_service: entity_access_service.clone(),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
    .merge(team_agent_oversight_router(TeamAgentOversightRouterState {
        service: oversight,
        entity_access_service,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    }))
}

fn own_costs() -> Request<Body> {
    Request::get("/me/costs")
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::empty())
        .unwrap()
}

/// An agent reads its own costs as a member of its team: `/me` names no
/// agent, so the service gets only the caller's receipt.
#[tokio::test]
async fn a_team_member_reads_only_its_own_costs() {
    for role in [TeamRole::Member, TeamRole::Admin, TeamRole::Owner] {
        let own = Arc::new(OwnCostsReached::default());
        let oversight = Arc::new(OversightReached::default());

        let response = own_costs_router(
            own.clone(),
            oversight.clone(),
            FakeEntityAccessService::with_membership(USER_ID, role),
        )
        .oneshot(own_costs())
        .await
        .unwrap();

        assert_eq!(response.status(), StatusCode::OK, "{role:?}");
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(body["today"]["since"], "2026-12-04", "{role:?}");
        assert_eq!(body["last30Days"]["modelCostCents"], 0, "{role:?}");
        assert_eq!(*own.0.lock().unwrap(), vec![USER_ID.to_owned()], "{role:?}");
        assert_eq!(oversight.0.load(Ordering::SeqCst), 0, "{role:?}");
    }
}

#[tokio::test]
async fn own_costs_need_a_team_and_a_credential() {
    let own = Arc::new(OwnCostsReached::default());
    let oversight = Arc::new(OversightReached::default());

    let without_team = own_costs_router(
        own.clone(),
        oversight.clone(),
        FakeEntityAccessService::default(),
    )
    .oneshot(own_costs())
    .await
    .unwrap();
    assert!(without_team.status().is_client_error());

    let anonymous = own_costs_router(
        own.clone(),
        oversight,
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(Request::get("/me/costs").body(Body::empty()).unwrap())
    .await
    .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    assert!(own.0.lock().unwrap().is_empty());
}

/// Records the acting user of each owner time zone read and answers with
/// New York, set in calendar settings.
#[derive(Default)]
struct OwnerTimeZoneReached(std::sync::Mutex<Vec<String>>);

impl TeamAgentOwnerTimeZoneReads for OwnerTimeZoneReached {
    async fn owner_time_zone(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<OwnerTimeZone, TeamAgentError> {
        let caller = receipt
            .acting_user_id()
            .map(|user| user.as_ref().to_owned())
            .unwrap_or_default();
        self.0.lock().unwrap().push(caller);
        Ok(OwnerTimeZone {
            time_zone: Some(calendar_events_core::time_zone::ResolvedTimeZone {
                time_zone: chrono_tz::Tz::America__New_York,
                source: calendar_events_core::time_zone::TimeZoneSource::Setting,
            }),
        })
    }
}

/// The owner time zone route beside the admins' oversight reads, as the
/// auth service nests them, so `/me/owner_time_zone` is never an agent
/// called "me".
fn owner_time_zone_router(
    reads: Arc<OwnerTimeZoneReached>,
    oversight: Arc<OversightReached>,
    entity_access_service: FakeEntityAccessService,
) -> axum::Router {
    let entity_access_service = Arc::new(entity_access_service);
    team_agent_owner_time_zone_router(TeamAgentOwnerTimeZoneRouterState {
        service: reads,
        entity_access_service: entity_access_service.clone(),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    })
    .merge(team_agent_oversight_router(TeamAgentOversightRouterState {
        service: oversight,
        entity_access_service,
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    }))
}

fn owner_time_zone() -> Request<Body> {
    Request::get("/me/owner_time_zone")
        .header(header::AUTHORIZATION, "Bearer valid")
        .body(Body::empty())
        .unwrap()
}

/// An agent reads its owner's zone as a member of its team: `/me` names no
/// agent, so the service gets only the caller's receipt.
#[tokio::test]
async fn a_team_member_reads_its_owners_time_zone() {
    for role in [TeamRole::Member, TeamRole::Admin, TeamRole::Owner] {
        let reads = Arc::new(OwnerTimeZoneReached::default());
        let oversight = Arc::new(OversightReached::default());

        let response = owner_time_zone_router(
            reads.clone(),
            oversight.clone(),
            FakeEntityAccessService::with_membership(USER_ID, role),
        )
        .oneshot(owner_time_zone())
        .await
        .unwrap();

        assert_eq!(response.status(), StatusCode::OK, "{role:?}");
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            body,
            serde_json::json!({
                "timeZone": { "timeZone": "America/New_York", "source": "setting" }
            }),
            "{role:?}"
        );
        assert_eq!(
            *reads.0.lock().unwrap(),
            vec![USER_ID.to_owned()],
            "{role:?}"
        );
        assert_eq!(oversight.0.load(Ordering::SeqCst), 0, "{role:?}");
    }
}

#[tokio::test]
async fn the_owners_time_zone_needs_a_team_and_a_credential() {
    let reads = Arc::new(OwnerTimeZoneReached::default());
    let oversight = Arc::new(OversightReached::default());

    let without_team = owner_time_zone_router(
        reads.clone(),
        oversight.clone(),
        FakeEntityAccessService::default(),
    )
    .oneshot(owner_time_zone())
    .await
    .unwrap();
    assert!(without_team.status().is_client_error());

    let anonymous = owner_time_zone_router(
        reads.clone(),
        oversight,
        FakeEntityAccessService::with_membership(USER_ID, TeamRole::Member),
    )
    .oneshot(
        Request::get("/me/owner_time_zone")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);

    assert!(reads.0.lock().unwrap().is_empty());
}
