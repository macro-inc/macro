use chrono::TimeZone as _;

use super::*;

#[test]
fn a_bound_is_an_instant_or_a_utc_date() {
    assert_eq!(
        instant("2026-11-25").unwrap(),
        Utc.with_ymd_and_hms(2026, 11, 25, 0, 0, 0).unwrap()
    );
    assert_eq!(
        instant("2026-12-01T06:30:00Z").unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 1, 6, 30, 0).unwrap()
    );
    assert_eq!(
        instant("2026-12-01T07:30:00+01:00").unwrap(),
        Utc.with_ymd_and_hms(2026, 12, 1, 6, 30, 0).unwrap()
    );
    for text in ["yesterday", "2026-13-01", ""] {
        assert!(instant(text).is_err(), "{text}");
    }
}
