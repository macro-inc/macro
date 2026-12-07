//! What one run measured, as a span and as metrics.
//!
//! Metric labels are a small fixed set of bounded values (see [`crate::core::key`]);
//! everything else, including the full command line, goes on the span only.

use std::path::PathBuf;
use std::time::SystemTime;

use strum::IntoStaticStr;

use crate::core::identity::Agent;
use crate::core::key::Key;
use crate::core::measurement::{Ending, Finished};
use crate::core::trace::SpanContext;

/// A span or metric attribute value.
#[derive(Debug, Clone)]
pub enum AttributeValue {
    Text(String),
    Int(i64),
    Double(f64),
    Bool(bool),
    TextList(Vec<String>),
}

pub type Attributes = Vec<(String, AttributeValue)>;

/// The one span a run records.
#[derive(Debug, Clone)]
pub struct SpanData {
    pub trace_id: String,
    pub span_id: String,
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start: SystemTime,
    pub end: SystemTime,
    pub attributes: Attributes,
    pub error: Option<String>,
}

/// The time a delta metric point covers.
#[derive(Debug, Clone, Copy)]
pub struct Interval {
    pub start: SystemTime,
    pub end: SystemTime,
}

/// The span a histogram observation links to, so a dashboard can jump from
/// a slow bucket to the run.
#[derive(Debug, Clone)]
pub struct Exemplar {
    pub trace_id: String,
    pub span_id: String,
}

/// One metric point. Every metric is a delta: each run reports only its own
/// contribution.
#[derive(Debug, Clone)]
pub enum Metric {
    /// A histogram holding one observation.
    Histogram {
        name: &'static str,
        unit: &'static str,
        bounds: &'static [f64],
        value: f64,
        labels: Attributes,
        interval: Interval,
        exemplar: Exemplar,
    },
    /// A monotonic counter increment.
    Counter {
        name: &'static str,
        unit: &'static str,
        value: u64,
        labels: Attributes,
        interval: Interval,
    },
    Gauge {
        name: &'static str,
        unit: &'static str,
        value: u64,
        labels: Attributes,
        time: SystemTime,
    },
}

/// What to send once: the resource, and a span and metrics.
#[derive(Debug, Clone)]
pub struct Batch {
    pub resource: Attributes,
    pub span: Option<SpanData>,
    pub metrics: Vec<Metric>,
}

/// The machine a command runs on: size and load.
#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub cores: u16,
    pub memory_bytes: Option<u64>,
    /// One-minute load average when the command started.
    pub load1: Option<f64>,
}

impl Host {
    /// Load per core at start, as a bounded label: `idle` below half the
    /// cores, `busy` up to all of them, `overloaded` beyond.
    pub fn load_class(&self) -> LoadClass {
        let Some(load) = self.load1 else {
            return LoadClass::Unknown;
        };

        let per_core = load / f64::from(self.cores.max(1));
        if per_core < 0.5 {
            LoadClass::Idle
        } else if per_core <= 1.0 {
            LoadClass::Busy
        } else {
            LoadClass::Overloaded
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum LoadClass {
    Idle,
    Busy,
    Overloaded,
    Unknown,
}

/// Cumulative stall times (microseconds) of the three pressure files, either
/// a cgroup's or the whole machine's.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pressure {
    pub cpu_us: u64,
    pub memory_us: u64,
    pub io_us: u64,
}

impl Pressure {
    pub fn since(self, start: Pressure) -> Pressure {
        Pressure {
            cpu_us: self.cpu_us.saturating_sub(start.cpu_us),
            memory_us: self.memory_us.saturating_sub(start.memory_us),
            io_us: self.io_us.saturating_sub(start.io_us),
        }
    }
}

/// What a scope's cgroup used, read before the scope goes away.
#[derive(Debug, Clone, Copy)]
pub struct CgroupUsage {
    pub memory_peak_bytes: Option<u64>,
    pub user_us: Option<u64>,
    pub system_us: Option<u64>,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub oom_kills: Option<u64>,
    pub pressure: Option<Pressure>,
}

/// Running mj commands other than this one: all of them, and those with the
/// same key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Others {
    pub all: u32,
    pub same_key: u32,
}

/// kache hits and misses during a command.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheCounts {
    pub hits: u64,
    pub misses: u64,
    /// Compiles kache did not cache (build scripts, refused, duplicates).
    pub uncached: u64,
    pub errors: u64,
    /// kache rotated its event log during the command, so counts are partial.
    pub partial: bool,
}

/// How the command was run and measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// In its own systemd scope; resources from the scope's cgroup.
    Scope { unit: String, cgroup: String },
    /// As a plain child; resources from `getrusage` and `/proc/self/io`, and
    /// pressure from the whole machine.
    Plain { no_scope_reason: Option<String> },
    /// Inside another mj's run, which accounts for its resources; this run
    /// adds a child span only.
    Nested,
}

impl Mode {
    fn as_str(&self) -> &'static str {
        match self {
            Mode::Scope { .. } => "scope",
            Mode::Plain { .. } => "plain",
            Mode::Nested => "nested",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum ExitClass {
    Ok,
    Failed,
    Signal,
    Oom,
    NotStarted,
}

impl ExitClass {
    pub fn of(ending: Ending, oom_kills: Option<u64>) -> ExitClass {
        if oom_kills.is_some_and(|kills| kills > 0) {
            return ExitClass::Oom;
        }
        match ending {
            Ending::Exited(0) => ExitClass::Ok,
            Ending::Exited(_) => ExitClass::Failed,
            Ending::Signalled(_) => ExitClass::Signal,
            Ending::NotStarted(_) => ExitClass::NotStarted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum MemorySource {
    /// The scope cgroup's `memory.peak`: every process together.
    Cgroup,
    /// `getrusage`'s max RSS: the largest single process.
    LargestProcess,
}

/// Who ran what, where: known before the command starts.
pub struct Context {
    pub key: Key,
    pub labels: Vec<(String, String)>,
    pub command: Vec<String>,
    pub directory: Option<PathBuf>,
    pub worktree: Option<PathBuf>,
    pub recipe: Option<String>,
    pub package: Option<String>,
    pub user: String,
    pub agent: Agent,
    pub host: Host,
    pub span: SpanContext,
    pub mode: Mode,
    pub others_at_start: Others,
}

/// What the run used.
pub struct Usage {
    pub user_seconds: f64,
    pub system_seconds: f64,
    pub memory_peak_bytes: Option<u64>,
    pub memory_source: MemorySource,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    /// Stall time during the run; the scope's, or the machine's in plain mode.
    pub pressure: Option<Pressure>,
    pub oom_kills: Option<u64>,
    pub kache: Option<CacheCounts>,
}

pub struct Report<'a> {
    pub context: &'a Context,
    pub finished: &'a Finished,
    pub usage: &'a Usage,
}

/// Upper bounds of the histogram buckets.
const SECONDS_BOUNDS: &[f64] = &[
    0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0, 3600.0, 7200.0,
];
const CPU_SECONDS_BOUNDS: &[f64] = &[
    1.0, 5.0, 10.0, 30.0, 60.0, 120.0, 300.0, 600.0, 1200.0, 3600.0, 7200.0, 14400.0, 28800.0,
];
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MEMORY_BOUNDS: &[f64] = &[
    0.25 * GIB,
    0.5 * GIB,
    GIB,
    2.0 * GIB,
    4.0 * GIB,
    8.0 * GIB,
    16.0 * GIB,
    32.0 * GIB,
    64.0 * GIB,
    128.0 * GIB,
];
const PARALLELISM_BOUNDS: &[f64] = &[
    0.5, 1.0, 1.5, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0,
];

fn text(value: impl Into<String>) -> AttributeValue {
    AttributeValue::Text(value.into())
}

fn int(value: u64) -> AttributeValue {
    AttributeValue::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

pub fn resource(context: &Context) -> Attributes {
    vec![
        ("service.name".to_string(), text("mj")),
        (
            "service.version".to_string(),
            text(env!("CARGO_PKG_VERSION")),
        ),
        ("host.name".to_string(), text(&context.host.name)),
    ]
}

/// A count of other running commands as a bounded label.
fn concurrency_class(others: u32) -> &'static str {
    match others {
        0 => "0",
        1 => "1",
        2..=3 => "2-3",
        _ => "4+",
    }
}

impl Report<'_> {
    pub fn parallelism(&self) -> f64 {
        let cpu = self.usage.user_seconds + self.usage.system_seconds;
        if self.finished.wall_seconds > 0.0 {
            cpu / self.finished.wall_seconds
        } else {
            0.0
        }
    }

    pub fn exit_class(&self) -> ExitClass {
        ExitClass::of(self.finished.ending, self.usage.oom_kills)
    }

    /// Pressure as the share of wall time some task stalled, in percent.
    fn pressure_percent(&self, stalled_us: u64) -> f64 {
        let wall_us = self.finished.wall_seconds * 1_000_000.0;
        if wall_us > 0.0 {
            (stalled_us as f64 / wall_us * 100.0).min(100.0)
        } else {
            0.0
        }
    }

    /// The bounded labels every metric of this run carries.
    pub fn metric_labels(&self) -> Attributes {
        let context = self.context;
        let mut labels = vec![
            ("name".to_string(), text(context.key.as_str())),
            ("host".to_string(), text(&context.host.name)),
            ("user".to_string(), text(&context.user)),
            ("agent".to_string(), text(context.agent.as_str())),
            (
                "exit_class".to_string(),
                text(<&str>::from(self.exit_class())),
            ),
        ];
        if let Some(recipe) = &context.recipe {
            labels.push(("recipe".to_string(), text(recipe)));
        }
        if let Some(package) = &context.package {
            labels.push(("package".to_string(), text(package)));
        }
        labels
    }

    pub fn span(&self) -> SpanData {
        let context = self.context;
        let finished = self.finished;
        let usage = self.usage;

        let mut attributes: Attributes = vec![
            ("mj.name".to_string(), text(context.key.as_str())),
            ("mj.mode".to_string(), text(context.mode.as_str())),
            (
                "process.command_args".to_string(),
                AttributeValue::TextList(context.command.clone()),
            ),
            ("user.name".to_string(), text(&context.user)),
            ("mj.agent".to_string(), text(context.agent.as_str())),
            ("host.name".to_string(), text(&context.host.name)),
            (
                "host.cpu.count".to_string(),
                int(u64::from(context.host.cores)),
            ),
            (
                "mj.wall_s".to_string(),
                AttributeValue::Double(finished.wall_seconds),
            ),
            (
                "mj.cpu.user_s".to_string(),
                AttributeValue::Double(usage.user_seconds),
            ),
            (
                "mj.cpu.system_s".to_string(),
                AttributeValue::Double(usage.system_seconds),
            ),
            (
                "mj.parallelism".to_string(),
                AttributeValue::Double(self.parallelism()),
            ),
            (
                "mj.memory.source".to_string(),
                text(<&str>::from(usage.memory_source)),
            ),
            (
                "mj.others_running".to_string(),
                int(u64::from(context.others_at_start.all)),
            ),
            (
                "mj.others_running_same_name".to_string(),
                int(u64::from(context.others_at_start.same_key)),
            ),
            (
                "mj.exit_class".to_string(),
                text(<&str>::from(self.exit_class())),
            ),
            (
                "process.exit.code".to_string(),
                AttributeValue::Int(i64::from(finished.ending.exit_code())),
            ),
        ];
        let mut add = |key: &str, value: AttributeValue| attributes.push((key.to_string(), value));

        match &context.mode {
            Mode::Scope { unit, cgroup } => {
                add("mj.unit", text(format!("{unit}.scope")));
                add("mj.cgroup", text(cgroup));
            }
            Mode::Plain {
                no_scope_reason: Some(error),
            } => add("mj.no_scope_reason", text(error)),
            Mode::Plain {
                no_scope_reason: None,
            }
            | Mode::Nested => {}
        }
        if let Some(directory) = &context.directory {
            add(
                "process.working_directory",
                text(directory.to_string_lossy()),
            );
        }
        if let Some(worktree) = &context.worktree {
            add("mj.worktree", text(worktree.to_string_lossy()));
        }
        if let Some(recipe) = &context.recipe {
            add("mj.recipe", text(recipe));
        }
        if let Some(package) = &context.package {
            add("mj.package", text(package));
        }
        if let Some(memory) = context.host.memory_bytes {
            add("host.memory_bytes", int(memory));
        }
        if let Some(load) = context.host.load1 {
            add("mj.host.load1_start", AttributeValue::Double(load));
        }
        if let Some(peak) = usage.memory_peak_bytes {
            add("mj.memory.peak_bytes", int(peak));
        }
        if let Some(read) = usage.read_bytes {
            add("mj.io.read_bytes", int(read));
        }
        if let Some(written) = usage.write_bytes {
            add("mj.io.write_bytes", int(written));
        }
        if let Some(pressure) = usage.pressure {
            add(
                "mj.pressure.cpu_some_pct",
                AttributeValue::Double(self.pressure_percent(pressure.cpu_us)),
            );
            add(
                "mj.pressure.memory_some_pct",
                AttributeValue::Double(self.pressure_percent(pressure.memory_us)),
            );
            add(
                "mj.pressure.io_some_pct",
                AttributeValue::Double(self.pressure_percent(pressure.io_us)),
            );
        }
        if let Some(kills) = usage.oom_kills {
            add("mj.oom_kills", int(kills));
        }
        if let Some(kache) = usage.kache {
            add("mj.kache.hits", int(kache.hits));
            add("mj.kache.misses", int(kache.misses));
            add("mj.kache.uncached", int(kache.uncached));
            add("mj.kache.errors", int(kache.errors));
            add("mj.kache.partial", AttributeValue::Bool(kache.partial));
        }
        if let Ending::Signalled(signal) = finished.ending {
            add("mj.signal", AttributeValue::Int(i64::from(signal)));
        }
        for (key, value) in &context.labels {
            add(&format!("mj.label.{key}"), text(value));
        }

        let error = match (self.exit_class(), &finished.start_error) {
            (ExitClass::Ok, _) => None,
            (_, Some(message)) => Some(message.clone()),
            (class, None) => Some(format!(
                "{} (exit {})",
                <&str>::from(class),
                finished.ending.exit_code()
            )),
        };

        SpanData {
            trace_id: context.span.trace_id.clone(),
            span_id: context.span.span_id.clone(),
            parent_span_id: context.span.parent_span_id.clone(),
            name: format!("mj.{}", context.key),
            start: finished.start,
            end: finished.end,
            attributes,
            error,
        }
    }

    /// The run's metrics. A nested run sends none: its outer run's numbers
    /// already include it.
    pub fn metrics(&self, dropped_exports: u64) -> Vec<Metric> {
        let labels = self.metric_labels();
        let interval = Interval {
            start: self.finished.start,
            end: self.finished.end,
        };
        let exemplar = Exemplar {
            trace_id: self.context.span.trace_id.clone(),
            span_id: self.context.span.span_id.clone(),
        };

        let mut duration_labels = labels.clone();
        duration_labels.push((
            "load".to_string(),
            text(<&str>::from(self.context.host.load_class())),
        ));
        duration_labels.push((
            "concurrency".to_string(),
            text(concurrency_class(self.context.others_at_start.all)),
        ));

        let exit_class = self.exit_class();
        let mut metrics = vec![
            Metric::Histogram {
                name: "mj.command.duration",
                unit: "s",
                bounds: SECONDS_BOUNDS,
                value: self.finished.wall_seconds,
                labels: duration_labels.clone(),
                interval,
                exemplar: exemplar.clone(),
            },
            Metric::Histogram {
                name: "mj.command.cpu.time",
                unit: "s",
                bounds: CPU_SECONDS_BOUNDS,
                value: self.usage.user_seconds + self.usage.system_seconds,
                labels: labels.clone(),
                interval,
                exemplar: exemplar.clone(),
            },
            Metric::Histogram {
                name: "mj.command.parallelism",
                unit: "1",
                bounds: PARALLELISM_BOUNDS,
                value: self.parallelism(),
                labels: labels.clone(),
                interval,
                exemplar: exemplar.clone(),
            },
            Metric::Counter {
                name: "mj.command.runs",
                unit: "1",
                value: 1,
                labels: labels.clone(),
                interval,
            },
        ];

        if let Some(peak) = self.usage.memory_peak_bytes {
            metrics.push(Metric::Histogram {
                name: "mj.command.memory.peak",
                unit: "By",
                bounds: MEMORY_BOUNDS,
                value: peak as f64,
                labels: labels.clone(),
                interval,
                exemplar: exemplar.clone(),
            });
        }
        if exit_class != ExitClass::Ok {
            metrics.push(Metric::Counter {
                name: "mj.command.failures",
                unit: "1",
                value: 1,
                labels: labels.clone(),
                interval,
            });
        }
        if let Some(kills) = self.usage.oom_kills.filter(|kills| *kills > 0) {
            metrics.push(Metric::Counter {
                name: "mj.command.oom_kills",
                unit: "1",
                value: kills,
                labels: labels.clone(),
                interval,
            });
        }
        if let Some(kache) = self.usage.kache {
            metrics.push(Metric::Counter {
                name: "mj.kache.hits",
                unit: "1",
                value: kache.hits,
                labels: labels.clone(),
                interval,
            });
            metrics.push(Metric::Counter {
                name: "mj.kache.misses",
                unit: "1",
                value: kache.misses,
                labels: labels.clone(),
                interval,
            });
        }
        if dropped_exports > 0 {
            let host_labels = vec![("host".to_string(), text(&self.context.host.name))];
            metrics.push(Metric::Counter {
                name: "mj.export.dropped",
                unit: "1",
                value: dropped_exports,
                labels: host_labels.clone(),
                interval,
            });
        }
        metrics
    }
}

/// An annotation unit: a gauge with unit `1` would get a `_ratio` suffix in
/// Prometheus.
const RUNNING_UNIT: &str = "{command}";

/// Gauges of what is running on this host, sent when a command starts and
/// again when it ends, for the dashboard's "running now".
pub fn running_gauges(
    context: &Context,
    others: Others,
    including_self: bool,
    time: SystemTime,
) -> Vec<Metric> {
    let own = u64::from(including_self);
    let host_labels = vec![
        ("host".to_string(), text(&context.host.name)),
        ("user".to_string(), text(&context.user)),
    ];
    let mut name_labels = host_labels.clone();
    name_labels.push(("name".to_string(), text(context.key.as_str())));

    vec![
        Metric::Gauge {
            name: "mj.host.running",
            unit: RUNNING_UNIT,
            value: u64::from(others.all) + own,
            labels: host_labels.clone(),
            time,
        },
        Metric::Gauge {
            name: "mj.command.running",
            unit: RUNNING_UNIT,
            value: u64::from(others.same_key) + own,
            labels: name_labels.clone(),
            time,
        },
    ]
}
