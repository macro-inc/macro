use super::*;
use chrono_tz::{America::Los_Angeles, Europe::Berlin, Pacific::Auckland, UTC};

fn at(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .unwrap()
        .with_timezone(&Utc)
}

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

#[test]
fn a_whole_day_at_midnight_utc_is_that_day_in_every_zone() {
    let whole_day = DateValue::new(at("2026-11-24T00:00:00Z"));
    assert!(whole_day.is_stored_day());
    for zone in [Los_Angeles, Berlin, Auckland, UTC] {
        assert_eq!(whole_day.day_in(zone), date("2026-11-24"), "{zone}");
    }
}

#[test]
fn other_values_name_the_day_their_instant_falls_on() {
    // A time picked at 00:00 UTC, and a whole day held at Los Angeles midnight
    // as dates were written there before.
    let timed = DateValue::with_time(at("2026-11-24T00:00:00Z"));
    let older = DateValue::new(at("2026-11-24T08:00:00Z"));
    assert!(!timed.is_stored_day());
    assert!(!older.is_stored_day());
    for (zone, timed_day, older_day) in [
        (Los_Angeles, "2026-11-23", "2026-11-24"),
        (Berlin, "2026-11-24", "2026-11-24"),
        (Auckland, "2026-11-24", "2026-11-24"),
        (UTC, "2026-11-24", "2026-11-24"),
    ] {
        assert_eq!(timed.day_in(zone), date(timed_day), "{zone}");
        assert_eq!(older.day_in(zone), date(older_day), "{zone}");
    }
}
