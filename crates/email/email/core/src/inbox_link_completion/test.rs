use super::*;

#[test]
fn a_token_round_trips_through_its_url_form() {
    let token = LinkCompletionToken::generate();
    let encoded = token.encode();
    assert_eq!(encoded.len(), 43);
    assert!(
        encoded
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    let parsed: LinkCompletionToken = encoded.parse().unwrap();
    assert_eq!(parsed, token);
}

#[test]
fn tokens_are_not_repeated() {
    assert_ne!(
        LinkCompletionToken::generate(),
        LinkCompletionToken::generate()
    );
}

#[test]
fn strings_that_are_not_tokens_are_refused() {
    let token = LinkCompletionToken::generate().encode();
    for bad in [
        String::new(),
        "not a token".to_owned(),
        token[..42].to_owned(),
        format!("{token}A"),
        format!("{token}="),
        uuid::Uuid::now_v7().to_string(),
    ] {
        assert!(bad.parse::<LinkCompletionToken>().is_err(), "{bad:?}");
    }
}

#[test]
fn only_the_token_a_digest_was_taken_from_proves_it() {
    let token = LinkCompletionToken::generate();
    let digest = token.digest();
    assert!(digest.proves(&token));
    assert!(!digest.proves(&LinkCompletionToken::generate()));

    let stored = LinkCompletionDigest::from_stored(digest.as_bytes()).unwrap();
    assert!(completes(Some(&stored), Some(&token)));
    assert!(!completes(Some(&stored), None));
    assert!(!completes(None, Some(&token)));
    assert!(!completes(None, None));
    assert!(LinkCompletionDigest::from_stored(&[0; 31]).is_none());
}

#[test]
fn debug_output_never_shows_the_token() {
    let token = LinkCompletionToken::generate();
    assert!(!format!("{token:?}").contains(&token.encode()));
}

#[test]
fn a_token_deserializes_from_its_url_form() {
    #[derive(serde::Deserialize)]
    struct Query {
        token: LinkCompletionToken,
    }
    let token = LinkCompletionToken::generate();
    let query: Query =
        serde_json::from_value(serde_json::json!({ "token": token.encode() })).unwrap();
    assert_eq!(query.token, token);
    assert!(serde_json::from_value::<Query>(serde_json::json!({ "token": "nope" })).is_err());
}
