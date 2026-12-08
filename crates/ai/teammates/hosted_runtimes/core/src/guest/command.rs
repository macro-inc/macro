//! Commands to a teammate guest daemon and their one outcome
//! (`docs/design/teammates-control-plane.md`, "The teammate guest daemon").
//!
//! [`GuestCommandService::send`] records the command by its envelope id
//! (never its body, which can carry credentials or a presigned URL), routes
//! the envelope to the replica holding the guest's socket, and waits for the
//! outcome whichever replica receives it. The replica holding the socket
//! records each progress and outcome frame ([`GuestCommandService::progressed`],
//! [`GuestCommandService::finished`]) and publishes it for the waiter. The
//! caller retries with the same id, rebuilding the body; the guest runs an id
//! once.

use std::time::Duration;

use chrono::{DateTime, Utc};
use futures::StreamExt as _;
use futures::stream::BoxStream;
use teammate_guest_protocol::browser::BrowserOutcome;
use teammate_guest_protocol::command::{
    AgentOutcome, Capability, ClipboardOutcome, GuestOutcome, HomeOutcome, RuntimeOutcome,
    ScreenOutcome,
};
use teammate_guest_protocol::frame::{Envelope, Progress};
use teammate_guest_protocol::runtime::{GuestRuntimeOutcome, RuntimeRefusal};
use tokio::sync::mpsc::UnboundedSender;
use tracing::Instrument as _;
use uuid::Uuid;

use crate::guest::{GuestConnectionId, HarnessReplica};
use crate::ids::ComputerId;

#[cfg(test)]
mod test;

/// A command as it is recorded: who it is for and what kind, never its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentCommand {
    /// The envelope id.
    pub id: Uuid,
    /// The computer whose guest runs it.
    pub computer_id: ComputerId,
    /// What it is.
    pub capability: Capability,
    /// How long the harness waits for its outcome.
    pub deadline: Duration,
    /// The span it was sent from, which the frames answering it join.
    pub traceparent: Option<String>,
}

/// How a recorded command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordedOutcome {
    /// The guest's outcome.
    Guest(GuestOutcome),
    /// The guest sent none by the deadline and [`EXPIRY_GRACE`] after it,
    /// so the harness ended it. One the guest sends later is not kept.
    Expired,
}

/// What recording a sent command found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    /// Recorded, or a retry of one still without an outcome.
    Pending,
    /// A retry of one whose outcome is recorded.
    Finished(RecordedOutcome),
    /// The id was sent to another computer or as another command.
    Mismatch,
}

/// A guest's socket as presence records it, while its lease is live.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestPresence {
    /// The replica holding it.
    pub replica: HarnessReplica,
    /// The socket.
    pub connection: GuestConnectionId,
    /// What its hello said it serves.
    pub capabilities: Vec<Capability>,
}

/// A progress or outcome frame recorded against a known command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedFrame {
    /// Whether this was the command's first outcome (always true for progress).
    pub first: bool,
    /// The span the command was last sent from.
    pub traceparent: Option<String>,
}

/// The sent commands and the presence they are routed by.
pub trait GuestCommandStore: Send + Sync + 'static {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The computer's socket, if one is live.
    fn presence(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Option<GuestPresence>, Self::Err>> + Send;

    /// Record `command`, or renew a retry of it.
    fn record_sent(
        &self,
        command: &SentCommand,
    ) -> impl Future<Output = Result<Sent, Self::Err>> + Send;

    /// `id`'s recorded outcome.
    fn outcome(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<RecordedOutcome>, Self::Err>> + Send;

    /// Note progress on `computer_id`'s command `id`; `None` for no such command.
    fn record_progress(
        &self,
        computer_id: ComputerId,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<RecordedFrame>, Self::Err>> + Send;

    /// Record `outcome` for `computer_id`'s command `id` unless one is
    /// recorded already; `None` for no such command.
    fn record_outcome(
        &self,
        computer_id: ComputerId,
        id: Uuid,
        outcome: &GuestOutcome,
    ) -> impl Future<Output = Result<Option<RecordedFrame>, Self::Err>> + Send;

    /// Note that `id`'s outcome was acked to the guest.
    fn record_ack(
        &self,
        computer_id: ComputerId,
        id: Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Whether any of `computer_id`'s commands of `capabilities` lacks an outcome.
    fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// How long a finished command's row is kept, unless it is its computer's
/// newest of its capability.
pub const RETENTION: chrono::Duration = chrono::Duration::days(7);
/// How long past its deadline a command without an outcome is still let
/// have one, before it is [`RecordedOutcome::Expired`]: every waiter has
/// given up by its deadline, and this leaves a slow guest's late outcome
/// (sent, or replayed after a reconnect) room to land first.
pub const EXPIRY_GRACE: chrono::Duration = chrono::Duration::minutes(5);
/// Rows one retention batch expires or deletes, in its own short transaction.
const RETENTION_BATCH: u32 = 1000;

/// Ends commands that will get no outcome, and deletes the rows of
/// commands past their retention.
pub trait GuestCommandRetention: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Record [`RecordedOutcome::Expired`] on up to `limit` commands still
    /// without an outcome whose deadline (counted from when they were last
    /// sent) passed before `deadline_before`; returns how many. Concurrent
    /// calls each skip the rows another is expiring.
    fn expire_overdue(
        &self,
        deadline_before: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;

    /// Delete up to `limit` commands whose outcome was recorded before
    /// `before`, never a computer's newest command of a capability nor one
    /// still without an outcome; returns how many. Concurrent calls each
    /// skip the rows another is deleting.
    fn delete_finished(
        &self,
        before: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<u64, Self::Err>> + Send;
}

/// What one retention round did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pruned {
    /// Commands ended as [`RecordedOutcome::Expired`].
    pub expired: u64,
    /// Rows deleted.
    pub deleted: u64,
}

/// Expire every command past its deadline and [`EXPIRY_GRACE`] at `now`,
/// then delete every command past [`RETENTION`], each a batch at a time
/// until a batch comes back short, so no transaction holds its locks for
/// long. An expired command is kept for [`RETENTION`] like any other.
#[tracing::instrument(
    name = "teammates.guest.command_retention",
    skip_all,
    fields(expired = tracing::field::Empty, deleted = tracing::field::Empty),
    err
)]
pub async fn prune<Store: GuestCommandRetention>(
    store: &Store,
    now: DateTime<Utc>,
) -> Result<Pruned, Store::Err> {
    let span = tracing::Span::current();

    let deadline_before = now - EXPIRY_GRACE;
    let mut expired = 0;
    loop {
        let batch = store
            .expire_overdue(deadline_before, RETENTION_BATCH)
            .await?;
        expired += batch;
        if batch < u64::from(RETENTION_BATCH) {
            break;
        }
    }
    span.record("expired", expired);

    let before = now - RETENTION;
    let mut deleted = 0;
    loop {
        let batch = store.delete_finished(before, RETENTION_BATCH).await?;
        deleted += batch;
        if batch < u64::from(RETENTION_BATCH) {
            break;
        }
    }
    span.record("deleted", deleted);

    Ok(Pruned { expired, deleted })
}

/// What a waiter hears about a command.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "event",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CommandEvent {
    /// The guest reported progress.
    Progress {
        /// The step.
        progress: Progress,
    },
    /// The guest's outcome, recorded.
    Outcome {
        /// The outcome.
        outcome: GuestOutcome,
    },
    /// The replica the command was routed to no longer holds that socket,
    /// or could not send on it: the guest never got it.
    Undelivered {},
}

/// Carries commands to the replica holding a guest's socket, and what
/// becomes of them to whoever waits.
pub trait GuestCommandBus: Send + Sync + 'static {
    /// Transport failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Hand `envelope` to `presence`'s replica, to send on that socket.
    fn forward(
        &self,
        computer_id: ComputerId,
        presence: &GuestPresence,
        envelope: Envelope,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The events of command `id`, from once this resolves; the stream ends
    /// when the subscription is lost.
    fn subscribe(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<BoxStream<'static, CommandEvent>, Self::Err>> + Send;

    /// Tell `id`'s waiters about `event`.
    fn publish(
        &self,
        id: Uuid,
        event: &CommandEvent,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}

/// A command that ended without an outcome.
#[derive(Debug, thiserror::Error)]
pub enum GuestCommandError {
    /// The guest's hello didn't list this command: nothing was sent.
    #[error("the guest does not serve {0:?}")]
    Unsupported(Capability),
    /// The computer has no live socket, or the one it was routed to went
    /// away before it was sent: the guest never got it.
    #[error("the guest is not connected")]
    NotConnected,
    /// No outcome within the deadline; the guest may still report one.
    #[error("the guest sent no outcome in time")]
    TimedOut,
    /// A retry of a command the harness ended as
    /// [`RecordedOutcome::Expired`]: no outcome will ever be recorded, and
    /// its id can't be sent again.
    #[error("the command expired without an outcome")]
    Expired,
    /// The id was used for another computer or another command.
    #[error("the command id was used for another command")]
    IdReused,
    /// The store or the bus failed; the outcome is unknown.
    #[error("guest command failed")]
    Internal(rootcause::Report),
}

impl GuestCommandError {
    fn kind(&self) -> &'static str {
        match self {
            Self::Unsupported(_) => "unsupported",
            Self::NotConnected => "not_connected",
            Self::TimedOut => "timed_out",
            Self::Expired => "expired",
            Self::IdReused => "id_reused",
            Self::Internal(_) => "internal",
        }
    }
}

/// Sends a command to a computer's guest and follows it to its one outcome.
pub trait GuestCommands: Send + Sync {
    /// Send `envelope` to `computer_id`'s guest and wait for its outcome,
    /// sending each progress frame to `progress` as it arrives. A retry
    /// reuses the envelope's id.
    fn send(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> impl Future<Output = Result<GuestOutcome, GuestCommandError>> + Send;

    /// Whether any command of `capabilities` sent to `computer_id` still
    /// lacks an outcome.
    fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> impl Future<Output = Result<bool, GuestCommandError>> + Send;
}

/// [`GuestCommands`] as a trait object, for an adapter that can't name the
/// service's store and bus: [`SharedGuestCommands`].
pub trait ErasedGuestCommands: Send + Sync {
    /// [`GuestCommands::send`].
    fn send_erased(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> futures::future::BoxFuture<'_, Result<GuestOutcome, GuestCommandError>>;

    /// [`GuestCommands::unsettled`].
    fn unsettled_erased<'a>(
        &'a self,
        computer_id: ComputerId,
        capabilities: &'a [Capability],
    ) -> futures::future::BoxFuture<'a, Result<bool, GuestCommandError>>;
}

impl<Commands: GuestCommands> ErasedGuestCommands for Commands {
    fn send_erased(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> futures::future::BoxFuture<'_, Result<GuestOutcome, GuestCommandError>> {
        Box::pin(self.send(computer_id, envelope, progress))
    }

    fn unsettled_erased<'a>(
        &'a self,
        computer_id: ComputerId,
        capabilities: &'a [Capability],
    ) -> futures::future::BoxFuture<'a, Result<bool, GuestCommandError>> {
        Box::pin(self.unsettled(computer_id, capabilities))
    }
}

/// The guest command service, shared.
pub type SharedGuestCommands = std::sync::Arc<dyn ErasedGuestCommands>;

impl<'erased> GuestCommands for std::sync::Arc<dyn ErasedGuestCommands + 'erased> {
    async fn send(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> Result<GuestOutcome, GuestCommandError> {
        self.as_ref()
            .send_erased(computer_id, envelope, progress)
            .await
    }

    async fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> Result<bool, GuestCommandError> {
        self.as_ref()
            .unsettled_erased(computer_id, capabilities)
            .await
    }
}

/// A recorded outcome as what `send` returns.
fn finished_outcome(outcome: RecordedOutcome) -> Result<GuestOutcome, GuestCommandError> {
    match outcome {
        RecordedOutcome::Guest(outcome) => Ok(outcome),
        RecordedOutcome::Expired => Err(GuestCommandError::Expired),
    }
}

/// An outcome's kind for spans: area and outcome, never its fields.
pub fn outcome_kind(outcome: &GuestOutcome) -> &'static str {
    match outcome {
        GuestOutcome::Agent(AgentOutcome::Delivered {}) => "agent.delivered",
        GuestOutcome::Agent(AgentOutcome::Removed {}) => "agent.removed",
        GuestOutcome::Agent(AgentOutcome::Refused { .. }) => "agent.refused",
        GuestOutcome::Agent(AgentOutcome::Failed {}) => "agent.failed",
        GuestOutcome::Runtime(RuntimeOutcome::Finished { .. }) => "runtime.finished",
        GuestOutcome::Runtime(RuntimeOutcome::Selected { .. }) => "runtime.selected",
        GuestOutcome::Runtime(RuntimeOutcome::Busy {}) => "runtime.busy",
        GuestOutcome::Home(HomeOutcome::Rebuilt {}) => "home.rebuilt",
        GuestOutcome::Home(HomeOutcome::Current {}) => "home.current",
        GuestOutcome::Home(HomeOutcome::Failed {}) => "home.failed",
        GuestOutcome::Home(HomeOutcome::NoConfiguration {}) => "home.no_configuration",
        GuestOutcome::Home(HomeOutcome::Busy {}) => "home.busy",
        GuestOutcome::Screen(ScreenOutcome::Taken {}) => "screen.taken",
        GuestOutcome::Screen(ScreenOutcome::Released {}) => "screen.released",
        GuestOutcome::Screen(ScreenOutcome::Superseded {}) => "screen.superseded",
        GuestOutcome::Screen(ScreenOutcome::Identified {}) => "screen.identified",
        GuestOutcome::Screen(ScreenOutcome::Failed {}) => "screen.failed",
        GuestOutcome::Clipboard(ClipboardOutcome::Clear {}) => "clipboard.clear",
        GuestOutcome::Clipboard(ClipboardOutcome::Secret {}) => "clipboard.secret",
        GuestOutcome::Clipboard(ClipboardOutcome::Failed {}) => "clipboard.failed",
        GuestOutcome::Browser(BrowserOutcome::Residential {}) => "browser.residential",
        GuestOutcome::Browser(BrowserOutcome::Fallback { .. }) => "browser.fallback",
        GuestOutcome::Browser(BrowserOutcome::Direct {}) => "browser.direct",
        GuestOutcome::Browser(BrowserOutcome::Malformed {}) => "browser.malformed",
        GuestOutcome::Browser(BrowserOutcome::Failed {}) => "browser.failed",
    }
}

/// Why the guest refused a runtime install or update, for spans.
pub fn runtime_refusal(outcome: &GuestOutcome) -> Option<RuntimeRefusal> {
    match outcome {
        GuestOutcome::Runtime(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::Refused { reason },
            ..
        }) => Some(*reason),
        _ => None,
    }
}

fn internal(error: impl std::error::Error + Send + Sync + 'static) -> GuestCommandError {
    GuestCommandError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// Sends commands to guests and records what they answer.
pub struct GuestCommandService<Store, Bus> {
    store: Store,
    bus: Bus,
}

impl<Store: GuestCommandStore, Bus: GuestCommandBus> GuestCommandService<Store, Bus> {
    /// Over `store` and `bus`.
    pub fn new(store: Store, bus: Bus) -> Self {
        Self { store, bus }
    }

    /// Record a progress frame from `computer_id`'s guest and pass it to
    /// the command's waiter. Progress for no known command is dropped.
    pub async fn progressed(
        &self,
        computer_id: ComputerId,
        id: Uuid,
        progress: Progress,
    ) -> Result<(), rootcause::Report> {
        let span = tracing::info_span!(
            "teammates.guest.progress",
            computer_id = %computer_id,
            command_id = %id,
            known = tracing::field::Empty,
        );
        let recorded = self
            .store
            .record_progress(computer_id, id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        span.record("known", recorded.is_some());
        let Some(recorded) = recorded else {
            return Ok(());
        };
        genai_telemetry::propagation::attach(&span, recorded.traceparent.as_deref());
        async {
            // A waiter that misses a step still gets the outcome.
            self.bus
                .publish(id, &CommandEvent::Progress { progress })
                .await
                .inspect_err(
                    |error| tracing::warn!(error = ?error, "could not publish guest progress"),
                )
                .ok();
        }
        .instrument(span)
        .await;
        Ok(())
    }

    /// Record an outcome frame from `computer_id`'s guest and pass it to
    /// the command's waiter. Once this returns `Ok` the outcome is durable
    /// (or for no known command, never will be) and the guest may be acked:
    /// a replay of a recorded outcome changes nothing and is acked again.
    pub async fn finished(
        &self,
        computer_id: ComputerId,
        id: Uuid,
        outcome: GuestOutcome,
    ) -> Result<(), rootcause::Report> {
        let span = tracing::info_span!(
            "teammates.guest.outcome",
            computer_id = %computer_id,
            command_id = %id,
            outcome = outcome_kind(&outcome),
            refusal = runtime_refusal(&outcome).map(<&str>::from),
            recorded = tracing::field::Empty,
        );
        let recorded = self
            .store
            .record_outcome(computer_id, id, &outcome)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        let Some(recorded) = recorded else {
            // Not a command this harness sent (or its computer is gone):
            // nothing will ever record it, so the guest may stop replaying.
            span.record("recorded", "unknown");
            span.in_scope(|| tracing::warn!("a guest reported an outcome for no known command"));
            return Ok(());
        };
        genai_telemetry::propagation::attach(&span, recorded.traceparent.as_deref());
        if !recorded.first {
            // A waiter reads the row whenever it subscribes, so only the
            // first outcome is published. One after the command expired is
            // not kept: what read the expiry already acted on it.
            let stored = self
                .store
                .outcome(id)
                .await
                .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
            match stored {
                Some(RecordedOutcome::Expired) => {
                    span.record("recorded", "after_expiry");
                    span.in_scope(|| {
                        tracing::warn!("a guest reported an outcome after its command expired");
                    });
                }
                Some(RecordedOutcome::Guest(_)) | None => {
                    span.record("recorded", "replayed");
                }
            }
            return Ok(());
        }
        span.record("recorded", "first");
        async {
            // A lost publish leaves the waiter to its deadline; the caller's
            // retry then finds the recorded outcome.
            self.bus
                .publish(id, &CommandEvent::Outcome { outcome })
                .await
                .inspect_err(
                    |error| tracing::warn!(error = ?error, "could not publish a guest outcome"),
                )
                .ok();
        }
        .instrument(span)
        .await;
        Ok(())
    }

    /// Note that `id`'s outcome was acked.
    pub async fn acked(&self, computer_id: ComputerId, id: Uuid) -> Result<(), rootcause::Report> {
        self.store
            .record_ack(computer_id, id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }

    /// Tell `id`'s waiter its command never reached the guest.
    pub async fn undelivered(&self, id: Uuid) -> Result<(), rootcause::Report> {
        self.bus
            .publish(id, &CommandEvent::Undelivered {})
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }

    async fn send_and_wait(
        &self,
        computer_id: ComputerId,
        mut envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> Result<GuestOutcome, GuestCommandError> {
        let capability = envelope.command.capability();
        let Some(presence) = self.store.presence(computer_id).await.map_err(internal)? else {
            return Err(GuestCommandError::NotConnected);
        };
        if !presence.capabilities.contains(&capability) {
            return Err(GuestCommandError::Unsupported(capability));
        }

        let deadline = Duration::from_millis(envelope.deadline_ms);
        let wait_until = tokio::time::Instant::now() + deadline;
        envelope.traceparent = genai_telemetry::propagation::traceparent();
        let sent = self
            .store
            .record_sent(&SentCommand {
                id: envelope.id,
                computer_id,
                capability,
                deadline,
                traceparent: envelope.traceparent.clone(),
            })
            .await
            .map_err(internal)?;
        match sent {
            Sent::Pending => {}
            Sent::Finished(outcome) => return finished_outcome(outcome),
            Sent::Mismatch => return Err(GuestCommandError::IdReused),
        }

        // Subscribe, then read the row: an outcome recorded before the
        // subscription took is in the row, one after it is on the stream.
        // A lost subscription is taken again the same way.
        let id = envelope.id;
        let mut envelope = Some(envelope);
        loop {
            let mut events = self.bus.subscribe(id).await.map_err(internal)?;
            if let Some(outcome) = self.store.outcome(id).await.map_err(internal)? {
                return finished_outcome(outcome);
            }
            if let Some(envelope) = envelope.take() {
                self.bus
                    .forward(computer_id, &presence, envelope)
                    .await
                    .map_err(internal)?;
            }
            loop {
                let event = tokio::time::timeout_at(wait_until, events.next())
                    .await
                    .map_err(|_| GuestCommandError::TimedOut)?;
                match event {
                    None => break,
                    Some(CommandEvent::Progress { progress: step }) => {
                        // The caller may stop listening to progress.
                        let _ = progress.send(step);
                    }
                    Some(CommandEvent::Outcome { outcome }) => return Ok(outcome),
                    Some(CommandEvent::Undelivered {}) => {
                        return Err(GuestCommandError::NotConnected);
                    }
                }
            }
        }
    }
}

impl<Store: GuestCommandStore, Bus: GuestCommandBus> GuestCommands
    for GuestCommandService<Store, Bus>
{
    async fn send(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        progress: UnboundedSender<Progress>,
    ) -> Result<GuestOutcome, GuestCommandError> {
        let span = tracing::info_span!(
            "teammates.guest.send",
            computer_id = %computer_id,
            command_id = %envelope.id,
            capability = <&str>::from(envelope.command.capability()),
            outcome = tracing::field::Empty,
            refusal = tracing::field::Empty,
            wait_ms = tracing::field::Empty,
        );
        let started = tokio::time::Instant::now();
        let result = self
            .send_and_wait(computer_id, envelope, progress)
            .instrument(span.clone())
            .await;
        span.record(
            "wait_ms",
            u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        );
        match &result {
            Ok(outcome) => {
                span.record("outcome", outcome_kind(outcome));
                if let Some(refusal) = runtime_refusal(outcome) {
                    span.record("refusal", <&str>::from(refusal));
                }
            }
            Err(error) => {
                span.record("outcome", error.kind());
            }
        };
        result
    }

    async fn unsettled(
        &self,
        computer_id: ComputerId,
        capabilities: &[Capability],
    ) -> Result<bool, GuestCommandError> {
        self.store
            .unsettled(computer_id, capabilities)
            .await
            .map_err(internal)
    }
}
