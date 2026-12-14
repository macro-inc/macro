//! Decides how this run is measured (its own scope, plainly, or nested in
//! another mj), describes it, and hands it to the measurement use case.

use std::ffi::OsString;

use crate::core::identity::{Agent, USER_IDENTITY};
use crate::core::key::{self, Key};
use crate::core::measurement::{
    self, ACTIVE_ENV, Ending, Ports, SCOPE_READY_FD_ENV, SCOPE_UNIT_ENV,
};
use crate::core::report::{Context, Mode, Others};
use crate::core::trace::{SpanContext, TRACEPARENT_ENV};
use crate::inbound::cli::Cli;
use crate::outbound::config::{Settings, env};
use crate::outbound::host::{self, LocalMachine};
use crate::outbound::kache::KacheEvents;
use crate::outbound::process::{self, LocalExecutor};
use crate::outbound::running::RunningDirectory;
use crate::outbound::scope;
use crate::outbound::telemetry::Exporter;

/// What the run's exit status forwards.
pub enum Outcome {
    /// The command ran here; its ending is passed on.
    Ran(Ending),
    /// An mj inside a new scope ran the command and exited with this code.
    RanInScope(i32),
}

pub fn run(cli: Cli, mj_arguments: &[OsString], settings: &Settings) -> Outcome {
    let key = cli
        .name
        .clone()
        .unwrap_or_else(|| Key::derive(&cli.command));
    process::install_signal_forwarding();

    let ready_fd = env(SCOPE_READY_FD_ENV);
    let mode = if let Some(fd) = &ready_fd {
        scope::signal_ready(fd);
        Mode::Scope {
            unit: env(SCOPE_UNIT_ENV).unwrap_or_default(),
            cgroup: scope::own_cgroup().unwrap_or_default(),
        }
    } else if env(ACTIVE_ENV).is_some() {
        Mode::Nested
    } else if !scope::is_available(env) {
        Mode::Plain {
            no_scope_reason: None,
        }
    } else if let Some(limit) = scope::own_cgroup()
        .as_deref()
        .and_then(scope::enclosing_limit)
    {
        Mode::Plain {
            no_scope_reason: Some(format!("kept the enclosing cgroup limit {limit}")),
        }
    } else {
        let unit = scope::unit_name(&key, &process::random_id());
        match scope::launch(&unit, mj_arguments) {
            scope::Launch::Ran(code) => return Outcome::RanInScope(code),
            scope::Launch::Failed(error) => Mode::Plain {
                no_scope_reason: Some(error),
            },
        }
    };

    let directory = std::env::current_dir().ok();
    let worktree = directory.as_deref().and_then(host::worktree);
    let expected = cli.expected_resources();
    let context = Context {
        labels: cli.labels,
        expected,
        command: cli
            .command
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect(),
        directory,
        worktree,
        recipe: process::recipe(),
        package: key::package(&cli.command),
        user: USER_IDENTITY.of(&host::user(env)),
        agent: Agent::detect(env),
        host: host::current_host(settings.host_name.clone()),
        span: SpanContext::start(env(TRACEPARENT_ENV).as_deref(), &process::random_ids()),
        mode,
        others_at_start: Others::default(),
        key,
    };

    let ports = Ports {
        executor: &LocalExecutor,
        machine: &LocalMachine,
        cache: &KacheEvents::new(env),
        registry: &RunningDirectory::new(env),
        telemetry: &Exporter::new(settings),
    };
    Outcome::Ran(measurement::run(context, &cli.command, &ports))
}
