//! mj runs a heavy build command exactly as given and records how long it
//! took and what it used. See `AGENTS.md` for how it fits together.

mod cli;
mod export;
mod host;
mod identity;
mod kache;
mod key;
mod otlp;
mod parsers;
mod report;
mod run;
mod running;
mod scope;
mod trace;

#[cfg(test)]
mod test;

use std::ffi::OsString;
use std::process::ExitCode;
use std::time::SystemTime;

use clap::Parser;

use crate::cli::Cli;
use crate::export::{Exporter, METRICS_PATH, TRACES_PATH};
use crate::host::{Host, Pressure};
use crate::identity::Agent;
use crate::key::Key;
use crate::report::{Context, MemorySource, Mode, Report, Usage};
use crate::run::{Executor, Finished, Job, LocalExecutor};
use crate::running::{Others, Registration};
use crate::trace::{SpanContext, TRACEPARENT_ENV};

/// Set for the command so an mj inside it (a recipe calling recipes) knows
/// it is nested.
const ACTIVE_ENV: &str = "MJ_ACTIVE";

fn env(name: &str) -> Option<String> {
    std::env::var_os(name).and_then(|value| value.into_string().ok())
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().collect();
    let cli = Cli::parse_from(&arguments);
    let code = run(cli, &arguments[1..]);
    ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1))
}

fn run(cli: Cli, mj_arguments: &[OsString]) -> i32 {
    let key = cli
        .name
        .clone()
        .unwrap_or_else(|| Key::derive(&cli.command));
    run::install_signal_forwarding();

    let ready_fd = env(scope::READY_FD_ENV);
    let mode = if let Some(fd) = &ready_fd {
        scope::signal_ready(fd);
        Mode::Scope {
            unit: env(scope::UNIT_ENV).unwrap_or_default(),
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
        let unit = scope::unit_name(&key, &trace::random_id());
        match scope::launch(&unit, mj_arguments) {
            scope::Launch::Ran(code) => return code,
            scope::Launch::Failed(error) => Mode::Plain {
                no_scope_reason: Some(error),
            },
        }
    };

    measure_and_run(cli, key, mode)
}

fn measure_and_run(cli: Cli, key: Key, mode: Mode) -> i32 {
    let is_nested = mode == Mode::Nested;
    let running_directory = running::directory(env);
    let registration = (!is_nested)
        .then(|| Registration::register(&running_directory, &key))
        .flatten();
    let others_at_start = if is_nested {
        Others::default()
    } else {
        running::count_others(&running_directory, &key)
    };

    let directory = std::env::current_dir().ok();
    let worktree = directory.as_deref().and_then(identity::worktree);
    let context = Context {
        labels: cli.labels,
        command: cli
            .command
            .iter()
            .map(|part| part.to_string_lossy().into_owned())
            .collect(),
        directory,
        worktree,
        recipe: identity::recipe(),
        package: key::package(&cli.command),
        user: identity::user(env),
        agent: Agent::detect(env),
        host: Host::current(),
        span: SpanContext::start(env(TRACEPARENT_ENV).as_deref()),
        mode,
        others_at_start,
        key,
    };

    let exporter = Exporter::new(env);
    let start_export = (!is_nested).then(|| {
        let gauges = report::running_gauges(&context, others_at_start, true, SystemTime::now());
        exporter.send(vec![(
            METRICS_PATH,
            otlp::metrics_request(&report::resource(&context), gauges),
        )])
    });

    let kache = kache::Snapshot::take(env);
    let system_pressure = Pressure::system();
    let io_at_start = host::own_io_bytes();
    let scope_pressure = match &context.mode {
        Mode::Scope { cgroup, .. } => Pressure::read(cgroup, ".pressure"),
        Mode::Plain { .. } | Mode::Nested => None,
    };

    let traceparent = context.span.traceparent();
    let job = Job {
        command: &cli.command,
        environment: vec![
            (TRACEPARENT_ENV, traceparent),
            (ACTIVE_ENV, "1".to_string()),
        ],
        removed_environment: &[scope::READY_FD_ENV, scope::UNIT_ENV],
    };
    let finished = LocalExecutor.run(&job);

    let usage = measure(
        &context,
        &finished,
        kache,
        system_pressure,
        scope_pressure,
        io_at_start,
    );
    drop(registration);

    export(&exporter, &context, &finished, &usage, start_export);
    finished.ending.exit_code()
}

fn measure(
    context: &Context,
    finished: &Finished,
    kache: Option<kache::Snapshot>,
    system_pressure: Option<Pressure>,
    scope_pressure: Option<Pressure>,
    io_at_start: Option<(u64, u64)>,
) -> Usage {
    let kache = kache
        .zip(context.worktree.as_deref())
        .and_then(|(snapshot, worktree)| snapshot.counts_since(worktree));
    let seconds = |microseconds: u64| microseconds as f64 / 1_000_000.0;

    match &context.mode {
        Mode::Scope { cgroup, .. } => {
            let cgroup_usage = scope::CgroupUsage::read(cgroup);
            Usage {
                user_seconds: seconds(cgroup_usage.user_us.unwrap_or(finished.usage.user_us)),
                system_seconds: seconds(cgroup_usage.system_us.unwrap_or(finished.usage.system_us)),
                memory_peak_bytes: cgroup_usage.memory_peak_bytes,
                memory_source: MemorySource::Cgroup,
                read_bytes: Some(cgroup_usage.read_bytes),
                write_bytes: Some(cgroup_usage.write_bytes),
                pressure: cgroup_usage
                    .pressure
                    .zip(scope_pressure)
                    .map(|(end, start)| end.since(start)),
                oom_kills: cgroup_usage.oom_kills,
                kache,
            }
        }
        Mode::Plain { .. } | Mode::Nested => {
            let io = host::own_io_bytes()
                .zip(io_at_start)
                .map(|(end, start)| (end.0.saturating_sub(start.0), end.1.saturating_sub(start.1)));
            Usage {
                user_seconds: seconds(finished.usage.user_us),
                system_seconds: seconds(finished.usage.system_us),
                memory_peak_bytes: Some(finished.usage.max_rss_bytes).filter(|bytes| *bytes > 0),
                memory_source: MemorySource::LargestProcess,
                read_bytes: io.map(|(read, _)| read),
                write_bytes: io.map(|(_, written)| written),
                pressure: Pressure::system()
                    .zip(system_pressure)
                    .map(|(end, start)| end.since(start)),
                oom_kills: None,
                kache,
            }
        }
    }
}

fn export(
    exporter: &Exporter,
    context: &Context,
    finished: &Finished,
    usage: &Usage,
    start_export: Option<Result<export::Pending, export::ExportError>>,
) {
    let start_delivered = match start_export {
        Some(Ok(pending)) => exporter.finish(pending).is_ok(),
        Some(Err(_)) => false,
        None => true,
    };
    if !start_delivered {
        exporter.record_drop();
        return;
    }

    let report = Report {
        context,
        finished,
        usage,
    };
    let resource = report::resource(context);
    let dropped = exporter.dropped();

    let mut requests = vec![(TRACES_PATH, otlp::trace_request(&resource, &report.span()))];
    if context.mode != Mode::Nested {
        let mut metrics = report.metrics(dropped);
        let others = running::count_others(&running::directory(env), &context.key);
        metrics.extend(report::running_gauges(context, others, false, finished.end));
        requests.push((METRICS_PATH, otlp::metrics_request(&resource, metrics)));
    }

    let delivered = exporter
        .send(requests)
        .and_then(|pending| exporter.finish(pending));
    match delivered {
        Ok(()) if context.mode != Mode::Nested => exporter.clear_drops(dropped),
        Ok(()) => {}
        Err(_) => exporter.record_drop(),
    }
}
