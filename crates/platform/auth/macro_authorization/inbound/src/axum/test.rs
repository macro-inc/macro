use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
};

use ::axum::{
    Json, Router,
    body::Body,
    extract::FromRef,
    http::{HeaderValue, Request, StatusCode},
    response::IntoResponse,
    routing::get,
};
use bot_id::BotId;
use http_body_util::BodyExt;
use rootcause::Report;
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use macro_authorization_core::models::AccountManagerCredential;
use macro_authorization_core::models::AccountManagerRequest;
use macro_authorization_core::models::AccountManagerVia;
use macro_authorization_core::models::AuthorizedUserApiKey;
use macro_authorization_core::models::BotActingUserClaims;
use macro_authorization_core::models::BotAuthentication;
use macro_authorization_core::models::BotScope;
use macro_authorization_core::models::InternalIdentityClaims;
use macro_authorization_core::models::MacroAuthorization;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::models::MacroUserAuthentication;
use macro_authorization_core::ports::MacroAuthorizationService;

const VALID_USER_ID: &str = "macro|valid@example.com";
const COOKIE_USER_ID: &str = "macro|cookie@example.com";
const QUERY_USER_ID: &str = "macro|query@example.com";
const BEARER_USER_ID: &str = "macro|bearer@example.com";
const OPTIONAL_USER_ID: &str = "macro|optional@example.com";
const STANDARD_INTERNAL_USER_ID: &str = "macro|standard-internal@example.com";
const LEGACY_INTERNAL_USER_ID: &str = "macro|legacy-internal@example.com";
const BOT_ACTING_USER_ID: &str = "macro|bot-acting@example.com";
const VALID_INTERNAL_KEY: &str = "valid-internal-key";
const BOT_ID: BotId = BotId::new_from_uuid(Uuid::from_u128(1));
const BOT_TOKEN_ID: Uuid = Uuid::from_u128(2);
const BOT_TEAM_ID: Uuid = Uuid::from_u128(3);
const ACCESS_TOKEN_COOKIE: &str = "macro-access-token";
const API_KEY_USER_ID: &str = "macro|api-key@example.com";
const VALID_USER_API_KEY: &str = "mak_valid";
const MANAGER_API_KEY: &str = "mak_manager";
/// A manager whose grant reaches only documents.
const DOCUMENTS_MANAGER_API_KEY: &str = "mak_manager_documents";
const AGENT_API_KEY: &str = "mak_agent";
const AGENT_USER_ID: &str = "macro|proof-1a2b3c@agents.macro.invalid";
/// The grant through which `AGENT_API_KEY` acts for `API_KEY_USER_ID`.
const DELEGATED_GRANT: Uuid = Uuid::from_u128(0x0193_b2a4_7c1e_7d3a_9f00_0000_0000_0001);
/// A grant `AGENT_API_KEY` also acts through, scoped to documents only.
const DELEGATED_DOCUMENTS_GRANT: Uuid = Uuid::from_u128(0x0193_b2a4_7c1e_7d3a_9f00_0000_0000_0002);
/// A Macro API token that signs an agent session's scope.
const SCOPED_JWT: &str = "scoped";

#[derive(Clone, Debug, Eq, PartialEq)]
enum AuthorizationCall {
    Jwt(String),
    UserApiKey(String),
    DelegatedUserApiKey(String, Uuid),
    Bot {
        token: String,
        bot_scope: BotScope,
        claims: Option<BotActingUserClaims>,
    },
    Internal {
        provided_key: String,
        claims: InternalIdentityClaims,
    },
}

#[derive(Clone, Default)]
struct FakeAuthorizationService {
    calls: Arc<Mutex<Vec<AuthorizationCall>>>,
    manager_requests: Arc<Mutex<Vec<AccountManagerRequest>>>,
}

impl FakeAuthorizationService {
    fn calls(&self) -> Vec<AuthorizationCall> {
        self.calls.lock().expect("calls lock poisoned").clone()
    }
}

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(AuthorizationCall::Jwt(jwt.to_string()));

        match jwt {
            "valid" => Ok(user_context(VALID_USER_ID, None)),
            "cookie" => Ok(user_context(COOKIE_USER_ID, None)),
            "query" => Ok(user_context(QUERY_USER_ID, None)),
            "bearer" => Ok(user_context(BEARER_USER_ID, None)),
            "optional" => Ok(user_context(OPTIONAL_USER_ID, None)),
            "organization" => Ok(user_context(VALID_USER_ID, Some(42))),
            "malformed-user" => Ok(user_context("not-a-macro-user-id", None)),
            "empty-user" => Ok(user_context("", None)),
            "expired" => Err(Report::new(MacroAuthorizationError::CredentialsExpired)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        if jwt == SCOPED_JWT {
            let mut credential = macro_authorization_core::models::ValidatedCredential::session(
                user_context(VALID_USER_ID, None),
            );
            credential.origin =
                macro_authorization_core::models::CredentialOrigin::ScopedMacroApiJwt;
            return Ok(credential);
        }
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }

    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(AuthorizationCall::UserApiKey(api_key.to_string()));

        match api_key {
            VALID_USER_API_KEY => Ok(AuthorizedUserApiKey {
                user_context: user_context(API_KEY_USER_ID, Some(42)),
                account_manager: None,
            }),
            MANAGER_API_KEY => Ok(AuthorizedUserApiKey {
                user_context: user_context(API_KEY_USER_ID, Some(42)),
                account_manager: Some(AccountManagerCredential {
                    grant_id: Uuid::nil(),
                    manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
                        .expect("valid Macro user id")
                        .into_owned(),
                    via: AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
            }),
            DOCUMENTS_MANAGER_API_KEY => Ok(AuthorizedUserApiKey {
                user_context: user_context(API_KEY_USER_ID, Some(42)),
                account_manager: Some(AccountManagerCredential {
                    grant_id: Uuid::nil(),
                    manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
                        .expect("valid Macro user id")
                        .into_owned(),
                    scopes: macro_authorization_core::models::ScopeSet::of(&[
                        macro_authorization_core::models::AccountManagerScope::Documents,
                    ]),
                    via: AccountManagerVia::LegacyKey,
                }),
            }),
            AGENT_API_KEY => Ok(AuthorizedUserApiKey {
                user_context: user_context(AGENT_USER_ID, Some(42)),
                account_manager: None,
            }),
            "mak_unavailable" => Err(Report::new(MacroAuthorizationError::Unavailable)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_delegated_user_api_key(
        &self,
        api_key: &str,
        grant_id: Uuid,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        self.calls.lock().expect("calls lock poisoned").push(
            AuthorizationCall::DelegatedUserApiKey(api_key.to_string(), grant_id),
        );

        let scopes = match (api_key, grant_id) {
            (AGENT_API_KEY, DELEGATED_GRANT) => macro_authorization_core::models::ScopeSet::ALL,
            (AGENT_API_KEY, DELEGATED_DOCUMENTS_GRANT) => {
                macro_authorization_core::models::ScopeSet::of(&[
                    macro_authorization_core::models::AccountManagerScope::Documents,
                ])
            }
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(AuthorizedUserApiKey {
            user_context: user_context(API_KEY_USER_ID, Some(42)),
            account_manager: Some(AccountManagerCredential {
                grant_id,
                manager_user_id: MacroUserIdStr::parse_from_str(AGENT_USER_ID)
                    .expect("valid Macro user id")
                    .into_owned(),
                via: AccountManagerVia::Delegated,
                scopes,
            }),
        })
    }

    fn record_account_manager_request(&self, request: AccountManagerRequest) {
        self.manager_requests
            .lock()
            .expect("manager requests lock poisoned")
            .push(request);
    }

    async fn authorize_bot(
        &self,
        token: &str,
        bot_scope: BotScope,
        claims: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(AuthorizationCall::Bot {
                token: token.to_owned(),
                bot_scope,
                claims: claims.clone(),
            });

        match token {
            "bot-bare" => Ok(bot_authentication(bot_scope, None)),
            "bot-acting" => Ok(bot_authentication(bot_scope, Some(BOT_ACTING_USER_ID))),
            "bot-expired" => Err(Report::new(MacroAuthorizationError::CredentialsExpired)),
            "bot-forbidden" => Err(Report::new(
                MacroAuthorizationError::ActingUserNotAuthorized,
            )),
            "bot-scope-forbidden" => {
                Err(Report::new(MacroAuthorizationError::BotScopeNotAuthorized))
            }
            "bot-unavailable" => Err(Report::new(MacroAuthorizationError::Unavailable)),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(AuthorizationCall::Internal {
                provided_key: provided_key.to_string(),
                claims: claims.clone(),
            });

        if provided_key != VALID_INTERNAL_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }

        let Some(user_id) = claims.user_id else {
            return Ok(None);
        };

        Ok(Some(UserContext {
            user_id,
            fusion_user_id: claims.fusion_user_id.unwrap_or_default(),
            permissions: None,
            organization_id: claims.organization_id,
        }))
    }
}

fn user_context(user_id: &str, organization_id: Option<i32>) -> UserContext {
    UserContext {
        user_id: user_id.to_string(),
        fusion_user_id: "fusion-user-id".to_string(),
        permissions: None,
        organization_id,
    }
}

fn bot_authentication(bot_scope: BotScope, acting_user_id: Option<&str>) -> BotAuthentication {
    BotAuthentication {
        bot_id: BOT_ID,
        token_id: BOT_TOKEN_ID,
        bot_scope,
        team_id: (bot_scope == BotScope::Team).then_some(BOT_TEAM_ID),
        acting_user: acting_user_id.map(|user_id| MacroUserAuthentication {
            origin: macro_authorization_core::models::CredentialOrigin::Bot,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: MacroUserIdStr::try_from(user_id.to_owned())
                .expect("valid bot acting user id"),
            user_context: user_context(user_id, Some(42)),
        }),
    }
}

#[derive(Clone)]
struct TestState {
    authorization: MacroAuthorizationState<FakeAuthorizationService>,
    _unrelated_state: &'static str,
}

impl FromRef<TestState> for MacroAuthorizationState<FakeAuthorizationService> {
    fn from_ref(state: &TestState) -> Self {
        state.authorization.clone()
    }
}

async fn required_handler(
    extractor: MacroAuthorizationExtractor<FakeAuthorizationService, UserOrInternal>,
) -> Json<Value> {
    let extractor = extractor.clone();
    let acting_entity = extractor.acting_entity().to_string();
    let authorization = &extractor.authorization;
    let variant = match authorization.caller {
        UserOrInternalCaller::User => "user",
        UserOrInternalCaller::Internal => "internal",
    };

    Json(json!({
        "authorization": {
            "variant": variant,
            "macro_user_id": authorization.user.macro_user_id.to_string(),
            "user_context": authorization.user.user_context,
        },
        "acting_entity": acting_entity,
        "macro_user_id": authorization.user.macro_user_id.to_string(),
        "user_context": authorization.user.user_context,
        "is_internal_access": authorization.caller == UserOrInternalCaller::Internal,
    }))
}

async fn optional_handler(
    extractor: OptionalMacroAuthorizationExtractor<FakeAuthorizationService, UserOrInternalService>,
) -> Json<Value> {
    let extractor = extractor.clone();
    let acting_entity = extractor
        .acting_entity()
        .map(|acting_entity| acting_entity.to_string());
    let authorization = extractor
        .authorization
        .as_ref()
        .map(user_or_internal_service_json);
    let acting_user = extractor
        .authorization
        .as_ref()
        .and_then(UserOrInternalServiceAuthorization::acting_user);

    Json(json!({
        "authorization": authorization,
        "acting_entity": acting_entity,
        "macro_user_id": acting_user.map(|user| user.macro_user_id.to_string()),
        "user_context": acting_user.map(|user| user.user_context.clone()).unwrap_or_default(),
        "is_internal_access": extractor
            .authorization
            .as_ref()
            .is_some_and(UserOrInternalServiceAuthorization::is_internal),
    }))
}

fn user_or_internal_service_json(authorization: &UserOrInternalServiceAuthorization) -> Value {
    let variant = if authorization.is_internal() {
        "internal"
    } else {
        "user"
    };
    let acting_user = authorization.acting_user();

    json!({
        "variant": variant,
        "macro_user_id": acting_user.map(|user| user.macro_user_id.to_string()),
        "user_context": acting_user.map(|user| &user.user_context),
    })
}

async fn user_handler(
    extractor: MacroAuthorizationExtractor<FakeAuthorizationService, UserOnly>,
) -> Json<Value> {
    let extractor = extractor.clone();
    let acting_entity = extractor.acting_entity().to_string();

    Json(json!({
        "acting_entity": acting_entity,
        "macro_user_id": extractor.authorization.macro_user_id.to_string(),
        "user_context": extractor.authorization.user_context,
        "origin": format!("{:?}", extractor.authorization.origin),
    }))
}

async fn internal_handler(
    extractor: MacroAuthorizationExtractor<FakeAuthorizationService, InternalOnly>,
) -> Json<Value> {
    let extractor = extractor.clone();
    Json(json!({
        "acting_entity": extractor.acting_entity().to_string(),
        "authorized": true,
    }))
}

async fn bot_handler(
    extractor: MacroAuthorizationExtractor<FakeAuthorizationService, BotOnly>,
) -> Json<Value> {
    let extractor = extractor.clone();
    let acting_entity = extractor.acting_entity().to_string();
    Json(bot_json(&extractor.authorization, &acting_entity))
}

async fn optional_bot_handler(
    extractor: OptionalMacroAuthorizationExtractor<FakeAuthorizationService, BotOnly>,
) -> Json<Value> {
    Json(
        extractor
            .authorization
            .map(|bot| bot_json(&bot, &bot.bot_id.to_string()))
            .unwrap_or(Value::Null),
    )
}

async fn policy_handler<Policy>(
    extractor: MacroAuthorizationExtractor<FakeAuthorizationService, Policy>,
) -> Json<Value>
where
    Policy: AuthorizationPolicy,
{
    Json(json!({ "acting_entity": extractor.acting_entity().to_string() }))
}

async fn optional_policy_handler<Policy>(
    extractor: OptionalMacroAuthorizationExtractor<FakeAuthorizationService, Policy>,
) -> Json<Value>
where
    Policy: AuthorizationPolicy,
{
    Json(json!({
        "acting_entity": extractor
            .acting_entity()
            .map(|acting_entity| acting_entity.to_string()),
    }))
}

fn bot_json(bot: &BotAuthentication, acting_entity: &str) -> Value {
    json!({
        "acting_entity": acting_entity,
        "bot_id": bot.bot_id.to_string(),
        "token_id": bot.token_id.to_string(),
        "bot_scope": bot.bot_scope.as_str(),
        "team_id": bot.team_id.map(|team_id| team_id.to_string()),
        "acting_user_id": bot
            .acting_user
            .as_ref()
            .map(|user| user.macro_user_id.to_string()),
    })
}

fn test_router() -> (Router, FakeAuthorizationService) {
    let service = FakeAuthorizationService::default();
    let state = TestState {
        authorization: MacroAuthorizationState::new(Arc::new(service.clone())),
        _unrelated_state: "composite state",
    };
    let router = Router::new()
        .route("/required", get(required_handler))
        .route("/optional", get(optional_handler))
        .route("/user", get(user_handler))
        // Routes at SDK paths, for account manager scopes: a base route, a
        // document route, and a mail route under a nested router, whose
        // handler sees the path without the prefix.
        .route("/user/me", get(user_handler))
        .route("/documents/{id}", get(policy_handler::<UserOrInternal>))
        .route(
            "/documents/{id}/optional",
            get(optional_policy_handler::<AnyPrincipal>),
        )
        .nest(
            "/email",
            Router::new().route("/threads/{id}", get(policy_handler::<UserOrInternal>)),
        )
        .route("/internal", get(internal_handler))
        .route("/bot", get(bot_handler))
        .route("/optional-bot", get(optional_bot_handler))
        .route(
            "/required/user-or-internal",
            get(policy_handler::<UserOrInternal>),
        )
        .route(
            "/required/account-holder",
            get(policy_handler::<AccountHolderOrInternal>),
        )
        .route(
            "/required/user-or-internal-service",
            get(policy_handler::<UserOrInternalService>),
        )
        .route("/required/acting-user", get(policy_handler::<ActingUser>))
        .route(
            "/required/not-manager",
            get(policy_handler::<NotAccountManager<UserOrInternal>>),
        )
        .route(
            "/optional/not-manager",
            get(optional_policy_handler::<NotAccountManager<ActingUser>>),
        )
        .route("/required/user-only", get(policy_handler::<UserOnly>))
        .route("/required/user-or-bot", get(policy_handler::<UserOrBot>))
        .route("/required/bot-only", get(policy_handler::<BotOnly>))
        .route(
            "/required/internal-only",
            get(policy_handler::<InternalOnly>),
        )
        .route(
            "/required/any-principal",
            get(policy_handler::<AnyPrincipal>),
        )
        .route(
            "/optional/user-or-internal",
            get(optional_policy_handler::<UserOrInternal>),
        )
        .route(
            "/optional/user-or-internal-service",
            get(optional_policy_handler::<UserOrInternalService>),
        )
        .route(
            "/optional/acting-user",
            get(optional_policy_handler::<ActingUser>),
        )
        .route(
            "/optional/user-only",
            get(optional_policy_handler::<UserOnly>),
        )
        .route(
            "/optional/user-or-bot",
            get(optional_policy_handler::<UserOrBot>),
        )
        .route(
            "/optional/bot-only",
            get(optional_policy_handler::<BotOnly>),
        )
        .route(
            "/optional/internal-only",
            get(optional_policy_handler::<InternalOnly>),
        )
        .route(
            "/optional/any-principal",
            get(optional_policy_handler::<AnyPrincipal>),
        )
        .with_state(state);

    (router, service)
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&body).expect("response should contain JSON");

    (status, body)
}

fn request(path: &str) -> ::axum::http::request::Builder {
    Request::get(path)
}

fn bot_request(path: &str, token: &str) -> ::axum::http::request::Builder {
    request(path)
        .header(BOT_TOKEN_HEADER, token)
        .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
}

fn user_api_key_request(path: &str, key: &str) -> ::axum::http::request::Builder {
    request(path).header(USER_API_KEY_HEADER, key)
}

fn empty_body(request: ::axum::http::request::Builder) -> Request<Body> {
    request.body(Body::empty()).unwrap()
}

fn assert_clone_without_service_clone<T: Clone>() {}

fn assert_display_and_error<T: std::fmt::Display + std::error::Error>() {}

#[test]
fn rejection_is_displayable_error_with_client_safe_message() {
    assert_display_and_error::<MacroAuthorizationRejection>();

    let rejection = MacroAuthorizationRejection {
        status: StatusCode::INTERNAL_SERVER_ERROR,
        message: Cow::Borrowed("client-safe message"),
        account_manager_scope: None,
    };

    assert_eq!(rejection.to_string(), "client-safe message");
}

#[tokio::test]
async fn rejection_response_preserves_status_and_cow_message() {
    let cases = [
        MacroAuthorizationRejection {
            status: StatusCode::IM_A_TEAPOT,
            message: Cow::Borrowed("borrowed message"),
            account_manager_scope: None,
        },
        MacroAuthorizationRejection {
            status: StatusCode::FORBIDDEN,
            message: Cow::Owned("owned message".to_string()),
            account_manager_scope: None,
        },
    ];

    for rejection in cases {
        let expected_status = rejection.status;
        let expected_body = format!(r#"{{"message":"{}"}}"#, rejection.message);
        let response = rejection.into_response();
        let status = response.status();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("rejection response body should be readable")
            .to_bytes();

        assert_eq!(status, expected_status);
        assert_eq!(body.as_ref(), expected_body.as_bytes());
    }
}

#[test]
fn state_and_extractors_are_clone_without_requiring_service_clone() {
    struct NotClone;

    assert_clone_without_service_clone::<MacroAuthorizationState<NotClone>>();
    assert_clone_without_service_clone::<MacroAuthorizationExtractor<NotClone, AnyPrincipal>>();
    assert_clone_without_service_clone::<OptionalMacroAuthorizationExtractor<NotClone, AnyPrincipal>>(
    );
}

#[tokio::test]
async fn extractors_report_the_authenticating_entity() {
    let (router, _service) = test_router();
    let requests = [
        (
            empty_body(request("/required").header("authorization", "Bearer valid")),
            Some(VALID_USER_ID.to_string()),
        ),
        (
            empty_body(bot_request("/required/acting-user", "bot-acting")),
            Some(BOT_ID.to_string()),
        ),
        (
            empty_body(
                request("/required")
                    .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
                    .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID),
            ),
            Some("internal".to_string()),
        ),
        (
            empty_body(request("/optional").header("authorization", "Bearer optional")),
            Some(OPTIONAL_USER_ID.to_string()),
        ),
        (
            empty_body(bot_request("/optional/any-principal", "bot-bare")),
            Some(BOT_ID.to_string()),
        ),
        (
            empty_body(request("/optional").header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)),
            Some("internal".to_string()),
        ),
        (empty_body(request("/optional")), None),
        (
            empty_body(request("/user").header("authorization", "Bearer valid")),
            Some(VALID_USER_ID.to_string()),
        ),
        (
            empty_body(bot_request("/bot", "bot-bare")),
            Some(BOT_ID.to_string()),
        ),
        (
            empty_body(request("/internal").header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)),
            Some("internal".to_string()),
        ),
    ];

    for (request, expected) in requests {
        let (status, body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body["acting_entity"],
            expected.map(Value::String).unwrap_or(Value::Null)
        );
    }
}

#[allow(deprecated)]
#[tokio::test]
async fn internal_accepts_standard_and_legacy_api_keys_without_identity_headers() {
    let (router, service) = test_router();

    for header in [INTERNAL_API_KEY_HEADER, LEGACY_DSS_INTERNAL_API_KEY_HEADER] {
        let request = empty_body(request("/internal").header(header, VALID_INTERNAL_KEY));
        let (status, body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({ "acting_entity": "internal", "authorized": true })
        );
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Internal {
                provided_key: VALID_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            },
            AuthorizationCall::Internal {
                provided_key: VALID_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            },
        ]
    );
}

#[tokio::test]
async fn internal_forwards_identity_headers_to_create_user_context() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/internal")
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
            .header(INTERNAL_MACRO_ORGANIZATION_ID_HEADER, "42")
            .header(INTERNAL_FUSIONAUTH_USER_ID_HEADER, "fusion-user"),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({ "acting_entity": "internal", "authorized": true })
    );
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims {
                user_id: Some(STANDARD_INTERNAL_USER_ID.to_string()),
                fusion_user_id: Some("fusion-user".to_string()),
                organization_id: Some(42),
            },
        }]
    );
}

#[tokio::test]
async fn internal_only_requires_credentials_and_forbids_valid_user_credentials() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(request("/internal"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));

    let user_request = empty_body(request("/internal").header("authorization", "Bearer valid"));
    let (status, body) = send(&router, user_request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));

    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("valid".to_string())]
    );
}

#[tokio::test]
async fn internal_rejects_invalid_api_key() {
    let (router, service) = test_router();
    let request = empty_body(request("/internal").header(INTERNAL_API_KEY_HEADER, "invalid"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: "invalid".to_string(),
            claims: InternalIdentityClaims::default(),
        }]
    );
}

#[tokio::test]
async fn user_accepts_query_bearer_and_cookie_credentials() {
    let (router, service) = test_router();
    let requests = [
        (
            empty_body(request("/user?macro-api-token=query")),
            QUERY_USER_ID,
        ),
        (
            empty_body(request("/user").header("authorization", "Bearer bearer")),
            BEARER_USER_ID,
        ),
        (
            empty_body(request("/user").header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie"))),
            COOKIE_USER_ID,
        ),
    ];

    for (request, expected_user_id) in requests {
        let (status, body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["macro_user_id"], expected_user_id);
        assert_eq!(body["user_context"]["user_id"], expected_user_id);
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Jwt("query".to_string()),
            AuthorizationCall::Jwt("bearer".to_string()),
            AuthorizationCall::Jwt("cookie".to_string()),
        ]
    );
}

#[tokio::test]
async fn user_rejects_missing_and_invalid_user_credentials() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(request("/user"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));

    let (status, body) = send(
        &router,
        empty_body(request("/user").header("authorization", "Bearer expired")),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "jwt expired" }));

    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("expired".to_string())]
    );
}

/// Records the level of every event emitted while installed.
#[derive(Clone, Default)]
struct EventLevels(Arc<Mutex<Vec<tracing::Level>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for EventLevels {
    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _context: tracing_subscriber::layer::Context<'_, S>,
    ) {
        self.0
            .lock()
            .expect("levels lock poisoned")
            .push(*event.metadata().level());
    }
}

#[tokio::test]
async fn authorization_failures_log_at_the_level_of_their_cause() {
    use tracing::Level;
    use tracing_subscriber::layer::SubscriberExt;

    async fn check(request: Request<Body>, expected: Level) {
        let (router, _service) = test_router();
        let levels = EventLevels::default();
        let _guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(levels.clone()));

        send(&router, request).await;

        assert_eq!(*levels.0.lock().expect("levels lock poisoned"), [expected]);
    }

    check(
        empty_body(request("/user").header("authorization", "Bearer expired")),
        Level::INFO,
    )
    .await;
    check(
        empty_body(request("/user").header("authorization", "Bearer invalid")),
        Level::WARN,
    )
    .await;
    check(
        empty_body(request("/internal").header(INTERNAL_API_KEY_HEADER, "invalid")),
        Level::WARN,
    )
    .await;
    check(
        empty_body(bot_request("/bot", "bot-forbidden")),
        Level::WARN,
    )
    .await;
    check(
        empty_body(bot_request("/bot", "bot-unavailable")),
        Level::ERROR,
    )
    .await;
    check(
        empty_body(user_api_key_request("/required", "mak_unavailable")),
        Level::ERROR,
    )
    .await;
}

#[tokio::test]
async fn required_extracts_valid_bearer_and_preserves_organization() {
    let (router, service) = test_router();
    let request = empty_body(request("/required").header("authorization", "Bearer organization"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"]["variant"], "user");
    assert_eq!(
        body["authorization"]["macro_user_id"],
        body["macro_user_id"]
    );
    assert_eq!(body["authorization"]["user_context"], body["user_context"]);
    assert_eq!(body["macro_user_id"], VALID_USER_ID);
    assert_eq!(body["user_context"]["organization_id"], 42);
    assert_eq!(body["is_internal_access"], false);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("organization".to_string())]
    );
}

#[tokio::test]
async fn required_extracts_valid_cookie() {
    let (router, service) = test_router();
    let request =
        empty_body(request("/required").header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], COOKIE_USER_ID);
    assert_eq!(body["is_internal_access"], false);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("cookie".to_string())]
    );
}

#[tokio::test]
async fn required_rejects_missing_credentials() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(request("/required"))).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn optional_returns_default_context_for_missing_credentials() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(request("/optional"))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"], Value::Null);
    assert_eq!(body["macro_user_id"], Value::Null);
    assert_eq!(body["user_context"]["user_id"], "");
    assert_eq!(body["user_context"]["fusion_user_id"], "");
    assert_eq!(body["user_context"]["organization_id"], Value::Null);
    assert_eq!(body["user_context"]["permissions"], Value::Null);
    assert_eq!(body["is_internal_access"], false);
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn required_rejects_invalid_credentials() {
    let (router, service) = test_router();
    let request = empty_body(request("/required").header("authorization", "Bearer invalid"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("invalid".to_string())]
    );
}

#[tokio::test]
async fn optional_rejects_supplied_invalid_credentials() {
    let (router, service) = test_router();
    let request = empty_body(request("/optional").header("authorization", "Bearer invalid"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("invalid".to_string())]
    );
}

/// A session cookie that can't be read, or doesn't verify however long it
/// is, is refused where a request may be anonymous: it is a credential
/// that fails, never a signed-out caller.
#[tokio::test]
async fn optional_rejects_a_junk_session_cookie() {
    let (router, service) = test_router();
    let upper = ACCESS_TOKEN_COOKIE.to_ascii_uppercase();
    let oversized = "a".repeat(32 * 1024);
    for cookie in [
        format!("{upper}=cookie"),
        ACCESS_TOKEN_COOKIE.to_owned(),
        format!("{ACCESS_TOKEN_COOKIE}=%FF"),
        format!("{ACCESS_TOKEN_COOKIE}="),
        format!("{ACCESS_TOKEN_COOKIE}={oversized}"),
    ] {
        let (status, body) = send(
            &router,
            empty_body(request("/optional").header("cookie", &cookie)),
        )
        .await;

        assert_eq!(status, StatusCode::UNAUTHORIZED, "{cookie:.40}");
        assert_eq!(body, json!({ "message": "unauthorized" }));
    }
    // The unreadable ones never reach the service; the readable ones fail it.
    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Jwt(String::new()),
            AuthorizationCall::Jwt(oversized),
        ]
    );

    // Other cookies are still no credential.
    let (status, body) = send(
        &router,
        empty_body(request("/optional").header("cookie", "theme=dark; macro-refresh-token=x")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"], Value::Null);
}

#[tokio::test]
async fn required_and_optional_reject_expired_credentials() {
    let (router, service) = test_router();

    for path in ["/required", "/optional"] {
        let request = empty_body(request(path).header("authorization", "Bearer expired"));
        let (status, body) = send(&router, request).await;

        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, json!({ "message": "jwt expired" }));
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Jwt("expired".to_string()),
            AuthorizationCall::Jwt("expired".to_string()),
        ]
    );
}

#[tokio::test]
async fn required_rejects_malformed_user_id() {
    let (router, service) = test_router();
    let request = empty_body(request("/required").header("authorization", "Bearer malformed-user"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "invalid user id" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("malformed-user".to_string())]
    );
}

#[tokio::test]
async fn optional_rejects_empty_user_id_from_authorized_context() {
    let (router, service) = test_router();
    let request = empty_body(request("/optional").header("authorization", "Bearer empty-user"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "invalid user id" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("empty-user".to_string())]
    );
}

#[tokio::test]
async fn optional_returns_authenticated_output() {
    let (router, service) = test_router();
    let request = empty_body(request("/optional").header("authorization", "Bearer optional"));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"]["variant"], "user");
    assert_eq!(
        body["authorization"]["macro_user_id"],
        body["macro_user_id"]
    );
    assert_eq!(body["authorization"]["user_context"], body["user_context"]);
    assert_eq!(body["macro_user_id"], OPTIONAL_USER_ID);
    assert_eq!(body["user_context"]["user_id"], OPTIONAL_USER_ID);
    assert_eq!(body["user_context"]["fusion_user_id"], "fusion-user-id");
    assert_eq!(body["is_internal_access"], false);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("optional".to_string())]
    );
}

#[tokio::test]
async fn standard_internal_headers_authorize_matching_claims() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
            .header(INTERNAL_MACRO_ORGANIZATION_ID_HEADER, "42")
            .header(INTERNAL_FUSIONAUTH_USER_ID_HEADER, "standard-fusion-id"),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"]["variant"], "internal");
    assert_eq!(
        body["authorization"]["macro_user_id"],
        body["macro_user_id"]
    );
    assert_eq!(body["authorization"]["user_context"], body["user_context"]);
    assert_eq!(body["macro_user_id"], STANDARD_INTERNAL_USER_ID);
    assert_eq!(body["user_context"]["fusion_user_id"], "standard-fusion-id");
    assert_eq!(body["user_context"]["organization_id"], 42);
    assert_eq!(body["is_internal_access"], true);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims {
                user_id: Some(STANDARD_INTERNAL_USER_ID.to_string()),
                fusion_user_id: Some("standard-fusion-id".to_string()),
                organization_id: Some(42),
            },
        }]
    );
}

#[allow(deprecated)]
#[tokio::test]
async fn legacy_dss_headers_authorize_matching_claims() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(
                LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER,
                LEGACY_INTERNAL_USER_ID,
            ),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], LEGACY_INTERNAL_USER_ID);
    assert_eq!(body["user_context"]["fusion_user_id"], "");
    assert_eq!(body["user_context"]["organization_id"], Value::Null);
    assert_eq!(body["is_internal_access"], true);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims {
                user_id: Some(LEGACY_INTERNAL_USER_ID.to_string()),
                ..InternalIdentityClaims::default()
            },
        }]
    );
}

#[allow(deprecated)]
#[tokio::test]
async fn internal_identity_headers_are_not_mixed_between_conventions() {
    let (router, service) = test_router();

    let standard_request = empty_body(
        request("/optional")
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(
                LEGACY_DSS_INTERNAL_MACRO_USER_ID_HEADER,
                LEGACY_INTERNAL_USER_ID,
            ),
    );
    let (status, body) = send(&router, standard_request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], Value::Null);
    assert_eq!(body["is_internal_access"], true);

    let legacy_request = empty_body(
        request("/optional")
            .header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
            .header(INTERNAL_MACRO_ORGANIZATION_ID_HEADER, "42")
            .header(INTERNAL_FUSIONAUTH_USER_ID_HEADER, "standard-fusion-id"),
    );
    let (status, body) = send(&router, legacy_request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], Value::Null);
    assert_eq!(body["is_internal_access"], true);

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Internal {
                provided_key: VALID_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            },
            AuthorizationCall::Internal {
                provided_key: VALID_INTERNAL_KEY.to_string(),
                claims: InternalIdentityClaims::default(),
            },
        ]
    );
}

#[tokio::test]
async fn identityless_internal_request_is_rejected_by_required_extractor() {
    let (router, service) = test_router();
    let request =
        empty_body(request("/required").header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims::default(),
        }]
    );
}

#[tokio::test]
async fn identityless_internal_request_is_preserved_by_optional_extractor() {
    let (router, service) = test_router();
    let request =
        empty_body(request("/optional").header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY));

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["authorization"]["variant"], "internal");
    assert_eq!(body["authorization"]["macro_user_id"], Value::Null);
    assert_eq!(body["authorization"]["user_context"], Value::Null);
    assert_eq!(body["macro_user_id"], Value::Null);
    assert_eq!(body["user_context"]["user_id"], "");
    assert_eq!(body["user_context"]["fusion_user_id"], "");
    assert_eq!(body["user_context"]["organization_id"], Value::Null);
    assert_eq!(body["user_context"]["permissions"], Value::Null);
    assert_eq!(body["is_internal_access"], true);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims::default(),
        }]
    );
}

#[tokio::test]
async fn malformed_internal_organization_is_ignored() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID)
            .header(INTERNAL_MACRO_ORGANIZATION_ID_HEADER, "not-an-integer"),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], STANDARD_INTERNAL_USER_ID);
    assert_eq!(body["user_context"]["organization_id"], Value::Null);
    assert_eq!(body["is_internal_access"], true);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: VALID_INTERNAL_KEY.to_string(),
            claims: InternalIdentityClaims {
                user_id: Some(STANDARD_INTERNAL_USER_ID.to_string()),
                ..InternalIdentityClaims::default()
            },
        }]
    );
}

#[test]
fn bot_header_constants_use_the_resolved_names() {
    assert_eq!(BOT_TOKEN_HEADER, "x-macro-bot-token");
    assert_eq!(BOT_SCOPE_HEADER, "x-macro-bot-scope");
    assert_eq!(
        BOT_FOR_MACRO_USER_ID_HEADER,
        "x-macro-bot-for-macro-user-id"
    );
    assert_eq!(
        BOT_FOR_FUSIONAUTH_USER_ID_HEADER,
        "x-macro-bot-for-fusionauth-user-id"
    );
    assert_eq!(
        BOT_FOR_ORGANIZATION_ID_HEADER,
        "x-macro-bot-for-organization-id"
    );
}

#[test]
fn user_api_key_header_constant_uses_the_resolved_name() {
    assert_eq!(USER_API_KEY_HEADER, "x-macro-user-api-key");
}

#[tokio::test]
async fn user_api_key_authenticates_as_the_user() {
    let (router, service) = test_router();

    for path in ["/user", "/required", "/required/user-only"] {
        let (status, body) = send(
            &router,
            empty_body(user_api_key_request(path, VALID_USER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "path {path}");
        assert_eq!(body["acting_entity"], API_KEY_USER_ID);
        if path == "/user" {
            assert_eq!(body["origin"], "UserApiKey");
        }
        if path != "/required/user-only" {
            assert_eq!(body["macro_user_id"], API_KEY_USER_ID);
        }
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::UserApiKey(VALID_USER_API_KEY.to_string()),
            AuthorizationCall::UserApiKey(VALID_USER_API_KEY.to_string()),
            AuthorizationCall::UserApiKey(VALID_USER_API_KEY.to_string()),
        ]
    );
}

#[tokio::test]
async fn a_manager_credential_is_refused_only_where_the_account_holder_is_required() {
    let (router, _) = test_router();

    let (status, _) = send(
        &router,
        empty_body(user_api_key_request(
            "/required/account-holder",
            MANAGER_API_KEY,
        )),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/documents/doc-1", MANAGER_API_KEY)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["acting_entity"], API_KEY_USER_ID);

    let (status, _) = send(
        &router,
        empty_body(user_api_key_request(
            "/required/account-holder",
            VALID_USER_API_KEY,
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

/// `NotAccountManager` refuses a manager's credential with the refusal that
/// says why, and serves the account holder's session and own API key, bots
/// and internal callers as the wrapped policy does.
#[tokio::test]
async fn not_account_manager_refuses_only_a_manager_credential() {
    let (router, _) = test_router();

    for path in ["/required/not-manager", "/optional/not-manager"] {
        let (status, body) = send(
            &router,
            empty_body(user_api_key_request(path, MANAGER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        // The scope catalog refuses a route the SDK doesn't make before the
        // policy runs, so these test-only routes may answer with its refusal.
        assert!(
            body == json!({ "message": ACCOUNT_MANAGER_REFUSAL })
                || body == json!({ "message": crate::ACCOUNT_MANAGER_NEVER_REFUSAL }),
            "{path}: {body}"
        );

        let (status, body) = send(
            &router,
            empty_body(user_api_key_request(path, VALID_USER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(body["acting_entity"], API_KEY_USER_ID, "{path}");

        let (status, body) = send(
            &router,
            empty_body(request(path).header("authorization", "Bearer valid")),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(body["acting_entity"], VALID_USER_ID, "{path}");
    }

    let (status, _) = send(
        &router,
        empty_body(bot_request("/optional/not-manager", "bot-acting")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn refuse_account_manager_reads_the_credential_origin() {
    let manager = AccountManagerCredential {
        grant_id: Uuid::nil(),
        manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
            .expect("valid Macro user id")
            .into_owned(),
        via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
        scopes: macro_authorization_core::models::ScopeSet::ALL,
    };
    let user = |origin| MacroUserAuthentication {
        origin,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id: MacroUserIdStr::parse_from_str(VALID_USER_ID)
            .expect("valid Macro user id")
            .into_owned(),
        user_context: user_context(VALID_USER_ID, None),
    };

    let refused = refuse_account_manager(&user(CredentialOrigin::AccountManager(manager)))
        .expect_err("a manager credential is refused");
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.message, ACCOUNT_MANAGER_REFUSAL);
    for origin in [
        CredentialOrigin::Session,
        CredentialOrigin::MacroApiJwt,
        CredentialOrigin::ScopedMacroApiJwt,
        CredentialOrigin::UserApiKey,
        CredentialOrigin::Internal,
    ] {
        assert!(
            refuse_account_manager(&user(origin.clone())).is_ok(),
            "{origin:?}"
        );
    }
}

#[tokio::test]
async fn a_scoped_agent_run_is_refused_only_where_the_account_holder_is_required() {
    let (router, _) = test_router();
    let scoped = |path: &str| {
        empty_body(request(path).header("authorization", format!("Bearer {SCOPED_JWT}")))
    };

    let (status, body) = send(&router, scoped("/required/account-holder")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));

    let (status, body) = send(&router, scoped("/required/user-or-internal")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["acting_entity"], VALID_USER_ID);
}

#[tokio::test]
async fn user_api_key_is_forbidden_for_bot_and_internal_only_policies() {
    let (router, service) = test_router();

    for path in ["/required/bot-only", "/required/internal-only"] {
        let (status, body) = send(
            &router,
            empty_body(user_api_key_request(path, VALID_USER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "path {path}");
        assert_eq!(body, json!({ "message": "forbidden" }));
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::UserApiKey(VALID_USER_API_KEY.to_string()),
            AuthorizationCall::UserApiKey(VALID_USER_API_KEY.to_string()),
        ]
    );
}

#[tokio::test]
async fn invalid_user_api_key_is_unauthorized() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/required", "mak_invalid")),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::UserApiKey("mak_invalid".to_string())]
    );
}

#[tokio::test]
async fn unavailable_user_api_key_lookup_is_internal_server_error() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/required", "mak_unavailable")),
    )
    .await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body, json!({ "message": "internal server error" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::UserApiKey("mak_unavailable".to_string())]
    );
}

#[tokio::test]
async fn empty_user_api_key_header_is_unauthorized_without_a_service_call() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/required", "   ")),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn user_api_key_combined_with_other_explicit_credentials_is_ambiguous() {
    let (router, service) = test_router();
    let requests = [
        empty_body(
            user_api_key_request("/required", VALID_USER_API_KEY)
                .header("authorization", "Bearer valid"),
        ),
        empty_body(
            bot_request("/required", "bot-acting").header(USER_API_KEY_HEADER, VALID_USER_API_KEY),
        ),
        empty_body(
            request("/required")
                .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
                .header(USER_API_KEY_HEADER, VALID_USER_API_KEY),
        ),
        empty_body(
            request("/required?macro-api-token=query")
                .header(USER_API_KEY_HEADER, VALID_USER_API_KEY),
        ),
    ];

    for request in requests {
        let (status, body) = send(&router, request).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "message": "conflicting_credentials" }));
    }

    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn optional_extractor_rejects_an_invalid_user_api_key() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/optional", "mak_invalid")),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::UserApiKey("mak_invalid".to_string())]
    );
}

#[tokio::test]
async fn optional_extractor_accepts_a_valid_user_api_key() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(user_api_key_request("/optional", VALID_USER_API_KEY)),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], API_KEY_USER_ID);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::UserApiKey(
            VALID_USER_API_KEY.to_string()
        )]
    );
}

#[tokio::test]
async fn acting_user_and_any_principal_accept_bot_with_verified_acting_user() {
    let (router, service) = test_router();

    for path in ["/required/acting-user", "/optional/any-principal"] {
        let request = empty_body(
            bot_request(path, "bot-acting")
                .header(BOT_FOR_MACRO_USER_ID_HEADER, BOT_ACTING_USER_ID)
                .header(BOT_FOR_FUSIONAUTH_USER_ID_HEADER, "fusion-claimed")
                .header(BOT_FOR_ORGANIZATION_ID_HEADER, "42"),
        );
        let (status, body) = send(&router, request).await;

        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["acting_entity"], BOT_ID.to_string());
    }

    let claims = Some(BotActingUserClaims {
        user_id: Some(BOT_ACTING_USER_ID.to_owned()),
        fusion_user_id: Some("fusion-claimed".to_owned()),
        organization_id: Some(42),
    });
    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Bot {
                token: "bot-acting".to_owned(),
                bot_scope: BotScope::User,
                claims: claims.clone(),
            },
            AuthorizationCall::Bot {
                token: "bot-acting".to_owned(),
                bot_scope: BotScope::User,
                claims,
            },
        ]
    );
}

#[tokio::test]
async fn bare_bot_is_forbidden_by_no_bot_policies_and_accepted_by_bot_only() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(bot_request("/required", "bot-bare"))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));

    let (status, body) = send(&router, empty_body(bot_request("/optional", "bot-bare"))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));

    for path in ["/bot", "/optional-bot"] {
        let (status, body) = send(&router, empty_body(bot_request(path, "bot-bare"))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["bot_id"], BOT_ID.to_string());
        assert_eq!(body["token_id"], BOT_TOKEN_ID.to_string());
        assert_eq!(body["bot_scope"], BotScope::User.as_str());
        assert_eq!(body["team_id"], Value::Null);
        assert_eq!(body["acting_user_id"], Value::Null);
    }

    assert_eq!(
        service.calls(),
        vec![
            AuthorizationCall::Bot {
                token: "bot-bare".to_owned(),
                bot_scope: BotScope::User,
                claims: None,
            };
            4
        ]
    );
}

#[tokio::test]
async fn bot_scope_is_required_and_must_be_user_or_team() {
    let (router, service) = test_router();

    for request in [
        request("/bot").header(BOT_TOKEN_HEADER, "bot-bare"),
        request("/bot")
            .header(BOT_TOKEN_HEADER, "bot-bare")
            .header(BOT_SCOPE_HEADER, ""),
        request("/bot")
            .header(BOT_TOKEN_HEADER, "bot-bare")
            .header(BOT_SCOPE_HEADER, "organization"),
    ] {
        let (status, body) = send(&router, empty_body(request)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "message": "invalid bot scope" }));
    }

    let malformed_scope = HeaderValue::from_bytes(b"\xff").unwrap();
    let request = empty_body(
        request("/bot")
            .header(BOT_TOKEN_HEADER, "bot-bare")
            .header(BOT_SCOPE_HEADER, malformed_scope),
    );
    let (status, body) = send(&router, request).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({ "message": "invalid bot scope" }));
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn team_bot_scope_is_forwarded_and_returned() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/bot")
            .header(BOT_TOKEN_HEADER, "bot-bare")
            .header(BOT_SCOPE_HEADER, BotScope::Team.as_str()),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["bot_scope"], BotScope::Team.as_str());
    assert_eq!(body["team_id"], BOT_TEAM_ID.to_string());
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Bot {
            token: "bot-bare".to_owned(),
            bot_scope: BotScope::Team,
            claims: None,
        }]
    );
}

#[tokio::test]
async fn missing_malformed_and_blank_bot_tokens_follow_required_and_optional_contracts() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(request("/bot"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));

    let (status, body) = send(&router, empty_body(request("/optional-bot"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, Value::Null);

    for path in ["/required", "/optional", "/bot", "/optional-bot"] {
        let malformed_token = HeaderValue::from_bytes(b"\xff").unwrap();
        let (status, body) = send(
            &router,
            empty_body(
                request(path)
                    .header(BOT_TOKEN_HEADER, malformed_token)
                    .header(BOT_SCOPE_HEADER, BotScope::User.as_str()),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body, json!({ "message": "unauthorized" }));

        for blank_token in ["", "   "] {
            let (status, body) = send(&router, empty_body(bot_request(path, blank_token))).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            assert_eq!(body, json!({ "message": "unauthorized" }));
        }
    }

    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn bot_authorization_errors_have_generic_status_specific_responses() {
    let (router, service) = test_router();

    for token in ["bot-invalid", "bot-expired", "bot-revoked"] {
        for path in ["/required", "/optional", "/bot", "/optional-bot"] {
            let (status, body) = send(&router, empty_body(bot_request(path, token))).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
            assert_eq!(body, json!({ "message": "unauthorized" }));
        }
    }

    for path in ["/required", "/optional", "/bot", "/optional-bot"] {
        for token in ["bot-forbidden", "bot-scope-forbidden"] {
            let (status, body) = send(&router, empty_body(bot_request(path, token))).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(body, json!({ "message": "forbidden" }));
        }

        let (status, body) = send(&router, empty_body(bot_request(path, "bot-unavailable"))).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body, json!({ "message": "internal server error" }));
    }

    assert_eq!(service.calls().len(), 24);
    assert!(
        service
            .calls()
            .iter()
            .all(|call| matches!(call, AuthorizationCall::Bot { .. }))
    );
}

#[tokio::test]
async fn bot_claim_headers_are_strictly_parsed_before_authorization() {
    let (router, service) = test_router();
    let malformed_header = HeaderValue::from_bytes(b"\xff").unwrap();

    for header in [
        BOT_FOR_MACRO_USER_ID_HEADER,
        BOT_FOR_FUSIONAUTH_USER_ID_HEADER,
        BOT_FOR_ORGANIZATION_ID_HEADER,
    ] {
        let (status, body) = send(
            &router,
            empty_body(bot_request("/bot", "bot-acting").header(header, malformed_header.clone())),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "message": "invalid bot claims" }));
    }

    for organization_id in ["not-an-integer", "", "2147483648"] {
        let (status, body) = send(
            &router,
            empty_body(
                bot_request("/bot", "bot-acting")
                    .header(BOT_FOR_ORGANIZATION_ID_HEADER, organization_id),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, json!({ "message": "invalid bot claims" }));
    }

    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn bot_claims_without_a_user_identifier_reach_the_authorizer() {
    let (router, service) = test_router();
    let request = empty_body(
        bot_request("/bot", "bot-forbidden").header(BOT_FOR_ORGANIZATION_ID_HEADER, "42"),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Bot {
            token: "bot-forbidden".to_owned(),
            bot_scope: BotScope::User,
            claims: Some(BotActingUserClaims {
                user_id: None,
                fusion_user_id: None,
                organization_id: Some(42),
            }),
        }]
    );
}

#[tokio::test]
async fn every_combination_of_multiple_explicit_credential_types_is_ambiguous() {
    for path in [
        "/required/user-or-internal",
        "/required/user-or-internal-service",
        "/required/acting-user",
        "/required/user-only",
        "/required/user-or-bot",
        "/required/bot-only",
        "/required/internal-only",
        "/required/any-principal",
        "/optional/user-or-internal",
        "/optional/user-or-internal-service",
        "/optional/acting-user",
        "/optional/user-only",
        "/optional/user-or-bot",
        "/optional/bot-only",
        "/optional/internal-only",
        "/optional/any-principal",
    ] {
        let (router, service) = test_router();
        let path_with_query = format!("{path}?macro-api-token=query");
        let requests = [
            empty_body(
                request(path)
                    .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
                    .header("authorization", "Bearer valid"),
            ),
            empty_body(bot_request(path, "bot-acting").header("authorization", "Bearer valid")),
            empty_body(
                request(path)
                    .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
                    .header(BOT_TOKEN_HEADER, "bot-acting")
                    .header(BOT_SCOPE_HEADER, BotScope::User.as_str()),
            ),
            empty_body(
                request(path)
                    .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
                    .header(BOT_TOKEN_HEADER, "bot-acting")
                    .header(BOT_SCOPE_HEADER, BotScope::User.as_str())
                    .header("authorization", "Bearer valid"),
            ),
            empty_body(
                request(&path_with_query).header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY),
            ),
            empty_body(bot_request(&path_with_query, "bot-acting")),
        ];

        for request in requests {
            let (status, body) = send(&router, request).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(body, json!({ "message": "conflicting_credentials" }));
        }

        assert!(service.calls().is_empty());
    }
}

#[derive(Clone, Copy, Debug)]
enum PrincipalCredentials {
    User,
    BotWithActingUser,
    BotWithoutActingUser,
    InternalWithActingUser,
    InternalWithoutActingUser,
    Anonymous,
}

const PRINCIPAL_CREDENTIALS: [PrincipalCredentials; 6] = [
    PrincipalCredentials::User,
    PrincipalCredentials::BotWithActingUser,
    PrincipalCredentials::BotWithoutActingUser,
    PrincipalCredentials::InternalWithActingUser,
    PrincipalCredentials::InternalWithoutActingUser,
    PrincipalCredentials::Anonymous,
];

fn principal_request(path: &str, credentials: PrincipalCredentials) -> Request<Body> {
    let request = match credentials {
        PrincipalCredentials::User => request(path).header("authorization", "Bearer valid"),
        PrincipalCredentials::BotWithActingUser => bot_request(path, "bot-acting"),
        PrincipalCredentials::BotWithoutActingUser => bot_request(path, "bot-bare"),
        PrincipalCredentials::InternalWithActingUser => request(path)
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, STANDARD_INTERNAL_USER_ID),
        PrincipalCredentials::InternalWithoutActingUser => {
            request(path).header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
        }
        PrincipalCredentials::Anonymous => request(path),
    };

    empty_body(request)
}

#[tokio::test]
async fn required_policy_matrix_enforces_principal_and_acting_user_contracts() {
    let policies = [
        (
            "/required/user-or-internal",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/user-or-internal-service",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/acting-user",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/user-only",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/user-or-bot",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/bot-only",
            [
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/internal-only",
            [
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
            ],
        ),
        (
            "/required/any-principal",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
            ],
        ),
    ];

    assert_policy_matrix(policies).await;
}

#[tokio::test]
async fn optional_policy_matrix_enforces_credentials_but_allows_anonymous_requests() {
    let policies = [
        (
            "/optional/user-or-internal",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/user-or-internal-service",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/acting-user",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::OK,
                StatusCode::UNAUTHORIZED,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/user-only",
            [
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/user-or-bot",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/bot-only",
            [
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/internal-only",
            [
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::FORBIDDEN,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
            ],
        ),
        (
            "/optional/any-principal",
            [
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
                StatusCode::OK,
            ],
        ),
    ];

    assert_policy_matrix(policies).await;
}

async fn assert_policy_matrix<const N: usize>(policies: [(&str, [StatusCode; 6]); N]) {
    let (router, _service) = test_router();

    for (path, expected_statuses) in policies {
        for (credentials, expected_status) in
            PRINCIPAL_CREDENTIALS.into_iter().zip(expected_statuses)
        {
            let (status, body) = send(&router, principal_request(path, credentials)).await;
            assert_eq!(
                status, expected_status,
                "unexpected status for {path} with {credentials:?}: {body}"
            );

            match expected_status {
                StatusCode::UNAUTHORIZED => {
                    assert_eq!(body, json!({ "message": "unauthorized" }));
                }
                StatusCode::FORBIDDEN => {
                    assert_eq!(body, json!({ "message": "forbidden" }));
                }
                StatusCode::OK => {}
                status => panic!("unexpected matrix status {status}"),
            }
        }
    }
}

#[test]
fn policies_report_typed_acting_entity_variants_with_display_parity() {
    let user = macro_user_authentication(VALID_USER_ID);
    let internal_user = macro_user_authentication(STANDARD_INTERNAL_USER_ID);
    let bot = bot_authentication(BotScope::User, Some(BOT_ACTING_USER_ID));

    let direct_user = MacroAuthorization::User(user.clone());
    let user_or_internal = UserOrInternal::narrow(direct_user.clone()).unwrap();
    assert_eq!(
        UserOrInternal::acting_entity(&user_or_internal),
        UserOrInternalEntity::User(VALID_USER_ID)
    );
    assert_display_parity::<UserOrInternal>(direct_user);

    let internal = MacroAuthorization::Internal(Some(internal_user.clone()));
    let user_or_internal = UserOrInternal::narrow(internal.clone()).unwrap();
    assert_eq!(
        UserOrInternal::acting_entity(&user_or_internal),
        UserOrInternalEntity::Internal
    );
    assert_display_parity::<UserOrInternal>(internal.clone());

    let internal_service = UserOrInternalService::narrow(internal.clone()).unwrap();
    assert!(internal_service.is_internal());
    assert_eq!(
        internal_service
            .acting_user()
            .map(|user| user.macro_user_id.as_ref()),
        Some(STANDARD_INTERNAL_USER_ID)
    );
    assert_eq!(
        UserOrInternalService::acting_entity(&internal_service),
        UserOrInternalEntity::Internal
    );
    assert_display_parity::<UserOrInternalService>(internal.clone());

    let bot_principal = MacroAuthorization::Bot(bot.clone());
    let acting_user = ActingUser::narrow(bot_principal.clone()).unwrap();
    assert!(matches!(acting_user.principal, MacroAuthorization::Bot(_)));
    assert_eq!(acting_user.user.macro_user_id.as_ref(), BOT_ACTING_USER_ID);
    assert_eq!(
        ActingUser::acting_entity(&acting_user),
        ActingEntity::Bot(BOT_ID)
    );
    assert_display_parity::<ActingUser>(bot_principal.clone());

    let user_only = UserOnly::narrow(MacroAuthorization::User(user.clone())).unwrap();
    assert_eq!(UserOnly::acting_entity(&user_only), VALID_USER_ID);
    assert_display_parity::<UserOnly>(MacroAuthorization::User(user));

    let bot_only = BotOnly::narrow(bot_principal.clone()).unwrap();
    assert_eq!(BotOnly::acting_entity(&bot_only), BOT_ID);
    assert_display_parity::<BotOnly>(bot_principal.clone());

    let internal_only = InternalOnly::narrow(internal.clone()).unwrap();
    assert_eq!(
        internal_only
            .acting_user
            .as_ref()
            .map(|user| user.macro_user_id.as_ref()),
        Some(STANDARD_INTERNAL_USER_ID)
    );
    assert_eq!(InternalOnly::acting_entity(&internal_only), InternalEntity);
    assert_display_parity::<InternalOnly>(internal.clone());

    let any_principal = AnyPrincipal::narrow(bot_principal.clone()).unwrap();
    assert_eq!(
        AnyPrincipal::acting_entity(&any_principal),
        ActingEntity::Bot(BOT_ID)
    );
    assert_display_parity::<AnyPrincipal>(bot_principal);
}

fn macro_user_authentication(user_id: &str) -> MacroUserAuthentication {
    MacroUserAuthentication {
        origin: macro_authorization_core::models::CredentialOrigin::Session,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id: MacroUserIdStr::try_from(user_id.to_owned()).expect("valid Macro user ID"),
        user_context: user_context(user_id, None),
    }
}

fn assert_display_parity<Policy: AuthorizationPolicy>(authorization: MacroAuthorization) {
    let expected = ActingEntity::from(&authorization).to_string();
    let output = Policy::narrow(authorization).expect("principal should satisfy policy");

    assert_eq!(Policy::acting_entity(&output).to_string(), expected);
}

#[tokio::test]
async fn bearer_token_takes_precedence_over_cookie() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header("authorization", "Bearer bearer")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=invalid")),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], BEARER_USER_ID);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("bearer".to_string())]
    );
}

#[tokio::test]
async fn explicit_credentials_win_over_ambient_cookies_without_fallback() {
    let (router, service) = test_router();

    let valid_bot_request = empty_body(
        bot_request("/required", "bot-acting")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
    );
    let (status, body) = send(&router, valid_bot_request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({ "message": "forbidden" }));

    let invalid_bot_request = empty_body(
        bot_request("/required", "bot-invalid")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
    );
    let (status, body) = send(&router, invalid_bot_request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));

    let malformed_user_request = empty_body(
        request("/required")
            .header("authorization", "Basic deliberate-but-malformed")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
    );
    let (status, body) = send(&router, malformed_user_request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Bot {
                token: "bot-acting".to_owned(),
                bot_scope: BotScope::User,
                claims: None,
            },
            AuthorizationCall::Bot {
                token: "bot-invalid".to_owned(),
                bot_scope: BotScope::User,
                claims: None,
            },
        ]
    );
}

#[tokio::test]
async fn invalid_internal_key_rejects_without_cookie_fallback() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header(INTERNAL_API_KEY_HEADER, "invalid-internal-key")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Internal {
            provided_key: "invalid-internal-key".to_string(),
            claims: InternalIdentityClaims::default(),
        }]
    );
}

#[allow(deprecated)]
#[tokio::test]
async fn differing_internal_keys_under_both_headers_conflict() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/internal")
            .header(INTERNAL_API_KEY_HEADER, "invalid-standard-key")
            .header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({ "message": "conflicting_credentials" }));
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn malformed_internal_key_rejects_without_cookie_fallback() {
    let (router, service) = test_router();
    let malformed_key = HeaderValue::from_bytes(b"\xff").unwrap();
    let request = empty_body(
        request("/required")
            .header(INTERNAL_API_KEY_HEADER, malformed_key)
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({ "message": "unauthorized" }));
    assert!(service.calls().is_empty());
}

/// Repeated query tokens authenticate with the first, as with every other
/// source; the agent scope check reads every one of them.
#[tokio::test]
async fn repeated_query_tokens_authenticate_with_the_first() {
    let (router, service) = test_router();
    let repeated = "macro-api-token=query&macro-api-token=invalid";
    for request in [
        request(&format!("/required?{repeated}")).header("authorization", "Bearer bearer"),
        request(&format!("/required?{repeated}"))
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
        request(&format!("/optional?{repeated}")),
    ] {
        let (status, body) = send(&router, empty_body(request)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["macro_user_id"], QUERY_USER_ID);
    }
    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Jwt("query".to_string()),
            AuthorizationCall::Jwt("query".to_string()),
            AuthorizationCall::Jwt("query".to_string()),
        ]
    );
}

#[tokio::test]
async fn query_token_takes_precedence_over_bearer_and_cookie() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required?macro-api-token=query")
            .header("authorization", "Bearer invalid")
            .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=invalid")),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], QUERY_USER_ID);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::Jwt("query".to_string())]
    );
}

#[allow(deprecated)]
#[tokio::test]
async fn a_differing_legacy_key_beside_the_standard_one_conflicts() {
    let (router, service) = test_router();
    let request = empty_body(
        request("/required")
            .header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY)
            .header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, "invalid-legacy-key"),
    );

    let (status, body) = send(&router, request).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, json!({ "message": "conflicting_credentials" }));
    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn user_api_key_wins_over_ambient_cookies() {
    let (router, service) = test_router();
    let (status, body) = send(
        &router,
        empty_body(
            user_api_key_request("/user", VALID_USER_API_KEY)
                .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], API_KEY_USER_ID);
    assert_eq!(
        service.calls(),
        [AuthorizationCall::UserApiKey(
            VALID_USER_API_KEY.to_string()
        )]
    );
}

/// The attributes of the one span named `name` that `exporter` received.
fn exported_attributes(
    exporter: &opentelemetry_sdk::trace::InMemorySpanExporter,
    name: &str,
) -> std::collections::BTreeMap<String, String> {
    let spans = exporter.get_finished_spans().expect("finished spans");
    let span = spans
        .iter()
        .find(|span| span.name == name)
        .unwrap_or_else(|| panic!("no {name} span"));
    span.attributes
        .iter()
        .map(|kv| (kv.key.to_string(), kv.value.to_string()))
        .collect()
}

/// Runs `request` through the test router inside an `http.request` span and
/// returns that span's exported attributes.
async fn request_span_attributes(
    request: Request<Body>,
) -> (StatusCode, std::collections::BTreeMap<String, String>) {
    use opentelemetry::trace::TracerProvider as _;
    use tracing::Instrument as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = opentelemetry_sdk::trace::InMemorySpanExporter::default();
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);
    let (router, _) = test_router();
    let (status, _) = send(&router, request)
        .instrument(tracing::info_span!("http.request"))
        .await;
    provider.force_flush().expect("flush");
    (status, exported_attributes(&exporter, "http.request"))
}

#[tokio::test]
async fn the_request_span_records_the_verified_credential_and_the_opaque_fusion_id() {
    for (key, grant, kind) in [
        (VALID_USER_API_KEY, None, "user_api_key"),
        (MANAGER_API_KEY, None, "account_manager"),
        (AGENT_API_KEY, Some(DELEGATED_GRANT), "account_manager"),
    ] {
        let mut request = user_api_key_request("/user/me", key);
        if let Some(grant) = grant {
            request = request.header(ACCOUNT_MANAGER_GRANT_HEADER, grant.to_string());
        }
        let (status, attributes) = request_span_attributes(empty_body(request)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(attributes[CREDENTIAL_ATTRIBUTE], kind, "{key}");
        assert_eq!(attributes[PRINCIPAL_ATTRIBUTE], "fusion-user-id");
        assert!(
            !attributes.contains_key(AGENT_ATTRIBUTE),
            "a person's account gets no agent id: {attributes:?}"
        );
        assert!(
            attributes.values().all(|value| !value.contains('@')
                && *value != agent_credentials::telemetry_id(API_KEY_USER_ID)),
            "nothing derived from the account's email: {attributes:?}"
        );
    }
}

#[tokio::test]
async fn an_agent_teammates_request_also_records_its_agent_id() {
    let (status, attributes) =
        request_span_attributes(empty_body(user_api_key_request("/user", AGENT_API_KEY))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(attributes[CREDENTIAL_ATTRIBUTE], "user_api_key");
    assert_eq!(
        attributes[AGENT_ATTRIBUTE],
        agent_credentials::telemetry_id(AGENT_USER_ID)[..16],
        "the agent runtime's macro.agent.id"
    );
}

#[tokio::test]
async fn bot_credentials_record_the_bot_and_any_verified_acting_user() {
    let (status, bare) = request_span_attributes(empty_body(bot_request("/bot", "bot-bare"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bare[CREDENTIAL_ATTRIBUTE], "bot");
    assert_eq!(bare[BOT_ATTRIBUTE], BOT_ID.to_string());
    assert!(!bare.contains_key(PRINCIPAL_ATTRIBUTE));

    let (status, acting) =
        request_span_attributes(empty_body(bot_request("/bot", "bot-acting"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(acting[CREDENTIAL_ATTRIBUTE], "bot");
    assert_eq!(acting[BOT_ATTRIBUTE], BOT_ID.to_string());
    assert_eq!(acting[PRINCIPAL_ATTRIBUTE], "fusion-user-id");
}

#[tokio::test]
async fn a_refused_credential_records_no_principal() {
    let (status, attributes) =
        request_span_attributes(empty_body(user_api_key_request("/user", "mak_invalid"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!attributes.contains_key(CREDENTIAL_ATTRIBUTE));
    assert!(!attributes.contains_key(PRINCIPAL_ATTRIBUTE));
}

#[test]
fn every_credential_origin_has_a_stable_kind() {
    let manager = AccountManagerCredential {
        grant_id: Uuid::nil(),
        manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
            .expect("valid Macro user id")
            .into_owned(),
        via: AccountManagerVia::Delegated,
        scopes: macro_authorization_core::models::ScopeSet::ALL,
    };
    assert_eq!(
        [
            CredentialOrigin::Session,
            CredentialOrigin::MacroApiJwt,
            CredentialOrigin::ScopedMacroApiJwt,
            CredentialOrigin::UserApiKey,
            CredentialOrigin::AccountManager(manager),
            CredentialOrigin::Bot,
            CredentialOrigin::Harness,
            CredentialOrigin::Internal,
        ]
        .iter()
        .map(credential_kind)
        .collect::<Vec<_>>(),
        [
            "session",
            "macro_api_jwt",
            "scoped_macro_api_jwt",
            "user_api_key",
            "account_manager",
            "bot",
            "harness",
            "internal",
        ]
    );
}

/// An artifact's credential, signed as the authentication service issues it,
/// authenticates as the viewer with the `Artifact` attribution and as a
/// `ScopedMacroApiJwt`, so every route that issues a credential
/// (`AccountHolderOrInternal`) refuses it; ordinary routes serve it. One that
/// signs the artifact but no scope is scoped all the same.
#[tokio::test]
async fn an_artifact_credential_is_a_program_that_never_issues_a_credential() {
    use macro_auth::middleware::decode_jwt::JwtValidationArgs;
    use macro_authorization_core::{
        models::{CredentialAttribution, CredentialOrigin, InternalAuthConfig},
        ports::{NoBotAuthorizer, NoUserApiKeyAuthorizer},
        service::MacroAuthorizationServiceImpl,
    };
    use macro_authorization_outbound::MacroAuthJwtValidator;

    const PRIVATE: &str = include_str!(
        "../../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
    );
    const PUBLIC: &str = include_str!(
        "../../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
    );
    type Service = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;
    const ARTIFACT: uuid::Uuid = uuid::Uuid::from_u128(0xa271);

    let mint = |scope: Option<&str>| {
        ::macro_auth::macro_api_token::encode_macro_api_token(
            ::macro_auth::macro_api_token::EncodeMacroApiTokenArgs {
                fusionauth_id: "fusion-user-id".into(),
                macro_user_id: VALID_USER_ID.into(),
                organization_id: None,
                issuer: "fixture".into(),
                private_key: PRIVATE.into(),
                expiry_seconds: 60,
                agent_id: None,
                agent_via: None,
                agent_correlation_id: None,
                agent_session_id: None,
                routine_id: None,
                routine_run: None,
                agent_scope: scope.map(str::to_owned),
                artifact_id: Some(ARTIFACT),
            },
        )
        .unwrap()
    };
    let service = MacroAuthorizationServiceImpl::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::testing_macro_token("fixture", PUBLIC)),
        InternalAuthConfig {
            api_key: "internal".into(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let router = Router::new()
        .route(
            "/issues-a-credential",
            get(|_: MacroAuthorizationExtractor<Service, AccountHolderOrInternal>| async {}),
        )
        .route(
            "/reads",
            get(
                |extractor: MacroAuthorizationExtractor<Service, UserOrInternal>| async move {
                    let user = extractor.authorization.user;
                    assert_eq!(user.attribution(), CredentialAttribution::Artifact);
                    assert_eq!(user.artifact_id, Some(ARTIFACT));
                    assert_eq!(user.origin, CredentialOrigin::ScopedMacroApiJwt);
                },
            ),
        )
        .with_state(MacroAuthorizationState::new(std::sync::Arc::new(service)));
    for scope in [Some("artifact_view"), Some("artifact_use"), None] {
        let token = mint(scope);
        for (path, expected) in [
            ("/issues-a-credential", StatusCode::FORBIDDEN),
            ("/reads", StatusCode::OK),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(path)
                        .header("authorization", format!("Bearer {token}"))
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{scope:?} {path}");
        }
    }
}

fn delegated_request(path: &str) -> ::axum::http::request::Builder {
    user_api_key_request(path, AGENT_API_KEY)
        .header(ACCOUNT_MANAGER_GRANT_HEADER, DELEGATED_GRANT.to_string())
}

/// The agent's own key beside a grant id authenticates as the managed
/// account, with the same `AccountManager` origin a legacy manager key gets,
/// and its lookup goes through the grant, never the key's own account.
#[tokio::test]
async fn a_delegated_key_acts_as_the_managed_account_through_its_grant() {
    let (router, service) = test_router();

    let (status, body) = send(&router, empty_body(delegated_request("/user/me"))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["macro_user_id"], API_KEY_USER_ID);
    let origin = body["origin"].as_str().unwrap();
    assert!(origin.starts_with("AccountManager("), "{origin}");
    assert!(origin.contains("via: Delegated"), "{origin}");
    assert!(origin.contains(&DELEGATED_GRANT.to_string()), "{origin}");
    assert_eq!(
        service.calls(),
        [AuthorizationCall::DelegatedUserApiKey(
            AGENT_API_KEY.to_string(),
            DELEGATED_GRANT
        )]
    );
}

/// Every guard keyed on the manager origin holds for a delegated request
/// exactly as for a legacy manager key: refused where the account holder is
/// required, served where the person's access is enough.
#[tokio::test]
async fn a_delegated_request_is_refused_exactly_like_a_manager_key() {
    let (router, _) = test_router();
    for path in [
        "/required/account-holder",
        "/required/user-or-internal",
        "/required/user-only",
        "/required/any-principal",
        "/optional/user-or-internal",
    ] {
        let legacy = send(
            &router,
            empty_body(user_api_key_request(path, MANAGER_API_KEY)),
        )
        .await;
        let delegated = send(&router, empty_body(delegated_request(path))).await;
        assert_eq!(delegated, legacy, "{path}");
    }
    let (status, body) = send(
        &router,
        empty_body(delegated_request("/required/account-holder")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        body,
        json!({ "message": crate::ACCOUNT_MANAGER_NEVER_REFUSAL })
    );
}

/// The attribution every program and agent-run guard reads is the same for
/// a delegated request as for a legacy manager key.
#[tokio::test]
async fn a_delegated_request_has_a_manager_keys_attribution() {
    async fn attribution(
        extractor: MacroAuthorizationExtractor<FakeAuthorizationService, UserOnly>,
    ) -> Json<Value> {
        let user = &extractor.authorization;
        Json(json!({
            "attribution": format!("{:?}", user.attribution()),
            "is_human_session": user.is_human_session(),
        }))
    }
    let service = FakeAuthorizationService::default();
    let router = Router::new()
        // Under `/user/me`, which every grant reaches.
        .route("/user/me", get(attribution))
        .with_state(TestState {
            authorization: MacroAuthorizationState::new(Arc::new(service)),
            _unrelated_state: "composite state",
        });

    let legacy = send(
        &router,
        empty_body(user_api_key_request("/user/me", MANAGER_API_KEY)),
    )
    .await;
    let delegated = send(&router, empty_body(delegated_request("/user/me"))).await;

    assert_eq!(legacy.0, StatusCode::OK);
    assert_eq!(delegated, legacy);
    assert_eq!(delegated.1["is_human_session"], false);
}

/// The person-only guards routes key on (`is_program_run` for what only the
/// person may decide, `is_agent_run` for what a program must confirm) refuse
/// a delegated request exactly as they refuse a legacy manager key, and
/// serve the person's own key.
#[tokio::test]
async fn a_delegated_request_is_refused_by_person_only_guards() {
    async fn person_only(
        extractor: MacroAuthorizationExtractor<FakeAuthorizationService, UserOnly>,
        headers: ::axum::http::HeaderMap,
    ) -> StatusCode {
        if is_program_run(extractor.authorization.attribution(), &headers) {
            StatusCode::FORBIDDEN
        } else {
            StatusCode::OK
        }
    }
    async fn confirm_first(
        extractor: MacroAuthorizationExtractor<FakeAuthorizationService, UserOnly>,
        headers: ::axum::http::HeaderMap,
    ) -> StatusCode {
        if is_agent_run(extractor.authorization.attribution(), &headers) {
            StatusCode::FORBIDDEN
        } else {
            StatusCode::OK
        }
    }
    let router = Router::new()
        .route("/person-only", get(person_only))
        .route("/confirm-first", get(confirm_first))
        .with_state(TestState {
            authorization: MacroAuthorizationState::new(Arc::new(
                FakeAuthorizationService::default(),
            )),
            _unrelated_state: "composite state",
        });

    // The handlers answer with a bare status, so read only the status.
    let status = |request: Request<Body>| {
        let router = router.clone();
        async move { router.oneshot(request).await.unwrap().status() }
    };
    for path in ["/person-only", "/confirm-first"] {
        let delegated = status(empty_body(delegated_request(path))).await;
        assert_eq!(delegated, StatusCode::FORBIDDEN, "delegated {path}");
        let legacy = status(empty_body(user_api_key_request(path, MANAGER_API_KEY))).await;
        assert_eq!(legacy, StatusCode::FORBIDDEN, "legacy {path}");
        let own = status(empty_body(user_api_key_request(path, VALID_USER_API_KEY))).await;
        assert_eq!(own, StatusCode::OK, "own key {path}");
    }
}

/// A grant the key can't act through is 401, never the key's own account.
#[tokio::test]
async fn a_grant_the_key_cannot_act_through_is_unauthorized_not_the_agent() {
    let (router, service) = test_router();
    for (key, grant) in [
        (AGENT_API_KEY, Uuid::from_u128(7)),
        (VALID_USER_API_KEY, DELEGATED_GRANT),
        ("mak_invalid", DELEGATED_GRANT),
    ] {
        let (status, body) = send(
            &router,
            empty_body(
                user_api_key_request("/required/user-or-internal", key)
                    .header(ACCOUNT_MANAGER_GRANT_HEADER, grant.to_string()),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{key} {grant}");
        assert_eq!(body, json!({ "message": "unauthorized" }));
    }
    assert!(
        service
            .calls()
            .iter()
            .all(|call| matches!(call, AuthorizationCall::DelegatedUserApiKey(..))),
        "never looked up as the key's own account: {:?}",
        service.calls()
    );
}

/// A grant header without a user API key, or one that isn't a grant id, is a
/// bad request, whatever else the request carries.
#[tokio::test]
async fn a_misplaced_or_malformed_grant_header_is_a_bad_request() {
    let (router, service) = test_router();
    let grant = DELEGATED_GRANT.to_string();
    for (request, code) in [
        (
            request("/required/user-or-internal")
                .header(ACCOUNT_MANAGER_GRANT_HEADER, &grant)
                .header("authorization", "Bearer valid"),
            "account_manager_grant_without_user_api_key",
        ),
        (
            request("/required/user-or-internal")
                .header(ACCOUNT_MANAGER_GRANT_HEADER, &grant)
                .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
            "account_manager_grant_without_user_api_key",
        ),
        (
            bot_request("/required/any-principal", "bot-acting")
                .header(ACCOUNT_MANAGER_GRANT_HEADER, &grant),
            "account_manager_grant_without_user_api_key",
        ),
        (
            request("/optional/user-or-internal").header(ACCOUNT_MANAGER_GRANT_HEADER, &grant),
            "account_manager_grant_without_user_api_key",
        ),
        (
            user_api_key_request("/required/user-or-internal", AGENT_API_KEY)
                .header(ACCOUNT_MANAGER_GRANT_HEADER, "not-a-grant"),
            "malformed_account_manager_grant",
        ),
    ] {
        let (status, body) = send(&router, empty_body(request)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{code}");
        assert_eq!(body, json!({ "message": code }));
    }
    assert!(service.calls().is_empty(), "{:?}", service.calls());
}

async fn send_raw(router: &Router, request: Request<Body>) -> (StatusCode, Option<String>, Value) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let header = response
        .headers()
        .get(crate::ACCOUNT_MANAGER_SCOPE_HEADER)
        .map(|value| value.to_str().unwrap().to_owned());
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, header, serde_json::from_slice(&body).unwrap())
}

/// A manager reaches what its grant's scopes cover, on every extractor: a
/// document with `documents`, the base routes with any grant.
#[tokio::test]
async fn a_manager_reaches_routes_inside_its_scopes() {
    let (router, _) = test_router();
    for path in ["/documents/doc-1", "/documents/doc-1/optional", "/user/me"] {
        let (status, header, _) = send_raw(
            &router,
            empty_body(user_api_key_request(path, DOCUMENTS_MANAGER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(header, None, "{path}");
    }
}

/// Outside its scopes a manager is 403, and the header names the scope the
/// person could add. The route is under a nested router, so only the
/// original URI says it is mail.
#[tokio::test]
async fn a_manager_is_refused_outside_its_scopes_with_the_missing_scope() {
    let (router, _) = test_router();

    let (status, header, body) = send_raw(
        &router,
        empty_body(user_api_key_request(
            "/email/threads/thread-1",
            DOCUMENTS_MANAGER_API_KEY,
        )),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(header.as_deref(), Some("mail_read"));
    assert!(
        body["message"].as_str().unwrap().contains("mail_read"),
        "{body}"
    );

    let (status, _, _) = send_raw(
        &router,
        empty_body(user_api_key_request(
            "/email/threads/thread-1",
            MANAGER_API_KEY,
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "a grant with mail_read reaches it");
}

/// PR 7's scopes hold for a delegated request exactly as for a legacy key:
/// the grant's documents scope reaches a document and refuses mail with the
/// missing scope named.
#[tokio::test]
async fn a_delegated_request_is_held_to_its_grants_scopes() {
    let (router, _) = test_router();
    let delegated = |path: &str| {
        user_api_key_request(path, AGENT_API_KEY).header(
            ACCOUNT_MANAGER_GRANT_HEADER,
            DELEGATED_DOCUMENTS_GRANT.to_string(),
        )
    };

    let (status, header, _) = send_raw(&router, empty_body(delegated("/documents/doc-1"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header, None);

    let (status, header, _) =
        send_raw(&router, empty_body(delegated("/email/threads/thread-1"))).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(header.as_deref(), Some("mail_read"));
}

/// A route the SDK doesn't make is refused to every manager, whatever its
/// scopes, with no scope to ask for; a person's own key is unaffected.
#[tokio::test]
async fn a_manager_is_refused_routes_no_scope_reaches() {
    let (router, _) = test_router();
    for path in [
        "/required/user-or-internal",
        "/optional/any-principal",
        "/user",
    ] {
        let (status, header, body) = send_raw(
            &router,
            empty_body(user_api_key_request(path, MANAGER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(header, None, "{path}");
        assert_eq!(
            body,
            json!({ "message": "An account manager can't make this request." }),
            "{path}"
        );

        let (status, _, _) = send_raw(
            &router,
            empty_body(user_api_key_request(path, VALID_USER_API_KEY)),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{path} with the person's own key");
    }
}

/// The manager requests `request` recorded, sent through the test router with
/// or without the response hooks layer every Macro service stack adds.
async fn manager_requests(request: Request<Body>, hooks: bool) -> Vec<AccountManagerRequest> {
    let (router, service) = test_router();
    let router = if hooks {
        router.layer(macro_tower_layers::ResponseHooksLayer)
    } else {
        router
    };
    router.oneshot(request).await.unwrap();
    service.manager_requests.lock().unwrap().clone()
}

#[tokio::test]
async fn a_manager_request_is_recorded_once_with_its_route_and_status() {
    let recorded = manager_requests(
        empty_body(user_api_key_request(
            "/required/account-holder",
            MANAGER_API_KEY,
        )),
        true,
    )
    .await;

    assert_eq!(recorded.len(), 1, "{recorded:?}");
    let request = &recorded[0];
    assert_eq!(request.grant_id, Uuid::nil());
    assert_eq!(request.method, "GET");
    assert_eq!(request.route.as_deref(), Some("/required/account-holder"));
    // The route refuses the manager, and the record says so.
    assert_eq!(request.status_code, Some(StatusCode::FORBIDDEN.as_u16()));

    // A route the grant's scopes reach, so the manager is served.
    let served = manager_requests(
        empty_body(user_api_key_request("/documents/doc-1", MANAGER_API_KEY)),
        true,
    )
    .await;
    assert_eq!(served.len(), 1);
    assert_eq!(served[0].status_code, Some(StatusCode::OK.as_u16()));
}

/// A delegated request writes the same per-request record a legacy manager
/// key does, under the grant it acted through.
#[tokio::test]
async fn a_delegated_request_is_recorded_once_with_its_route_and_status() {
    let recorded = manager_requests(empty_body(delegated_request("/documents/doc-1")), true).await;

    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(recorded[0].grant_id, DELEGATED_GRANT);
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].status_code, Some(StatusCode::OK.as_u16()));
}

#[tokio::test]
async fn a_route_is_recorded_as_its_template_not_its_url() {
    let (_, service) = test_router();
    let router = Router::new()
        .route("/documents/{id}", get(user_handler))
        .with_state(TestState {
            authorization: MacroAuthorizationState::new(Arc::new(service.clone())),
            _unrelated_state: "composite state",
        })
        .layer(macro_tower_layers::ResponseHooksLayer);

    router
        .oneshot(empty_body(user_api_key_request(
            "/documents/secret-name?q=private",
            MANAGER_API_KEY,
        )))
        .await
        .unwrap();

    let recorded = service.manager_requests.lock().unwrap().clone();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].route.as_deref(), Some("/documents/{id}"));
}

#[tokio::test]
async fn only_a_manager_credential_is_recorded() {
    for request in [
        user_api_key_request("/user", VALID_USER_API_KEY),
        user_api_key_request("/user", AGENT_API_KEY),
        request("/user").header("authorization", "Bearer valid"),
    ] {
        assert!(manager_requests(empty_body(request), true).await.is_empty());
    }
}

#[tokio::test]
async fn a_scope_refusal_is_recorded_on_the_request_span() {
    let (status, attributes) = request_span_attributes(empty_body(user_api_key_request(
        "/email/threads/thread-1",
        DOCUMENTS_MANAGER_API_KEY,
    )))
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        attributes[crate::ACCOUNT_MANAGER_SCOPE_REFUSED_ATTRIBUTE],
        "mail_read"
    );
}

#[tokio::test]
async fn without_response_hooks_a_manager_request_is_recorded_without_a_status() {
    let recorded = manager_requests(
        empty_body(user_api_key_request("/user", MANAGER_API_KEY)),
        false,
    )
    .await;

    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].status_code, None);
}

#[tokio::test]
async fn a_manager_request_records_its_grant_on_the_request_span() {
    let (status, attributes) = request_span_attributes(empty_body(user_api_key_request(
        "/documents/doc-1",
        MANAGER_API_KEY,
    )))
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        attributes[ACCOUNT_MANAGER_GRANT_ATTRIBUTE],
        Uuid::nil().to_string()
    );
    // The test manager's address isn't a synthetic agent address, so no
    // agent id is derived from it.
    assert!(!attributes.contains_key(ACCOUNT_MANAGER_AGENT_ATTRIBUTE));

    let (_, own_key) = request_span_attributes(empty_body(user_api_key_request(
        "/user",
        VALID_USER_API_KEY,
    )))
    .await;
    assert!(!own_key.contains_key(ACCOUNT_MANAGER_GRANT_ATTRIBUTE));
}

/// A service's internal routes as they are mounted: a route whose middleware
/// loads the entity named in its path before the handler runs (404 when it
/// doesn't exist), a handler with no extractor of its own, and
/// [`require_internal`] over all of them.
fn guarded_internal_router() -> (Router, FakeAuthorizationService, Arc<Mutex<Vec<String>>>) {
    let service = FakeAuthorizationService::default();
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let loader_log = loaded.clone();
    let load_entity = ::axum::middleware::from_fn(
        move |request: ::axum::extract::Request, next: ::axum::middleware::Next| {
            let loader_log = loader_log.clone();
            async move {
                let path = request.uri().path().to_owned();
                loader_log
                    .lock()
                    .expect("loader lock poisoned")
                    .push(path.clone());
                if path.ends_with("/missing") {
                    return StatusCode::NOT_FOUND.into_response();
                }
                next.run(request).await
            }
        },
    );
    let internal = Router::new()
        .route(
            "/documents/{document_id}",
            get(|| async { Json(json!({ "reached": true })) }).layer(load_entity),
        )
        .layer(require_internal(MacroAuthorizationState::new(Arc::new(
            service.clone(),
        ))));

    let inner = Router::new().nest("/internal", internal);
    // The gateway mounts every service under a prefix as well as at root.
    (
        Router::new().merge(inner.clone()).nest("/prefix", inner),
        service,
        loaded,
    )
}

async fn status_of(router: &Router, request: Request<Body>) -> StatusCode {
    router.clone().oneshot(request).await.unwrap().status()
}

#[tokio::test]
#[expect(
    deprecated,
    reason = "the legacy header is one of the two the guard accepts"
)]
async fn require_internal_refuses_before_route_middleware_reads_the_path() {
    let (router, _service, loaded) = guarded_internal_router();

    for path in ["", "/prefix"].into_iter().flat_map(|prefix| {
        ["exists", "missing"].map(|id| format!("{prefix}/internal/documents/{id}"))
    }) {
        for request in [
            request(&path),
            request(&path).header(INTERNAL_API_KEY_HEADER, "guess"),
            request(&path).header(LEGACY_DSS_INTERNAL_API_KEY_HEADER, "guess"),
            Request::post(&path),
            Request::delete(&path).header(INTERNAL_API_KEY_HEADER, "guess"),
        ] {
            let (status, body) = send(&router, empty_body(request)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
            assert_eq!(body, json!({ "message": "unauthorized" }), "{path}");
        }

        let user = request(&path).header("authorization", "Bearer valid");
        let (status, body) = send(&router, empty_body(user)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(body, json!({ "message": "forbidden" }), "{path}");
    }

    assert_eq!(
        loaded.lock().expect("loader lock poisoned").len(),
        0,
        "no refused request reached the route's middleware"
    );
}

/// A layer over the whole service, where the request span is made, still sees
/// the matched route of a guarded one.
#[tokio::test]
async fn require_internal_keeps_the_matched_route_for_the_service_layers() {
    let (router, _service, _loaded) = guarded_internal_router();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_by_layer = seen.clone();
    let router = router.layer(::axum::middleware::from_fn(
        move |request: ::axum::extract::Request, next: ::axum::middleware::Next| {
            let route = request
                .extensions()
                .get::<::axum::extract::MatchedPath>()
                .map(|route| route.as_str().to_owned());
            seen_by_layer
                .lock()
                .expect("route lock poisoned")
                .push(route);
            next.run(request)
        },
    ));

    for prefix in ["", "/prefix"] {
        let path = format!("{prefix}/internal/documents/exists");
        status_of(&router, empty_body(request(&path))).await;
    }

    assert_eq!(
        seen.lock().expect("route lock poisoned").as_slice(),
        [
            Some("/internal/documents/{document_id}".to_owned()),
            Some("/prefix/internal/documents/{document_id}".to_owned()),
        ]
    );
}

/// A path under the mount that names no route is answered by the outer
/// router's 404, outside the guard: the same for every caller and every id.
#[tokio::test]
async fn require_internal_leaves_unknown_paths_to_the_outer_not_found() {
    let (router, _service, loaded) = guarded_internal_router();

    for prefix in ["", "/prefix"] {
        for path in ["/internal/nope", "/internal/documents/exists/extra"] {
            let path = format!("{prefix}{path}");
            for request in [
                request(&path),
                request(&path).header(INTERNAL_API_KEY_HEADER, "guess"),
                request(&path).header(INTERNAL_API_KEY_HEADER, VALID_INTERNAL_KEY),
            ] {
                assert_eq!(
                    status_of(&router, empty_body(request)).await,
                    StatusCode::NOT_FOUND,
                    "{path}"
                );
            }
        }
    }

    assert!(loaded.lock().expect("loader lock poisoned").is_empty());
}

#[tokio::test]
#[expect(
    deprecated,
    reason = "the legacy header is one of the two the guard accepts"
)]
async fn require_internal_lets_internal_callers_through_with_either_key_header() {
    let (router, _service, loaded) = guarded_internal_router();

    for (prefix, header) in ["", "/prefix"].into_iter().flat_map(|prefix| {
        [INTERNAL_API_KEY_HEADER, LEGACY_DSS_INTERNAL_API_KEY_HEADER].map(|header| (prefix, header))
    }) {
        let path = |id: &str| format!("{prefix}/internal/documents/{id}");
        let found = request(&path("exists")).header(header, VALID_INTERNAL_KEY);
        let (status, body) = send(&router, empty_body(found)).await;
        assert_eq!(status, StatusCode::OK, "{prefix} {header}");
        assert_eq!(body, json!({ "reached": true }), "{prefix} {header}");

        let missing = request(&path("missing")).header(header, VALID_INTERNAL_KEY);
        assert_eq!(
            status_of(&router, empty_body(missing)).await,
            StatusCode::NOT_FOUND,
            "{prefix} {header}"
        );

        let wrong_method = Request::post(path("exists")).header(header, VALID_INTERNAL_KEY);
        assert_eq!(
            status_of(&router, empty_body(wrong_method)).await,
            StatusCode::METHOD_NOT_ALLOWED,
            "{prefix} {header}"
        );
    }

    // The route's middleware also wraps its wrong-method answer, as
    // `ensure_document_exists` does: only an internal caller reaches it.
    assert_eq!(
        loaded.lock().expect("loader lock poisoned").as_slice(),
        [
            "/documents/exists",
            "/documents/missing",
            "/documents/exists"
        ]
        .repeat(4)
    );
}

fn socket_request(path: &str) -> ::axum::http::request::Builder {
    request(path)
        .header("sec-websocket-version", "13")
        .header("upgrade", "websocket")
        .header("connection", "Upgrade")
}

#[tokio::test]
async fn cookie_socket_handshakes_from_foreign_origins_are_forbidden() {
    let (router, service) = test_router();

    for path in ["/required", "/optional"] {
        for origin in [
            "https://location.macro.com",
            "https://email-attachments.macro.com",
            "https://evil.example",
            "null",
        ] {
            let request = empty_body(
                socket_request(path)
                    .header("origin", origin)
                    .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
            );
            let (status, body) = send(&router, request).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{path} {origin}");
            assert_eq!(body, json!({ "message": "forbidden" }));
        }

        // HTTP/2 extended CONNECT carries no Upgrade header.
        let request = empty_body(
            request(path)
                .header("sec-websocket-version", "13")
                .header("origin", "https://evil.example")
                .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
        );
        let (status, _) = send(&router, request).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path} h2");
    }

    assert!(service.calls().is_empty());
}

#[tokio::test]
async fn cookie_socket_handshakes_from_macro_pages_and_non_browsers_are_served() {
    let (router, service) = test_router();
    let cookie = format!("{ACCESS_TOKEN_COOKIE}=cookie");

    let requests = [
        socket_request("/required").header("origin", "https://macro.com"),
        socket_request("/required").header("origin", "https://dev.macro.com"),
        socket_request("/required").header("origin", "http://localhost:3000"),
        socket_request("/required").header("origin", "tauri://localhost"),
        socket_request("/required").header("origin", "http://tauri.localhost"),
        socket_request("/required").header("origin", "https://tauri.localhost"),
        socket_request("/required")
            .header("host", "stack.example")
            .header("origin", "https://stack.example"),
        socket_request("/required"),
    ];
    let count = requests.len();
    for request in requests {
        let (status, body) = send(&router, empty_body(request.header("cookie", &cookie))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["macro_user_id"], COOKIE_USER_ID);
    }

    assert_eq!(
        service.calls(),
        vec![AuthorizationCall::Jwt("cookie".to_string()); count]
    );
}

#[tokio::test]
async fn explicit_tokens_and_plain_requests_skip_the_socket_origin_check() {
    let (router, service) = test_router();

    let requests = [
        // A page holding the token gains nothing from the socket.
        (
            socket_request("/required?macro-api-token=query")
                .header("origin", "https://evil.example"),
            QUERY_USER_ID,
        ),
        (
            socket_request("/required")
                .header("origin", "https://evil.example")
                .header("authorization", "Bearer bearer"),
            BEARER_USER_ID,
        ),
        // An ordinary request is CORS's to answer, not this check's.
        (
            request("/required")
                .header("origin", "https://evil.example")
                .header("cookie", format!("{ACCESS_TOKEN_COOKIE}=cookie")),
            COOKIE_USER_ID,
        ),
    ];
    for (request, user_id) in requests {
        let (status, body) = send(&router, empty_body(request)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["macro_user_id"], user_id);
    }

    assert_eq!(
        service.calls(),
        [
            AuthorizationCall::Jwt("query".to_string()),
            AuthorizationCall::Jwt("bearer".to_string()),
            AuthorizationCall::Jwt("cookie".to_string()),
        ]
    );
}
