//! Local-only interactive sandbox for testing notification delivery and email digests.

mod core;
mod inbound;
mod outbound;

use std::{
    io::{self, IsTerminal as _, Write as _},
    process::ExitCode,
};

use clap::Parser as _;
use rootcause::Report;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::{
    core::{config::Outcome, target::validate_process_overrides},
    inbound::{
        checkers::{
            InteractiveLastOnlineChecker, InteractivePushNotificationChecker,
            InteractiveUserExistenceChecker,
        },
        cli::Cli,
        session::{SessionChannels, run_session, write_error, write_refusal},
        wizard::{ConfigResolutionError, resolve_sandbox_config},
    },
    outbound::{
        config::SandboxEnvConfig,
        runtime::{LiveSandboxRuntime, RuntimeHandles},
        telemetry::subscriber,
    },
};

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    subscriber(
        tracing_subscriber::EnvFilter::builder()
            .with_default_directive(tracing::Level::WARN.into())
            .from_env_lossy(),
        io::stderr,
    )
    .init();

    match run(cli).await {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            let mut stderr = io::stderr().lock();
            let _ = write_error(&mut stderr, &error);
            Outcome::Failed.into()
        }
    }
}

async fn run(cli: Cli) -> Result<Outcome, Report> {
    if let Err(refusal) = validate_process_overrides(std::env::vars_os()) {
        let mut stderr = io::stderr().lock();
        write_refusal(&mut stderr, &refusal)?;
        return Ok(Outcome::Refused);
    }

    let env_config = SandboxEnvConfig::load();
    let interactive = io::stdin().is_terminal() && io::stderr().is_terminal();

    if interactive {
        let mut stderr = io::stderr().lock();
        writeln!(stderr, "\n=== Notification Digest Sandbox ===\n")?;
        stderr.flush()?;
    }

    let config = {
        let stdin = io::stdin();
        let mut stderr = io::stderr().lock();
        match resolve_sandbox_config(
            &cli,
            env_config.database_url(),
            env_config.redis_uri(),
            env_config.signing_secret(),
            interactive,
            stdin.lock(),
            &mut stderr,
        ) {
            Ok(config) => config,
            Err(ConfigResolutionError::Refused(refusal)) => {
                write_refusal(&mut stderr, &refusal)?;
                return Ok(Outcome::Refused);
            }
            Err(ConfigResolutionError::Cancelled) => return Ok(Outcome::Success),
            Err(ConfigResolutionError::Operational(err)) => return Err(err),
        }
    };

    tracing::info!(
        pg_host = %config.database.host(),
        pg_port = config.database.port(),
        pg_database = %config.database.database(),
        redis_host = %config.redis.host(),
        redis_port = config.redis.port(),
        redis_db = config.redis.db(),
        num_endpoints = config.num_endpoints.get(),
        "connecting to local sandbox stores"
    );

    let shutdown = CancellationToken::new();
    let tasks = TaskTracker::new();

    let signal_shutdown = shutdown.clone();
    tasks.spawn(async move {
        tokio::select! {
            () = signal_shutdown.cancelled() => {}
            res = tokio::signal::ctrl_c() => {
                if res.is_ok() {
                    signal_shutdown.cancel();
                }
            }
        }
    });

    let connect_result = LiveSandboxRuntime::connect(
        &config,
        InteractiveUserExistenceChecker,
        InteractivePushNotificationChecker,
        InteractiveLastOnlineChecker,
        shutdown.clone(),
        &tasks,
    )
    .await;

    let (
        runtime,
        RuntimeHandles {
            prompt_rx,
            egress_log_rx,
        },
    ) = match connect_result {
        Ok(connected) => connected,
        Err(err) => {
            shutdown.cancel();
            tasks.close();
            tasks.wait().await;
            return Err(err);
        }
    };

    if interactive {
        let mut stderr = io::stderr().lock();
        writeln!(stderr, "Connected to local Postgres and Redis.\n")?;
        stderr.flush()?;
    }

    let mut channels = SessionChannels {
        prompt_rx,
        egress_log_rx,
        shutdown: shutdown.clone(),
    };

    let session_result = run_session(
        &config,
        &runtime,
        &mut channels,
        interactive,
        io::stdout(),
        io::stderr(),
    )
    .await;

    shutdown.cancel();
    tasks.close();
    tasks.wait().await;

    session_result
}
