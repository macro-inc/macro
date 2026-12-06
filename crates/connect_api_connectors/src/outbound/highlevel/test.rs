use std::time::{Duration, Instant};

use super::{CACHE_CAP, RestError, TokenCache, refusal, version};

#[test]
fn conversations_keep_the_first_version() {
    assert_eq!(version(&["conversations", "search"]), "2021-04-15");
    assert_eq!(version(&["conversations", "messages"]), "2021-04-15");
    assert_eq!(version(&["contacts", "search"]), "2021-07-28");
    assert_eq!(version(&["oauth", "locationToken"]), "2021-07-28");
}

#[test]
fn a_401_naming_a_scope_is_a_refusal_and_any_other_asks_for_a_refresh() {
    let scope = br#"{"statusCode":401,"message":"This authClass type is not allowed to access this scope. Please reach out to the Platform team to get it added."}"#;
    match refusal(401, None, scope) {
        RestError::Api {
            status: 401,
            message,
            ..
        } => {
            assert!(message.starts_with("This authClass type is not allowed"));
            assert!(message.ends_with("(reconnect HighLevel to grant it)"));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        refusal(
            401,
            None,
            br#"{"message":"The token is not authorized for this scope."}"#
        ),
        RestError::Api { status: 401, .. }
    ));
    for body in [
        br#"{"statusCode":401,"message":"Invalid JWT"}"#.as_slice(),
        br#"{"message":"Unauthorized"}"#,
        b"<html>401</html>",
        b"",
    ] {
        assert!(matches!(refusal(401, None, body), RestError::Unauthorized));
    }
}

#[test]
fn other_failures_read_as_highlevel_put_them() {
    let message = |error| match error {
        RestError::Api {
            service, message, ..
        } => format!("{service}: {message}"),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        message(refusal(403, None, br#"{"message":"Forbidden resource"}"#)),
        "HighLevel API: Forbidden resource"
    );
    assert_eq!(
        message(refusal(
            422,
            None,
            br#"{"message":["email must be an email","phone must be a string"]}"#
        )),
        "HighLevel API: email must be an email; phone must be a string"
    );
    assert_eq!(
        message(refusal(400, None, br#"{"error":"Bad Request"}"#)),
        "HighLevel API: Bad Request"
    );
    assert_eq!(
        message(refusal(500, None, b"oops")),
        "HighLevel API: no message"
    );
    assert_eq!(
        message(refusal(429, Some(Duration::from_secs(7)), b"")),
        "HighLevel API: rate limited by HighLevel; try again in 7 seconds"
    );
    assert_eq!(
        message(refusal(429, None, b"")),
        "HighLevel API: rate limited by HighLevel; try again shortly"
    );
}

#[test]
fn a_minted_token_lasts_until_five_minutes_before_it_expires() {
    let start = Instant::now();
    let mut cache = TokenCache::default();
    cache.insert(
        "company",
        "loc1",
        "minted".into(),
        Duration::from_secs(3600),
        start,
    );
    let at = |seconds| start + Duration::from_secs(seconds);
    assert_eq!(
        cache.get("company", "loc1", at(0)).as_deref(),
        Some("minted")
    );
    assert_eq!(
        cache.get("company", "loc1", at(3299)).as_deref(),
        Some("minted")
    );
    assert_eq!(cache.get("company", "loc1", at(3300)), None);
    assert_eq!(cache.get("company", "loc2", at(0)), None);
    assert_eq!(cache.get("other-company", "loc1", at(0)), None);
}

#[test]
fn a_token_too_short_lived_is_not_kept_and_expired_ones_are_pruned() {
    let start = Instant::now();
    let mut cache = TokenCache::default();
    cache.insert(
        "company",
        "loc1",
        "a".into(),
        Duration::from_secs(300),
        start,
    );
    assert_eq!(cache.len(), 0);
    cache.insert(
        "company",
        "loc1",
        "a".into(),
        Duration::from_secs(400),
        start,
    );
    assert_eq!(cache.len(), 1);
    cache.insert(
        "company",
        "loc2",
        "b".into(),
        Duration::from_secs(3600),
        start + Duration::from_secs(200),
    );
    assert_eq!(cache.len(), 1);
    assert_eq!(
        cache
            .get("company", "loc2", start + Duration::from_secs(200))
            .as_deref(),
        Some("b")
    );
}

#[test]
fn a_full_cache_drops_the_soonest_to_expire() {
    let start = Instant::now();
    let mut cache = TokenCache::default();
    for index in 0..CACHE_CAP {
        cache.insert(
            "company",
            &format!("loc{index}"),
            "t".into(),
            Duration::from_secs(1000 + index as u64),
            start,
        );
    }
    assert_eq!(cache.len(), CACHE_CAP);
    cache.insert(
        "company",
        "new",
        "n".into(),
        Duration::from_secs(5000),
        start,
    );
    assert_eq!(cache.len(), CACHE_CAP);
    assert_eq!(cache.get("company", "loc0", start), None);
    assert_eq!(cache.get("company", "loc1", start).as_deref(), Some("t"));
    assert_eq!(cache.get("company", "new", start).as_deref(), Some("n"));
}
