//! RFC 6238 time-based one-time codes: the second factor on Connect's
//! administrative interfaces (`/admin` and `/v1/operator/*`). HMAC-SHA1,
//! 30-second steps, 6 digits, as every authenticator app reads them.

use hmac::{Hmac, Mac as _};
use subtle::ConstantTimeEq as _;
use zeroize::Zeroizing;

const STEP_SECS: u64 = 30;
const DIGITS: u32 = 6;
/// Steps either side of now that still count, for clock drift.
const SKEW_STEPS: u64 = 1;
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// 80 bits, the least RFC 4226 allows; 160 is what it recommends.
const MIN_SECRET_BYTES: usize = 10;

/// A TOTP secret that isn't base32 of at least 80 bits.
#[derive(Debug, thiserror::Error)]
#[error("invalid TOTP secret")]
pub struct TotpError;

/// One TOTP secret. Its bytes are wiped when it is dropped and never printed.
pub struct Totp {
    secret: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Totp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Totp(..)")
    }
}

impl Totp {
    /// The secret from its RFC 4648 base32 text, as an authenticator app
    /// takes it: case, spaces, and `=` padding don't matter.
    pub fn from_base32(text: &str) -> Result<Self, TotpError> {
        let mut secret = Zeroizing::new(Vec::with_capacity(text.len() * 5 / 8));
        let mut buffer: u64 = 0;
        let mut bits = 0_u32;
        for byte in text.bytes().filter(|byte| !matches!(byte, b' ' | b'=')) {
            let value = BASE32
                .iter()
                .position(|letter| *letter == byte.to_ascii_uppercase())
                .ok_or(TotpError)?;
            buffer = (buffer << 5) | value as u64;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                secret.push((buffer >> bits) as u8);
                buffer &= (1 << bits) - 1;
            }
        }
        if secret.len() < MIN_SECRET_BYTES {
            return Err(TotpError);
        }
        Ok(Self { secret })
    }

    /// A new random 160-bit secret, as base32 text.
    pub fn generate_base32() -> Zeroizing<String> {
        let mut bytes = Zeroizing::new([0_u8; 20]);
        rand::RngCore::fill_bytes(&mut rand::rng(), &mut *bytes);
        let mut text = Zeroizing::new(String::with_capacity(32));
        let mut buffer: u64 = 0;
        let mut bits = 0_u32;
        for byte in bytes.iter() {
            buffer = (buffer << 8) | u64::from(*byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                text.push(char::from(BASE32[((buffer >> bits) & 31) as usize]));
            }
        }
        text
    }

    /// The code for the step holding `unix_secs`.
    pub fn code_at(&self, unix_secs: u64) -> String {
        self.code_for_step(unix_secs / STEP_SECS)
    }

    /// Whether `code` is the code for now, or one step either side. Spaces
    /// are ignored; the comparison is constant time.
    pub fn verify(&self, code: &str, unix_secs: u64) -> bool {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        if code.len() != DIGITS as usize || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        let step = unix_secs / STEP_SECS;
        let mut matched = subtle::Choice::from(0);
        for candidate in step.saturating_sub(SKEW_STEPS)..=step.saturating_add(SKEW_STEPS) {
            matched |= self
                .code_for_step(candidate)
                .as_bytes()
                .ct_eq(code.as_bytes());
        }
        bool::from(matched)
    }

    /// Whether `code` is valid now, by the system clock.
    pub fn verify_now(&self, code: &str) -> bool {
        self.verify(code, now_secs())
    }

    fn code_for_step(&self, step: u64) -> String {
        let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&self.secret)
            .expect("HMAC takes a key of any length");
        mac.update(&step.to_be_bytes());
        let digest = mac.finalize().into_bytes();
        let offset = usize::from(digest[digest.len() - 1] & 0x0f);
        let binary = u32::from_be_bytes([
            digest[offset] & 0x7f,
            digest[offset + 1],
            digest[offset + 2],
            digest[offset + 3],
        ]);
        format!(
            "{:0width$}",
            binary % 10_u32.pow(DIGITS),
            width = DIGITS as usize
        )
    }
}

/// Seconds since the Unix epoch by the system clock.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod test;
