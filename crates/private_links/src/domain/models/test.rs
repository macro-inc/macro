use super::{AppPath, PrivateLinkToken};
use std::str::FromStr;

const DOCUMENT_ID: &str = "0190f5a4-0000-7000-8000-000000000001";

#[test]
fn paths_to_the_item_are_accepted() {
    for path in [
        "/md/0190f5a4-0000-7000-8000-000000000001",
        "/task/0190f5a4-0000-7000-8000-000000000001",
        "/channel/0190f5a4-0000-7000-8000-000000000001?channel_message_id=m1&channel_thread_id=t1",
        "/channel/0190f5a4-0000-7000-8000-000000000001?s0.channels.messageId=m1",
        "/projects/0190f5a4-0000-7000-8000-000000000001/tasks",
    ] {
        assert_eq!(
            AppPath::parse(path, DOCUMENT_ID)
                .map(|p| p.as_str().to_owned())
                .ok(),
            Some(path.to_owned()),
            "{path}"
        );
    }
}

#[test]
fn paths_elsewhere_are_refused() {
    for path in [
        "",
        "md/0190f5a4-0000-7000-8000-000000000001",
        "https://evil.example.com/app/md/0190f5a4-0000-7000-8000-000000000001",
        "//evil.example.com/md/0190f5a4-0000-7000-8000-000000000001",
        "javascript:alert(1)//0190f5a4-0000-7000-8000-000000000001",
        "/md/0190f5a4-0000-7000-8000-000000000001#fragment",
        "/md/0190f5a4-0000-7000-8000-000000000001/../../settings/api-keys",
        "/md/0190f5a4-0000-7000-8000-000000000001/%2e%2e/x",
        "/md/0190f5a4-0000-7000-8000-000000000001/~/mail/new",
        "/md/0190f5a4-0000-7000-8000-000000000001\\..\\x",
        // A page that doesn't name the item.
        "/md/0190f5a4-0000-7000-8000-000000000002",
        "/settings/api-keys?id=0190f5a4-0000-7000-8000-000000000001",
    ] {
        assert!(AppPath::parse(path, DOCUMENT_ID).is_err(), "{path}");
    }
}

#[test]
fn overlong_paths_are_refused() {
    let path = format!("/md/{DOCUMENT_ID}?q={}", "a".repeat(2048));

    assert!(AppPath::parse(&path, DOCUMENT_ID).is_err());
}

#[test]
fn generated_tokens_parse_and_differ() {
    let first = PrivateLinkToken::generate();
    let second = PrivateLinkToken::generate();

    assert_eq!(
        PrivateLinkToken::from_str(first.as_str()).ok(),
        Some(first.clone())
    );
    assert_ne!(first, second);
}

#[test]
fn malformed_tokens_are_not_found() {
    for token in [
        "",
        "short",
        "abcdefghijklmnopqrstu!",
        "abcdefghijklmnopqrstuvw",
    ] {
        assert!(PrivateLinkToken::from_str(token).is_err(), "{token}");
    }
}

#[test]
fn only_location_keys_stay_in_the_query() {
    let path = AppPath::parse(
        "/channel/0190f5a4-0000-7000-8000-000000000001?join_call=1&channel_message_id=m1&referral_code=r&open_call_tab",
        DOCUMENT_ID,
    )
    .expect("path");

    assert_eq!(
        path.as_str(),
        "/channel/0190f5a4-0000-7000-8000-000000000001?channel_message_id=m1"
    );
}

#[test]
fn a_query_with_nothing_to_keep_is_dropped() {
    let path = AppPath::parse(
        "/md/0190f5a4-0000-7000-8000-000000000001?join_call=1",
        DOCUMENT_ID,
    )
    .expect("path");

    assert_eq!(path.as_str(), "/md/0190f5a4-0000-7000-8000-000000000001");
}
