use chrono::{TimeDelta, TimeZone, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn v7_at(when: DateTime<Utc>) -> Uuid {
    let ms = u64::try_from(when.timestamp_millis()).unwrap();
    let ts = uuid::Timestamp::from_unix_time(
        ms / 1000,
        u32::try_from(ms % 1000).unwrap() * 1_000_000,
        0,
        0,
    );
    Uuid::new_v7(ts)
}

#[test]
fn a_wake_id_is_a_recent_uuid_v7() {
    let now = at(12, 0);
    let fresh = v7_at(now - TimeDelta::hours(1));
    assert_eq!(WakeId::parse(&fresh.to_string(), now), Some(WakeId(fresh)));
    assert_eq!(
        WakeId::parse(&v7_at(now - TimeDelta::hours(25)).to_string(), now),
        None
    );
    assert_eq!(
        WakeId::parse(&v7_at(now + TimeDelta::minutes(6)).to_string(), now),
        None
    );
    assert_eq!(WakeId::parse(&Uuid::new_v4().to_string(), now), None);
    assert_eq!(WakeId::parse("not a uuid", now), None);
}

#[test]
fn unattributed_calls_share_one_wake_per_teammate_per_hour() {
    let agent = MacroUserIdStr::parse_from_str("macro|agent@example.com").unwrap();
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap();
    assert_eq!(
        WakeId::unattributed(&agent, at(9, 1)),
        WakeId::unattributed(&agent, at(9, 59))
    );
    assert_ne!(
        WakeId::unattributed(&agent, at(9, 1)),
        WakeId::unattributed(&agent, at(10, 0))
    );
    assert_ne!(
        WakeId::unattributed(&agent, at(9, 1)),
        WakeId::unattributed(&other, at(9, 1))
    );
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
