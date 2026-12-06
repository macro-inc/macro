//! A test issuer of Macro user tokens.

use connector_core::model::{MacroUserId, Result};
use connector_core::ports::outbound::UserTokens;

/// `UserTokens` for tests: issues opaque tokens and verifies only those.
#[derive(Default)]
pub struct TestUserTokens {}

impl TestUserTokens {
    /// An issuer with no tokens out.
    pub fn new() -> Self {
        Self::default()
    }

    /// A token naming `user`, as Macro's auth would issue it.
    pub fn issue(&self, user: &MacroUserId) -> String {
        let _ = user;
        todo!("TestUserTokens::issue")
    }
}

impl UserTokens for TestUserTokens {
    fn verify(&self, _bearer: &str) -> Result<MacroUserId> {
        todo!("TestUserTokens::verify")
    }
}
