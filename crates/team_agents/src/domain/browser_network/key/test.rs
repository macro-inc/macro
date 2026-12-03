use super::*;

#[test]
fn a_minted_key_parses_back_and_hashes_the_same() {
    let key = BrowserNetworkKey::mint();
    assert!(key.expose().starts_with("mbn_"));
    assert_eq!(key.expose().len(), 4 + 64);
    let parsed = BrowserNetworkKey::parse(key.expose()).unwrap();
    assert_eq!(parsed.hash(), key.hash());
    assert_ne!(BrowserNetworkKey::mint().hash(), key.hash());
}

#[test]
fn only_a_keys_shape_parses() {
    // An agent's Macro API key, an empty header, a short or uppercase key.
    for value in [
        "macro_api_key_123",
        "",
        "mbn_",
        "mbn_abc",
        &format!("mbn_{}", "A".repeat(64)),
        &format!("mbn_{}", "0".repeat(65)),
    ] {
        assert!(BrowserNetworkKey::parse(value).is_none(), "{value}");
    }
    assert!(BrowserNetworkKey::parse(&format!("mbn_{}", "0f".repeat(32))).is_some());
}

#[test]
fn debug_never_shows_the_key() {
    let key = BrowserNetworkKey::mint();
    assert!(!format!("{key:?}").contains(key.expose()));
}
