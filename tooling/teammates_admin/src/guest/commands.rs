//! The commands the harness sends, across connections: each envelope id runs
//! once (a repeat gets the running command's latest progress or its
//! outcome), one runtime install or update runs at a time (a second is
//! answered busy), and every outcome is kept under the state directory until
//! the harness acks it, replayed after each hello until then. Commands run
//! on their own tasks, so one outlives the connection it arrived on.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use teammate_guest_protocol::browser::BrowserCommand;
use teammate_guest_protocol::command::{
    AgentCommand, AgentOutcome, Capability, ClipboardCommand, ClipboardOutcome, GuestArea,
    GuestCommand, GuestOutcome, HomeCommand, HomeOutcome, RuntimeCommand, RuntimeOutcome,
    ScreenCommand, ScreenOutcome,
};
use teammate_guest_protocol::frame::{Envelope, GuestFrame, Progress};
use teammate_guest_protocol::runtime::{GuestRuntimeOutcome, RuntimeBundle, RuntimeRefusal};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::{Duration, Instant};
use tokio_util::task::TaskTracker;
use tracing::Instrument as _;
use uuid::Uuid;

use super::agent::AgentEnvironment;
use super::agent_home::AgentHome;
use super::browser::{BrowserNetwork, Events};
use super::runtime::RuntimeTransaction;
use super::state::StateDirectory;
use super::telemetry::adopt_remote_parent;

#[cfg(test)]
pub(super) mod test;

/// The commands this guest serves, as its hello lists them.
pub(crate) const CAPABILITIES: [Capability; 12] = [
    Capability::AgentDeliver,
    Capability::AgentRemove,
    Capability::RuntimeInstall,
    Capability::RuntimeUpdate,
    Capability::RuntimeStatus,
    Capability::HomeRebuild,
    Capability::ScreenTake,
    Capability::ScreenRelease,
    Capability::ScreenIdentify,
    Capability::ClipboardCheck,
    Capability::BrowserLease,
    Capability::BrowserNone,
];

/// A connection's handle on [`Commands`], from [`Commands::attach`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attachment(u64);

pub(crate) struct Commands<Transaction> {
    transaction: Transaction,
    agent: Arc<AgentEnvironment>,
    home: Arc<AgentHome>,
    browser: BrowserNetwork,
    /// What the guest reports unasked, on whichever connection is up.
    events: Arc<Events>,
    state: StateDirectory,
    inner: Mutex<Inner>,
    tracker: TaskTracker,
}

#[derive(Default)]
struct Inner {
    /// The connection frames go to, if one is up.
    connection: Option<(Attachment, UnboundedSender<GuestFrame>)>,
    attachments: u64,
    commands: HashMap<Uuid, Entry>,
    /// Acked ids, so a late repeat never runs one again.
    acked: HashSet<Uuid>,
}

enum Entry {
    Running {
        area: GuestArea,
        long: bool,
        progress: Option<Progress>,
    },
    Finished(GuestOutcome),
}

impl Inner {
    fn send(&self, frame: GuestFrame) {
        // A connection that just went down replays the outcome on the next.
        if let Some((_, connection)) = &self.connection {
            let _ = connection.send(frame);
        }
    }
}

impl<Transaction: RuntimeTransaction> Commands<Transaction> {
    /// Commands over `state`, with the outcomes an earlier run left unacked.
    /// `events` is the queue `browser` reports into.
    pub fn new(
        transaction: Transaction,
        agent: AgentEnvironment,
        home: AgentHome,
        browser: BrowserNetwork,
        events: Arc<Events>,
        state: StateDirectory,
    ) -> Self {
        let commands = state
            .load_outcomes()
            .inspect_err(|error| tracing::error!(error = %error, "stored outcomes are unreadable"))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, outcome)| (id, Entry::Finished(outcome)))
            .collect();
        Self {
            transaction,
            agent: Arc::new(agent),
            home: Arc::new(home),
            browser,
            events,
            state,
            inner: Mutex::new(Inner {
                commands,
                ..Inner::default()
            }),
            tracker: TaskTracker::new(),
        }
    }

    pub fn transaction(&self) -> &Transaction {
        &self.transaction
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding it leaves plain data, still consistent.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Send frames to `connection` from now on, starting with every unacked
    /// outcome and each running command's latest progress. Call it right
    /// after the hello.
    pub fn attach(&self, connection: UnboundedSender<GuestFrame>) -> Attachment {
        let mut inner = self.inner();
        inner.attachments += 1;
        let attachment = Attachment(inner.attachments);
        let mut frames: Vec<_> = inner
            .commands
            .iter()
            .filter_map(|(id, entry)| match entry {
                Entry::Finished(outcome) => Some(GuestFrame::Outcome {
                    id: *id,
                    outcome: outcome.clone(),
                }),
                Entry::Running {
                    progress: Some(progress),
                    ..
                } => Some(GuestFrame::Progress {
                    id: *id,
                    progress: progress.clone(),
                }),
                Entry::Running { progress: None, .. } => None,
            })
            .collect();
        frames.sort_by_key(|frame| match frame {
            GuestFrame::Outcome { id, .. } | GuestFrame::Progress { id, .. } => Some(*id),
            GuestFrame::Hello { .. } | GuestFrame::Event { .. } => None,
        });
        for frame in frames {
            let _ = connection.send(frame);
        }
        self.events.attach(attachment.0, connection.clone());
        inner.connection = Some((attachment, connection));
        attachment
    }

    /// Stop sending to the connection `attachment` names, unless a newer
    /// one replaced it.
    pub fn detach(&self, attachment: Attachment) {
        let mut inner = self.inner();
        if inner
            .connection
            .as_ref()
            .is_some_and(|(current, _)| *current == attachment)
        {
            inner.connection = None;
        }
        self.events.detach(attachment.0);
    }

    /// The harness recorded `id`'s outcome: stop replaying it.
    pub fn ack(&self, id: Uuid) {
        {
            let mut inner = self.inner();
            match inner.commands.get(&id) {
                Some(Entry::Finished(_)) => {}
                Some(Entry::Running { .. }) => {
                    tracing::warn!(command_id = %id, "the harness acked a command still running");
                    return;
                }
                None => {
                    tracing::warn!(command_id = %id, "the harness acked an outcome this guest doesn't hold");
                    return;
                }
            }
            inner.commands.remove(&id);
            inner.acked.insert(id);
        }
        if let Err(error) = self.state.remove_outcome(id) {
            tracing::error!(command_id = %id, error = %error, "an acked outcome could not be removed");
        }
    }

    /// Take a command: run it once, or answer a repeat.
    pub fn receive(self: &Arc<Self>, envelope: Envelope) {
        let received = Instant::now();
        let id = envelope.id;
        let deadline = Duration::from_millis(envelope.deadline_ms);
        let area = GuestArea::from(&envelope.command);
        let long = envelope.command.long();

        let busy = {
            let mut inner = self.inner();
            if inner.acked.contains(&id) {
                tracing::warn!(command_id = %id, "the harness repeated a command it acked");
                return;
            }
            match inner.commands.get(&id) {
                Some(Entry::Running { progress, .. }) => {
                    if let Some(progress) = progress.clone() {
                        inner.send(GuestFrame::Progress { id, progress });
                    }
                    return;
                }
                Some(Entry::Finished(outcome)) => {
                    let outcome = outcome.clone();
                    inner.send(GuestFrame::Outcome { id, outcome });
                    return;
                }
                None => {}
            }
            if !CAPABILITIES.contains(&envelope.command.capability()) {
                tracing::warn!(
                    command_id = %id,
                    capability = ?envelope.command.capability(),
                    "the harness sent a command this guest doesn't serve"
                );
                return;
            }
            let busy = long
                && inner.commands.values().any(|entry| {
                    matches!(entry, Entry::Running { area: running, long: true, .. } if *running == area)
                });
            inner.commands.insert(
                id,
                Entry::Running {
                    area,
                    long: long && !busy,
                    progress: None,
                },
            );
            busy
        };

        let commands = Arc::clone(self);
        let traceparent = envelope.traceparent.as_deref();
        match envelope.command {
            GuestCommand::Runtime(RuntimeCommand::Update { bundle }) => {
                let span = tracing::info_span!(
                    "teammates.guest.runtime.update",
                    command_id = %id,
                    deadline_ms = envelope.deadline_ms,
                    to_version = tracing::field::Empty,
                    from_version = tracing::field::Empty,
                    outcome = tracing::field::Empty,
                    reason = tracing::field::Empty,
                    interrupted = tracing::field::Empty,
                    deadline_passed = tracing::field::Empty,
                );
                adopt_remote_parent(&span, traceparent);
                let run = async move {
                    let outcome = if busy {
                        RuntimeOutcome::Busy {}
                    } else {
                        commands.update(id, &bundle).await
                    };
                    commands.finish(id, GuestOutcome::Runtime(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Runtime(RuntimeCommand::Install { bundle }) => {
                let span = tracing::info_span!(
                    "teammates.guest.runtime.install",
                    command_id = %id,
                    deadline_ms = envelope.deadline_ms,
                    to_version = tracing::field::Empty,
                    outcome = tracing::field::Empty,
                    reason = tracing::field::Empty,
                    deadline_passed = tracing::field::Empty,
                );
                adopt_remote_parent(&span, traceparent);
                let run = async move {
                    let outcome = if busy {
                        RuntimeOutcome::Busy {}
                    } else {
                        commands.install(&bundle).await
                    };
                    commands.finish(id, GuestOutcome::Runtime(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Runtime(RuntimeCommand::Status {}) => {
                let span = tracing::info_span!(
                    "teammates.guest.runtime.status",
                    command_id = %id,
                    version = tracing::field::Empty,
                    outcome = tracing::field::Empty,
                    deadline_passed = tracing::field::Empty,
                );
                adopt_remote_parent(&span, traceparent);
                let _entered = span.enter();
                let version = self.transaction.selected();
                if let Some(version) = &version {
                    span.record("version", version.as_str());
                }
                let outcome = GuestOutcome::Runtime(RuntimeOutcome::Selected { version });
                commands.finish(id, outcome, received, deadline);
            }
            GuestCommand::Agent(command) => {
                let span = match &command {
                    AgentCommand::Deliver { environment } => tracing::info_span!(
                        "teammates.guest.agent.deliver",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        variables = environment.0.len(),
                        environment_change = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                    AgentCommand::Remove {} => tracing::info_span!(
                        "teammates.guest.agent.remove",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                };
                adopt_remote_parent(&span, traceparent);
                let agent = Arc::clone(&self.agent);
                let browser = self.browser.clone();
                let setup_trace = envelope.traceparent.clone();
                let run = async move {
                    // Files and `systemctl stop` block: off the runtime, in
                    // the command's span.
                    let span = tracing::Span::current();
                    let outcome = tokio::task::spawn_blocking(move || {
                        span.in_scope(|| {
                            let outcome = agent.run(&command);
                            if outcome == (AgentOutcome::Delivered {}) {
                                agent.record_setup_trace(setup_trace.as_deref());
                            }
                            outcome
                        })
                    })
                    .await
                    .unwrap_or_else(|error| {
                        tracing::error!(error = %error, "the agent command panicked");
                        AgentOutcome::Failed {}
                    });
                    // No agent, no browser network: gost stops and nothing
                    // is published, so the browser runs plain.
                    if outcome == (AgentOutcome::Removed {}) {
                        browser.drop_lease().await;
                    }
                    commands.finish(id, GuestOutcome::Agent(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Home(HomeCommand::Rebuild {}) => {
                let span = tracing::info_span!(
                    "teammates.guest.home.rebuild",
                    command_id = %id,
                    deadline_ms = envelope.deadline_ms,
                    status_before = tracing::field::Empty,
                    status_after = tracing::field::Empty,
                    outcome = tracing::field::Empty,
                    deadline_passed = tracing::field::Empty,
                );
                adopt_remote_parent(&span, traceparent);
                let home = Arc::clone(&self.home);
                let run = async move {
                    let outcome = if busy {
                        HomeOutcome::Busy {}
                    } else {
                        blocking(move || home.rebuild(), HomeOutcome::Failed {}).await
                    };
                    commands.finish(id, GuestOutcome::Home(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Screen(command) => {
                let span = match &command {
                    ScreenCommand::Take { .. } => tracing::info_span!(
                        "teammates.guest.screen.take",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        drive_id = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                    ScreenCommand::Release { .. } => tracing::info_span!(
                        "teammates.guest.screen.release",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        drive_id = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                    ScreenCommand::Identify { .. } => tracing::info_span!(
                        "teammates.guest.screen.identify",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        harness_id = tracing::field::Empty,
                        changed = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                };
                adopt_remote_parent(&span, traceparent);
                let home = Arc::clone(&self.home);
                let run = async move {
                    let outcome =
                        blocking(move || home.screen(&command), ScreenOutcome::Failed {}).await;
                    commands.finish(id, GuestOutcome::Screen(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Browser(command) => {
                let span = match &command {
                    BrowserCommand::Lease { .. } => tracing::info_span!(
                        "teammates.guest.browser.lease",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        proxy_id = tracing::field::Empty,
                        generation = tracing::field::Empty,
                        valid_for_ms = tracing::field::Empty,
                        renewal = tracing::field::Empty,
                        reason = tracing::field::Empty,
                        failure = tracing::field::Empty,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                    BrowserCommand::None {} => tracing::info_span!(
                        "teammates.guest.browser.none",
                        command_id = %id,
                        deadline_ms = envelope.deadline_ms,
                        outcome = tracing::field::Empty,
                        deadline_passed = tracing::field::Empty,
                    ),
                };
                adopt_remote_parent(&span, traceparent);
                let browser = self.browser.clone();
                let run = async move {
                    let outcome = browser.run(command).await;
                    commands.finish(id, GuestOutcome::Browser(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
            GuestCommand::Clipboard(ClipboardCommand::Check {}) => {
                let span = tracing::info_span!(
                    "teammates.guest.clipboard.check",
                    command_id = %id,
                    deadline_ms = envelope.deadline_ms,
                    marks = tracing::field::Empty,
                    outcome = tracing::field::Empty,
                    deadline_passed = tracing::field::Empty,
                );
                adopt_remote_parent(&span, traceparent);
                let home = Arc::clone(&self.home);
                let run = async move {
                    let outcome =
                        blocking(move || home.clipboard(), ClipboardOutcome::Failed {}).await;
                    commands.finish(id, GuestOutcome::Clipboard(outcome), received, deadline);
                };
                self.tracker.spawn(run.instrument(span));
            }
        }
    }

    /// Run an update, forwarding its steps as progress.
    async fn update(&self, id: Uuid, bundle: &RuntimeBundle) -> RuntimeOutcome {
        if let Err(refused) = checked(bundle) {
            return refused;
        }

        let (steps, mut reported) = unbounded_channel();
        let forward = async {
            while let Some(step) = reported.recv().await {
                self.progress(id, Progress::Runtime(step));
            }
        };
        let (outcome, ()) = tokio::join!(self.transaction.update(bundle, steps), forward);
        outcome
    }

    /// Install a computer's first runtime.
    async fn install(&self, bundle: &RuntimeBundle) -> RuntimeOutcome {
        if let Err(refused) = checked(bundle) {
            return refused;
        }
        self.transaction.install(bundle).await
    }

    fn progress(&self, id: Uuid, progress: Progress) {
        let mut inner = self.inner();
        if let Some(Entry::Running {
            progress: latest, ..
        }) = inner.commands.get_mut(&id)
        {
            *latest = Some(progress.clone());
        }
        inner.send(GuestFrame::Progress { id, progress });
    }

    /// Keep `outcome` until acked, then send it. Past its deadline it is
    /// reported all the same: the harness's wait is what times out.
    fn finish(&self, id: Uuid, outcome: GuestOutcome, received: Instant, deadline: Duration) {
        let span = tracing::Span::current();
        span.record("outcome", tracing::field::debug(&outcome));
        span.record("deadline_passed", received.elapsed() > deadline);
        // Unstored, it is still replayed until this process exits.
        if let Err(error) = self.state.store_outcome(id, &outcome) {
            tracing::error!(command_id = %id, error = %error, "an outcome could not be stored");
        }
        let mut inner = self.inner();
        inner.commands.insert(id, Entry::Finished(outcome.clone()));
        inner.send(GuestFrame::Outcome { id, outcome });
    }
}

/// Run `work` off the runtime, in the current span; `panicked` if it panics.
async fn blocking<Outcome: Send + 'static>(
    work: impl FnOnce() -> Outcome + Send + 'static,
    panicked: Outcome,
) -> Outcome {
    let span = tracing::Span::current();
    tokio::task::spawn_blocking(move || span.in_scope(work))
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "a command panicked");
            panicked
        })
}

/// A well-formed bundle request, recorded on the command's span, or the
/// outcome for one that isn't.
fn checked(bundle: &RuntimeBundle) -> Result<(), RuntimeOutcome> {
    let span = tracing::Span::current();
    if !bundle.well_formed() {
        let reason = RuntimeRefusal::MalformedRequest;
        span.record("reason", <&str>::from(reason));
        return Err(RuntimeOutcome::Finished {
            result: GuestRuntimeOutcome::Refused { reason },
            from: None,
        });
    }
    span.record("to_version", bundle.version.as_str());
    Ok(())
}
