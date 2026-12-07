//! The connector token: what a Macro service presents to the connector
//! service to act for one Macro user (design D4).
//!
//! An ES256 JWT with a `kid` header, audience-bound (`aud =
//! connector-service-<env>`) and short-lived (at most [`MAX_LIFETIME_SECS`]).
//! It is neither a Macro session token (HS256, whose secret can forge
//! tokens) nor a Macro API token (no `aud`), and neither is accepted in its
//! place: Macro's own verifiers refuse a token that carries an `aud` they
//! didn't ask for, and [`Verifier`] refuses anything but its own `iss`,
//! `aud` and keys.
//!
//! - Minting: [`Claims::issue`], then [`mint`] over a [`Signer`]. The
//!   signer only signs bytes, so a KMS signer can replace [`PemSigner`]
//!   (the local key) without touching the token code; KMS `Sign` with
//!   `ECDSA_SHA_256` answers DER, which [`der_signature_to_raw`] turns into
//!   the JWS `r || s`.
//! - Verifying: [`Verifier`], over a set of public keys by `kid`, so a new
//!   key is added before the old one is removed.
//! - Local keys: [`generate_keypair`] (PKCS#8 private PEM, SPKI public PEM).

#![deny(missing_docs)]

mod claims;
mod keys;
mod sign;
mod verify;

#[cfg(test)]
mod test;

pub use claims::{Claims, Issue, MAX_LIFETIME_SECS};
pub use keys::{KeyError, KeyPair, PublicKey, generate_keypair};
pub use sign::{MintError, PemSigner, SignError, Signer, der_signature_to_raw, mint};
pub use verify::{CLOCK_SKEW_SECS, SubjectRule, Verifier, VerifyError};

/// The JWS algorithm every connector token uses.
pub const ALGORITHM: &str = "ES256";
