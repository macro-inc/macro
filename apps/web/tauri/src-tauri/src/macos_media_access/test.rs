use super::*;

#[test]
fn an_unasked_user_is_asked_rather_than_refused() {
    assert_eq!(access_from_status(NOT_DETERMINED), None);
}

#[test]
fn statuses_map_to_what_capture_may_do() {
    assert_eq!(access_from_status(AUTHORIZED), Some(MediaAccess::Granted));
    assert_eq!(access_from_status(DENIED), Some(MediaAccess::Denied));
    assert_eq!(
        access_from_status(RESTRICTED),
        Some(MediaAccess::Restricted)
    );
}

#[test]
fn an_unknown_status_leaves_capture_to_chromium() {
    assert_eq!(access_from_status(99), Some(MediaAccess::Unknown));
}
