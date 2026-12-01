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
fn a_brain_call_names_its_wake() {
    let wake = v7(now());
    let mut headers = HeaderMap::new();
    headers.insert(
        WAKE_HEADER,
        HeaderValue::from_str(&wake.to_string()).unwrap(),
    );
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId(wake));
    assert_eq!(stamp.team_id, Uuid::from_u128(7));
}

#[test]
fn a_call_naming_no_wake_goes_on_the_hours_wake() {
    let mut headers = HeaderMap::new();
    headers.insert(WAKE_HEADER, HeaderValue::from_static("not-a-uuid"));
    let stamp = stamp_of(&headers, &brain(), now());
    assert_eq!(stamp.wake, WakeId::unattributed(&brain().user_id, now()));
}
