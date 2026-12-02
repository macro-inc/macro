use chrono::{TimeDelta, TimeZone};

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
    assert_eq!(WakeId::parse(&fresh.to_string(), now), Ok(WakeId(fresh)));
    assert_eq!(
        WakeId::parse(&v7_at(now - TimeDelta::hours(25)).to_string(), now),
        Err(WakeIdError::OutOfWindow)
    );
    assert_eq!(
        WakeId::parse(&v7_at(now + TimeDelta::minutes(6)).to_string(), now),
        Err(WakeIdError::OutOfWindow)
    );
    assert_eq!(
        WakeId::parse(&Uuid::new_v4().to_string(), now),
        Err(WakeIdError::NotV7)
    );
    assert_eq!(WakeId::parse("not a uuid", now), Err(WakeIdError::NotAUuid));
}

#[test]
fn a_call_sending_no_wake_header_names_no_wake_and_a_bad_one_is_an_error() {
    let now = at(12, 0);
    let fresh = v7_at(now);
    assert_eq!(WakeId::from_header(None, now), Ok(None));
    assert_eq!(
        WakeId::from_header(Some(fresh.to_string().as_bytes()), now),
        Ok(Some(WakeId(fresh)))
    );
    assert_eq!(
        WakeId::from_header(Some(b"".as_slice()), now),
        Err(WakeIdError::NotAUuid)
    );
    assert_eq!(
        WakeId::from_header(Some([0xff, 0xfe].as_slice()), now),
        Err(WakeIdError::NotAUuid)
    );
}
