use super::*;
use uuid::Uuid;

fn key() -> CascadeHeaderKey {
    CascadeHeaderKey::derive(b"fixture secret").unwrap()
}

fn cascade() -> Cascade {
    Cascade::root(Uuid::now_v7(), Uuid::now_v7())
        .child(Uuid::now_v7(), Uuid::now_v7())
        .unwrap()
}

#[test]
fn a_signed_header_verifies_to_its_cascade() {
    let cascade = cascade();
    let value = key().sign(&cascade).unwrap();
    assert!(value.starts_with("v1."));
    assert_eq!(key().verify(&value), Some(cascade));
    assert_eq!(key().verify(&format!("  {value}\r\n")), Some(cascade));
}

#[test]
fn a_forged_altered_or_foreign_header_is_ignored() {
    let cascade = cascade();
    let value = key().sign(&cascade).unwrap();
    let other = CascadeHeaderKey::derive(b"another secret").unwrap();
    assert_eq!(other.verify(&value), None);
    // Another payload under the same tag.
    let forged = key().sign(&self::cascade()).unwrap();
    let (_, tag) = value.rsplit_once('.').unwrap();
    let (body, _) = forged.rsplit_once('.').unwrap();
    assert_eq!(key().verify(&format!("{body}.{tag}")), None);
    for garbage in [
        "",
        "v1",
        "v1..",
        "v2.abc.def",
        "v1.abc",
        "v1.a b.c",
        "v1.abc.def.ghi",
    ] {
        assert_eq!(key().verify(garbage), None, "{garbage:?}");
    }
    assert!(CascadeHeaderKey::derive(b"").is_none());
}

#[test]
fn a_message_s_headers_yield_the_verified_cascade() {
    let cascade = cascade();
    let value = key().sign(&cascade).unwrap();
    let headers = serde_json::json!([
        { "name": "Subject", "value": "hello" },
        { "name": "x-macro-cascade", "value": value },
    ]);
    assert_eq!(key().from_headers(Some(&headers)), Some(cascade));
    let unsigned = serde_json::json!([{ "name": "X-Macro-Cascade", "value": "v1.abc.def" }]);
    assert_eq!(key().from_headers(Some(&unsigned)), None);
    assert_eq!(key().from_headers(None), None);
}

#[test]
fn a_received_message_event_is_stamped_only_by_a_verified_header() {
    use crate::events::EmailMacroEvent;
    let cascade = cascade();
    let headers =
        serde_json::json!([{ "name": "X-Macro-Cascade", "value": key().sign(&cascade).unwrap() }]);
    let event = reindex().with_cascade(key().from_headers(Some(&headers)));
    assert_eq!(
        macro_event_broker_core::MacroEvent::event(&event).cascade,
        Some(cascade)
    );
    let unstamped = reindex().with_cascade(None);
    assert_eq!(
        macro_event_broker_core::MacroEvent::event(&unstamped).cascade,
        None
    );
}

fn reindex() -> crate::events::EmailMacroEvent {
    crate::events::EmailMacroEvent::thread_reindex_requested(
        Uuid::now_v7(),
        macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap(),
        Uuid::now_v7(),
    )
}

#[test]
fn a_header_is_good_for_a_week_from_signing() {
    let cascade = cascade();
    // Whole seconds, as the header keeps them.
    let signed_at =
        DateTime::from_timestamp((Utc::now() - Duration::days(3)).timestamp(), 0).unwrap();
    let value = key().sign_at(&cascade, signed_at).unwrap();
    assert_eq!(key().verify_at(&value, signed_at), Some(cascade));
    assert_eq!(key().verify_at(&value, signed_at + MAX_AGE), Some(cascade));
    // Copied onto other mail later, it no longer counts.
    assert_eq!(
        key().verify_at(&value, signed_at + MAX_AGE + Duration::seconds(1)),
        None
    );
    // Nor before it was signed, beyond a little clock skew.
    assert_eq!(
        key().verify_at(&value, signed_at - Duration::hours(1)),
        None
    );
    assert_eq!(
        key().verify_at(&value, signed_at - Duration::minutes(1)),
        Some(cascade)
    );
}
