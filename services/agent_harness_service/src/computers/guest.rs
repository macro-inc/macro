//! The teammate guest daemon's two routes on an agent computer
//! (`hosted_runtimes::domain::guest`), dark: the harness sends no commands
//! yet, and nothing in the computer lifecycle reacts to the socket.
//!
//! - `POST /computers/{computer_id}/guest/claim`, unauthenticated: trades the
//!   enrollment's one-time secret for the computer credential. 200
//!   `{"credential": "mgc_…"}` (again on a re-claim, revoking the earlier one),
//!   401 wrong secret, 503 with `Retry-After` while an enrollment is issued, 410 a
//!   newer generation exists, 429 over the computer's claim budget.
//! - `GET /computers/guest/ws`, `Authorization: Bearer mgc_…`: 401 before the
//!   upgrade for an unknown or revoked credential. The first frame is a hello
//!   within [`HELLO_DEADLINE`] (else 4408) of this protocol (else 4400), naming the
//!   credential's generation (else 4401: the daemon re-claims if its enrollment is
//!   newer). A first frame that is not a hello closes 4400. Pings
//!   every [`GUEST_HEARTBEAT`]; [`GUEST_SILENCE`] without a frame closes 4408.
//!   One socket per computer: a newer one closes the older 4409, on this
//!   replica at once and on another at its next renewal. A revoked credential
//!   closes 4401 at the next renewal ([`GUEST_CONNECTION_RENEW_EVERY`]): the
//!   renewal round checks every held credential, so revocation needs no
//!   signal between replicas.

#[cfg(test)]
mod test;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use agent_harness::inbound::runtime_gateway::{DialAdmission, DialBudget, whole_seconds_after};
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use axum_extra::headers::{Authorization, HeaderMapExt, authorization::Bearer};
use hosted_runtimes::domain::enrollment::GuestSecret;
use hosted_runtimes::domain::guest::{
    GUEST_CONNECTION_RENEW_EVERY, GUEST_HEARTBEAT, GUEST_SILENCE, GuestClaimError, GuestClose,
    GuestConnection, GuestConnectionId, GuestCredential, GuestIdentity, GuestService, GuestStore,
    HELLO_DEADLINE, HarnessReplica, LiveGuest, admit_hello,
};
use hosted_runtimes::domain::ids::ComputerId;
use teammate_guest_protocol::frame::{GuestFrame, Hello};
use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// The guest sockets this replica holds, one per computer.
pub(crate) struct GuestSockets {
    replica: HarnessReplica,
    held: Mutex<HashMap<ComputerId, HeldSocket>>,
}

struct HeldSocket {
    guest: LiveGuest,
    close: oneshot::Sender<GuestClose>,
}

impl GuestSockets {
    pub(crate) fn new(replica: HarnessReplica) -> Self {
        Self {
            replica,
            held: Mutex::new(HashMap::new()),
        }
    }

    /// Hold `guest` as its computer's socket, closing the one it replaces;
    /// the receiver says when this one must close.
    fn hold(&self, guest: LiveGuest) -> oneshot::Receiver<GuestClose> {
        let (close, closed) = oneshot::channel();
        let replaced = self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(guest.identity.computer_id, HeldSocket { guest, close });
        if let Some(replaced) = replaced {
            // Its socket may have closed already; then nobody listens.
            let _ = replaced.close.send(GuestClose::Replaced);
        }
        closed
    }

    /// Forget `connection`, unless a newer socket of its computer replaced it.
    fn release(&self, computer_id: ComputerId, connection: GuestConnectionId) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held
            .get(&computer_id)
            .is_some_and(|socket| socket.guest.connection == connection)
        {
            held.remove(&computer_id);
        }
    }

    /// Close `connections` for `reason`.
    fn close(&self, connections: &[GuestConnectionId], reason: GuestClose) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let computers: Vec<ComputerId> = held
            .iter()
            .filter(|(_, socket)| connections.contains(&socket.guest.connection))
            .map(|(computer, _)| *computer)
            .collect();
        for computer in computers {
            if let Some(socket) = held.remove(&computer) {
                let _ = socket.close.send(reason);
            }
        }
    }

    fn live(&self) -> Vec<LiveGuest> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(|socket| socket.guest)
            .collect()
    }
}

/// What the routes share.
pub(crate) struct GuestRoutes<Store> {
    pub guests: Arc<GuestService<Store>>,
    pub sockets: Arc<GuestSockets>,
    /// Claims per computer: a claim costs a transaction under the
    /// enrollment guard.
    pub claims: Arc<DialBudget<ComputerId>>,
    /// Dials per computer: a daemon stuck redialing is refused before the
    /// upgrade.
    pub dials: Arc<DialBudget<ComputerId>>,
    pub timings: GuestTimings,
}

/// A socket's deadlines: the protocol's, or a test's shorter ones.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GuestTimings {
    pub hello_deadline: std::time::Duration,
    pub heartbeat: std::time::Duration,
    pub silence: std::time::Duration,
}

impl Default for GuestTimings {
    fn default() -> Self {
        Self {
            hello_deadline: HELLO_DEADLINE,
            heartbeat: GUEST_HEARTBEAT,
            silence: GUEST_SILENCE,
        }
    }
}

impl<Store> Clone for GuestRoutes<Store> {
    fn clone(&self) -> Self {
        Self {
            guests: Arc::clone(&self.guests),
            sockets: Arc::clone(&self.sockets),
            claims: Arc::clone(&self.claims),
            dials: Arc::clone(&self.dials),
            timings: self.timings,
        }
    }
}

/// The claim and socket routes.
pub(crate) fn router<Store: GuestStore>(routes: GuestRoutes<Store>) -> Router {
    Router::new()
        .route("/computers/{computer_id}/guest/claim", post(claim::<Store>))
        .route("/computers/guest/ws", get(dial::<Store>))
        .with_state(routes)
}

/// `Retry-After` for a claim that met an enrollment being issued.
const CLAIM_BUSY_RETRY_AFTER_SECONDS: u64 = 2;

/// How long a renewal round may take in all: well inside the lease, so a
/// stalled database never lets a round run into the next.
const RENEWAL_ROUND_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimRequest {
    generation: u64,
    secret: GuestSecret,
}

#[derive(serde::Serialize)]
struct ClaimAnswer {
    credential: String,
}

fn rate_limited(retry_after: std::time::Duration) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(RETRY_AFTER, whole_seconds_after(retry_after).to_string())],
    )
        .into_response()
}

async fn claim<Store: GuestStore>(
    State(routes): State<GuestRoutes<Store>>,
    Path(computer_id): Path<ComputerId>,
    Json(request): Json<ClaimRequest>,
) -> Response {
    if let DialAdmission::Refused { retry_after } = routes.claims.admit(computer_id, Instant::now())
    {
        return rate_limited(retry_after);
    }
    match routes
        .guests
        .claim(computer_id, request.generation, &request.secret)
        .await
    {
        Ok(credential) => Json(ClaimAnswer {
            credential: credential.expose().to_owned(),
        })
        .into_response(),
        Err(GuestClaimError::WrongSecret) => StatusCode::UNAUTHORIZED.into_response(),
        Err(GuestClaimError::Superseded) => StatusCode::GONE.into_response(),
        // Retryable: an enrollment is being issued.
        Err(GuestClaimError::Busy) => (
            StatusCode::SERVICE_UNAVAILABLE,
            [(RETRY_AFTER, CLAIM_BUSY_RETRY_AFTER_SECONDS.to_string())],
        )
            .into_response(),
        Err(GuestClaimError::Internal(error)) => {
            tracing::error!(error = ?error, %computer_id, "guest claim failed");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// How a dial ended before the socket served, or that it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum ConnectOutcome {
    Unauthorized,
    RateLimited,
    Unavailable,
    NoHello,
    NotHello,
    ProtocolMismatch,
    GenerationMismatch,
    Gone,
    Unrecorded,
    Connected,
}

#[tracing::instrument(
    name = "teammates.guest.connect",
    skip_all,
    fields(
        computer_id = tracing::field::Empty,
        protocol = tracing::field::Empty,
        build.version = tracing::field::Empty,
        build.commit = tracing::field::Empty,
        capability_count = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
async fn dial<Store: GuestStore>(
    State(routes): State<GuestRoutes<Store>>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let span = tracing::Span::current();
    let refuse = |outcome: ConnectOutcome, status: StatusCode| {
        span.record("outcome", <&str>::from(outcome));
        status.into_response()
    };

    let credential = headers
        .typed_get::<Authorization<Bearer>>()
        .and_then(|bearer| GuestCredential::parse(bearer.token()).ok());
    let Some(credential) = credential else {
        return refuse(ConnectOutcome::Unauthorized, StatusCode::UNAUTHORIZED);
    };
    let identity = match routes.guests.authenticate(&credential).await {
        Ok(Some(identity)) => identity,
        Ok(None) => return refuse(ConnectOutcome::Unauthorized, StatusCode::UNAUTHORIZED),
        Err(error) => {
            tracing::error!(error = ?error, "guest credential lookup failed");
            return refuse(ConnectOutcome::Unavailable, StatusCode::SERVICE_UNAVAILABLE);
        }
    };
    span.record("computer_id", tracing::field::display(identity.computer_id));
    if let DialAdmission::Refused { retry_after } =
        routes.dials.admit(identity.computer_id, Instant::now())
    {
        span.record("outcome", <&str>::from(ConnectOutcome::RateLimited));
        return rate_limited(retry_after);
    }

    upgrade.on_upgrade(move |socket| serve(socket, identity, routes, span))
}

/// What a socket's first frame turned out to be.
enum FirstFrame {
    Hello(Box<Hello>),
    NotHello,
    Gone,
}

async fn first_frame(socket: &mut WebSocket) -> FirstFrame {
    loop {
        match socket.recv().await {
            Some(Ok(Message::Text(text))) => {
                return match serde_json::from_str::<GuestFrame>(text.as_str()) {
                    Ok(GuestFrame::Hello { hello }) => FirstFrame::Hello(Box::new(hello)),
                    Ok(_) | Err(_) => FirstFrame::NotHello,
                };
            }
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            Some(Ok(Message::Binary(_))) => return FirstFrame::NotHello,
            Some(Ok(Message::Close(_)) | Err(_)) | None => return FirstFrame::Gone,
        }
    }
}

async fn close(socket: &mut WebSocket, reason: GuestClose) {
    let frame = CloseFrame {
        code: reason.code(),
        reason: <&str>::from(reason).into(),
    };
    // The guest may be gone already; there is nothing to do about that.
    let _ = socket.send(Message::Close(Some(frame))).await;
}

/// Admit the socket on its hello, then serve it until it ends.
async fn serve<Store: GuestStore>(
    mut socket: WebSocket,
    identity: GuestIdentity,
    routes: GuestRoutes<Store>,
    connect: tracing::Span,
) {
    let admitted = async {
        let outcome = |outcome: ConnectOutcome| {
            tracing::Span::current().record("outcome", <&str>::from(outcome));
        };
        let hello =
            match tokio::time::timeout(routes.timings.hello_deadline, first_frame(&mut socket))
                .await
            {
                Ok(FirstFrame::Hello(hello)) => *hello,
                Ok(FirstFrame::NotHello) => {
                    outcome(ConnectOutcome::NotHello);
                    close(&mut socket, GuestClose::Protocol).await;
                    return None;
                }
                Ok(FirstFrame::Gone) => {
                    outcome(ConnectOutcome::Gone);
                    return None;
                }
                Err(_) => {
                    outcome(ConnectOutcome::NoHello);
                    close(&mut socket, GuestClose::TimedOut).await;
                    return None;
                }
            };
        let span = tracing::Span::current();
        span.record("protocol", hello.protocol);
        span.record("build.version", hello.build.version.as_str());
        span.record("build.commit", hello.build.commit.as_str());
        span.record("capability_count", hello.capabilities.len());
        if let Err(reason) = admit_hello(&hello, &identity) {
            outcome(match reason {
                GuestClose::Revoked => ConnectOutcome::GenerationMismatch,
                GuestClose::Protocol | GuestClose::TimedOut | GuestClose::Replaced => {
                    ConnectOutcome::ProtocolMismatch
                }
            });
            close(&mut socket, reason).await;
            return None;
        }

        let connection = GuestConnectionId::generate();
        let closed = routes.sockets.hold(LiveGuest {
            connection,
            identity,
        });
        let recorded = routes
            .guests
            .connected(GuestConnection {
                id: connection,
                identity,
                replica: routes.sockets.replica,
                hello,
            })
            .await;
        if let Err(error) = recorded {
            // Unrecorded, the next renewal would read it as replaced; let
            // the guest redial instead.
            tracing::error!(error = ?error, "could not record a guest socket");
            outcome(ConnectOutcome::Unrecorded);
            routes.sockets.release(identity.computer_id, connection);
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: axum::extract::ws::close_code::ERROR,
                    reason: "unrecorded".into(),
                })))
                .await;
            return None;
        }
        outcome(ConnectOutcome::Connected);
        Some((connection, closed))
    }
    .instrument(connect.clone())
    .await;
    // The connect span ends with the admission; the disconnect joins its trace.
    let connect_context = connect.in_scope(hosted_runtimes::domain::telemetry::traceparent);
    drop(connect);
    let Some((connection, closed)) = admitted else {
        return;
    };

    let connected_at = Instant::now();
    let reason = run(&mut socket, closed, routes.timings).await;
    let disconnect = tracing::info_span!(
        "teammates.guest.disconnect",
        computer_id = %identity.computer_id,
        %connection,
        reason,
        connected_for_ms = u64::try_from(connected_at.elapsed().as_millis()).unwrap_or(u64::MAX),
    );
    hosted_runtimes::domain::telemetry::attach(&disconnect, connect_context.as_deref());
    async {
        routes.sockets.release(identity.computer_id, connection);
        if let Err(error) = routes
            .guests
            .disconnected(identity.computer_id, connection)
            .await
        {
            tracing::warn!(error = ?error, "could not forget a guest socket");
        }
    }
    .instrument(disconnect)
    .await;
}

/// Serve an admitted socket: ping, watch for silence, and close when told.
/// Dark: frames after the hello are read and dropped. Returns why it ended.
async fn run(
    socket: &mut WebSocket,
    mut closed: oneshot::Receiver<GuestClose>,
    timings: GuestTimings,
) -> &'static str {
    let mut last_heard = Instant::now();
    let mut pings = tokio::time::interval_at(Instant::now() + timings.heartbeat, timings.heartbeat);
    pings.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            reason = &mut closed => {
                // A dropped sender is the registry forgetting this socket
                // without a reason, which only a replacement does.
                let reason = reason.unwrap_or(GuestClose::Replaced);
                close(socket, reason).await;
                return reason.into();
            }
            frame = socket.recv() => match frame {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return "guest_closed",
                Some(Ok(_)) => last_heard = Instant::now(),
            },
            _ = pings.tick() => {
                if last_heard.elapsed() >= timings.silence {
                    close(socket, GuestClose::TimedOut).await;
                    return "silent";
                }
                if socket.send(Message::Ping(Default::default())).await.is_err() {
                    return "send_failed";
                }
            }
        }
    }
}

/// Renew the presence of this replica's sockets every
/// [`GUEST_CONNECTION_RENEW_EVERY`], closing the revoked and the replaced.
pub(crate) fn spawn_renewal<Store: GuestStore>(
    guests: Arc<GuestService<Store>>,
    sockets: Arc<GuestSockets>,
    tracker: &TaskTracker,
    shutdown: CancellationToken,
) {
    tracker.spawn(async move {
        let mut ticker = tokio::time::interval(GUEST_CONNECTION_RENEW_EVERY);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => break,
                _ = ticker.tick() => renew(&guests, &sockets).await,
            }
        }
    });
}

async fn renew<Store: GuestStore>(guests: &GuestService<Store>, sockets: &GuestSockets) {
    let live = sockets.live();
    let span = tracing::info_span!(
        "teammates.guest.renew",
        sockets = live.len(),
        revoked = tracing::field::Empty,
        replaced = tracing::field::Empty,
    );
    async {
        let round =
            tokio::time::timeout(RENEWAL_ROUND_DEADLINE, guests.renew(sockets.replica, &live))
                .await;
        match round {
            Err(_) => tracing::warn!("guest presence renewal ran out of time"),
            Ok(Ok(renewal)) => {
                let span = tracing::Span::current();
                span.record("revoked", renewal.revoked.len());
                span.record("replaced", renewal.replaced.len());
                sockets.close(&renewal.revoked, GuestClose::Revoked);
                sockets.close(&renewal.replaced, GuestClose::Replaced);
            }
            // A failed round closes nothing: the leases outlast two more.
            Ok(Err(error)) => tracing::warn!(error = ?error, "guest presence renewal failed"),
        }
    }
    .instrument(span)
    .await;
}
