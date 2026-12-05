//! The runtime commands' transaction: [`RuntimeTransaction`], and
//! [`UpdaterScript`], which drives the image's `macro-agent-runtime-update`
//! (`nix/macro-box/files/agent-runtime-update`) as the harness did over the
//! fleet's root exec, parsing its stdout lines here instead. Step 4c ports
//! the transaction itself to Rust behind the same trait.

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use teammate_guest_protocol::command::RuntimeOutcome;
use teammate_guest_protocol::runtime::{
    GuestRuntimeOutcome, RuntimeBundle, RuntimePhase, RuntimeUpdateProgress,
};
use tokio::io::{
    AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWriteExt as _, BufReader,
};
use tokio::sync::mpsc::UnboundedSender;

use super::state::is_lower_hex;

/// The updater as the image installs it.
pub(crate) const DEFAULT_UPDATER: &str = "/run/current-system/sw/bin/macro-agent-runtime-update";
/// The updater's bundles (`runtimeBundles` in `nix/macro-box/_agent.nix`).
pub(crate) const DEFAULT_BUNDLES: &str = "/home/.macro-agent-runtime";
/// The updater's selection below its bundles: a symlink to the selected
/// bundle's version, absent while the image's own runtime is selected.
const SELECTION: &str = "current";
/// The most updater output read; the rest is drained unread.
const OUTPUT_LIMIT: u64 = 16 * 1024;
/// The most of the updater's reason kept on the span.
const REASON_LIMIT: usize = 200;
/// The exit code of a program that isn't there (`env`'s, and the shell's).
const NOT_FOUND: i32 = 127;

/// How the runtime is selected and replaced on this computer.
pub(crate) trait RuntimeTransaction: Send + Sync + 'static {
    /// The selected runtime's bundle version, or `None` while the image's
    /// own runtime is selected.
    fn selected(&self) -> Option<String>;

    /// Run an update to `bundle` (already [`RuntimeBundle::well_formed`]) to
    /// its end, sending each step to `progress`. It runs in the command's
    /// span, which declares `from_version`, `reason` and `interrupted`.
    fn update(
        &self,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
    ) -> impl Future<Output = RuntimeOutcome> + Send;
}

/// The updater script.
#[derive(Debug, Clone)]
pub(crate) struct UpdaterScript {
    /// `macro-agent-runtime-update`.
    pub updater: PathBuf,
    /// Its bundles directory, which holds its selection.
    pub bundles: PathBuf,
    /// After an interrupted run, how often to ask whether its recovery
    /// settled, and for how long.
    pub settle_interval: Duration,
    pub settle_limit: Duration,
}

impl UpdaterScript {
    pub fn new(updater: PathBuf, bundles: PathBuf) -> Self {
        Self {
            updater,
            bundles,
            settle_interval: Duration::from_secs(2),
            // Recovery restarts the agent (up to 100 s) and waits for it to
            // be ready (up to 195 s).
            settle_limit: Duration::from_secs(600),
        }
    }
}

/// Whether the updater holds no transaction (`… status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Settlement {
    Settled,
    /// A transaction or its recovery is running (exit 4).
    Pending,
    /// The image has no updater.
    NoUpdater,
}

impl RuntimeTransaction for UpdaterScript {
    fn selected(&self) -> Option<String> {
        // As the script's `selected`: the symlink's target, else the image.
        let target = std::fs::read_link(self.bundles.join(SELECTION)).ok()?;
        let version = target.to_str()?;
        if version.len() == 40 && is_lower_hex(version) {
            Some(version.to_owned())
        } else {
            tracing::warn!("the runtime selection names no bundle version");
            None
        }
    }

    async fn update(
        &self,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
    ) -> RuntimeOutcome {
        // A transaction already running (an operator's, or a recovery) would
        // refuse this one only after systemd-run's own failure, which reads
        // as an interruption.
        match self.settlement().await {
            Settlement::Settled => {}
            Settlement::Pending => return RuntimeOutcome::Busy {},
            Settlement::NoUpdater => return refused(),
        }

        let run = match self.submit(bundle, &progress).await {
            Ok(run) => run,
            // Nothing ran.
            Err(error) => {
                tracing::error!(error = %error, "the runtime updater could not be run");
                return refused();
            }
        };
        let span = tracing::Span::current();
        if let Some(reason) = &run.output.reason {
            span.record("reason", reason.as_str());
        }
        if run.code == Some(NOT_FOUND) {
            return refused();
        }
        if let Some(result) = run.output.result {
            return RuntimeOutcome::Finished {
                result,
                from: run.output.from,
            };
        }

        // No result and no `from=` line: the transaction never got as far as
        // reading the selection (another took systemd-run's unit or the
        // updater's lock first), so nothing changed.
        if run.output.from.is_none() {
            span.record("reason", "another runtime transaction is running");
            return RuntimeOutcome::Busy {};
        }

        // systemd-run's worker was killed, or systemd-run failed: its
        // OnFailure recovery restores the previous runtime unless the
        // transaction had finished. Once that settles, the selection says
        // which.
        span.record("interrupted", true);
        let result = if self.settled_within_limit().await {
            if self.selected().as_deref() == Some(bundle.version.as_str()) {
                GuestRuntimeOutcome::Applied
            } else {
                GuestRuntimeOutcome::RolledBack
            }
        } else {
            GuestRuntimeOutcome::RollbackFailed
        };
        RuntimeOutcome::Finished {
            result,
            from: run.output.from,
        }
    }
}

fn refused() -> RuntimeOutcome {
    RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Refused,
        from: None,
    }
}

/// What a submitted run reported.
#[derive(Debug, Default)]
struct Run {
    output: UpdaterOutput,
    /// Its exit code, when it exited rather than being killed.
    code: Option<i32>,
}

impl UpdaterScript {
    async fn settlement(&self) -> Settlement {
        let status = tokio::process::Command::new(&self.updater)
            .arg("status")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        match status {
            Ok(status) if status.success() => Settlement::Settled,
            Ok(status) if status.code() == Some(NOT_FOUND) => Settlement::NoUpdater,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settlement::NoUpdater,
            Ok(_) => Settlement::Pending,
            Err(error) => {
                tracing::warn!(error = %error, "the runtime updater's status could not be read");
                Settlement::Pending
            }
        }
    }

    /// Ask again every interval until the updater holds no transaction, or
    /// the limit passes. The updater signals nothing, so this asks.
    async fn settled_within_limit(&self) -> bool {
        let deadline = tokio::time::Instant::now() + self.settle_limit;
        loop {
            if self.settlement().await != Settlement::Pending {
                return true;
            }
            if tokio::time::Instant::now() + self.settle_interval > deadline {
                return false;
            }
            tokio::time::sleep(self.settle_interval).await;
        }
    }

    /// `macro-agent-runtime-update submit` with the bundle on stdin (so its
    /// URL stays out of argv), read as it streams.
    async fn submit(
        &self,
        bundle: &RuntimeBundle,
        progress: &UnboundedSender<RuntimeUpdateProgress>,
    ) -> std::io::Result<Run> {
        let mut child = tokio::process::Command::new(&self.updater)
            .arg("submit")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Its stderr repeats its reasons, and a failing tool's message
            // could quote the presigned URL.
            .stderr(Stdio::null())
            .spawn()?;
        let request = serde_json::to_vec(bundle)?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("the updater has no stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("the updater has no stdout"))?;
        let write = async move {
            stdin.write_all(&request).await?;
            stdin.shutdown().await
        };
        let (written, output) = tokio::join!(write, read_output(stdout, progress));
        // A run that exits before reading its request (as one that refuses
        // early may) closes stdin first: what it printed still counts.
        if let Err(error) = written {
            tracing::warn!(error = %error, "the runtime updater did not take the whole request");
        }
        // Even when reading fails, the run is waited for.
        let output = output.unwrap_or_else(|error| {
            tracing::warn!(error = %error, "the runtime updater's output could not be read");
            UpdaterOutput::default()
        });
        let status = child.wait().await?;
        Ok(Run {
            output,
            code: status.code(),
        })
    }
}

/// What the daemon keeps of the updater's output.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct UpdaterOutput {
    /// The runtime the update replaces, as the updater reported it: a
    /// bundle version, or `image`.
    pub from: Option<String>,
    /// Why it ended without applying, bounded.
    pub reason: Option<String>,
    /// Its terminal result, when that was its last line.
    pub result: Option<GuestRuntimeOutcome>,
}

/// Read the updater's output line by line as it streams, opening and
/// closing phase spans and sending progress as each line arrives.
pub(crate) async fn read_output(
    stdout: impl AsyncRead + Unpin,
    progress: &UnboundedSender<RuntimeUpdateProgress>,
) -> std::io::Result<UpdaterOutput> {
    let mut output = UpdaterOutput::default();
    let mut phases = Phases::default();
    // Lossy, so a line that isn't UTF-8 is one more unknown line.
    let mut reader = BufReader::new(stdout.take(OUTPUT_LIMIT));
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if reader.read_until(b'\n', &mut bytes).await? == 0 {
            break;
        }
        if bytes.last() == Some(&b'\n') {
            bytes.pop();
        }
        let line = String::from_utf8_lossy(&bytes);
        let parsed = updater_line(&line);
        // Only a last line counts as the result, as the harness read it.
        output.result = None;
        match parsed {
            UpdaterLine::PhaseStart(phase) => {
                phases.start(phase);
                let step = match phase {
                    RuntimePhase::DrainWait => Some(RuntimeUpdateProgress::Fenced {}),
                    RuntimePhase::RestartReady => Some(RuntimeUpdateProgress::Restarted {}),
                    _ => None,
                };
                // The receiver only goes away with the whole command.
                if let Some(step) = step {
                    let _ = progress.send(step);
                }
            }
            UpdaterLine::PhaseEnd(phase) => phases.end(phase),
            UpdaterLine::From(version) if output.from.is_none() => {
                tracing::Span::current().record("from_version", version);
                output.from = Some(version.to_owned());
                let _ = progress.send(RuntimeUpdateProgress::Replacing {
                    from: version.to_owned(),
                });
            }
            UpdaterLine::Reason(reason) if output.reason.is_none() => {
                output.reason = Some(reason.chars().take(REASON_LIMIT).collect());
            }
            UpdaterLine::Result(result) => output.result = Some(result),
            UpdaterLine::From(_) | UpdaterLine::Reason(_) | UpdaterLine::Other => {}
        }
    }
    phases.close(false);
    // The exit status arrives only once stdout is drained.
    let mut rest = reader.into_inner().into_inner();
    tokio::io::copy(&mut rest, &mut tokio::io::sink()).await?;
    Ok(output)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UpdaterLine<'a> {
    PhaseStart(RuntimePhase),
    PhaseEnd(RuntimePhase),
    From(&'a str),
    /// Why the update ended without applying.
    Reason(&'a str),
    Result(GuestRuntimeOutcome),
    Other,
}

/// `macro-agent-runtime-phase=<phase>:start|end`,
/// `macro-agent-runtime-from=<40 hex>|image`,
/// `macro-agent-runtime-reason=<text>` or `macro-agent-runtime-result=<code>`;
/// anything else is `Other`.
pub(crate) fn updater_line(line: &str) -> UpdaterLine<'_> {
    use nom::Parser;
    use nom::branch::alt;
    use nom::bytes::complete::{tag, take_while_m_n, take_while1};
    use nom::combinator::{eof, map_res, rest, value, verify};

    let phase = (
        tag("macro-agent-runtime-phase="),
        map_res(
            take_while1(|c: char| c.is_ascii_lowercase() || c == '_'),
            str::parse::<RuntimePhase>,
        ),
        tag(":"),
        alt((tag("start"), tag("end"))),
        eof,
    )
        .map(|(_, phase, _, mark, _)| {
            if mark == "start" {
                UpdaterLine::PhaseStart(phase)
            } else {
                UpdaterLine::PhaseEnd(phase)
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
        .map(|(_, version, _)| UpdaterLine::From(version));
    let reason = (
        tag("macro-agent-runtime-reason="),
        verify(rest, |text: &str| !text.is_empty()),
    )
        .map(|(_, text)| UpdaterLine::Reason(text));
    // The updater's exit codes; 4 (another transaction) is never printed.
    let result = (
        tag("macro-agent-runtime-result="),
        alt((
            value(GuestRuntimeOutcome::Applied, tag("0")),
            value(GuestRuntimeOutcome::Refused, tag("1")),
            value(GuestRuntimeOutcome::RolledBack, tag("2")),
            value(GuestRuntimeOutcome::RollbackFailed, tag("3")),
            value(GuestRuntimeOutcome::Busy, tag("5")),
            value(GuestRuntimeOutcome::Incompatible, tag("6")),
        )),
        eof,
    )
        .map(|(_, result, _)| UpdaterLine::Result(result));
    let parsed: nom::IResult<&str, UpdaterLine<'_>> =
        alt((phase, from, reason, result)).parse(line);
    parsed
        .map(|(_, parsed)| parsed)
        .unwrap_or(UpdaterLine::Other)
}

/// The phase span open under the command's span. It closes when its end
/// arrives, as `completed = false` when the next phase starts or the
/// output ends first.
#[derive(Default)]
struct Phases {
    open: Option<(RuntimePhase, tracing::Span)>,
}

impl Phases {
    fn start(&mut self, phase: RuntimePhase) {
        self.close(false);
        macro_rules! phase_span {
            ($name:literal) => {
                tracing::info_span!($name, completed = tracing::field::Empty)
            };
        }
        let span = match phase {
            RuntimePhase::Download => phase_span!("teammates.guest.runtime.download"),
            RuntimePhase::Digest => phase_span!("teammates.guest.runtime.digest"),
            RuntimePhase::Extract => phase_span!("teammates.guest.runtime.extract"),
            RuntimePhase::DrainWait => phase_span!("teammates.guest.runtime.drain_wait"),
            RuntimePhase::Switch => phase_span!("teammates.guest.runtime.switch"),
            RuntimePhase::RestartReady => phase_span!("teammates.guest.runtime.restart_ready"),
            RuntimePhase::Rollback => phase_span!("teammates.guest.runtime.rollback"),
        };
        self.open = Some((phase, span));
    }

    fn end(&mut self, phase: RuntimePhase) {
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
