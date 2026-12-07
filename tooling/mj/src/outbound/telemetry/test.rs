use std::time::{Duration, Instant};

use crate::core::report::Batch;
use crate::outbound::config::CollectorUrl;
use crate::outbound::telemetry::sdk::Target;
use crate::outbound::telemetry::{EXPORT_BUDGET, ExportError, Otlp};

fn empty_batch() -> Batch {
    Batch {
        resource: vec![],
        span: None,
        metrics: vec![crate::core::report::Metric::Counter {
            name: "mj.test",
            unit: "1",
            value: 1,
            labels: vec![],
        }],
    }
}

#[test]
fn an_unreachable_collector_costs_one_budget_then_nothing() {
    let state = tempfile::tempdir().unwrap();
    // A non-routable address: the connection hangs until the budget ends.
    let endpoint = CollectorUrl::parse("http://10.255.255.1:4318").unwrap();
    let otlp = Otlp::with(Target::new(&endpoint, None, true), state.path());

    let started = Instant::now();
    let in_flight = otlp.start(empty_batch()).unwrap();
    let result = otlp.wait(in_flight);
    let elapsed = started.elapsed();
    assert!(result.is_err());
    assert!(
        elapsed < EXPORT_BUDGET + Duration::from_millis(50),
        "took {elapsed:?}"
    );

    let started = Instant::now();
    assert!(matches!(
        otlp.start(empty_batch()),
        Err(ExportError::BackingOff)
    ));
    assert!(started.elapsed() < Duration::from_millis(5));
}
