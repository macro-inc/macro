//! Agent teammates billed on native time tracking (`crates/teammate_billing`)
//! and their work log (`crates/teammate_work_log`): the gateway's wake
//! stamps, the runtime's `/brain/teammate/*` calls, the people's read of the
//! log, and the worker that turns settled wakes into runtime time entries and
//! take-overs into log rows.

#[cfg(test)]
mod test;

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use entity_access::domain::{
    models::{AccessError, EditAccessLevel, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
};
use hosted_runtimes::outbound::pg::PgComputerAgents;
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_user_id::user_id::MacroUserIdStr;
use teammate_billing::{
    domain::{
        bills::{BudgetGate, MonthlyBill, TeamMonth, TeammateBills},
        models::{
            BillingError, Stretch, TASK_HEADER, TIME_ZONE_HEADER, WAKE_HEADER, WakeId, WakeStamp,
        },
        ports::{FinishOutcome, HeldTime, SystemClock, TaskAccess},
        pricing::{Budget, HourlyRates, Month},
        service::TeammateBilling,
    },
    outbound::{pg_billing::PgBillingStore, pg_wake_ledger::PgWakeLedger},
};
use teammate_work_log::{
    domain::{
        models::{
            EntityLink, NewWorkLog, WorkLogCursor, WorkLogError, WorkLogKind, WorkLogPage,
            WriteOutcome,
        },
        ports::EntityVisibility,
        service::WorkLogService,
    },
    outbound::pg_work_log::PgWorkLog,
};
use time_tracking::{
    domain::service::TimeTrackingServiceImpl,
    outbound::{
        gateway_updates::GatewayTimeTrackingUpdates, kafka_events::BrokerTimeEntryEventPublisher,
        pg_time_repo::PgTimeTrackingRepository,
    },
};
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainCaller, BrainLookupError, BrainRollout,
};

/// How often the worker settles wakes and writes their time.
const PASS_EVERY: Duration = Duration::from_secs(60);

/// The longest task id a runtime may name.
const MAX_TASK_ID_CHARS: usize = 128;

/// The entity access the time log checks the teammate's edit access with.
pub(crate) type Access = entity_access::domain::service::EntityAccessServiceImpl<
    entity_access::outbound::PgAccessRepository,
>;

/// The broker runtime time entries are published on.
pub(crate) type Broker = macro_event_broker::MacroEventBrokerService<
    macro_event_broker::KafkaEventPublisher,
    macro_event_broker::GlobalSpawner,
>;

/// Time tracking as billing writes to it. Its rollout is off: no person's
/// write reaches this instance, and runtime entries skip the rollout.
pub(crate) type TimeLog = TimeTrackingServiceImpl<
    PgTimeTrackingRepository,
    Access,
    BrokerTimeEntryEventPublisher<Broker>,
    GatewayTimeTrackingUpdates,
>;

/// The billing service the harness runs.
pub(crate) type Billing =
    TeammateBilling<PgWakeLedger, HarnessHeldTime, HarnessTaskAccess, TimeLog, SystemClock>;

/// Compose billing on the harness's pool, access, broker and gateway.
pub(crate) fn billing(
    pool: sqlx::PgPool,
    access: Arc<Access>,
    broker: Broker,
    gateway: connection_gateway_client::ConnectionGatewayClient,
    tasks: tokio_util::task::TaskTracker,
) -> Arc<Billing> {
    let time = TimeTrackingServiceImpl::new(
        PgTimeTrackingRepository::new(pool.clone()),
        Arc::clone(&access),
        Arc::new(time_tracking::outbound::rollout::TimeTrackingOff),
        BrokerTimeEntryEventPublisher::new(broker),
        GatewayTimeTrackingUpdates::new(gateway, tasks),
    );
    Arc::new(TeammateBilling::new(
        PgWakeLedger::new(pool.clone()),
        HarnessHeldTime {
            computers: PgComputerAgents::new(pool.clone()),
            screens: computer_screen::outbound::pg::PgScreenRepo::new(pool),
        },
        HarnessTaskAccess { access },
        time,
        SystemClock,
    ))
}

/// When a person drove the teammate's computers.
pub(crate) struct HarnessHeldTime {
    computers: PgComputerAgents,
    screens: computer_screen::outbound::pg::PgScreenRepo,
}

impl HeldTime for HarnessHeldTime {
    async fn held(
        &self,
        agent: &MacroUserIdStr<'_>,
        range: Stretch,
    ) -> Result<Vec<Stretch>, rootcause::Report> {
        let computers = self
            .computers
            .computers_of_agent(agent)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        if computers.is_empty() {
            return Ok(Vec::new());
        }
        let spans = self
            .screens
            .drive_spans(&computers, range.start, range.end)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        Ok(spans
            .into_iter()
            .filter_map(|(start, end)| Stretch::new(start, end))
            .collect())
    }
}

/// The teammate's edit access to a task, from entity access.
pub(crate) struct HarnessTaskAccess {
    access: Arc<Access>,
}

impl TaskAccess for HarnessTaskAccess {
    async fn can_edit(
        &self,
        agent: &MacroUserIdStr<'_>,
        task_id: &str,
    ) -> Result<bool, rootcause::Report> {
        match self
            .access
            .generate_entity_access_receipt::<EditAccessLevel>(
                agent,
                None,
                task_id,
                EntityType::Document,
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

/// Bills, budgets and reconciliation the harness serves.
pub(crate) type Bills = TeammateBills<PgBillingStore, SystemClock>;

/// Compose bills on the harness's pool.
pub(crate) fn bills(pool: sqlx::PgPool) -> Arc<Bills> {
    Arc::new(TeammateBills::new(PgBillingStore::new(pool), SystemClock))
}

/// What the budget says about an agent's next brain call.
pub(crate) enum Budgeted {
    /// Under budget, or none set.
    Open,
    /// The month's budget is spent.
    Reached,
    /// The budget could not be read; the call is refused, briefly.
    Unknown,
}

/// The budget's cap, as the gateway asks it. Object-safe.
pub(crate) trait BudgetCheck: Send + Sync + 'static {
    /// Whether the agent may make another brain call now.
    fn check<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Budgeted> + Send + 'a>>;
}

/// The cap over bills, logging the month's first refusal on the teammate's
/// work log, where its owner sees it.
pub(crate) struct BudgetCap {
    pub(crate) bills: Arc<Bills>,
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) pool: sqlx::PgPool,
}

impl BudgetCheck for BudgetCap {
    fn check<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Budgeted> + Send + 'a>> {
        Box::pin(async move {
            match self.bills.gate(agent).await {
                Ok(BudgetGate::Open) => Budgeted::Open,
                Ok(BudgetGate::Reached {
                    spent_minor,
                    limit_minor,
                    first,
                }) => {
                    if first {
                        self.log_reached(agent, spent_minor, limit_minor).await;
                    }
                    Budgeted::Reached
                }
                Err(error) => {
                    tracing::error!(error = ?error, "could not check a teammate's budget");
                    Budgeted::Unknown
                }
            }
        })
    }
}

impl BudgetCap {
    async fn log_reached(
        &self,
        agent: &MacroUserIdStr<'static>,
        spent_minor: i64,
        limit_minor: i64,
    ) {
        let team = sqlx::query_scalar!(
            "SELECT team_id FROM team_agents WHERE user_id = $1",
            agent.as_ref()
        )
        .fetch_optional(&self.pool)
        .await;
        let Ok(Some(team_id)) = team else {
            return;
        };
        let month = Month::of(Utc::now().date_naive());
        let written = self
            .work_log
            .write_system(NewWorkLog {
                id: Uuid::new_v5(&team_id, format!("budget:{}:{}", agent.as_ref(), month.start).as_bytes()),
                agent: agent.clone(),
                team_id,
                wake_id: None,
                task_id: None,
                kind: WorkLogKind::Note,
                summary: "My monthly budget is spent, so I've stopped working until it is raised or the month ends".to_string(),
                detail: Some(serde_json::json!({ "budgetReached": true, "spentMinor": spent_minor, "limitMinor": limit_minor })),
                links: Vec::new(),
                occurred_at: None,
            })
            .await;
        if let Err(error) = written {
            tracing::warn!(error = ?error, "could not log a teammate's reached budget");
        }
    }
}

/// What the gateway stamps a teammate's model calls with. Object-safe, so the
/// gateway holds any.
pub(crate) trait WakeStamper: Send + Sync + 'static {
    /// Record the call on its wake; failures are logged, never the caller's.
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

impl WakeStamper for Billing {
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if let Err(error) = TeammateBilling::stamp(self, &stamp).await {
                tracing::error!(error = ?error, agent.wake.id = %stamp.wake, "could not stamp a teammate's wake; its time is undercounted");
            }
        })
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn time_zone(headers: &HeaderMap) -> Option<Tz> {
    header(headers, TIME_ZONE_HEADER).and_then(|name| name.parse().ok())
}

/// The stamp a teammate's model call makes: its wake, or the hour's synthetic
/// wake when it names none (an older runtime), its task and its zone.
pub(crate) fn stamp_of(headers: &HeaderMap, brain: &BrainCaller, now: DateTime<Utc>) -> WakeStamp {
    let wake = header(headers, WAKE_HEADER)
        .and_then(|value| WakeId::parse(value, now))
        .unwrap_or_else(|| {
            tracing::info!(agent.user.id = %agent_credentials::telemetry_id(brain.user_id.as_ref()), "teammate.wake.unattributed");
            WakeId::unattributed(&brain.user_id, now)
        });
    let task_id = header(headers, TASK_HEADER)
        .filter(|task| task.chars().count() <= MAX_TASK_ID_CHARS)
        .map(str::to_string);
    WakeStamp {
        wake,
        agent: brain.user_id.clone(),
        team_id: brain.team_id,
        task_id,
        time_zone: time_zone(headers),
    }
}

/// The work log the harness serves.
pub(crate) type WorkLog = WorkLogService<PgWorkLog, HarnessEntityVisibility>;

/// Compose the work log on the harness's pool and access.
pub(crate) fn work_log(pool: sqlx::PgPool, access: Arc<Access>) -> Arc<WorkLog> {
    Arc::new(WorkLogService::new(
        PgWorkLog::new(pool),
        HarnessEntityVisibility { access },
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

/// What the `/brain/teammate/*` routes share.
pub(crate) struct TeammateRoutes {
    pub(crate) billing: Arc<Billing>,
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) brains: Arc<dyn BrainAuthenticator>,
    pub(crate) rollout: BrainRollout,
}

/// `/brain/teammate/*`: the runtime's own billing calls, with the teammate's
/// API key.
pub(crate) fn router(state: TeammateRoutes) -> Router {
    Router::new()
        .route("/brain/teammate/wakes/{wake_id}/finish", post(finish))
        .route("/brain/teammate/standing-task", post(set_standing_task))
        .route("/brain/teammate/work-log", post(write_work_log))
        .with_state(Arc::new(state))
}

fn refusal(
    span: &tracing::Span,
    status: StatusCode,
    code: &'static str,
    message: &str,
) -> Response {
    span.record("http.response.status_code", i64::from(status.as_u16()));
    span.record("outcome", code);
    if status.is_server_error() {
        span.record("otel.status_code", "ERROR");
    }
    (
        status,
        Json(serde_json::json!({ "code": code, "message": message })),
    )
        .into_response()
}

async fn caller(
    state: &TeammateRoutes,
    headers: &HeaderMap,
    span: &tracing::Span,
) -> Result<BrainCaller, Response> {
    let Some(bearer) = headers.typed_get::<Authorization<Bearer>>() else {
        return Err(refusal(
            span,
            StatusCode::UNAUTHORIZED,
            "unauthenticated",
            "a teammate API key is required",
        ));
    };
    let brain = match state.brains.authenticate(bearer.token()).await {
        Ok(Some(brain)) => brain,
        Ok(None) => {
            return Err(refusal(
                span,
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
                "not a live teammate's key",
            ));
        }
        Err(BrainLookupError::Held { retry_after }) => {
            let mut response = refusal(
                span,
                StatusCode::SERVICE_UNAVAILABLE,
                "held",
                "a person is driving the computer",
            );
            if let Ok(value) = axum::http::HeaderValue::from_str(&retry_after.as_secs().to_string())
            {
                response
                    .headers_mut()
                    .insert(axum::http::header::RETRY_AFTER, value);
            }
            return Err(response);
        }
        Err(BrainLookupError::Failed(report)) => {
            tracing::error!(parent: span, error = ?report, "could not authenticate a teammate");
            return Err(refusal(
                span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "try again",
            ));
        }
    };
    if !state.rollout.enabled(&brain.user_id).await {
        return Err(refusal(
            span,
            StatusCode::FORBIDDEN,
            "forbidden",
            "agent teammates are off",
        ));
    }
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(brain.user_id.as_ref()),
    );
    span.record("agent.team.id", tracing::field::display(brain.team_id));
    Ok(brain)
}

/// `POST /brain/teammate/wakes/{wake_id}/finish`: the runtime's wake is done.
/// Idempotent; a wake that never called the model, or settled, changes
/// nothing. `X-Macro-Time-Zone` names the owner's zone.
async fn finish(
    State(state): State<Arc<TeammateRoutes>>,
    Path(wake_id): Path<Uuid>,
    headers: HeaderMap,
) -> Response {
    let span = tracing::info_span!(
        "teammate.wake.finish_request",
        agent.wake.id = %wake_id,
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
        match state
            .billing
            .finish(&brain.user_id, WakeId(wake_id), time_zone(&headers))
            .await
        {
            Ok(outcome) => {
                let finished = outcome == FinishOutcome::Finished;
                span.record("outcome", if finished { "finished" } else { "unknown" });
                span.record("http.response.status_code", 200);
                Json(serde_json::json!({ "finished": finished })).into_response()
            }
            Err(error) => {
                tracing::error!(parent: &span, error = ?error, "could not finish a teammate's wake");
                refusal(&span, StatusCode::SERVICE_UNAVAILABLE, "unavailable", "try again; the wake ends when it goes idle")
            }
        }
    }
    .instrument(span.clone())
    .await
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StandingTaskBody {
    task_id: String,
}

/// `POST /brain/teammate/standing-task`: the task the teammate's replies go
/// on. It must be a task the teammate can edit.
async fn set_standing_task(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Json(body): Json<StandingTaskBody>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.standing_task.request",
        task_id = %body.task_id,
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
        let task_id = body.task_id.trim();
        if task_id.is_empty() || task_id.chars().count() > MAX_TASK_ID_CHARS {
            return refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", "taskId names a task");
        }
        match state
            .billing
            .set_standing_task(&brain.user_id, brain.team_id, task_id)
            .await
        {
            Ok(()) => {
                span.record("outcome", "set");
                span.record("http.response.status_code", 204);
                StatusCode::NO_CONTENT.into_response()
            }
            Err(BillingError::NotFound(_)) => {
                refusal(&span, StatusCode::NOT_FOUND, "not_found", "no task the teammate can edit has that id")
            }
            Err(BillingError::InvalidInput(message)) => {
                refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", &message)
            }
            Err(BillingError::Forbidden(message)) => {
                refusal(&span, StatusCode::FORBIDDEN, "forbidden", message)
            }
            Err(error @ BillingError::Internal(_)) => {
                tracing::error!(parent: &span, error = ?error, "could not set a teammate's standing task");
                refusal(&span, StatusCode::SERVICE_UNAVAILABLE, "unavailable", "try again")
            }
        }
    }
    .instrument(span.clone())
    .await
}

/// The longest `detail` a runtime row may carry, in bytes of JSON.
const MAX_DETAIL_BYTES: usize = 2048;

/// What the runtime may write itself.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum RuntimeKind {
    Note,
    Captcha,
    SignIn,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct WorkLogBody {
    id: Uuid,
    #[serde(default = "note_kind")]
    kind: RuntimeKind,
    task_id: Option<String>,
    summary: String,
    detail: Option<serde_json::Value>,
    #[serde(default)]
    entities: Vec<EntityLink>,
}

fn note_kind() -> RuntimeKind {
    RuntimeKind::Note
}

/// `POST /brain/teammate/work-log`: a row the teammate's runtime writes, in
/// the wake `X-Macro-Agent-Session-Id` names. Idempotent on its id.
async fn write_work_log(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
    Json(body): Json<WorkLogBody>,
) -> Response {
    let span = tracing::info_span!(
        "teammate.work_log.request",
        work_log.id = %body.id,
        work_log.kind = ?body.kind,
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
        if body
            .detail
            .as_ref()
            .is_some_and(|detail| detail.to_string().len() > MAX_DETAIL_BYTES)
        {
            return refusal(
                &span,
                StatusCode::BAD_REQUEST,
                "invalid_input",
                "detail is at most 2 KiB",
            );
        }
        let wake_id = header(&headers, WAKE_HEADER)
            .and_then(|value| WakeId::parse(value, Utc::now()))
            .map(|wake| wake.0);
        if let Some(wake) = wake_id {
            span.record("agent.wake.id", tracing::field::display(wake));
        }
        let row = NewWorkLog {
            id: body.id,
            agent: brain.user_id.clone(),
            team_id: brain.team_id,
            wake_id,
            task_id: body
                .task_id
                .map(|task| task.trim().to_string())
                .filter(|task| !task.is_empty()),
            kind: match body.kind {
                RuntimeKind::Note => WorkLogKind::Note,
                RuntimeKind::Captcha => WorkLogKind::Captcha,
                RuntimeKind::SignIn => WorkLogKind::SignIn,
            },
            summary: body.summary,
            detail: body.detail,
            links: body.entities,
            occurred_at: None,
        };
        match state.work_log.write_from_runtime(row).await {
            Ok(outcome) => {
                span.record(
                    "outcome",
                    if outcome == WriteOutcome::Written {
                        "written"
                    } else {
                        "replayed"
                    },
                );
                span.record("http.response.status_code", 200);
                Json(serde_json::json!({ "written": outcome == WriteOutcome::Written }))
                    .into_response()
            }
            Err(WorkLogError::InvalidInput(message)) => {
                refusal(&span, StatusCode::BAD_REQUEST, "invalid_input", &message)
            }
            Err(WorkLogError::NotFound(what)) => refusal(
                &span,
                StatusCode::FORBIDDEN,
                "not_visible",
                &format!("the teammate cannot see a {what} it linked"),
            ),
            Err(WorkLogError::Conflict) => refusal(
                &span,
                StatusCode::CONFLICT,
                "conflict",
                "that id belongs to another row",
            ),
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

/// What the people's teammate routes need.
pub(crate) struct WorkLogReads<Auth> {
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) bills: Arc<Bills>,
    pub(crate) authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for WorkLogReads<Auth> {
    fn clone(&self) -> Self {
        Self {
            work_log: Arc::clone(&self.work_log),
            bills: Arc::clone(&self.bills),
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
/// team: the DM Activity tab's data.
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
            "/teammates/{agent_user_id}/billing",
            get(read_billing::<Auth>),
        )
        .route(
            "/teammates/{agent_user_id}/budget",
            axum::routing::put(set_budget::<Auth>),
        )
        .route("/teams/{team_id}/teammates/rates", get(read_rates::<Auth>))
        .route(
            "/teams/{team_id}/teammates/billing",
            get(read_team_billing::<Auth>),
        )
        .with_state(state)
}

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
            .read(reader, &agent, before, query.limit.unwrap_or(25))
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
            Err(WorkLogError::NotFound(_) | WorkLogError::Conflict) => Err(refusal(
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

#[derive(serde::Deserialize)]
struct BillingQuery {
    /// `YYYY-MM`; the current month when absent.
    month: Option<String>,
}

/// `GET /teammates/{agent_user_id}/billing?month=YYYY-MM`, for people on the
/// teammate's team: its month's time, cost, budget and forecast.
async fn read_billing<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(agent_user_id): Path<String>,
    Query(query): Query<BillingQuery>,
) -> Result<Json<MonthlyBill>, Response>
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.billing.read_request",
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
        let month = match query.month.as_deref() {
            Some(text) => Month::parse(text).map_err(|error| {
                refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    &error.to_string(),
                )
            })?,
            None => Month::of(Utc::now().date_naive()),
        };
        let reader = &caller.authorization.user.macro_user_id;
        state
            .bills
            .monthly(reader, &agent, month)
            .await
            .map(|bill| {
                span.record("http.response.status_code", 200);
                span.record("outcome", "read");
                Json(bill)
            })
            .map_err(|error| billing_refusal(&span, error))
    }
    .instrument(span.clone())
    .await
}

/// `GET /teams/{team_id}/teammates/billing?month=YYYY-MM`, for people on the
/// team: each teammate's month, counted as its Costs tab counts it, and the
/// team's total.
async fn read_team_billing<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(team_id): Path<Uuid>,
    Query(query): Query<BillingQuery>,
) -> Result<Json<TeamMonth>, Response>
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.billing.team_read_request",
        team.id = %team_id,
        http.response.status_code = Empty,
        outcome = Empty,
        otel.status_code = Empty,
    );
    async {
        let month = match query.month.as_deref() {
            Some(text) => Month::parse(text).map_err(|error| {
                refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    &error.to_string(),
                )
            })?,
            None => Month::of(Utc::now().date_naive()),
        };
        let reader = &caller.authorization.user.macro_user_id;
        match state.bills.team_monthly(reader, team_id, month).await {
            Ok(page) => {
                span.record("http.response.status_code", 200);
                span.record("outcome", "read");
                Ok(Json(page))
            }
            Err(BillingError::NotFound(_)) => Err(refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such team",
            )),
            Err(error) => Err(billing_refusal(&span, error)),
        }
    }
    .instrument(span.clone())
    .await
}

/// `GET /teams/{team_id}/teammates/rates`, for people on the team: what a
/// teammate's working hour costs, agent plus computer, for each computer
/// size (the Create screen's Review step and the DM Costs tab).
async fn read_rates<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(team_id): Path<Uuid>,
) -> Result<Json<HourlyRates>, Response>
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.billing.rates_request",
        team.id = %team_id,
        http.response.status_code = Empty,
        outcome = Empty,
        otel.status_code = Empty,
    );
    async {
        let reader = &caller.authorization.user.macro_user_id;
        match state.bills.rates(reader, team_id).await {
            Ok(rates) => {
                span.record("http.response.status_code", 200);
                span.record("outcome", "read");
                Ok(Json(rates))
            }
            Err(BillingError::NotFound(_)) => Err(refusal(
                &span,
                StatusCode::NOT_FOUND,
                "not_found",
                "no such team",
            )),
            Err(error) => Err(billing_refusal(&span, error)),
        }
    }
    .instrument(span.clone())
    .await
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetBody {
    /// The month's limit in the team's currency's minor unit; `null` clears it.
    monthly_limit_minor: Option<i64>,
    currency: Option<String>,
}

/// `PUT /teammates/{agent_user_id}/budget`, for the team's owner or admins:
/// set or clear the teammate's monthly budget, a cap on its brain.
async fn set_budget<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(agent_user_id): Path<String>,
    Json(body): Json<BudgetBody>,
) -> Response
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.budget.request",
        agent.user.id = %agent_credentials::telemetry_id(&agent_user_id),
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
        let budget = match (body.monthly_limit_minor, body.currency.as_deref()) {
            (None, _) => None,
            (Some(limit), Some(currency)) => match Budget::new(limit, currency) {
                Ok(budget) => Some(budget),
                Err(error) => return billing_refusal(&span, error),
            },
            (Some(_), None) => {
                return refusal(
                    &span,
                    StatusCode::BAD_REQUEST,
                    "invalid_input",
                    "a budget names its currency",
                );
            }
        };
        let admin = &caller.authorization.user.macro_user_id;
        match state.bills.set_budget(admin, &agent, budget).await {
            Ok(()) => {
                span.record("http.response.status_code", 204);
                span.record("outcome", "set");
                StatusCode::NO_CONTENT.into_response()
            }
            Err(error) => billing_refusal(&span, error),
        }
    }
    .instrument(span.clone())
    .await
}

fn billing_refusal(span: &tracing::Span, error: BillingError) -> Response {
    match error {
        BillingError::InvalidInput(message) => {
            refusal(span, StatusCode::BAD_REQUEST, "invalid_input", &message)
        }
        BillingError::NotFound(_) => {
            refusal(span, StatusCode::NOT_FOUND, "not_found", "no such teammate")
        }
        BillingError::Forbidden(message) => {
            refusal(span, StatusCode::FORBIDDEN, "forbidden", message)
        }
        error @ BillingError::Internal(_) => {
            tracing::error!(parent: span, error = ?error, "teammate billing failed");
            refusal(
                span,
                StatusCode::SERVICE_UNAVAILABLE,
                "unavailable",
                "try again",
            )
        }
    }
}

/// How far back each pass looks for take-overs to log. Rows are idempotent,
/// so overlapping passes write each once.
const TAKE_OVER_LOOKBACK: chrono::TimeDelta = chrono::TimeDelta::hours(2);

/// Take-overs read per pass.
const TAKE_OVERS_PER_PASS: i64 = 500;

/// Log take-overs and hand-backs of teammates' computers, from the screen
/// audit: ids derive from the drive, so each is written once.
#[tracing::instrument(name = "teammate.work_log.sync_take_overs", skip_all, fields(drives = Empty, written = Empty), err)]
async fn sync_take_overs(
    work_log: &WorkLog,
    screens: &computer_screen::outbound::pg::PgScreenRepo,
    computers: &PgComputerAgents,
    teams: &sqlx::PgPool,
) -> Result<(), rootcause::Report> {
    use hosted_runtimes::domain::agent::ComputerAgents as _;
    let drives = screens
        .drives_since(Utc::now() - TAKE_OVER_LOOKBACK, TAKE_OVERS_PER_PASS)
        .await
        .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
    let mut written = 0usize;
    for drive in &drives {
        let Some(agent) = computers
            .agent_of(drive.computer_id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?
        else {
            continue;
        };
        let Some(team_id) = sqlx::query_scalar!(
            "SELECT team_id FROM team_agents WHERE user_id = $1",
            agent.as_ref(),
        )
        .fetch_optional(teams)
        .await
        .map_err(|error| rootcause::Report::new(error).into_dynamic())?
        else {
            continue;
        };
        let detail = serde_json::json!({ "driverUserId": drive.driver.as_ref() });
        let mut rows = vec![NewWorkLog {
            id: Uuid::new_v5(&drive.id, b"take_over"),
            agent: agent.clone(),
            team_id,
            wake_id: None,
            task_id: None,
            kind: WorkLogKind::TakeOver,
            summary: "A person took over the computer".to_string(),
            detail: Some(detail.clone()),
            links: Vec::new(),
            occurred_at: Some(drive.started_at),
        }];
        if let (Some(ended_at), Some(reason)) = (drive.ended_at, drive.end_reason.as_deref())
            && reason != "refused"
        {
            rows.push(NewWorkLog {
                id: Uuid::new_v5(&drive.id, b"hand_back"),
                kind: WorkLogKind::HandBack,
                summary: match reason {
                    "lapsed" => {
                        "The computer went back to the teammate after the person went quiet"
                    }
                    _ => "The person handed the computer back",
                }
                .to_string(),
                detail: Some(
                    serde_json::json!({ "driverUserId": drive.driver.as_ref(), "reason": reason }),
                ),
                occurred_at: Some(ended_at),
                ..rows[0].clone()
            });
        }
        for row in rows {
            if work_log
                .write_system(row)
                .await
                .is_ok_and(|outcome| outcome == WriteOutcome::Written)
            {
                written += 1;
            }
        }
    }
    let span = tracing::Span::current();
    span.record("drives", drives.len());
    span.record("written", written);
    Ok(())
}

/// What the worker's passes need besides billing.
pub(crate) struct TakeOverSync {
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) bills: Arc<Bills>,
    pub(crate) pool: sqlx::PgPool,
}

/// How often today's and yesterday's reconciliation is computed again.
const RECONCILE_EVERY: Duration = Duration::from_secs(60 * 60);

/// Settle and log every minute until `shutdown`.
pub(crate) fn spawn_worker(
    billing: Arc<Billing>,
    take_overs: TakeOverSync,
    shutdown: CancellationToken,
) {
    tokio::spawn(async move {
        let mut every = tokio::time::interval(PASS_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut reconciled_at: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every.tick() => {}
            }
            if let Err(error) = billing.run_pass().await {
                tracing::error!(error = ?error, "teammate billing pass failed; the next one retries");
            }
            if let Err(error) = sync_take_overs(
                &take_overs.work_log,
                &computer_screen::outbound::pg::PgScreenRepo::new(take_overs.pool.clone()),
                &PgComputerAgents::new(take_overs.pool.clone()),
                &take_overs.pool,
            )
            .await
            {
                tracing::error!(error = ?error, "could not log take-overs; the next pass retries");
            }
            if reconciled_at.is_none_or(|at| at.elapsed() >= RECONCILE_EVERY) {
                let today = Utc::now().date_naive();
                for day in [today - chrono::TimeDelta::days(1), today] {
                    if let Err(error) = take_overs.bills.reconcile(day).await {
                        tracing::error!(error = ?error, "teammate billing reconciliation failed; the next hour retries");
                    }
                }
                reconciled_at = Some(tokio::time::Instant::now());
            }
        }
    });
}
