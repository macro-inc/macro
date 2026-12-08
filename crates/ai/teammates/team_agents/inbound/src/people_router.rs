//! `GET /teammates/{agent_user_id}/people` and `.../people/{person_key}`: who an
//! agent teammate knows, for its owner, read from its computer
//! ([`team_agents_core::people`]). agent_harness_service mounts it, since only
//! it reaches computers.
//!
//! Answers are never cached (`no-store`), and nothing about a person is
//! recorded on spans or logs: only counts and the agent's telemetry id.

use std::borrow::Cow;
use std::sync::Arc;

use axum::{
    Router,
    extract::{FromRef, Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationState,
    UserOrInternalAuthorization, UserOrInternalCaller, is_program_run,
};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_error_response::ErrorResponse;
use serde::{Deserialize, Serialize};
use tracing::Instrument as _;
use tracing::field::Empty;

use team_agents_core::people::{
    PeopleAnswer, PeopleError, PeopleService, PersonAnswer, PersonKey, UnavailableReason, Viewer,
};

#[cfg(test)]
mod test;

/// Router state.
pub struct PeopleRouterState<S, Auth> {
    /// The people read.
    pub service: Arc<S>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<S, Auth> Clone for PeopleRouterState<S, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<S, Auth> FromRef<PeopleRouterState<S, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &PeopleRouterState<S, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The two People routes, at their full paths.
pub fn people_router<S, Auth, T>(state: PeopleRouterState<S, Auth>) -> Router<T>
where
    S: PeopleService,
    Auth: MacroAuthorizationService,
    T: Send + Sync + 'static,
{
    Router::new()
        .route(
            "/teammates/{agent_user_id}/people",
            get(list_teammate_people::<S, Auth>),
        )
        .route(
            "/teammates/{agent_user_id}/people/{person_key}",
            get(get_teammate_person::<S, Auth>),
        )
        .with_state(state)
}

/// The teammate.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct TeammatePath {
    /// The agent teammate's Macro user id.
    pub agent_user_id: String,
}

/// The teammate and one person it knows.
#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Path)]
pub struct TeammatePersonPath {
    /// The agent teammate's Macro user id.
    pub agent_user_id: String,
    /// The person's key, from the list.
    pub person_key: String,
}

/// What a read did, for its span.
enum Outcome {
    Ready { count: usize, unreadable: u32 },
    Asleep,
    Unavailable(UnavailableReason),
}

impl Outcome {
    fn name(&self) -> &'static str {
        match self {
            Self::Ready { .. } => "ready",
            Self::Asleep => "asleep",
            Self::Unavailable(reason) => reason.into(),
        }
    }
}

impl From<&PeopleAnswer> for Outcome {
    fn from(answer: &PeopleAnswer) -> Self {
        match answer {
            PeopleAnswer::Ready(list) => Self::Ready {
                count: list.people.len(),
                unreadable: list.unreadable,
            },
            PeopleAnswer::Asleep => Self::Asleep,
            PeopleAnswer::Unavailable { reason } => Self::Unavailable(*reason),
        }
    }
}

impl From<&PersonAnswer> for Outcome {
    fn from(answer: &PersonAnswer) -> Self {
        match answer {
            PersonAnswer::Ready(card) => Self::Ready {
                count: usize::from(card.person.is_some()),
                unreadable: 0,
            },
            PersonAnswer::Asleep => Self::Asleep,
            PersonAnswer::Unavailable { reason } => Self::Unavailable(*reason),
        }
    }
}

/// The request's span: `op` is `list` or `card`.
fn request_span(op: &'static str, agent_user_id: &str) -> tracing::Span {
    tracing::info_span!(
        "teammate.people.read_request",
        agent.user.id = %agent_credentials::telemetry_id(agent_user_id),
        op,
        outcome = Empty,
        http.response.status_code = Empty,
        people.count = Empty,
        people.unreadable = Empty,
        answer.bytes = Empty,
        otel.status_code = Empty,
    )
}

/// A refusal, recorded on `span`.
fn refusal(span: &tracing::Span, status: StatusCode, outcome: &'static str) -> Response {
    span.record("http.response.status_code", i64::from(status.as_u16()));
    span.record("outcome", outcome);
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    let message = match status {
        StatusCode::NOT_FOUND => "no such teammate",
        StatusCode::BAD_REQUEST => "that is not a person key",
        _ => "try again",
    };
    (
        status,
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(ErrorResponse {
            message: Cow::Borrowed(message),
        }),
    )
        .into_response()
}

/// A domain error, recorded on `span`. Not found is the same answer for a
/// missing teammate and one the viewer may not read.
fn failed(span: &tracing::Span, error: PeopleError) -> Response {
    match error {
        PeopleError::NotFound => refusal(span, StatusCode::NOT_FOUND, "not_found"),
        PeopleError::Internal(error) => {
            tracing::error!(parent: span, error = ?error, "could not read a teammate's people");
            refusal(span, StatusCode::SERVICE_UNAVAILABLE, "unavailable")
        }
    }
}

/// The answer, recorded on `span`: its outcome, counts and size.
fn answered<A: Serialize>(span: &tracing::Span, outcome: Outcome, answer: &A) -> Response {
    let body = match serde_json::to_vec(answer) {
        Ok(body) => body,
        Err(error) => {
            tracing::error!(parent: span, error = %error, "could not encode a teammate's people");
            return refusal(span, StatusCode::SERVICE_UNAVAILABLE, "unavailable");
        }
    };
    span.record("http.response.status_code", 200_i64);
    span.record("outcome", outcome.name());
    span.record(
        "answer.bytes",
        i64::try_from(body.len()).unwrap_or(i64::MAX),
    );
    if let Outcome::Ready { count, unreadable } = outcome {
        span.record("people.count", i64::try_from(count).unwrap_or(i64::MAX));
        span.record("people.unreadable", i64::from(unreadable));
    }
    (
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

/// Who asks: a person with their own credential, or a program acting for
/// them. An internal service acting for the owner is no person here:
/// nothing internal reads this, so it is refused like a program.
fn viewer(caller: &UserOrInternalAuthorization, headers: &HeaderMap) -> Viewer {
    let program = caller.caller == UserOrInternalCaller::Internal
        || is_program_run(caller.user.attribution(), headers);
    if program {
        Viewer::Program
    } else {
        Viewer::Person(caller.user.macro_user_id.clone())
    }
}

/// Everyone an agent teammate knows, with how it feels about each, worked
/// out by its computer now. Only its owner (the person who invited it,
/// while on its team; else the team's owner) reads it, with their own
/// credential: anyone else, and any program, gets 404. A computer that
/// sleeps is not woken: the answer says so. Never cached.
#[utoipa::path(
    get,
    tag = "teammates",
    operation_id = "list_teammate_people",
    path = "/teammates/{agent_user_id}/people",
    params(TeammatePath),
    responses(
        (status = 200, body = PeopleAnswer),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    )
)]
pub async fn list_teammate_people<S, Auth>(
    State(state): State<PeopleRouterState<S, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<TeammatePath>,
) -> Response
where
    S: PeopleService,
    Auth: MacroAuthorizationService,
{
    let span = request_span("list", &path.agent_user_id);
    async {
        let Ok(agent) = MacroUserIdStr::parse_from_str(&path.agent_user_id) else {
            return refusal(&span, StatusCode::NOT_FOUND, "not_found");
        };
        let viewer = viewer(&caller.authorization, &headers);
        match state.service.list(viewer, &agent.into_owned()).await {
            Ok(answer) => answered(&span, Outcome::from(&answer), &answer),
            Err(error) => failed(&span, error),
        }
    }
    .instrument(span.clone())
    .await
}

/// One person an agent teammate knows: its feeling over time, the notable
/// things they did (a private one without its note), and its shared words
/// about them; `person` is `null` when it has no record of them. Same
/// access as the list.
#[utoipa::path(
    get,
    tag = "teammates",
    operation_id = "get_teammate_person",
    path = "/teammates/{agent_user_id}/people/{person_key}",
    params(TeammatePersonPath),
    responses(
        (status = 200, body = PersonAnswer),
        (status = 400, body = ErrorResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 503, body = ErrorResponse),
    )
)]
pub async fn get_teammate_person<S, Auth>(
    State(state): State<PeopleRouterState<S, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<TeammatePersonPath>,
) -> Response
where
    S: PeopleService,
    Auth: MacroAuthorizationService,
{
    let span = request_span("card", &path.agent_user_id);
    async {
        let Ok(agent) = MacroUserIdStr::parse_from_str(&path.agent_user_id) else {
            return refusal(&span, StatusCode::NOT_FOUND, "not_found");
        };
        let Ok(key) = PersonKey::parse(&path.person_key) else {
            return refusal(&span, StatusCode::BAD_REQUEST, "invalid_input");
        };
        let viewer = viewer(&caller.authorization, &headers);
        match state.service.card(viewer, &agent.into_owned(), &key).await {
            Ok(answer) => answered(&span, Outcome::from(&answer), &answer),
            Err(error) => failed(&span, error),
        }
    }
    .instrument(span.clone())
    .await
}
