//! Teammates' monthly spending limits: the cap every brain route asks, the
//! runtime's read of its month, and the people's reads and limits.

use std::sync::Arc;

use ai_billing::{
    domain::{BillingPeriod, UsageReader as _},
    outbound::PgUsageReader,
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use chrono::{DateTime, NaiveDate, Utc};
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use teammate_billing::{
    domain::{
        cap::TeammateCap,
        models::BillingError,
        ports::{ReachedLog, SystemClock, UsageCost},
        spending::{Budget, BudgetStatus, Currency, Month, TeamMonth, TeammateSpending},
    },
    outbound::{pg_spending::PgSpendingStore, pg_wake_ledger::PgWakeLedger},
};
use teammate_work_log::domain::models::{LimitReached, NewWorkLog, WorkLogEvent};
use tracing::{Instrument, field::Empty};
use uuid::Uuid;

use super::{HarnessTeams, TeammateRoutes, Wakes, WorkLog, caller, refusal};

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
    ) -> Result<Vec<(MacroUserIdStr<'static>, i64)>, rootcause::Report> {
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
            .map(|seat| (seat.user, seat.used_cents))
            .collect())
    }
}

/// Spending limits the harness serves.
pub(crate) type Spending =
    TeammateSpending<PgSpendingStore, HarnessTeams, HarnessUsageCost, PgWakeLedger, SystemClock>;

/// The cap every brain route asks.
pub(crate) type Cap = TeammateCap<
    PgSpendingStore,
    HarnessTeams,
    HarnessUsageCost,
    PgWakeLedger,
    SystemClock,
    WorkLogReached,
>;

/// Compose spending limits on the harness's pool and teams.
pub(crate) fn spending(pool: sqlx::PgPool, teams: HarnessTeams) -> Arc<Spending> {
    Arc::new(TeammateSpending::new(
        PgSpendingStore::new(pool.clone()),
        teams,
        HarnessUsageCost {
            reader: PgUsageReader::new(pool.clone()),
        },
        PgWakeLedger::new(pool),
        SystemClock,
    ))
}

/// Compose the cap over `spending`, stamping on `wakes` and telling the
/// month's first refusal on `work_log`.
pub(crate) fn cap(spending: Arc<Spending>, wakes: Arc<Wakes>, work_log: Arc<WorkLog>) -> Arc<Cap> {
    Arc::new(TeammateCap::new(
        spending,
        wakes,
        WorkLogReached { work_log },
    ))
}

/// The month's first refusal, as a row on the teammate's work log, where its
/// owner sees it.
pub(crate) struct WorkLogReached {
    work_log: Arc<WorkLog>,
}

impl ReachedLog for WorkLogReached {
    async fn reached(
        &self,
        agent: &MacroUserIdStr<'static>,
        team_id: Uuid,
        month: NaiveDate,
        spent_minor: i64,
        limit_minor: i64,
    ) -> Result<(), rootcause::Report> {
        self.work_log
            .write_system(NewWorkLog {
                // One per teammate per month, so a retry writes it once.
                id: Uuid::new_v5(&team_id, format!("budget:{}:{month}", agent.as_ref()).as_bytes()),
                agent: agent.clone(),
                team_id,
                wake_id: None,
                task_id: None,
                event: WorkLogEvent::BudgetReached(LimitReached {
                    spent_minor,
                    limit_minor,
                }),
                summary: "I reached this month's spending limit, so I finished the work in hand and new work waits until the limit is raised or the month ends".to_string(),
                links: Vec::new(),
                occurred_at: None,
            })
            .await
            .map(|_| ())
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }
}

/// `POST /brain/teammate/budget` (POST, as every brain route through the
/// relay): where the teammate's month stands against its own limit and its
/// team's, for its runtime: at the heads-up it tells its owner in their DM,
/// and at a limit it says so there and holds new work.
pub(super) async fn read_own_budget(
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

/// What the people's limit routes need.
pub(crate) struct SpendingReads<Auth> {
    pub(crate) spending: Arc<Spending>,
    pub(crate) authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for SpendingReads<Auth> {
    fn clone(&self) -> Self {
        Self {
            spending: Arc::clone(&self.spending),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Auth> FromRef<SpendingReads<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &SpendingReads<Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// For people on a teammate's team: the team's teammates' month, and the
/// owners' and admins' limits.
pub(crate) fn spending_router<Auth>(state: SpendingReads<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    Router::new()
        .route("/teammates/{agent_user_id}/budget", put(set_budget::<Auth>))
        .route(
            "/teams/{team_id}/teammates/billing",
            get(read_team_billing::<Auth>),
        )
        .route(
            "/teams/{team_id}/teammates/budget",
            put(set_team_budget::<Auth>),
        )
        .with_state(state)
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
    State(state): State<SpendingReads<Auth>>,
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
            Some(text) => Month::parse(text).map_err(|error| billing_refusal(&span, error))?,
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

/// A limit to set or clear.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetBody {
    /// The month's limit in cents; `null` clears it.
    monthly_limit_minor: Option<i64>,
    /// What the limit is in: `USD`, the only currency.
    currency: Currency,
}

/// A limit body's limit: none clears it.
fn budget_of(body: BudgetBody) -> Result<Option<Budget>, BillingError> {
    let BudgetBody {
        monthly_limit_minor,
        currency: Currency::Usd,
    } = body;
    monthly_limit_minor.map(Budget::new).transpose()
}

/// `PUT /teammates/{agent_user_id}/budget`, for the team's owner or admins:
/// set or clear the teammate's own monthly limit, a cap on its spending.
async fn set_budget<Auth>(
    State(state): State<SpendingReads<Auth>>,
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
    State(state): State<SpendingReads<Auth>>,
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
