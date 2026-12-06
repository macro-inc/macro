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

use computer_screen::domain::models::{AgentNotPaused, Lease};
use computer_screen::domain::ports::DriverSignal;
use futures::StreamExt as _;
use hosted_runtimes::domain::guest::command::{
    GuestCommandError, GuestCommands as _, SharedGuestCommands, outcome_kind,
};
use hosted_runtimes::domain::ids::ComputerId;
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

/// Each computer's latest hand-back not yet sent.
#[derive(Default)]
struct PendingReleases {
    latest: Mutex<HashMap<ComputerId, Release>>,
    arrived: tokio::sync::Notify,
}

/// A drive that ended, for its computer's guest.
#[derive(Debug, Clone)]
struct Release {
    computer: ComputerId,
    drive: ScreenDrive,
    hand_back: HandBack,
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
    /// It was sent nowhere, or answered nothing usable.
    Failed,
}

/// Sends `command` to `computer`'s guest and waits for its outcome; the
/// span records the outcome kind.
async fn send(
    commands: &SharedGuestCommands,
    computer: ComputerId,
    command: ScreenCommand,
) -> Sent {
    let envelope = Envelope {
        id: uuid::Uuid::now_v7(),
        traceparent: None,
        deadline_ms: u64::try_from(COMMAND_DEADLINE.as_millis()).unwrap_or(u64::MAX),
        command: GuestCommand::Screen(command),
    };
    // Screen commands report no progress.
    let (progress, _) = tokio::sync::mpsc::unbounded_channel();
    let span = tracing::Span::current();
    match commands.send(computer, envelope, progress).await {
        Ok(GuestOutcome::Screen(outcome)) => {
            span.record(
                "screen.outcome",
                outcome_kind(&GuestOutcome::Screen(outcome.clone())),
            );
            Sent::Answered(outcome)
        }
        Ok(other) => {
            span.record("screen.outcome", outcome_kind(&other));
            tracing::warn!("the guest answered a screen command with another area's outcome");
            Sent::Failed
        }
        Err(GuestCommandError::NotConnected) => {
            span.record("screen.outcome", "not_connected");
            Sent::NotConnected
        }
        // Each send has a fresh id, so it can't find its command expired.
        Err(
            error @ (GuestCommandError::Unsupported(_)
            | GuestCommandError::TimedOut
            | GuestCommandError::Expired
            | GuestCommandError::IdReused
            | GuestCommandError::Internal(_)),
        ) => {
            span.record("screen.outcome", "not_sent");
            tracing::warn!(error = ?error, "could not send the guest a screen command");
            Sent::Failed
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
        tasks.spawn(async move {
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    () = pending.arrived.notified() => {}
                }
                let batch: Vec<Release> = pending
                    .latest
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .drain()
                    .map(|(_, release)| release)
                    .collect();
                futures::stream::iter(batch)
                    .for_each_concurrent(CONCURRENT_RELEASES, |release| {
                        send_release(&sender, release)
                    })
                    .await;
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
        let computer = release.computer;
        releases
            .latest
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(computer, release);
        releases.arrived.notify_one();
    }
}

/// One hand-back, in its own span.
async fn send_release(
    commands: &SharedGuestCommands,
    Release {
        computer,
        drive,
        hand_back,
    }: Release,
) {
    let span = tracing::info_span!(
        "computer.screen.driver_file",
        computer.id = %computer,
        screen.driver_file = "remove",
        screen.outcome = tracing::field::Empty,
    );
    send(
        commands,
        computer,
        ScreenCommand::Release { drive, hand_back },
    )
    .instrument(span)
    .await;
}

/// Tell `lease`'s agent a person drives, on the take-over's path: the gate
/// is shut and the files are in place before the drive counts.
async fn tell(commands: &SharedGuestCommands, lease: &Lease) -> Told {
    let told = match send(
        commands,
        lease.computer_id,
        ScreenCommand::Take {
            drive: drive(lease),
        },
    )
    .await
    {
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
        | Sent::Failed => Told::Failed,
    };
    tracing::Span::current().record("screen.told", <&str>::from(told));
    told
}

impl DriverSignal for GuestScreen {
    async fn driving(&self, lease: &Lease) -> Result<(), AgentNotPaused> {
        let Some(commands) = &self.commands else {
            return Ok(());
        };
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
        });
    }
}

#[cfg(test)]
mod test;
