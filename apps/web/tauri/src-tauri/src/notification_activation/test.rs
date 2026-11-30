use navigation_plugin::scheme::MacroScheme;
use url::Url;

use super::{activation_url, notification_id};

/// The frontend opens a notification from a `navigate` to `/notification`
/// whose query names it; the id must survive encoding unchanged.
#[test]
fn a_clicked_notification_navigates_to_the_notification_it_names() {
    let url = activation_url("01a2-b&c=d e");
    let scheme = MacroScheme::new(url).unwrap();

    assert_eq!(scheme.0.path(), "/notification");
    assert_eq!(notification_id(&scheme.0).as_deref(), Some("01a2-b&c=d e"));
}

#[test]
fn repeated_deliveries_of_a_notification_are_distinct() {
    assert_ne!(activation_url("same"), activation_url("same"));
}

#[test]
fn other_links_name_no_notification() {
    for link in [
        "macro:///notification",
        "macro:///notification?notificationId=",
        "macro:///app/channel/01a2?notificationId=01a2",
    ] {
        assert_eq!(notification_id(&Url::parse(link).unwrap()), None, "{link}");
    }
}
