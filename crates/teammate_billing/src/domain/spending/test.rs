use super::*;

#[test]
fn a_month_runs_from_its_first_day_to_the_next_months() {
    let month = Month::parse("2026-12").unwrap();
    assert_eq!(month.start, NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
    assert_eq!(month.end, NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
    assert_eq!(
        Month::of(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()),
        month
    );
    assert_eq!(month.ends_at() - month.starts_at(), TimeDelta::days(31));
    assert!(Month::parse("December").is_err());
}

#[test]
fn a_limit_is_positive_dollars() {
    assert_eq!(
        Budget::new(5_000, "USD").unwrap().monthly_limit_minor,
        5_000
    );
    assert!(Budget::new(0, "USD").is_err());
    assert!(Budget::new(5_000, "EUR").is_err());
}
