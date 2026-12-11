//! flagPig (`tooling/flagpig`) as part of a local stack: the one feature-flag
//! source the services and the web app read.
//!
//! Every self-contained local stack runs it by default as a plain `bun`
//! process on the host, not a container: started by the bring-up, in its own
//! session so it outlives the `run_local` that started it (as the containers
//! do), and stopped with the stack (`run_local stop`, `stack down`, or the next
//! bring-up). Its pid and log live in the instance's `run/` dir and its state
//! in the instance's generated dir. Containers (the proxy and the services)
//! reach it through the host gateway (`host.docker.internal`), the browser
//! through the proxy's `/flagpig/` route (also its dashboard), and
//! `just flagpig` on its host port. It serves `feature-flags.json` and local
//! edits only; it never reads PostHog.
//!
//! `--flags posthog` skips flagPig and points everything at real PostHog;
//! `run_dev` always does.

use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::instance::{Instance, Port};
use super::stage::Stage;
use super::{Mode, proxy, repo_root};

/// How a container names the host, where flagPig listens. Every container
/// that reads flags maps it with [`HOST_GATEWAY`].
pub const HOST: &str = "host.docker.internal";
/// The `extra_hosts` entry that makes [`HOST`] the host's gateway address.
pub const HOST_GATEWAY: &str = "host.docker.internal:host-gateway";
/// The proxy's env var holding flagPig's host port, for its Caddyfile.
pub const PROXY_PORT_ENV: &str = "FLAGPIG_PORT";
/// The legacy container a stack from before the host process may still run,
/// holding flagPig's port.
const LEGACY_CONTAINER: &str = "flagpig";
/// How long a fresh flagPig gets to answer.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(20);
/// The proxy path the browser reaches flagPig on (stripped before flagPig).
pub const PROXY_PREFIX: &str = "/flagpig";
/// How often a local service or the web app re-reads flags, in seconds.
const REFRESH_SECS: &str = "2";
/// The connector's rollout flags. Declared off; the stack turns
/// them on at every start when it runs the connector and off when it doesn't,
/// so the web and the services agree on who is on ConnectV2.
const CONNECTOR_FLAGS: &str = "connect-v2,nango,composio";

/// Which flag source a stack's services and frontend use.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlagsSource {
    /// The stack's own flagPig (the default for `run_local` and `stack up`).
    Flagpig,
    /// Real PostHog, read directly (needs Doppler's PostHog keys).
    Posthog,
}

impl FlagsSource {
    /// The source for a run: `requested`, else flagPig for a self-contained
    /// stack and PostHog for `run_dev`, which reads hosted dev's flags.
    pub fn resolve(mode: Mode, requested: Option<FlagsSource>) -> Result<Self> {
        match (mode.spec().runs_local_infra, requested) {
            (true, requested) => Ok(requested.unwrap_or(FlagsSource::Flagpig)),
            (false, None | Some(FlagsSource::Posthog)) => Ok(FlagsSource::Posthog),
            (false, Some(FlagsSource::Flagpig)) => {
                bail!("--flags flagpig needs a self-contained stack; run_dev reads PostHog")
            }
        }
    }

    /// The value of `FEATURE_FLAGS_SOURCE` and `VITE_FEATURE_FLAGS_SOURCE`.
    pub fn as_str(self) -> &'static str {
        match self {
            FlagsSource::Flagpig => "flagpig",
            FlagsSource::Posthog => "posthog",
        }
    }

    /// The source a resolved env selected.
    pub fn from_env(env: &BTreeMap<String, String>) -> Self {
        match env.get("FEATURE_FLAGS_SOURCE").map(String::as_str) {
            Some("flagpig") => FlagsSource::Flagpig,
            _ => FlagsSource::Posthog,
        }
    }
}

/// What the services get: the source, and with flagPig its address from a
/// container (the host gateway) and a short refresh, so a flip shows within
/// seconds.
pub fn env(source: FlagsSource, instance: &Instance) -> BTreeMap<String, String> {
    let mut env = BTreeMap::from([(
        "FEATURE_FLAGS_SOURCE".to_string(),
        source.as_str().to_string(),
    )]);
    if source == FlagsSource::Flagpig {
        env.insert(
            "OVERRIDE_FLAG_PIG_URL".to_string(),
            format!("http://{HOST}:{}", instance.port(Port::FlagPig)),
        );
        env.insert(
            "FEATURE_FLAGS_REFRESH_SECS".to_string(),
            REFRESH_SECS.to_string(),
        );
    }
    env
}

/// What the frontend (dev server or static bundle) gets. The web app finds
/// flagPig's address from `SERVER_HOSTS` itself.
pub fn frontend_env(source: FlagsSource) -> [(&'static str, &'static str); 1] {
    [("VITE_FEATURE_FLAGS_SOURCE", source.as_str())]
}

/// `--flags posthog` on a local stack reads real PostHog, so it needs
/// Doppler's keys. (`run_dev` keeps whatever its Doppler config has.)
pub fn check_posthog_keys(
    mode: Mode,
    source: FlagsSource,
    env: &BTreeMap<String, String>,
) -> Result<()> {
    if mode.spec().runs_local_infra
        && source == FlagsSource::Posthog
        && !env
            .get("POSTHOG_API_KEY")
            .is_some_and(|key| key.trim().starts_with("phc_"))
    {
        bail!(
            "--flags posthog needs PostHog's project key (POSTHOG_API_KEY) from Doppler; \
             drop --no-doppler, or run with flagPig (the default)"
        );
    }
    Ok(())
}

/// Whether the stack runs flagPig.
pub fn runs(mode: Mode, env: &BTreeMap<String, String>) -> bool {
    mode.spec().runs_local_infra && FlagsSource::from_env(env) == FlagsSource::Flagpig
}

/// The instance's state file, which survives restarts of the stack.
pub fn state_path(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("flagpig.json")
}

/// flagPig's output, for `run_local logs --service flagpig`.
pub fn log_path(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("run/flagpig.log")
}

fn pid_path(instance: &Instance) -> PathBuf {
    instance.artifact_dir().join("run/flagpig.pid")
}

fn main_script() -> PathBuf {
    repo_root().join("tooling/flagpig/src/main.ts")
}

/// flagPig's env. The connector's rollout flags follow `connector`: on with
/// the connector sidecar, off without it, whatever an earlier run left in the
/// state.
pub fn process_env(instance: &Instance, connector: bool) -> Vec<(&'static str, String)> {
    let connector_flags = if connector {
        "FLAGPIG_ON"
    } else {
        "FLAGPIG_OFF"
    };
    vec![
        ("PORT", instance.port(Port::FlagPig).to_string()),
        ("FLAGPIG_STATE", state_path(instance).display().to_string()),
        (
            "FLAGPIG_DECLARED",
            repo_root().join("feature-flags.json").display().to_string(),
        ),
        (connector_flags, CONNECTOR_FLAGS.to_string()),
    ]
}

/// Start the instance's flagPig, replacing one an earlier run left, and wait
/// until it answers. It reads `feature-flags.json` and its env once, so every
/// bring-up restarts it.
pub fn start(stage: &Stage, instance: &Instance, connector: bool) -> Result<()> {
    let port = instance.port(Port::FlagPig);
    if stage.is_dry_run() {
        stage.note(&format!("Dry run: would start flagPig on :{port}"));
        return Ok(());
    }
    stop_recorded(instance);
    remove_legacy_container(instance);
    if xtask_ports::probe::accepting(port, Duration::from_millis(300)) {
        bail!(
            "flagPig's port {port} is already in use. Free it (`lsof -ti tcp:{port} | xargs kill`) \
             and retry."
        );
    }
    instance.ensure_artifact_dir()?;
    let log = log_path(instance);
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let output =
        std::fs::File::create(&log).with_context(|| format!("creating {}", log.display()))?;
    let mut cmd = Command::new("bun");
    cmd.arg(main_script())
        .envs(process_env(instance, connector))
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(output);
    // SAFETY: setsid is async-signal-safe and nothing else runs between the
    // fork and the exec. Its own session keeps a terminal's Ctrl-C or hangup
    // from reaching it, and makes its pid its process group.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    stage.run_step("Starting flagPig", || {
        let mut child = cmd
            .spawn()
            .context("starting flagPig with bun (inside nix develop)")?;
        std::fs::write(pid_path(instance), child.id().to_string())
            .context("recording flagPig's pid")?;
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(200));
            if let Some(status) = child.try_wait()? {
                bail!(
                    "flagPig exited during startup ({status}); see {}",
                    log.display()
                );
            }
            if xtask_ports::probe::accepting(port, Duration::from_millis(300)) {
                return Ok(());
            }
        }
        stop_recorded(instance);
        bail!(
            "flagPig did not answer on :{port} within {}s; see {}",
            STARTUP_TIMEOUT.as_secs(),
            log.display()
        )
    })
}

/// A stack from before flagPig ran on the host still has its container,
/// holding the port; `compose up --remove-orphans` would remove it only after
/// the services start.
fn remove_legacy_container(instance: &Instance) {
    let _ = Command::new("docker")
        .args([
            "rm",
            "-f",
            &format!("{}-{LEGACY_CONTAINER}-1", instance.project_name()),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Stop the flagPig this instance recorded. The pid is only signalled while
/// it still runs this repository's flagPig, so a reused pid is left alone.
pub fn stop_recorded(instance: &Instance) {
    let path = pid_path(instance);
    let Some(pid) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|pid| pid.trim().parse::<i32>().ok())
    else {
        return;
    };
    let script = main_script();
    let runs_flagpig = || {
        std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|cmdline| {
            cmdline
                .split(|byte| *byte == 0)
                .any(|arg| Path::new(std::ffi::OsStr::from_bytes(arg)) == script)
        })
    };
    if runs_flagpig() {
        // SAFETY: plain kill(2) on the group flagPig leads (its own session);
        // ESRCH is harmless when it already exited.
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while runs_flagpig() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        if runs_flagpig() {
            // SAFETY: as above.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    let _ = std::fs::remove_file(path);
}

/// The proxy route: `/flagpig/*` to flagPig on the host with the prefix
/// stripped, and a redirect from the bare prefix so the dashboard's relative
/// URLs resolve.
pub fn proxy_route() -> String {
    format!(
        "    redir {PROXY_PREFIX} {PROXY_PREFIX}/ 308\n    handle_path {PROXY_PREFIX}/* {{\n        reverse_proxy {HOST}:{{${PROXY_PORT_ENV}}}\n    }}\n"
    )
}

/// The dashboard, through the stack's proxy.
pub fn dashboard_url(instance: &Instance) -> String {
    format!("{}{PROXY_PREFIX}/", proxy::url(instance))
}

/// Where a stack's flags are flipped, for every line that says so: flagPig's
/// dashboard when the stack's env selects flagPig, else PostHog.
pub fn summary_value(instance: &Instance, env: &BTreeMap<String, String>) -> String {
    match FlagsSource::from_env(env) {
        FlagsSource::Flagpig => dashboard_url(instance),
        FlagsSource::Posthog => "PostHog".to_string(),
    }
}

/// [`summary_value`] for a running stack, from the env its last run wrote.
pub fn running_summary_value(instance: &Instance) -> String {
    summary_value(instance, &last_env(instance))
}

/// Whether the instance's last run started flagPig, from the env it wrote.
pub fn running(instance: &Instance) -> bool {
    FlagsSource::from_env(&last_env(instance)) == FlagsSource::Flagpig
}

/// The env the instance's last run wrote; empty when there is none.
fn last_env(instance: &Instance) -> BTreeMap<String, String> {
    let path = instance.artifact_dir().join("local.generated.env");
    dotenvy::from_path_iter(path)
        .map(|items| items.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// Start a running stack's flagPig again when it no longer answers (it
/// crashed, was killed, or the host rebooted and only the containers came
/// back). Without it the services and the web read every flag off, with no
/// error. Uses the env the stack's last run wrote, so a stack on PostHog
/// (`--flags posthog`) has nothing to restart.
pub fn restart_if_down(stage: &Stage, instance: &Instance) -> Result<()> {
    let env = last_env(instance);
    if FlagsSource::from_env(&env) != FlagsSource::Flagpig {
        return Ok(());
    }

    let port = instance.port(Port::FlagPig);
    if xtask_ports::probe::accepting(port, Duration::from_millis(300)) {
        return Ok(());
    }

    stage.note(&format!(
        "flagPig is not answering on :{port}; starting it again"
    ));
    let connector = env
        .get(super::connector::CHECKOUT_VAR)
        .is_some_and(|checkout| !checkout.trim().is_empty());
    start(stage, instance, connector)
}

/// Move `--instance <n>` and `--port-base <p>` out of the CLI's arguments,
/// wherever they appear, into `instance`.
pub fn take_instance_args(
    instance: &mut super::cli::InstanceArgs,
    args: Vec<String>,
) -> Result<Vec<String>> {
    let mut rest = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--instance" => {
                instance.instance = Some(args.next().context("--instance needs a name")?);
            }
            "--port-base" => {
                let port = args.next().context("--port-base needs a port")?;
                instance.port_base = Some(port.parse().context("--port-base is a port")?);
            }
            _ => rest.push(arg),
        }
    }
    Ok(rest)
}

/// `just flagpig <args>`: the CLI in `tooling/flagpig` against the instance's
/// flagPig on its host port; its exit code is the CLI's.
pub fn run_cli(instance: &Instance, args: &[String]) -> Result<()> {
    let url = format!("http://localhost:{}", instance.port(Port::FlagPig));
    let status = Command::new("bun")
        .arg(repo_root().join("tooling/flagpig/src/cli.ts"))
        .args(["--url", &url, "--dashboard", &dashboard_url(instance)])
        .args(args)
        .status()
        .context("running bun (inside nix develop)")?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}

#[cfg(test)]
mod test;
