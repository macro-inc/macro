use agent_wake::{WAKE_HEADER, WakeId, WakeIdError};
use axum::http::{HeaderMap, HeaderValue};
use chrono::{DateTime, TimeZone, Utc};
use uuid::Uuid;

use super::named_wake;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 12, 0, 0)
        .single()
        .unwrap()
}

fn v7(at: DateTime<Utc>) -> Uuid {
    let ms = u64::try_from(at.timestamp_millis()).unwrap();
    Uuid::new_v7(uuid::Timestamp::from_unix_time(ms / 1000, 0, 0, 0))
}

#[test]
fn a_call_names_its_wake_in_the_header_or_names_none() {
    let wake = v7(now());
    let mut headers = HeaderMap::new();
    assert_eq!(named_wake(&headers, now()), Ok(None));
    headers.insert(
        WAKE_HEADER,
        HeaderValue::from_str(&wake.to_string()).unwrap(),
    );
    assert_eq!(named_wake(&headers, now()), Ok(Some(WakeId(wake))));
}

#[test]
fn a_header_that_names_no_wake_is_an_error_not_a_wake() {
    let mut headers = HeaderMap::new();
    headers.insert(WAKE_HEADER, HeaderValue::from_static("not-a-uuid"));
    assert_eq!(named_wake(&headers, now()), Err(WakeIdError::NotAUuid));
    headers.insert(
        WAKE_HEADER,
        HeaderValue::from_str(&Uuid::new_v4().to_string()).unwrap(),
    );
    assert_eq!(named_wake(&headers, now()), Err(WakeIdError::NotV7));
}
