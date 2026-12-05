use super::*;

#[test]
fn only_the_clone_token_shape_parses() {
    for raw in [
        String::new(),
        "mct_".to_owned(),
        format!("mct_{}", "a".repeat(63)),
        format!("mct_{}", "g".repeat(64)),
        format!("mct_{}", "A".repeat(64)),
        format!("mct_{}\n", "a".repeat(64)),
        format!("mrt_{}", "a".repeat(64)),
    ] {
        assert!(CloneToken::parse(raw).is_err());
    }
    assert!(CloneToken::claims("mct_x"));
    assert!(!CloneToken::claims(&format!("mrt_{}", "a".repeat(64))));
}

#[test]
fn a_minted_token_parses_back_hashes_alike_and_hides_debug() {
    let token = CloneToken::generate();
    let restored = CloneToken::parse(token.expose().to_owned()).expect("minted token");
    assert_eq!(token.hash(), restored.hash());
    assert_ne!(token.hash(), CloneToken::generate().hash());
    assert_eq!(format!("{token:?}"), "CloneToken(redacted)");
    assert_eq!(
        serde_json::to_string(&token).unwrap(),
        format!("\"{}\"", token.expose())
    );
}
