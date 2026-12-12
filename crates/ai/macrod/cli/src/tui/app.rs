#[cfg(test)]
mod test;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use harnesses_core::models::CreatedPairing;
use tui_input::Input;

use super::agent_catalog::{self, DetectedAgent, PathCommands};
use super::api::{HarnessSelfApi, Snapshot, dashboard_client};
use super::config_form::{ConfigForm, Setting, settings};
use super::input::handle_text_input;
use super::logging::LogBuffer;
use super::platform::{BrowserTarget, copy_to_clipboard};
use super::process;
use crate::clients::pairing::{ClaimStatus, PairingClient, machine_name};
use crate::config::{Config, HarnessCredentials};
use crate::daemon::{Daemon, InheritedAgent};
use crate::profiles::ConfigSelection;

/// How often the dashboard re-reads the server.
pub(crate) const REFRESH_EVERY: Duration = Duration::from_secs(3);
const REFRESH_FAILED: &str = "refresh failed";

/// Which tab is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Overview,
    Sessions,
    Config,
    Logs,
}

impl Tab {
    pub(crate) const ALL: [Tab; 4] = [Tab::Overview, Tab::Sessions, Tab::Config, Tab::Logs];

    pub(crate) fn title(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Sessions => "Sessions",
            Tab::Config => "Config",
            Tab::Logs => "Logs",
        }
    }

    fn next(self) -> Tab {
        match self {
            Tab::Overview => Tab::Sessions,
            Tab::Sessions => Tab::Config,
            Tab::Config => Tab::Logs,
            Tab::Logs => Tab::Overview,
        }
    }

    fn previous(self) -> Tab {
        match self {
            Tab::Overview => Tab::Logs,
            Tab::Sessions => Tab::Overview,
            Tab::Config => Tab::Sessions,
            Tab::Logs => Tab::Config,
        }
    }
}

/// A modal claiming the keyboard, when one is up.
pub(crate) enum Mode {
    /// Browsing; keys act on the current tab.
    Normal,
    /// Editing one config setting's value.
    EditSetting {
        /// Index into the current settings.
        index: usize,
        /// The text being typed.
        buffer: Input,
    },
    /// Choosing from the ACP agents installed on this machine.
    AgentPicker {
        /// Selected agent index.
        selected: usize,
    },
    /// Entering an arbitrary ACP command line.
    CustomAgent { buffer: Input },
    /// A chosen agent's adapter installing; applied when the install ends.
    InstallingAgent {
        agent: DetectedAgent,
        install: tokio::task::JoinHandle<Result<(), String>>,
    },
    /// Confirming harness removal.
    ConfirmDelete,
    /// A pairing in flight: code shown, waiting for approval.
    Pairing {
        /// The open pairing.
        created: CreatedPairing,
        /// When the claim was last polled.
        last_poll: Instant,
    },
}

/// Everything the UI renders from.
pub(crate) struct App {
    pub(crate) operational_logs:
        tokio::sync::watch::Sender<crate::telemetry::operational::OperationalLogs>,
    pub(crate) config_path: PathBuf,
    pub(crate) config: Config,
    /// The name pairing requests - this machine's hostname, and the profile
    /// after it - shown until the server's name is known.
    pub(crate) pairing_name: String,
    pub(crate) credentials: Option<HarnessCredentials>,
    /// The one HTTP client every dashboard read sends over. Building a client
    /// loads and parses the system's root certificates, and the dashboard
    /// reads every few seconds for as long as the panel is open.
    http: reqwest::Client,
    pub(crate) snapshot: Snapshot,
    /// This process's pid - the TUI and the daemon are this one process.
    pub(crate) pid: u32,
    /// The spawned harness child, when serving and one is found.
    pub(crate) harness_process: Option<process::Child>,
    pub(crate) tab: Tab,
    pub(crate) mode: Mode,
    pub(crate) selected_setting: usize,
    pub(crate) form: ConfigForm,
    pub(crate) agents: Vec<DetectedAgent>,
    /// Coding harnesses currently configured with `macrod` MCP on this machine.
    pub(crate) mcp_harnesses: Vec<&'static str>,
    pub(crate) status: Option<(String, bool)>,
    pub(crate) spinner: usize,
    pub(crate) logs: LogBuffer,
    pub(crate) daemon: Option<Daemon>,
    /// The agent the previous macrod handed over, relayed by the first start.
    inherited: Option<InheritedAgent>,
    /// A release staged for the next launch (Windows), shown until restart.
    /// The persistent update log the Logs tab points at.
    pub(crate) update_log: Option<PathBuf>,
    pub(crate) update_ready: Option<String>,
    pub(crate) pending_browser: Option<BrowserTarget>,
    last_refresh: Option<Instant>,
    pub(crate) quit: bool,
}

impl App {
    pub(crate) fn load(
        selection: &ConfigSelection,
        logs: LogBuffer,
        inherited: Option<InheritedAgent>,
    ) -> rootcause::Result<Self> {
        let config_path = selection.path.as_path();
        let config = Config::load(config_path)?;
        let credentials = config
            .credentials
            .clone()
            .filter(HarnessCredentials::is_valid);
        let form = ConfigForm::load(config_path)?;
        let agents = agent_catalog::discover(&PathCommands::discover());
        let mcp_harnesses = crate::mcp_setup::configured_harness_names();
        Ok(Self {
            operational_logs: tokio::sync::watch::Sender::new(Default::default()),
            config_path: config_path.to_owned(),
            config,
            pairing_name: selection.pairing_name(&machine_name()),
            credentials,
            http: dashboard_client()?,
            snapshot: Snapshot::default(),
            pid: std::process::id(),
            harness_process: None,
            tab: Tab::Overview,
            mode: Mode::Normal,
            selected_setting: 0,
            form,
            agents,
            mcp_harnesses,
            status: None,
            spinner: 0,
            logs,
            daemon: None,
            inherited,
            update_ready: None,
            update_log: crate::update::log::user_log_path(),
            pending_browser: None,
            last_refresh: None,
            quit: false,
        })
    }

    /// Whether the in-process serving core is up.
    pub(crate) fn serving(&self) -> bool {
        self.daemon.as_ref().is_some_and(Daemon::is_running)
    }

    /// (Re)start the serving core on the current config and credential.
    /// Whether this process currently holds a runtime connection.
    pub(crate) fn runtime_connected(&self) -> bool {
        self.daemon.as_ref().is_some_and(Daemon::runtime_connected)
    }

    pub(crate) async fn restart_daemon(&mut self) -> bool {
        if let Some(daemon) = self.daemon.take() {
            self.operational_logs.send_replace(Default::default());
            daemon.stop().await;
        }
        let Some(credentials) = self.credentials.clone() else {
            return false;
        };
        match Daemon::start(
            self.config.clone(),
            credentials,
            &self.config_path,
            self.inherited.take(),
        )
        .await
        {
            Ok(daemon) => {
                self.operational_logs
                    .send_replace(daemon.operational_logs().clone());
                self.daemon = Some(daemon);
                true
            }
            Err(error) => {
                self.fail(format!("daemon failed to start: {error}"));
                false
            }
        }
    }

    /// Stop the serving core, if it is up.
    pub(crate) async fn stop_daemon(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            self.operational_logs.send_replace(Default::default());
            daemon.stop().await;
        }
    }

    /// The approval URL of the pairing in flight, when one is.
    fn pairing_url(&self) -> Option<String> {
        match &self.mode {
            Mode::Pairing { created, .. } => {
                Some(self.config.macro_api.pairing_approval_url(&created.code))
            }
            _ => None,
        }
    }

    pub(crate) fn paired(&self) -> bool {
        self.credentials.is_some()
    }

    fn api(&self) -> Option<HarnessSelfApi> {
        self.credentials
            .as_ref()
            .map(|credentials| HarnessSelfApi::new(&self.config, credentials, self.http.clone()))
    }

    pub(crate) fn ok(&mut self, message: impl Into<String>) {
        self.status = Some((message.into(), false));
    }

    pub(crate) fn fail(&mut self, message: impl Into<String>) {
        self.status = Some((message.into(), true));
    }

    pub(crate) async fn refresh(&mut self) {
        // Local process facts refresh with the dashboard, not with the network.
        self.harness_process = if self.serving() {
            self.config
                .harness
                .as_ref()
                .and_then(|harness| process::harness_child(&harness.command))
        } else {
            None
        };
        // Avoid synchronous 7-file / PATH scanning on every 3s tick; refresh
        // MCP status only on startup or an explicit manual refresh (`r`).
        if self.last_refresh.is_none()
            && let Ok(harnesses) =
                tokio::task::spawn_blocking(crate::mcp_setup::configured_harness_names).await
        {
            self.mcp_harnesses = harnesses;
        }
        let Some(api) = self.api() else {
            self.snapshot = Snapshot::default();
            return;
        };
        match api.snapshot().await {
            Ok(snapshot) => {
                self.snapshot = snapshot;
                self.last_refresh = Some(Instant::now());
                // A failure this refresh recovered from is no longer news, and
                // left up it reads as a live problem.
                if self.showing_refresh_failure() {
                    self.status = None;
                }
            }
            Err(error) => {
                // Failed refreshes retry on every tick; log the first of a run.
                if !self.showing_refresh_failure() {
                    tracing::warn!(error = %error, "could not refresh the dashboard");
                }
                self.fail(format!("{REFRESH_FAILED}: {error}"));
            }
        }
    }

    fn showing_refresh_failure(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|(message, _)| message.starts_with(REFRESH_FAILED))
    }

    pub(crate) async fn maybe_refresh(&mut self) {
        let due = self
            .last_refresh
            .is_none_or(|last| last.elapsed() >= REFRESH_EVERY);
        if due {
            self.refresh().await;
        }
    }

    pub(crate) async fn start_pairing(&mut self) {
        // Re-read the config so a deployment edited a moment ago is the one
        // this pairing targets.
        match Config::load(&self.config_path) {
            Ok(config) => self.config = config,
            Err(error) => return self.fail(format!("config reload failed: {error}")),
        }
        let client = PairingClient::new(&self.config);
        match client.start(self.pairing_name.clone()).await {
            Ok(created) => {
                // The approval page pre-fills the code, so opening the
                // browser is usually the whole remaining gesture.
                let url = self.config.macro_api.pairing_approval_url(&created.code);
                self.pending_browser = Some(BrowserTarget::Pairing(url));
                self.mode = Mode::Pairing {
                    created,
                    last_poll: Instant::now(),
                };
            }
            Err(error) => self.fail(format!("pairing failed to start: {error}")),
        }
    }

    pub(crate) async fn poll_pairing(&mut self) {
        // Copy what the poll needs out of the mode first, so the network call
        // below is free to report back into `self`.
        let (pairing_id, device_secret) = {
            let Mode::Pairing { created, last_poll } = &mut self.mode else {
                return;
            };
            let interval = Duration::from_secs(created.poll_interval_seconds.max(1));
            if last_poll.elapsed() < interval {
                return;
            }
            *last_poll = Instant::now();
            if created.expires_at <= chrono::Utc::now() {
                self.mode = Mode::Normal;
                return self.fail("the pairing expired before it was approved");
            }
            (created.pairing_id, created.device_secret.clone())
        };
        let client = PairingClient::new(&self.config);
        match client.claim(pairing_id, &device_secret).await {
            Ok(ClaimStatus::Pending) => {}
            // The code stays valid; the next poll tries again.
            Ok(ClaimStatus::Unavailable(reason)) => {
                tracing::warn!(%pairing_id, %reason, "pairing poll unanswered; retrying");
            }
            Ok(ClaimStatus::Claimed(credentials)) => {
                if let Err(error) = self.form.persist_credentials(&credentials) {
                    self.mode = Mode::Normal;
                    return self.fail(format!("could not save credentials: {error}"));
                }
                match Config::load(&self.config_path) {
                    Ok(config) => self.config = config,
                    Err(error) => {
                        self.mode = Mode::Normal;
                        return self.fail(format!("could not reload credentials: {error}"));
                    }
                }
                self.credentials = Some(credentials);
                self.mode = Mode::Normal;
                let mcp_config = self.config.clone();
                if let Ok(configured) = tokio::task::spawn_blocking(move || {
                    crate::mcp_setup::auto_configure_after_pairing(&mcp_config)
                })
                .await
                    && !configured.is_empty()
                {
                    self.mcp_harnesses = configured;
                }
                self.restart_daemon().await;
                if self.serving() {
                    self.ok("paired and serving");
                }
                self.refresh().await;
            }
            Ok(ClaimStatus::Gone(reason)) => {
                self.mode = Mode::Normal;
                self.fail(reason);
            }
            Err(error) => {
                self.mode = Mode::Normal;
                self.fail(format!("pairing poll failed: {error}"));
            }
        }
    }

    async fn delete_harness(&mut self) {
        let Some(api) = self.api() else {
            return self.fail("not paired");
        };
        if let Err(error) = api.delete_self().await {
            return self.fail(format!("{error}"));
        }
        // The credential is dead either way; stop serving with it and drop
        // the local state that belonged to it so the next pairing starts
        // clean.
        self.stop_daemon().await;
        if let Err(error) = self.form.clear_credentials() {
            return self.fail(format!(
                "harness removed, but credentials could not be cleared: {error}"
            ));
        }
        match Config::load(&self.config_path) {
            Ok(config) => self.config = config,
            Err(error) => {
                return self.fail(format!("credentials cleared, but reload failed: {error}"));
            }
        }
        let _ = std::fs::remove_file(self.config_path.with_extension("webhook-state.json"));
        self.credentials = None;
        self.snapshot = Snapshot::default();
        self.ok("harness removed - press p to pair again");
    }

    pub(crate) async fn on_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        // Ctrl-C always quits, whatever is up.
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.quit = true;
            return;
        }

        match self.mode {
            Mode::Normal => self.on_normal_key(key).await,
            Mode::ConfirmDelete => {
                self.mode = Mode::Normal;
                if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                    self.delete_harness().await;
                }
            }
            Mode::Pairing { .. } => {
                match key.code {
                    KeyCode::Esc => {
                        self.mode = Mode::Normal;
                        self.ok("pairing abandoned; the code expires on its own");
                    }
                    KeyCode::Char('o') => {
                        let url = self.pairing_url();
                        if let Some(url) = url {
                            self.pending_browser = Some(BrowserTarget::Pairing(url));
                        }
                    }
                    KeyCode::Char('c') => {
                        let code = match &self.mode {
                            Mode::Pairing { created, .. } => Some(created.code.clone()),
                            _ => None,
                        };
                        if let Some(code) = code {
                            if copy_to_clipboard(&code) {
                                self.ok(format!("copied {code}"));
                            } else {
                                self.fail("could not access the system clipboard; select the code to copy it");
                            }
                        }
                    }
                    _ => {}
                }
            }
            Mode::EditSetting { .. } => self.on_edit_key(key).await,
            Mode::AgentPicker { .. } => self.on_agent_picker_key(key).await,
            Mode::CustomAgent { .. } => self.on_custom_agent_key(key).await,
            Mode::InstallingAgent { .. } if key.code == KeyCode::Esc => {
                if let Mode::InstallingAgent { install, .. } =
                    std::mem::replace(&mut self.mode, Mode::Normal)
                {
                    install.abort();
                }
                self.ok("install abandoned; the agent was not changed");
            }
            Mode::InstallingAgent { .. } => {}
        }
    }

    /// Persist `agent` as the harness once its adapter is installed. A missing
    /// adapter installs in the background so the panel keeps drawing, and
    /// [`Self::poll_install`] applies the agent when that ends.
    async fn select_agent(&mut self, agent: DetectedAgent) {
        let Some(install) = agent.pending_install().cloned() else {
            return self.apply_agent(&agent).await;
        };
        self.ok(format!("installing {}", install.package));
        self.mode = Mode::InstallingAgent {
            agent,
            install: tokio::spawn(async move { install.run().await }),
        };
    }

    async fn apply_agent(&mut self, agent: &DetectedAgent) {
        self.form.apply_agent(agent);
        self.save_config().await;
    }

    pub(crate) async fn poll_install(&mut self) {
        let Mode::InstallingAgent { install, .. } = &self.mode else {
            return;
        };
        if !install.is_finished() {
            return;
        }
        let Mode::InstallingAgent { agent, install } =
            std::mem::replace(&mut self.mode, Mode::Normal)
        else {
            return;
        };
        match install.await {
            Ok(Ok(())) => self.apply_agent(&agent).await,
            Ok(Err(error)) => self.fail(error),
            Err(error) => self.fail(format!(
                "installing {} was interrupted: {error}",
                agent.name
            )),
        }
    }

    async fn on_edit_key(&mut self, key: KeyEvent) {
        let Mode::EditSetting { index, buffer } = &mut self.mode else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Backspace => {
                handle_text_input(buffer, key);
            }
            KeyCode::Enter => {
                let index = *index;
                let input = buffer.value().to_owned();
                self.mode = Mode::Normal;
                self.commit_edit(index, input).await;
            }
            _ => handle_text_input(buffer, key),
        }
    }

    async fn commit_edit(&mut self, index: usize, input: String) {
        let setting = settings(&self.config)[index];
        if let Err(message) = self.form.apply_text(setting, &input) {
            return self.fail(message);
        }
        self.save_config().await;
    }

    async fn on_agent_picker_key(&mut self, key: KeyEvent) {
        let Mode::AgentPicker { selected } = &mut self.mode else {
            return;
        };
        match key.code {
            KeyCode::Esc => self.mode = Mode::Normal,
            KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                *selected = (*selected + 1).min(self.agents.len());
            }
            KeyCode::Char('?') => self.pending_browser = Some(BrowserTarget::BringYourOwn),
            KeyCode::Enter => {
                if *selected == self.agents.len() {
                    let command = self
                        .config
                        .harness
                        .as_ref()
                        .map(|harness| {
                            shell_words::join(
                                std::iter::once(harness.command.as_str())
                                    .chain(harness.args.iter().map(String::as_str)),
                            )
                        })
                        .unwrap_or_default();
                    self.mode = Mode::CustomAgent {
                        buffer: command.into(),
                    };
                } else {
                    let agent = self.agents.get(*selected).cloned();
                    self.mode = Mode::Normal;
                    if let Some(agent) = agent {
                        self.select_agent(agent).await;
                    }
                }
            }
            _ => {}
        }
    }

    async fn on_custom_agent_key(&mut self, key: KeyEvent) {
        let Mode::CustomAgent { buffer } = &mut self.mode else {
            return;
        };
        match key.code {
            KeyCode::Esc => {
                self.mode = Mode::AgentPicker {
                    selected: self.agents.len(),
                };
            }
            KeyCode::Enter => match agent_catalog::custom(buffer.value()) {
                Ok(agent) => {
                    self.mode = Mode::Normal;
                    self.apply_agent(&agent).await;
                }
                Err(error) => self.fail(error),
            },
            _ => handle_text_input(buffer, key),
        }
    }

    async fn save_config(&mut self) {
        match self.form.save() {
            Ok(()) => match Config::load(&self.config_path) {
                Ok(config) => {
                    self.config = config;
                    // The core reads config at start, so a save while serving
                    // means a restart to apply it.
                    self.selected_setting =
                        self.selected_setting.min(settings(&self.config).len() - 1);
                    if !self.paired() {
                        self.ok("saved");
                    } else if self.restart_daemon().await {
                        self.ok("saved and applied");
                    }
                }
                Err(error) => self.fail(format!("saved, but reload failed: {error}")),
            },
            Err(error) => {
                // Reload the form so the rejected edit does not linger in the
                // document.
                if let Ok(form) = ConfigForm::load(&self.config_path) {
                    self.form = form;
                }
                self.fail(format!("{error}"));
            }
        }
    }

    async fn on_normal_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('q') => self.quit = true,
            KeyCode::Tab => self.tab = self.tab.next(),
            KeyCode::Right | KeyCode::Char('l') => self.tab = self.tab.next(),
            KeyCode::Left | KeyCode::Char('h') => self.tab = self.tab.previous(),
            KeyCode::Char('1') => self.tab = Tab::Overview,
            KeyCode::Char('2') => self.tab = Tab::Sessions,
            KeyCode::Char('3') => self.tab = Tab::Config,
            KeyCode::Char('4') => self.tab = Tab::Logs,
            KeyCode::Char('r') => {
                self.last_refresh = None;
                self.maybe_refresh().await;
            }
            KeyCode::Char('p') => self.start_pairing().await,
            KeyCode::Char('d') if self.paired() => self.mode = Mode::ConfirmDelete,
            KeyCode::Char('o') if self.tab == Tab::Config => {
                self.pending_browser = Some(BrowserTarget::Settings(
                    self.config.macro_api.settings_url(),
                ));
            }
            KeyCode::Up | KeyCode::Char('k') if self.tab == Tab::Config => {
                self.selected_setting = self.selected_setting.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') if self.tab == Tab::Config => {
                self.selected_setting =
                    (self.selected_setting + 1).min(settings(&self.config).len() - 1);
            }
            KeyCode::Enter if self.tab == Tab::Config => {
                match settings(&self.config)[self.selected_setting] {
                    Setting::Agent => {
                        let selected = self
                            .config
                            .harness
                            .as_ref()
                            .and_then(|harness| {
                                self.agents.iter().position(|agent| {
                                    agent.launch.command == harness.command
                                        && agent.launch.args == harness.args
                                })
                            })
                            .unwrap_or(self.agents.len());
                        self.mode = Mode::AgentPicker { selected };
                    }
                    Setting::HerdrFocus => {
                        self.form.toggle_herdr_focus(&self.config);
                        self.save_config().await;
                    }
                    setting @ (Setting::Workspace
                    | Setting::HerdrModel
                    | Setting::HerdrArguments
                    | Setting::HerdrStorage) => {
                        self.mode = Mode::EditSetting {
                            index: self.selected_setting,
                            buffer: self.form.edit_value(setting).into(),
                        };
                    }
                }
            }
            _ => {}
        }
    }
}
