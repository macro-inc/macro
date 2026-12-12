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

use std::path::{Path, PathBuf};
use std::time::Duration;

use rootcause::prelude::ResultExt as _;
use serde::Serialize;
use tokio::io::AsyncReadExt as _;

use crate::clients::pairing::{ClaimStatus, PairingClient, machine_name};
use crate::config::{self, Config, ConfigLock, HarnessCredentials};
use crate::daemon::Daemon;
use crate::profiles::{ConfigSelection, ProfileName};
use crate::retry_delay::RetryDelays;
use crate::tui::agent_catalog::{self, DetectedAgent, PathCommands};
use crate::tui::config_form::{ConfigForm, Setting};

#[cfg(test)]
mod test;

/// Why serving stopped when an event could not reach the embedder.
const STDOUT_LOST: &str = "could not write a service event to stdout";

/// The slowest a pairing poll backs off to while the service is unreachable.
const UNAVAILABLE_BACKOFF_CAP: Duration = Duration::from_secs(10);

/// How often the serving core's liveness is re-checked once running.
const DAEMON_WATCH: Duration = Duration::from_secs(5);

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
    /// The config loaded; emitted once at startup and after a setup rewrite.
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

/// Write one event line. stdout is the embedder's only view of this
/// process, so a failed write is the end of serving, not something to skip.
fn emit(event: &Event) -> std::io::Result<()> {
    use std::io::Write as _;

    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, event)?;
    writeln!(stdout)?;
    stdout.flush()
}

/// Report a fatal error as the last event before a non-zero exit: its
/// outermost context alone, one plain sentence an embedder can show.
pub fn emit_fatal(error: &rootcause::Report) -> std::io::Result<()> {
    emit(&Event::Fatal {
        message: error.format_current_context().to_string(),
    })
}

/// Run headless until signaled or the monitored stdin closes.
pub async fn run(options: ServiceOptions) -> rootcause::Result<()> {
    let selection = ConfigSelection::resolve(options.config.clone(), options.profile.clone())?;
    let path = selection.path.clone();

    // When launched by an OS background service manager (`--ignore-stdin-eof`
    // without setup flags), exit cleanly (status 0) if the profile has not been
    // created or paired yet so launchd / systemd / Task Scheduler never
    // crash-loop or hold `macrod.toml.lock` while the user runs `macrod`.
    if options.ignore_stdin_eof && !options.wants_setup() {
        if !path.exists() {
            tracing::info!(
                path = %path.display(),
                "no config yet for background service; exiting cleanly until paired"
            );
            return Ok(());
        }
        if let Ok(config) = Config::load(&path)
            && !config
                .credentials
                .as_ref()
                .is_some_and(HarnessCredentials::is_valid)
        {
            tracing::info!(
                path = %path.display(),
                "config is not paired yet for background service; exiting cleanly until paired"
            );
            return Ok(());
        }
    }

    // Held until exit: the TUI shares this config, and one harness must not
    // be served twice.
    let _lock: ConfigLock = config::lock(&path)?;
    let shutdown = shutdown_requested(options.ignore_stdin_eof);
    tokio::pin!(shutdown);

    let daemon = tokio::select! {
        daemon = start(&selection, &options) => daemon?,
        () = &mut shutdown => return Ok(()),
    };

    loop {
        tokio::select! {
            () = &mut shutdown => break,
            () = tokio::time::sleep(DAEMON_WATCH) => {
                if !daemon.is_running() {
                    let logs = daemon.operational_logs().clone();
                    daemon.stop().await;
                    logs.flush().await;
                    rootcause::bail!("the serving core stopped unexpectedly");
                }
            }
        }
    }
    let logs = daemon.operational_logs().clone();
    daemon.stop().await;
    logs.flush().await;
    Ok(())
}

/// Configure, install, pair, and start the serving core.
async fn start(selection: &ConfigSelection, options: &ServiceOptions) -> rootcause::Result<Daemon> {
    let path = selection.path.as_path();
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

    let config = Config::load(path)?;
    let commands = PathCommands::discover();
    let agent = config
        .harness
        .as_ref()
        .and_then(|harness| agent_catalog::detected_for(harness, &commands));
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
    })
    .context(STDOUT_LOST)?;

    if let Some(install) = agent.as_ref().and_then(DetectedAgent::pending_install) {
        emit(&Event::InstallingAdapter {
            package: install.package,
        })
        .context(STDOUT_LOST)?;
        install
            .run()
            .await
            .map_err(|message| rootcause::report!("{message}"))?;
        emit(&Event::AdapterInstalled {
            package: install.package,
        })
        .context(STDOUT_LOST)?;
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
    if let Err(error) = emit(&Event::Running { harness_id }) {
        daemon.stop().await;
        return Err(rootcause::Report::new(error)
            .context(STDOUT_LOST)
            .into_dynamic());
    }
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
    })
    .context(STDOUT_LOST)?;
    let interval = Duration::from_secs(created.poll_interval_seconds.max(1));
    let credentials = wait_for_claim(
        &client,
        created.pairing_id,
        &created.device_secret,
        created.expires_at,
        interval,
    )
    .await?;
    ConfigForm::load(&selection.path)?.persist_credentials(&credentials)?;
    let mcp_config = config.clone();
    let _ = tokio::task::spawn_blocking(move || {
        crate::mcp_setup::auto_configure_after_pairing(&mcp_config)
    })
    .await;
    emit(&Event::Paired {
        harness_id: credentials.harness_id.to_string(),
    })
    .context(STDOUT_LOST)?;
    Ok(credentials)
}

/// Poll a pairing every `interval` until it is claimed, gone, or expired.
///
/// The user may take minutes to approve, while a laptop sleeps or the service
/// deploys: an unanswered poll backs off up to [`UNAVAILABLE_BACKOFF_CAP`] and
/// keeps polling until `expires_at`. Only the service refusing the pairing
/// (gone or a 4xx) ends it early.
async fn wait_for_claim(
    client: &PairingClient,
    pairing_id: pairing_id::PairingId,
    device_secret: &str,
    expires_at: chrono::DateTime<chrono::Utc>,
    interval: Duration,
) -> rootcause::Result<HarnessCredentials> {
    let mut backoff = RetryDelays::new(interval, interval.max(UNAVAILABLE_BACKOFF_CAP));
    let mut delay = interval;
    loop {
        tokio::time::sleep(delay).await;
        if expires_at <= chrono::Utc::now() {
            rootcause::bail!("the pairing code expired before it was approved");
        }
        match client.claim(pairing_id, device_secret).await? {
            ClaimStatus::Pending => {
                backoff.reset();
                delay = interval;
            }
            ClaimStatus::Unavailable(reason) => {
                delay = backoff.next_delay();
                tracing::warn!(%pairing_id, %reason, retry_in = ?delay, "pairing poll unanswered; retrying");
            }
            ClaimStatus::Claimed(credentials) => return Ok(credentials),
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
                let agent = config
                    .harness
                    .as_ref()
                    .and_then(|harness| agent_catalog::detected_for(harness, &commands));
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
