//! Headless mode for embedders: the serving core without the terminal panel.
//!
//! The Macro desktop app bundles macrod and manages it as a child process.
//! `macrod service` is the contract between them: setup flags configure
//! `macrod.toml` (the same `~/.macrod/macrod.toml` the TUI uses, or the
//! `--profile` it names, locked while serving) without a TUI, state changes
//! stream to stdout as one JSON object per line, and the process shuts down
//! on SIGTERM, Ctrl-C, or stdin closing (the embedder exited), unless
//! `--ignore-stdin-eof` is set for a system service. `macrod detect-agents`
//! and `macrod inspect`
//! are the matching one-shot queries.
//!
//! A credential the service refuses as unknown (401) for
//! [`CREDENTIAL_REFUSED_FOR_GOOD`] on end, with no read accepted in between
//! (the machine was removed on the web, at startup or while serving), is
//! checked with one more read of its own. Refused as unknown again, it is
//! dropped from the config and the service pairs again in the same process:
//! it emits `pairing`, then `paired` and `running` as the new harness. Any
//! other answer keeps the credential and waits another
//! [`CREDENTIAL_REFUSED_FOR_GOOD`] before checking again. The desktop app
//! approves the pairing on its own; under a system service manager (no
//! desktop app) the pairing code is only printed, and someone must approve it
//! in Settings → Machines.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use rootcause::prelude::ResultExt as _;
use serde::Serialize;
use tokio::io::AsyncReadExt as _;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::config::{self, Config, ConfigLock, HarnessCredentials};
use crate::daemon::Daemon;
use crate::outbound::pairing::{ClaimStatus, PairingClient, machine_name};
use crate::outbound::stream::{CredentialsRefused, EventStreamClient};
use crate::profiles::{ConfigSelection, ProfileName};
use crate::tui::agent_catalog::{self, DetectedAgent, PathCommands};
use crate::tui::config_form::{ConfigForm, Setting};

#[cfg(test)]
mod test;

/// How often the serving core's liveness is re-checked once running.
const DAEMON_WATCH: Duration = Duration::from_secs(5);

/// How long the service must refuse the stored credential without a break
/// before its harness counts as removed and the service pairs again. Long
/// enough that a brief auth outage on the service does not unpair every
/// desktop.
const CREDENTIAL_REFUSED_FOR_GOOD: Duration = Duration::from_secs(60);

/// Everything `macrod service` accepts. Runtime settings (name, ownership,
/// permission bypass) are set on the web, never here.
pub struct ServiceOptions {
    /// Keep running without an embedder holding stdin open.
    pub ignore_stdin_eof: bool,
    /// Config file; absent uses `profile`, or else the default config the
    /// TUI also uses.
    pub config: Option<PathBuf>,
    /// Named profile, `~/.macrod/profiles/<name>.toml`.
    pub profile: Option<ProfileName>,
    /// Agent preset id from `detect-agents` to configure.
    pub agent: Option<String>,
    /// Workspace directory sessions run in; created when missing.
    pub workspace: Option<PathBuf>,
}

impl ServiceOptions {
    /// Whether any setup flag was passed, i.e. the config should be (re)written.
    fn wants_setup(&self) -> bool {
        self.agent.is_some() || self.workspace.is_some()
    }
}

/// One state change, written to stdout as a single JSON line.
#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
enum Event {
    /// The config loaded; emitted at startup and again before pairing anew
    /// after the service refused the stored credential for good.
    Config {
        path: String,
        agent_id: Option<&'static str>,
        agent_name: Option<&'static str>,
        workspace: String,
        paired: bool,
        web_url: String,
    },
    /// A chosen agent's npm ACP adapter is installing.
    InstallingAdapter { package: &'static str },
    /// The adapter install finished.
    AdapterInstalled { package: &'static str },
    /// A pairing is open and waiting for web approval.
    Pairing {
        code: String,
        url: String,
        expires_at: chrono::DateTime<chrono::Utc>,
    },
    /// The pairing was approved and the credential persisted.
    Paired { harness_id: String },
    /// The serving core is up on the stored credential.
    Running { harness_id: String },
    /// The service is exiting on an error; the message is user-facing.
    Fatal { message: String },
}

fn emit(event: &Event) {
    use std::io::Write as _;

    let line = serde_json::to_string(event).expect("service events are plain data");
    let mut stdout = std::io::stdout().lock();
    let _ = writeln!(stdout, "{line}");
    let _ = stdout.flush();
}

/// Report a fatal error as the last event before a non-zero exit.
pub fn emit_fatal(message: &str) {
    emit(&Event::Fatal {
        message: fatal_root_message(message),
    });
}

/// Reports render as decorated multi-line trees; an embedder shows one plain
/// sentence, so keep the root message alone.
fn fatal_root_message(message: &str) -> String {
    message
        .lines()
        .map(|line| line.trim().trim_start_matches('●').trim())
        .find(|line| !line.is_empty() && !line.starts_with('╰'))
        .unwrap_or(message)
        .to_owned()
}

/// Run headless until signaled or the monitored stdin closes.
pub async fn run(options: ServiceOptions) -> rootcause::Result<()> {
    let selection = ConfigSelection::resolve(options.config.clone(), options.profile.clone())?;
    let path = selection.path.clone();
    // Held until exit, across any pairing again: the TUI shares this config,
    // and one harness must not be served twice.
    let _lock: ConfigLock = config::lock(&path)?;
    let shutdown = shutdown_requested(options.ignore_stdin_eof);
    tokio::pin!(shutdown);

    let starting = async {
        set_up(&path, &options)?;
        start(&selection).await
    };
    let daemon = tokio::select! {
        daemon = starting => daemon?,
        () = &mut shutdown => return Ok(()),
    };
    serve(&selection, daemon, shutdown, CREDENTIAL_REFUSED_FOR_GOOD).await
}

/// Watch the serving core until `shutdown`. A credential the service has
/// refused as unknown for `refused_limit` on end, and again when checked, is
/// forgotten and the machine pairs again, serving as the new harness.
async fn serve(
    selection: &ConfigSelection,
    mut daemon: Daemon,
    mut shutdown: Pin<&mut impl Future<Output = ()>>,
    refused_limit: Duration,
) -> rootcause::Result<()> {
    // When the credential was last checked and kept: the next check waits a
    // full `refused_limit` after it, so a refusal run the check did not
    // confirm is not checked again at once.
    let mut kept_at: Option<Instant> = None;
    loop {
        tokio::select! {
            () = &mut shutdown => break,
            () = refused_for(daemon.credentials_refused(), refused_limit, kept_at) => {
                // Forgetting the credential orphans the harness and every
                // agent bound to it, so confirm with a fresh read first.
                let unknown = tokio::select! {
                    unknown = credential_unknown(&selection.path) => unknown?,
                    () = &mut shutdown => break,
                };
                if !unknown {
                    kept_at = Some(Instant::now());
                    continue;
                }
                kept_at = None;
                let removed = daemon.harness_id();
                tracing::warn!(
                    harness_id = %removed,
                    refused_for_seconds = refused_limit.as_secs(),
                    "the service keeps refusing this machine's credential; it was likely removed, pairing again"
                );
                stop(daemon).await;
                forget_credentials(&selection.path)?;
                daemon = tokio::select! {
                    daemon = start(selection) => daemon?,
                    () = &mut shutdown => return Ok(()),
                };
            }
            () = tokio::time::sleep(DAEMON_WATCH) => {
                if !daemon.is_running() {
                    stop(daemon).await;
                    rootcause::bail!("the serving core stopped unexpectedly");
                }
            }
        }
    }
    stop(daemon).await;
    Ok(())
}

/// Resolve once the service has refused the credential for `limit` without
/// a break, counting from `not_before` when the run started earlier. Never
/// resolves once the daemon's stream is gone; the liveness check reports
/// that.
async fn refused_for(
    mut refused: watch::Receiver<Option<Instant>>,
    limit: Duration,
    not_before: Option<Instant>,
) {
    loop {
        let since = *refused.borrow_and_update();
        let changed = match since {
            Some(since) => tokio::select! {
                // A credential accepted in the meantime starts the clock over.
                () = tokio::time::sleep_until(not_before.map_or(since, |at| at.max(since)) + limit) => {
                    if *refused.borrow() == Some(since) {
                        return;
                    }
                    Ok(())
                }
                changed = refused.changed() => changed,
            },
            None => refused.changed().await,
        };
        if changed.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Read the bound agents once with the stored credential: whether the
/// service refuses it as unknown (401), as it does a removed harness. Any
/// other answer, including a failed request, says it may still be good.
async fn credential_unknown(path: &Path) -> rootcause::Result<bool> {
    let config = Config::load(path)?;
    let Some(credentials) = config.credentials else {
        return Ok(false);
    };
    let client = EventStreamClient::new(&config.macro_api, &credentials);
    match client.bound_agents().await {
        Ok(_) => Ok(false),
        Err(error) => {
            let unknown = error
                .downcast_current_context::<CredentialsRefused>()
                .is_some_and(CredentialsRefused::harness_unknown);
            if !unknown {
                tracing::warn!(error = ?error, "could not confirm the credential was refused; keeping it");
            }
            Ok(unknown)
        }
    }
}

async fn stop(daemon: Daemon) {
    let logs = daemon.operational_logs().clone();
    daemon.stop().await;
    logs.flush().await;
}

/// Drop the stored credential and the local state that belonged to its
/// harness, as removing the machine from the panel does, so the next pairing
/// starts clean.
fn forget_credentials(path: &Path) -> rootcause::Result<()> {
    ConfigForm::load(path)?.clear_credentials()?;
    let webhook_state = path.with_extension("webhook-state.json");
    if let Err(error) = std::fs::remove_file(&webhook_state)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %error, path = %webhook_state.display(), "could not remove the removed harness's webhook state");
    }
    Ok(())
}

/// Check the config exists, or create or edit it from the setup flags.
fn set_up(path: &Path, options: &ServiceOptions) -> rootcause::Result<()> {
    if !path.exists() && !options.wants_setup() {
        rootcause::bail!(
            "no config at {}; pass --agent and --workspace to create one",
            path.display()
        );
    }
    if options.wants_setup() {
        let agent = options.agent.as_deref().map(installed_agent).transpose()?;
        configure(path, options, agent)?;
    }
    Ok(())
}

/// Load the config, install the agent's adapter, pair when there is no
/// credential, and start the serving core.
async fn start(selection: &ConfigSelection) -> rootcause::Result<Daemon> {
    let path = selection.path.as_path();
    let config = Config::load(path)?;
    let commands = PathCommands::discover();
    let agent = agent_catalog::detected_for(&config.harness, &commands);
    emit(&Event::Config {
        path: path.display().to_string(),
        agent_id: agent.as_ref().map(|agent| agent.kind.id()),
        agent_name: agent.as_ref().map(|agent| agent.name),
        workspace: config.workspace.path.display().to_string(),
        paired: config
            .credentials
            .as_ref()
            .is_some_and(HarnessCredentials::is_valid),
        web_url: config.macro_api.web_url.clone(),
    });

    if let Some(install) = agent.as_ref().and_then(DetectedAgent::pending_install) {
        emit(&Event::InstallingAdapter {
            package: install.package,
        });
        install
            .run()
            .await
            .map_err(|message| rootcause::report!("{message}"))?;
        emit(&Event::AdapterInstalled {
            package: install.package,
        });
    }

    let credentials = match config
        .credentials
        .clone()
        .filter(HarnessCredentials::is_valid)
    {
        Some(credentials) => credentials,
        None => pair(selection, &config).await?,
    };
    // Pairing persisted into the file; serve what is actually on disk.
    let config = Config::load(path)?;
    let harness_id = credentials.harness_id.to_string();
    let daemon = Daemon::start(config, credentials, path, None).await?;
    crate::update::log::startup(
        daemon.operational_logs(),
        crate::telemetry::operational::Mode::Service,
        false,
        false,
        None,
    );
    emit(&Event::Running { harness_id });
    Ok(daemon)
}

/// Open one pairing and poll it to a claimed credential.
///
/// One code per invocation on purpose: an expired or consumed pairing ends the
/// process, and the embedder decides whether to start over.
async fn pair(
    selection: &ConfigSelection,
    config: &Config,
) -> rootcause::Result<HarnessCredentials> {
    let client = PairingClient::new(config);
    let created = client
        .start(selection.pairing_name(&machine_name()))
        .await?;
    emit(&Event::Pairing {
        code: created.code.clone(),
        url: config.macro_api.pairing_approval_url(&created.code),
        expires_at: created.expires_at,
    });
    let interval = Duration::from_secs(created.poll_interval_seconds.max(1));
    loop {
        tokio::time::sleep(interval).await;
        if created.expires_at <= chrono::Utc::now() {
            rootcause::bail!("the pairing code expired before it was approved");
        }
        match client
            .claim(created.pairing_id, &created.device_secret)
            .await?
        {
            ClaimStatus::Pending => {}
            ClaimStatus::Claimed(credentials) => {
                ConfigForm::load(&selection.path)?.persist_credentials(&credentials)?;
                emit(&Event::Paired {
                    harness_id: credentials.harness_id.to_string(),
                });
                return Ok(credentials);
            }
            ClaimStatus::Gone(reason) => rootcause::bail!("{reason}"),
        }
    }
}

/// Create or edit the config from setup flags, comment-preservingly.
/// `agent` is the resolved launch for `options.agent`, when one was named.
pub(crate) fn configure(
    path: &Path,
    options: &ServiceOptions,
    agent: Option<DetectedAgent>,
) -> rootcause::Result<()> {
    if let Some(workspace) = &options.workspace {
        std::fs::create_dir_all(workspace).context(format!(
            "could not create the workspace at {}",
            workspace.display()
        ))?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).context(format!(
            "could not create the config directory at {}",
            parent.display()
        ))?;
    }

    if !path.exists() {
        let agent = agent
            .as_ref()
            .ok_or_else(|| rootcause::report!("creating a config needs --agent"))?;
        let workspace = options
            .workspace
            .as_deref()
            .ok_or_else(|| rootcause::report!("creating a config needs --workspace"))?;
        return ConfigForm::create(path, agent, workspace);
    }
    let mut form = ConfigForm::load(path)?;
    form.drop_retired_settings();
    if let Some(agent) = &agent {
        form.apply_agent(agent);
    }
    if let Some(workspace) = &options.workspace {
        form.apply_text(Setting::Workspace, &workspace.to_string_lossy())
            .map_err(|message| rootcause::report!("{message}"))?;
    }
    form.save()
}

pub(crate) fn installed_agent(id: &str) -> rootcause::Result<DetectedAgent> {
    let commands = PathCommands::discover();
    agent_catalog::discover(&commands)
        .into_iter()
        .find(|agent| agent.kind.id() == id)
        .ok_or_else(|| {
            rootcause::report!(
                "agent `{id}` is not installed on this machine; run `macrod detect-agents`"
            )
        })
}

/// Resolve when the embedder or operator asks the service to stop: SIGTERM,
/// Ctrl-C, or stdin reaching EOF (the embedding process exited).
async fn shutdown_requested(ignore_stdin_eof: bool) {
    let stdin_eof = stdin_closed(tokio::io::stdin(), ignore_stdin_eof);
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("installing a SIGTERM handler never fails");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
            () = stdin_eof => {}
        }
    }
    #[cfg(not(unix))]
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = stdin_eof => {}
    }
}

async fn stdin_closed(mut stdin: impl tokio::io::AsyncRead + Unpin, ignore_eof: bool) {
    if ignore_eof {
        std::future::pending::<()>().await;
    }
    let mut buffer = [0u8; 256];
    loop {
        match stdin.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

/// The `detect-agents` answer: installed agents in product-preference order.
#[derive(Debug, Serialize)]
struct DetectedAgents {
    agents: Vec<DetectedAgentReport>,
}

/// One installed agent, as reported to an embedder.
#[derive(Debug, Serialize)]
struct DetectedAgentReport {
    /// Stable preset id, accepted by `service --agent`.
    id: &'static str,
    /// Human-readable name.
    name: &'static str,
    /// Short explanation for adapter-backed launchers.
    note: Option<&'static str>,
    /// Whether selecting this agent still downloads an ACP adapter first.
    needs_install: bool,
}

/// The ACP agents installed on this machine, as a JSON document.
pub fn detect_agents_json() -> String {
    let commands = PathCommands::discover();
    let agents = agent_catalog::discover(&commands)
        .into_iter()
        .map(|agent| DetectedAgentReport {
            id: agent.kind.id(),
            name: agent.name,
            note: agent.note,
            needs_install: agent.pending_install().is_some(),
        })
        .collect();
    serde_json::to_string(&DetectedAgents { agents }).expect("agent reports are plain data")
}

/// The `inspect` answer: the service config's state, without running anything.
#[derive(Debug, Serialize)]
struct Inspection {
    config_path: String,
    exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    paired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    harness_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_id: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent_name: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    web_url: Option<String>,
}

/// Inspect the config `--config` or `--profile` names (else the default one)
/// as a JSON document.
pub fn inspect_json(
    config: Option<PathBuf>,
    profile: Option<ProfileName>,
) -> rootcause::Result<String> {
    let path = ConfigSelection::resolve(config, profile)?.path;
    let mut inspection = Inspection {
        config_path: path.display().to_string(),
        exists: path.exists(),
        error: None,
        paired: false,
        harness_id: None,
        agent_id: None,
        agent_name: None,
        workspace: None,
        web_url: None,
    };
    if inspection.exists {
        match Config::load(&path) {
            Ok(config) => {
                let commands = PathCommands::discover();
                let agent = agent_catalog::detected_for(&config.harness, &commands);
                let credentials = config
                    .credentials
                    .as_ref()
                    .filter(|credentials| credentials.is_valid());
                inspection.paired = credentials.is_some();
                inspection.harness_id =
                    credentials.map(|credentials| credentials.harness_id.to_string());
                inspection.agent_id = agent.as_ref().map(|agent| agent.kind.id());
                inspection.agent_name = agent.as_ref().map(|agent| agent.name);
                inspection.workspace = Some(config.workspace.path.display().to_string());
                inspection.web_url = Some(config.macro_api.web_url.clone());
            }
            Err(error) => inspection.error = Some(format!("{error}")),
        }
    }
    Ok(serde_json::to_string(&inspection).expect("inspections are plain data"))
}
