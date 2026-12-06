use chrono::NaiveDate;

use super::*;

#[test]
fn period_is_a_utc_calendar_month() {
    let now = "2026-12-31T23:59:59Z".parse().unwrap();
    let december = Period::parse(None, now).unwrap();
    assert_eq!(december.label(), "2026-12");
    assert_eq!(
        december.starts_at().to_rfc3339(),
        "2026-12-01T00:00:00+00:00"
    );
    assert_eq!(december.ends_at().to_rfc3339(), "2027-01-01T00:00:00+00:00");
    assert_eq!(
        Period::parse(Some("2026-02"), now).unwrap().end(),
        NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()
    );
    for bad in [
        "",
        "2026",
        "2026-13",
        "2026-00",
        "26-01",
        "2026-1",
        "+026-01",
        "2026-01-01",
    ] {
        assert!(Period::parse(Some(bad), now).is_err(), "{bad}");
    }
}

#[test]
fn labels_refuse_control_characters_and_overlong_names() {
    for bad in ["a\0b", "line\nbreak", "tab\there", "\u{7f}"] {
        assert!(valid_name(bad).is_err(), "{bad:?}");
        assert!(valid_key_name(Some(bad)).is_err(), "{bad:?}");
    }
    assert!(valid_name(&"x".repeat(201)).is_err());
    assert_eq!(valid_name(" Acme, Inc. ").unwrap(), "Acme, Inc.");
    assert_eq!(
        valid_key_name(Some(" ci key ")).unwrap().as_deref(),
        Some("ci key")
    );
}
