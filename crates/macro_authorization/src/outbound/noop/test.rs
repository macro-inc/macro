use super::*;

#[test]
fn every_user_credential_is_invalid() {
    let error = NoopMacroAuthJwtValidator
        .validate("jwt")
        .expect_err("internal-only services accept no user credential");
    assert!(matches!(
        error.current_context(),
        MacroAuthorizationError::InvalidCredentials
    ));
}
