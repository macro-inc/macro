//! Watching and driving an agent teammate's computer screen.
//!
//! `POST /computers/{harness_id}/screen/tickets` returns a single-use ticket
//! when the domain's checks pass (`View` to watch, `Manage` to drive, never
//! a program or an agent account); `GET /computers/{harness_id}/screen/ws?ticket=…`
//! opens the screen socket with it. Media reaches the guest only through
//! [`tunnel::GuestTunnel`]s; the domain (tickets, lease, audit, the agent
//! hold) is `crates/ai/teammates/computer_screen`.

use std::sync::Arc;

use agent_session_core::connection::RuntimeConnectionId;

use axum::extract::{FromRef, Path, Query, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use computer_screen_outbound::lease_changes::PgLeaseChanges;
use computer_screen_outbound::pg::PgScreenRepo;
use harness_id::HarnessId;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use {
    computer_screen_core::models::Caller, computer_screen_core::models::Mode,
    computer_screen_core::models::Surface, computer_screen_core::models::TicketRequest,
    computer_screen_core::models::TicketSecret, computer_screen_core::models::Transport,
};
use {computer_screen_core::service::ScreenError, computer_screen_core::service::ScreenService};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::AccountHolderOrInternal,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::is_program_run,
};

pub mod access;
pub mod clipboard_secrets;
#[cfg(test)]
pub(crate) mod fake_guest;
pub mod guest_screen;
pub mod media;
mod rfb;
mod socket;
mod telemetry;
#[cfg(test)]
mod test;
pub mod tunnel;

use media::ScreenMedia;
use socket::{SocketDeps, Viewers};

/// The screen service over `pool`, with no fleet: for tests.
#[cfg(test)]
pub(crate) async fn test_screens(pool: sqlx::PgPool) -> Arc<Screens> {
    let tasks = tokio_util::task::TaskTracker::new();
    let shutdown = CancellationToken::new();
    Arc::new(ScreenService::new(
        PgScreenRepo::new(pool.clone()),
        guest_screen::GuestScreen::new(None, &tasks, shutdown.clone()),
        PgLeaseChanges::listen(pool.clone(), &tasks, shutdown).await,
        access::HarnessScreenAccess::new(
            Arc::new(harnesses_core::service::HarnessServiceImpl::new(
                harnesses_outbound::pg_harness_repo::PgHarnessRepo::new(pool.clone()),
                hosted_runtimes_outbound::pg::PgComputerAgents::new(pool.clone()),
            )),
            hosted_runtimes_core::rollout::ComputerRollout::default(),
            hosted_runtimes_outbound::pg::PgComputerAgents::new(pool.clone()),
        ),
        access::MacroPeople::new(pool),
    ))
}

/// The largest message a viewer may send.
const MAX_VIEWER_MESSAGE_BYTES: usize = 1 << 20;

/// The screen service this process runs.
pub type Screens = ScreenService<
    PgScreenRepo,
    guest_screen::GuestScreen,
    PgLeaseChanges,
    access::HarnessScreenAccess,
    access::MacroPeople,
>;

/// Agents' status lines and their changes, shown in every `state`.
pub type ScreenActivity = team_agents_core::activity::ActivityFeed<
    team_agents_outbound::pg_activity::PgActivityStore,
    team_agents_outbound::pg_activity::PgActivityChanges,
>;

/// One media path per transport.
#[derive(Clone)]
pub struct ScreenMedias {
    /// Raw RFB into noVNC.
    pub vnc: Arc<dyn ScreenMedia>,
}

impl ScreenMedias {
    fn of(&self, transport: Transport) -> Arc<dyn ScreenMedia> {
        match transport {
            Transport::Vnc => Arc::clone(&self.vnc),
        }
    }
}

/// The current macrod connection, when registered on this replica.
pub type MacrodConnection = Arc<dyn Fn(HarnessId) -> Option<RuntimeConnectionId> + Send + Sync>;

/// State for the screen routes.
pub struct ScreenState<Auth> {
    screens: Arc<Screens>,
    activity: Arc<ScreenActivity>,
    tunnel: Arc<dyn tunnel::GuestTunnel>,
    waker: Arc<dyn tunnel::ScreenWaker>,
    medias: ScreenMedias,
    macrod_connection: MacrodConnection,
    viewers: Arc<Viewers>,
    shutdown: CancellationToken,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for ScreenState<Auth> {
    fn clone(&self) -> Self {
        Self {
            screens: Arc::clone(&self.screens),
            activity: Arc::clone(&self.activity),
            tunnel: Arc::clone(&self.tunnel),
            waker: Arc::clone(&self.waker),
            medias: self.medias.clone(),
            macrod_connection: Arc::clone(&self.macrod_connection),
            viewers: Arc::clone(&self.viewers),
            shutdown: self.shutdown.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Auth> FromRef<ScreenState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &ScreenState<Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// What the screen routes are built from.
pub struct ScreenRoutes<Auth> {
    pub screens: Arc<Screens>,
    pub activity: Arc<ScreenActivity>,
    pub tunnel: Arc<dyn tunnel::GuestTunnel>,
    pub waker: Arc<dyn tunnel::ScreenWaker>,
    pub medias: ScreenMedias,
    pub macrod_connection: MacrodConnection,
    pub shutdown: CancellationToken,
    pub authorization_state: MacroAuthorizationState<Auth>,
}

/// Build the screen routes.
pub fn router<Auth>(routes: ScreenRoutes<Auth>) -> Router
where
    Auth: MacroAuthorizationService,
{
    let state = ScreenState {
        screens: routes.screens,
        activity: routes.activity,
        tunnel: routes.tunnel,
        waker: routes.waker,
        medias: routes.medias,
        macrod_connection: routes.macrod_connection,
        viewers: Arc::new(Viewers::default()),
        shutdown: routes.shutdown,
        authorization_state: routes.authorization_state,
    };
    Router::new()
        .route(
            "/computers/{harness_id}/screen/tickets",
            post(ticket_handler::<Auth>),
        )
        .route(
            "/computers/{harness_id}/screen/ws",
            get(socket_handler::<Auth>),
        )
        .with_state(state)
}

/// Why a ticket was refused, as the browser sees it.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct TicketError(#[from] ScreenError);

impl IntoResponse for TicketError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            ScreenError::RolloutDisabled => (StatusCode::FORBIDDEN, Some("rollout_disabled")),
            ScreenError::ProgramRefused
            | ScreenError::AgentRefused
            | ScreenError::NoAccess
            | ScreenError::DriveNotAllowed
            | ScreenError::AgentNotPausable => (StatusCode::FORBIDDEN, None),
            ScreenError::NotFound => (StatusCode::NOT_FOUND, None),
            ScreenError::NotAComputer => (StatusCode::BAD_REQUEST, None),
            // Distinct codes: a rate limit is retried later, a full computer is not.
            ScreenError::TooManyTickets => {
                (StatusCode::TOO_MANY_REQUESTS, Some("too_many_tickets"))
            }
            ScreenError::TooManySockets => {
                (StatusCode::TOO_MANY_REQUESTS, Some("too_many_screens"))
            }
            ScreenError::Internal(report) => {
                tracing::error!(error = ?report, "screen ticket failed");
                (StatusCode::INTERNAL_SERVER_ERROR, None)
            }
        };
        let message = match &self.0 {
            ScreenError::Internal(_) => "something went wrong".to_owned(),
            error => error.to_string(),
        };
        let mut body = serde_json::json!({ "message": message });
        if let Some(code) = code {
            body["code"] = serde_json::Value::from(code);
        }
        (status, Json(body)).into_response()
    }
}

/// Harness path.
#[derive(Debug, serde::Deserialize)]
pub struct HarnessPath {
    harness_id: HarnessId,
}

/// `POST /computers/{harness_id}/screen/tickets` body.
#[derive(Debug, serde::Deserialize, utoipa::ToSchema)]
pub struct ScreenTicketRequest {
    /// How the screen reaches the browser.
    #[schema(value_type = String, example = "vnc")]
    pub transport: Transport,
    /// What to show: `desktop`.
    #[schema(value_type = String, example = "desktop")]
    pub surface: Surface,
    /// `view` (watch) or `drive` (watch, and take over when free).
    #[schema(value_type = String, example = "view")]
    pub mode: Mode,
}

/// A single-use screen ticket.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenTicket {
    /// The ticket, for the socket's `ticket` query parameter. Works once.
    pub ticket: String,
    /// When it stops working, a minute after it was issued.
    pub expires_at: chrono::DateTime<chrono::Utc>,
    /// The socket's path under the agent harness service.
    pub url: String,
}

/// Issue a ticket to watch, or drive, a computer's screen.
#[utoipa::path(
    post,
    tag = "computers",
    operation_id = "create_computer_screen_ticket",
    path = "/computers/{harness_id}/screen/tickets",
    params(("harness_id" = String, Path, description = "Harness ID")),
    request_body = ScreenTicketRequest,
    responses((status = 200, body = ScreenTicket), (status = 400), (status = 403), (status = 404), (status = 429))
)]
pub async fn ticket_handler<Auth>(
    State(state): State<ScreenState<Auth>>,
    caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
    headers: HeaderMap,
    Path(path): Path<HarnessPath>,
    Json(body): Json<ScreenTicketRequest>,
) -> Result<Json<ScreenTicket>, TicketError>
where
    Auth: MacroAuthorizationService,
{
    let span = tracing::info_span!(
        "computer.screen.ticket",
        harness.id = %path.harness_id,
        screen.transport = %body.transport,
        screen.surface = %body.surface,
        screen.mode = %body.mode,
    );
    async move {
        let user = &caller.authorization.user;
        let request = TicketRequest {
            harness_id: path.harness_id,
            user_id: user.macro_user_id.clone(),
            caller: if is_program_run(user.attribution(), &headers) {
                Caller::Program
            } else {
                Caller::Person
            },
            transport: body.transport,
            surface: body.surface,
            mode: body.mode,
        };
        let traceparent = hosted_runtimes_core::telemetry::traceparent();
        let issued = state
            .screens
            .issue_ticket(request, traceparent.as_deref())
            .await?;
        tracing::info!("computer.screen.ticket_issued");
        Ok(Json(ScreenTicket {
            ticket: issued.secret.expose().to_owned(),
            expires_at: issued.expires_at,
            url: format!("/computers/{}/screen/ws", path.harness_id),
        }))
    }
    .instrument(span)
    .await
}

/// The socket's query.
#[derive(serde::Deserialize)]
pub struct SocketQuery {
    ticket: String,
    journey: Option<uuid::Uuid>,
    attempt: Option<std::num::NonZeroU32>,
}

/// Open the screen socket with a ticket. Browsers can't set headers on a
/// WebSocket, so the ticket is the credential.
async fn socket_handler<Auth>(
    State(state): State<ScreenState<Auth>>,
    Path(path): Path<HarnessPath>,
    Query(query): Query<SocketQuery>,
    upgrade: WebSocketUpgrade,
) -> Response
where
    Auth: MacroAuthorizationService,
{
    let redeemed = match state.screens.redeem(&TicketSecret::new(query.ticket)).await {
        Ok(Some(redeemed)) if redeemed.grant.harness_id == path.harness_id => redeemed,
        Ok(_) => return StatusCode::FORBIDDEN.into_response(),
        Err(error) => {
            tracing::error!(error = ?error, "could not redeem a screen ticket");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let grant = redeemed.grant;
    let media = state.medias.of(grant.transport);

    // The rollout and the harness's permissions, every 30 s; a lookup that
    // fails is retried, up to three in a row.
    let reauthorize: socket::Reauthorize = {
        let screens = Arc::clone(&state.screens);
        let grant = grant.clone();
        Arc::new(move || {
            let screens = Arc::clone(&screens);
            let grant = grant.clone();
            Box::pin(async move {
                screens
                    .reauthorize(&grant)
                    .await
                    .inspect_err(
                        |error| tracing::warn!(error = ?error, "could not recheck screen access"),
                    )
                    .ok()
            })
        })
    };
    let deps = SocketDeps {
        screens: Arc::clone(&state.screens),
        activity: Arc::clone(&state.activity),
        tunnel: Arc::clone(&state.tunnel),
        waker: Arc::clone(&state.waker),
        media,
        macrod_connection: Arc::clone(&state.macrod_connection),
        viewers: Arc::clone(&state.viewers),
        reauthorize,
        reauthorize_every: socket::REAUTHORIZE_EVERY,
        idle: socket::IDLE,
        shutdown: state.shutdown.clone(),
    };
    let attempt = query.journey.zip(query.attempt);
    let span = socket::session_span(&grant, redeemed.traceparent.as_deref(), attempt);
    let failed_span = span.clone();
    upgrade
        .max_message_size(MAX_VIEWER_MESSAGE_BYTES)
        .on_failed_upgrade(move |_| socket::upgrade_failed(failed_span))
        .on_upgrade(move |socket| socket::serve(socket, grant, deps, span))
}
