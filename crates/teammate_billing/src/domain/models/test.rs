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
        task_id: None,
        time_zone: None,
        first_seen_at: at(9, 0),
        last_seen_at: last,
        finished_at: finished,
    }
}

#[test]
fn a_wake_ends_at_its_finish_or_after_going_idle() {
    let last = at(10, 0);
    assert_eq!(wake(last, None).ended_at(at(10, 14)), None);
    assert_eq!(wake(last, None).ended_at(at(10, 15)), Some(last));
    assert_eq!(
        wake(last, Some(at(10, 5))).ended_at(at(10, 5)),
        Some(at(10, 5))
    );
    // A finish long after the last call counts only the idle allowance.
    assert_eq!(
        wake(last, Some(at(13, 0))).ended_at(at(13, 0)),
        Some(at(10, 15))
    );
    // A finish before the last call ends at the last call.
    assert_eq!(wake(last, Some(at(9, 30))).ended_at(at(10, 0)), Some(last));
    // Never longer than the cap.
    assert_eq!(
        wake(at(20, 0), Some(at(20, 0))).ended_at(at(20, 0)),
        Some(at(17, 0))
    );
}

#[test]
fn a_stretch_minus_what_is_taken() {
    let span = Stretch::new(at(9, 0), at(12, 0)).unwrap();
    let taken = [
        Stretch::new(at(8, 0), at(9, 30)).unwrap(),
        Stretch::new(at(10, 0), at(10, 30)).unwrap(),
        Stretch::new(at(10, 15), at(11, 0)).unwrap(),
    ];
    assert_eq!(
        span.minus(&taken),
        vec![
            Stretch::new(at(9, 30), at(10, 0)).unwrap(),
            Stretch::new(at(11, 0), at(12, 0)).unwrap(),
        ]
    );
    assert!(
        span.minus(&[Stretch::new(at(8, 0), at(13, 0)).unwrap()])
            .is_empty()
    );
}

#[test]
fn segment_entry_ids_are_stable() {
    let segment = Segment {
        wake: WakeId(Uuid::from_u128(7)),
        task: SegmentTask::Standing,
        stretch: Stretch::new(at(9, 0), at(10, 0)).unwrap(),
        date: at(9, 0).date_naive(),
    };
    assert_eq!(segment.entry_id(), segment.clone().entry_id());
    let later = Segment {
        stretch: Stretch::new(at(10, 0), at(11, 0)).unwrap(),
        ..segment.clone()
    };
    assert_ne!(segment.entry_id(), later.entry_id());
}

#[test]
fn a_day_cut_in_a_zone_that_skips_midnight_still_moves_forward() {
    // Chile's clocks jump from 00:00 to 01:00 on 6 September 2026.
    let wake = Wake {
        time_zone: Some(chrono_tz::America::Santiago),
        ..wake(at(9, 0), None)
    };
    let start = Utc.with_ymd_and_hms(2026, 9, 6, 2, 0, 0).single().unwrap();
    let span = Stretch::new(start, start + TimeDelta::hours(6)).unwrap();
    let pieces = wake.split_by_day(span);
    assert!(!pieces.is_empty() && pieces.len() <= 2, "{pieces:?}");
    assert_eq!(pieces.first().unwrap().start, span.start);
    assert_eq!(pieces.last().unwrap().end, span.end);
    assert!(pieces.windows(2).all(|pair| pair[0].end == pair[1].start));
}
