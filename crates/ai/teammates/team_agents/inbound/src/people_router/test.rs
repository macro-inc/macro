use std::sync::Mutex;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use macro_authorization_core::models::{
    CredentialOrigin, InternalAuthConfig, MacroAuthorizationError, ValidatedCredential,
    ValidatedIdentity,
};
use macro_authorization_core::ports::{JwtValidator, NoBotAuthorizer, NoUserApiKeyAuthorizer};
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use macro_authorization_inbound::CODE_EXECUTION_HEADER;
use tower::ServiceExt as _;

use super::*;
use team_agents_core::people::{PeopleList, PersonCard};

const OWNER: &str = "macro|owner@example.com";
const AGENT: &str = "macro|ada@agents.example.com";
/// [`AGENT`], percent-encoded.
const AGENT_IN_PATH: &str = "macro%7Cada%40agents.example.com";
const KEY: &str = "0123456789abcdef";

/// "owner" signs in with a session.
#[derive(Clone)]
struct Sessions;

impl JwtValidator for Sessions {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, rootcause::Report<MacroAuthorizationError>> {
        if jwt != "owner" {
            return Err(rootcause::Report::new(
                MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(ValidatedCredential {
            origin: CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: OWNER.to_owned(),
                fusion_user_id: "fusion".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// Answers every read with `answer` (or not found), remembering who asked.
struct Answers {
    found: bool,
    viewers: Mutex<Vec<Viewer>>,
}

impl PeopleService for Answers {
    async fn list(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<PeopleAnswer, PeopleError> {
        assert_eq!(agent.as_ref(), AGENT);
        self.viewers.lock().unwrap().push(viewer);
        if !self.found {
            return Err(PeopleError::NotFound);
        }
        Ok(PeopleAnswer::Ready(PeopleList {
            as_of: "2026-12-04T10:00:00Z".parse().unwrap(),
            people: Vec::new(),
            unreadable: 0,
        }))
    }

    async fn card(
        &self,
        viewer: Viewer,
        _agent: &MacroUserIdStr<'_>,
        key: &PersonKey,
    ) -> Result<PersonAnswer, PeopleError> {
        assert_eq!(key.as_str(), KEY);
        self.viewers.lock().unwrap().push(viewer);
        if !self.found {
            return Err(PeopleError::NotFound);
        }
        Ok(PersonAnswer::Ready(Box::new(PersonCard {
            as_of: "2026-12-04T10:00:00Z".parse().unwrap(),
            person: None,
        })))
    }
}

async fn get(
    found: bool,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, Option<String>, String, Vec<Viewer>) {
    let service = Arc::new(Answers {
        found,
        viewers: Mutex::new(Vec::new()),
    });
    let authorization = MacroAuthorizationServiceImpl::new(
        Sessions,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let app: Router = people_router(PeopleRouterState {
        service: Arc::clone(&service),
        authorization_state: MacroAuthorizationState::new(Arc::new(authorization)),
    });
    let mut request = Request::builder().uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cache = response
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|value| value.to_str().unwrap().to_owned());
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let viewers = service.viewers.lock().unwrap().clone();
    (
        status,
        cache,
        String::from_utf8(body.to_vec()).unwrap(),
        viewers,
    )
}

const SIGNED_IN: (&str, &str) = ("authorization", "Bearer owner");

fn list_uri() -> String {
    format!("/teammates/{AGENT_IN_PATH}/people")
}

fn card_uri(key: &str) -> String {
    format!("/teammates/{AGENT_IN_PATH}/people/{key}")
}

#[tokio::test]
async fn the_owner_gets_the_answer_never_cached() {
    let (status, cache, body, viewers) = get(true, &list_uri(), &[SIGNED_IN]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "state": "ready", "asOf": "2026-12-04T10:00:00Z", "people": [], "unreadable": 0 })
    );
    assert_eq!(
        viewers,
        [Viewer::Person(
            MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned()
        )]
    );

    let (status, cache, body, _) = get(true, &card_uri(KEY), &[SIGNED_IN]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "state": "ready", "asOf": "2026-12-04T10:00:00Z", "person": null })
    );
}

#[tokio::test]
async fn a_program_is_passed_on_as_one() {
    let (status, _, _, viewers) = get(
        true,
        &list_uri(),
        &[SIGNED_IN, (CODE_EXECUTION_HEADER, "1")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(viewers, [Viewer::Program]);
}

#[tokio::test]
async fn an_internal_service_acting_for_the_owner_is_no_person() {
    let (status, _, _, viewers) = get(
        true,
        &list_uri(),
        &[
            (
                macro_authorization_inbound::INTERNAL_API_KEY_HEADER,
                "test-internal-key",
            ),
            (
                macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER,
                OWNER,
            ),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(viewers, [Viewer::Program]);
}

#[tokio::test]
async fn refusals_are_not_found_and_say_nothing_more() {
    let (status, cache, body, _) = get(false, &list_uri(), &[SIGNED_IN]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(cache.as_deref(), Some("no-store"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "message": "no such teammate" })
    );

    // Not a user id: the same 404, without asking the service.
    let (status, _, _, viewers) = get(true, "/teammates/not-a-user/people", &[SIGNED_IN]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(viewers.is_empty());
}

#[tokio::test]
async fn a_malformed_key_is_a_bad_request() {
    let (status, _, _, viewers) = get(true, &card_uri("NOT-A-KEY"), &[SIGNED_IN]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(viewers.is_empty());
}

#[tokio::test]
async fn no_credential_is_unauthorized() {
    let (status, _, _, viewers) = get(true, &list_uri(), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(viewers.is_empty());
}
