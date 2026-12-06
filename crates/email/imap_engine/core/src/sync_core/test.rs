use super::*;
use chrono::TimeZone;

mod identity;
mod plan;
mod range;
mod reconcile;

fn now() -> DateTime<Utc> {
    Utc.timestamp_opt(1_800_000_000, 0).unwrap()
}

#[test]
fn full_sync_due_spreads_the_delay_by_twenty_percent_either_way() {
    let completed = now();
    assert_eq!(
        full_sync_due(completed, 0.0),
        completed + Duration::minutes(24)
    );
    assert_eq!(
        full_sync_due(completed, 0.5),
        completed + Duration::minutes(30)
    );
    assert_eq!(
        full_sync_due(completed, 1.0),
        completed + Duration::minutes(36)
    );
}
