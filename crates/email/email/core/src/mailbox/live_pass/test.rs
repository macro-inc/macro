use super::*;
use chrono::{Duration, TimeZone};

fn round_started() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 9, 11, 16, 0).unwrap()
}

#[test]
fn mail_the_live_pass_lists_is_new_mail_and_older_mail_is_the_rounds() {
    let started = round_started();
    let window = started - Duration::seconds(LOOK_BACK_SECONDS);

    assert!(belongs_to_round(
        Some(window - Duration::seconds(1)),
        started
    ));
    assert!(!belongs_to_round(Some(window), started));
    assert!(!belongs_to_round(
        Some(started + Duration::hours(8)),
        started
    ));
}

#[test]
fn undated_mail_is_the_rounds() {
    assert!(belongs_to_round(None, round_started()));
}
