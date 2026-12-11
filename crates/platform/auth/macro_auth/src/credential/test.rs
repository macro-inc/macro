use super::*;
use axum::http::Request;

/// What a request to `uri` with `headers` carries.
fn credential(uri: &str, headers: &[(&str, &str)]) -> Result<RequestCredential, CredentialError> {
    let mut request = Request::builder().uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let (mut parts, ()) = request.body(()).unwrap().into_parts();
    request_credential(&mut parts)
}

fn kind(uri: &str, headers: &[(&str, &str)]) -> Result<CredentialKind, CredentialError> {
    credential(uri, headers).map(|credential| credential.kind)
}

fn cookie(token: &str) -> String {
    format!("{}={token}", access_token_cookie_name())
}

fn user(token: &str, source: TokenSource) -> Result<CredentialKind, CredentialError> {
    Ok(CredentialKind::UserToken {
        token: token.to_owned(),
        source,
    })
}

#[test]
fn a_request_authenticates_with_its_first_user_token_by_source() {
    assert_eq!(kind("/x", &[]), Ok(CredentialKind::None));
    assert_eq!(
        kind("/x", &[("authorization", "Bearer one")]),
        user("one", TokenSource::Bearer)
    );
    assert_eq!(
        kind("/x", &[("authorization", "bearer one")]),
        user("one", TokenSource::Bearer)
    );
    assert_eq!(
        kind("/x?macro-api-token=one", &[]),
        user("one", TokenSource::Query)
    );
    assert_eq!(
        kind("/x", &[("cookie", &cookie("one"))]),
        user("one", TokenSource::Cookie)
    );
    // A percent-encoded key is the same key, and so is an encoded cookie.
    assert_eq!(
        kind("/x?macro%2Dapi%2Dtoken=one", &[]),
        user("one", TokenSource::Query)
    );
    let encoded_cookie = format!("{}=o%6Ee", access_token_cookie_name().replace('-', "%2D"));
    assert_eq!(
        kind("/x", &[("cookie", &encoded_cookie)]),
        user("one", TokenSource::Cookie)
    );
    // Keys are compared exactly once decoded: another case is another key.
    assert_eq!(
        kind("/x?Macro-Api-Token=one", &[]),
        Ok(CredentialKind::None)
    );
    // Query, then bearer, then cookie.
    let all = [
        ("authorization", "Bearer two"),
        ("cookie", &cookie("three") as &str),
    ];
    assert_eq!(
        kind("/x?macro-api-token=one", &all),
        user("one", TokenSource::Query)
    );
    assert_eq!(kind("/x", &all), user("two", TokenSource::Bearer));
}

/// Every user token is named, wherever it travels, so the scope check sees
/// a scoped one however many others ride beside it.
#[test]
fn every_user_token_in_the_request_is_named() {
    let carried = credential(
        "/x?macro%2Dapi%2Dtoken=junk&macro-api-token=one",
        &[
            ("authorization", "Bearer two"),
            ("cookie", &format!("{}; other=x", cookie("scoped"))),
            ("cookie", &cookie("one")),
        ],
    )
    .unwrap();
    assert_eq!(
        carried.kind,
        CredentialKind::UserToken {
            token: "junk".to_owned(),
            source: TokenSource::Query,
        }
    );
    assert_eq!(carried.user_tokens, ["junk", "one", "scoped", "two"]);
}

/// An ambient cookie never competes with an explicit credential of another
/// kind; explicit credentials of different kinds, or one header with
/// different values, are refused.
#[test]
fn explicit_credentials_of_different_kinds_are_refused() {
    let scoped_cookie = cookie("scoped");
    let with_cookie = credential(
        "/x",
        &[(BOT_TOKEN_HEADER, "bot"), ("cookie", &scoped_cookie)],
    )
    .unwrap();
    assert_eq!(with_cookie.kind, CredentialKind::Bot);
    assert_eq!(with_cookie.user_tokens, ["scoped"]);
    assert_eq!(
        kind(
            "/x",
            &[(USER_API_KEY_HEADER, "key"), ("cookie", &scoped_cookie)]
        ),
        Ok(CredentialKind::UserApiKey)
    );
    assert_eq!(
        kind(
            "/x",
            &[
                (INTERNAL_API_KEY_HEADER, "key"),
                (LEGACY_DSS_INTERNAL_API_KEY_HEADER, "key")
            ]
        ),
        Ok(CredentialKind::Internal)
    );
    assert_eq!(
        kind(
            "/x",
            &[("authorization", "Basic abc"), ("cookie", &scoped_cookie)]
        ),
        Ok(CredentialKind::MalformedAuthorization)
    );
    for (uri, headers) in [
        ("/x?macro-api-token=one", vec![(USER_API_KEY_HEADER, "key")]),
        (
            "/x",
            vec![("authorization", "Bearer one"), (BOT_TOKEN_HEADER, "bot")],
        ),
        (
            "/x",
            vec![(BOT_TOKEN_HEADER, "bot"), (HARNESS_TOKEN_HEADER, "harness")],
        ),
        (
            "/x",
            vec![(BOT_TOKEN_HEADER, "one"), (BOT_TOKEN_HEADER, "two")],
        ),
        (
            "/x",
            vec![
                (INTERNAL_API_KEY_HEADER, "one"),
                (LEGACY_DSS_INTERNAL_API_KEY_HEADER, "two"),
            ],
        ),
        (
            "/x",
            vec![("authorization", "Basic abc"), (BOT_TOKEN_HEADER, "bot")],
        ),
    ] {
        assert_eq!(
            kind(uri, &headers),
            Err(CredentialError::Conflicting),
            "{uri} {headers:?}"
        );
    }
}

/// Parsed once: a later reader gets the first reading, whatever happened to
/// the request in between.
#[test]
fn the_reading_is_kept_for_every_later_reader() {
    let (mut parts, ()) = Request::builder()
        .uri("/x")
        .header("authorization", "Bearer one")
        .body(())
        .unwrap()
        .into_parts();
    assert_eq!(
        request_credential(&mut parts).unwrap().kind,
        user("one", TokenSource::Bearer).unwrap()
    );
    parts
        .headers
        .insert("authorization", "Bearer two".parse().unwrap());
    assert_eq!(
        request_credential(&mut parts).unwrap().kind,
        user("one", TokenSource::Bearer).unwrap()
    );
}

/// A repeated access-token cookie authenticates with the last, as cookie
/// jars keep it: a domain-wide cookie beside a newer host-only one, in one
/// Cookie header or across several. Every one is still a user token.
#[test]
fn a_repeated_cookie_authenticates_with_the_last() {
    let name = access_token_cookie_name();
    for headers in [
        vec![("cookie", format!("{name}=stale; {name}=current"))],
        vec![
            ("cookie", format!("{name}=stale")),
            ("cookie", format!("{name}=current")),
        ],
    ] {
        let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let carried = credential("/x", &headers).unwrap();
        assert_eq!(carried.kind, user("current", TokenSource::Cookie).unwrap());
        assert_eq!(carried.user_tokens, ["current", "stale"]);
    }
}

/// The bearer and cookie the access-token extractors read: the first
/// bearer, else the last cookie, whatever else the request carries.
#[test]
fn access_token_sources_are_the_first_bearer_and_the_last_cookie() {
    let sources = |uri: &str, headers: &[(&str, &str)]| {
        let mut request = Request::builder().uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let (mut parts, ()) = request.body(()).unwrap().into_parts();
        access_token_sources(&mut parts)
    };
    let name = access_token_cookie_name();
    let cookies = format!("{name}=stale; {name}=current");
    assert_eq!(
        sources(
            "/x",
            &[("authorization", "Basic abc"), ("cookie", &cookies)]
        ),
        AccessTokenSources {
            bearer: None,
            cookie: Some("current".into()),
        }
    );
    assert_eq!(
        sources(
            "/x",
            &[
                ("authorization", "Bearer one"),
                (USER_API_KEY_HEADER, "key")
            ]
        ),
        AccessTokenSources {
            bearer: Some("one".into()),
            cookie: None,
        }
    );
    // An unreadable query hides neither.
    assert_eq!(
        sources("/x?%%", &[("authorization", "Bearer one")])
            .bearer
            .as_deref(),
        Some("one")
    );
}

const GRANT: &str = "0193b2a4-7c1e-7d3a-9f00-000000000001";
const OTHER_GRANT: &str = "0193b2a4-7c1e-7d3a-9f00-000000000002";

#[test]
fn an_account_manager_grant_travels_only_beside_a_user_api_key() {
    let delegated = credential(
        "/x",
        &[
            (USER_API_KEY_HEADER, "mak_agent"),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
    )
    .unwrap();
    assert_eq!(delegated.kind, CredentialKind::UserApiKey);
    assert_eq!(
        delegated.account_manager_grant,
        Some(uuid::Uuid::parse_str(GRANT).unwrap())
    );
    // An ambient cookie beside the key and grant still loses to the key.
    let scoped_cookie = cookie("scoped");
    assert_eq!(
        credential(
            "/x",
            &[
                (USER_API_KEY_HEADER, "mak_agent"),
                (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
                ("cookie", &scoped_cookie),
            ],
        )
        .unwrap()
        .account_manager_grant,
        Some(uuid::Uuid::parse_str(GRANT).unwrap())
    );
    assert_eq!(
        credential("/x", &[(USER_API_KEY_HEADER, "mak_agent")])
            .unwrap()
            .account_manager_grant,
        None
    );

    for headers in [
        vec![(ACCOUNT_MANAGER_GRANT_HEADER, GRANT)],
        vec![
            ("authorization", "Bearer one"),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
        vec![
            ("cookie", &scoped_cookie),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
        vec![
            (BOT_TOKEN_HEADER, "bot"),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
        vec![
            (HARNESS_TOKEN_HEADER, "harness"),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
        vec![
            (INTERNAL_API_KEY_HEADER, "internal"),
            (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
        ],
    ] {
        assert_eq!(
            kind("/x", &headers),
            Err(CredentialError::AccountManagerGrantWithoutUserApiKey),
            "{headers:?}"
        );
    }
}

#[test]
fn a_malformed_or_conflicting_account_manager_grant_is_refused() {
    for value in ["", "not-a-uuid", "mak_secret"] {
        assert_eq!(
            kind(
                "/x",
                &[
                    (USER_API_KEY_HEADER, "mak_agent"),
                    (ACCOUNT_MANAGER_GRANT_HEADER, value)
                ]
            ),
            Err(CredentialError::MalformedAccountManagerGrant),
            "{value}"
        );
    }
    assert_eq!(
        kind(
            "/x",
            &[
                (USER_API_KEY_HEADER, "mak_agent"),
                (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
                (ACCOUNT_MANAGER_GRANT_HEADER, OTHER_GRANT),
            ]
        ),
        Err(CredentialError::Conflicting)
    );
    assert_eq!(
        kind(
            "/x",
            &[
                (USER_API_KEY_HEADER, "mak_agent"),
                (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
                (ACCOUNT_MANAGER_GRANT_HEADER, GRANT),
            ]
        ),
        Ok(CredentialKind::UserApiKey)
    );
    assert_eq!(
        CredentialError::AccountManagerGrantWithoutUserApiKey.code(),
        "account_manager_grant_without_user_api_key"
    );
}

/// A cookie that names the access-token cookie but can't be read as it is a
/// credential that fails, not none: in another case, with no value to it,
/// with a value that doesn't decode, with its name encoded and its value
/// not. None of them is a user token.
#[test]
fn an_unreadable_access_token_cookie_is_a_credential_not_none() {
    let name = access_token_cookie_name();
    let upper = name.to_ascii_uppercase();
    let encoded = name.replace('-', "%2D");
    for header in [
        format!("{upper}=token"),
        format!("other=1;  {upper} = token ;x=2"),
        name.to_owned(),
        format!("other=1; {name}"),
        format!("{name}=%FF"),
        format!("{encoded}=%FF"),
        format!("{}=%FF", encoded.to_ascii_uppercase()),
    ] {
        let carried = credential("/x", &[("cookie", &header)]).unwrap();
        assert_eq!(carried.kind, CredentialKind::UnreadableCookie, "{header}");
        assert!(carried.user_tokens.is_empty(), "{header}");
    }
}

/// An access-token cookie that reads authenticates, whatever unreadable one
/// is beside it, and the access-token extractors read it alone.
#[test]
fn a_readable_access_token_cookie_wins_over_an_unreadable_one() {
    let name = access_token_cookie_name();
    let upper = name.to_ascii_uppercase();
    for header in [
        format!("{upper}=junk; {name}=token"),
        format!("{name}=token; {upper}=junk"),
        format!("{name}=token; {name}=%FF"),
    ] {
        let carried = credential("/x", &[("cookie", &header)]).unwrap();
        assert_eq!(
            carried.kind,
            user("token", TokenSource::Cookie).unwrap(),
            "{header}"
        );
        assert_eq!(carried.user_tokens, ["token"], "{header}");
    }
}

/// An unreadable cookie is ambient, like the cookie: an explicit credential
/// authenticates beside it, of any kind, and no conflict is found.
#[test]
fn an_unreadable_access_token_cookie_never_competes_with_an_explicit_credential() {
    let junk = access_token_cookie_name().to_ascii_uppercase() + "=junk";
    assert_eq!(
        kind("/x", &[("authorization", "Bearer one"), ("cookie", &junk)]),
        user("one", TokenSource::Bearer)
    );
    assert_eq!(
        kind("/x", &[(BOT_TOKEN_HEADER, "bot"), ("cookie", &junk)]),
        Ok(CredentialKind::Bot)
    );
    assert_eq!(
        kind("/x", &[("authorization", "Basic abc"), ("cookie", &junk)]),
        Ok(CredentialKind::MalformedAuthorization)
    );
}

/// Only the access-token cookie's own name, in any case, is read: a longer
/// name that contains it, or another cookie, is no credential.
#[test]
fn other_cookies_are_no_credential() {
    let name = access_token_cookie_name();
    for header in [
        format!("x-{name}=1"),
        format!("{name}x=1"),
        format!("{name}2"),
        "macro-refresh-token=1; theme=dark".to_owned(),
        "=1".to_owned(),
        ";;".to_owned(),
    ] {
        assert_eq!(
            kind("/x", &[("cookie", &header)]),
            Ok(CredentialKind::None),
            "{header}"
        );
    }
}

/// A Cookie header with bytes beyond visible ASCII is still read: a UTF-8
/// cookie beside the session's doesn't hide it, and such bytes in the
/// session cookie's own value make a token that fails, not none.
#[test]
fn a_cookie_header_beyond_visible_ascii_is_still_read() {
    let name = access_token_cookie_name();
    assert_eq!(
        kind("/x", &[("cookie", &format!("other=é; {name}=token"))]),
        user("token", TokenSource::Cookie)
    );
    let carried = credential("/x", &[("cookie", &format!("{name}=tok\u{e9}n"))]).unwrap();
    assert!(
        matches!(
            &carried.kind,
            CredentialKind::UserToken { token, source: TokenSource::Cookie } if token.starts_with("tok")
        ),
        "{:?}",
        carried.kind
    );
}
