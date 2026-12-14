use std::cell::RefCell;
use std::ffi::OsString;
use std::num::NonZeroU16;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::core::identity::Agent;
use crate::core::key::Key;
use crate::core::measurement::{
    ChildUsage, CompileCache, Ending, Executor, Finished, Job, Machine, Ports, Registry, Telemetry,
    run,
};
use crate::core::report::{
    AttributeValue, Batch, CacheCounts, CgroupUsage, Context, Host, Metric, Mode, Others, Pressure,
};
use crate::core::resources::{ExpectedResources, Placement};
use crate::core::trace::SpanContext;

struct FakeExecutor {
    ending: Ending,
    environment: RefCell<Vec<(&'static str, String)>>,
}

impl Executor for FakeExecutor {
    fn run(&self, job: &Job<'_>) -> Finished {
        self.environment.replace(job.environment.clone());
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        Finished {
            ending: self.ending,
            start,
            end: start + Duration::from_secs(4),
            wall_seconds: 4.0,
            usage: ChildUsage {
                user_us: 6_000_000,
                system_us: 2_000_000,
                max_rss_bytes: 1024,
            },
            start_error: None,
        }
    }
}

struct FakeMachine;

impl Machine for FakeMachine {
    fn system_pressure(&self) -> Option<Pressure> {
        None
    }

    fn cgroup_pressure(&self, _cgroup: &str) -> Option<Pressure> {
        None
    }

    fn cgroup_usage(&self, _cgroup: &str) -> CgroupUsage {
        CgroupUsage {
            memory_peak_bytes: None,
            user_us: None,
            system_us: None,
            read_bytes: 0,
            write_bytes: 0,
            oom_kills: None,
            pressure: None,
        }
    }

    fn own_io_bytes(&self) -> Option<(u64, u64)> {
        None
    }
}

struct NoCache;

impl CompileCache for NoCache {
    type Mark = ();

    fn mark(&self) -> Option<()> {
        None
    }

    fn counts_since(&self, _mark: &(), _worktree: &Path) -> Option<CacheCounts> {
        None
    }
}

struct FakeRegistry;

impl Registry for FakeRegistry {
    type Registration = ();

    fn register(&self, _key: &Key) -> Option<()> {
        Some(())
    }

    fn count_others(&self, _key: &Key) -> Others {
        Others {
            all: 2,
            same_key: 1,
        }
    }
}

/// Records every batch; fails every send when `unreachable`.
#[derive(Default)]
struct FakeTelemetry {
    unreachable: bool,
    sent: RefCell<Vec<Batch>>,
    drops: RefCell<u64>,
}

impl Telemetry for FakeTelemetry {
    type Pending = ();
    type Error = ();

    fn send(&self, batch: Batch) -> Result<(), ()> {
        if self.unreachable {
            return Err(());
        }
        self.sent.borrow_mut().push(batch);
        Ok(())
    }

    fn finish(&self, _pending: ()) -> Result<(), ()> {
        Ok(())
    }

    fn dropped(&self) -> u64 {
        *self.drops.borrow()
    }

    fn record_drop(&self) {
        *self.drops.borrow_mut() += 1;
    }

    fn clear_drops(&self, delivered: u64) {
        *self.drops.borrow_mut() -= delivered;
    }
}

fn context(mode: Mode) -> Context {
    Context {
        key: Key::parse("rust-check").unwrap(),
        labels: vec![],
        expected: ExpectedResources::default(),
        command: vec!["cargo".to_string(), "check".to_string()],
        directory: None,
        worktree: None,
        recipe: Some("check".to_string()),
        package: None,
        user: Some("someone".to_string()),
        agent: Agent::Human,
        host: Host {
            name: "box".to_string(),
            cores: 8,
            memory_bytes: None,
            load1: None,
        },
        span: SpanContext::start(None, &[3; 24]),
        mode,
        others_at_start: Others::default(),
    }
}

fn executor(ending: Ending) -> FakeExecutor {
    FakeExecutor {
        ending,
        environment: RefCell::new(vec![]),
    }
}

fn metric_names(batch: &Batch) -> Vec<&'static str> {
    batch
        .metrics
        .iter()
        .map(|metric| match metric {
            Metric::Histogram { name, .. }
            | Metric::Counter { name, .. }
            | Metric::Gauge { name, .. } => *name,
        })
        .collect()
}

#[test]
fn a_run_sends_start_gauges_then_its_span_and_metrics() {
    let executor = executor(Ending::Exited(3));
    let telemetry = FakeTelemetry::default();
    let ports = Ports {
        executor: &executor,
        machine: &FakeMachine,
        cache: &NoCache,
        registry: &FakeRegistry,
        telemetry: &telemetry,
    };
    let command = [OsString::from("cargo"), OsString::from("check")];

    let context = context(Mode::Plain {
        no_scope_reason: None,
    });
    let traceparent = context.span.traceparent();
    let ending = run(context, &command, &ports);

    assert_eq!(ending, Ending::Exited(3));
    let environment = executor.environment.borrow();
    assert!(environment.contains(&("TRACEPARENT", traceparent)));
    assert!(environment.contains(&("MJ_ACTIVE", "1".to_string())));

    let sent = telemetry.sent.borrow();
    assert_eq!(sent.len(), 2);
    assert!(sent[0].span.is_none());
    assert_eq!(
        metric_names(&sent[0]),
        vec!["mj.host.running", "mj.command.running"]
    );
    let span = sent[1].span.as_ref().unwrap();
    assert_eq!(span.name, "mj.rust-check");
    assert_eq!(span.error.as_deref(), Some("failed (exit 3)"));
    let names = metric_names(&sent[1]);
    assert!(names.contains(&"mj.command.duration"));
    assert!(names.contains(&"mj.command.failures"));
}

#[test]
fn a_nested_run_sends_only_its_span() {
    let executor = executor(Ending::Exited(0));
    let telemetry = FakeTelemetry::default();
    let ports = Ports {
        executor: &executor,
        machine: &FakeMachine,
        cache: &NoCache,
        registry: &FakeRegistry,
        telemetry: &telemetry,
    };

    run(context(Mode::Nested), &[OsString::from("true")], &ports);

    let sent = telemetry.sent.borrow();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].span.is_some());
    assert!(sent[0].metrics.is_empty());
}

#[test]
fn an_unreachable_collector_never_changes_the_ending() {
    let executor = executor(Ending::Signalled(15));
    let telemetry = FakeTelemetry {
        unreachable: true,
        ..FakeTelemetry::default()
    };
    let ports = Ports {
        executor: &executor,
        machine: &FakeMachine,
        cache: &NoCache,
        registry: &FakeRegistry,
        telemetry: &telemetry,
    };

    let ending = run(
        context(Mode::Plain {
            no_scope_reason: None,
        }),
        &[OsString::from("true")],
        &ports,
    );

    assert_eq!(ending.exit_code(), 143);
    assert_eq!(*telemetry.drops.borrow(), 1);
}

#[test]
fn expected_resources_are_recorded_on_the_span_only_when_set() {
    let executor = executor(Ending::Exited(0));
    let telemetry = FakeTelemetry::default();
    let ports = Ports {
        executor: &executor,
        machine: &FakeMachine,
        cache: &NoCache,
        registry: &FakeRegistry,
        telemetry: &telemetry,
    };

    run(
        context(Mode::Plain {
            no_scope_reason: None,
        }),
        &[OsString::from("true")],
        &ports,
    );
    let omitted_span = telemetry.sent.borrow()[1].span.as_ref().unwrap().clone();
    assert!(
        omitted_span
            .attributes
            .iter()
            .all(|(key, _)| !key.starts_with("mj.expected."))
    );

    let mut sized = context(Mode::Plain {
        no_scope_reason: None,
    });
    sized.expected = ExpectedResources {
        cpus: NonZeroU16::new(16),
        memory: Some("32G".parse().unwrap()),
        io: Some(1),
        placement: Some(Placement::Any),
    };
    run(sized, &[OsString::from("true")], &ports);

    let sent = telemetry.sent.borrow();
    let batch = &sent[3];
    let span = batch.span.as_ref().unwrap();
    let find = |name: &str| {
        span.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    };
    assert!(matches!(
        find("mj.expected.cpus"),
        Some(AttributeValue::Int(16))
    ));
    assert!(matches!(
        find("mj.expected.memory_bytes"),
        Some(AttributeValue::Int(34_359_738_368))
    ));
    assert!(matches!(
        find("mj.expected.io"),
        Some(AttributeValue::Int(1))
    ));
    assert!(matches!(
        find("mj.expected.placement"),
        Some(AttributeValue::Text(value)) if value == "any"
    ));

    for metric in &batch.metrics {
        let labels = match metric {
            Metric::Histogram { labels, .. }
            | Metric::Counter { labels, .. }
            | Metric::Gauge { labels, .. } => labels,
        };
        assert!(
            labels
                .iter()
                .all(|(key, _)| !key.starts_with("mj.expected.") && key != "placement")
        );
    }
}
