use std::collections::HashMap;

use crate::error::ContextError;
use crate::purpose::{ContextKey, Purpose};
use crate::types::SchemeVersion;

use super::EncryptionContext;

const AGENT_API_KEY: Purpose = Purpose::new("agent-api-key");
const BOT_ID: ContextKey = ContextKey::new("bot-id");
const PROVIDER: ContextKey = ContextKey::new("provider");
const VERSION: SchemeVersion = SchemeVersion::new(1);

#[test]
fn the_standard_kms_map_prefixes_every_key_with_macro() {
    let context = EncryptionContext::new(
        AGENT_API_KEY,
        SchemeVersion::new(3),
        &[(BOT_ID, "bot-1"), (PROVIDER, "anthropic")],
    )
    .unwrap();

    assert_eq!(
        context.kms_map(),
        HashMap::from([
            ("macro:purpose".to_owned(), "agent-api-key".to_owned()),
            ("macro:encryption-version".to_owned(), "3".to_owned()),
            ("macro:bot-id".to_owned(), "bot-1".to_owned()),
            ("macro:provider".to_owned(), "anthropic".to_owned()),
        ])
    );
}

#[test]
fn the_standard_associated_data_is_length_prefixed_in_key_order() {
    let context = EncryptionContext::new(
        AGENT_API_KEY,
        VERSION,
        &[(BOT_ID, "bot-1"), (PROVIDER, "anthropic")],
    )
    .unwrap();

    let expected: Vec<u8> = [
        &[0, 0, 0, 13][..],
        b"agent-api-key",
        &[0, 0, 0, 2],
        &[0, 1],
        &[0, 0, 0, 6],
        b"bot-id",
        &[0, 0, 0, 5],
        b"bot-1",
        &[0, 0, 0, 8],
        b"provider",
        &[0, 0, 0, 9],
        b"anthropic",
    ]
    .concat();
    assert_eq!(context.associated_data(), expected);
}

#[test]
fn bindings_in_any_order_give_the_same_map_and_associated_data() {
    let forward = EncryptionContext::new(
        AGENT_API_KEY,
        VERSION,
        &[(BOT_ID, "bot-1"), (PROVIDER, "anthropic")],
    )
    .unwrap();
    let backward = EncryptionContext::new(
        AGENT_API_KEY,
        VERSION,
        &[(PROVIDER, "anthropic"), (BOT_ID, "bot-1")],
    )
    .unwrap();

    assert_eq!(forward.kms_map(), backward.kms_map());
    assert_eq!(forward.associated_data(), backward.associated_data());
    assert_eq!(forward, backward);
}

#[test]
fn unmigrated_passes_its_map_and_associated_data_through_untouched() {
    let old_map = HashMap::from([
        ("purpose".to_owned(), "legacy-token".to_owned()),
        ("owner".to_owned(), "macro|alice@example.com".to_owned()),
    ]);
    let old_associated_data = br#"["legacy-token",1,"macro|alice@example.com"]"#.to_vec();

    let context = EncryptionContext::unmigrated(
        Purpose::new("legacy-token"),
        VERSION,
        old_map.clone(),
        Some(old_associated_data.clone()),
    )
    .unwrap();

    assert_eq!(context.kms_map(), old_map);
    assert_eq!(context.associated_data(), old_associated_data);
    assert_eq!(context.version(), VERSION);
}

#[test]
fn unmigrated_without_associated_data_encodes_its_sorted_map() {
    let context = EncryptionContext::unmigrated(
        Purpose::new("legacy-token"),
        VERSION,
        HashMap::from([
            ("owner".to_owned(), "alice".to_owned()),
            ("app".to_owned(), "macro".to_owned()),
        ]),
        None,
    )
    .unwrap();

    let expected: Vec<u8> = [
        &[0, 0, 0, 12][..],
        b"legacy-token",
        &[0, 0, 0, 2],
        &[0, 1],
        &[0, 0, 0, 3],
        b"app",
        &[0, 0, 0, 5],
        b"macro",
        &[0, 0, 0, 5],
        b"owner",
        &[0, 0, 0, 5],
        b"alice",
    ]
    .concat();
    assert_eq!(context.associated_data(), expected);
}

#[test]
fn a_context_without_bindings_is_refused() {
    let standard = EncryptionContext::new(AGENT_API_KEY, VERSION, &[]);
    let unmigrated = EncryptionContext::unmigrated(AGENT_API_KEY, VERSION, HashMap::new(), None);

    assert_eq!(standard.unwrap_err(), ContextError::NoBindings);
    assert_eq!(unmigrated.unwrap_err(), ContextError::NoBindings);
}

#[test]
fn a_key_bound_twice_is_refused() {
    let result = EncryptionContext::new(
        AGENT_API_KEY,
        VERSION,
        &[(BOT_ID, "bot-1"), (BOT_ID, "bot-2")],
    );

    assert_eq!(
        result.unwrap_err(),
        ContextError::DuplicateKey("bot-id".to_owned())
    );
}

#[test]
fn empty_nul_and_overlong_values_are_refused() {
    let longest = "x".repeat(8192);
    let overlong = "x".repeat(8193);

    let empty = EncryptionContext::new(AGENT_API_KEY, VERSION, &[(BOT_ID, "")]);
    let nul = EncryptionContext::new(AGENT_API_KEY, VERSION, &[(BOT_ID, "bot\0-1")]);
    let too_long = EncryptionContext::new(AGENT_API_KEY, VERSION, &[(BOT_ID, overlong.as_str())]);
    let at_limit = EncryptionContext::new(AGENT_API_KEY, VERSION, &[(BOT_ID, longest.as_str())]);
    let unmigrated_empty = EncryptionContext::unmigrated(
        AGENT_API_KEY,
        VERSION,
        HashMap::from([("owner".to_owned(), String::new())]),
        None,
    );

    let malformed = ContextError::MalformedValue("bot-id".to_owned());
    assert_eq!(empty.unwrap_err(), malformed);
    assert_eq!(nul.unwrap_err(), malformed);
    assert_eq!(too_long.unwrap_err(), malformed);
    assert!(at_limit.is_ok());
    assert_eq!(
        unmigrated_empty.unwrap_err(),
        ContextError::MalformedValue("owner".to_owned())
    );
}

#[test]
fn kebab_case_names_are_accepted() {
    assert_eq!(Purpose::new("agent-api-key").as_str(), "agent-api-key");
    assert_eq!(Purpose::new("v2").as_str(), "v2");
    assert_eq!(
        ContextKey::new("fusionauth-user-id").as_str(),
        "fusionauth-user-id"
    );
}

#[test]
#[should_panic(expected = "a purpose is kebab-case")]
fn a_purpose_with_an_underscore_panics() {
    let _ = Purpose::new("agent_api_key");
}

#[test]
#[should_panic(expected = "a purpose is kebab-case")]
fn an_empty_purpose_panics() {
    let _ = Purpose::new("");
}

#[test]
#[should_panic(expected = "a purpose is kebab-case")]
fn a_purpose_with_a_trailing_hyphen_panics() {
    let _ = Purpose::new("agent-api-key-");
}

#[test]
#[should_panic(expected = "a context key is kebab-case")]
fn an_uppercase_context_key_panics() {
    let _ = ContextKey::new("Bot-Id");
}

#[test]
#[should_panic(expected = "a context key is kebab-case")]
fn a_context_key_with_a_double_hyphen_panics() {
    let _ = ContextKey::new("bot--id");
}

#[test]
#[should_panic(expected = "a context key is not reserved")]
fn a_context_key_that_would_overwrite_the_purpose_panics() {
    let _ = ContextKey::new("purpose");
}
