//! Binds finishing an inbox connect to the browser that consented.
//!
//! Starting a Gmail or Outlook connect returns a consent URL that any browser
//! can finish. So the provider callback mints a [`LinkCompletionToken`], keeps
//! only its [`LinkCompletionDigest`] on the attempt, and hands the token to the
//! consenting browser on its return URL. `/email/init` adopts the attempt's
//! mailbox only for a caller that presents the token: an account that gets
//! someone else to consent on its URL never receives their mailbox.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest as _, Sha256};

#[cfg(test)]
mod test;

const TOKEN_BYTES: usize = 32;

/// The secret one consent's callback hands the browser that consented, sent
/// back with `/email/init`. Its `Debug` shows no value; never log it.
#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct LinkCompletionToken([u8; TOKEN_BYTES]);

/// A string that is not a [`LinkCompletionToken`].
#[derive(Debug, thiserror::Error)]
#[error("not an inbox link completion token")]
pub struct InvalidLinkCompletionToken;

impl LinkCompletionToken {
    /// A new token from the thread's cryptographic generator.
    pub fn generate() -> Self {
        Self(rand::random())
    }

    /// The token as it travels in a URL: unpadded base64url.
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0)
    }

    /// What the attempt stores in place of the token.
    pub fn digest(&self) -> LinkCompletionDigest {
        LinkCompletionDigest(Sha256::digest(self.0).into())
    }
}

impl std::str::FromStr for LinkCompletionToken {
    type Err = InvalidLinkCompletionToken;

    fn from_str(encoded: &str) -> Result<Self, Self::Err> {
        URL_SAFE_NO_PAD
            .decode(encoded)
            .ok()
            .and_then(|bytes| <[u8; TOKEN_BYTES]>::try_from(bytes).ok())
            .map(Self)
            .ok_or(InvalidLinkCompletionToken)
    }
}

impl TryFrom<String> for LinkCompletionToken {
    type Error = InvalidLinkCompletionToken;

    fn try_from(encoded: String) -> Result<Self, Self::Error> {
        encoded.parse()
    }
}

impl std::fmt::Debug for LinkCompletionToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkCompletionToken(..)")
    }
}

/// The SHA-256 of a [`LinkCompletionToken`], as an attempt stores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkCompletionDigest([u8; 32]);

impl LinkCompletionDigest {
    /// A stored digest; `None` when the bytes are not one.
    pub fn from_stored(bytes: &[u8]) -> Option<Self> {
        <[u8; 32]>::try_from(bytes).ok().map(Self)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Whether `token` is the one this digest was taken from. Timing tells a
    /// caller nothing useful: it compares digests, not tokens.
    pub fn proves(&self, token: &LinkCompletionToken) -> bool {
        *self == token.digest()
    }
}

/// Whether an attempt whose consent stored `stored` may be finished by a
/// caller presenting `presented`. An attempt with no digest was finished by
/// no callback that handed out a token, so nothing proves it.
pub fn completes(
    stored: Option<&LinkCompletionDigest>,
    presented: Option<&LinkCompletionToken>,
) -> bool {
    matches!((stored, presented), (Some(digest), Some(token)) if digest.proves(token))
}
