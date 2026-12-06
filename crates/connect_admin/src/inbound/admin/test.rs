use axum::http::{HeaderMap, HeaderValue};

use super::*;

#[test]
fn client_ip_is_the_last_forwarded_entry() {
    let bucket = |values: &[&str]| {
        let mut headers = HeaderMap::new();
        for value in values {
            headers.append("x-forwarded-for", HeaderValue::from_str(value).unwrap());
        }
        client_ip_bucket(&headers)
    };
    assert_eq!(bucket(&["1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6, 1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["6.6.6.6", "1.1.1.1"]), "ip:1.1.1.1");
    assert_eq!(bucket(&["2001:db8::1"]), "ip:2001:db8::1");
    assert_eq!(bucket(&[]), "ip:unknown");
    assert_eq!(bucket(&["1.1.1.1, nonsense"]), "ip:unknown");
}

/// Pins a rendered page under `snapshots/<name>.snap`, named so that moving a
/// test or a module doesn't rename its snapshot.
pub(crate) fn assert_page(name: &str, page: &str) {
    let mut settings = insta::Settings::clone_current();
    settings.set_snapshot_path(concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots"));
    settings.set_prepend_module_to_snapshot(false);
    settings.bind(|| insta::assert_snapshot!(name, page));
}
