use std::fmt;

use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::{InvalidAgentCredential, RepoTokenHash};

const TOKEN_PREFIX: &str = "mct_";
const TOKEN_SECRET_BYTES: usize = 32;

/// A single-use, read-only HTTP Basic password for one clone of one agent's
/// repo, minted for a team admin. Debug never reveals the secret; only its
/// digest is stored.
#[derive(Clone)]
pub struct CloneToken(Zeroizing<String>);

impl CloneToken {
    /// Mint a token: the prefix and 256 random bits, in hex.
    pub fn generate() -> Self {
        let mut secret = Zeroizing::new([0_u8; TOKEN_SECRET_BYTES]);
        rand::rng().fill_bytes(&mut *secret);
        Self(Zeroizing::new(format!(
            "{TOKEN_PREFIX}{}",
            hex::encode(*secret)
        )))
    }

    /// Whether a presented password claims to be a clone token, so the
    /// caller parses it as one rather than as a repo token.
    pub fn claims(raw: &str) -> bool {
        raw.starts_with(TOKEN_PREFIX)
    }

    /// Validate a presented token at its boundary.
    pub fn parse(raw: String) -> Result<Self, InvalidAgentCredential> {
        let raw = Zeroizing::new(raw);
        if !lazy_regex::regex_is_match!(r"^mct_[0-9a-f]{64}$", raw.as_str()) {
            return Err(InvalidAgentCredential);
        }
        Ok(Self(raw))
    }

    /// Read the secret only to hand it to the admin who minted it.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// SHA-256 of the token, for storage and lookup.
    pub fn hash(&self) -> RepoTokenHash {
        RepoTokenHash::from_stored(hex::encode(Sha256::digest(self.0.as_bytes())))
            .expect("a SHA-256 in lowercase hex is a valid digest")
    }
}

impl Serialize for CloneToken {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.expose())
    }
}

impl fmt::Debug for CloneToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CloneToken(redacted)")
    }
}

#[cfg(test)]
mod test;
