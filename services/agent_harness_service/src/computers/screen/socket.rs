//! One viewer's screen socket: control messages, the media path, input and
//! the lease. Binary frames are media; text frames are the JSON control
//! messages below.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, Utf8Bytes, WebSocket};
use computer_screen::domain::models::{
    DriveEnd, DriveId, EndReason, Lease, Mode, ScreenGrant, SessionId, Surface, TakeOver, Transport,
};
use computer_screen::domain::service::ScreenError;
use futures::{SinkExt as _, StreamExt as _};
use hosted_runtimes::domain::ids::ComputerId;
use macro_user_id::user_id::MacroUserIdStr;
use team_agents::domain::activity::{Activity, ActivityChange, ActivityEvent};
use tokio::sync::{Notify, broadcast, mpsc, watch};
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use tracing::field::Empty;

use super::media::{
    DrivingUntil, FromViewer, MediaContext, MediaEnd, MediaError, MediaRun, ScreenMedia, ToViewer,
};
use super::rfb::{InputEvent, RfbInjector};
use super::telemetry::{CloseReason, RelayOutcome, RelayProgress, RelayStage};
use super::tunnel::{
    ComputerPower, GuestPort, GuestTunnel, ScreenWaker, TunnelError, TunnelRole, Woken,
};
use super::{MacrodConnection, ScreenActivity, Screens};

#[cfg(test)]
mod test;

/// How often a viewer's access is checked again, and its socket marked as
/// still open.
pub const REAUTHORIZE_EVERY: Duration = computer_screen::domain::service::SESSION_TOUCH_EVERY;
/// How often driver input renews the lease at most.
const RENEW_EVERY: Duration = Duration::from_secs(15);
/// Frames buffered between media and a slow viewer.
const MEDIA_BUFFER: usize = 32;
/// How long a wake may take before the viewer is told the computer is
/// waking: an awake computer answers well within it.
const WAKING_NOTICE_AFTER: Duration = Duration::from_millis(300);
/// How long the injector's handshake with Xvnc, or one input, may take.
const INJECTOR_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest hand-back note kept, in characters.
const MAX_NOTE_CHARS: usize = 2000;

/// A control message from the viewer.
#[derive(Debug, serde::Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ClientMessage {
    TakeOver,
    HandBack {
        #[serde(default)]
        note: Option<String>,
        /// The drive (`state.leaseId`) this tab hands back: a tab that
        /// missed a newer drive of the same person's never ends it.
        #[serde(default)]
        lease_id: Option<String>,
    },
    Input {
        event: InputEvent,
    },
    /// Whether the viewer's tab is visible: sent on open, on every change,
    /// and repeated while visible.
    Visibility {
        visible: bool,
    },
    Stop,
}

/// What a recoverable `error` message is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// A take-over on a view ticket.
    DriveNotAllowed,
    /// Someone else drives.
    DriverBusy,
    /// Input or hand-back without the lease.
    NotDriver,
    /// The computer runs, but its screen closed.
    SourceUnavailable,
    /// An unparseable control message.
    BadMessage,
    /// The guest didn't take the input.
    InputFailed,
    /// The computer runs, but its screen couldn't be reached.
    TunnelFailed,
    /// Too many screens are open on the computer, or by this person on it.
    TooManySockets,
    /// The agent couldn't be paused on this computer, so this take-over
    /// was refused; a later one may work.
    AgentNotPausable,
    /// Whether this viewer may still drive couldn't be checked, so this
    /// take-over was refused; a later one may work.
    TakeOverUnavailable,
    /// A hand-back named a drive that is no longer the one under way;
    /// nothing was handed back.
    StaleHandBack,
}

/// Who drives, as viewers see it: a name, never their user id (an email).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ShownDriver<'a> {
    name: Option<&'a str>,
    /// Whether it is this viewer, from this tab or another.
    is_you: bool,
}

/// A control message to the viewer.
#[derive(Debug, serde::Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum ServerMessage<'a> {
    State {
        driver: Option<ShownDriver<'a>>,
        /// The drive this lease belongs to: new at each take-over, the same
        /// across renewals and across the driver's tabs. Opaque.
        lease_id: Option<String>,
        /// Whether this socket holds the lease: false while the same user
        /// drives from another tab.
        driving_here: bool,
        agent_held: bool,
        surface: Surface,
        transport: Transport,
        viewers: u32,
        /// The computer was hibernated and is waking; no frames yet.
        waking: bool,
        /// The agent's last status line; re-sent when it changes.
        activity: Option<&'a Activity>,
    },
    Error {
        code: ErrorCode,
        message: &'a str,
    },
    Ended {
        reason: EndReason,
    },
}

/// How many sockets watch each computer in this process.
pub struct Viewers {
    counts: Mutex<HashMap<ComputerId, u32>>,
    changed: broadcast::Sender<ComputerId>,
}

impl Default for Viewers {
    fn default() -> Self {
        Self {
            counts: Mutex::default(),
            changed: broadcast::channel(64).0,
        }
    }
}

impl Viewers {
    fn join(self: &Arc<Self>, computer: ComputerId) -> ViewerGuard {
        if let Ok(mut counts) = self.counts.lock() {
            *counts.entry(computer).or_default() += 1;
        }
        let _ = self.changed.send(computer);
        ViewerGuard {
            viewers: Arc::clone(self),
            computer,
        }
    }

    fn count(&self, computer: ComputerId) -> u32 {
        self.counts
            .lock()
            .ok()
            .and_then(|counts| counts.get(&computer).copied())
            .unwrap_or(0)
    }
}

struct ViewerGuard {
    viewers: Arc<Viewers>,
    computer: ComputerId,
}

impl Drop for ViewerGuard {
    fn drop(&mut self) {
        if let Ok(mut counts) = self.viewers.counts.lock()
            && let Some(count) = counts.get_mut(&self.computer)
        {
            *count = count.saturating_sub(1);
            if *count == 0 {
                counts.remove(&self.computer);
            }
        }
        let _ = self.viewers.changed.send(self.computer);
    }
}

/// Checks the viewer still may watch (or drive) as their ticket allowed.
/// `None` when the lookup failed.
pub type Reauthorize =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<bool>> + Send>> + Send + Sync>;

/// Access checks in a row that may fail to look anything up before the
/// socket ends: a passing outage doesn't drop viewers, a lasting one
/// doesn't leave them unchecked.
const MAX_FAILED_ACCESS_CHECKS: u8 = 3;

/// What a socket runs with.
pub struct SocketDeps {
    pub screens: Arc<Screens>,
    pub activity: Arc<ScreenActivity>,
    pub tunnel: Arc<dyn GuestTunnel>,
    pub waker: Arc<dyn ScreenWaker>,
    pub media: Arc<dyn ScreenMedia>,
    pub macrod_connection: MacrodConnection,
    pub viewers: Arc<Viewers>,
    pub reauthorize: Reauthorize,
    /// How often access is checked again and the socket marked seen:
    /// [`REAUTHORIZE_EVERY`] outside tests.
    pub reauthorize_every: Duration,
    /// When a quiet or hidden viewer's socket ends: [`IDLE`] outside tests.
    pub idle: Idle,
    pub shutdown: CancellationToken,
}

/// How long a socket lives without its viewer saying its tab is visible
/// (`visibility`, repeated by the viewer) or driving, and after the viewer
/// says it was hidden: a forgotten tab stops keeping the computer awake,
/// and a forgotten take-over hands back.
#[derive(Debug, Clone, Copy)]
pub struct Idle {
    pub after: Duration,
    pub hidden_for: Duration,
}

/// [`Idle`] outside tests.
pub const IDLE: Idle = Idle {
    after: Duration::from_secs(10 * 60),
    hidden_for: Duration::from_secs(2 * 60),
};

/// The running media path and its channels.
struct MediaSlot {
    run: MediaRun,
    to_viewer: mpsc::Receiver<ToViewer>,
    from_viewer: mpsc::Sender<FromViewer>,
}

/// Why the loop stopped, and what to tell the viewer first.
#[derive(Debug)]
struct Ending {
    reason: EndReason,
    error: Option<(ErrorCode, String)>,
    close_reason: CloseReason,
}

impl Ending {
    fn plain(reason: EndReason) -> Self {
        Self {
            reason,
            error: None,
            close_reason: reason.into(),
        }
    }
}

/// Start the session trace at redemption, before the WebSocket upgrades.
pub(super) fn session_span(
    grant: &ScreenGrant,
    traceparent: Option<&str>,
    attempt: Option<(uuid::Uuid, std::num::NonZeroU32)>,
) -> tracing::Span {
    let journey = attempt.map(|(id, _)| id.to_string());
    let span = tracing::info_span!(
        "computer.screen.session",
        computer.id = %grant.computer_id,
        harness.id = %grant.harness_id,
        screen.session.id = Empty,
        screen.transport = %grant.transport,
        screen.surface = %grant.surface,
        screen.mode = %grant.mode,
        screen.journey.id = journey.as_deref(),
        screen.connect_generation = attempt.map(|(_, number)| i64::from(number.get())),
        screen.role = "relay",
        screen.relay.stage = Empty,
        screen.relay.close_reason = Empty,
        screen.bytes_written = Empty,
        macrod.connection.epoch = Empty,
        screen.end_reason = Empty,
        screen.bytes_to_viewer = Empty,
        screen.bytes_from_viewer = Empty,
        otel.status_code = Empty,
    );
    // The socket continues the ticket request's trace.
    hosted_runtimes::domain::telemetry::attach(&span, traceparent);
    tracing::info!(parent: &span, "computer.screen.ticket_redeemed");
    span
}

pub(super) fn upgrade_failed(span: tracing::Span) {
    span.record("otel.status_code", "ERROR");
    let progress = RelayProgress::new(span);
    drop(RelayOutcome {
        progress: &progress,
        reason: CloseReason::SocketError,
    });
}

/// Serve one viewer until it stops, the computer goes, access ends or the
/// process shuts down. The lease outlives the socket by its grace.
pub(super) async fn serve(
    socket: WebSocket,
    grant: ScreenGrant,
    deps: SocketDeps,
    span: tracing::Span,
) {
    tracing::Instrument::instrument(serve_in_span(socket, grant, deps, span.clone()), span).await;
}

async fn serve_in_span(
    socket: WebSocket,
    grant: ScreenGrant,
    deps: SocketDeps,
    span: tracing::Span,
) {
    let progress = Arc::new(RelayProgress::new(span.clone()));
    progress.advance(RelayStage::SocketUpgraded);
    let mut outcome = RelayOutcome {
        progress: &progress,
        reason: CloseReason::Aborted,
    };
    let session = match deps.screens.open_session(&grant).await {
        Ok(session) => session,
        Err(ScreenError::TooManySockets) => {
            span.record("screen.end_reason", EndReason::Error.as_ref());
            let (sink, _) = socket.split();
            let (outbox, writer) = Outbox::start(sink, Arc::clone(&progress));
            let _ = send(
                &outbox,
                &ServerMessage::Error {
                    code: ErrorCode::TooManySockets,
                    message: "too many screens are open on this computer",
                },
            )
            .await;
            let _ = send(
                &outbox,
                &ServerMessage::Ended {
                    reason: EndReason::Error,
                },
            )
            .await;
            drop(outbox);
            let _ = writer.await;
            outcome.reason = CloseReason::SessionError;
            return;
        }
        Err(error) => {
            tracing::error!(error = ?error, "could not open the screen audit row");
            span.record("otel.status_code", "ERROR");
            outcome.reason = CloseReason::SessionError;
            return;
        }
    };
    span.record("screen.session.id", tracing::field::display(session));

    let mut connection = Connection {
        grant,
        session,
        deps,
        bytes_to_viewer: 0,
        bytes_from_viewer: 0,
        waking: false,
        shown_activity: None,
        progress: Arc::clone(&progress),
    };
    let (sink, receiver) = socket.split();
    let (outbox, writer) = Outbox::start(sink, Arc::clone(&progress));
    let ending = connection.run(&outbox, receiver).await;
    outcome.reason = ending.close_reason;

    if let Some((code, message)) = &ending.error {
        let _ = send(
            &outbox,
            &ServerMessage::Error {
                code: *code,
                message,
            },
        )
        .await;
    }
    let _ = send(
        &outbox,
        &ServerMessage::Ended {
            reason: ending.reason,
        },
    )
    .await;
    // The writer flushes and closes, or gives up after its timeout.
    drop(outbox);

    span.record("screen.end_reason", ending.reason.as_ref());
    span.record(
        "screen.bytes_to_viewer",
        i64::try_from(connection.bytes_to_viewer).unwrap_or(i64::MAX),
    );
    span.record(
        "screen.bytes_from_viewer",
        i64::try_from(connection.bytes_from_viewer).unwrap_or(i64::MAX),
    );
    if ending.reason == EndReason::Error {
        span.record("otel.status_code", "ERROR");
    }
    connection
        .deps
        .screens
        .close_session(
            session,
            ending.reason,
            connection.bytes_to_viewer,
            connection.bytes_from_viewer,
        )
        .await
        .inspect_err(
            |error| tracing::error!(error = ?error, "could not close the screen audit row"),
        )
        .ok();
    if let Ok(written) = writer.await {
        span.record("screen.bytes_written", written);
    }
}

type Receiver = futures::stream::SplitStream<WebSocket>;

/// Media frames that may wait for a viewer; media waits once this many do.
const QUEUED_MEDIA: usize = 56;
/// Control messages that may wait for a viewer: far more than a burst of
/// lease changes and errors makes, so only a viewer that stopped reading
/// reaches it.
const QUEUED_CONTROL: usize = 256;
/// How long one message may take to reach a viewer before the viewer counts
/// as gone: a link this slow can't show a screen anyway.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// The viewer couldn't take another message: its outbox is full or its
/// writer gave up.
#[derive(Debug)]
struct Stalled;

/// A message on its way to the viewer, and what it counts as.
enum Outgoing {
    Media(Message),
    Control(Message),
}

/// The way to a viewer. Its own task writes the WebSocket, so a viewer that
/// stops reading never stalls the socket's loop (shutdown, access checks,
/// lease changes keep running): media waits while [`QUEUED_MEDIA`] frames
/// do, and a write that takes longer than [`SEND_TIMEOUT`] ends the socket.
/// Media and control share one queue, so they reach the viewer in order,
/// but are counted apart: control never waits behind the media limit.
struct Outbox {
    queue: mpsc::UnboundedSender<Outgoing>,
    media: Arc<std::sync::atomic::AtomicUsize>,
    control: Arc<std::sync::atomic::AtomicUsize>,
    /// Notified each time a media frame left the queue, so media waiting on
    /// a full outbox resumes as soon as the viewer reads again.
    room: Arc<Notify>,
    stalled: CancellationToken,
}

impl Outbox {
    /// Write to `sink` from a task of its own, until the outbox is dropped.
    fn start<Sink>(
        mut sink: Sink,
        progress: Arc<RelayProgress>,
    ) -> (Self, tokio::task::JoinHandle<i64>)
    where
        Sink: futures::Sink<Message> + Unpin + Send + 'static,
    {
        use std::sync::atomic::Ordering;
        let (queue, mut pending) = mpsc::unbounded_channel::<Outgoing>();
        let media = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let control = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let room = Arc::new(Notify::new());
        let stalled = CancellationToken::new();
        let (writer_media, writer_control, writer_room, writer_stalled) = (
            Arc::clone(&media),
            Arc::clone(&control),
            Arc::clone(&room),
            stalled.clone(),
        );
        let writer = tokio::spawn(
            async move {
                let mut written = 0i64;
                while let Some(outgoing) = pending.recv().await {
                    let (message, is_media) = match outgoing {
                        Outgoing::Media(message) => (message, true),
                        Outgoing::Control(message) => (message, false),
                    };
                    let media_bytes = match &message {
                        Message::Binary(bytes) => i64::try_from(bytes.len()).unwrap_or(i64::MAX),
                        _ => 0,
                    };
                    let sent = tokio::time::timeout(SEND_TIMEOUT, sink.send(message)).await;
                    if is_media {
                        writer_media.fetch_sub(1, Ordering::SeqCst);
                        // A stored permit wakes a media branch that starts
                        // waiting only after this.
                        writer_room.notify_one();
                    } else {
                        writer_control.fetch_sub(1, Ordering::SeqCst);
                    }
                    match sent {
                        Ok(Ok(())) => {
                            if is_media && media_bytes > 0 {
                                if written == 0 {
                                    progress.advance(RelayStage::FirstSocketWrite);
                                }
                                written = written.saturating_add(media_bytes);
                            }
                        }
                        Ok(Err(_)) | Err(_) => {
                            writer_stalled.cancel();
                            return written;
                        }
                    }
                }
                let _ = tokio::time::timeout(SEND_TIMEOUT, sink.close()).await;
                written
            }
            .in_current_span(),
        );
        (
            Self {
                queue,
                media,
                control,
                room,
                stalled,
            },
            writer,
        )
    }

    /// Queue a media frame; only after [`Self::has_room_for_media`].
    fn push_media(&self, message: Message) -> Result<(), Stalled> {
        self.media.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.queue
            .send(Outgoing::Media(message))
            .map_err(|_| Stalled)
    }

    /// Queue a control message; [`QUEUED_CONTROL`] waiting means the viewer
    /// is gone.
    fn push_control(&self, message: Message) -> Result<(), Stalled> {
        let queued = self
            .control
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if queued >= QUEUED_CONTROL {
            return Err(Stalled);
        }
        self.queue
            .send(Outgoing::Control(message))
            .map_err(|_| Stalled)
    }

    /// Whether media may queue another frame.
    fn has_room_for_media(&self) -> bool {
        self.media.load(std::sync::atomic::Ordering::SeqCst) < QUEUED_MEDIA
    }
}

async fn send(sender: &Outbox, message: &ServerMessage<'_>) -> Result<(), Stalled> {
    let text = serde_json::to_string(message).unwrap_or_default();
    sender.push_control(Message::Text(Utf8Bytes::from(text)))
}

struct Connection {
    grant: ScreenGrant,
    session: SessionId,
    deps: SocketDeps,
    bytes_to_viewer: u64,
    bytes_from_viewer: u64,
    /// Whether the computer is being woken; said in every `state`.
    waking: bool,
    /// The agent's last status line; said in every `state`.
    shown_activity: Option<Activity>,
    progress: Arc<RelayProgress>,
}

impl Connection {
    fn start_media(
        &self,
        driving: &watch::Receiver<DrivingUntil>,
        activity: &Arc<Notify>,
    ) -> MediaSlot {
        let (to_viewer_sender, to_viewer) = mpsc::channel(MEDIA_BUFFER);
        let (from_viewer, from_viewer_receiver) = mpsc::channel(MEDIA_BUFFER);
        let run = self.deps.media.run(MediaContext {
            computer_id: self.grant.computer_id,
            tunnel: Arc::clone(&self.deps.tunnel),
            to_viewer: to_viewer_sender,
            from_viewer: from_viewer_receiver,
            driving: driving.clone(),
            activity: Arc::clone(activity),
            progress: Arc::clone(&self.progress),
        });
        MediaSlot {
            run,
            to_viewer,
            from_viewer,
        }
    }

    async fn state(
        &self,
        sender: &Outbox,
        lease: Option<&Lease>,
        surface: Surface,
    ) -> Result<(), Stalled> {
        send(
            sender,
            &ServerMessage::State {
                lease_id: lease.map(|lease| lease.drive_id().as_str().to_owned()),
                driver: lease.map(|lease| ShownDriver {
                    name: lease.driver.name.as_deref(),
                    is_you: lease.driver.user_id.as_ref() == self.grant.user_id.as_ref(),
                }),
                driving_here: drives_here(lease, self.session),
                agent_held: lease.is_some_and(|lease| lease.agent_user_id.is_some()),
                surface,
                transport: self.grant.transport,
                viewers: self.deps.viewers.count(self.grant.computer_id),
                waking: self.waking,
                activity: self.shown_activity.as_ref(),
            },
        )
        .await
    }

    /// Wake a hibernated computer before its first frame, telling the viewer
    /// when that takes a moment. A computer still waking after the wait is
    /// tried anyway: its display may be up before its runtime is.
    async fn wake(
        &mut self,
        sender: &Outbox,
        lease: Option<&Lease>,
        surface: Surface,
    ) -> Result<Result<Woken, TunnelError>, Stalled> {
        let waker = Arc::clone(&self.deps.waker);
        let harness = self.grant.harness_id;
        let span = tracing::info_span!(
            "computer.screen.wake",
            harness.id = %harness,
            screen.woken = Empty,
            screen.waited = Empty,
        );
        let mut noticed = false;
        let woken = noticed_after(waker.wake(harness), WAKING_NOTICE_AFTER, async {
            noticed = true;
            self.waking = true;
            let told = self.state(sender, lease, surface).await;
            self.waking = false;
            told
        })
        .instrument(span.clone())
        .await;
        let (woken, told) = woken;
        span.record("screen.waited", noticed);
        if let Ok(woken) = &woken {
            span.record("screen.woken", tracing::field::debug(woken));
        }
        told?;
        if noticed {
            self.state(sender, lease, surface).await?;
        }
        Ok(woken)
    }

    /// When `was` was this socket's lease and `now` isn't, and its drive
    /// ended because the agent couldn't be kept paused, say so, whichever
    /// path noticed first (a renewal, a lease change, the lapse timer), so
    /// the viewer never claims the agent is paused.
    async fn report_drive_end(
        &self,
        sender: &Outbox,
        was: Option<Lease>,
        now: Option<&Lease>,
    ) -> Result<(), Stalled> {
        let Some(was) = was.filter(|was| was.session_id == self.session) else {
            return Ok(());
        };
        if drives_here(now, self.session) {
            return Ok(());
        }
        match self.deps.screens.drive_end(&was).await {
            Ok(Some(DriveEnd::Unpaused)) => {
                Self::error(
                    sender,
                    ErrorCode::AgentNotPausable,
                    "The agent couldn't be kept paused, so it has the computer back.",
                )
                .await
            }
            Ok(_) => Ok(()),
            Err(error) => {
                tracing::warn!(error = ?error, "could not read how a drive ended");
                Ok(())
            }
        }
    }

    /// Read the agent's status line again. A failed read keeps the line
    /// shown rather than ending the socket or blanking it.
    async fn reread_activity(&mut self, agent: &MacroUserIdStr<'_>) {
        match self.deps.activity.current(agent).await {
            Ok(activity) => self.shown_activity = activity,
            Err(error) => {
                tracing::warn!(error = ?error, "could not read the agent's status line");
            }
        }
    }

    /// Show `heard` (a changed line, or a reread for a missed one) and say
    /// so when it differs from what is shown.
    async fn show_activity(
        &mut self,
        heard: Result<ActivityEvent, broadcast::error::RecvError>,
        agent: &MacroUserIdStr<'_>,
        sender: &Outbox,
        lease: Option<&Lease>,
        surface: Surface,
    ) -> Result<(), Stalled> {
        let was = self.shown_activity.clone();
        let traceparent = match heard {
            Ok(ActivityEvent::Changed(ActivityChange {
                user_id,
                activity,
                traceparent,
            })) if user_id.as_ref() == agent.as_ref() => {
                // A late notification never replaces a newer line.
                let older = was.as_ref().is_some_and(|shown| activity.at < shown.at);
                if !older {
                    self.shown_activity = Some(activity);
                }
                traceparent
            }
            Ok(ActivityEvent::Changed(_)) | Err(broadcast::error::RecvError::Closed) => {
                return Ok(());
            }
            // Changes may have been missed: read the line again.
            Ok(ActivityEvent::Resync) | Err(broadcast::error::RecvError::Lagged(_)) => {
                self.reread_activity(agent).await;
                None
            }
        };
        if self.shown_activity == was {
            return Ok(());
        }

        let span = tracing::info_span!(
            "team_agent_activity.show",
            computer.id = %self.grant.computer_id,
            otel.status_code = tracing::field::Empty,
        );
        // A changed line continues the trace of the report that wrote it,
        // through its relay; a reread stays in the socket's.
        hosted_runtimes::domain::telemetry::attach(&span, traceparent.as_deref());
        let shown = self
            .state(sender, lease, surface)
            .instrument(span.clone())
            .await;
        if shown.is_err() {
            span.record("otel.status_code", "ERROR");
        }
        shown
    }

    async fn error(sender: &Outbox, code: ErrorCode, message: &str) -> Result<(), Stalled> {
        send(sender, &ServerMessage::Error { code, message }).await
    }

    async fn run(&mut self, sender: &Outbox, mut receiver: Receiver) -> Ending {
        let computer = self.grant.computer_id;
        let _viewer = self.deps.viewers.join(computer);
        let mut lease_changes = self.deps.screens.changes();
        let mut viewer_changes = self.deps.viewers.changed.subscribe();
        // Only a computer that runs an agent has a line. Subscribed before
        // the first read, so no change falls in between.
        let agent = self.grant.agent_user_id.clone();
        let mut activity_changes = agent.as_ref().map(|_| self.deps.activity.changes());
        if let Some(agent) = &agent {
            self.reread_activity(agent).await;
        }

        let mut lease = match self.deps.screens.lease(computer).await {
            Ok(lease) => lease,
            Err(error) => return internal(&error),
        };
        let (driving_sender, driving) = watch::channel(DrivingUntil::default());
        // The viewer's tab counts as visible on open.
        let mut visible_at = tokio::time::Instant::now();
        let mut hidden_at: Option<tokio::time::Instant> = None;
        let activity = Arc::new(Notify::new());
        let surface = self.grant.surface;
        let mut injector: Option<RfbInjector> = None;
        let mut last_renew = tokio::time::Instant::now();
        let mut failed_checks: u8 = 0;
        let mut failed_touches: u8 = 0;
        // Raw RFB from the viewer that media had no room for yet: it waits
        // here, in order, while the loop keeps running media (which frees
        // the room), and reading the viewer stops until it went in.
        let mut waiting_input: Option<(axum::body::Bytes, tokio::time::Instant)> = None;
        let mut reauthorize = tokio::time::interval_at(
            tokio::time::Instant::now() + self.deps.reauthorize_every,
            self.deps.reauthorize_every,
        );

        // The state, with its surface, goes out before the first frame.
        if self.state(sender, lease.as_ref(), surface).await.is_err() {
            return Ending::plain(EndReason::Stopped);
        }
        self.progress.advance(RelayStage::Wake);
        match self.wake(sender, lease.as_ref(), surface).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                tracing::warn!(error = %error, "could not wake the computer for its screen");
                return Ending::plain(EndReason::ComputerOff);
            }
            Err(_) => return Ending::plain(EndReason::Stopped),
        }
        if let Some(epoch) = (self.deps.macrod_connection)(self.grant.harness_id) {
            tracing::Span::current()
                .record("macrod.connection.epoch", tracing::field::display(epoch));
        }
        let mut media = self.start_media(&driving, &activity);

        loop {
            let lapse = lease.as_ref().map(lapses_at);
            let _ = driving_sender.send(DrivingUntil(
                lapse.filter(|_| drives_here(lease.as_ref(), self.session)),
            ));
            let idle = self.deps.idle;
            let idle_at = hidden_at.map_or(visible_at + idle.after, |hidden| {
                (hidden + idle.hidden_for).min(visible_at + idle.after)
            });
            let input_due = waiting_input.as_ref().map(|(_, due)| *due);
            let MediaSlot {
                run,
                to_viewer,
                from_viewer,
            } = &mut media;

            tokio::select! {
                () = self.deps.shutdown.cancelled() => return Ending::plain(EndReason::Shutdown),

                () = tokio::time::sleep_until(idle_at) => {
                    // A forgotten take-over gives the agent back.
                    if let Some(idle_lease) = lease.as_ref().filter(|lease| {
                        may_hand_back(Some(lease), &self.grant.user_id) && drives_here(Some(lease), self.session)
                    }) && let Err(error) = self
                        .deps
                        .screens
                        .hand_back(computer, self.grant.user_id.clone(), None, Some(idle_lease.drive_id()))
                        .await
                    {
                        tracing::warn!(error = ?error, "could not release an idle driver's lease");
                    }
                    return Ending::plain(EndReason::Idle);
                }

                // The viewer stopped reading, or its connection broke.
                () = sender.stalled.cancelled() => return Ending {
                    close_reason: CloseReason::SocketError,
                    ..Ending::plain(EndReason::Stopped)
                },

                ended = run => {
                    let close_reason = CloseReason::from(&ended);
                    let ending = match media_ending(ended) {
                        Ok(ending) => ending,
                        Err(stopped) => {
                            let power = self.deps.waker.power(computer).await;
                            stopped_short_ending(stopped, power)
                        }
                    };
                    return Ending { close_reason, ..ending };
                }

                // The viewer read media again: the branch below runs again.
                () = sender.room.notified(), if !sender.has_room_for_media() => {}

                out = to_viewer.recv(), if sender.has_room_for_media() => {
                    let message = match out {
                        Some(ToViewer::Binary(bytes)) => {
                            self.bytes_to_viewer += bytes.len() as u64;
                            Message::Binary(bytes)
                        }
                        None => continue,
                    };
                    if sender.push_media(message).is_err() {
                        return Ending::plain(EndReason::Stopped);
                    }
                }

                room = from_viewer.reserve(), if waiting_input.is_some() => {
                    if let (Ok(room), Some((bytes, _))) = (room, waiting_input.take()) {
                        room.send(FromViewer::Binary(bytes));
                    }
                    // A media path that ended is reported by its own branch.
                }

                // A guest that stopped reading the viewer's bytes must not
                // keep the socket.
                () = sleep_until_some(input_due) => {
                    return Ending {
                        reason: EndReason::Error,
                        error: Some((ErrorCode::TunnelFailed, "the computer's screen stopped taking input".to_owned())),
                        close_reason: CloseReason::Timeout,
                    };
                }

                incoming = receiver.next(), if waiting_input.is_none() => {
                    let text = match incoming {
                        None | Some(Ok(Message::Close(_))) => return Ending::plain(EndReason::Stopped),
                        Some(Err(_)) => return Ending {
                            close_reason: CloseReason::SocketError,
                            ..Ending::plain(EndReason::Stopped)
                        },
                        Some(Ok(Message::Binary(bytes))) => {
                            self.bytes_from_viewer += bytes.len() as u64;
                            if let Err(mpsc::error::TrySendError::Full(FromViewer::Binary(bytes))) =
                                from_viewer.try_send(FromViewer::Binary(bytes))
                            {
                                waiting_input = Some((bytes, tokio::time::Instant::now() + SEND_TIMEOUT));
                            }
                            continue;
                        }
                        Some(Ok(Message::Text(text))) => text,
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    };
                    self.bytes_from_viewer += text.len() as u64;
                    let Ok(message) = serde_json::from_str::<ClientMessage>(&text) else {
                        if Self::error(sender, ErrorCode::BadMessage, "unreadable control message").await.is_err() {
                            return Ending::plain(EndReason::Stopped);
                        }
                        continue;
                    };
                    // Taking over is when a demoted admin must not slip
                    // through before the next periodic recheck; a check that
                    // couldn't be made refuses the take-over, not the socket.
                    let message = if matches!(message, ClientMessage::TakeOver) {
                        match (self.deps.reauthorize)().await {
                            Some(true) => Some(message),
                            Some(false) => return Ending::plain(EndReason::AccessRevoked),
                            None => {
                                if Self::error(sender, ErrorCode::TakeOverUnavailable, "Couldn't check that you may take over; try again.").await.is_err() {
                                    return Ending::plain(EndReason::Stopped);
                                }
                                None
                            }
                        }
                    } else {
                        Some(message)
                    };
                    let Some(message) = message else {
                        continue;
                    };
                    let driving_now = driving.borrow().now();
                    let sent = match message {
                        ClientMessage::Stop => return Ending::plain(EndReason::Stopped),
                        ClientMessage::Visibility { visible } => {
                            if visible {
                                visible_at = tokio::time::Instant::now();
                                hidden_at = None;
                            } else {
                                hidden_at.get_or_insert_with(tokio::time::Instant::now);
                            }
                            Ok(())
                        }
                        ClientMessage::TakeOver => match self.deps.screens.take_over(&self.grant, self.session).await {
                            Ok(TakeOver::Taken(taken)) => {
                                last_renew = tokio::time::Instant::now();
                                visible_at = last_renew;
                                let _ = driving_sender.send(DrivingUntil(Some(lapses_at(&taken))));
                                lease = Some(taken);
                                self.state(sender, lease.as_ref(), surface).await
                            }
                            Ok(TakeOver::Busy(_)) => Self::error(sender, ErrorCode::DriverBusy, "someone else is driving").await,
                            Err(ScreenError::DriveNotAllowed) => Self::error(sender, ErrorCode::DriveNotAllowed, "you may only watch this computer").await,
                            Err(ScreenError::AgentNotPausable) => Self::error(
                                sender,
                                ErrorCode::AgentNotPausable,
                                "Couldn't pause the agent on this computer, so it can't be taken over right now.",
                            ).await,
                            Err(error) => return internal(&error),
                        },
                        ClientMessage::HandBack { note, lease_id } => {
                            // Any of the driver's sockets hands back, also
                            // after the lease moved to another of their tabs;
                            // with a lease id, only that drive.
                            if !may_hand_back(lease.as_ref(), &self.grant.user_id) {
                                Self::error(sender, ErrorCode::NotDriver, "you are not driving").await
                            } else {
                                let note = note.map(|note| note.chars().take(MAX_NOTE_CHARS).collect());
                                let named = lease_id.is_some();
                                let handed_back = match lease_id.as_deref().map(DriveId::parse) {
                                    // A malformed id names no drive: nothing ends.
                                    Some(None) => Ok(None),
                                    drive => self.deps.screens.hand_back(computer, self.grant.user_id.clone(), note, drive.flatten()).await,
                                };
                                match handed_back {
                                    Ok(None) if named => {
                                        lease = match self.deps.screens.lease(computer).await {
                                            Ok(lease) => lease,
                                            Err(error) => return internal(&error),
                                        };
                                        match Self::error(sender, ErrorCode::StaleHandBack, "That drive already ended; nothing was handed back.").await {
                                            Ok(()) => self.state(sender, lease.as_ref(), surface).await,
                                            Err(stalled) => Err(stalled),
                                        }
                                    }
                                    Ok(_) => {
                                        lease = None;
                                        injector = None;
                                        let _ = driving_sender.send(DrivingUntil::default());
                                        self.state(sender, None, surface).await
                                    }
                                    Err(error) => return internal(&error),
                                }
                            }
                        }
                        ClientMessage::Input { event } => {
                            if self.grant.mode != Mode::Drive || !driving_now {
                                // Dropped; said once per message so the viewer can show why.
                                Self::error(sender, ErrorCode::NotDriver, "input is dropped while you are not driving").await
                            } else {
                                visible_at = tokio::time::Instant::now();
                                let typing = Typing {
                                    tunnel: &self.deps.tunnel,
                                    screens: &self.deps.screens,
                                    computer,
                                    session: self.session,
                                };
                                match inject(&typing, &mut injector, &event, lease.as_ref(), &driving).await {
                                    Ok(()) => {
                                        activity.notify_one();
                                        Ok(())
                                    }
                                    Err(Injection::NotDriving) => {
                                        // The drive may have ended unseen
                                        // while the injector connected: say
                                        // how, as the other paths do.
                                        let was = lease.take();
                                        lease = match self.deps.screens.lease(computer).await {
                                            Ok(lease) => lease,
                                            Err(error) => return internal(&error),
                                        };
                                        if self.state(sender, lease.as_ref(), surface).await.is_err()
                                            || self.report_drive_end(sender, was, lease.as_ref()).await.is_err()
                                        {
                                            return Ending::plain(EndReason::Stopped);
                                        }
                                        Self::error(sender, ErrorCode::NotDriver, "input is dropped while you are not driving").await
                                    }
                                    Err(Injection::Failed(error)) => {
                                        injector = None;
                                        // The fleet's words stay in the log.
                                        tracing::warn!(error = %error, "could not type a driver's input");
                                        Self::error(sender, ErrorCode::InputFailed, "the computer didn't take the input").await
                                    }
                                }
                            }
                        }
                    };
                    if sent.is_err() {
                        return Ending::plain(EndReason::Stopped);
                    }
                }

                () = activity.notified() => {
                    // Raw input reached the guest: its tab is in use.
                    visible_at = tokio::time::Instant::now();
                    if driving.borrow().now() && last_renew.elapsed() >= RENEW_EVERY {
                        last_renew = tokio::time::Instant::now();
                        match self.deps.screens.renew(computer, self.session).await {
                            Ok(renewed) => {
                                if renewed.is_none() {
                                    // Read again: a lapsed lease is released
                                    // (and its drive ended) by the read.
                                    let was = lease.take();
                                    lease = match self.deps.screens.lease(computer).await {
                                        Ok(lease) => lease,
                                        Err(error) => return internal(&error),
                                    };
                                    if self.state(sender, lease.as_ref(), surface).await.is_err()
                                        || self.report_drive_end(sender, was, lease.as_ref()).await.is_err()
                                    {
                                        return Ending::plain(EndReason::Stopped);
                                    }
                                } else {
                                    lease = renewed;
                                }
                            }
                            Err(error) => return internal(&error),
                        }
                    }
                }

                changed = lease_changes.recv() => {
                    let relevant = match changed {
                        Ok(changed) => changed == computer,
                        Err(broadcast::error::RecvError::Lagged(_)) => true,
                        Err(broadcast::error::RecvError::Closed) => false,
                    };
                    if relevant {
                        let was = lease.take();
                        lease = match self.deps.screens.lease(computer).await {
                            Ok(lease) => lease,
                            Err(error) => return internal(&error),
                        };
                        if self.state(sender, lease.as_ref(), surface).await.is_err()
                            || self.report_drive_end(sender, was, lease.as_ref()).await.is_err()
                        {
                            return Ending::plain(EndReason::Stopped);
                        }
                    }
                }

                heard = next_activity(&mut activity_changes) => {
                    if matches!(heard, Err(broadcast::error::RecvError::Closed)) {
                        // Nothing more will come: stop listening.
                        activity_changes = None;
                    }
                    if let Some(agent) = &agent
                        && self.show_activity(heard, agent, sender, lease.as_ref(), surface).await.is_err()
                    {
                        return Ending::plain(EndReason::Stopped);
                    }
                }

                changed = viewer_changes.recv() => {
                    if matches!(changed, Ok(changed) if changed == computer)
                        && self.state(sender, lease.as_ref(), surface).await.is_err()
                    {
                        return Ending::plain(EndReason::Stopped);
                    }
                }

                () = sleep_until_some(lapse) => {
                    let was = lease.take();
                    lease = match self.deps.screens.lease(computer).await {
                        Ok(lease) => lease,
                        Err(error) => return internal(&error),
                    };
                    if self.state(sender, lease.as_ref(), surface).await.is_err()
                        || self.report_drive_end(sender, was, lease.as_ref()).await.is_err()
                    {
                        return Ending::plain(EndReason::Stopped);
                    }
                }

                _ = reauthorize.tick() => {
                    let allowed = match (self.deps.reauthorize)().await {
                        Some(allowed) => {
                            failed_checks = 0;
                            allowed
                        }
                        None => {
                            failed_checks += 1;
                            failed_checks < MAX_FAILED_ACCESS_CHECKS
                        }
                    };
                    if !allowed {
                        // A driver who lost access stops holding the agent now,
                        // not when the lease lapses.
                        if lease.as_ref().is_some_and(|lease| may_hand_back(Some(lease), &self.grant.user_id))
                            && let Err(error) = self.deps.screens.hand_back(computer, self.grant.user_id.clone(), None, None).await
                        {
                            tracing::warn!(error = ?error, "could not release a revoked driver's lease");
                        }
                        return Ending::plain(EndReason::AccessRevoked);
                    }
                    // Still here: keeps the computer from hibernating. A row
                    // another socket ended as lost no longer does, and a
                    // socket that can't say it's here soon stops counting:
                    // either way it ends, rather than stream to a computer
                    // that may hibernate under it.
                    match self.deps.screens.touch_session(self.session).await {
                        Ok(true) => failed_touches = 0,
                        Ok(false) => {
                            tracing::warn!("the screen socket's row was ended as lost while it was open");
                            return Ending::plain(EndReason::Error);
                        }
                        Err(error) => {
                            tracing::warn!(error = ?error, "could not mark the screen socket as open");
                            failed_touches += 1;
                            if failed_touches >= MAX_FAILED_ACCESS_CHECKS {
                                return Ending::plain(EndReason::Error);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Why typed input didn't reach the guest.
#[derive(Debug)]
enum Injection {
    /// The drive ended before the input could go in.
    NotDriving,
    /// The injector failed; the next input connects a new one.
    Failed(String),
}

/// Where a socket's typed input goes, and what it is checked against.
struct Typing<'a> {
    tunnel: &'a Arc<dyn GuestTunnel>,
    screens: &'a Screens,
    computer: ComputerId,
    session: SessionId,
}

/// Type `event` into the guest for `lease`'s drive, connecting the
/// injector on first use. The socket's loop sees no lease change while a
/// connect runs, so the connect is bounded by the lease's end and is
/// followed by one read of the lease itself: input goes in only while that
/// is still this socket's drive. Later inputs on the same injector follow
/// the loop's lease, which it keeps current between messages; each send is
/// bounded by the lease's end.
async fn inject(
    typing: &Typing<'_>,
    injector: &mut Option<RfbInjector>,
    event: &InputEvent,
    lease: Option<&Lease>,
    driving: &watch::Receiver<DrivingUntil>,
) -> Result<(), Injection> {
    let Some(lease) = lease.filter(|lease| lease.session_id == typing.session) else {
        return Err(Injection::NotDriving);
    };
    let DrivingUntil(Some(until)) = *driving.borrow() else {
        return Err(Injection::NotDriving);
    };
    if injector.is_none() {
        let connected = tokio::time::timeout_at(
            until,
            connect_injector(Arc::clone(typing.tunnel), typing.computer),
        )
        .await
        .map_err(|_| Injection::NotDriving)?
        .map_err(Injection::Failed)?;
        *injector = Some(connected);
        let current = typing.screens.lease(typing.computer).await.inspect_err(
            |error| tracing::warn!(error = ?error, "could not check the drive before typed input"),
        );
        let still_driving = current.is_ok_and(|current| {
            current.is_some_and(|current| {
                current.session_id == typing.session
                    && current.drive_id() == lease.drive_id()
                    && current.is_live(chrono::Utc::now())
            })
        });
        if !still_driving {
            return Err(Injection::NotDriving);
        }
    }
    if tokio::time::Instant::now() >= until {
        return Err(Injection::NotDriving);
    }
    let Some(connected) = injector.as_mut() else {
        return Err(Injection::Failed(
            "the computer's display is not connected".to_owned(),
        ));
    };
    let bound = until.min(tokio::time::Instant::now() + INJECTOR_HANDSHAKE_TIMEOUT);
    match tokio::time::timeout_at(bound, connected.send(event)).await {
        Ok(sent) => sent.map_err(|error| Injection::Failed(error.to_string())),
        // Part of it may have gone: this injector's stream can't be trusted.
        Err(_) => Err(Injection::Failed(
            "the computer's display did not take the input in time".to_owned(),
        )),
    }
}

/// The injector's own RFB connection to `computer`'s Xvnc. The tunnel
/// opens in a task of its own, bounded by the tunnel's own ready timeout:
/// a caller that stops waiting (the lease ended) never cancels it halfway,
/// before its guest program has the reaper that ends it, so a late tunnel
/// is closed and reaped like any other. An Xvnc that accepts but never
/// speaks must not stall the socket's loop: the handshake gets
/// [`INJECTOR_HANDSHAKE_TIMEOUT`].
pub(super) async fn connect_injector(
    tunnel: Arc<dyn GuestTunnel>,
    computer: ComputerId,
) -> Result<RfbInjector, String> {
    let opening = tokio::spawn(
        async move {
            tunnel
                .open(computer, GuestPort::Rfb, TunnelRole::Input)
                .await
        }
        .in_current_span(),
    );
    let stream = opening
        .await
        .map_err(|_| "the computer's display did not open".to_owned())?
        .map_err(|error| error.to_string())?;
    tokio::time::timeout(INJECTOR_HANDSHAKE_TIMEOUT, RfbInjector::connect(stream))
        .await
        .map_err(|_| "the computer's display did not answer".to_owned())?
        .map_err(|error| error.to_string())
}

/// When `lease` lapses, on this process's clock.
fn lapses_at(lease: &Lease) -> tokio::time::Instant {
    let left = (lease.expires_at - chrono::Utc::now())
        .to_std()
        .unwrap_or(Duration::ZERO);
    tokio::time::Instant::now() + left
}

/// The next activity event, or never when the socket doesn't listen.
async fn next_activity(
    changes: &mut Option<broadcast::Receiver<ActivityEvent>>,
) -> Result<ActivityEvent, broadcast::error::RecvError> {
    match changes {
        Some(changes) => changes.recv().await,
        None => std::future::pending().await,
    }
}

async fn sleep_until_some(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Whether `session` holds `lease`.
fn drives_here(lease: Option<&Lease>, session: SessionId) -> bool {
    lease.is_some_and(|lease| lease.session_id == session)
}

/// Whether `user` drives, from this socket or another.
fn may_hand_back(lease: Option<&Lease>, user: &MacroUserIdStr<'_>) -> bool {
    lease.is_some_and(|lease| lease.driver.user_id.as_ref() == user.as_ref())
}

/// Run `work`; if it takes longer than `after`, run `notice` first, once.
/// Returns what `work` gave and `notice`'s result (`Ok` when it didn't run).
async fn noticed_after<Output, NoticeError>(
    work: impl Future<Output = Output>,
    after: Duration,
    notice: impl Future<Output = Result<(), NoticeError>>,
) -> (Output, Result<(), NoticeError>) {
    tokio::pin!(work);
    match tokio::time::timeout(after, &mut work).await {
        Ok(output) => (output, Ok(())),
        Err(_) => {
            let told = notice.await;
            (work.await, told)
        }
    }
}

fn internal(error: &ScreenError) -> Ending {
    tracing::error!(error = ?error, "screen session failed");
    Ending::plain(EndReason::Error)
}

/// A media path that stopped short of the viewer leaving: what the fleet
/// says about the computer decides how it is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StoppedShort {
    /// The guest port closed cleanly.
    GuestClosed,
    /// The tunnel didn't start, failed, or broke.
    TunnelFailed,
}

/// How the socket ends when its media path does, or what to ask the fleet
/// first.
fn media_ending(ended: Result<MediaEnd, MediaError>) -> Result<Ending, StoppedShort> {
    match ended {
        Ok(MediaEnd::ViewerClosed) => Ok(Ending::plain(EndReason::Stopped)),
        Ok(MediaEnd::GuestClosed) => Err(StoppedShort::GuestClosed),
        // The fleet itself says the computer is gone.
        Err(MediaError::Tunnel(TunnelError::ComputerOff)) => {
            Ok(Ending::plain(EndReason::ComputerOff))
        }
        Err(MediaError::Tunnel(
            TunnelError::Unreachable(_) | TunnelError::MissingMarker | TunnelError::Timeout,
        ))
        | Err(MediaError::Io(_)) => Err(StoppedShort::TunnelFailed),
        Err(MediaError::Gate(error)) => Ok(Ending {
            reason: EndReason::Error,
            error: Some((ErrorCode::BadMessage, error.to_string())),
            close_reason: CloseReason::ParserError,
        }),
    }
}

/// How a media path that stopped short ends, given whether the computer
/// runs: a computer that doesn't is off; on one that does, the screen's
/// own failure is named. An unknown power is taken as running, so the
/// viewer sees the failure rather than a computer that may not be off.
fn stopped_short_ending(
    stopped: StoppedShort,
    power: Result<ComputerPower, TunnelError>,
) -> Ending {
    match power {
        Ok(ComputerPower::NotRunning) => return Ending::plain(EndReason::ComputerOff),
        Ok(ComputerPower::Running) => {}
        Err(error) => {
            tracing::warn!(error = %error, "could not tell whether the computer runs");
        }
    }
    match stopped {
        StoppedShort::GuestClosed => Ending {
            reason: EndReason::Error,
            error: Some((
                ErrorCode::SourceUnavailable,
                "the computer's screen closed".to_owned(),
            )),
            close_reason: CloseReason::Eof,
        },
        StoppedShort::TunnelFailed => Ending {
            reason: EndReason::Error,
            error: Some((
                ErrorCode::TunnelFailed,
                "could not reach the computer's screen".to_owned(),
            )),
            close_reason: CloseReason::ExitUnknown,
        },
    }
}
