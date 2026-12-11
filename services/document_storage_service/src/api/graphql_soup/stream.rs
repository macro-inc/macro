//! `POST /soup/graphql/stream`: the streamed cache sync. Lane planning, the
//! lane loop and the wire format live in `crates/graphql/soup_sync_stream`; this
//! adapter authenticates, refuses every stream with 403 while the operator's
//! kill switch is on ([`switch`]), answers a body of a protocol it does not
//! speak with 426,
//! limits each user to one open stream and each task to
//! [`MAX_STREAMS_PER_TASK`] open streams that take turns on [`PAGE_SLOTS`]
//! pages at once, keeps each user to a budget across streams and tasks
//! ([`budget`]), and runs every page through the Soup schema with the same
//! request context as `POST /soup/graphql`, its Soup lists on the stream's
//! own replica pool (`ApiContext::graphql_sync_stream_soup`), whose sessions
//! stop a statement at the page timeout.

mod budget;
mod metrics;
mod open_streams;
pub(crate) mod switch;

use super::{graphql_query_context_data, opaque_viewer_id, telemetry};
use crate::api::context::{ApiContext, AuthorizationService};
use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use axum_extra::extract::Cached;
use budget::{Admission, ChargedTurn, StreamBudget, SyncStreamBudget};
use calendar_events_core::models::OccurrenceRange;
use complete_graph::{GraphqlRequestParts, MAIL_CACHE_PROFILE_HEADER, MailCacheProfile};
use futures::StreamExt as _;
use macro_user_id::user_id::MacroUserIdStr;
use metrics::{METRICS, RefusalReason};
use open_streams::{OpenStream, OpenStreams, Refusal};
use soup_sync_stream::{
    LaneRoom, MaterializedRange, PageBudget, PageCharge, PageExecutor, PageTurn, PageTurns,
    RequestError, StreamTurns, SyncPlan,
};
use std::{convert::Infallible, sync::LazyLock, time::Duration};
use uuid::Uuid;
use {
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
    macro_authorization_inbound::UserOrInternalServiceAuthorization,
};

const NDJSON_CONTENT_TYPE: &str = "application/x-ndjson";

/// Pages of sync streams one server task runs at once: what the streams
/// together ask of the database, however many are open. Open streams take
/// turns on these slots, the user whose pages took the least time first.
const PAGE_SLOTS: usize = 8;
/// Most sync streams one server task keeps open. A stream that waits for its
/// turn holds its plan, its lane's list and at most one unsent page, so this
/// bounds memory, not database load; streams past it are told to retry.
const MAX_STREAMS_PER_TASK: usize = 128;
/// What a client told to come back later waits, in seconds.
const RETRY_AFTER_SECONDS: &str = "30";
/// The longest a stream start waits for the replica's replay position. Past
/// it the pass starts are stamped at the server's clock, as without the
/// fence.
const REPLICA_POSITION_TIMEOUT: Duration = Duration::from_millis(250);

/// The sync streams open on this server task.
static OPEN_STREAMS: LazyLock<OpenStreams<MacroUserIdStr<'static>>> =
    LazyLock::new(|| OpenStreams::new(MAX_STREAMS_PER_TASK));
/// Page slots on this server task.
static PAGE_TURNS: LazyLock<PageTurns<MacroUserIdStr<'static>>> =
    LazyLock::new(|| PageTurns::new(PAGE_SLOTS));

pub(super) async fn sync_stream_handler(
    State(state): State<ApiContext>,
    Cached(auth): Cached<
        OptionalMacroAuthorizationExtractor<AuthorizationService, UserOrInternalService>,
    >,
    request_parts: Parts,
    body: Bytes,
) -> Response {
    // The gauges register with the metrics; the counters alone would leave
    // them unregistered on a task that refuses nothing.
    LazyLock::force(&METRICS);
    let Some(acting_user) = auth
        .authorization
        .as_ref()
        .and_then(UserOrInternalServiceAuthorization::acting_user)
    else {
        return (
            StatusCode::UNAUTHORIZED,
            "authentication required for the Soup sync stream",
        )
            .into_response();
    };
    // 403, which clients read as "unsupported" and sync by paging: not a
    // status they retry or wait out.
    if state.sync_stream_switch.disabled().await {
        METRICS.refused(RefusalReason::Disabled);
        return (
            StatusCode::FORBIDDEN,
            "the Soup sync stream is switched off; sync by paging",
        )
            .into_response();
    }
    // The message echoes only the caller's own request; it is not logged.
    let now = chrono::Utc::now();
    // Calendar windows stay inside the occurrences the calendar service keeps.
    let materialized = OccurrenceRange::historical_sync(now);
    let materialized = MaterializedRange {
        starts_at: materialized.starts_at,
        ends_at: materialized.ends_at,
    };
    // Pages read the replica: a pass is never stamped as started later than
    // what it has replayed, so the next catch-up from that watermark reads
    // every row the replica had not yet replayed.
    let reads_as_of = tokio::time::timeout(
        REPLICA_POSITION_TIMEOUT,
        crate::outbound::replica_position::reads_as_of(&state.readonly_db.0),
    )
    .await
    .ok()
    .and_then(Result::ok)
    .flatten();
    let plan = match SyncPlan::from_json(&body, now, reads_as_of, materialized) {
        Ok(plan) => plan,
        // The client's cache engine speaks another protocol: it cannot sync
        // through this server and pages instead.
        Err(error @ (RequestError::UnsupportedProtocol(_) | RequestError::NoLaneQueries)) => {
            METRICS.refused(RefusalReason::Protocol);
            return (StatusCode::UPGRADE_REQUIRED, error.to_string()).into_response();
        }
        Err(error @ RequestError::Catalog { .. }) => {
            tracing::error!(error = %error, "soup sync stream lane catalog is invalid");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "the server could not plan the Soup sync stream",
            )
                .into_response();
        }
        Err(error) => {
            METRICS.refused(RefusalReason::BadRequest);
            return (StatusCode::BAD_REQUEST, error.to_string()).into_response();
        }
    };
    let open = match OPEN_STREAMS.try_open(acting_user.macro_user_id.clone()) {
        Ok(open) => open,
        Err(Refusal::AlreadyOpen) => {
            METRICS.refused(RefusalReason::AlreadyOpen);
            return (
                StatusCode::CONFLICT,
                "a Soup sync stream is already open for this user",
            )
                .into_response();
        }
        Err(Refusal::Full) => {
            METRICS.refused(RefusalReason::Full);
            tracing::warn!(
                sync.max_streams = MAX_STREAMS_PER_TASK,
                "soup sync stream refused: every stream slot is taken"
            );
            // 429, not 503: the server is rationing streams, not failing, and
            // a 5xx would count against the service's error monitors.
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, RETRY_AFTER_SECONDS)],
                "the server holds its most open Soup sync streams; retry later",
            )
                .into_response();
        }
    };
    // Only a stream that can run spends the budget: a refusal above costs
    // nothing.
    let budget = SyncStreamBudget::new(state.sync_stream_budget.clone());
    let admission = budget.admit(acting_user.macro_user_id.as_ref()).await;
    if admission == Admission::Unavailable {
        METRICS.budget_unavailable();
    }
    if let Admission::Refused { retry_after } = admission {
        METRICS.refused(RefusalReason::Budget);
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(
                header::RETRY_AFTER,
                retry_after.as_secs().max(1).to_string(),
            )],
            "this user's Soup sync stream budget is spent; retry later",
        )
            .into_response();
    }
    let mail_profile = MailCacheProfile::from_advertised(
        request_parts
            .headers
            .get(MAIL_CACHE_PROFILE_HEADER)
            .and_then(|value| value.to_str().ok()),
    );
    let viewer_id = opaque_viewer_id(acting_user);
    let executor = SchemaPageExecutor {
        state,
        request_parts,
        mail_profile,
        macro_user_id: acting_user.macro_user_id.clone(),
        organization_id: acting_user.user_context.organization_id.map(i64::from),
        viewer_id,
        account_manager: acting_user.account_manager().is_some(),
        lane_lists: graphql_soup::SoupLaneLists::default(),
        turns: PAGE_TURNS.stream(acting_user.macro_user_id.clone()),
        budget: StreamBudget::new(budget, acting_user.macro_user_id.clone(), admission),
        _open: open,
    };
    // The opaque account id, never the email-bearing Macro user id.
    let plan = plan.with_viewer_id(viewer_id.map(|id| id.to_string()));
    let lines = soup_sync_stream::ndjson_stream(plan, executor).map(Ok::<_, Infallible>);
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static(NDJSON_CONTENT_TYPE),
        )],
        Body::from_stream(lines),
    )
        .into_response()
}

/// Runs one page as `POST /soup/graphql` runs a request, when the stream's
/// turn comes. Owned by the response body, so the user's stream slot is
/// released when the body ends or the client disconnects.
struct SchemaPageExecutor {
    state: ApiContext,
    request_parts: Parts,
    mail_profile: MailCacheProfile,
    macro_user_id: MacroUserIdStr<'static>,
    organization_id: Option<i64>,
    viewer_id: Option<Uuid>,
    /// Whether an account manager's credential opened the stream.
    account_manager: bool,
    /// The ordered lists Soup lanes page through, one lane at a time.
    lane_lists: graphql_soup::SoupLaneLists,
    /// This stream's turns on [`PAGE_TURNS`].
    turns: StreamTurns<MacroUserIdStr<'static>>,
    /// The user's budget across streams, charged with each page's time.
    budget: StreamBudget<DssBudgetStore>,
    /// This stream's place in [`OPEN_STREAMS`], released with the body.
    _open: OpenStream<MacroUserIdStr<'static>>,
}

impl PageExecutor for SchemaPageExecutor {
    type Error = serde_json::Error;
    type Turn = ChargedTurn<DssBudgetStore, PageTurn<MacroUserIdStr<'static>>>;

    async fn turn(&self) -> Self::Turn {
        let slot = self.turns.next().await;
        self.budget.turn(slot)
    }

    async fn execute(
        &self,
        request: async_graphql::Request,
        budget: PageBudget,
        room: LaneRoom,
    ) -> Result<serde_json::Value, Self::Error> {
        self.lane_lists.start_page(graphql_soup::LaneRoom {
            items: room.items,
            pages: room.pages,
        });
        let response = telemetry::observe_stream_page(request, |request| {
            let request = graphql_query_context_data(
                request,
                &self.state,
                Some(self.macro_user_id.clone()),
                self.organization_id,
                self.viewer_id,
                self.account_manager,
                Some(budget),
            );
            self.state.graphql_soup_schema.execute(
                request
                    .data(self.mail_profile)
                    .data(self.lane_lists.clone())
                    .data(self.state.graphql_sync_stream_soup.clone())
                    .data(GraphqlRequestParts::new(self.request_parts.clone())),
            )
        })
        .await;
        if let Some(listed) = self.lane_lists.take_listed() {
            // The page's span: the runner runs this future inside it.
            tracing::Span::current().record("sync.listed", listed);
        }
        serde_json::to_value(&response)
    }

    fn charge(&self, turn: Self::Turn) -> impl Future<Output = PageCharge> + Send {
        self.budget.charge(turn)
    }
}

/// The budget store DSS keeps in Redis.
type DssBudgetStore =
    rate_limit_outbound::redis::RedisRateLimitAdapter<redis::aio::ConnectionManager>;
