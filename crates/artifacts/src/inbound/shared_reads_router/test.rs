use axum::body::Body;
use axum::http::{Request as HttpRequest, header};
use macro_authorization::{
    CredentialOrigin, InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential,
};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt as _;

use super::*;

const PERSON: &str = "macro|owner@example.com";

/// Verifies bearer tokens, all for the same person: `person` is their own
/// session; `page` is signed for an artifact's page, `agent` for an agent
/// run and `routine` for a routine run; `key` is their API key and `sdk` an
/// unattributed SDK or MCP token.
#[derive(Clone)]
struct FourCredentials;

impl MacroAuthorizationService for FourCredentials {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        match jwt {
            "person" | "page" | "agent" | "routine" | "key" | "sdk" => Ok(UserContext {
                user_id: PERSON.to_owned(),
                fusion_user_id: "fusion-owner".to_owned(),
                organization_id: None,
                permissions: None,
            }),
            _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        }
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        let mut credential = ValidatedCredential::session(self.authorize(jwt).await?);
        match jwt {
            "page" => credential.identity.artifact_id = Some(Uuid::nil()),
            "agent" => credential.identity.agent_id = Some(bot_id::MACRO_AI_BOT_ID),
            "routine" => credential.identity.routine_id = Some(Uuid::nil()),
            "key" => {
                credential.origin = CredentialOrigin::UserApiKey;
                return Ok(credential);
            }
            "sdk" => {}
            _ => return Ok(credential),
        }
        credential.origin = CredentialOrigin::MacroApiJwt;
        Ok(credential)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

fn guarded() -> Router {
    Router::new()
        .route("/decide", get(|| async { "decided" }))
        .route_layer(middleware::from_fn_with_state(
            MacroAuthorizationState::new(Arc::new(FourCredentials)),
            person_only::<FourCredentials>,
        ))
}

async fn status_for(bearer: Option<&str>) -> StatusCode {
    let mut request = HttpRequest::get("/decide");
    if let Some(bearer) = bearer {
        request = request.header(header::AUTHORIZATION, format!("Bearer {bearer}"));
    }
    guarded()
        .oneshot(request.body(Body::empty()).expect("request builds"))
        .await
        .expect("router answers")
        .status()
}

/// The owner in the app previews, approves, revokes and refreshes; the same
/// owner's credential lent to a page, an agent or a routine, or used by a
/// script through an API key or SDK token, does none of them, so a page the
/// owner opens never reads a preview's rows and no program approves a read.
#[tokio::test]
async fn only_a_person_reaches_the_owners_decisions() {
    assert_eq!(status_for(Some("person")).await, StatusCode::OK);
    for program in ["page", "agent", "routine", "key", "sdk"] {
        assert_eq!(
            status_for(Some(program)).await,
            StatusCode::FORBIDDEN,
            "{program}"
        );
    }
    assert_eq!(status_for(None).await, StatusCode::UNAUTHORIZED);
}
