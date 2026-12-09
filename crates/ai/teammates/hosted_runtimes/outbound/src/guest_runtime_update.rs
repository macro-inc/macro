//! [`GuestRuntimeUpdate`] over the teammate guest daemon's socket:
//! `runtime.update` with the update's id as the envelope id, so a retry of
//! the update is the same command. The operator's runtime updates (the CLI's
//! and the release rollout's) run through it (`host_fleets`).

use std::time::Duration;

use teammate_guest_protocol::command::{
    Capability, GuestCommand, GuestOutcome, RuntimeCommand, RuntimeOutcome,
};
use teammate_guest_protocol::frame::{Envelope, Progress};
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use hosted_runtimes_core::guest::command::{GuestCommandError, GuestCommands, outcome_kind};
use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::runtime_update::{
    GuestRuntimeUpdate, GuestRuntimeUpdateReport, RuntimeBundle, RuntimeUpdateOutcome,
    RuntimeUpdateProgress,
};

#[cfg(test)]
mod test;

/// How long an update waits for the guest's outcome: past the guest
/// transaction's own bound (`RuntimeMaxSec`, 800 s), inside the operator's
/// 20-minute attempt.
const RUNTIME_UPDATE_DEADLINE: Duration = Duration::from_secs(15 * 60);

/// What the guest leaves unsettled while a runtime transaction may run.
const RUNTIME_TRANSACTIONS: [Capability; 2] =
    [Capability::RuntimeUpdate, Capability::RuntimeInstall];

/// A runtime update over the guest socket whose result is unknown.
#[derive(Debug, thiserror::Error)]
pub enum GuestSocketUpdateError {
    /// The command did not reach an outcome.
    #[error(transparent)]
    Command(#[from] GuestCommandError),
    /// The guest answered with another command's outcome.
    #[error("the guest answered a runtime update with {0}")]
    UnexpectedOutcome(&'static str),
    /// A runtime command sent to the guest still has no outcome.
    #[error("a runtime command on the guest has no outcome yet")]
    RecoveryPending,
    /// This control plane was built without its guest command service.
    #[error("no guest command service to send runtime updates through")]
    NoGuestCommands,
}

/// [`GuestRuntimeUpdate`] by `runtime.update` on the guest's socket.
pub struct GuestSocketRuntimeUpdate<Commands> {
    commands: Commands,
}

impl<Commands: GuestCommands> GuestSocketRuntimeUpdate<Commands> {
    /// Over `commands`.
    pub fn new(commands: Commands) -> Self {
        Self { commands }
    }
}

impl<Commands: GuestCommands> GuestRuntimeUpdate for GuestSocketRuntimeUpdate<Commands> {
    type Err = GuestSocketUpdateError;

    #[tracing::instrument(
        name = "computer.runtime_update.guest",
        skip_all,
        fields(
            computer_id = %computer,
            update_id = %update,
            to_version = %bundle.version,
            from_version = tracing::field::Empty,
            outcome = tracing::field::Empty,
            refusal = tracing::field::Empty,
        ),
        err
    )]
    async fn update_guest_runtime(
        &self,
        computer: ComputerId,
        update: Uuid,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
    ) -> Result<GuestRuntimeUpdateReport, Self::Err> {
        let envelope = Envelope {
            id: update,
            traceparent: None,
            deadline_ms: u64::try_from(RUNTIME_UPDATE_DEADLINE.as_millis()).unwrap_or(u64::MAX),
            command: GuestCommand::Runtime(RuntimeCommand::Update {
                bundle: bundle.clone(),
            }),
        };

        // Pass the guest's runtime steps on as they arrive; the loop ends
        // when the send drops its sender.
        let (guest_progress, mut reported) = tokio::sync::mpsc::unbounded_channel();
        let relay = async {
            while let Some(Progress::Runtime(step)) = reported.recv().await {
                // The receiver only goes away with the whole update.
                let _ = progress.send(step);
            }
        };
        let (outcome, ()) = futures::join!(
            self.commands.send(computer, envelope, guest_progress),
            relay
        );

        let report = match outcome {
            Ok(GuestOutcome::Runtime(RuntimeOutcome::Finished { result, from })) => {
                GuestRuntimeUpdateReport {
                    result: result.into(),
                    from_version: from,
                }
            }
            Ok(GuestOutcome::Runtime(RuntimeOutcome::Busy {})) => GuestRuntimeUpdateReport {
                result: RuntimeUpdateOutcome::Busy.into(),
                from_version: None,
            },
            Ok(other) => {
                return Err(GuestSocketUpdateError::UnexpectedOutcome(outcome_kind(
                    &other,
                )));
            }
            // Nothing was sent: an image whose guest can't update refuses.
            Err(GuestCommandError::Unsupported(_)) => GuestRuntimeUpdateReport {
                result: RuntimeUpdateOutcome::Refused.into(),
                from_version: None,
            },
            // A retry of a command that already expired: the guest sent no
            // outcome, and the update's id can never be sent again.
            Err(GuestCommandError::Expired) => GuestRuntimeUpdateReport {
                result: RuntimeUpdateOutcome::Expired.into(),
                from_version: None,
            },
            // The result is unknown: the operator's lease holds the computer
            // through recovery and tries again.
            Err(
                error @ (GuestCommandError::NotConnected
                | GuestCommandError::TimedOut
                | GuestCommandError::IdReused
                | GuestCommandError::Internal(_)),
            ) => return Err(error.into()),
        };
        let span = tracing::Span::current();
        if let Some(from) = &report.from_version {
            span.record("from_version", from.as_str());
        }
        span.record("outcome", report.result.outcome.as_ref());
        if let Some(refusal) = report.result.refusal {
            span.record("refusal", <&str>::from(refusal));
        }
        Ok(report)
    }

    #[tracing::instrument(name = "computer.runtime_update.status", skip_all, fields(computer_id = %computer), err)]
    async fn runtime_update_settled(&self, computer: ComputerId) -> Result<(), Self::Err> {
        if self
            .commands
            .unsettled(computer, &RUNTIME_TRANSACTIONS)
            .await?
        {
            return Err(GuestSocketUpdateError::RecoveryPending);
        }
        Ok(())
    }
}
