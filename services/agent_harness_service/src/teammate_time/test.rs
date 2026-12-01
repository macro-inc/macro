use axum::http::HeaderValue;
use chrono::TimeZone;
use macro_user_id::cowlike::CowLike;

use super::*;

fn brain() -> BrainCaller {
    BrainCaller {
        user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com")
            .unwrap()
            .into_owned(),
        team_id: Uuid::from_u128(7),
    }
}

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
fn a_brain_call_names_its_wake_job_and_zone() {
    let wake = v7(now());
    let mut headers = HeaderMap::new();
    headers.insert(
        WAKE_HEADER,
        HeaderValue::from_str(&wake.to_string()).unwrap(),
    );
    headers.insert(TASK_HEADER, HeaderValue::from_static(" task-1 "));
    headers.insert(TIME_ZONE_HEADER, HeaderValue::from_static("Europe/Paris"));
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId(wake));
    assert_eq!(stamp.task_id.as_deref(), Some("task-1"));
    assert_eq!(stamp.time_zone, Some(chrono_tz::Europe::Paris));
    assert_eq!(stamp.team_id, Uuid::from_u128(7));
}

#[test]
fn a_call_naming_no_wake_goes_on_the_hours_wake_and_bad_values_are_dropped() {
    let mut headers = HeaderMap::new();
    headers.insert(WAKE_HEADER, HeaderValue::from_static("not-a-uuid"));
    headers.insert(TIME_ZONE_HEADER, HeaderValue::from_static("Mars/Olympus"));
    let long = "t".repeat(MAX_TASK_ID_CHARS + 1);
    headers.insert(TASK_HEADER, HeaderValue::from_str(&long).unwrap());
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId::unattributed(&brain().user_id, now()));
    assert_eq!(stamp.task_id, None);
    assert_eq!(stamp.time_zone, None);
}
