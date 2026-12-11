//! Who may grant access through the routes, before the service runs.
use std::sync::Arc;

use access_requests_core::{
    models::*,
    ports::{RequestRepository, RequestTransaction, SystemClock},
    service::AccessRequestService,
};
use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use entity_access_core::ports::NoOpEntityAccessService;
use macro_authorization_core::{
    models::{
        AccountManagerCredential, AuthorizedUserApiKey, InternalIdentityClaims,
        MacroAuthorizationError, ValidatedCredential,
    },
    ports::MacroAuthorizationService,
};
use macro_authorization_inbound::{MacroAuthorizationState, USER_API_KEY_HEADER};
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use permissions_types::{share_permission::access_level::AccessLevel, sharing::SharingFacts};
use rootcause::Report;
use tower::ServiceExt;
use uuid::Uuid;

use super::{AccessRequestsRouterState, router};

const OWNER: &str = "macro|owner@example.com";
const MANAGER_API_KEY: &str = "mak_manager";

/// `valid` is the owner's session; `mak_manager` an account manager's key
/// for the same account.
#[derive(Clone)]
struct FakeAuthorization;

fn owner_context() -> UserContext {
    UserContext {
        user_id: OWNER.to_owned(),
        fusion_user_id: "fusion-owner".to_owned(),
        organization_id: None,
        permissions: None,
    }
}

impl MacroAuthorizationService for FakeAuthorization {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        match jwt {
            "valid" => Ok(owner_context()),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        if api_key != MANAGER_API_KEY {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(AuthorizedUserApiKey {
            user_context: owner_context(),
            account_manager: Some(AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com".to_owned())
                    .unwrap(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
        })
    }
}

/// A repository that can't open a transaction: a request that gets past the
/// routes' checks answers 500 here, one they refuse answers 403.
struct Unavailable;

enum Never {}

impl RequestTransaction for Never {
    fn facts(&self) -> &SharingFacts {
        match *self {}
    }
    async fn mine(
        &mut self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccessRequest>, RequestError> {
        match *self {}
    }
    async fn shares_team(
        &mut self,
        _: &MacroUserIdStr<'_>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<bool, RequestError> {
        match *self {}
    }
    async fn request(&mut self, _: Uuid) -> Result<Option<AccessRequest>, RequestError> {
        match *self {}
    }
    async fn pending(&mut self, _: u32, _: u32) -> Result<(Vec<AccessRequest>, i64), RequestError> {
        match *self {}
    }
    async fn save(&mut self, _: &AccessRequest) -> Result<(), RequestError> {
        match *self {}
    }
    async fn direct_access(&mut self) -> Result<Vec<DirectAccess>, RequestError> {
        match *self {}
    }
    async fn grant(
        &mut self,
        _: &MacroUserIdStr<'_>,
        _: Option<AccessLevel>,
        _: bool,
    ) -> Result<(), RequestError> {
        match *self {}
    }
    async fn stopped_residents(
        &mut self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Resident>, RequestError> {
        match *self {}
    }
    async fn enqueue(&mut self, _: RequestEvent) -> Result<(), RequestError> {
        match *self {}
    }
    async fn commit(self) -> Result<(), RequestError> {
        match self {}
    }
}

impl RequestRepository for Unavailable {
    type Transaction = Never;
    async fn begin(&self, _: ShareEntity) -> Result<Never, RequestError> {
        Err(RequestError::Internal(rootcause::report!("unavailable")))
    }
    async fn claim_events(&self) -> Result<Vec<RequestEvent>, RequestError> {
        Ok(Vec::new())
    }
    async fn delivered(&self, _: Uuid) -> Result<(), RequestError> {
        Ok(())
    }
}

async fn send(method: &str, uri: String, body: &str, manager: bool) -> StatusCode {
    let state = AccessRequestsRouterState {
        service: Arc::new(AccessRequestService::new(
            Arc::new(Unavailable),
            Arc::new(NoOpEntityAccessService),
            SystemClock,
        )),
        authorization_state: MacroAuthorizationState::new(Arc::new(FakeAuthorization)),
    };
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    let request = if manager {
        request.header(USER_API_KEY_HEADER, MANAGER_API_KEY)
    } else {
        request.header(header::AUTHORIZATION, "Bearer valid")
    };
    router::<_, _, _, _, ()>(state)
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap()
        .status()
}

/// A grant outlasts an account manager's revocation and can reach any
/// account, so a manager's key may not grant access, directly or by
/// approving a request.
/// The owner's session gets past the check to the service.
#[tokio::test]
async fn an_account_manager_cannot_grant_access() {
    let document = Uuid::from_u128(1);
    let direct = format!("/document/{document}/direct-access/macro|outsider@example.com");
    let resolve = format!(
        "/document/{document}/access-requests/{}/resolve",
        Uuid::nil()
    );
    let grant = r#"{"accessLevel":"view"}"#;
    let approve = r#"{"revision":1,"grantedLevel":"view"}"#;

    for (method, uri, body) in [("PUT", &direct, grant), ("POST", &resolve, approve)] {
        assert_eq!(
            send(method, uri.clone(), body, true).await,
            StatusCode::FORBIDDEN,
            "{method} {uri}"
        );
        assert_eq!(
            send(method, uri.clone(), body, false).await,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{method} {uri}"
        );
    }

    let remove = r#"{"accessLevel":null}"#;
    let deny = r#"{"revision":1,"grantedLevel":null}"#;
    // Grants are outside every scope a manager's grant can hold, so the
    // scope check refuses its key before the handler even when it only takes
    // access away; the owner's session still reaches the service.
    for (method, uri, body) in [("PUT", &direct, remove), ("POST", &resolve, deny)] {
        assert_eq!(
            send(method, uri.clone(), body, true).await,
            StatusCode::FORBIDDEN,
            "{method} {uri}"
        );
        assert_eq!(
            send(method, uri.clone(), body, false).await,
            StatusCode::INTERNAL_SERVER_ERROR,
            "{method} {uri}"
        );
    }
}
