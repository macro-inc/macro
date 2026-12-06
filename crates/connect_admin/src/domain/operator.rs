//! Who may call the operator API: an operator key and, with it, the current
//! TOTP code.

use std::sync::Arc;

use sha2::{Digest as _, Sha256};

use super::totp::Totp;

/// The operator API's two factors. Without both there is no operator API.
pub struct OperatorAuth {
    key_hashes: Vec<[u8; 32]>,
    /// The operator API's second factor. Without it there is no operator API.
    totp: Option<Arc<Totp>>,
}

impl OperatorAuth {
    /// `key_hashes`: SHA-256 of each operator key this deployment accepts;
    /// `totp`: the secret every operator request must also prove, in
    /// `x-connect-operator-otp`.
    pub fn new(key_hashes: Vec<[u8; 32]>, totp: Option<Arc<Totp>>) -> Self {
        Self { key_hashes, totp }
    }

    /// Whether this deployment has an operator API: keys, and the second
    /// factor they need. One without the other fails closed.
    pub fn has_operator_api(&self) -> bool {
        !self.key_hashes.is_empty() && self.totp.is_some()
    }

    /// Both factors: one of the operator keys, and the current TOTP code.
    /// Both are always checked, so the timing says nothing about which failed.
    pub fn is_operator(&self, key: &str, otp: &str) -> bool {
        let key_ok = self.is_operator_key(key);
        let otp_ok = self.totp.as_ref().is_some_and(|totp| totp.verify_now(otp));
        key_ok & otp_ok
    }

    /// Whether `key` is one of the operator keys. Every hash is compared, in
    /// constant time, so the answer's timing says nothing about which.
    pub fn is_operator_key(&self, key: &str) -> bool {
        use subtle::ConstantTimeEq as _;
        let actual = Sha256::digest(key.as_bytes());
        let matched = self
            .key_hashes
            .iter()
            .fold(subtle::Choice::from(0), |matched, hash| {
                matched | actual[..].ct_eq(hash)
            });
        bool::from(matched)
    }
}

/// `CONNECT_OPERATOR_KEY_HASHES` isn't a comma-separated list of lowercase
/// hex SHA-256 hashes.
#[derive(Debug, thiserror::Error)]
#[error("invalid operator key hashes")]
pub struct InvalidKeyHashes;

/// `CONNECT_OPERATOR_KEY_HASHES`: the lowercase hex SHA-256 of each operator
/// key, comma-separated. `mint-operator-key` prints a key and its hash.
pub fn parse_operator_key_hashes(text: &str) -> Result<Vec<[u8; 32]>, InvalidKeyHashes> {
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    text.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let mut hash = [0_u8; 32];
            if entry.len() != 64 {
                return Err(InvalidKeyHashes);
            }
            for (byte, pair) in hash.iter_mut().zip(entry.as_bytes().chunks(2)) {
                *byte = nibble(pair[0]).ok_or(InvalidKeyHashes)? << 4
                    | nibble(pair[1]).ok_or(InvalidKeyHashes)?;
            }
            Ok(hash)
        })
        .collect()
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A new operator key and its hash, as `mint-operator-key` prints them.
pub fn new_operator_key() -> (zeroize::Zeroizing<String>, String) {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use rand::RngCore as _;
    let mut bytes = zeroize::Zeroizing::new([0_u8; 32]);
    rand::rng().fill_bytes(&mut *bytes);
    let key = zeroize::Zeroizing::new(format!("cop_{}", URL_SAFE_NO_PAD.encode(*bytes)));
    let hash = hex(&Sha256::digest(key.as_bytes()));
    (key, hash)
}
