use super::*;
use ::axum::http::header;
use macro_authorization_core::models::AccountManagerCredential;
use macro_authorization_core::models::AuthorizedUserApiKey;
use macro_authorization_core::models::InternalIdentityClaims;
use macro_authorization_core::models::MacroAuthorizationError;
use macro_authorization_core::models::ValidatedCredential;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// Counts credential checks: `agent`, `routine` and `person` are JWTs signed
/// for an agent, a routine run and nobody; user API keys `manager`, `own`
/// and `down` are a manager's credential, the person's own key and a lookup
/// that fails, and any other key is unknown.
#[derive(Clone, Default)]
struct Counting {
    jwt_checks: Arc<AtomicUsize>,
    api_key_lookups: Arc<AtomicUsize>,
}

impl MacroAuthorizationService for Counting {
    async fn authorize(&self, _: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        unreachable!("only authorize_identity is used")
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.jwt_checks.fetch_add(1, Ordering::SeqCst);
        if !matches!(jwt, "agent" | "routine" | "person") {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        let mut credential = ValidatedCredential::session(UserContext {
            user_id: "macro|owner@example.com".to_owned(),
            fusion_user_id: "fusion-user-id".to_owned(),
            organization_id: None,
            permissions: None,
        });
        credential.identity.agent_id = (jwt == "agent").then_some(bot_id::MACRO_AI_BOT_ID);
        credential.identity.routine_id = (jwt == "routine").then(uuid::Uuid::nil);
        Ok(credential)
    }

    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        self.api_key_lookups.fetch_add(1, Ordering::SeqCst);
        let account_manager = match api_key {
            "manager" => Some(AccountManagerCredential {
                grant_id: uuid::Uuid::nil(),
                manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com".to_owned())
                    .unwrap(),
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            "own" => None,
            "down" => return Err(Report::new(MacroAuthorizationError::Unavailable)),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(AuthorizedUserApiKey {
            user_context: UserContext {
                user_id: "macro|owner@example.com".to_owned(),
                fusion_user_id: "fusion-user-id".to_owned(),
                organization_id: None,
                permissions: None,
            },
            account_manager,
        })
    }

    async fn authorize_internal(
        &self,
        _: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        unreachable!("internal credentials are never checked here")
    }
}

async fn is_program(service: &Counting, request: Request) -> bool {
    request_is_program(
        request,
        &MacroAuthorizationState::new(Arc::new(service.clone())),
    )
    .await
    .1
}

fn bearer(token: &str) -> Request {
    Request::get("/")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn a_jwt_signed_for_a_program_counts_and_a_persons_does_not() {
    let service = Counting::default();
    assert!(is_program(&service, bearer("agent")).await);
    assert!(is_program(&service, bearer("routine")).await);
    assert!(!is_program(&service, bearer("person")).await);
    assert!(!is_program(&service, bearer("not-a-jwt")).await);
    let query = Request::get("/?limit=5&macro-api-token=agent")
        .body(Body::empty())
        .unwrap();
    assert!(is_program(&service, query).await);
    let header = Request::get("/")
        .header(super::super::CODE_EXECUTION_HEADER, "1")
        .body(Body::empty())
        .unwrap();
    assert!(is_program(&service, header).await);
    assert_eq!(
        service.jwt_checks.load(Ordering::SeqCst),
        5,
        "one signature check per JWT"
    );
}

/// A request a manager's grant can reach (`GET /documents/{id}` in the
/// scope catalog), so the route's own authorization admits it.
fn api_key(key: &str) -> Request {
    Request::get("/documents/doc-1")
        .header(super::super::USER_API_KEY_HEADER, key)
        .body(Body::empty())
        .unwrap()
}

/// Both a person's own key and a manager's are `mak_` keys, so only the
/// lookup tells them apart: a manager's credential counts as a program, the
/// person's own key doesn't, and neither does a key that doesn't verify (the
/// route rejects it). A lookup that fails counts as a program.
#[tokio::test]
async fn a_user_api_key_counts_only_when_it_is_an_account_managers() {
    let service = Counting::default();
    assert!(is_program(&service, api_key("manager")).await);
    assert!(!is_program(&service, api_key("own")).await);
    assert!(!is_program(&service, api_key("unknown")).await);
    assert!(is_program(&service, api_key("down")).await);

    // A cookie riding along doesn't change which credential authenticates.
    let request = Request::get("/")
        .header(super::super::USER_API_KEY_HEADER, "manager")
        .header(header::COOKIE, "macro-access-token=person")
        .body(Body::empty())
        .unwrap();
    assert!(is_program(&service, request).await);
    assert_eq!(service.jwt_checks.load(Ordering::SeqCst), 0);
}

/// The route's own authorization reuses the key the middleware resolved, so
/// a manager's request costs one lookup, as it did before.
#[tokio::test]
async fn the_route_reuses_the_resolved_key() {
    let service = Counting::default();
    let state = MacroAuthorizationState::new(Arc::new(service.clone()));
    let (request, program) = request_is_program(api_key("manager"), &state).await;
    assert!(program);
    let (parts, _) = request.into_parts();
    let user =
        super::super::user_api_key::authorize_user_api_key_request::<_, Counting>(&parts, &state)
            .await
            .unwrap_or_else(|_| panic!("the manager key authenticates"));
    assert!(matches!(
        user.origin,
        macro_authorization_core::models::CredentialOrigin::AccountManager(_)
    ));
    assert_eq!(service.api_key_lookups.load(Ordering::SeqCst), 1);
}

/// The kept answer is for the key it resolved: a request whose key differs
/// from it is looked up afresh.
#[tokio::test]
async fn a_resolved_key_never_answers_for_another_key() {
    let service = Counting::default();
    let state = MacroAuthorizationState::new(Arc::new(service.clone()));
    let (request, _) = request_is_program(api_key("manager"), &state).await;
    let (mut parts, _) = request.into_parts();
    parts
        .headers
        .insert(super::super::USER_API_KEY_HEADER, "own".parse().unwrap());
    let user =
        super::super::user_api_key::authorize_user_api_key_request::<_, Counting>(&parts, &state)
            .await
            .unwrap_or_else(|_| panic!("the person's key authenticates"));
    assert_eq!(
        user.origin,
        macro_authorization_core::models::CredentialOrigin::UserApiKey
    );
    assert_eq!(service.api_key_lookups.load(Ordering::SeqCst), 2);
}
