//! The agent harness daemon: serve a registered harness's agent sessions from
//! this machine.
//!
//! `macrod` is one process and one command: the serving core (SSE listener,
//! harness bridge) running inside a terminal control panel that shows what
//! it is serving - the registration, the agents bound to it, their sessions,
//! and the daemon's own logs - and manages its own pairing, config, and
//! retirement.
//!
//! A first run starts unpaired: the panel offers pairing (press `p`), the
//! user approves the printed code in the web app, and the minted harness
//! credential is embedded in the sensitive `~/.macrod/macrod.toml` (or a named
//! profile's config, see [`profiles`]). Once paired, the
//! daemon connects to the runtime gateway and bridges the configured ACP
//! harness, making model discovery available before any agents exist. Each
//! `agent_trigger.new` delivery opens a session and forwards the first prompt;
//! `agent_trigger.existing` deliveries forward follow-up messages.

mod acp_line;
mod acp_mux;
mod adopted;
mod clients;
mod computer;
mod config;
mod daemon;
mod dispatch;
#[cfg(unix)]
mod enroll;
mod executable;
mod guard;
#[cfg(unix)]
mod handoff;
mod harness;
#[cfg(unix)]
mod herdr;
mod log_file;
mod mcp_server;
mod mcp_setup;
mod native_bridge;
mod private_file;
mod profiles;
mod repository;
mod retry_delay;
mod runtime;
mod self_knowledge;
mod service;
mod service_unit;
mod telemetry;
mod trigger;
mod tui;
mod turns;
mod update;

use clap::Parser;
use std::ffi::OsString;
use std::io::IsTerminal as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use rootcause::prelude::ResultExt as _;

use crate::config::{ConfigLock, LockError};
use crate::profiles::{ConfigSelection, MacrodHome, ProfileName};

/// The musl release is linked by zig, whose libc `malloc` keeps freed memory on
/// the freeing thread's list and maps fresh memory rather than look past the
/// allocating thread's. Tokio drops a value on whichever worker held it last,
/// so resident memory grew without bound while the live heap stayed flat
/// (`e2e/memory_soak.py` measures it).
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Serve a harness's agent sessions inside the control panel: registration,
/// bound agents, live sessions, config editing, pairing, removal, and logs -
/// one process.
#[derive(Parser)]
#[command(name = "macrod", version = update::VERSION)]
struct Args {
    /// Internal browser helper, isolated so terminal browsers cannot claim the TUI's stdin.
    #[arg(long, hide = true)]
    open_url: Option<String>,
    /// Config file for the control panel; defaults to `~/.macrod/macrod.toml`,
    /// the one `macrod service` also uses.
    #[arg(long, conflicts_with = "profile")]
    config: Option<PathBuf>,
    /// Serve the named profile, `~/.macrod/profiles/<name>.toml`: another
    /// machine on this computer. `macrod profiles` lists them.
    #[arg(long)]
    profile: Option<ProfileName>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Show one agent session live inside a herdr window. macrod opens these
    /// itself when it runs inside herdr.
    #[cfg(unix)]
    #[command(hide = true)]
    HerdrPane {
        /// The running macrod's window socket.
        #[arg(long)]
        socket: std::path::PathBuf,
        /// The ACP session to follow.
        #[arg(long)]
        session: String,
    },
    /// Serve ACP on stdio with each session as a live coding-agent TUI in
    /// its own herdr window. Set as the harness of a macrod run inside herdr.
    #[cfg(unix)]
    HerdrAcp {
        /// Private storage for this paired macrod instance.
        #[arg(long)]
        state_dir: Option<std::path::PathBuf>,
        /// Native model ID for new sessions.
        #[arg(long)]
        model: Option<String>,
        /// Which agent TUI each session runs.
        #[arg(long, value_enum, default_value_t)]
        kind: herdr::acp_agent::TuiAgent,
        /// Claude Code's `--permission-mode` for every session, e.g.
        /// `acceptEdits` or `bypassPermissions`.
        #[arg(long)]
        permission_mode: Option<String>,
        /// Open each session's tab in the background rather than switching
        /// herdr to it.
        #[arg(long)]
        no_focus: bool,
        /// Extra arguments for every agent launch, e.g. `-- -s workspace-write`.
        #[arg(last = true)]
        agent_args: Vec<String>,
    },
    /// Run headless, managed by an embedding app such as the Macro desktop
    /// app: no terminal panel, state changes as JSON lines on stdout, and
    /// shutdown on SIGTERM, Ctrl-C, or stdin closing.
    Service {
        /// Keep running when stdin closes, for system service managers.
        #[arg(long)]
        ignore_stdin_eof: bool,
        /// Config file; defaults to `~/.macrod/macrod.toml`, created when the
        /// setup flags are given.
        #[arg(long, conflicts_with = "profile")]
        config: Option<PathBuf>,
        /// Named profile, `~/.macrod/profiles/<name>.toml`, instead of the
        /// default config.
        #[arg(long)]
        profile: Option<ProfileName>,
        /// Agent preset id from `detect-agents`, e.g. `claude-code`.
        #[arg(long)]
        agent: Option<String>,
        /// Absolute directory sessions run in; created when missing.
        #[arg(long)]
        workspace: Option<std::path::PathBuf>,
    },
    /// Join this Macro computer to Macro at first boot: write the config,
    /// and claim the pre-approved pairing.
    #[cfg(unix)]
    Enroll {
        /// `mmds` (a Firecracker microVM's `macro.enrollment` metadata) or
        /// `file:<path>`.
        #[arg(long)]
        from: enroll::EnrollmentSource,
        /// The config `macrod service` runs from; takes its directory's owner.
        #[arg(long)]
        config: std::path::PathBuf,
        /// Workspace for a newly created config.
        #[arg(long, default_value = "/home/macro/work")]
        workspace: std::path::PathBuf,
        /// Agent preset id for a newly created config.
        #[arg(long, default_value = "claude-code")]
        agent: String,
        /// Prefix for system paths (`/etc`, `/var/lib`).
        #[arg(long, default_value = "/", hide = true)]
        root: std::path::PathBuf,
    },
    /// List the ACP agents installed on this machine as JSON.
    DetectAgents,
    /// Report the service config's state as JSON without running anything.
    Inspect {
        /// Config file; defaults to `~/.macrod/macrod.toml`.
        #[arg(long, conflicts_with = "profile")]
        config: Option<PathBuf>,
        /// Named profile, `~/.macrod/profiles/<name>.toml`, instead of the
        /// default config.
        #[arg(long)]
        profile: Option<ProfileName>,
    },
    /// List this computer's machines: the default config and every named
    /// profile, whether each is paired, and whether a macrod is running it.
    Profiles,
    /// Run the local MCP stdio server for coding harnesses (`/macro-rc`).
    Mcp {
        /// Named profile, `~/.macrod/profiles/<name>.toml`, to connect to.
        #[arg(long)]
        profile: Option<ProfileName>,
    },
    /// Safely configure `macrod` MCP and `/macro-rc` across detected coding harnesses.
    SetupMcp {
        /// Report current MCP configuration status without modifying any files.
        #[arg(long, conflicts_with = "uninstall")]
        status: bool,
        /// Remove only the `macrod` MCP server entry and managed `/macro-rc` files.
        #[arg(long, conflicts_with = "status")]
        uninstall: bool,
        /// Restrict to a comma-separated list of harnesses (claude,codex,cursor,windsurf,opencode,antigravity,gemini).
        #[arg(long, value_delimiter = ',')]
        only: Option<Vec<macrod_core::setup_mcp::McpHarness>>,
        /// Suppress routine output (useful for installer and post-pairing hooks).
        #[arg(long)]
        quiet: bool,
        /// Overwrite hand-edited `/macro-rc` files that lack the managed marker.
        #[arg(long)]
        force: bool,
    },
    /// Install, uninstall, or inspect the OS background service unit for `macrod`.
    ServiceUnit {
        /// Named profile, `~/.macrod/profiles/<name>.toml`.
        #[arg(long)]
        profile: Option<ProfileName>,
        #[command(subcommand)]
        action: service_unit::ServiceUnitAction,
    },
}

/// Why the control panel has no config to serve. Shown as one line.
#[derive(Debug, thiserror::Error)]
enum ConfigSelectionError {
    /// Another macrod serves the default config and no new profile was chosen.
    #[error(
        "another macrod is already running with {}; run `macrod --profile {suggestion}` to start \
         another machine on this computer",
        path.display()
    )]
    DefaultServed {
        /// The default config.
        path: PathBuf,
        /// The profile name to offer instead.
        suggestion: ProfileName,
    },
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error(transparent)]
    Adopt(#[from] profiles::AdoptError),
    #[error("{0}")]
    Other(rootcause::Report),
}

impl From<rootcause::Report> for ConfigSelectionError {
    fn from(report: rootcause::Report) -> Self {
        Self::Other(report)
    }
}

/// Pick and lock the config the control panel serves.
///
/// With neither `--config` nor `--profile`: a `./macrod.toml` an older
/// release read from this folder moves into `~/.macrod` and is served, so its
/// runtime keeps its identity; otherwise the default config, and when another
/// macrod already serves that, an offer (on a terminal) to start another
/// runtime under a new profile.
fn select_tui_config(
    config: Option<PathBuf>,
    profile: Option<ProfileName>,
) -> Result<(ConfigSelection, ConfigLock), ConfigSelectionError> {
    if config.is_some() || profile.is_some() {
        let selection = ConfigSelection::resolve(config, profile)?;
        let lock = config::lock(&selection.path)?;
        return Ok((selection, lock));
    }
    let home = MacrodHome::locate()?;
    let folder = std::env::current_dir()
        .context("could not read the current directory")
        .map_err(|report| ConfigSelectionError::Other(report.into_dynamic()))?;
    if let Some(adopted) = profiles::adopt_folder_config(&folder, &home)? {
        let announcement = adopted.announcement();
        eprintln!("macrod: {announcement}");
        tracing::info!(
            from = %adopted.from.display(),
            to = %adopted.selection.path.display(),
            "{announcement}"
        );
        let lock = config::lock(&adopted.selection.path)?;
        return Ok((adopted.selection, lock));
    }
    let selection = ConfigSelection::default_in(&home);
    let path = match config::lock(&selection.path) {
        Ok(lock) => return Ok((selection, lock)),
        Err(LockError::Held { path }) => path,
        Err(error) => return Err(error.into()),
    };
    let suggestion = home.suggested_profile(&clients::pairing::machine_name());
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let chosen = if interactive {
        profiles::ask_for_profile(
            &path,
            &suggestion,
            &mut std::io::stdin().lock(),
            &mut std::io::stdout(),
        )
        .context("could not ask for a profile name")
        .map_err(|report| ConfigSelectionError::Other(report.into_dynamic()))?
    } else {
        None
    };
    let Some(profile) = chosen else {
        return Err(ConfigSelectionError::DefaultServed { path, suggestion });
    };
    let selection = ConfigSelection::profile_in(&home, profile);
    let lock = config::lock(&selection.path)?;
    Ok((selection, lock))
}

/// The arguments an update restarts this process with: its own, plus the
/// profile it chose by itself, so the new binary serves the same config.
fn relaunch_arguments(selection: &ConfigSelection, profile_flag_given: bool) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = std::env::args_os().collect();
    if let Some(profile) = selection.profile.as_ref().filter(|_| !profile_flag_given) {
        arguments.push("--profile".into());
        arguments.push(profile.to_string().into());
    }
    arguments
}

#[tokio::main]
async fn main() -> ExitCode {
    // Dialing a `wss` gateway needs a process-wide provider, and rustls
    // installs none by itself. Before any dial, and idempotent: an error only
    // means somebody already did this.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    // The installed `macrod.exe` on Windows only starts the newest version.
    #[cfg(windows)]
    if let Some(code) = update::versions::run_as_launcher() {
        std::process::exit(code);
    }

    let args = Args::parse();
    if let Some(url) = args.open_url {
        return match webbrowser::open(&url) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("could not open browser: {error}");
                ExitCode::FAILURE
            }
        };
    }
    match args.command {
        Some(Command::Service {
            ignore_stdin_eof,
            config,
            profile,
            agent,
            workspace,
        }) => {
            // stdout is the event protocol: logs go to stderr, like herdr-acp.
            let telemetry = telemetry::install(telemetry::Exporter::from_environment());
            let code = match service::run(service::ServiceOptions {
                ignore_stdin_eof,
                config,
                profile,
                agent,
                workspace,
            })
            .await
            {
                Ok(()) => 0,
                Err(error) => {
                    // stderr below still has it when stdout is gone too.
                    let _ = service::emit_fatal(&error);
                    eprintln!("macrod service: {error:?}");
                    1
                }
            };
            // Exit here rather than return: tokio serves stdin from a
            // blocking thread, and while its read is pending the runtime
            // never finishes dropping, so a fatal error would leave the
            // process (and its stdout, the embedder's exit signal) open
            // until the embedder closed stdin.
            drop(telemetry);
            let _ = std::io::stdout().flush();
            let _ = std::io::stderr().flush();
            std::process::exit(code);
        }
        #[cfg(unix)]
        Some(Command::Enroll {
            from,
            config,
            workspace,
            agent,
            root,
        }) => {
            // Telemetry starts once the enrollment is read: it names the intake.
            return match enroll::run_enroll(enroll::EnrollOptions {
                from,
                config,
                workspace,
                agent,
                root,
            })
            .await
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod enroll: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Command::DetectAgents) => {
            println!("{}", service::detect_agents_json());
            return ExitCode::SUCCESS;
        }
        Some(Command::Profiles) => {
            let listed = MacrodHome::locate().and_then(|home| {
                profiles::list(&home)
                    .context("could not list the profiles")
                    .map_err(Into::into)
            });
            return match listed {
                Ok(listed) => {
                    print!("{}", profiles::render(&listed));
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("macrod profiles: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Command::Mcp { profile }) => {
            // stdout is strictly the MCP JSON-RPC 2.0 stream: logs go to stderr.
            tracing_subscriber::fmt()
                .with_writer(std::io::stderr)
                .init();
            return match mcp_server::run(mcp_server::McpOptions { profile }).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod mcp: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Command::SetupMcp {
            status,
            uninstall,
            only,
            quiet,
            force,
        }) => {
            return match mcp_setup::run(mcp_setup::SetupMcpOptions {
                status,
                uninstall,
                only,
                quiet,
                force,
            }) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod setup-mcp: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Command::ServiceUnit { action, profile }) => {
            return match service_unit::run(action, profile) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod service-unit: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(Command::Inspect { config, profile }) => {
            return match service::inspect_json(config, profile) {
                Ok(inspection) => {
                    println!("{inspection}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("macrod inspect: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        #[cfg(unix)]
        Some(Command::HerdrPane { socket, session }) => {
            return match tui::run_herdr_pane(&socket, &session).await {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod herdr-pane: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        #[cfg(unix)]
        Some(Command::HerdrAcp {
            state_dir,
            model,
            kind,
            permission_mode,
            no_focus,
            agent_args,
        }) => {
            // stdout is the protocol: logs go to stderr, which macrod drains.
            tracing_subscriber::fmt()
                .with_writer(std::io::stderr)
                .init();
            return match herdr::acp_agent::run(herdr::acp_agent::AdapterOptions {
                state_dir,
                model,
                kind,
                permission_mode,
                no_focus,
                agent_args,
            })
            .await
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("macrod herdr-acp: {error:?}");
                    ExitCode::FAILURE
                }
            };
        }
        None => {}
    }
    // The TUI owns the terminal, so its logs go to a ring buffer it renders.
    // Installed first so the config move and load below log into it.
    let logs = tui::LogBuffer::install();
    log_panics();
    let profile_flag_given = args.profile.is_some();
    // The lock is released by the exec of an update handoff (the descriptor
    // is close-on-exec); the replacement process takes it again right here.
    let (selection, _lock) = match select_tui_config(args.config, args.profile) {
        Ok(selected) => selected,
        Err(error) => {
            eprintln!("macrod: {error}");
            return ExitCode::FAILURE;
        }
    };
    let relaunch_arguments = relaunch_arguments(&selection, profile_flag_given);
    // The agent the macrod this process replaced was relaying, if any.
    #[cfg(unix)]
    let mut inherited = handoff::take_inherited();
    #[cfg(not(unix))]
    let mut inherited = None;
    update::log::record(update::log::UpdateEvent::Startup {
        version: update::VERSION.to_owned(),
        from_handoff: inherited.is_some(),
    });
    // Saved from here: the lock makes this process the log's one writer.
    logs.save_to(tui::LogBuffer::path_for(&selection.path));
    tracing::info!(
        version = update::VERSION,
        pid = std::process::id(),
        config = %selection.path.display(),
        from_handoff = inherited.is_some(),
        "macrod started"
    );
    #[cfg(unix)]
    log_terminating_signals();
    #[cfg(unix)]
    let mut receipt = update::take_restart_receipt();
    #[cfg(not(unix))]
    let mut receipt = None;
    let mut first_start = true;
    loop {
        match tui::run(
            &selection,
            logs.clone(),
            inherited.take(),
            first_start,
            receipt.take(),
        )
        .await
        {
            Ok(None) => {
                tracing::info!("macrod exited");
                return ExitCode::SUCCESS;
            }
            #[cfg(unix)]
            Ok(Some(restart)) => {
                first_start = false;
                // Only returns when the new binary could not be started; the
                // panel comes back up and keeps serving, with a fresh agent.
                let error = restart
                    .installed
                    .relaunch(&relaunch_arguments, restart.agent, &restart.logs)
                    .await;
                tracing::error!(error = ?error, "could not restart into the updated macrod");
            }
            #[cfg(not(unix))]
            Ok(Some(never)) => match never {},
            Err(error) => {
                tracing::error!(error = ?error, "macrod exited with an error");
                // The terminal is restored by now, so the error shows there too.
                eprintln!("macrod exited with an error: {error:?}");
                return ExitCode::FAILURE;
            }
        }
    }
}

/// Log each panic before the default report, so the saved log says why a task
/// or the panel died.
fn log_panics() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        tracing::error!(panic = %panic, "macrod panicked");
        report(panic);
    }));
}

/// Log SIGHUP (the terminal went away) or SIGTERM, then exit with the status a
/// shell reports for it, so the saved log says why macrod stopped.
#[cfg(unix)]
fn log_terminating_signals() {
    use tokio::signal::unix::{SignalKind, signal};

    for (kind, name) in [
        (SignalKind::hangup(), "SIGHUP"),
        (SignalKind::terminate(), "SIGTERM"),
    ] {
        // A signal whose handler is not in place keeps its default action.
        let mut received = match signal(kind) {
            Ok(received) => received,
            Err(error) => {
                tracing::warn!(error = %error, signal = name, "could not watch for a signal");
                continue;
            }
        };
        tokio::spawn(async move {
            if received.recv().await.is_some() {
                tracing::warn!(signal = name, "macrod stopping on a signal");
                // Leave the operator's terminal usable: the panel's raw mode
                // and alternate screen would outlive the process.
                ratatui::restore();
                std::process::exit(128 + kind.as_raw_value());
            }
        });
    }
}
