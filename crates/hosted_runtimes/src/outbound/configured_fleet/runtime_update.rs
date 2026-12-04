//! The host operator calls one fixed executable with a JSON request on stdin.

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use super::{ConfiguredFleet, ConfiguredFleetError};
use crate::domain::ids::ComputerId;
use crate::domain::ports::GuestProcess;
use crate::domain::runtime_update::{
    FirstInstall, GuestRuntimeUpdate, GuestRuntimeUpdateReport, RuntimeBundle,
    RuntimeUpdateOutcome, RuntimeUpdateProgress,
};

const EXEC: &str = "/run/current-system/sw/bin/env";
const UPDATER: &str = "/run/current-system/sw/bin/macro-agent-runtime-update";
/// The most guest output read; the rest is drained unread.
const OUTPUT_LIMIT: u64 = 16 * 1024;

/// A transport failure whose guest outcome is unknown.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeUpdateTransportError {
    /// The host could not run the command or report how it ended.
    #[error(transparent)]
    Fleet(#[from] ConfiguredFleetError),
    /// Sending the request or receiving the result failed.
    #[error("runtime updater I/O failed")]
    Io(#[from] std::io::Error),
    /// The typed request could not be encoded.
    #[error("runtime update request could not be encoded")]
    Request(#[from] serde_json::Error),
    /// The guest did not report a normal terminal code.
    #[error("runtime updater was interrupted (exit {0})")]
    Interrupted(i32),
    /// The guest journal still owns recovery.
    #[error("runtime update recovery is still pending in the guest")]
    RecoveryPending,
}

impl GuestRuntimeUpdate for ConfiguredFleet {
    type Err = RuntimeUpdateTransportError;

    #[tracing::instrument(
        name = "computer.runtime_update.guest",
        skip_all,
        fields(
            computer_id = %computer,
            update_id = %update,
            to_version = %bundle.version,
            from_version = tracing::field::Empty,
            outcome = tracing::field::Empty,
            reason = tracing::field::Empty,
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
        let guest = tracing::Span::current();
        let report = self
            .run_guest_update(computer, update, bundle, progress, &guest)
            .await?;
        guest.record("outcome", report.outcome.as_ref());
        Ok(report)
    }

    #[tracing::instrument(name = "computer.runtime_update.status", skip_all, fields(computer_id = %computer), err)]
    async fn runtime_update_settled(&self, computer: ComputerId) -> Result<(), Self::Err> {
        let GuestProcess {
            stdin,
            mut stdout,
            exit,
        } = self
            .exec_as_root(computer, &[EXEC, UPDATER, "status"])
            .await?;
        drop(stdin);
        let (_, status) = tokio::try_join!(
            async {
                tokio::io::copy(&mut stdout, &mut tokio::io::sink())
                    .await
                    .map_err(RuntimeUpdateTransportError::from)
            },
            async { exit.await.map_err(RuntimeUpdateTransportError::from) },
        )?;
        // The old guest image has no updater and cannot hold a journal.
        if matches!(status, 0 | 127) {
            Ok(())
        } else {
            Err(RuntimeUpdateTransportError::RecoveryPending)
        }
    }
}

impl ConfiguredFleet {
    /// Run the updater's install of a new computer's first runtime: no
    /// drain or restart, so no progress to report. An image whose updater
    /// predates it answers as an unknown mode, which is no install.
    #[tracing::instrument(
        name = "computer.runtime_update.first_install",
        skip_all,
        fields(computer_id = %computer, to_version = %bundle.version),
        err
    )]
    pub(super) async fn install_first(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
    ) -> Result<Option<FirstInstall>, RuntimeUpdateTransportError> {
        let GuestProcess {
            mut stdin,
            stdout,
            exit,
        } = self
            .exec_as_root(computer, &[EXEC, UPDATER, "submit-install"])
            .await?;
        let request = serde_json::to_vec(bundle)?;
        let write = async move {
            stdin.write_all(&request).await?;
            stdin.shutdown().await?;
            Ok::<_, RuntimeUpdateTransportError>(())
        };
        let guest = tracing::Span::current();
        let mut phases = GuestPhases {
            guest,
            computer,
            update: Uuid::nil(),
            open: None,
        };
        let (progress, _ignored) = tokio::sync::mpsc::unbounded_channel();
        let read = read_guest_output(stdout, &mut phases, &progress);
        let (_, output, code) = tokio::try_join!(write, read, async {
            exit.await.map_err(RuntimeUpdateTransportError::from)
        })?;
        drop(phases);
        // No updater (127), or one without the install, which refuses the
        // mode before any result.
        if code == 127 || output.last_line.is_none() {
            return Ok(None);
        }
        let outcome = terminal_outcome(output.last_line.as_deref(), code)?;
        Ok(Some(FirstInstall {
            outcome,
            reason: output.reason,
        }))
    }

    /// The updater as root on either backend. Nothing else runs as root
    /// through a fleet: the port's exec is the macro user's.
    async fn exec_as_root(
        &self,
        computer: ComputerId,
        argv: &[&str],
    ) -> Result<GuestProcess<ConfiguredFleetError>, ConfiguredFleetError> {
        match self {
            Self::Firecracker(fleet) => Ok(fleet
                .exec_as_root(computer, argv)
                .await?
                .map_err(ConfiguredFleetError::from)),
            Self::Docker(fleet) => Ok(fleet
                .exec_as_root(computer, argv)
                .await?
                .map_err(ConfiguredFleetError::from)),
        }
    }

    async fn run_guest_update(
        &self,
        computer: ComputerId,
        update: Uuid,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
        guest: &tracing::Span,
    ) -> Result<GuestRuntimeUpdateReport, RuntimeUpdateTransportError> {
        let GuestProcess {
            mut stdin,
            stdout,
            exit,
        } = self
            .exec_as_root(computer, &[EXEC, UPDATER, "submit"])
            .await?;
        let request = serde_json::to_vec(bundle)?;
        let write = async move {
            stdin.write_all(&request).await?;
            stdin.shutdown().await?;
            Ok::<_, RuntimeUpdateTransportError>(())
        };
        let mut phases = GuestPhases {
            guest: guest.clone(),
            computer,
            update,
            open: None,
        };
        let read = read_guest_output(stdout, &mut phases, &progress);
        let (_, output, code) = tokio::try_join!(write, read, async {
            exit.await.map_err(RuntimeUpdateTransportError::from)
        })?;
        drop(phases);
        self.runtime_update_settled(computer).await?;
        let outcome = if code == 127 {
            RuntimeUpdateOutcome::Refused
        } else {
            terminal_outcome(output.last_line.as_deref(), code)?
        };
        Ok(GuestRuntimeUpdateReport {
            outcome,
            from_version: output.from_version,
        })
    }
}

/// What the controller keeps of the guest's output.
#[derive(Debug, Default, PartialEq, Eq)]
struct GuestOutput {
    /// The last line, which holds the terminal result.
    last_line: Option<String>,
    /// The runtime the update replaces, as the guest reported it.
    from_version: Option<String>,
    /// Why the guest ended the update without applying it, as it said.
    reason: Option<String>,
}

/// Read the guest's output line by line as it streams, opening and closing
/// phase spans and sending progress as each line arrives.
async fn read_guest_output(
    stdout: impl AsyncRead + Unpin,
    phases: &mut GuestPhases,
    progress: &UnboundedSender<RuntimeUpdateProgress>,
) -> Result<GuestOutput, RuntimeUpdateTransportError> {
    let mut output = GuestOutput::default();
    let mut lines = BufReader::new(stdout.take(OUTPUT_LIMIT)).lines();
    while let Some(line) = lines.next_line().await? {
        match guest_line(&line) {
            GuestLine::PhaseStart(phase) => {
                phases.start(phase);
                let step = match phase {
                    GuestPhase::DrainWait => Some(RuntimeUpdateProgress::Fenced),
                    GuestPhase::RestartReady => Some(RuntimeUpdateProgress::Restarted),
                    _ => None,
                };
                // The receiver only goes away with the whole update.
                if let Some(step) = step {
                    let _ = progress.send(step);
                }
            }
            GuestLine::PhaseEnd(phase) => phases.end(phase),
            GuestLine::From(version) if output.from_version.is_none() => {
                phases.guest.record("from_version", version);
                output.from_version = Some(version.to_owned());
                let _ = progress.send(RuntimeUpdateProgress::Replacing(version.to_owned()));
            }
            GuestLine::Reason(reason) if output.reason.is_none() => {
                output.reason = Some(reason.chars().take(REASON_LIMIT).collect());
            }
            GuestLine::From(_) | GuestLine::Reason(_) | GuestLine::Other => {}
        }
        output.last_line = Some(line);
    }
    if let Some(reason) = &output.reason {
        phases.guest.record("reason", reason.as_str());
    }
    phases.close(false);
    // The exit code arrives only once stdout is drained.
    let mut rest = lines.into_inner().into_inner().into_inner();
    tokio::io::copy(&mut rest, &mut tokio::io::sink()).await?;
    Ok(output)
}

/// A step of the guest's transaction, as the guest's `macro-agent-runtime-update` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum GuestPhase {
    Download,
    Digest,
    Extract,
    DrainWait,
    Switch,
    RestartReady,
    Rollback,
}

#[derive(Debug, PartialEq, Eq)]
enum GuestLine<'a> {
    PhaseStart(GuestPhase),
    PhaseEnd(GuestPhase),
    From(&'a str),
    /// Why the update ended without applying.
    Reason(&'a str),
    Other,
}

/// The most of a guest's reason kept on the trace.
const REASON_LIMIT: usize = 200;

/// `macro-agent-runtime-phase=<phase>:start|end`,
/// `macro-agent-runtime-from=<40 hex>|image` or
/// `macro-agent-runtime-reason=<text>`; anything else is `Other`.
fn guest_line(line: &str) -> GuestLine<'_> {
    use nom::Parser;
    use nom::branch::alt;
    use nom::bytes::complete::{tag, take_while_m_n, take_while1};
    use nom::combinator::{eof, map_res};

    let phase = (
        tag("macro-agent-runtime-phase="),
        map_res(
            take_while1(|c: char| c.is_ascii_lowercase() || c == '_'),
            str::parse::<GuestPhase>,
        ),
        tag(":"),
        alt((tag("start"), tag("end"))),
        eof,
    )
        .map(|(_, phase, _, mark, _)| {
            if mark == "start" {
                GuestLine::PhaseStart(phase)
            } else {
                GuestLine::PhaseEnd(phase)
            }
        });
    let from = (
        tag("macro-agent-runtime-from="),
        alt((
            tag("image"),
            take_while_m_n(40, 40, |c: char| matches!(c, '0'..='9' | 'a'..='f')),
        )),
        eof,
    )
        .map(|(_, version, _)| GuestLine::From(version));
    let reason = (
        tag("macro-agent-runtime-reason="),
        nom::combinator::verify(nom::combinator::rest, |text: &str| !text.is_empty()),
    )
        .map(|(_, text)| GuestLine::Reason(text));
    let parsed: nom::IResult<&str, GuestLine<'_>> = alt((phase, from, reason)).parse(line);
    parsed.map(|(_, parsed)| parsed).unwrap_or(GuestLine::Other)
}

/// The phase span open under the guest span. It closes when its end
/// arrives, as `completed = false` when the next phase starts or the
/// output ends first.
struct GuestPhases {
    guest: tracing::Span,
    computer: ComputerId,
    update: Uuid,
    open: Option<(GuestPhase, tracing::Span)>,
}

impl GuestPhases {
    fn start(&mut self, phase: GuestPhase) {
        self.close(false);
        let (parent, computer, update) = (&self.guest, self.computer, self.update);
        macro_rules! phase_span {
            ($name:literal) => {
                tracing::info_span!(
                    parent: parent,
                    $name,
                    computer_id = %computer,
                    update_id = %update,
                    completed = tracing::field::Empty,
                )
            };
        }
        let span = match phase {
            GuestPhase::Download => phase_span!("computer.runtime_update.download"),
            GuestPhase::Digest => phase_span!("computer.runtime_update.digest"),
            GuestPhase::Extract => phase_span!("computer.runtime_update.extract"),
            GuestPhase::DrainWait => phase_span!("computer.runtime_update.drain_wait"),
            GuestPhase::Switch => phase_span!("computer.runtime_update.switch"),
            GuestPhase::RestartReady => phase_span!("computer.runtime_update.restart_ready"),
            GuestPhase::Rollback => phase_span!("computer.runtime_update.rollback"),
        };
        self.open = Some((phase, span));
    }

    fn end(&mut self, phase: GuestPhase) {
        if self.open.as_ref().is_some_and(|(open, _)| *open == phase) {
            self.close(true);
        }
    }

    fn close(&mut self, completed: bool) {
        if let Some((_, span)) = self.open.take() {
            span.record("completed", completed);
        }
    }
}

impl Drop for GuestPhases {
    fn drop(&mut self) {
        self.close(false);
    }
}

fn terminal_outcome(
    last_line: Option<&str>,
    code: i32,
) -> Result<RuntimeUpdateOutcome, RuntimeUpdateTransportError> {
    // systemd-run can return 1 when its worker was killed. Only the
    // worker's terminal record can release a request as refused.
    match last_line {
        Some("macro-agent-runtime-result=0") => Ok(RuntimeUpdateOutcome::Applied),
        Some("macro-agent-runtime-result=1") => Ok(RuntimeUpdateOutcome::Refused),
        Some("macro-agent-runtime-result=2") => Ok(RuntimeUpdateOutcome::RolledBack),
        Some("macro-agent-runtime-result=3") => Ok(RuntimeUpdateOutcome::RollbackFailed),
        Some("macro-agent-runtime-result=5") => Ok(RuntimeUpdateOutcome::Busy),
        Some("macro-agent-runtime-result=6") => Ok(RuntimeUpdateOutcome::Incompatible),
        _ => Err(RuntimeUpdateTransportError::Interrupted(code)),
    }
}

#[cfg(test)]
mod test;
