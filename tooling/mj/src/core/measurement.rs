//! The measurement use case: run one command through an [`Executor`], read
//! what it used through narrow ports, and send the span and metrics through
//! [`Telemetry`] without ever changing the command's outcome.
//!
//! Step 1 of the build cluster runs everything on this machine. Step 2 adds an
//! executor that sends the same command to the cluster; the rest of the use
//! case stays as is.

use std::ffi::OsString;
use std::path::Path;
use std::time::SystemTime;

use crate::core::key::Key;
use crate::core::report::{
    self, Batch, CacheCounts, CgroupUsage, Context, MemorySource, Mode, Others, Pressure, Report,
    Usage,
};
use crate::core::trace::TRACEPARENT_ENV;

/// Set for the command so an mj inside it (a recipe calling recipes) knows
/// it is nested.
pub const ACTIVE_ENV: &str = "MJ_ACTIVE";
/// Holds the pipe fd an mj inside a new scope signals on.
pub const SCOPE_READY_FD_ENV: &str = "MJ_SCOPE_READY_FD";
/// Holds the scope's unit name, for the mj inside it.
pub const SCOPE_UNIT_ENV: &str = "MJ_SCOPE_UNIT";

/// A command to run, with the extra environment mj gives it.
pub struct Job<'a> {
    pub command: &'a [OsString],
    pub environment: Vec<(&'static str, String)>,
    pub removed_environment: &'a [&'static str],
}

/// How a command ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    Exited(i32),
    Signalled(i32),
    /// The command could not be started; the code follows the shell's
    /// convention (127 not found, 126 not executable).
    NotStarted(i32),
}

impl Ending {
    pub fn exit_code(self) -> i32 {
        match self {
            Ending::Exited(code) | Ending::NotStarted(code) => code,
            Ending::Signalled(signal) => 128 + signal,
        }
    }
}

/// CPU and memory the command's processes used, from `getrusage`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChildUsage {
    pub user_us: u64,
    pub system_us: u64,
    /// The largest single process's peak resident memory, not the sum.
    pub max_rss_bytes: u64,
}

pub struct Finished {
    pub ending: Ending,
    pub start: SystemTime,
    pub end: SystemTime,
    pub wall_seconds: f64,
    pub usage: ChildUsage,
    pub start_error: Option<String>,
}

/// Where the command runs.
pub trait Executor {
    fn run(&self, job: &Job<'_>) -> Finished;
}

/// Readings of this machine and of a cgroup.
pub trait Machine {
    fn now(&self) -> SystemTime;
    fn system_pressure(&self) -> Option<Pressure>;
    fn cgroup_pressure(&self, cgroup: &str) -> Option<Pressure>;
    fn cgroup_usage(&self, cgroup: &str) -> CgroupUsage;
    /// Bytes this process and its reaped children read and wrote.
    fn own_io_bytes(&self) -> Option<(u64, u64)>;
}

/// The compiler cache's record of compiles.
pub trait CompileCache {
    /// Where the record stood when the command started.
    type Mark;
    fn mark(&self) -> Option<Self::Mark>;
    fn counts_since(&self, mark: &Self::Mark, worktree: &Path) -> Option<CacheCounts>;
}

/// The mj commands running on this machine.
pub trait Registry {
    /// Held while the command runs; dropping it deregisters.
    type Registration;
    fn register(&self, key: &Key) -> Option<Self::Registration>;
    fn count_others(&self, key: &Key) -> Others;
}

/// Best-effort delivery within a deadline. Sending starts delivery and
/// returns at once; finishing waits for it until the deadline.
pub trait Telemetry {
    type Pending;
    type Error;
    fn send(&self, batch: Batch) -> Result<Self::Pending, Self::Error>;
    fn finish(&self, pending: Self::Pending) -> Result<(), Self::Error>;
    /// Exports dropped since the last one that got through.
    fn dropped(&self) -> u64;
    fn record_drop(&self);
    /// `delivered` dropped exports were reported.
    fn clear_drops(&self, delivered: u64);
}

pub struct Ports<'a, Run, Readings, Cache, Running, Export> {
    pub executor: &'a Run,
    pub machine: &'a Readings,
    pub cache: &'a Cache,
    pub registry: &'a Running,
    pub telemetry: &'a Export,
}

/// Runs the command described by `context` and records it. The command's
/// ending is returned unchanged whatever happens to the telemetry.
pub fn run<Run, Readings, Cache, Running, Export>(
    mut context: Context,
    command: &[OsString],
    ports: &Ports<'_, Run, Readings, Cache, Running, Export>,
) -> Ending
where
    Run: Executor,
    Readings: Machine,
    Cache: CompileCache,
    Running: Registry,
    Export: Telemetry,
{
    let is_nested = context.mode == Mode::Nested;
    let registration = (!is_nested)
        .then(|| ports.registry.register(&context.key))
        .flatten();
    context.others_at_start = if is_nested {
        Others::default()
    } else {
        ports.registry.count_others(&context.key)
    };

    let start_export = (!is_nested).then(|| {
        let gauges =
            report::running_gauges(&context, context.others_at_start, true, ports.machine.now());
        ports.telemetry.send(Batch {
            resource: report::resource(&context),
            span: None,
            metrics: gauges,
        })
    });

    let kache = ports.cache.mark();
    let system_pressure = ports.machine.system_pressure();
    let io_at_start = ports.machine.own_io_bytes();
    let scope_pressure = match &context.mode {
        Mode::Scope { cgroup, .. } => ports.machine.cgroup_pressure(cgroup),
        Mode::Plain { .. } | Mode::Nested => None,
    };

    let job = Job {
        command,
        environment: vec![
            (TRACEPARENT_ENV, context.span.traceparent()),
            (ACTIVE_ENV, "1".to_string()),
        ],
        removed_environment: &[SCOPE_READY_FD_ENV, SCOPE_UNIT_ENV],
    };
    let finished = ports.executor.run(&job);

    let usage = measure(
        &context,
        &finished,
        ports,
        kache,
        system_pressure,
        scope_pressure,
        io_at_start,
    );
    drop(registration);

    export(&context, &finished, &usage, ports, start_export);
    finished.ending
}

fn measure<Run, Readings, Cache, Running, Export>(
    context: &Context,
    finished: &Finished,
    ports: &Ports<'_, Run, Readings, Cache, Running, Export>,
    kache: Option<Cache::Mark>,
    system_pressure: Option<Pressure>,
    scope_pressure: Option<Pressure>,
    io_at_start: Option<(u64, u64)>,
) -> Usage
where
    Readings: Machine,
    Cache: CompileCache,
{
    let kache = kache
        .zip(context.worktree.as_deref())
        .and_then(|(mark, worktree)| ports.cache.counts_since(&mark, worktree));
    let seconds = |microseconds: u64| microseconds as f64 / 1_000_000.0;

    match &context.mode {
        Mode::Scope { cgroup, .. } => {
            let cgroup_usage = ports.machine.cgroup_usage(cgroup);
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
            let io = ports
                .machine
                .own_io_bytes()
                .zip(io_at_start)
                .map(|(end, start)| (end.0.saturating_sub(start.0), end.1.saturating_sub(start.1)));
            Usage {
                user_seconds: seconds(finished.usage.user_us),
                system_seconds: seconds(finished.usage.system_us),
                memory_peak_bytes: Some(finished.usage.max_rss_bytes).filter(|bytes| *bytes > 0),
                memory_source: MemorySource::LargestProcess,
                read_bytes: io.map(|(read, _)| read),
                write_bytes: io.map(|(_, written)| written),
                pressure: ports
                    .machine
                    .system_pressure()
                    .zip(system_pressure)
                    .map(|(end, start)| end.since(start)),
                oom_kills: None,
                kache,
            }
        }
    }
}

fn export<Run, Readings, Cache, Running, Export>(
    context: &Context,
    finished: &Finished,
    usage: &Usage,
    ports: &Ports<'_, Run, Readings, Cache, Running, Export>,
    start_export: Option<Result<Export::Pending, Export::Error>>,
) where
    Running: Registry,
    Export: Telemetry,
{
    let telemetry = ports.telemetry;
    let start_delivered = match start_export {
        Some(Ok(pending)) => telemetry.finish(pending).is_ok(),
        Some(Err(_)) => false,
        None => true,
    };
    if !start_delivered {
        telemetry.record_drop();
        return;
    }

    let report = Report {
        context,
        finished,
        usage,
    };
    let dropped = telemetry.dropped();

    let mut metrics = Vec::new();
    if context.mode != Mode::Nested {
        metrics = report.metrics(dropped);
        let others = ports.registry.count_others(&context.key);
        metrics.extend(report::running_gauges(context, others, false, finished.end));
    }
    let batch = Batch {
        resource: report::resource(context),
        span: Some(report.span()),
        metrics,
    };

    let delivered = telemetry
        .send(batch)
        .and_then(|pending| telemetry.finish(pending));
    match delivered {
        Ok(()) if context.mode != Mode::Nested => telemetry.clear_drops(dropped),
        Ok(()) => {}
        Err(_) => telemetry.record_drop(),
    }
}

#[cfg(test)]
mod test;
