use super::*;
use account_manager_core::models::{AccountManagerDecision, AccountManagerRole, CallerSignIn};
use axum::{body::Body, http::Request};
use rootcause::Report;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;
use {
    macro_authorization_core::models::AccountManagerCredential,
    macro_authorization_core::models::AuthorizedUserApiKey,
    macro_authorization_core::models::CredentialOrigin,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::UserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
};

const PERSON: &str = "macro|owner@example.com";
const NOBODY: &str = "macro|nobody@example.com";
const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7465_616d);

/// Team roles: `ADMIN` administers `TEAM`, `MEMBER` is a plain member, and
/// everyone else is on no team. Every other access check errors.
mod teams {
    #![expect(unused_imports, reason = "the copied no-op impl uses a subset")]
    use std::collections::{HashMap, HashSet};

    use entity_access_core::models::*;
    use entity_access_core::ports::EntityAccessService;
    use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId, user_id::MacroUserIdStr};
    use uuid::Uuid;

    #[derive(Clone, Copy, Default)]
    pub(super) struct Teams;

    impl EntityAccessService for Teams {
        async fn generate_entity_access_receipt<T: RequiredPermission>(
            &self,
            _user_id: &MacroUserId<Lowercase<'_>>,
            _user_org_id: Option<i64>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<EntityAccessReceipt<T>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
            &self,
            _bot_id: BotId,
            _scope: BotAccessScope,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<EntityAccessReceipt<T>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_access_level(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<Option<AccessLevel>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn check_access(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
            _required_level: AccessLevel,
        ) -> Result<AccessLevel, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn check_public_access(
            &self,
            _entity_id: &str,
            _entity_type: EntityType,
            _required_level: AccessLevel,
        ) -> Result<AccessLevel, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_entity_permission(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
            _user_org_id: Option<i64>,
        ) -> Result<EntityPermission, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_crm_entity_permission_with_team(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_users_by_entity(
            &self,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn is_accessor(
            &self,
            _principal_id: &str,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<bool, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_users_by_entity_uncached(
            &self,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_call_channel(
            &self,
            _call_id: &Uuid,
        ) -> Result<Option<CallChannelInfo>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_call_channel_by_channel_id(
            &self,
            _channel_id: &Uuid,
        ) -> Result<Option<CallChannelInfo>, AccessError> {
            Err(AccessError::internal(
                "entity access service not configured",
            ))
        }

        async fn get_user_team(
            &self,
            user_id: &MacroUserId<Lowercase<'_>>,
        ) -> Result<Option<UserTeamInfo>, AccessError> {
            Ok(match user_id.as_ref() {
                super::ADMIN => Some(UserTeamInfo {
                    team_id: super::TEAM,
                    role: TeamRole::Admin,
                }),
                super::MEMBER => Some(UserTeamInfo {
                    team_id: super::TEAM,
                    role: TeamRole::Member,
                }),
                _ => None,
            })
        }
    }
}
use teams::Teams;

/// Counts every call and answers it with a conflict, so a request the route
/// let through shows as 409. Records how the caller signed in on the routes
/// that pass it, where the core refuses a person's side without a session,
/// and the scopes those routes name.
#[derive(Default)]
struct Reached(
    AtomicUsize,
    Mutex<Vec<CallerSignIn>>,
    Mutex<Vec<Option<ScopeSet>>>,
);

impl Reached {
    fn reached<T>(&self) -> Result<T, AccountManagerError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(AccountManagerError::Conflict("reached the service"))
    }

    fn signed_in<T>(&self, sign_in: CallerSignIn) -> Result<T, AccountManagerError> {
        self.1.lock().unwrap().push(sign_in);
        self.reached()
    }

    fn sign_ins(&self) -> Vec<CallerSignIn> {
        self.1.lock().unwrap().clone()
    }

    fn scopes(&self) -> Vec<Option<ScopeSet>> {
        self.2.lock().unwrap().clone()
    }
}

impl AccountManagerService for Reached {
    async fn request(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: &MacroUserIdStr<'static>,
        _: AccountManagerRole,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.2.lock().unwrap().push(scopes);
        self.signed_in(sign_in)
    }
    async fn get(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.reached()
    }
    async fn list_managers(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Vec<AccountManagerGrant>, AccountManagerError> {
        self.reached()
    }
    async fn get_pair(
        &self,
        _: &MacroUserIdStr<'static>,
        counterparty: &MacroUserIdStr<'static>,
    ) -> Result<Option<AccountManagerGrant>, AccountManagerError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        if counterparty.as_ref() == NOBODY {
            return Ok(None);
        }
        Err(AccountManagerError::Conflict("reached the service"))
    }
    async fn respond(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: Uuid,
        _: AccountManagerDecision,
        scopes: Option<ScopeSet>,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.2.lock().unwrap().push(scopes);
        self.signed_in(sign_in)
    }
    async fn accept(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.reached()
    }
    async fn renew(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: Uuid,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.signed_in(sign_in)
    }
    async fn set_scopes(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        scopes: ScopeSet,
        sign_in: CallerSignIn,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.2.lock().unwrap().push(Some(scopes));
        self.signed_in(sign_in)
    }
    async fn revoke(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: Uuid,
    ) -> Result<AccountManagerGrant, AccountManagerError> {
        self.reached()
    }
    async fn history(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Option<HistoryCursor>,
        _: u32,
    ) -> Result<HistoryPage<AccountManagerGrantEvent>, AccountManagerError> {
        self.reached()
    }
    async fn grant_activity(
        &self,
        _: &MacroUserIdStr<'static>,
        _: Uuid,
        _: Option<HistoryCursor>,
        _: u32,
    ) -> Result<HistoryPage<AccountManagerRequestRecord>, AccountManagerError> {
        self.reached()
    }
    async fn team_account_managers(
        &self,
        admin: TeamAdmin,
    ) -> Result<TeamAccountManagers, AccountManagerError> {
        assert_eq!(admin.team_id, TEAM);
        self.reached()
    }
    async fn set_team_enabled(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        admin: TeamAdmin,
        _: bool,
    ) -> Result<TeamAccountManagers, AccountManagerError> {
        assert_eq!(admin.team_id, TEAM);
        self.reached()
    }
    async fn account_management(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &MacroUserIdStr<'static>,
    ) -> Result<AgentAccountManagement, AccountManagerError> {
        self.reached()
    }
    async fn set_multiple_account_management(
        &self,
        _: &MacroUserIdStr<'static>,
        _: ActorCredential,
        _: &MacroUserIdStr<'static>,
        _: bool,
    ) -> Result<AgentAccountManagement, AccountManagerError> {
        self.reached()
    }
}

/// The person's own API key.
const OWN_KEY: &str = "mak_own_key";
/// An account manager's credential for the person.
const MANAGER_KEY: &str = "mak_manager_key";

/// Resolves [`OWN_KEY`] and [`MANAGER_KEY`] to the person.
#[derive(Clone)]
struct ApiKeys;

impl UserApiKeyAuthorizer for ApiKeys {
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        let account_manager = match api_key {
            OWN_KEY => None,
            MANAGER_KEY => Some(AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com").unwrap(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(AuthorizedUserApiKey {
            user_context: model_user::UserContext {
                user_id: PERSON.to_owned(),
                fusion_user_id: "fusion-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
            account_manager,
        })
    }
}

/// A bearer `agent:` or `routine:` stands for a Macro API JWT signed for an
/// agent or a routine run, `api:` for one signed for nothing (an SDK or MCP
/// token); any other bearer is a person's session.
#[derive(Clone)]
struct Validator;

impl JwtValidator for Validator {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        let agent = jwt.strip_prefix("agent:");
        let routine = jwt.strip_prefix("routine:");
        let api = jwt.strip_prefix("api:");
        let user_id = agent.or(routine).or(api).unwrap_or(jwt);
        Ok(ValidatedCredential {
            origin: if user_id == jwt {
                CredentialOrigin::Session
            } else {
                CredentialOrigin::MacroApiJwt
            },
            identity: ValidatedIdentity {
                agent_id: agent.map(|_| bot_id::MACRO_AI_BOT_ID),
                agent_via: None,
                routine_id: routine.map(|_| Uuid::nil()),
                artifact_id: None,
                user_id: user_id.to_owned(),
                fusion_user_id: "fusion-user".to_owned(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

fn router(service: Arc<Reached>) -> axum::Router {
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        Validator,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        ApiKeys,
    )));
    account_manager_router(AccountManagerRouterState::new(
        service,
        authorization,
        Arc::new(Teams),
    ))
}

fn requests(bearer: &str, code_execution: bool) -> Vec<(&'static str, Request<Body>)> {
    requests_with(
        ("authorization", format!("Bearer {bearer}")),
        code_execution,
    )
}

fn requests_with(
    credential: (&'static str, String),
    code_execution: bool,
) -> Vec<(&'static str, Request<Body>)> {
    let grant = Uuid::now_v7();
    let post = |uri: String, body: &'static str| {
        let mut request = Request::post(uri)
            .header(credential.0, credential.1.clone())
            .header("content-type", "application/json");
        if code_execution {
            request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
        }
        request.body(Body::from(body)).unwrap()
    };
    vec![
        (
            "request",
            post(
                "/".to_owned(),
                r#"{"counterpartyId": "macro|agent@example.com", "callerRole": "managed"}"#,
            ),
        ),
        (
            "respond",
            post(format!("/{grant}/response"), r#"{"decision": "approve"}"#),
        ),
        ("accept", post(format!("/{grant}/accept"), "")),
    ]
}

/// Approving or accepting a manager lets an outside account act in this one:
/// only a person (or the agent account's own key) does either, whatever the
/// program's credential or the code-mode header says.
#[tokio::test]
async fn a_program_cannot_request_approve_or_accept_a_manager() {
    for (program, bearer, code_execution) in [
        ("an agent run", format!("agent:{PERSON}"), false),
        (
            "an owner-identity routine run",
            format!("routine:{PERSON}"),
            false,
        ),
        ("the code-mode runtime", PERSON.to_owned(), true),
    ] {
        for (route, request) in requests(&bearer, code_execution) {
            let service = Arc::new(Reached::default());

            let response = router(service.clone()).oneshot(request).await.unwrap();

            assert_eq!(
                response.status(),
                axum::http::StatusCode::FORBIDDEN,
                "{program} {route}"
            );
            assert_eq!(service.0.load(Ordering::SeqCst), 0, "{program} {route}");
            let body = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            assert!(
                String::from_utf8_lossy(&body).contains("cannot ask for, approve or accept"),
                "{program} {route}"
            );
        }
    }
}

#[tokio::test]
async fn a_person_reaches_the_service() {
    for (route, request) in requests(PERSON, false) {
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::CONFLICT,
            "{route}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{route}");
    }
}

/// Only a person's own signed-in session reaches the service as one: the core
/// refuses anything else on the person's side of asking and approving, and
/// the agent's side keeps working with its own API key.
#[tokio::test]
async fn the_service_hears_whether_the_caller_is_in_their_own_session() {
    for (credential, header, expected) in [
        (
            "a session",
            ("authorization", format!("Bearer {PERSON}")),
            CallerSignIn::PersonalSession,
        ),
        (
            "the person's own API key",
            ("x-macro-user-api-key", OWN_KEY.to_owned()),
            CallerSignIn::Other,
        ),
        (
            "an API JWT",
            ("authorization", format!("Bearer api:{PERSON}")),
            CallerSignIn::Other,
        ),
    ] {
        for (route, request) in requests_with(header.clone(), false) {
            // Accepting is the agent's side: no sign-in to report.
            if route == "accept" {
                continue;
            }
            let service = Arc::new(Reached::default());

            let response = router(service.clone()).oneshot(request).await.unwrap();

            assert_eq!(
                response.status(),
                axum::http::StatusCode::CONFLICT,
                "{credential} {route}"
            );
            assert_eq!(service.sign_ins(), [expected], "{credential} {route}");
        }
    }
}

/// A manager's credential can't ask, approve or claim at all: the policy
/// turns it away before the service.
#[tokio::test]
async fn a_manager_credential_cannot_ask_approve_or_claim() {
    for (route, request) in requests_with(("x-macro-user-api-key", MANAGER_KEY.to_owned()), false) {
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::FORBIDDEN,
            "{route}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{route}");
    }
}

/// Declining and revoking only take access away, so a program may do both.
#[tokio::test]
async fn a_program_may_still_decline_or_revoke() {
    let grant = Uuid::now_v7();
    let bearer = format!("agent:{PERSON}");
    for (route, request) in [
        (
            "decline",
            Request::post(format!("/{grant}/response"))
                .header("authorization", format!("Bearer {bearer}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"decision": "decline"}"#))
                .unwrap(),
        ),
        (
            "revoke",
            Request::delete(format!("/{grant}"))
                .header("authorization", format!("Bearer {bearer}"))
                .body(Body::empty())
                .unwrap(),
        ),
    ] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::CONFLICT,
            "{route}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{route}");
    }
}

fn get(uri: &str, bearer: &str) -> Request<Body> {
    Request::get(uri)
        .header("authorization", format!("Bearer {bearer}"))
        .body(Body::empty())
        .unwrap()
}

/// Reading where a pair stands changes nothing, so a program may read it like
/// it reads one grant; the encoded user id reaches the pair route, not `/{id}`.
#[tokio::test]
async fn a_person_or_a_program_reads_the_pair() {
    for bearer in [PERSON.to_owned(), format!("agent:{PERSON}")] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone())
            .oneshot(get("/with/macro%7Cagent%40example.com", &bearer))
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::CONFLICT,
            "{bearer}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{bearer}");
    }
}

#[tokio::test]
async fn a_pair_without_a_grant_reads_as_null() {
    let service = Arc::new(Reached::default());

    let response = router(service)
        .oneshot(get("/with/macro%7Cnobody%40example.com", PERSON))
        .await
        .unwrap();

    assert_eq!(response.status(), axum::http::StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(body.as_ref(), br#"{"grant":null}"#);
}

#[tokio::test]
async fn a_pair_needs_a_user_id() {
    let service = Arc::new(Reached::default());

    let response = router(service.clone())
        .oneshot(get("/with/not-a-user", PERSON))
        .await
        .unwrap();

    assert_eq!(response.status(), axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(service.0.load(Ordering::SeqCst), 0);
}

/// Managers act by delegation now: the old claim route answers 410 to anyone
/// it authenticates, and never reaches the service.
#[tokio::test]
async fn claiming_a_token_is_gone() {
    for bearer in [PERSON.to_owned(), format!("agent:{PERSON}")] {
        let service = Arc::new(Reached::default());
        let request = Request::post(format!("/{}/token", Uuid::now_v7()))
            .header("authorization", format!("Bearer {bearer}"))
            .body(Body::empty())
            .unwrap();

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(response.status(), axum::http::StatusCode::GONE, "{bearer}");
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{bearer}");
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(
            String::from_utf8_lossy(&body).contains("act by delegation")
                || String::from_utf8_lossy(&body).contains("acts for the account")
        );
    }
}

fn patch_scopes(credential: (&str, String), body: &'static str) -> Request<Body> {
    Request::patch(format!("/{}/scopes", Uuid::now_v7()))
        .header(credential.0, credential.1)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap()
}

/// What a manager reaches is the person's to change, from their own session:
/// not their API key, the manager's credential, an agent's program or an
/// internal call.
#[tokio::test]
async fn only_a_personal_session_changes_scopes() {
    let body = r#"{"scopes": ["documents"]}"#;
    for (who, credential) in [
        ("an API key", ("x-macro-user-api-key", OWN_KEY.to_owned())),
        (
            "a manager's credential",
            ("x-macro-user-api-key", MANAGER_KEY.to_owned()),
        ),
        (
            "an agent run",
            ("authorization", format!("Bearer agent:{PERSON}")),
        ),
        (
            "a routine run",
            ("authorization", format!("Bearer routine:{PERSON}")),
        ),
        (
            "an internal call",
            ("x-internal-auth-key", "test-internal-key".to_owned()),
        ),
    ] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone())
            .oneshot(patch_scopes(credential, body))
            .await
            .unwrap();

        // Refused at the route, or handed to the core as not a personal
        // session, which refuses it there.
        let status = response.status();
        if service.0.load(Ordering::SeqCst) == 0 {
            assert!(
                matches!(
                    status,
                    axum::http::StatusCode::FORBIDDEN | axum::http::StatusCode::UNAUTHORIZED
                ),
                "{who}: {status}"
            );
        } else {
            assert_eq!(service.sign_ins(), [CallerSignIn::Other], "{who}");
        }
    }

    let service = Arc::new(Reached::default());
    let response = router(service.clone())
        .oneshot(patch_scopes(
            ("authorization", format!("Bearer {PERSON}")),
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(service.sign_ins(), [CallerSignIn::PersonalSession]);
    assert_eq!(
        service.scopes(),
        vec![Some(ScopeSet::of(&[AccountManagerScope::Documents]))]
    );
}

#[tokio::test]
async fn an_unknown_scope_name_is_a_bad_request() {
    let grant = Uuid::now_v7();
    for (route, request) in [
        (
            "request",
            Request::post("/")
                .header("authorization", format!("Bearer {PERSON}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"counterpartyId": "macro|agent@example.com", "callerRole": "managed", "scopes": ["crm"]}"#,
                ))
                .unwrap(),
        ),
        (
            "respond",
            Request::post(format!("/{grant}/response"))
                .header("authorization", format!("Bearer {PERSON}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"decision": "approve", "scopes": ["crm"]}"#))
                .unwrap(),
        ),
        (
            "set",
            patch_scopes(
                ("authorization", format!("Bearer {PERSON}")),
                r#"{"scopes": ["crm"]}"#,
            ),
        ),
    ] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert!(response.status().is_client_error(), "{route}");
        assert_ne!(response.status(), axum::http::StatusCode::CONFLICT, "{route}");
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{route}");
    }
}

#[tokio::test]
async fn scopes_reach_the_service_when_named_and_none_when_not() {
    let grant = Uuid::now_v7();
    let named = ScopeSet::of(&[AccountManagerScope::MailRead, AccountManagerScope::Calendar]);
    for (body, uri, expected) in [
        (
            r#"{"counterpartyId": "macro|agent@example.com", "callerRole": "managed", "scopes": ["calendar", "mail_read"]}"#,
            "/".to_owned(),
            Some(named),
        ),
        (
            r#"{"counterpartyId": "macro|agent@example.com", "callerRole": "managed"}"#,
            "/".to_owned(),
            None,
        ),
        (
            r#"{"decision": "approve", "scopes": ["mail_read", "calendar"]}"#,
            format!("/{grant}/response"),
            Some(named),
        ),
        (
            r#"{"decision": "approve"}"#,
            format!("/{grant}/response"),
            None,
        ),
    ] {
        let service = Arc::new(Reached::default());
        let request = Request::post(uri)
            .header("authorization", format!("Bearer {PERSON}"))
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();

        router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(service.scopes(), vec![expected], "{body}");
    }
}

/// History and activity are the person's to review from their own session; a
/// Macro API JWT, signed for an agent or not, never reads them.
#[tokio::test]
async fn only_a_session_reads_history_and_activity() {
    let grant = Uuid::now_v7();
    for uri in ["/history".to_owned(), format!("/{grant}/activity?limit=5")] {
        let service = Arc::new(Reached::default());
        let response = router(service.clone())
            .oneshot(get(&uri, PERSON))
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::CONFLICT, "{uri}");
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{uri}");

        for bearer in [format!("agent:{PERSON}"), format!("routine:{PERSON}")] {
            let service = Arc::new(Reached::default());
            let response = router(service.clone())
                .oneshot(get(&uri, &bearer))
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                axum::http::StatusCode::FORBIDDEN,
                "{uri} {bearer}"
            );
            assert_eq!(service.0.load(Ordering::SeqCst), 0, "{uri} {bearer}");
        }
    }
}

#[tokio::test]
async fn a_malformed_history_cursor_is_a_bad_request() {
    let service = Arc::new(Reached::default());
    let response = router(service.clone())
        .oneshot(get("/history?cursor=nope", PERSON))
        .await
        .unwrap();
    assert_eq!(response.status(), axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(service.0.load(Ordering::SeqCst), 0);
}

fn put_team(bearer: &str, code_execution: bool) -> Request<Body> {
    let mut request = Request::put("/team")
        .header("authorization", format!("Bearer {bearer}"))
        .header("content-type", "application/json");
    if code_execution {
        request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
    }
    request.body(Body::from(r#"{"enabled":false}"#)).unwrap()
}

/// Only a team admin or owner reads and changes the team's account manager
/// setting; a member or someone on no team is refused before the service
/// (401, as the team-role extractor answers).
#[tokio::test]
async fn only_a_team_admin_reads_or_changes_the_team_setting() {
    for (bearer, reached) in [(ADMIN, true), (MEMBER, false), (NOBODY, false)] {
        for request in [get("/team", bearer), put_team(bearer, false)] {
            let service = Arc::new(Reached::default());
            let response = router(service.clone()).oneshot(request).await.unwrap();
            let expected = if reached {
                axum::http::StatusCode::CONFLICT
            } else {
                axum::http::StatusCode::UNAUTHORIZED
            };
            assert_eq!(response.status(), expected, "{bearer}");
            assert_eq!(
                service.0.load(Ordering::SeqCst),
                usize::from(reached),
                "{bearer}"
            );
        }
    }
}

#[tokio::test]
async fn a_program_cannot_change_the_team_setting() {
    for request in [
        put_team(&format!("agent:{ADMIN}"), false),
        put_team(ADMIN, true),
    ] {
        let service = Arc::new(Reached::default());
        let response = router(service.clone()).oneshot(request).await.unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::FORBIDDEN);
        assert_eq!(service.0.load(Ordering::SeqCst), 0);
    }
}

fn renew(credential: (&str, &str)) -> Request<Body> {
    let (header, value) = credential;
    Request::post(format!("/{}/renewal", Uuid::now_v7()))
        .header(header, value)
        .body(Body::empty())
        .unwrap()
}

/// Renewing keeps another account in this one: a program and the manager
/// never reach the service, and the core hears whether the person is in
/// their own session (it refuses anything else).
#[tokio::test]
async fn renewing_is_refused_to_programs_and_tells_the_core_the_sign_in() {
    let bearer = |token: String| ("authorization", format!("Bearer {token}"));
    for (who, (header, value)) in [
        (
            "the manager's key",
            ("x-macro-user-api-key", MANAGER_KEY.to_owned()),
        ),
        ("an agent run", bearer(format!("agent:{PERSON}"))),
        ("an owner routine run", bearer(format!("routine:{PERSON}"))),
    ] {
        let service = Arc::new(Reached::default());

        let response = router(service.clone())
            .oneshot(renew((header, &value)))
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::FORBIDDEN,
            "{who}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{who}");
    }

    for (who, (header, value), expected) in [
        (
            "a session",
            bearer(PERSON.to_owned()),
            CallerSignIn::PersonalSession,
        ),
        (
            "the person's API key",
            ("x-macro-user-api-key", OWN_KEY.to_owned()),
            CallerSignIn::Other,
        ),
    ] {
        let service = Arc::new(Reached::default());
        let response = router(service.clone())
            .oneshot(renew((header, &value)))
            .await
            .unwrap();
        assert_eq!(response.status(), axum::http::StatusCode::CONFLICT, "{who}");
        assert_eq!(service.sign_ins(), vec![expected], "{who}");
    }
}

#[tokio::test]
async fn a_rate_limited_request_is_429() {
    let response =
        AccountManagerApiError(AccountManagerError::RateLimited("slow down")).into_response();

    assert_eq!(response.status(), axum::http::StatusCode::TOO_MANY_REQUESTS);
}

/// The manager's key is refused everywhere here, the person's own key isn't.
#[tokio::test]
async fn a_manager_key_cannot_ask_but_the_persons_key_can() {
    let ask = |key: &str| {
        Request::post("/")
            .header("x-macro-user-api-key", key)
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"counterpartyId": "macro|agent2@example.com", "callerRole": "managed"}"#,
            ))
            .unwrap()
    };

    let service = Arc::new(Reached::default());
    let refused = router(service.clone())
        .oneshot(ask(MANAGER_KEY))
        .await
        .unwrap();
    assert_eq!(refused.status(), axum::http::StatusCode::FORBIDDEN);
    assert_eq!(service.0.load(Ordering::SeqCst), 0);

    let allowed = router(service.clone()).oneshot(ask(OWN_KEY)).await.unwrap();
    assert_eq!(allowed.status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(service.0.load(Ordering::SeqCst), 1);
}

fn agent_setting_requests(
    credential: (&'static str, String),
    code_execution: bool,
) -> Vec<(&'static str, Request<Body>)> {
    let uri = "/agents/macro%7Cagent@example.com";
    let mut put = Request::put(uri)
        .header(credential.0, credential.1.clone())
        .header("content-type", "application/json");
    if code_execution {
        put = put.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
    }
    vec![
        (
            "read",
            Request::get(uri)
                .header(credential.0, credential.1.clone())
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "change",
            put.body(Body::from(r#"{"multipleAccountManagement": true}"#))
                .unwrap(),
        ),
    ]
}

#[tokio::test]
async fn a_person_reaches_the_agent_setting() {
    for (route, request) in
        agent_setting_requests(("authorization", format!("Bearer {PERSON}")), false)
    {
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::CONFLICT,
            "{route}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 1, "{route}");
    }
}

/// Letting an agent manage many accounts or be managed is a person's call:
/// a program can't change it, and a manager's credential can't touch it.
#[tokio::test]
async fn a_program_or_a_manager_cannot_change_the_agent_setting() {
    for (who, credential, code_execution) in [
        (
            "an agent run",
            ("authorization", format!("Bearer agent:{PERSON}")),
            false,
        ),
        (
            "the code-mode runtime",
            ("authorization", format!("Bearer {PERSON}")),
            true,
        ),
        (
            "a manager credential",
            ("x-macro-user-api-key", MANAGER_KEY.to_owned()),
            false,
        ),
    ] {
        let (_, request) = agent_setting_requests(credential, code_execution)
            .into_iter()
            .find(|(route, _)| *route == "change")
            .unwrap();
        let service = Arc::new(Reached::default());

        let response = router(service.clone()).oneshot(request).await.unwrap();

        assert_eq!(
            response.status(),
            axum::http::StatusCode::FORBIDDEN,
            "{who}"
        );
        assert_eq!(service.0.load(Ordering::SeqCst), 0, "{who}");
    }
}

#[tokio::test]
async fn a_setting_in_use_is_a_conflict_that_says_what_to_revoke() {
    let response = AccountManagerApiError(AccountManagerError::InUse(
        "Revoke all but one of the grants it manages".to_owned(),
    ))
    .into_response();

    assert_eq!(response.status(), axum::http::StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Revoke all but one"));
}
