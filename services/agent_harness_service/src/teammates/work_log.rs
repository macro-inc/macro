//! The work log's routes: the rows a teammate's runtime writes, and the read
//! people on its team make.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike as _, user_id::MacroUserIdStr};
use teammate_work_log_core::models::RefusedLink;
use tracing::{Instrument, field::Empty};
use uuid::Uuid;
use {
    entity_access_core::models::AccessError, entity_access_core::models::ViewAccessLevel,
    entity_access_core::ports::EntityAccessService,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
};
use {
    teammate_work_log_core::models::EntityLink, teammate_work_log_core::models::NewWorkLog,
    teammate_work_log_core::models::WorkLogCursor, teammate_work_log_core::models::WorkLogError,
    teammate_work_log_core::models::WorkLogEvent, teammate_work_log_core::models::WorkLogKind,
    teammate_work_log_core::models::WorkLogPage, teammate_work_log_core::models::WriteOutcome,
    teammate_work_log_core::ports::EntityVisibility,
    teammate_work_log_core::service::WorkLogService,
    teammate_work_log_outbound::pg_work_log::PgWorkLog,
};

use super::{Access, BAD_WAKE, HarnessTeams, TeammateRoutes, caller, named_wake, refusal};

/// The work log the harness serves.
pub(crate) type WorkLog = WorkLogService<PgWorkLog, HarnessEntityVisibility, HarnessTeams>;

/// Compose the work log on the harness's pool, entity access and teams.
pub(crate) fn work_log(
    pool: sqlx::PgPool,
    access: Arc<Access>,
    teams: HarnessTeams,
) -> Arc<WorkLog> {
    Arc::new(WorkLogService::new(
        PgWorkLog::new(pool),
        HarnessEntityVisibility { access },
        teams,
    ))
}

/// Who can view an entity, from entity access.
pub(crate) struct HarnessEntityVisibility {
    access: Arc<Access>,
}

impl EntityVisibility for HarnessEntityVisibility {
    async fn can_view(
        &self,
        user: &MacroUserIdStr<'_>,
        link: &EntityLink,
    ) -> Result<bool, rootcause::Report> {
        match self
            .access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                user,
                None,
                &link.entity_id,
                link.entity_type,
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(
                AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_)
                | AccessError::NotFound(_)
                | AccessError::BadRequest(_),
            ) => Ok(false),
            Err(error @ (AccessError::Unavailable(_) | AccessError::Internal(_))) => {
                Err(rootcause::Report::new(error).into_dynamic())
            }
        }
    }
}

/// A row the runtime writes: `kind` and the `detail` that kind takes.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct WorkLogBody {
    id: Uuid,
    kind: WorkLogKind,
    task_id: Option<String>,
    summary: String,
    detail: Option<serde_json::Value>,
    entities: Vec<EntityLink>,
}

/// What a write says.
#[derive(serde::Serialize)]
struct Written {
    /// Whether the row is new (false: the same row was already there).
    written: bool,
}

/// `POST /brain/teammate/work-log`: a row the teammate's runtime writes, in
/// the wake `X-Macro-Agent-Session-Id` names, if any. Idempotent on its id.
pub(super) async fn write_work_log(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Json(body): Json<WorkLogBody>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.work_log.request",
        work_log.id = %body.id,
        work_log.kind = ?body.kind,
        work_log.refused_type = Empty,
        agent.wake.id = Empty,
        agent.user.id = Empty,
        agent.team.id = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = match caller(&state, &headers, &span).await {
            Ok(brain) => brain,
            Err(response) => return response,
        };
        let wake = match named_wake(&headers, Utc::now()) {
            Ok(wake) => wake,
            Err(_) => {
                return refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", BAD_WAKE);
            }
        };
        if let Some(wake) = wake {
            span.record("agent.wake.id", tracing::field::display(wake));
        }
        let event = match WorkLogEvent::from_parts(body.kind, body.detail) {
            Ok(event) => event,
            Err(error) => {
                return refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    &format!("the detail does not fit its kind: {error}"),
                );
            }
        };
        let row = NewWorkLog {
            id: body.id,
            agent: brain.user_id.clone(),
            team_id: brain.team_id,
            wake_id: wake.map(|wake| wake.0),
            task_id: body
                .task_id
                .map(|task| task.trim().to_string())
                .filter(|task| !task.is_empty()),
            event,
            summary: body.summary,
            links: body.entities,
            occurred_at: None,
        };
        match state.work_log.write_from_runtime(row).await {
            Ok(outcome) => {
                let written = outcome == WriteOutcome::Written;
                span.record("outcome", if written { "written" } else { "replayed" });
                span.record("http.response.status_code", 200);
                Json(Written { written }).into_response()
            }
            Err(WorkLogError::InvalidInput(message)) => {
                refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", &message)
            }
            Err(WorkLogError::NotVisible(refused)) => {
                span.record("work_log.refused_type", refused.name());
                refusal(
                    &span,
                    StatusCode::FORBIDDEN,
                    "not_visible",
                    &not_visible_message(refused),
                )
            }
            Err(WorkLogError::NotFound(what)) => refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no such {what}"),
            ),
            Err(WorkLogError::Conflict) => refusal(
                &span,
                StatusCode::CONFLICT,
                "conflict",
                "that id belongs to another row",
            ),
            Err(WorkLogError::Forbidden(message)) => {
                refusal(&span, StatusCode::FORBIDDEN, "forbidden", message)
            }
            Err(error @ WorkLogError::Internal(_)) => {
                tracing::error!(parent: &span, error = ?error, "could not write a work log row");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}

/// Why a runtime row was refused, for the runtime: which link, never its id.
fn not_visible_message(refused: RefusedLink) -> String {
    match refused {
        RefusedLink::Task => "the teammate cannot see the task it named: taskId is the id of a \
             Macro task it can open, not of one of its own jobs; leave it out when the work \
             had no Macro task"
            .to_string(),
        RefusedLink::Entity(entity_type) => {
            format!("the teammate cannot see the {entity_type} it linked")
        }
    }
}

/// Where a page of revert requests continues (`beforeAt` with `beforeId`).
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RevertRequestsQuery {
    before_at: Option<DateTime<Utc>>,
    before_id: Option<Uuid>,
}

/// `GET /brain/teammate/work-log/revert-requests`: a page of the requests to
/// revert one of its self changes, newest first, with `nextCursor` until the
/// last, for its runtime to act on. The runtime keeps which it acted on in
/// its own changes log.
pub(super) async fn revert_requests(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Query(query): Query<RevertRequestsQuery>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.work_log.revert_requests_request",
        agent.user.id = Empty,
        agent.team.id = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = match caller(&state, &headers, &span).await {
            Ok(brain) => brain,
            Err(response) => return response,
        };
        let before = match (query.before_at, query.before_id) {
            (Some(occurred_at), Some(id)) => Some(WorkLogCursor { occurred_at, id }),
            (None, None) => None,
            _ => {
                return refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    "beforeAt and beforeId go together",
                );
            }
        };
        match state.work_log.revert_requests(&brain.user_id, before).await {
            Ok(page) => {
                span.record("outcome", "read");
                span.record("http.response.status_code", 200);
                Json(serde_json::json!({
                    "requests": page.entries,
                    "nextCursor": page.next_cursor,
                }))
                .into_response()
            }
            Err(error) => {
                tracing::error!(parent: &span, error = ?error, "could not read revert requests");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}

/// What the people's teammate routes need.
pub(crate) struct WorkLogReads<Auth> {
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for WorkLogReads<Auth> {
    fn clone(&self) -> Self {
        Self {
            work_log: Arc::clone(&self.work_log),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Auth> FromRef<WorkLogReads<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &WorkLogReads<Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET /teammates/{agent_user_id}/work-log`, for people on the teammate's
/// team: the DM Activity tab's data; and its revert button, `POST
/// /teammates/{agent_user_id}/work-log/{log_id}/revert`.
pub(crate) fn work_log_reads_router<Auth>(state: WorkLogReads<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route(
            "/teammates/{agent_user_id}/work-log",
            get(read_work_log::<Auth>),
        )
        .route(
            "/teammates/{agent_user_id}/work-log/{log_id}/revert",
            post(request_revert::<Auth>),
        )
        .with_state(state)
}

/// The rows a page lists when the reader names no limit.
const DEFAULT_PAGE: u8 = 25;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkLogQuery {
    before_at: Option<DateTime<Utc>>,
    before_id: Option<Uuid>,
    limit: Option<u8>,
}

async fn read_work_log<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(agent_user_id): Path<String>,
    Query(query): Query<WorkLogQuery>,
) -> Result<Json<WorkLogPage>, Response>
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.work_log.read_request",
        agent.user.id = %agent_credentials::telemetry_id(&agent_user_id),
        http.response.status_code = Empty,
        outcome = Empty,
        otel.status_code = Empty,
    );
    async {
        let Ok(agent) = MacroUserIdStr::parse_from_str(&agent_user_id) else {
            return Err(refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such teammate",
            ));
        };
        let before = match (query.before_at, query.before_id) {
            (Some(occurred_at), Some(id)) => Some(WorkLogCursor { occurred_at, id }),
            (None, None) => None,
            _ => {
                return Err(refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    "beforeAt and beforeId go together",
                ));
            }
        };
        let reader = &caller.authorization.user.macro_user_id;
        match state
            .work_log
            .read(reader, &agent, before, query.limit.unwrap_or(DEFAULT_PAGE))
            .await
        {
            Ok(page) => {
                span.record("http.response.status_code", 200);
                span.record("outcome", "read");
                Ok(Json(page))
            }
            Err(WorkLogError::InvalidInput(message)) => Err(refusal(
                &span,
                StatusCode::BAD_REQUEST,
                "invalid_input",
                &message,
            )),
            Err(
                WorkLogError::NotFound(_)
                | WorkLogError::NotVisible(_)
                | WorkLogError::Conflict
                | WorkLogError::Forbidden(_),
            ) => Err(refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such teammate",
            )),
            Err(error @ WorkLogError::Internal(_)) => {
                tracing::error!(parent: &span, error = ?error, "could not read a work log");
                Err(refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                ))
            }
        }
    }
    .instrument(span.clone())
    .await
}

/// `POST /teammates/{agent_user_id}/work-log/{log_id}/revert`, for people on
/// the teammate's team (never a teammate): ask it to revert the self change
/// that row records. 404 when the row isn't one of its self changes; asking
/// twice stores one request. 202: the teammate acts on its next poll.
async fn request_revert<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path((agent_user_id, log_id)): Path<(String, Uuid)>,
) -> Response
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.work_log.revert_request",
        agent.user.id = %agent_credentials::telemetry_id(&agent_user_id),
        work_log.id = %log_id,
        http.response.status_code = Empty,
        outcome = Empty,
        otel.status_code = Empty,
    );
    async {
        let Ok(agent) = MacroUserIdStr::parse_from_str(&agent_user_id) else {
            return refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such teammate",
            );
        };
        let agent = agent.into_owned();
        let reader = &caller.authorization.user.macro_user_id;
        match state.work_log.request_revert(reader, &agent, log_id).await {
            Ok(_) => {
                span.record("http.response.status_code", 202);
                span.record("outcome", "requested");
                StatusCode::ACCEPTED.into_response()
            }
            Err(WorkLogError::NotFound(what)) => refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no such {what}"),
            ),
            Err(WorkLogError::NotVisible(_)) => refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such self change",
            ),
            Err(WorkLogError::Forbidden(message)) => {
                refusal(&span, StatusCode::FORBIDDEN, "forbidden", message)
            }
            Err(WorkLogError::InvalidInput(message)) => {
                refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", &message)
            }
            Err(WorkLogError::Conflict) => refusal(
                &span,
                StatusCode::CONFLICT,
                "conflict",
                "that request id belongs to another row",
            ),
            Err(error @ WorkLogError::Internal(_)) => {
                tracing::error!(parent: &span, error = ?error, "could not request a revert");
                refusal(
                    &span,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "unavailable",
                    "try again",
                )
            }
        }
    }
    .instrument(span.clone())
    .await
}
