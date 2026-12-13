//! The serving core, packaged so it can be started, stopped, and restarted.
//!
//! The control panel owns exactly one of these, restarting it when the
//! credential changes (a re-pair) and stopping it when the harness is
//! removed - which is what makes the TUI and the daemon one process.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use crate::adopted::AdoptedSessionManager;
use crate::clients::acp_process::RunningAgent;
use crate::clients::agent_session::HarnessApi;
use crate::clients::stream::{
    CredentialsRefused, EventStreamClient, StreamNext, StreamStalled, StreamStartTimeout,
};
use crate::config::{Config, HarnessCredentials, MacroApi};
use crate::dispatch::Dispatcher;
use crate::harness::{HandoffSender, Handoffs};
use crate::retry_delay::RetryDelays;
use crate::runtime::Runtime;
use crate::telemetry::operational::{OperationalLogs, Record, StreamReason};
use crate::trigger::{TriggerEvent, handle_event, trigger_filters};
use crate::turns::ActiveTurns;

mod health;
mod position;
#[cfg(test)]
mod test;

pub use health::TriggerStreamHealth;
use position::StreamPosition;

/// How often the bound-agent set is re-read without being told it changed.
/// The service says when it binds an agent on connect
/// (`ToRuntimeMessage::AgentsChanged`); this catches every other binding and
/// services too old to say. A trigger sent before the stream covers a new
/// agent is replayed from the cursor once it does, so this bounds how long
/// such a trigger waits, not whether it arrives.
const BOUND_AGENT_REFRESH: Duration = Duration::from_secs(10);

/// How often a held runtime connection is compared with what the service says.
const PRESENCE_CHECK_EVERY: Duration = Duration::from_secs(60);

/// A running serving core: SSE listener, harness bridge.
pub struct Daemon {
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<rootcause::Result<()>>,
    turns: ActiveTurns,
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "agents are handed off only on Unix")
    )]
    handoff: HandoffSender,
    runtime_connected: watch::Receiver<bool>,
    trigger_stream: watch::Receiver<TriggerStreamHealth>,
    _presence_watch: AbortOnDropHandle<()>,
    logs: OperationalLogs,
    adopted_sessions: Arc<AdoptedSessionManager>,
    harness_api: HarnessApi,
    macro_api: MacroApi,
    mcp_ipc: Option<crate::mcp_server::ipc::IpcServer>,
}

/// The agent a previous macrod process image handed over, ready to relay.
#[cfg(unix)]
pub type InheritedAgent = crate::handoff::HandedOffAgent;
#[cfg(not(unix))]
pub type InheritedAgent = std::convert::Infallible;

/// The folders this daemon opens sessions in: its workspace, the worktrees
/// it creates for native Herdr sessions, and on a Macro computer the managed
/// workspace name the service uses for it.
fn runtime_guard(
    config: &Config,
    #[cfg(unix)] workspaces: Option<&crate::herdr::repositories::Workspaces>,
    computer: bool,
) -> crate::guard::RuntimeGuard {
    let guard = crate::guard::RuntimeGuard::new(&config.workspace.path);
    #[cfg(unix)]
    let guard = match workspaces {
        Some(workspaces) => guard.with_root(workspaces.worktrees()),
        None => guard,
    };
    if computer { guard.on_computer() } else { guard }
}

/// How long a handoff may take before macrod gives up on keeping the agent.
#[cfg(unix)]
const HANDOFF_TIMEOUT: Duration = Duration::from_secs(30);

impl Daemon {
    /// Connect the runtime and listen for agent triggers in background tasks.
    ///
    /// Returns once the client is built; the serving itself runs until
    /// [`Daemon::stop`] or the task fails.
    pub async fn start(
        mut config: Config,
        credentials: HarnessCredentials,
        config_path: &Path,
        inherited: Option<InheritedAgent>,
    ) -> rootcause::Result<Self> {
        let cancel = CancellationToken::new();
        let client = EventStreamClient::new(&config.macro_api, &credentials);
        let api = HarnessApi::new(&config.macro_api, &credentials);
        let harness_api = api.clone();
        let macro_api = config.macro_api.clone();
        let adopted_sessions =
            AdoptedSessionManager::for_daemon(credentials.harness_id, config_path);

        #[cfg(unix)]
        let herdr = start_herdr(&mut config, &credentials);
        #[cfg(unix)]
        let tap = herdr
            .as_ref()
            .map(|hub| std::sync::Arc::new(hub.tap()) as crate::harness::LineTap);
        #[cfg(not(unix))]
        let tap = None;

        #[cfg(unix)]
        let workspaces = if let Some(harness) = config.harness.as_mut()
            && crate::herdr::drives_herdr(harness)
        {
            let root = crate::herdr::instance_directory(credentials.harness_id)?;
            crate::herdr::HerdrSession::detect()?
                .ok_or_else(|| rootcause::report!("start macrod inside a Herdr pane"))?;
            crate::herdr::configure_launch(harness, &config.herdr, &root);
            Some(crate::herdr::repositories::Workspaces::new(
                config.workspace.path.clone(),
                config.herdr.storage_path.clone().unwrap_or(root),
            ))
        } else {
            None
        };

        let turns = ActiveTurns::default();
        let adopted = adopt(inherited, &turns);
        let (handoffs, handoff) = Handoffs::channel();
        let computer = crate::computer::is_macro_computer().then(|| {
            std::sync::Arc::new(crate::computer::Computer::new(
                &config.macro_api,
                &config.workspace.path,
            ))
        });
        let guard = runtime_guard(
            &config,
            #[cfg(unix)]
            workspaces.as_ref(),
            computer.is_some(),
        );
        // Taken before the runtime dials: connecting can bind an agent and
        // let someone ask it for a session, and the stream must replay that
        // request however late it opens. This floor is this machine's clock,
        // compared with the service's event ids: a clock ahead of the
        // service's by more than the seconds between starting and the first
        // request would skip that request, and one behind by as much would
        // replay events from just before the start that a previous macrod
        // may have handled. Every later open resumes from a service id, and
        // `StreamPosition` drops repeats within this process.
        let mut position = StreamPosition::new(std::time::SystemTime::now());
        let runtime = Runtime::start(
            &config.macro_api,
            &credentials,
            config.harness.clone(),
            &config.workspace.path,
            guard,
            tap,
            turns.clone(),
            adopted,
            handoffs,
            computer,
            Arc::clone(&adopted_sessions),
        );
        let runtime_connected = runtime.connection_state();
        let agents_changed = runtime.agents_changed();
        let presence_watch = AbortOnDropHandle::new(tokio::spawn(watch_presence(
            EventStreamClient::new(&config.macro_api, &credentials),
            runtime_connected.clone(),
        )));
        let executor = Dispatcher::new(api, runtime, config.workspace.clone());
        #[cfg(unix)]
        let executor = executor.with_workspaces(workspaces);
        #[cfg(unix)]
        let executor = match herdr {
            Some(hub) => executor.with_herdr(hub),
            None => executor,
        };

        tracing::info!(
            api = %config.macro_api.api_url,
            storage = %config.macro_api.storage_url,
            harness_id = %credentials.harness_id,
            harness = config
                .harness
                .as_ref()
                .map_or("none (remote-control only)", |harness| harness.command.as_str()),
            workspace = %config.workspace.path.display(),
            "daemon listening for agent triggers over SSE"
        );

        let logs = OperationalLogs::start(&config.macro_api, &credentials);
        let stream_logs = logs.clone();
        let shutdown = cancel.clone();
        let (health, trigger_stream) = watch::channel(TriggerStreamHealth::Connecting);
        let task = tokio::spawn(async move {
            let mut delays = reconnect_delays();
            let mut attempt: u32 = 0;
            loop {
                if shutdown.is_cancelled() {
                    return Ok(());
                }
                match serve_once(
                    &client,
                    &executor,
                    &shutdown,
                    &agents_changed,
                    &mut position,
                    &health,
                    &stream_logs,
                )
                .await
                {
                    ServeOutcome::Stopped => return Ok(()),
                    ServeOutcome::Idle => {
                        delays.reset();
                        attempt = 0;
                        health.send_if_modified(TriggerStreamHealth::reopening);
                    }
                    ServeOutcome::Ended { error, lasted } => {
                        tracing::warn!(error = ?error, "event stream ended; reconnecting");
                        let delay = reconnect_delay(lasted, &mut delays, &mut attempt);
                        stream_logs.record(stream_reconnect(&error, attempt, delay));
                        health.send_replace(TriggerStreamHealth::Reconnecting {
                            attempt,
                            last_error: error.to_string(),
                        });
                        tokio::select! {
                            () = shutdown.cancelled() => return Ok(()),
                            () = tokio::time::sleep(delay) => {}
                        }
                    }
                }
            }
        });

        let mcp_ipc = if crate::computer::is_macro_computer() {
            None
        } else if let Some((profile_name, socket)) =
            crate::mcp_server::ipc_endpoint_for_config(config_path)
        {
            let ipc_state = crate::mcp_server::ipc::DaemonIpcState::new(
                profile_name,
                Arc::clone(&adopted_sessions),
                harness_api.clone(),
                macro_api.clone(),
            );
            match crate::mcp_server::ipc::IpcServer::bind(socket.clone(), ipc_state) {
                Ok(server) => Some(server),
                Err(error) => {
                    tracing::warn!(
                        error = ?error,
                        socket = %socket,
                        "could not bind local MCP IPC server; `/macro-rc` will be unavailable for this daemon"
                    );
                    None
                }
            }
        } else {
            None
        };

        Ok(Self {
            cancel,
            task,
            turns,
            handoff,
            runtime_connected,
            trigger_stream,
            _presence_watch: presence_watch,
            logs,
            adopted_sessions,
            harness_api,
            macro_api,
            mcp_ipc,
        })
    }

    pub(crate) fn operational_logs(&self) -> &OperationalLogs {
        &self.logs
    }

    /// The in-process manager for locally adopted sessions multiplexed over
    /// this daemon's runtime connection (Wave 2A local IPC hook).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wired to the Wave 2A local IPC server")
    )]
    pub(crate) fn adopted_sessions(&self) -> Arc<AdoptedSessionManager> {
        Arc::clone(&self.adopted_sessions)
    }

    /// Cloneable HTTP client holding `MacroApi` + `HarnessCredentials` so Wave
    /// 2A's IPC server can create Macro sessions without reconstructing auth.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wired to the Wave 2A local IPC server")
    )]
    pub(crate) fn harness_api(&self) -> HarnessApi {
        self.harness_api.clone()
    }

    /// Macro deployment URLs for building `{web_url}/agent/{session_id}` links.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wired to the Wave 2A local IPC server")
    )]
    pub(crate) fn macro_api(&self) -> &MacroApi {
        &self.macro_api
    }

    /// Watch receiver for gateway connectivity so Wave 2A can await readiness
    /// briefly after auto-starting `macrod service --ignore-stdin-eof`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wired to the Wave 2A local IPC server")
    )]
    pub(crate) fn runtime_connected_watch(&self) -> watch::Receiver<bool> {
        self.runtime_connected.clone()
    }

    /// What the agent-trigger stream is doing, updated as it changes.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the control panel's health display reads it next")
    )]
    pub fn trigger_stream_health(&self) -> watch::Receiver<TriggerStreamHealth> {
        self.trigger_stream.clone()
    }

    /// Whether this daemon currently holds a runtime connection.
    pub fn runtime_connected(&self) -> bool {
        *self.runtime_connected.borrow()
    }

    /// Whether the serving task is still alive.
    pub fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    /// Whether no agent turn is running.
    pub fn is_idle(&self) -> bool {
        self.turns.is_idle()
    }

    #[cfg(unix)]
    pub(crate) fn active_prompt_count(&self) -> usize {
        self.turns.active_count()
    }

    /// Stop serving but keep the agent process running, handing it back so
    /// the next process image can relay it. `None` when no agent is running
    /// or it could not be detached in time; the agent is then stopped.
    #[cfg(unix)]
    pub async fn hand_off(self) -> Option<InheritedAgent> {
        let (reply, handed) = tokio::sync::oneshot::channel();
        let asked = self.handoff.sender.send(reply).await.is_ok();
        let agent = if asked {
            tokio::time::timeout(HANDOFF_TIMEOUT, handed)
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
        } else {
            None
        };
        self.stop().await;
        agent
    }

    /// Local MCP IPC socket path when bound.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "inspected by integration tests")
    )]
    pub(crate) fn mcp_ipc_socket(&self) -> Option<&macrod_core::domain::SocketPath> {
        self.mcp_ipc
            .as_ref()
            .map(crate::mcp_server::ipc::IpcServer::socket_path)
    }

    #[cfg(test)]
    pub(crate) fn add_test_mcp_transcript_root(&self, root: std::path::PathBuf) {
        if let Some(ipc) = &self.mcp_ipc {
            ipc.add_test_transcript_root(root);
        }
    }

    /// Stop serving without waiting for an in-flight network request or trigger.
    ///
    /// Dropping the dispatcher also stops its runtime supervisor, WebSocket,
    /// and harness process, including when the daemon is restarted to re-pair.
    pub async fn stop(self) {
        drop(self.mcp_ipc);
        self.cancel.cancel();
        self.adopted_sessions.shutdown();
        self.task.abort();
        let _ = self.task.await;
        tracing::info!("daemon stopped");
    }
}

/// Compare a held runtime connection with what the service reports.
///
/// The service reading this harness as offline makes the app treat its agents as
/// unavailable, and nothing else on this machine would notice: the socket is
/// healthy. Warns once per disagreement; the check itself lets the service log
/// each one for its monitor.
async fn watch_presence(client: EventStreamClient, mut runtime: watch::Receiver<bool>) {
    let mut ticker = tokio::time::interval(PRESENCE_CHECK_EVERY);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut disagreeing = false;
    loop {
        ticker.tick().await;

        if !runtime_held_since_last_look(&mut runtime) {
            disagreeing = false;
            continue;
        }

        match client.service_reports_connected().await {
            Ok(false) if !disagreeing => {
                disagreeing = true;
                tracing::warn!("macrod holds a runtime connection the service reports as offline");
            }
            Ok(true) if disagreeing => {
                disagreeing = false;
                tracing::info!("the service reports this harness connected again");
            }
            Ok(_) => {}
            Err(error) => tracing::debug!(error = %error, "could not check harness presence"),
        }
    }
}

/// Whether the runtime has stayed connected since this was last asked. A fresh
/// dial does not count yet: the service's record of it may still be landing.
fn runtime_held_since_last_look(runtime: &mut watch::Receiver<bool>) -> bool {
    let redialed = runtime.has_changed().unwrap_or(true);
    let connected = *runtime.borrow_and_update();
    connected && !redialed
}

/// Relay an inherited agent instead of spawning one, continuing its turns.
#[cfg(unix)]
fn adopt(inherited: Option<InheritedAgent>, turns: &ActiveTurns) -> Option<RunningAgent> {
    let agent = inherited?;
    match RunningAgent::adopt(agent, turns) {
        Ok(agent) => Some(agent),
        Err(error) => {
            tracing::warn!(error = %error, "could not relay the inherited agent; starting a new one");
            None
        }
    }
}

#[cfg(not(unix))]
fn adopt(inherited: Option<InheritedAgent>, _turns: &ActiveTurns) -> Option<RunningAgent> {
    inherited.map(|never| match never {})
}

/// Inside herdr, the directory macrod was started from is the repository
/// every session works in, and each session gets a herdr window.
#[cfg(unix)]
fn start_herdr(config: &mut Config, credentials: &HarnessCredentials) -> Option<crate::herdr::Hub> {
    use crate::herdr::HcBinMissing;
    let herdr = crate::herdr::HerdrSession::detect();
    let drives_herdr = config
        .harness
        .as_ref()
        .is_some_and(crate::herdr::drives_herdr);
    // A herdr-core terminal without `HC_BIN` is still inside herdr: only its
    // windows are lost.
    if !drives_herdr && !matches!(herdr, Ok(None)) {
        match std::env::current_dir() {
            Ok(cwd) => config.workspace.path = cwd,
            Err(error) => tracing::warn!(error = %error, "could not read the working directory"),
        }
    }
    let herdr = match herdr {
        Ok(herdr) => herdr?,
        // A `macrod herdr-acp` harness fails startup with this error itself.
        Err(HcBinMissing) if drives_herdr => return None,
        Err(error) => {
            tracing::error!(error = %error, "herdr-core detected but its windows cannot open");
            return None;
        }
    };
    if drives_herdr {
        tracing::info!("herdr detected; the harness opens a herdr window per session");
        return None;
    }
    let api = HarnessApi::new(&config.macro_api, credentials);
    match crate::herdr::Hub::start(
        &herdr,
        api,
        &config.workspace.path,
        &config.macro_api.web_url,
    ) {
        Ok(hub) => Some(hub),
        Err(error) => {
            tracing::warn!(error = %error, "herdr detected but its window socket could not start");
            None
        }
    }
}

/// The event stream's reconnect delays: 250 ms, doubling to 30 s.
fn stream_reconnect(error: &rootcause::Report, attempt: u32, delay: Duration) -> Record {
    let reason = if error
        .downcast_current_context::<StreamStartTimeout>()
        .is_some()
    {
        StreamReason::StartTimeout
    } else if error.downcast_current_context::<StreamStalled>().is_some() {
        StreamReason::Stalled
    } else if error
        .downcast_current_context::<CredentialsRefused>()
        .is_some()
    {
        StreamReason::CredentialsRefused
    } else {
        StreamReason::Disconnected
    };
    Record::StreamReconnect {
        reason,
        attempt: attempt.min(1_000_000),
        backoff_ms: crate::telemetry::operational::bounded_millis(crate::trigger::millis(delay))
            .min(3_600_000),
    }
}

fn reconnect_delays() -> RetryDelays {
    RetryDelays::new(Duration::from_millis(250), Duration::from_secs(30))
}

/// A stream open this long was healthy: it reopens at the first delay, so a
/// stall reopens within the service's two-minute replay retention. One that
/// ends sooner (the service closing it at once, say on a failed access
/// check) keeps backing off.
const HEALTHY_STREAM: Duration = Duration::from_secs(10);

/// The delay before reopening a stream that was open for `lasted` (`None`
/// when it never opened), counting `attempt` from 1 since the last healthy
/// stream.
fn reconnect_delay(
    lasted: Option<Duration>,
    delays: &mut RetryDelays,
    attempt: &mut u32,
) -> Duration {
    if lasted.is_some_and(|lasted| lasted >= HEALTHY_STREAM) {
        delays.reset();
        *attempt = 0;
    }
    *attempt = attempt.saturating_add(1);
    delays.next_delay()
}

enum ServeOutcome {
    Stopped,
    Idle,
    Ended {
        error: rootcause::Report,
        /// How long the stream was open, `None` when it never opened.
        lasted: Option<Duration>,
    },
}

/// Open the stream (or wait for bound agents) until it ends or is cancelled.
///
/// The stream resumes after `position`'s cursor, which advances past every
/// event it delivers, so reopening it for a changed agent set or after an
/// error replays what was published in between; `position` drops repeats.
/// A stream from a service that heartbeats ends as stalled after missed
/// heartbeats (`EventStream::next_event`), and reopens the same way.
async fn serve_once<Executor: crate::trigger::WorkExecutor>(
    client: &EventStreamClient,
    executor: &Executor,
    cancel: &CancellationToken,
    agents_changed: &Notify,
    position: &mut StreamPosition,
    health: &watch::Sender<TriggerStreamHealth>,
    logs: &OperationalLogs,
) -> ServeOutcome {
    let read_at = std::time::SystemTime::now();
    let bots = match client.bound_agents().await {
        Ok(agents) => {
            position.agents_read(&agents.bot_ids, agents.read_by.unwrap_or(read_at));
            agents.bot_ids
        }
        Err(error) => {
            return ServeOutcome::Ended {
                error,
                lasted: None,
            };
        }
    };
    if bots.is_empty() {
        health.send_replace(TriggerStreamHealth::NoAgentsBound);
        tracing::info!("no agents are bound; waiting for one before opening the event stream");
        tokio::select! {
            () = cancel.cancelled() => return ServeOutcome::Stopped,
            () = agents_changed.notified() => return ServeOutcome::Idle,
            () = tokio::time::sleep(BOUND_AGENT_REFRESH) => return ServeOutcome::Idle,
        }
    }

    health.send_if_modified(TriggerStreamHealth::agents_bound);
    let filters = trigger_filters(bots.iter());
    let resume = position.resume_cursor();
    let mut stream = match client
        .connect::<TriggerEvent>(&filters, Some(resume.as_str()))
        .await
    {
        Ok(stream) => stream,
        Err(error) => {
            return ServeOutcome::Ended {
                error,
                lasted: None,
            };
        }
    };
    let opened = tokio::time::Instant::now();
    let ended = |error| ServeOutcome::Ended {
        error,
        lasted: Some(opened.elapsed()),
    };
    position.opened();
    let verified = stream.heartbeat_interval().is_some();
    health.send_replace(TriggerStreamHealth::Live {
        verified,
        last_signal: tokio::time::Instant::now(),
    });
    tracing::info!(
        bound_agents = bots.len(),
        heartbeats = verified,
        "connected to the agent-trigger event stream"
    );

    loop {
        tokio::select! {
            () = cancel.cancelled() => return ServeOutcome::Stopped,
            () = agents_changed.notified() => {
                match bound_agents_changed(client, &bots, position).await {
                    Ok(false) => {}
                    Ok(true) => return ServeOutcome::Idle,
                    Err(error) => return ended(error),
                }
            }
            () = tokio::time::sleep(BOUND_AGENT_REFRESH) => {
                match bound_agents_changed(client, &bots, position).await {
                    Ok(false) => {}
                    Ok(true) => return ServeOutcome::Idle,
                    Err(error) => return ended(error),
                }
            }
            next = stream.next_event() => {
                if let Some(id) = stream.last_event_id() {
                    position.delivered(id);
                }
                if let Ok(Some(_)) = next {
                    health.send_replace(TriggerStreamHealth::Live {
                        verified,
                        last_signal: tokio::time::Instant::now(),
                    });
                }
                match next {
                    Ok(Some(StreamNext::Event(event))) => {
                        if position.admits(&event) {
                            let _ = handle_event(event, executor, logs).await;
                        }
                    }
                    Ok(Some(StreamNext::Heartbeat)) => {}
                    Ok(None) => return ended(rootcause::report!("the server closed the stream")),
                    Err(error) => return ended(error),
                }
            }
        }
    }
}

/// Re-read the bound agents: `Ok(true)` when they are no longer `bots`, so
/// the stream reopens for the new set, and `Err` when the service refuses the
/// credentials. When they cannot be read otherwise, the stream is kept.
async fn bound_agents_changed(
    client: &EventStreamClient,
    bots: &[String],
    position: &mut StreamPosition,
) -> Result<bool, rootcause::Report> {
    let read_at = std::time::SystemTime::now();
    match client.bound_agents().await {
        Ok(latest) if latest.bot_ids == bots => {
            position.agents_read(&latest.bot_ids, latest.read_by.unwrap_or(read_at));
            Ok(false)
        }
        Ok(_) => {
            tracing::info!("bound-agent set changed; reconnecting the event stream");
            Ok(true)
        }
        // The harness was removed or its token revoked: the service checks
        // credentials only when a stream opens, so stop reading this one.
        Err(error)
            if error
                .downcast_current_context::<crate::clients::stream::CredentialsRefused>()
                .is_some() =>
        {
            Err(error)
        }
        // The stream itself is fine: keep reading it and look again on the
        // next refresh.
        Err(error) => {
            tracing::warn!(error = ?error, "could not re-read the bound agents; keeping the event stream");
            Ok(false)
        }
    }
}
