//! The teammate guest daemon's two routes on an agent computer
//! (`hosted_runtimes::domain::guest`): the only way the harness reaches it.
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
//! - Commands (`hosted_runtimes::domain::guest::command`) reach the replica
//!   holding the socket over the runtime bus ([`ForwardGuestCommand`]); one
//!   it no longer holds is published undelivered. Each `progress` and
//!   `outcome` frame is recorded and published before an outcome is acked;
//!   a replayed outcome is acked again. Other frames are dropped.
//! - An admitted socket is its computer's presence ([`GuestPresenceEvents`]:
//!   `GuestConnected`; `GuestDisconnected` once its computer's socket closes
//!   unreplaced). A guest whose hello names no runtime installs the desired one
//!   ([`ensure_runtime`]) before the agent's hand-off ([`deliver_agent`]),
//!   which waits for it on the socket's lock. A guest whose hello says its
//!   last Home Manager switch failed is sent `home.rebuild` once per image
//!   on this replica ([`rebuild_home`]). A guest serving `screen.identify` is
//!   told its computer's harness on every connect ([`identify_screen`]): the
//!   agent's take-over links name it. A guest serving `browser.*` is pushed
//!   its browser network's lease while its socket lives here
//!   ([`browser::keep_browser_network`]), and its browser events go there.
//! - A hello's capabilities this build doesn't know are recorded on the
//!   connect span and never sent a command.

pub(crate) mod browser;
mod bus;
#[cfg(test)]
mod test;

pub(crate) use browser::{GuestBrowserNetwork, PoolBrowserNetwork};
pub(crate) use bus::{ForwardGuestCommand, RedisGuestCommandBus};

use std::collections::{HashMap, HashSet};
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
use harness_id::HarnessId;
use hosted_runtimes::domain::enrollment::GuestSecret;
use hosted_runtimes::domain::guest::command::{
    GuestCommandBus, GuestCommandService, GuestCommandStore, GuestCommands as _, outcome_kind,
};
use hosted_runtimes::domain::guest::{
    GUEST_CONNECTION_RENEW_EVERY, GUEST_HEARTBEAT, GUEST_SILENCE, GuestClaimError, GuestClose,
    GuestConnection, GuestConnectionId, GuestCredential, GuestIdentity, GuestService, GuestStore,
    HELLO_DEADLINE, HarnessReplica, LiveGuest, admit_hello,
};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::runtime_admin::DesiredBundle;
use hosted_runtimes::domain::runtime_update::{
    BundleIdentity, RunningRuntime, RuntimeUpdateResult,
};
use teammate_guest_protocol::command::{
    AgentOutcome, Capability, GuestCommand, GuestOutcome, HomeCommand, RuntimeCommand,
    RuntimeOutcome, ScreenCommand,
};
use teammate_guest_protocol::frame::{
    Envelope, GuestEvent, GuestFrame, HarnessFrame, Hello, HomeStatus,
};
use teammate_guest_protocol::runtime::GuestRuntimeOutcome;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// The guest sockets this replica holds, one per computer.
pub(crate) struct GuestSockets {
    replica: HarnessReplica,
    held: Mutex<HashMap<ComputerId, HeldSocket>>,
    /// The computers (and the image each was on) this replica has sent
    /// `home.rebuild` after a failed switch, so a broken configuration is
    /// not rebuilt again on every wake.
    home_rebuilds: Mutex<HashSet<(ComputerId, Option<String>)>>,
}

struct HeldSocket {
    guest: LiveGuest,
    close: oneshot::Sender<GuestClose>,
    commands: mpsc::Sender<Envelope>,
    /// Whether the guest has a runtime: its hello's, until a
    /// `runtime.install` here applies one. Held while that install runs.
    runtime: Arc<tokio::sync::Mutex<bool>>,
}

/// Commands queued for one socket beyond which a forward is undelivered.
const QUEUED_COMMANDS: usize = 16;

/// What a held socket is told: when to close, and the commands to send.
struct SocketControl {
    closed: oneshot::Receiver<GuestClose>,
    commands: mpsc::Receiver<Envelope>,
}

impl GuestSockets {
    pub(crate) fn new(replica: HarnessReplica) -> Self {
        Self {
            replica,
            held: Mutex::new(HashMap::new()),
            home_rebuilds: Mutex::new(HashSet::new()),
        }
    }

    /// Whether `computer_id` on `image` is yet to be sent a rebuild: true
    /// once.
    fn first_home_rebuild(&self, computer_id: ComputerId, image: Option<String>) -> bool {
        self.home_rebuilds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((computer_id, image))
    }

    /// Hold `guest` as its computer's socket, closing the one it replaces.
    fn hold(&self, guest: LiveGuest, runtime: Arc<tokio::sync::Mutex<bool>>) -> SocketControl {
        let (close, closed) = oneshot::channel();
        let (commands, queued) = mpsc::channel(QUEUED_COMMANDS);
        let replaced = self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                guest.identity.computer_id,
                HeldSocket {
                    guest,
                    close,
                    commands,
                    runtime,
                },
            );
        if let Some(replaced) = replaced {
            // Its socket may have closed already; then nobody listens.
            let _ = replaced.close.send(GuestClose::Replaced);
        }
        SocketControl {
            closed,
            commands: queued,
        }
    }

    /// Queue `envelope` for `connection` if this replica holds it; whether
    /// it was queued.
    fn send(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
        envelope: Envelope,
    ) -> bool {
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.get(&computer_id)
            .filter(|socket| socket.guest.connection == connection)
            .is_some_and(|socket| socket.commands.try_send(envelope).is_ok())
    }

    /// The socket this replica holds for `computer_id`, if any.
    pub(crate) fn connection_of(&self, computer_id: ComputerId) -> Option<GuestConnectionId> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&computer_id)
            .map(|socket| socket.guest.connection)
    }

    /// Whether the guest of the socket this replica holds for `computer_id`
    /// has a runtime, if it holds one.
    pub(crate) fn runtime_of(
        &self,
        computer_id: ComputerId,
    ) -> Option<Arc<tokio::sync::Mutex<bool>>> {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&computer_id)
            .map(|socket| Arc::clone(&socket.runtime))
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
pub(crate) struct GuestRoutes<Store, CommandStore, Bus> {
    pub guests: Arc<GuestService<Store>>,
    pub commands: Arc<GuestCommandService<CommandStore, Bus>>,
    pub sockets: Arc<GuestSockets>,
    /// Claims per computer: a claim costs a transaction under the
    /// enrollment guard.
    pub claims: Arc<DialBudget<ComputerId>>,
    /// Dials per computer: a daemon stuck redialing is refused before the
    /// upgrade.
    pub dials: Arc<DialBudget<ComputerId>>,
    pub timings: GuestTimings,
    /// The computer lifecycle, told when a socket is admitted and when its
    /// computer's socket closes; `None` where this service drives no fleet.
    pub presence: Option<Arc<dyn GuestPresenceEvents>>,
    /// The runtime a guest with none installs; `None` where this service
    /// drives no fleet.
    pub desired_runtime: Option<DesiredRuntime>,
    /// A computer's harness, which a guest serving `screen.identify` is
    /// told on every connect; `None` where this service drives no fleet.
    pub harness_of: Option<HarnessOf>,
    /// The proxy pool a guest serving `browser.*` is pushed its lease from,
    /// and how often.
    pub browser_network: Option<Arc<dyn GuestBrowserNetwork>>,
    pub browser_rhythm: browser::BrowserRhythm,
}

/// A computer's live harness: its id addresses the computer's screen
/// (`/app/screen/<harness id>`).
pub(crate) type HarnessOf = Arc<
    dyn Fn(
            ComputerId,
        )
            -> futures::future::BoxFuture<'static, Result<Option<HarnessId>, rootcause::Report>>
        + Send
        + Sync,
>;

/// What the computer lifecycle hears of guest sockets: an agent computer's
/// presence.
pub(crate) trait GuestPresenceEvents: Send + Sync {
    /// The computer's socket was admitted.
    fn connected(&self, computer_id: ComputerId) -> futures::future::BoxFuture<'_, ()>;
    /// The computer's socket closed, and no other replaced it.
    fn disconnected(&self, computer_id: ComputerId) -> futures::future::BoxFuture<'_, ()>;
}

/// The environment's desired release and its bundle; `None` before one is
/// set.
pub(crate) type DesiredBundleOf = Arc<
    dyn Fn()
            -> futures::future::BoxFuture<'static, Result<Option<DesiredBundle>, rootcause::Report>>
        + Send
        + Sync,
>;

/// Record what a computer's guest installed as its first runtime; whether
/// it was recorded.
pub(crate) type RecordFirstRuntime = Arc<
    dyn Fn(
            ComputerId,
            RunningRuntime,
        ) -> futures::future::BoxFuture<'static, Result<bool, rootcause::Report>>
        + Send
        + Sync,
>;

/// The runtime a guest with none installs, and where its install is
/// recorded.
#[derive(Clone)]
pub(crate) struct DesiredRuntime {
    /// What a guest with no runtime installs.
    pub bundle: DesiredBundleOf,
    /// Records an applied install, so the release rollout counts the
    /// computer on its bundle rather than sending it the same one again.
    pub installed: RecordFirstRuntime,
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

impl<Store, CommandStore, Bus> Clone for GuestRoutes<Store, CommandStore, Bus> {
    fn clone(&self) -> Self {
        Self {
            guests: Arc::clone(&self.guests),
            commands: Arc::clone(&self.commands),
            sockets: Arc::clone(&self.sockets),
            claims: Arc::clone(&self.claims),
            dials: Arc::clone(&self.dials),
            timings: self.timings,
            presence: self.presence.clone(),
            desired_runtime: self.desired_runtime.clone(),
            harness_of: self.harness_of.clone(),
            browser_network: self.browser_network.clone(),
            browser_rhythm: self.browser_rhythm,
        }
    }
}

/// The claim and socket routes.
pub(crate) fn router<Store: GuestStore, CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    routes: GuestRoutes<Store, CommandStore, Bus>,
) -> Router {
    Router::new()
        .route(
            "/computers/{computer_id}/guest/claim",
            post(claim::<Store, CommandStore, Bus>),
        )
        .route("/computers/guest/ws", get(dial::<Store, CommandStore, Bus>))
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

async fn claim<Store: GuestStore, CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    State(routes): State<GuestRoutes<Store, CommandStore, Bus>>,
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
        unknown_capability_count = tracing::field::Empty,
        unknown_capabilities = tracing::field::Empty,
        outcome = tracing::field::Empty,
    )
)]
async fn dial<Store: GuestStore, CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    State(routes): State<GuestRoutes<Store, CommandStore, Bus>>,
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
async fn serve<Store: GuestStore, CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    mut socket: WebSocket,
    identity: GuestIdentity,
    routes: GuestRoutes<Store, CommandStore, Bus>,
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
        span.record("capability_count", hello.capabilities.known.len());
        if !hello.capabilities.unknown.is_empty() {
            // A newer daemon's: never sent a command. Names are not secrets.
            span.record("unknown_capability_count", hello.capabilities.unknown.len());
            span.record(
                "unknown_capabilities",
                unknown_names(&hello.capabilities.unknown).as_str(),
            );
        }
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
        let runtime = Arc::new(tokio::sync::Mutex::new(hello.runtime.is_some()));
        let rebuild = hello.home == HomeStatus::SwitchFailed
            && routes
                .sockets
                .first_home_rebuild(identity.computer_id, hello.image.clone());
        let identify = hello.capabilities.contains(Capability::ScreenIdentify);
        let browser = hello.capabilities.contains(Capability::BrowserLease)
            && hello.capabilities.contains(Capability::BrowserNone);
        let control = routes.sockets.hold(
            LiveGuest {
                connection,
                identity,
            },
            Arc::clone(&runtime),
        );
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
        // A guest with no runtime (a new computer, or one on a new image)
        // installs the desired one before its agent first starts: the agent's
        // hand-off waits for it on this socket's lock.
        if !*runtime.lock().await {
            let commands = Arc::clone(&routes.commands);
            let desired = routes.desired_runtime.clone();
            let computer_id = identity.computer_id;
            tokio::spawn(
                async move {
                    ensure_runtime(&commands, computer_id, &runtime, desired.as_ref()).await;
                }
                .in_current_span(),
            );
        }
        if rebuild {
            let commands = Arc::clone(&routes.commands);
            let computer_id = identity.computer_id;
            tokio::spawn(
                async move { rebuild_home(&commands, computer_id).await }.in_current_span(),
            );
        }
        // The agent builds its owner's take-over link from its harness id,
        // which the harness's exec wrote before guest daemons.
        if let Some(harness_of) = routes.harness_of.clone().filter(|_| identify) {
            let commands = Arc::clone(&routes.commands);
            let computer_id = identity.computer_id;
            tokio::spawn(
                async move { identify_screen(&commands, computer_id, &harness_of).await }
                    .in_current_span(),
            );
        }
        // The browser network's lease, pushed and renewed while this socket
        // lives; its events reach it from `run`. Each round is a trace of its
        // own, not the connect's.
        let (browser_events, events) = mpsc::unbounded_channel();
        let browser_stop = CancellationToken::new();
        if let Some(network) = routes.browser_network.clone().filter(|_| browser) {
            tokio::spawn(browser::keep_browser_network(
                Arc::clone(&routes.commands)
                    as hosted_runtimes::domain::guest::command::SharedGuestCommands,
                network,
                identity.computer_id,
                events,
                routes.browser_rhythm,
                browser_stop.clone(),
            ));
        }
        if let Some(presence) = &routes.presence {
            presence.connected(identity.computer_id).await;
        }
        Some((
            connection,
            control,
            browser_events,
            browser_stop.drop_guard(),
        ))
    }
    .instrument(connect.clone())
    .await;
    // The connect span ends with the admission; the disconnect joins its trace.
    let connect_context = connect.in_scope(hosted_runtimes::domain::telemetry::traceparent);
    drop(connect);
    let Some((connection, control, browser_events, browser)) = admitted else {
        return;
    };

    let connected_at = Instant::now();
    let reason = run(
        &mut socket,
        control,
        identity.computer_id,
        &routes.commands,
        routes.timings,
        &browser_events,
    )
    .await;
    drop(browser);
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
        match routes
            .guests
            .disconnected(identity.computer_id, connection)
            .await
        {
            // Another socket replaced this one: the computer is still there.
            Ok(false) => {}
            Ok(true) => {
                if let Some(presence) = &routes.presence {
                    presence.disconnected(identity.computer_id).await;
                }
            }
            Err(error) => tracing::warn!(error = ?error, "could not forget a guest socket"),
        }
    }
    .instrument(disconnect)
    .await;
}

/// Serve an admitted socket: ping, watch for silence, send the commands
/// queued for it, record what the guest answers, and close when told.
/// Returns why it ended.
async fn run<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    socket: &mut WebSocket,
    control: SocketControl,
    computer_id: ComputerId,
    commands: &GuestCommandService<CommandStore, Bus>,
    timings: GuestTimings,
    events: &mpsc::UnboundedSender<GuestEvent>,
) -> &'static str {
    let SocketControl {
        mut closed,
        commands: mut queued,
    } = control;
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
            Some(envelope) = queued.recv() => {
                if !send_command(socket, commands, envelope).await {
                    return "send_failed";
                }
            }
            frame = socket.recv() => match frame {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return "guest_closed",
                Some(Ok(Message::Text(text))) => {
                    last_heard = Instant::now();
                    if !answer(socket, computer_id, commands, events, text.as_str()).await {
                        return "send_failed";
                    }
                }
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

/// Send `frame` as a text message; whether the socket took it.
async fn send_frame(socket: &mut WebSocket, frame: &HarnessFrame) -> bool {
    let Ok(text) = serde_json::to_string(frame) else {
        tracing::error!("could not encode a frame for a guest");
        return false;
    };
    socket.send(Message::Text(text.into())).await.is_ok()
}

/// Send a queued command; whether the socket took it. One it didn't take
/// is published undelivered, so its waiter doesn't wait out its deadline.
async fn send_command<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    socket: &mut WebSocket,
    commands: &GuestCommandService<CommandStore, Bus>,
    envelope: Envelope,
) -> bool {
    let id = envelope.id;
    let sent = send_frame(socket, &HarnessFrame::Command { envelope }).await;
    if !sent {
        commands
            .undelivered(id)
            .await
            .inspect_err(|error| tracing::warn!(error = ?error, command_id = %id, "could not publish an undelivered guest command"))
            .ok();
    }
    sent
}

/// Record a frame the guest sent after its hello, and ack an outcome once
/// it is recorded; false when the socket failed. An outcome that couldn't be
/// recorded is not acked: the guest replays it after its next hello.
async fn answer<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    socket: &mut WebSocket,
    computer_id: ComputerId,
    commands: &GuestCommandService<CommandStore, Bus>,
    events: &mpsc::UnboundedSender<GuestEvent>,
    text: &str,
) -> bool {
    // The parse error can quote the frame, so only its kind is logged.
    let Ok(frame) = serde_json::from_str::<GuestFrame>(text) else {
        tracing::warn!(%computer_id, "dropping a malformed guest frame");
        return true;
    };
    match frame {
        GuestFrame::Progress { id, progress } => {
            commands
                .progressed(computer_id, id, progress)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, command_id = %id, "could not record guest progress"))
                .ok();
            true
        }
        GuestFrame::Outcome { id, outcome } => {
            if let Err(error) = commands.finished(computer_id, id, outcome).await {
                tracing::warn!(error = ?error, command_id = %id, "could not record a guest outcome");
                return true;
            }
            if !send_frame(socket, &HarnessFrame::Ack { id }).await {
                return false;
            }
            commands
                .acked(computer_id, id)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, command_id = %id, "could not note a guest ack"))
                .ok();
            true
        }
        // The browser network acts on its events (none while the guest
        // serves no `browser.*`, which then sends none).
        GuestFrame::Event { event } => {
            let _ = events.send(event);
            true
        }
        // A second hello changes nothing.
        GuestFrame::Hello { .. } => true,
    }
}

/// Carry out a [`ForwardGuestCommand`] from the runtime bus: queue it on the
/// socket it names if this is the replica named, else ignore it. One for a
/// socket this replica no longer holds is published undelivered.
pub(crate) async fn forward_command<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    sockets: &GuestSockets,
    commands: &GuestCommandService<CommandStore, Bus>,
    request: ForwardGuestCommand,
) {
    if request.guest_command_replica != sockets.replica.as_uuid() {
        return;
    }
    let id = request.envelope.id;
    let span = tracing::info_span!(
        "teammates.guest.forward",
        otel.kind = "consumer",
        messaging.system = "redis",
        computer_id = %request.guest_computer_id,
        command_id = %id,
        queued = tracing::field::Empty,
    );
    hosted_runtimes::domain::telemetry::attach(&span, request.envelope.traceparent.as_deref());
    async {
        let queued = sockets.send(
            request.guest_computer_id,
            GuestConnectionId::from_uuid(request.guest_connection),
            request.envelope,
        );
        tracing::Span::current().record("queued", queued);
        if !queued {
            commands
                .undelivered(id)
                .await
                .inspect_err(|error| tracing::warn!(error = ?error, "could not publish an undelivered guest command"))
                .ok();
        }
    }
    .instrument(span)
    .await;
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

/// How long a guest's first `runtime.install` may take: a download, an
/// extraction and a check, inside the 15 minutes a runtime update gets.
const RUNTIME_INSTALL_DEADLINE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// How long `home.rebuild` may take: the image's rebuild unit's own
/// timeout (30 minutes, mostly downloads), and a little more.
const HOME_REBUILD_DEADLINE: std::time::Duration = std::time::Duration::from_secs(31 * 60);

/// The most unknown capability names a connect span records.
const MAX_UNKNOWN_NAMES: usize = 16;
/// The longest unknown capability name a connect span records.
const MAX_UNKNOWN_NAME_CHARS: usize = 64;

/// A hello's unknown capability names for a span: a bounded, comma-separated
/// list.
fn unknown_names(unknown: &[String]) -> String {
    unknown
        .iter()
        .take(MAX_UNKNOWN_NAMES)
        .map(|name| {
            name.chars()
                .take(MAX_UNKNOWN_NAME_CHARS)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Switch the Home Manager configuration of `computer_id`'s teammate again
/// (`home.rebuild`), after its hello said the last switch failed (the boot's
/// rebuild after an image update, often for want of the network). The
/// outcome is the span's; nothing waits for it.
pub(crate) async fn rebuild_home<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    commands: &GuestCommandService<CommandStore, Bus>,
    computer_id: ComputerId,
) -> Option<GuestOutcome> {
    let span = tracing::info_span!(
        "teammates.guest.home_rebuild",
        computer_id = %computer_id,
        outcome = tracing::field::Empty,
    );
    async {
        let envelope = Envelope {
            id: uuid::Uuid::now_v7(),
            traceparent: None,
            deadline_ms: u64::try_from(HOME_REBUILD_DEADLINE.as_millis()).unwrap_or(u64::MAX),
            command: GuestCommand::Home(HomeCommand::Rebuild {}),
        };
        let (progress, _) = mpsc::unbounded_channel();
        match commands.send(computer_id, envelope, progress).await {
            Ok(outcome) => {
                tracing::Span::current().record("outcome", outcome_kind(&outcome));
                Some(outcome)
            }
            Err(error) => {
                tracing::Span::current().record("outcome", "not_sent");
                tracing::warn!(%computer_id, error = ?error, "could not send a guest its Home Manager rebuild");
                None
            }
        }
    }
    .instrument(span)
    .await
}

/// How long `screen.identify` may take: one small file write.
const SCREEN_IDENTIFY_DEADLINE: std::time::Duration = std::time::Duration::from_secs(15);

/// Tell the guest of `computer_id` its harness (`screen.identify`), whose id
/// the agent's take-over links name. A computer with no live harness is told
/// nothing. The outcome is the span's; nothing waits for it.
pub(crate) async fn identify_screen<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    commands: &GuestCommandService<CommandStore, Bus>,
    computer_id: ComputerId,
    harness_of: &HarnessOf,
) -> Option<GuestOutcome> {
    let span = tracing::info_span!(
        "teammates.guest.screen_identify",
        computer_id = %computer_id,
        harness_id = tracing::field::Empty,
        outcome = tracing::field::Empty,
    );
    async {
        let span = tracing::Span::current();
        let harness = match harness_of(computer_id).await {
            Ok(Some(harness)) => harness,
            Ok(None) => {
                span.record("outcome", "no_harness");
                return None;
            }
            Err(error) => {
                span.record("outcome", "harness_unavailable");
                tracing::warn!(%computer_id, error = ?error, "could not read a guest's harness");
                return None;
            }
        };
        span.record("harness_id", tracing::field::display(harness));
        let envelope = Envelope {
            id: uuid::Uuid::now_v7(),
            traceparent: None,
            deadline_ms: u64::try_from(SCREEN_IDENTIFY_DEADLINE.as_millis()).unwrap_or(u64::MAX),
            command: GuestCommand::Screen(ScreenCommand::Identify {
                harness_id: harness.as_uuid(),
            }),
        };
        let (progress, _) = mpsc::unbounded_channel();
        match commands.send(computer_id, envelope, progress).await {
            Ok(outcome) => {
                span.record("outcome", outcome_kind(&outcome));
                Some(outcome)
            }
            Err(error) => {
                span.record("outcome", "not_sent");
                tracing::warn!(%computer_id, error = ?error, "could not tell a guest its harness");
                None
            }
        }
    }
    .instrument(span)
    .await
}

/// How long `agent.deliver` may take: two small file writes.
const AGENT_DELIVER_DEADLINE: std::time::Duration = std::time::Duration::from_secs(60);

/// Make sure the guest of `computer_id` has a runtime: `installed` says
/// whether it has, and while it hasn't, `runtime.install` of the desired
/// runtime is sent (the lock held throughout, so the agent's hand-off waits
/// for it). Whether the guest has a runtime now. One that couldn't install
/// it tries again on the agent's next hand-off.
pub(crate) async fn ensure_runtime<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    commands: &GuestCommandService<CommandStore, Bus>,
    computer_id: ComputerId,
    installed: &tokio::sync::Mutex<bool>,
    desired: Option<&DesiredRuntime>,
) -> bool {
    let mut installed = installed.lock().await;
    if *installed {
        return true;
    }
    let span = tracing::info_span!(
        "teammates.guest.first_runtime",
        computer_id = %computer_id,
        version = tracing::field::Empty,
        release = tracing::field::Empty,
        outcome = tracing::field::Empty,
        refusal = tracing::field::Empty,
        recorded = tracing::field::Empty,
    );
    *installed = install_desired_runtime(commands, computer_id, desired)
        .instrument(span)
        .await;
    *installed
}

async fn install_desired_runtime<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    commands: &GuestCommandService<CommandStore, Bus>,
    computer_id: ComputerId,
    desired: Option<&DesiredRuntime>,
) -> bool {
    let span = tracing::Span::current();
    let Some(desired) = desired else {
        span.record("outcome", "no_fleet");
        return false;
    };
    let DesiredBundle { release, bundle } = match (desired.bundle)().await {
        Ok(Some(desired)) => desired,
        Ok(None) => {
            span.record("outcome", "no_desired_runtime");
            tracing::error!(%computer_id, "a guest has no runtime and this environment sets none to install");
            return false;
        }
        Err(error) => {
            span.record("outcome", "desired_runtime_unavailable");
            tracing::error!(%computer_id, error = ?error, "could not read the desired runtime for a guest with none");
            return false;
        }
    };
    span.record("version", bundle.version.as_str());
    span.record("release", release.to_string());
    let installed = RunningRuntime {
        bundle: BundleIdentity::of(&bundle),
        release: Some(release),
    };

    let envelope = Envelope {
        id: uuid::Uuid::now_v7(),
        traceparent: None,
        deadline_ms: u64::try_from(RUNTIME_INSTALL_DEADLINE.as_millis()).unwrap_or(u64::MAX),
        command: GuestCommand::Runtime(RuntimeCommand::Install { bundle }),
    };
    // Nobody follows an install's steps; the span has the outcome.
    let (progress, _) = mpsc::unbounded_channel();
    match commands.send(computer_id, envelope, progress).await {
        Ok(GuestOutcome::Runtime(RuntimeOutcome::Finished { result, .. })) => {
            let RuntimeUpdateResult { outcome, refusal } = result.into();
            span.record("outcome", outcome.as_ref());
            let refusal = refusal.map(<&str>::from);
            if let Some(refusal) = refusal {
                span.record("refusal", refusal);
            }
            if result == (GuestRuntimeOutcome::Applied {}) {
                // The guest runs it either way; an unrecorded install only
                // costs a release rollout update to the same release.
                match (desired.installed)(computer_id, installed).await {
                    Ok(recorded) => {
                        span.record("recorded", recorded);
                    }
                    Err(error) => {
                        span.record("recorded", false);
                        tracing::warn!(%computer_id, error = ?error, "could not record a guest's first runtime");
                    }
                }
                return true;
            }
            tracing::error!(%computer_id, outcome = outcome.as_ref(), refusal, "a guest could not install its first runtime");
            false
        }
        Ok(other) => {
            span.record("outcome", outcome_kind(&other));
            tracing::warn!(%computer_id, outcome = outcome_kind(&other), "a guest did not install its first runtime");
            false
        }
        Err(error) => {
            span.record("outcome", "not_sent");
            tracing::warn!(%computer_id, error = ?error, "could not send a guest its first runtime");
            false
        }
    }
}

/// Hand `enrollment` to the guest of `computer_id` (`agent.deliver`):
/// whether the guest installed it.
pub(crate) async fn deliver_agent<CommandStore: GuestCommandStore, Bus: GuestCommandBus>(
    commands: &GuestCommandService<CommandStore, Bus>,
    computer_id: ComputerId,
    enrollment: &hosted_runtimes::domain::agent::AgentEnrollment,
) -> bool {
    let envelope = Envelope {
        id: uuid::Uuid::now_v7(),
        traceparent: None,
        deadline_ms: u64::try_from(AGENT_DELIVER_DEADLINE.as_millis()).unwrap_or(u64::MAX),
        command: GuestCommand::Agent(enrollment.deliver_command()),
    };
    let (progress, _) = mpsc::unbounded_channel();
    match commands.send(computer_id, envelope, progress).await {
        Ok(GuestOutcome::Agent(AgentOutcome::Delivered {})) => true,
        Ok(other) => {
            tracing::warn!(%computer_id, outcome = outcome_kind(&other), "a guest did not install its agent's environment");
            false
        }
        Err(error) => {
            tracing::warn!(%computer_id, error = ?error, "could not hand a guest its agent");
            false
        }
    }
}
