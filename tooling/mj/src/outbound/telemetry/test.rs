use std::time::{Duration, Instant};

use crate::outbound::telemetry::{ExportError, Exporter, METRICS_PATH};

#[test]
fn an_unreachable_collector_costs_one_budget_then_nothing() {
    let state = tempfile::tempdir().unwrap();
    // A non-routable address: the connection hangs until the budget ends.
    let exporter = Exporter::with("http://10.255.255.1:4318", state.path());

    let started = Instant::now();
    let pending = exporter
        .send_requests(vec![(METRICS_PATH, serde_json::json!({}))])
        .unwrap();
    let result = exporter.finish_requests(pending);
    let elapsed = started.elapsed();
    assert!(result.is_err());
    assert!(elapsed < Duration::from_millis(250), "took {elapsed:?}");

    let started = Instant::now();
    assert!(matches!(
        exporter.send_requests(vec![(METRICS_PATH, serde_json::json!({}))]),
        Err(ExportError::BackingOff)
    ));
    assert!(started.elapsed() < Duration::from_millis(5));
}
