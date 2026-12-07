use std::time::{SystemTime, UNIX_EPOCH};

use connector_core::model::Error;
use connector_core::ports::outbound::MacroTokens;
use macro_auth::macro_api_token::{EncodeMacroApiTokenArgs, encode_macro_api_token};
use macro_auth::middleware::decode_jwt::{
    JwtValidationArgs, MacroAccessToken, encode_test_session,
};
use macro_user_id::user_id::MacroUserIdStr;

use super::JwtMacroTokens;

/// The local stack's Macro API token key pair, as Macro's own tests use it.
const PRIVATE: &str = include_str!(
    "../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);
const ISSUER: &str = "fixture";

/// Verifies API tokens from `ISSUER` under `PUBLIC`, and access tokens with
/// an empty secret, audience and issuer (`macro_auth`'s testing values).
fn tokens() -> JwtMacroTokens {
    JwtMacroTokens::new(JwtValidationArgs::testing_macro_token(ISSUER, PUBLIC))
}

fn api_token(macro_user_id: &str) -> String {
    encode_macro_api_token(EncodeMacroApiTokenArgs {
        fusionauth_id: "fusion-alice".into(),
        macro_user_id: macro_user_id.into(),
        organization_id: None,
        issuer: ISSUER.into(),
        private_key: PRIVATE.into(),
        expiry_seconds: 600,
        agent_id: None,
        agent_via: None,
        agent_correlation_id: None,
        agent_session_id: None,
        routine_id: None,
        routine_run: None,
        agent_scope: None,
    })
    .unwrap()
}

fn access_token(macro_user_id: &str, exp: usize, secret: &str) -> String {
    encode_test_session(
        &MacroAccessToken {
            aud: String::new(),
            exp,
            tid: "tenant".into(),
            iss: String::new(),
            email: "unused@example.com".into(),
            fusion_user_id: "fusion-alice".into(),
            macro_user_id: macro_user_id.into(),
            macro_organization_id: None,
            root_macro_id: None,
        },
        secret,
    )
    .unwrap()
}

fn in_an_hour() -> usize {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    usize::try_from(now.as_secs()).unwrap() + 3600
}

#[test]
fn passes_the_contract_with_a_macro_api_token() {
    let alice = MacroUserIdStr::try_from_email("tokens-alice@example.com").unwrap();
    let valid = api_token("macro|tokens-alice@example.com");
    connector_testkit::contracts::macro_tokens(&tokens(), &valid, &alice);
}

#[test]
fn passes_the_contract_with_a_login_access_token() {
    let alice = MacroUserIdStr::try_from_email("tokens-alice@example.com").unwrap();
    let valid = access_token("macro|tokens-alice@example.com", in_an_hour(), "");
    connector_testkit::contracts::macro_tokens(&tokens(), &valid, &alice);
}

#[test]
fn names_the_user_lowercased_as_macro_does() {
    let named = tokens()
        .verify(&api_token("macro|Tokens-Bob@Example.com"))
        .unwrap();
    assert_eq!(
        named,
        MacroUserIdStr::try_from_email("tokens-bob@example.com").unwrap()
    );
}

#[test]
fn refuses_expired_forged_and_userless_tokens() {
    let expired = access_token("macro|tokens-alice@example.com", 1_000, "");
    let wrong_secret = access_token("macro|tokens-alice@example.com", in_an_hour(), "guess");
    let no_user = api_token("not-a-macro-user-id");

    for (what, token) in [
        ("expired", expired),
        ("signed with another secret", wrong_secret),
        ("naming no valid user", no_user),
    ] {
        assert!(
            matches!(tokens().verify(&token), Err(Error::Invalid(_))),
            "a token {what} must be Invalid"
        );
    }
}
