//! Admission scopes for owner, provider host and shared mailbox verification limits.
use super::*;
use hmac::{Hmac, Mac};
use zeroize::Zeroizing;

/// Purpose-specific verification key, derived once from the service auth key.
/// Rotating the auth key starts fresh owner and login admission windows.
pub struct VerificationScopeKey(Zeroizing<[u8; 32]>);

impl std::fmt::Debug for VerificationScopeKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl VerificationScopeKey {
    /// Derive without retaining the raw bearer credential. No new secret is needed.
    pub fn derive(internal_auth_key: &str) -> Result<Self, Error> {
        if internal_auth_key.trim().is_empty() {
            return Err(Error::Invalid);
        }
        let mut mac = Hmac::<Sha256>::new_from_slice(internal_auth_key.as_bytes())
            .map_err(|_| Error::Invalid)?;
        mac.update(b"macro/imap/verification-scope/v1");
        Ok(Self(Zeroizing::new(mac.finalize().into_bytes().into())))
    }

    fn digest(&self, purpose: &[u8], input: &[u8]) -> Result<String, Error> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.0.as_ref()).map_err(|_| Error::Invalid)?;
        mac.update(purpose);
        mac.update(input);
        Ok(format!("{:x}", mac.finalize().into_bytes()))
    }

    fn owner_scope(&self, owner: &str) -> Result<String, Error> {
        self.digest(b"imap-verification-owner:", owner.as_bytes())
    }

    fn discovery_scope(&self, owner: &str) -> Result<String, Error> {
        self.digest(b"imap-discovery-owner:", owner.as_bytes())
    }
}

/// What one verification counts before any upstream login.
pub(crate) struct Admission {
    /// Counted for every attempt: the owner's own window.
    pub(crate) attempts: Vec<(String, i32)>,
    /// Counted only when a server rejects the login, across owners: each
    /// provider host's window, which refuses verification at its cap.
    pub(crate) failures: Vec<(String, i32)>,
}

/// Nothing one owner does counts against another owner's attempts, so no one
/// can lock a user out by trying their username. A host's cap counts rejected
/// logins only, so ordinary connects never use it up.
pub(crate) fn admission(
    input: &VerifyRequest,
    key: &VerificationScopeKey,
) -> Result<Admission, Error> {
    let mut failures = [&input.imap.endpoint, &input.smtp.endpoint]
        .map(|endpoint| {
            (
                format!(
                    "{:x}",
                    Sha256::digest(format!("host:{}", endpoint.host.to_ascii_lowercase()))
                ),
                1000,
            )
        })
        .to_vec();
    failures.sort_by(|a, b| a.0.cmp(&b.0));
    failures.dedup_by(|a, b| a.0 == b.0);
    Ok(Admission {
        attempts: vec![(key.owner_scope(&input.user_id)?, 10)],
        failures,
    })
}

/// Any domain can be typed, so each owner gets a bounded discovery budget
/// in the same windows as verification.
pub(crate) fn discovery_scope(
    owner: &str,
    key: &VerificationScopeKey,
) -> Result<(String, i32), Error> {
    Ok((key.discovery_scope(owner)?, 30))
}

/// Verification request fixtures, shared with imap_engine_outbound's tests.
#[cfg(any(test, feature = "test-utils"))]
#[doc(hidden)]
pub mod test;
