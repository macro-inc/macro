use super::*;

const ALPHA: SourceId = SourceId::new("alpha");
const BETA: SourceId = SourceId::new("beta");

/// The first resolution of a source app logs at once; the rest of the hour
/// only count, and the next log carries them.
#[test]
fn drift_logs_once_an_hour_per_source_app_with_counts() {
    let log = DriftLog::default();
    let start = Instant::now();

    assert_eq!(log.record(ALPHA, "app-v2", start), Some(1));
    assert_eq!(
        log.record(ALPHA, "app-v2", start + Duration::from_secs(60)),
        None
    );
    assert_eq!(
        log.record(ALPHA, "app-v2", start + Duration::from_secs(120)),
        None
    );
    // Another source app, or the same one on another source, logs on its own.
    assert_eq!(log.record(BETA, "app-v2", start), Some(1));
    assert_eq!(log.record(ALPHA, "other", start), Some(1));

    assert_eq!(log.record(ALPHA, "app-v2", start + LOG_EVERY), Some(3));
    assert_eq!(log.record(ALPHA, "app-v2", start + LOG_EVERY), None);
}
