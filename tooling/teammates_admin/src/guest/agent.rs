//! `agent.deliver` and `agent.remove`: the daemon installs the agent's
//! environment itself, as root:
//!
//! - `agent.env`, macro's and 0600, which the agent loads as a credential;
//! - `browser-network.env`, root's and 0600, which only the browser network
//!   loads, written first and removed when there is no browser network.
//!
//! Each is replaced whole (a staged file renamed over it) and only when it
//! changes. The image's path units restart the agent and the browser network
//! on a changed file and leave them stopped once it is gone, so the daemon
//! restarts nothing itself; `remove` stops the agent too, so it is stopped
//! when the outcome says so. Values are never logged or echoed.
//!
//! The first delivery of a boot also leaves its envelope's `traceparent`
//! for `start-agent`, so the agent's first start joins the setup trace.

use std::io::Write as _;
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

use serde::Deserialize;
use teammate_guest_protocol::command::{
    AgentCommand, AgentOutcome, AgentRefusal, BROWSER_NETWORK_KEY, Environment,
};
use zeroize::Zeroizing;

#[cfg(test)]
pub(super) mod test;

/// The largest file installed.
const MAX_BYTES: usize = 64 * 1024;
/// The longest setup trace kept (a W3C `traceparent` is 55 characters).
const MAX_TRACEPARENT_BYTES: usize = 128;

/// What `_agent.nix` gives the daemon (`--agent-environment`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgentConfig {
    /// The agent's service, `macro-agent.service`.
    pub agent_unit: String,
    /// `agent.env`.
    pub environment: PathBuf,
    /// `browser-network.env`.
    pub browser_network: PathBuf,
    /// The agent's user and group (macro's), which own `agent.env`.
    pub user: u32,
    pub group: u32,
    /// Where `start-agent` reads the setup trace its first start joins
    /// (`/run/macrod/agent-traceparent`).
    pub setup_traceparent: PathBuf,
}

impl AgentConfig {
    pub fn load(path: &Path) -> Result<Self, rootcause::Report> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
}

/// The agent's service, as `remove` stops it.
pub(crate) trait AgentUnit: Send + Sync + 'static {
    /// Stop the service; whether systemd did.
    fn stop(&self) -> bool;
}

/// The agent's service through `systemctl`.
pub(crate) struct SystemctlUnit(pub String);

impl AgentUnit for SystemctlUnit {
    fn stop(&self) -> bool {
        std::process::Command::new("systemctl")
            .args(["stop", &self.0])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }
}

/// The agent's environment files and service.
pub(crate) struct AgentEnvironment {
    config: AgentConfig,
    unit: Box<dyn AgentUnit>,
    /// One command at a time: they share staged names.
    lock: Mutex<()>,
}

/// What a deliver changed, for its span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Written,
    Unchanged,
    Removed,
}

impl AgentEnvironment {
    pub fn new(config: AgentConfig, unit: Box<dyn AgentUnit>) -> Self {
        Self {
            config,
            unit,
            lock: Mutex::new(()),
        }
    }

    /// Run an agent command to its outcome, blocking: call it off the
    /// runtime. It records on the current span, which declares
    /// `environment_change` and `browser_network_change`.
    pub fn run(&self, command: &AgentCommand) -> AgentOutcome {
        // A panic while holding it leaves no state behind the lock.
        let _held = self
            .lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match command {
            AgentCommand::Deliver {
                environment,
                browser_network,
            } => self.deliver(environment, browser_network),
            AgentCommand::Remove {} => self.remove(),
        }
    }

    fn deliver(&self, environment: &Environment, browser_network: &Environment) -> AgentOutcome {
        let files = match files(environment, browser_network) {
            Ok(files) => files,
            Err(reason) => return AgentOutcome::Refused { reason },
        };
        let span = tracing::Span::current();

        // The browser network's first, so the
        // browser network restarts onto it.
        let browser_network_change = match &files.browser_network {
            Some(contents) => install(&self.config.browser_network, contents, None),
            None => remove(&self.config.browser_network),
        };
        let browser_network_change = match browser_network_change {
            Ok(change) => change,
            Err(error) => {
                tracing::error!(error = %error, "browser-network.env could not be installed");
                return AgentOutcome::Failed {};
            }
        };
        span.record(
            "browser_network_change",
            tracing::field::debug(browser_network_change),
        );

        let owner = Some((self.config.user, self.config.group));
        match install(&self.config.environment, &files.agent, owner) {
            Ok(change) => {
                span.record("environment_change", tracing::field::debug(change));
                AgentOutcome::Delivered {}
            }
            Err(error) => {
                tracing::error!(error = %error, "agent.env could not be installed");
                AgentOutcome::Failed {}
            }
        }
    }

    /// Leave `traceparent`, if it is one, for the agent's first start this
    /// boot: written once (a redelivery's changes nothing), root's and
    /// world-readable (not a secret). Best effort: it is only telemetry.
    pub fn record_setup_trace(&self, traceparent: Option<&str>) {
        let Some(traceparent) = traceparent.filter(|trace| valid_traceparent(trace)) else {
            return;
        };
        let path = &self.config.setup_traceparent;
        if path.exists() {
            return;
        }
        let written = (|| {
            if let Some(parent) = path.parent() {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o755)
                    .create(parent)?;
            }
            let staged = staged_path(path);
            let _ = std::fs::remove_file(&staged);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o644)
                .open(&staged)?;
            // Readable whatever the daemon's umask: the agent reads it.
            file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
            file.write_all(format!("{traceparent}\n").as_bytes())?;
            file.sync_all()?;
            // A hard link never replaces: a trace already there stays.
            let linked = std::fs::hard_link(&staged, path);
            std::fs::remove_file(&staged)?;
            match linked {
                Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(error),
                _ => Ok(()),
            }
        })();
        if let Err(error) = written {
            tracing::warn!(error = %error, "the setup trace could not be left for the agent");
        }
    }

    /// Both files go first, so nothing starts the agent again once it is
    /// stopped: its unit's condition needs `agent.env`.
    fn remove(&self) -> AgentOutcome {
        for path in [&self.config.environment, &self.config.browser_network] {
            if let Err(error) = remove(path) {
                tracing::error!(error = %error, path = %path.display(), "an agent file could not be removed");
                return AgentOutcome::Failed {};
            }
        }
        if !self.unit.stop() {
            tracing::error!("the agent could not be stopped");
            return AgentOutcome::Failed {};
        }
        AgentOutcome::Removed {}
    }
}

/// What a deliver writes.
struct Files {
    agent: Zeroizing<String>,
    /// None without a browser network.
    browser_network: Option<Zeroizing<String>>,
}

/// The files for a deliver, or why it is refused.
fn files(environment: &Environment, browser_network: &Environment) -> Result<Files, AgentRefusal> {
    if environment.0.is_empty() || !environment.well_formed() || !browser_network.well_formed() {
        return Err(AgentRefusal::Malformed);
    }
    if environment.0.contains_key(BROWSER_NETWORK_KEY) {
        return Err(AgentRefusal::BrowserNetworkKeyInEnvironment);
    }
    if !browser_network.0.is_empty() && !browser_network.0.contains_key(BROWSER_NETWORK_KEY) {
        return Err(AgentRefusal::BrowserNetworkWithoutKey);
    }

    let files = Files {
        agent: env_file(environment),
        browser_network: (!browser_network.0.is_empty()).then(|| env_file(browser_network)),
    };
    let too_large = files.agent.len() > MAX_BYTES
        || files
            .browser_network
            .as_ref()
            .is_some_and(|contents| contents.len() > MAX_BYTES);
    if too_large {
        return Err(AgentRefusal::TooLarge);
    }
    Ok(files)
}

/// `KEY="value"` lines, with `\` and `"` escaped as systemd expects, as
/// macrod writes them (`crates/ai/teammates/macrod/src/agent_env.rs`).
fn env_file(environment: &Environment) -> Zeroizing<String> {
    let mut contents = Zeroizing::new(String::new());
    for (name, value) in &environment.0 {
        let escaped = Zeroizing::new(value.replace('\\', "\\\\").replace('"', "\\\""));
        contents.push_str(name);
        contents.push_str("=\"");
        contents.push_str(&escaped);
        contents.push_str("\"\n");
    }
    contents
}

/// Replace `path` with `contents` (0600, owned by `owner` or else root),
/// unless it already is exactly that.
fn install(path: &Path, contents: &str, owner: Option<(u32, u32)>) -> std::io::Result<Change> {
    if installed(path, contents, owner) {
        return Ok(Change::Unchanged);
    }

    let staged = staged_path(path);
    remove(&staged)?;
    let written =
        write_staged(&staged, contents, owner).and_then(|()| std::fs::rename(&staged, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    written.map(|()| Change::Written)
}

fn write_staged(staged: &Path, contents: &str, owner: Option<(u32, u32)>) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(staged)?;
    if let Some((user, group)) = owner {
        std::os::unix::fs::fchown(&file, Some(user), Some(group))?;
    }
    file.write_all(contents.as_bytes())?;
    file.sync_all()
}

/// Whether `path` is a regular 0600 file holding `contents`, owned by
/// `owner` when there is one (else the daemon's, which alone writes its
/// directory).
fn installed(path: &Path, contents: &str, owner: Option<(u32, u32)>) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let owned = owner.is_none_or(|(user, group)| metadata.uid() == user && metadata.gid() == group);
    let shaped = metadata.is_file() && metadata.mode() & 0o7777 == 0o600 && owned;
    shaped
        && std::fs::read(path)
            .map(Zeroizing::new)
            .is_ok_and(|current| current.as_slice() == contents.as_bytes())
}

/// The staged file beside `path`: a name the image's path units don't watch.
fn staged_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".guest-staged");
    path.with_file_name(name)
}

fn remove(path: &Path) -> std::io::Result<Change> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(Change::Removed),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Change::Unchanged),
        Err(error) => Err(error),
    }
}

/// Whether `text` is a W3C `traceparent` (version 00, nonzero ids), so
/// nothing else reaches the file `start-agent` reads.
fn valid_traceparent(text: &str) -> bool {
    let hex = |part: &str, length: usize| {
        part.len() == length
            && part
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    };
    let nonzero = |part: &str| part.chars().any(|c| c != '0');
    let parts: Vec<&str> = text.split('-').collect();
    text.len() <= MAX_TRACEPARENT_BYTES
        && matches!(
            parts.as_slice(),
            ["00", trace, span, flags]
                if hex(trace, 32) && nonzero(trace) && hex(span, 16) && nonzero(span) && hex(flags, 2)
        )
}
