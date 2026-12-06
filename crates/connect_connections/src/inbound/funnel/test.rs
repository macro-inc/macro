use chrono::TimeZone as _;

use super::*;

fn query(from: Option<&str>, to: Option<&str>) -> FunnelQuery {
    FunnelQuery {
        app_id: None,
        from: from.map(str::to_owned),
        to: to.map(str::to_owned),
        customer_id: None,
    }
}

#[test]
fn a_window_takes_dates_or_instants_and_defaults_to_the_last_30_days() {
    let now = Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap();
    assert_eq!(
        window(&query(None, None), now).unwrap(),
        (now - Duration::days(30), now)
    );
    assert_eq!(
        window(
            &query(Some("2026-11-25"), Some("2026-12-01T06:30:00Z")),
            now
        )
        .unwrap(),
        (
            Utc.with_ymd_and_hms(2026, 11, 25, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 1, 6, 30, 0).unwrap()
        )
    );
    for (from, to) in [
        (Some("2026-12-02"), Some("2026-12-01")),
        (Some("2025-01-01"), Some("2026-12-01")),
        (Some("yesterday"), None),
    ] {
        assert!(window(&query(from, to), now).is_err(), "{from:?} {to:?}");
    }
}
