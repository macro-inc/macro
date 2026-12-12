use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use uuid::Uuid;

use super::MacroAuthorizationServiceImpl;
use crate::{
    models::{
        AuthorizedUserApiKey, BotActingUserClaims, BotAuthentication, BotScope, CredentialOrigin,
        InternalAuthConfig, InternalIdentityClaims, MacroAuthorizationError,
        MacroUserAuthentication, ValidatedCredential, ValidatedIdentity,
    },
    ports::{
        BotAuthorizer, JwtValidator, MacroAuthorizationService, NoBotAuthorizer,
        NoUserApiKeyAuthorizer, UserApiKeyAuthorizer,
    },
};

#[derive(Clone)]
struct FakeJwtValidator {
    result: Result<ValidatedCredential, MacroAuthorizationError>,
}

impl JwtValidator for FakeJwtValidator {
    fn validate_credential(
        &self,
        _jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.result.clone().map_err(Report::new)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BotAuthorizationCall {
    bot_token: String,
    bot_scope: BotScope,
    acting_user: Option<BotActingUserClaims>,
}

#[derive(Clone)]
struct FakeBotAuthorizer {
    calls: Arc<Mutex<Vec<BotAuthorizationCall>>>,
    result: Result<BotAuthentication, MacroAuthorizationError>,
}

impl FakeBotAuthorizer {
    fn new(result: Result<BotAuthentication, MacroAuthorizationError>) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            result,
        }
    }

    fn calls(&self) -> Vec<BotAuthorizationCall> {
        self.calls.lock().expect("calls lock poisoned").clone()
    }
}

#[derive(Clone)]
struct FakeUserApiKeyAuthorizer {
    calls: Arc<Mutex<Vec<String>>>,
    result: Result<UserContext, MacroAuthorizationError>,
}

impl FakeUserApiKeyAuthorizer {
    fn new(result: Result<UserContext, MacroAuthorizationError>) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            result,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("calls lock poisoned").clone()
    }
}

impl UserApiKeyAuthorizer for FakeUserApiKeyAuthorizer {
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(api_key.to_string());

        self.result
            .clone()
            .map(|user_context| AuthorizedUserApiKey {
                user_context,
                account_manager: None,
            })
            .map_err(Report::new)
    }

    async fn authorize_delegated_user_api_key(
        &self,
        api_key: &str,
        grant_id: uuid::Uuid,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(format!("{api_key} via {grant_id}"));

        self.result
            .clone()
            .map(|user_context| AuthorizedUserApiKey {
                user_context,
                account_manager: None,
            })
            .map_err(Report::new)
    }
}

impl BotAuthorizer for FakeBotAuthorizer {
    async fn authorize_bot(
        &self,
        bot_token: &str,
        bot_scope: BotScope,
        acting_user: Option<BotActingUserClaims>,
    ) -> Result<BotAuthentication, Report<MacroAuthorizationError>> {
        self.calls
            .lock()
            .expect("calls lock poisoned")
            .push(BotAuthorizationCall {
                bot_token: bot_token.to_string(),
                bot_scope,
                acting_user,
            });

        self.result.clone().map_err(Report::new)
    }
}

#[derive(Clone)]
struct DefaultRejectingAuthorizationService;

impl MacroAuthorizationService for DefaultRejectingAuthorizationService {
    async fn authorize(&self, _jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt)
            .await
            .map(crate::models::ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

const INTERNAL_API_KEY: &str = "secret-key";
const BOT_ID: BotId = BotId::new_from_uuid(Uuid::from_u128(1));
const TOKEN_ID: Uuid = Uuid::from_u128(2);
const TEAM_ID: Uuid = Uuid::from_u128(3);

fn internal_auth_config(default_user_id: Option<&str>) -> InternalAuthConfig {
    InternalAuthConfig {
        api_key: INTERNAL_API_KEY.to_string(),
        default_user_id: default_user_id.map(str::to_string),
    }
}

fn service_with_internal_auth(
    default_user_id: Option<&str>,
) -> MacroAuthorizationServiceImpl<FakeJwtValidator> {
    MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(default_user_id),
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )
}

fn bot_authentication() -> BotAuthentication {
    BotAuthentication {
        bot_id: BOT_ID,
        token_id: TOKEN_ID,
        bot_scope: BotScope::Team,
        team_id: Some(TEAM_ID),
        acting_user: Some(MacroUserAuthentication {
            origin: crate::models::CredentialOrigin::Bot,
            agent_id: None,
            agent_via: None,
            routine_id: None,
            artifact_id: None,
            macro_user_id: MacroUserIdStr::try_from("macro|acting@example.com".to_string())
                .expect("valid Macro user id"),
            user_context: UserContext {
                user_id: "macro|acting@example.com".to_string(),
                fusion_user_id: "fusion-acting-user".to_string(),
                permissions: None,
                organization_id: Some(42),
            },
        }),
    }
}

fn assert_bot_authentication(bot: &BotAuthentication) {
    assert_eq!(bot.bot_id, BOT_ID);
    assert_eq!(bot.token_id, TOKEN_ID);
    assert_eq!(bot.bot_scope, BotScope::Team);
    assert_eq!(bot.team_id, Some(TEAM_ID));

    let acting_user = bot
        .acting_user
        .as_ref()
        .expect("expected a verified acting user");
    assert_eq!(
        acting_user.macro_user_id.as_ref(),
        "macro|acting@example.com"
    );
    assert_eq!(acting_user.user_context.user_id, "macro|acting@example.com");
    assert_eq!(
        acting_user.user_context.fusion_user_id,
        "fusion-acting-user"
    );
    assert_eq!(acting_user.user_context.organization_id, Some(42));
    assert_eq!(acting_user.user_context.permissions, None);
}

#[tokio::test]
async fn no_bot_authorizer_rejects_bot_credentials() {
    let error = NoBotAuthorizer
        .authorize_bot(
            "bot-token",
            BotScope::User,
            Some(BotActingUserClaims {
                user_id: Some("macro|acting@example.com".to_string()),
                fusion_user_id: None,
                organization_id: None,
            }),
        )
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorization_service_trait_rejects_bots_by_default() {
    let error = DefaultRejectingAuthorizationService
        .authorize_bot("bot-token", BotScope::User, None)
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorization_service_impl_rejects_bots_with_explicit_no_bot_authorizer() {
    let error = service_with_internal_auth(None)
        .authorize_bot("bot-token", BotScope::User, None)
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorize_bot_delegates_token_and_exact_acting_user_claims() {
    let claims = BotActingUserClaims {
        user_id: Some("macro|acting@example.com".to_string()),
        fusion_user_id: Some("fusion-acting-user".to_string()),
        organization_id: Some(42),
    };
    let authorizer = FakeBotAuthorizer::new(Ok(bot_authentication()));
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(None),
        authorizer.clone(),
        NoUserApiKeyAuthorizer,
    );

    let bot = service
        .authorize_bot("bot-token", BotScope::Team, Some(claims.clone()))
        .await
        .unwrap();

    assert_bot_authentication(&bot);
    assert_eq!(
        authorizer.calls(),
        vec![BotAuthorizationCall {
            bot_token: "bot-token".to_string(),
            bot_scope: BotScope::Team,
            acting_user: Some(claims),
        }]
    );
}

#[tokio::test]
async fn authorize_bot_passes_through_authorizer_errors() {
    for expected in [
        MacroAuthorizationError::InvalidCredentials,
        MacroAuthorizationError::ActingUserNotAuthorized,
        MacroAuthorizationError::BotScopeNotAuthorized,
        MacroAuthorizationError::Unavailable,
    ] {
        let service = MacroAuthorizationServiceImpl::new(
            FakeJwtValidator {
                result: Err(MacroAuthorizationError::InvalidCredentials),
            },
            internal_auth_config(None),
            FakeBotAuthorizer::new(Err(expected)),
            NoUserApiKeyAuthorizer,
        );

        let error = service
            .authorize_bot("bot-token", BotScope::User, None)
            .await
            .unwrap_err();

        assert_eq!(error.current_context(), &expected);
    }
}

#[tokio::test]
async fn authorize_constructs_user_context_from_validated_identity() {
    let permissions = HashSet::from(["documents:read".to_string(), "documents:write".to_string()]);
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Ok(ValidatedCredential {
                origin: CredentialOrigin::Session,
                identity: ValidatedIdentity {
                    agent_id: None,
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    user_id: "macro|user@example.com".to_string(),
                    fusion_user_id: "fusion-user-id".to_string(),
                    organization_id: Some(42),
                    permissions: Some(permissions.clone()),
                },
            }),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );

    let context = service.authorize("valid-jwt").await.unwrap();

    assert_eq!(context.user_id, "macro|user@example.com");
    assert_eq!(context.fusion_user_id, "fusion-user-id");
    assert_eq!(context.organization_id, Some(42));
    assert_eq!(context.permissions, Some(permissions));
}

#[tokio::test]
async fn authorize_internal_rejects_an_incorrect_key() {
    let service = service_with_internal_auth(None);

    let error = service
        .authorize_internal("secret-kex", InternalIdentityClaims::default())
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorize_internal_maps_explicit_identity_claims() {
    let service = service_with_internal_auth(Some("macro|default@example.com"));

    let context = service
        .authorize_internal(
            INTERNAL_API_KEY,
            InternalIdentityClaims {
                user_id: Some("macro|acting@example.com".to_string()),
                fusion_user_id: Some("fusion-user-id".to_string()),
                organization_id: Some(42),
            },
        )
        .await
        .unwrap()
        .expect("explicit user claim should establish an identity");

    assert_eq!(context.user_id, "macro|acting@example.com");
    assert_eq!(context.fusion_user_id, "fusion-user-id");
    assert_eq!(context.organization_id, Some(42));
    assert_eq!(context.permissions, None);
}

#[tokio::test]
async fn authorize_internal_uses_the_configured_default_user() {
    let service = service_with_internal_auth(Some("macro|default@example.com"));

    let context = service
        .authorize_internal(INTERNAL_API_KEY, InternalIdentityClaims::default())
        .await
        .unwrap()
        .expect("configured default user should establish an identity");

    assert_eq!(context.user_id, "macro|default@example.com");
    assert_eq!(context.fusion_user_id, "");
    assert_eq!(context.organization_id, None);
    assert_eq!(context.permissions, None);
}

#[tokio::test]
async fn authorize_internal_returns_none_without_an_identity() {
    let service = service_with_internal_auth(None);

    let context = service
        .authorize_internal(INTERNAL_API_KEY, InternalIdentityClaims::default())
        .await
        .unwrap();

    assert!(context.is_none());
}

#[tokio::test]
async fn authorize_propagates_expired_credentials() {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::CredentialsExpired),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );

    let error = service.authorize("expired-jwt").await.unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::CredentialsExpired
    );
}

#[tokio::test]
async fn authorize_propagates_invalid_credentials() {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );

    let error = service.authorize("invalid-jwt").await.unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn no_user_api_key_authorizer_rejects_user_api_keys() {
    let error = NoUserApiKeyAuthorizer
        .authorize_user_api_key("mak_secret")
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorization_service_trait_rejects_user_api_keys_by_default() {
    let error = DefaultRejectingAuthorizationService
        .authorize_user_api_key("mak_secret")
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

#[tokio::test]
async fn authorization_service_impl_rejects_user_api_keys_with_explicit_no_authorizer() {
    let error = service_with_internal_auth(None)
        .authorize_user_api_key("mak_secret")
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

fn api_key_user_context() -> UserContext {
    UserContext {
        user_id: "macro|api-key@example.com".to_string(),
        fusion_user_id: "fusion-api-key-user".to_string(),
        permissions: None,
        organization_id: Some(42),
    }
}

#[tokio::test]
async fn authorize_user_api_key_delegates_the_exact_key() {
    let authorizer = FakeUserApiKeyAuthorizer::new(Ok(api_key_user_context()));
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        authorizer.clone(),
    );

    let authorized = service.authorize_user_api_key("mak_secret").await.unwrap();
    let context = authorized.user_context;

    assert_eq!(context.user_id, "macro|api-key@example.com");
    assert_eq!(context.fusion_user_id, "fusion-api-key-user");
    assert_eq!(context.organization_id, Some(42));
    assert_eq!(context.permissions, None);
    assert_eq!(authorizer.calls(), vec!["mak_secret".to_string()]);
}

#[tokio::test]
async fn authorize_user_api_key_passes_through_authorizer_errors() {
    for expected in [
        MacroAuthorizationError::InvalidCredentials,
        MacroAuthorizationError::Unavailable,
    ] {
        let service = MacroAuthorizationServiceImpl::new(
            FakeJwtValidator {
                result: Err(MacroAuthorizationError::InvalidCredentials),
            },
            internal_auth_config(None),
            NoBotAuthorizer,
            FakeUserApiKeyAuthorizer::new(Err(expected)),
        );

        let error = service
            .authorize_user_api_key("mak_secret")
            .await
            .unwrap_err();

        assert_eq!(error.current_context(), &expected);
    }
}

#[tokio::test]
async fn authorize_identity_keeps_verified_agent_and_owner() {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Ok(ValidatedCredential {
                origin: CredentialOrigin::MacroApiJwt,
                identity: ValidatedIdentity {
                    agent_id: Some(bot_id::MACRO_NEW_BOT_ID),
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    user_id: "macro|owner@example.com".into(),
                    fusion_user_id: "fusion-owner".into(),
                    organization_id: Some(42),
                    permissions: None,
                },
            }),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let credential = service.authorize_identity("signed-token").await.unwrap();
    assert_eq!(credential.origin, CredentialOrigin::MacroApiJwt);
    let identity = credential.identity;
    assert_eq!(identity.agent_id, Some(bot_id::MACRO_NEW_BOT_ID));
    assert_eq!(identity.user_id, "macro|owner@example.com");
    assert_eq!(
        service.authorize("signed-token").await.unwrap().user_id,
        identity.user_id
    );
}

#[tokio::test]
async fn authorize_delegated_user_api_key_delegates_the_key_and_grant() {
    let authorizer =
        FakeUserApiKeyAuthorizer::new(Err(MacroAuthorizationError::InvalidCredentials));
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(None),
        NoBotAuthorizer,
        authorizer.clone(),
    );
    let grant_id = uuid::Uuid::now_v7();

    let error = service
        .authorize_delegated_user_api_key("mak_secret", grant_id)
        .await
        .unwrap_err();

    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
    assert_eq!(
        authorizer.calls(),
        vec![format!("mak_secret via {grant_id}")]
    );
}

#[tokio::test]
async fn delegation_is_refused_without_a_user_api_key_authorizer() {
    let error = service_with_internal_auth(None)
        .authorize_delegated_user_api_key("mak_secret", uuid::Uuid::now_v7())
        .await
        .unwrap_err();
    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
    let error = DefaultRejectingAuthorizationService
        .authorize_delegated_user_api_key("mak_secret", uuid::Uuid::now_v7())
        .await
        .unwrap_err();
    assert_eq!(
        error.current_context(),
        &MacroAuthorizationError::InvalidCredentials
    );
}

/// Runs `work` with spans exported to memory and returns every exported
/// span's attributes, as `name: key=value` lines.
async fn exported_span_attributes(work: impl std::future::Future<Output = ()>) -> Vec<String> {
    use opentelemetry::trace::TracerProvider as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    let exporter = opentelemetry_sdk::trace::InMemorySpanExporter::default();
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _guard = tracing::subscriber::set_default(subscriber);
    work.await;
    provider.force_flush().expect("flush");
    exporter
        .get_finished_spans()
        .expect("finished spans")
        .iter()
        .flat_map(|span| {
            span.attributes
                .iter()
                .map(|kv| format!("{}: {}={}", span.name, kv.key, kv.value))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[derive(Clone)]
struct FakeHarnessAuthorizer;

impl crate::ports::HarnessAuthorizer for FakeHarnessAuthorizer {
    async fn authorize_harness(
        &self,
        _harness_token: &str,
        _acting_user_claim: Option<String>,
    ) -> Result<crate::models::HarnessAuthentication, Report<MacroAuthorizationError>> {
        Ok(crate::models::HarnessAuthentication {
            harness_id: harness_id::HarnessId::TEST_A,
            token_id: TOKEN_ID,
            owner: crate::models::HarnessAuthorizationOwner::User {
                user_id: "macro|owner@example.com".to_string(),
            },
            acting_user: bot_authentication()
                .acting_user
                .expect("bot authentication has an acting user"),
        })
    }
}

#[tokio::test]
async fn authorization_spans_record_opaque_ids_never_the_users_email() {
    let service = MacroAuthorizationServiceImpl::new(
        FakeJwtValidator {
            result: Err(MacroAuthorizationError::InvalidCredentials),
        },
        internal_auth_config(None),
        FakeBotAuthorizer::new(Ok(bot_authentication())),
        FakeUserApiKeyAuthorizer::new(Ok(api_key_user_context())),
    )
    .with_harness_authorizer(FakeHarnessAuthorizer);

    let lines = exported_span_attributes(async {
        service
            .authorize_bot("bot-token", BotScope::Team, None)
            .await
            .unwrap();
        service
            .authorize_harness("harness-token", None)
            .await
            .unwrap();
        service.authorize_user_api_key("mak_secret").await.unwrap();
        service
            .authorize_delegated_user_api_key("mak_secret", Uuid::from_u128(4))
            .await
            .unwrap();
    })
    .await;
    for expected in [
        format!("authorize_bot: bot_id={BOT_ID}"),
        "authorize_bot: acting_fusion_user_id=fusion-acting-user".to_string(),
        "authorize_harness: acting_fusion_user_id=fusion-acting-user".to_string(),
        "authorize_user_api_key: fusion_user_id=fusion-api-key-user".to_string(),
        "authorize_delegated_user_api_key: fusion_user_id=fusion-api-key-user".to_string(),
    ] {
        assert!(lines.contains(&expected), "missing {expected}: {lines:#?}");
    }
    assert!(
        lines
            .iter()
            .all(|line| !line.contains('@') && !line.contains("secret")),
        "{lines:#?}"
    );
}
