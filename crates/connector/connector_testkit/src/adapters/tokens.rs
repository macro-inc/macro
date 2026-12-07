//! A test issuer of Macro login tokens.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connector_core::model::{Caller, Error, MacroUserId, Result};
use connector_core::ports::outbound::MacroTokens;
use rand::rngs::StdRng;
use rand::{RngCore, SeedableRng};

/// Every token starts with this, so a test can tell one apart from a vendor token.
pub const MACRO_TOKEN_PREFIX: &str = "tut_";

/// Random bytes in each token.
const TOKEN_BYTES: usize = 32;

/// The seed `TestMacroTokens::new` uses.
const DEFAULT_SEED: u64 = 0x7e57_70ce;

/// What `verify` says about any token it didn't issue: `Error::Invalid` with
/// this message.
pub const REFUSED: &str = "not a valid Macro login token";

/// `MacroTokens` for tests: issues opaque tokens and verifies only those.
/// Tokens are random (from a seed, so runs replay) and mean nothing on their
/// own: `verify` looks them up. Anything it didn't issue, including an issued
/// token with any character changed, is `Error::Invalid(REFUSED)`.
pub struct TestMacroTokens {
    state: Mutex<State>,
}

struct State {
    rng: StdRng,
    issued: HashMap<String, Caller>,
}

impl TestMacroTokens {
    /// An issuer with no tokens out.
    pub fn new() -> Self {
        Self::seeded(DEFAULT_SEED)
    }

    /// An issuer with no tokens out whose tokens come from `seed`.
    pub fn seeded(seed: u64) -> Self {
        TestMacroTokens {
            state: Mutex::new(State {
                rng: StdRng::seed_from_u64(seed ^ DEFAULT_SEED),
                issued: HashMap::new(),
            }),
        }
    }

    /// A token naming `user`, as Macro's auth would issue it.
    pub fn issue(&self, user: &MacroUserId) -> String {
        self.issue_caller(&Caller::user(user.clone()))
    }

    /// A token naming `caller` (its user, agent, routine and token ID), as
    /// a Macro service mints one for an agent acting for the user.
    pub fn issue_caller(&self, caller: &Caller) -> String {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut bytes = [0u8; TOKEN_BYTES];
        state.rng.fill_bytes(&mut bytes);
        let token = format!("{MACRO_TOKEN_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes));
        state.issued.insert(token.clone(), caller.clone());
        token
    }
}

impl Default for TestMacroTokens {
    fn default() -> Self {
        Self::new()
    }
}

impl MacroTokens for TestMacroTokens {
    fn verify(&self, bearer: &str) -> Result<MacroUserId> {
        self.verify_caller(bearer).map(|caller| caller.user)
    }

    fn verify_caller(&self, bearer: &str) -> Result<Caller> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .issued
            .get(bearer)
            .cloned()
            .ok_or_else(|| Error::Invalid(REFUSED.to_owned()))
    }
}

#[cfg(test)]
mod test;
