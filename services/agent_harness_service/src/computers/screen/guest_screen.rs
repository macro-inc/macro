//! Whether a person drives an agent's screen, as its computer's guest
//! daemon is told: `screen.take` on the take-over's path and `screen.release`
//! after the hand-back, through [`GuestCommands`]. The daemon keeps the
//! files the agent and its gates read (`tooling/teammates_admin/src/guest/
//! agent_home/screen.rs`): the display gate's driver file, out of the
//! agent's view, and in the agent's state the latest drive
//! (`screen-drive.json`: the driver's display name, when, and on hand-back
//! the note) and the advisory `screen-driver`.
//!
//! A take-over pauses only the agent's computer use, and never freezes the
//! agent. Before it counts, the daemon shuts the gate and writes the two
//! drive files; the agent's runtime (`packages/teammate/behavior/capabilities/screen`)
//! refuses its own computer use while a person drives, reacts to the
//! take-over and hand-back as events, and keeps running otherwise. Whatever
//! else it runs (a Bash `xdotool`) is stopped at the display: while the
//! driver file is there the guest's display gate
//! (`nix/macro-box/files/macro-agent-xgate.py`) drops its input and its
//! browser's DevTools gate (`macro-agent-cdpgate.py`) refuses its DevTools
//! input calls.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use computer_screen_core::models::{AgentNotPaused, Lease};
use computer_screen_core::ports::DriverSignal;
use hosted_runtimes_core::guest::command::{
    GuestCommandError, GuestCommands as _, SharedGuestCommands, outcome_kind,
};
use hosted_runtimes_core::ids::ComputerId;
use teammate_guest_protocol::command::{
    GuestCommand, GuestOutcome, HandBack, ScreenCommand, ScreenDrive, ScreenOutcome,
};
use teammate_guest_protocol::frame::Envelope;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;

/// How long the guest has to answer a take-over or a hand-back.
const COMMAND_DEADLINE: Duration = Duration::from_secs(15);
/// Hand-backs sent at once, to different computers: a few unreachable ones
/// don't hold up the rest.
const CONCURRENT_RELEASES: usize = 8;
/// Total attempts for one hand-back (initial attempt plus retries on transient
/// transport or guest failures).
const RELEASE_ATTEMPTS: usize = 3;
/// Initial delay before retrying a failed hand-back; doubles on each retry.
const RELEASE_RETRY_BASE_DELAY: Duration = Duration::from_millis(250);

/// Each computer's latest queued hand-back and the cancellation token of
/// whichever hand-back is currently queued or retrying for it.
#[derive(Default)]
struct PendingReleases {
    state: Mutex<ReleaseState>,
    arrived: tokio::sync::Notify,
}

#[derive(Default)]
struct ReleaseState {
    latest: HashMap<ComputerId, QueuedRelease>,
    active: HashMap<ComputerId, ActiveRelease>,
    next_generation: u64,
}

struct QueuedRelease {
    generation: u64,
    release: Release,
    cancel: CancellationToken,
}

struct ActiveRelease {
    generation: u64,
    cancel: CancellationToken,
}

impl PendingReleases {
    fn lock(&self) -> std::sync::MutexGuard<'_, ReleaseState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Queue `release` as `release.computer`'s latest hand-back, cancelling
    /// any earlier queued or retrying hand-back for the same computer.
    fn queue(&self, release: Release) {
        let computer = release.computer;
        {
            let mut state = self.lock();
            state.next_generation = state.next_generation.wrapping_add(1);
            let generation = state.next_generation;
            let cancel = CancellationToken::new();
            if let Some(previous) = state.active.insert(
                computer,
                ActiveRelease {
                    generation,
                    cancel: cancel.clone(),
                },
            ) {
                previous.cancel.cancel();
            }
            state.latest.insert(
                computer,
                QueuedRelease {
                    generation,
                    release,
                    cancel,
                },
            );
        }
        self.arrived.notify_one();
    }

    /// Drop any queued hand-back and cancel any retrying hand-back for
    /// `computer` (for example, when a newer take-over starts).
    fn supersede(&self, computer: ComputerId) {
        let mut state = self.lock();
        state.latest.remove(&computer);
        if let Some(active) = state.active.remove(&computer) {
            active.cancel.cancel();
        }
    }

    fn take_next(&self) -> Option<QueuedRelease> {
        let mut state = self.lock();
        let computer = *state.latest.keys().next()?;
        state.latest.remove(&computer)
    }

    fn finish(&self, computer: ComputerId, generation: u64) {
        let mut state = self.lock();
        if state
            .active
            .get(&computer)
            .is_some_and(|active| active.generation == generation)
        {
            state.active.remove(&computer);
        }
    }
}

/// A drive that ended, for its computer's guest.
#[derive(Debug, Clone)]
struct Release {
    computer: ComputerId,
    drive: ScreenDrive,
    hand_back: HandBack,
    has_agent: bool,
}

/// `lease`'s drive as the guest writes it: the driver's display name only,
/// never their id (the take-over notice names them to the agent already).
fn drive(lease: &Lease) -> ScreenDrive {
    ScreenDrive {
        id: lease.drive_id().as_str().to_owned(),
        driver: lease.driver.name.clone(),
        taken_at_ms: lease.started_at.timestamp_millis(),
    }
}

/// What telling the agent of a take-over found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum Told {
    /// The gate is shut and the drive files in place: it pauses its own
    /// computer use.
    Written,
    /// The computer runs no agent and has no guest: nothing to tell.
    NoAgent,
    /// It couldn't be told (a failed, refused or slow command).
    Failed,
}

/// What became of a screen command.
enum Sent {
    /// The guest's outcome.
    Answered(ScreenOutcome),
    /// The computer has no guest connected.
    NotConnected,
    /// The guest does not support this screen command.
    Unsupported,
    /// It was sent nowhere, or answered nothing usable.
    Failed,
}

/// Sends `command` to `computer`'s guest and waits for its outcome, returning
/// both the typed result and the span outcome label so callers record span
/// fields once on exit.
async fn send(
    commands: &SharedGuestCommands,
    computer: ComputerId,
    command: ScreenCommand,
) -> (Sent, &'static str) {
    let envelope = Envelope {
        id: uuid::Uuid::now_v7(),
        traceparent: None,
        deadline_ms: u64::try_from(COMMAND_DEADLINE.as_millis()).unwrap_or(u64::MAX),
        command: GuestCommand::Screen(command),
    };
    // Screen commands report no progress.
    let (progress, _) = tokio::sync::mpsc::unbounded_channel();
    match commands.send(computer, envelope, progress).await {
        Ok(GuestOutcome::Screen(outcome)) => {
            let label = outcome_kind(&GuestOutcome::Screen(outcome.clone()));
            (Sent::Answered(outcome), label)
        }
        Ok(other) => {
            let label = outcome_kind(&other);
            tracing::warn!("the guest answered a screen command with another area's outcome");
            (Sent::Failed, label)
        }
        Err(GuestCommandError::NotConnected) => (Sent::NotConnected, "not_connected"),
        Err(error @ GuestCommandError::Unsupported(_)) => {
            tracing::warn!(error = ?error, "guest does not support screen command");
            (Sent::Unsupported, "not_sent")
        }
        // Each send has a fresh id, so it can't find its command expired.
        Err(
            error @ (GuestCommandError::TimedOut
            | GuestCommandError::Expired
            | GuestCommandError::IdReused
            | GuestCommandError::Internal(_)),
        ) => {
            tracing::warn!(error = ?error, "could not send the guest a screen command");
            (Sent::Failed, "not_sent")
        }
    }
}

/// The agent's screen signal, through its computer's guest daemon. A
/// hand-back is sent by one tracked worker off the request path (a
/// take-over, a hand-back or a held brain request never waits on it): only
/// each computer's latest, a few computers at a time.
#[derive(Clone)]
pub struct GuestScreen {
    releases: Option<Arc<PendingReleases>>,
    commands: Option<SharedGuestCommands>,
}

impl GuestScreen {
    /// Reach guests through `commands`, sending hand-backs on a worker
    /// tracked by `tasks` that stops with `shutdown`; without them (no
    /// fleet) nothing is sent.
    pub fn new(
        commands: Option<SharedGuestCommands>,
        tasks: &TaskTracker,
        shutdown: CancellationToken,
    ) -> Self {
        let Some(commands) = commands else {
            return Self {
                releases: None,
                commands: None,
            };
        };
        let releases = Arc::new(PendingReleases::default());
        let pending = Arc::clone(&releases);
        let sender = commands.clone();
        let worker_tasks = tasks.clone();
        let slots = Arc::new(tokio::sync::Semaphore::new(CONCURRENT_RELEASES));
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    () = pending.arrived.notified() => {}
                }
                while let Some(queued) = pending.take_next() {
                    if queued.cancel.is_cancelled() {
                        continue;
                    }
                    let permit = tokio::select! {
                        biased;
                        () = shutdown.cancelled() => return,
                        permit = Arc::clone(&slots).acquire_owned() => match permit {
                            Ok(permit) => permit,
                            Err(_) => return,
                        },
                    };
                    if shutdown.is_cancelled() {
                        return;
                    }
                    if queued.cancel.is_cancelled() {
                        drop(permit);
                        continue;
                    }
                    let sender = sender.clone();
                    let pending_for_task = Arc::clone(&pending);
                    let shutdown_for_task = shutdown.clone();
                    let computer = queued.release.computer;
                    let generation = queued.generation;
                    worker_tasks.spawn(async move {
                        let _permit = permit;
                        send_release(&sender, queued.release, &queued.cancel, &shutdown_for_task)
                            .await;
                        pending_for_task.finish(computer, generation);
                    });
                }
            }
        });
        Self {
            releases: Some(releases),
            commands: Some(commands),
        }
    }

    fn queue(&self, release: Release) {
        let Some(releases) = &self.releases else {
            return;
        };
        releases.queue(release);
    }

    fn supersede(&self, computer: ComputerId) {
        let Some(releases) = &self.releases else {
            return;
        };
        releases.supersede(computer);
    }
}

/// Whether a hand-back attempt ended in a transient failure worth retrying.
fn should_retry_release(sent: &Sent, has_agent: bool) -> bool {
    match sent {
        Sent::Answered(ScreenOutcome::Released {} | ScreenOutcome::Superseded {}) => false,
        Sent::Answered(ScreenOutcome::Failed {}) => true,
        Sent::Answered(ScreenOutcome::Taken {} | ScreenOutcome::Identified {}) => false,
        Sent::NotConnected => has_agent,
        Sent::Unsupported => false,
        Sent::Failed => true,
    }
}

/// One hand-back, in its own span, retried a bounded number of times on
/// transient disconnect/failure unless superseded or shut down.
async fn send_release(
    commands: &SharedGuestCommands,
    Release {
        computer,
        drive,
        hand_back,
        has_agent,
    }: Release,
    superseded: &CancellationToken,
    shutdown: &CancellationToken,
) {
    let span = tracing::info_span!(
        "computer.screen.driver_file",
        computer.id = %computer,
        screen.driver_file = "remove",
        screen.outcome = tracing::field::Empty,
        screen.attempts = tracing::field::Empty,
    );
    async move {
        let mut delay = RELEASE_RETRY_BASE_DELAY;
        let mut attempts = 0usize;
        let mut outcome = "not_sent";
        for attempt in 1..=RELEASE_ATTEMPTS {
            let command = ScreenCommand::Release {
                drive: drive.clone(),
                hand_back: hand_back.clone(),
            };
            let (sent, attempt_outcome) = tokio::select! {
                biased;
                () = shutdown.cancelled() => {
                    outcome = "cancelled";
                    break;
                }
                () = superseded.cancelled() => {
                    outcome = "superseded";
                    break;
                }
                result = send(commands, computer, command) => result,
            };
            attempts = attempt;
            outcome = attempt_outcome;
            if !should_retry_release(&sent, has_agent) {
                break;
            }
            if attempt == RELEASE_ATTEMPTS {
                tracing::warn!(
                    computer.id = %computer,
                    attempts = RELEASE_ATTEMPTS,
                    "gave up sending screen hand-back to guest"
                );
                break;
            }
            tracing::debug!(
                computer.id = %computer,
                attempt,
                delay_ms = u64::try_from(delay.as_millis()).unwrap_or(u64::MAX),
                "retrying screen hand-back after transient failure"
            );
            tokio::select! {
                biased;
                () = shutdown.cancelled() => {
                    outcome = "cancelled";
                    break;
                }
                () = superseded.cancelled() => {
                    outcome = "superseded";
                    break;
                }
                () = tokio::time::sleep(delay) => {}
            }
            delay = delay.saturating_mul(2);
        }
        // Record once on exit so OTel/Datadog keeps the final outcome and attempt count.
        let span = tracing::Span::current();
        span.record("screen.attempts", attempts);
        span.record("screen.outcome", outcome);
    }
    .instrument(span)
    .await;
}

/// Tell `lease`'s agent a person drives, on the take-over's path: the gate
/// is shut and the files are in place before the drive counts.
async fn tell(commands: &SharedGuestCommands, lease: &Lease) -> Told {
    let (sent, outcome) = send(
        commands,
        lease.computer_id,
        ScreenCommand::Take {
            drive: drive(lease),
        },
    )
    .await;
    let told = match sent {
        Sent::Answered(ScreenOutcome::Taken {}) => Told::Written,
        // A person's computer: no guest daemon, and no agent to pause.
        Sent::NotConnected if lease.agent_user_id.is_none() => Told::NoAgent,
        Sent::Answered(
            ScreenOutcome::Released {}
            | ScreenOutcome::Superseded {}
            | ScreenOutcome::Identified {}
            | ScreenOutcome::Failed {},
        )
        | Sent::NotConnected
        | Sent::Unsupported
        | Sent::Failed => Told::Failed,
    };
    let span = tracing::Span::current();
    span.record("screen.outcome", outcome);
    span.record("screen.told", <&str>::from(told));
    told
}

impl DriverSignal for GuestScreen {
    async fn driving(&self, lease: &Lease) -> Result<(), AgentNotPaused> {
        let Some(commands) = &self.commands else {
            return Ok(());
        };
        self.supersede(lease.computer_id);
        let span = tracing::info_span!(
            "computer.screen.tell",
            computer.id = %lease.computer_id,
            screen.told = tracing::field::Empty,
            screen.outcome = tracing::field::Empty,
        );
        match tell(commands, lease).instrument(span).await {
            Told::Written | Told::NoAgent => Ok(()),
            Told::Failed => Err(AgentNotPaused),
        }
    }

    async fn released(&self, lease: &Lease, note: Option<String>) {
        self.queue(Release {
            computer: lease.computer_id,
            drive: drive(lease),
            hand_back: HandBack {
                returned_at_ms: chrono::Utc::now().timestamp_millis(),
                note,
            },
            has_agent: lease.agent_user_id.is_some(),
        });
    }
}

#[cfg(test)]
mod test;
