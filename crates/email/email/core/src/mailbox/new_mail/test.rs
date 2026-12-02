use super::*;

#[test]
fn unread_mail_notifies_until_it_was_dated_more_than_seven_days_before_it_was_stored() {
    let stored_at = DateTime::parse_from_rfc3339("2026-11-26T13:20:00Z")
        .unwrap()
        .to_utc();

    assert!(notifies_as_new_mail(false, Some(stored_at), stored_at));
    assert!(notifies_as_new_mail(
        false,
        Some(stored_at - Duration::days(7)),
        stored_at
    ));
    assert!(!notifies_as_new_mail(
        false,
        Some(stored_at - Duration::days(7) - Duration::seconds(1)),
        stored_at
    ));
    assert!(!notifies_as_new_mail(
        false,
        Some(stored_at - Duration::days(300)),
        stored_at
    ));
}

#[test]
fn read_mail_never_notifies() {
    let stored_at = DateTime::parse_from_rfc3339("2026-11-26T13:20:00Z")
        .unwrap()
        .to_utc();

    assert!(!notifies_as_new_mail(true, Some(stored_at), stored_at));
    assert!(!notifies_as_new_mail(true, None, stored_at));
}

#[test]
fn mail_without_a_date_or_dated_after_it_was_stored_notifies() {
    let stored_at = DateTime::parse_from_rfc3339("2026-11-26T13:20:00Z")
        .unwrap()
        .to_utc();

    assert!(notifies_as_new_mail(false, None, stored_at));
    assert!(notifies_as_new_mail(
        false,
        Some(stored_at + Duration::hours(2)),
        stored_at
    ));
}
