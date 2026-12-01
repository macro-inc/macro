//! Agent teammates' wakes and spending limits (`crates/teammate_billing`) and
//! their work log (`crates/teammate_work_log`): the gateway's wake stamps and
//! cap, the runtime's `/brain/teammate/*` calls, the people's reads and
//! limits, and the worker that turns take-overs into log rows.

#[cfg(test)]
mod test;

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use ai_billing::{
    domain::{BillingPeriod, UsageReader as _},
    outbound::PgUsageReader,
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use chrono::{DateTime, Utc};
use entity_access::domain::{
    models::{AccessError, ViewAccessLevel},
    ports::EntityAccessService,
};
use hosted_runtimes::outbound::pg::PgComputerAgents;
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use teammate_billing::{
    domain::{
        models::{BillingError, WAKE_HEADER, WakeId, WakeStamp},
        ports::{FinishOutcome, SystemClock, UsageCost},
        service::TeammateWakes,
        spending::{Budget, BudgetGate, BudgetStatus, Month, TeamMonth, TeammateSpending},
    },
    outbound::{pg_spending::PgSpendingStore, pg_wake_ledger::PgWakeLedger},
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
use tokio_util::sync::CancellationToken;
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainCaller, BrainLookupError, BrainRollout,
};

/// How often the worker logs take-overs.
const PASS_EVERY: Duration = Duration::from_secs(60);

/// The entity access the work log checks links with.
pub(crate) type Access = entity_access::domain::service::EntityAccessServiceImpl<
    entity_access::outbound::PgAccessRepository,
>;

/// The wake service the harness runs.
pub(crate) type Wakes = TeammateWakes<PgWakeLedger, SystemClock>;

/// Compose the wakes on the harness's pool.
pub(crate) fn wakes(pool: sqlx::PgPool) -> Arc<Wakes> {
    Arc::new(TeammateWakes::new(PgWakeLedger::new(pool), SystemClock))
}

/// Teammates' usage at API prices, as `ai_billing` counts it for charging.
pub(crate) struct HarnessUsageCost {
    reader: PgUsageReader,
}

impl UsageCost for HarnessUsageCost {
    async fn cost_cents(
        &self,
        agents: &[MacroUserIdStr<'static>],
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<(String, i64)>, rootcause::Report> {
        let seats = self
            .reader
            .usage_cost_cents_by_user(
                agents,
                BillingPeriod {
                    start: from,
                    end: to,
                },
            )
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        Ok(seats
            .into_iter()
            .map(|seat| (seat.user.as_ref().to_string(), seat.used_cents))
            .collect())
    }
}

/// Spending limits the harness serves.
pub(crate) type Spending =
    TeammateSpending<PgSpendingStore, HarnessUsageCost, PgWakeLedger, SystemClock>;

/// Compose spending limits on the harness's pool.
pub(crate) fn spending(pool: sqlx::PgPool) -> Arc<Spending> {
    Arc::new(TeammateSpending::new(
        PgSpendingStore::new(pool.clone()),
        HarnessUsageCost {
            reader: PgUsageReader::new(pool.clone()),
        },
        PgWakeLedger::new(pool),
        SystemClock,
    ))
}

/// What the limits say about an agent's next brain call.
pub(crate) enum Budgeted {
    /// Under its limits, none set, or the work in hand finishing.
    Open,
    /// A limit is reached.
    Reached,
    /// The limits could not be read; the call is refused, briefly.
    Unknown,
}

/// The limits' cap, as the gateway asks it. Object-safe.
pub(crate) trait BudgetCheck: Send + Sync + 'static {
    /// Whether the agent may make another brain call now, on `wake` (the
    /// wake the call names; at a limit, a wake already running finishes).
    fn check<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
        wake: Option<WakeId>,
    ) -> Pin<Box<dyn Future<Output = Budgeted> + Send + 'a>>;
}

/// The wake a call names in its header, if any; a call naming none is on
/// no running work.
pub(crate) fn named_wake(headers: &HeaderMap, now: DateTime<Utc>) -> Option<WakeId> {
    header(headers, WAKE_HEADER).and_then(|value| WakeId::parse(value, now))
}

/// The cap over spending, logging the month's first refusal on the
/// teammate's work log, where its owner sees it.
pub(crate) struct BudgetCap {
    pub(crate) spending: Arc<Spending>,
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) pool: sqlx::PgPool,
}

impl BudgetCheck for BudgetCap {
    fn check<'a>(
        &'a self,
        agent: &'a MacroUserIdStr<'static>,
        wake: Option<WakeId>,
    ) -> Pin<Box<dyn Future<Output = Budgeted> + Send + 'a>> {
        Box::pin(async move {
            match self.spending.gate(agent, wake).await {
                Ok(BudgetGate::Open) => Budgeted::Open,
                Ok(BudgetGate::Reached {
                    spent_minor,
                    limit_minor,
                    first,
                    finishing,
                }) => {
                    if first {
                        self.log_reached(agent, spent_minor, limit_minor).await;
                    }
                    if finishing {
                        Budgeted::Open
                    } else {
                        Budgeted::Reached
                    }
                }
                Err(error) => {
                    tracing::error!(error = ?error, "could not check a teammate's spending limit");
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
                summary: "I reached this month's spending limit, so I finished the work in hand and new work waits until the limit is raised or the month ends".to_string(),
                detail: Some(serde_json::json!({ "budgetReached": true, "spentMinor": spent_minor, "limitMinor": limit_minor })),
                links: Vec::new(),
                occurred_at: None,
            })
            .await;
        if let Err(error) = written {
            tracing::warn!(error = ?error, "could not log a teammate's reached limit");
        }
    }
}

/// The cap as `crates/brain_gateway` asks it, for the teammate's OpenAI and
/// Gemini brain: the same check as `/brain/anthropic`'s. A call's wake is
/// stamped first, so work the runtime started before the limit was reached
/// finishes on any provider.
pub(crate) struct BrainCap {
    pub(crate) budgets: Arc<dyn BudgetCheck>,
    pub(crate) wakes: Arc<dyn WakeStamper>,
}

impl brain_gateway::domain::ports::SpendingCap for BrainCap {
    fn check<'a>(
        &'a self,
        caller: &'a brain_gateway::domain::models::BrainCaller,
        wake: Option<Uuid>,
    ) -> Pin<
        Box<dyn Future<Output = Result<(), brain_gateway::domain::ports::CapRefusal>> + Send + 'a>,
    > {
        Box::pin(async move {
            let wake = wake.and_then(|wake| WakeId::parse(&wake.to_string(), Utc::now()));
            if let Some(wake) = wake {
                self.wakes
                    .stamp(WakeStamp {
                        wake,
                        agent: caller.agent.clone(),
                        team_id: caller.team_id,
                    })
                    .await;
            }
            match self.budgets.check(&caller.agent, wake).await {
                Budgeted::Open => Ok(()),
                Budgeted::Reached => Err(brain_gateway::domain::ports::CapRefusal::Reached),
                Budgeted::Unknown => Err(brain_gateway::domain::ports::CapRefusal::Unavailable),
            }
        })
    }
}

/// What the gateway stamps a teammate's model calls with. Object-safe, so the
/// gateway holds any.
pub(crate) trait WakeStamper: Send + Sync + 'static {
    /// Record the call on its wake; failures are logged, never the caller's.
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

impl WakeStamper for Wakes {
    fn stamp(&self, stamp: WakeStamp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if let Err(error) = TeammateWakes::stamp(self, &stamp).await {
                tracing::error!(error = ?error, agent.wake.id = %stamp.wake, "could not stamp a teammate's wake");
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

/// The stamp a teammate's model call makes: its wake, or the hour's synthetic
/// wake when it names none (an older runtime).
pub(crate) fn stamp_of(headers: &HeaderMap, brain: &BrainCaller, now: DateTime<Utc>) -> WakeStamp {
    let wake = header(headers, WAKE_HEADER)
        .and_then(|value| WakeId::parse(value, now))
        .unwrap_or_else(|| {
            tracing::info!(agent.user.id = %agent_credentials::telemetry_id(brain.user_id.as_ref()), "teammate.wake.unattributed");
            WakeId::unattributed(&brain.user_id, now)
        });
    WakeStamp {
        wake,
        agent: brain.user_id.clone(),
        team_id: brain.team_id,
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
    pub(crate) wakes: Arc<Wakes>,
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) spending: Arc<Spending>,
    pub(crate) brains: Arc<dyn BrainAuthenticator>,
    pub(crate) rollout: BrainRollout,
}

/// `/brain/teammate/*`: the runtime's own calls, with the teammate's API key.
pub(crate) fn router(state: TeammateRoutes) -> Router {
    Router::new()
        .route("/brain/teammate/wakes/{wake_id}/finish", post(finish))
        .route("/brain/teammate/work-log", post(write_work_log))
        .route("/brain/teammate/budget", post(read_own_budget))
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

/// `POST /brain/teammate/budget` (POST, as every brain route through the
/// relay): where the teammate's month stands against its own limit and its
/// team's, for its runtime: at the heads-up it tells its owner in their DM,
/// and at a limit it says so there and holds new work.
async fn read_own_budget(
    State(state): State<Arc<TeammateRoutes>>,
    headers: HeaderMap,
) -> Result<Json<BudgetStatus>, Response> {
    let span = tracing::info_span!(
        "teammate.budget.status_request",
        agent.user.id = Empty,
        agent.team.id = Empty,
        outcome = Empty,
        http.response.status_code = Empty,
        otel.status_code = Empty,
    );
    async {
        let brain = caller(&state, &headers, &span).await?;
        match state.spending.status(&brain.user_id).await {
            Ok(status) => {
                span.record("http.response.status_code", 200);
                span.record("outcome", "read");
                Ok(Json(status))
            }
            Err(error) => Err(billing_refusal(&span, error)),
        }
    }
    .instrument(span.clone())
    .await
}

/// `POST /brain/teammate/wakes/{wake_id}/finish`: the runtime's wake is done.
/// Idempotent; a wake that never called the model, or finished, changes
/// nothing.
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
        match state.wakes.finish(&brain.user_id, WakeId(wake_id)).await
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
    pub(crate) spending: Arc<Spending>,
    pub(crate) authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for WorkLogReads<Auth> {
    fn clone(&self) -> Self {
        Self {
            work_log: Arc::clone(&self.work_log),
            spending: Arc::clone(&self.spending),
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
/// team: the DM Activity tab's data; the team's teammates' month; and the
/// owners' and admins' limits.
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
            "/teammates/{agent_user_id}/budget",
            axum::routing::put(set_budget::<Auth>),
        )
        .route(
            "/teams/{team_id}/teammates/billing",
            get(read_team_billing::<Auth>),
        )
        .route(
            "/teams/{team_id}/teammates/budget",
            axum::routing::put(set_team_budget::<Auth>),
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

/// `GET /teams/{team_id}/teammates/billing?month=YYYY-MM`, for people on the
/// team: what each teammate spent that month, counted as the cap counts it,
/// and the team's total.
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
        "teammate.spending.team_read_request",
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
        match state.spending.team_month(reader, team_id, month).await {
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetBody {
    /// The month's limit in cents; `null` clears it.
    monthly_limit_minor: Option<i64>,
    /// `USD`.
    currency: Option<String>,
}

/// A limit body's limit: none clears it.
fn budget_of(body: BudgetBody) -> Result<Option<Budget>, BillingError> {
    match (body.monthly_limit_minor, body.currency.as_deref()) {
        (None, _) => Ok(None),
        (Some(limit), Some(currency)) => Budget::new(limit, currency).map(Some),
        (Some(_), None) => Err(BillingError::InvalidInput(
            "a limit names its currency".to_string(),
        )),
    }
}

/// `PUT /teammates/{agent_user_id}/budget`, for the team's owner or admins:
/// set or clear the teammate's own monthly limit, a cap on its spending.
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
        let budget = match budget_of(body) {
            Ok(budget) => budget,
            Err(error) => return billing_refusal(&span, error),
        };
        let admin = &caller.authorization.user.macro_user_id;
        match state
            .spending
            .set_budget(admin, &agent.into_owned(), budget)
            .await
        {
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

/// `PUT /teams/{team_id}/teammates/budget`, for the team's owner or admins:
/// set or clear the team's monthly limit on all its teammates.
async fn set_team_budget<Auth>(
    State(state): State<WorkLogReads<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    Path(team_id): Path<Uuid>,
    Json(body): Json<BudgetBody>,
) -> Response
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "teammate.budget.team_request",
        team.id = %team_id,
        http.response.status_code = Empty,
        outcome = Empty,
        otel.status_code = Empty,
    );
    async {
        let budget = match budget_of(body) {
            Ok(budget) => budget,
            Err(error) => return billing_refusal(&span, error),
        };
        let admin = &caller.authorization.user.macro_user_id;
        match state.spending.set_team_budget(admin, team_id, budget).await {
            Ok(()) => {
                span.record("http.response.status_code", 204);
                span.record("outcome", "set");
                StatusCode::NO_CONTENT.into_response()
            }
            Err(BillingError::NotFound(_)) => {
                refusal(&span, StatusCode::NOT_FOUND, "not_found", "no such team")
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
            tracing::error!(parent: span, error = ?error, "teammate spending failed");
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

/// What the take-over worker needs.
pub(crate) struct TakeOverSync {
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) pool: sqlx::PgPool,
}

/// Log take-overs every minute until `shutdown`.
pub(crate) fn spawn_worker(take_overs: TakeOverSync, shutdown: CancellationToken) {
    tokio::spawn(async move {
        let mut every = tokio::time::interval(PASS_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every.tick() => {}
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
        }
    });
}
