use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn wake(last: DateTime<Utc>, finished: Option<DateTime<Utc>>) -> Wake {
    Wake {
        id: WakeId(Uuid::nil()),
        first_seen_at: at(9, 0),
        last_seen_at: last,
        finished_at: finished,
    }
}

#[test]
fn a_wake_runs_until_finished_idle_or_too_long() {
    assert!(wake(at(10, 0), None).is_running(at(10, 14)));
    assert!(!wake(at(10, 0), None).is_running(at(10, 15)));
    assert!(!wake(at(10, 0), Some(at(10, 5))).is_running(at(10, 6)));
    assert!(wake(at(16, 59), None).is_running(at(16, 59)));
    assert!(!wake(at(16, 59), None).is_running(at(17, 0)));
}
