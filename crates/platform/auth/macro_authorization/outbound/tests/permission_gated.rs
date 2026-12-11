//! A token the Macro API key signs `permission_gated` reads as gated through
//! `MacroAuthJwtValidator`'s unverified first read. Its own test binary:
//! `macro_auth` caches the Macro API public key for the whole process, so a
//! unit test validating with the empty testing key would poison this one.

use macro_auth::macro_api_token::{
    EncodeMacroApiTokenArgs, ExtraMacroApiTokenClaims, encode_macro_api_token_with,
};
use macro_auth::middleware::decode_jwt::JwtValidationArgs;
use macro_authorization_core::ports::JwtValidator;
use macro_authorization_outbound::MacroAuthJwtValidator;

const PRIVATE: &str = include_str!(
    "../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

fn mint(permission_gated: bool) -> String {
    encode_macro_api_token_with(
        EncodeMacroApiTokenArgs {
            fusionauth_id: "fusion-user-id".into(),
            macro_user_id: "macro|user@example.com".into(),
            organization_id: None,
            issuer: "fixture".into(),
            private_key: PRIVATE.into(),
            expiry_seconds: 60,
            agent_id: None,
            agent_via: None,
            agent_correlation_id: None,
            agent_session_id: None,
            routine_id: None,
            routine_run: None,
            agent_scope: None,
            artifact_id: None,
        },
        ExtraMacroApiTokenClaims { permission_gated },
    )
    .expect("test JWT should encode")
}

#[test]
fn a_signed_permission_gated_token_is_gated() {
    let validator =
        MacroAuthJwtValidator::new(JwtValidationArgs::testing_macro_token("fixture", PUBLIC));
    assert!(validator.permission_gated(&mint(true)));
    assert!(!validator.permission_gated(&mint(false)));
}
