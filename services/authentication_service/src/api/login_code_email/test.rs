use super::*;
use axum::extract::Query;
use std::collections::HashMap;

/// What axum's `Query` hands the limiter and the handler for a raw query.
fn query_email(raw_query: &str) -> String {
    let uri: axum::http::Uri = format!("/oauth/passwordless/123456?{raw_query}")
        .parse()
        .unwrap();
    let Query(params) = Query::<HashMap<String, String>>::try_from_uri(&uri).unwrap();
    params["email"].clone()
}

#[test]
fn a_plain_address_is_kept_lowercased() {
    let email = LoginCodeEmail::parse(&query_email("email=Alice%40Example.com")).unwrap();
    assert_eq!(email.address(), "alice@example.com");
    assert_eq!(email.limit_key(), "alice@example.com");
}

#[test]
fn an_alias_shares_the_unaliased_limit() {
    let email = LoginCodeEmail::parse(&query_email("email=alice%2Bwork%40example.com")).unwrap();
    assert_eq!(email.address(), "alice+work@example.com");
    assert_eq!(email.limit_key(), "alice@example.com");
}

/// The bypass: each double-encoded spelling of one address used to get its
/// own rate-limit bucket and still resolve to that address's code.
#[test]
fn double_encoded_spellings_are_refused() {
    for raw in [
        "email=a%256Cice%40example.com",
        "email=a%256cice%40example.com",
        "email=alice%40example%252ecom",
        "email=alice%252Bx%40example.com",
        "email=%2561lice%40example.com",
    ] {
        assert_eq!(
            LoginCodeEmail::parse(&query_email(raw)),
            Err(InvalidLoginCodeEmail::PercentEscape),
            "{raw}"
        );
    }
}

#[test]
fn a_malformed_address_is_refused() {
    for raw in [
        "email=alice",
        "email=alice%40",
        "email=alice%40%40example.com",
        "email=",
    ] {
        assert_eq!(
            LoginCodeEmail::parse(&query_email(raw)),
            Err(InvalidLoginCodeEmail::Invalid),
            "{raw}"
        );
    }
}
