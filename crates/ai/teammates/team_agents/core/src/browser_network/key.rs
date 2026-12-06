//! The computer's browser network key: the only credential the
//! `/team_agents/me/browser_network` routes take. It is issued with each
//! enrollment beside the agent's own key, but the guest installs it apart
//! from the agent's environment, for its browser network unit alone, so the
//! agent (which can read its own key) never gets a proxy's sign-in. Macro
//! keeps only its SHA-256 (`team_agents.browser_network_key_hash`); a new
//! enrollment replaces it, and releasing the computer or removing the agent
//! clears it.

use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

#[cfg(test)]
mod test;

/// The header the computer sends it in.
pub const BROWSER_NETWORK_KEY_HEADER: &str = "x-macro-browser-network-key";

/// What every key starts with, so a leaked one is recognisable.
const PREFIX: &str = "mbn_";

/// Random bytes in a key.
const KEY_BYTES: usize = 32;

/// A browser network key, as the computer holds it. Debug never shows it,
/// and it is wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct BrowserNetworkKey(Zeroizing<String>);

/// A key's SHA-256: what Macro stores and looks it up by.
pub type BrowserNetworkKeyHash = [u8; 32];

impl BrowserNetworkKey {
    /// A new random key.
    pub fn mint() -> Self {
        let bytes: Zeroizing<[u8; KEY_BYTES]> = Zeroizing::new(rand::random());
        let mut key = Zeroizing::new(String::with_capacity(PREFIX.len() + KEY_BYTES * 2));
        key.push_str(PREFIX);
        for byte in bytes.iter() {
            key.push(char::from(HEX[usize::from(byte >> 4)]));
            key.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Self(key)
    }

    /// A key as a request carries it; `None` unless it has a key's shape.
    pub fn parse(value: &str) -> Option<Self> {
        let hex = value.strip_prefix(PREFIX)?;
        (hex.len() == KEY_BYTES * 2 && hex.bytes().all(|byte| HEX.contains(&byte)))
            .then(|| Self(Zeroizing::new(value.to_owned())))
    }

    /// The key itself, for the computer's enrollment only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Its SHA-256.
    pub fn hash(&self) -> BrowserNetworkKeyHash {
        Sha256::digest(self.0.as_bytes()).into()
    }
}

impl std::fmt::Debug for BrowserNetworkKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BrowserNetworkKey(..)")
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";
