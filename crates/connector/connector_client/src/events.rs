//! The service's event webhooks, as a receiver checks them.
//!
//! The service POSTs each `model::Event` as serde JSON to Macro's webhook
//! (`connector_outbound::events`), with `connector-event-id` (the same on
//! retries: dedupe on it), `connector-timestamp` (Unix seconds at send) and
//! `connector-signature: v1=<hex>`, the lowercase hex
//! HMAC-SHA256(secret, "{timestamp}.{body}") over the raw body bytes.
//! [`verify_event`] checks one delivery in constant time and refuses a
//! timestamp more than [`MAX_SKEW_SECS`] from now.

use connector_core::model::{Event, Secret};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

#[cfg(test)]
mod test;

/// Header with the signature: `v1=` and the lowercase hex HMAC-SHA256.
pub const SIGNATURE_HEADER: &str = "connector-signature";
/// Header with the Unix time (seconds) the delivery was signed at.
pub const TIMESTAMP_HEADER: &str = "connector-timestamp";
/// Header with the event's ID: the same on every retry, for deduplication.
pub const EVENT_ID_HEADER: &str = "connector-event-id";
/// How far a delivery's timestamp may be from the receiver's clock, either
/// way, in seconds. Further is refused as a replay (or a badly wrong clock).
pub const MAX_SKEW_SECS: u64 = 300;

/// Why a delivery was refused. Answer any of them with a 4xx; the service
/// retries, so a refusal from a wrong secret shows up as retries.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum VerifyError {
    /// `connector-timestamp` isn't Unix seconds.
    #[error("the timestamp header is not Unix seconds")]
    Timestamp,
    /// The timestamp is more than [`MAX_SKEW_SECS`] from `now`.
    #[error("the delivery's timestamp is too far from now")]
    Stale,
    /// The signature doesn't match the body, timestamp and secret.
    #[error("the signature does not match")]
    Signature,
    /// Signed correctly, but the body isn't an `Event`.
    #[error("the body is not an event")]
    Body,
}

/// Checks one webhook delivery and returns its event: `timestamp` and
/// `signature` are the `connector-timestamp` and `connector-signature`
/// header values, `body` the raw request body, `now` the receiver's Unix
/// time in seconds. The signature is compared in constant time.
pub fn verify_event(
    secret: &Secret,
    timestamp: &str,
    body: &[u8],
    signature: &str,
    now: u64,
) -> Result<Event, VerifyError> {
    let sent: u64 = timestamp.parse().map_err(|_| VerifyError::Timestamp)?;
    if sent.abs_diff(now) > MAX_SKEW_SECS {
        return Err(VerifyError::Stale);
    }
    let expected = sign(secret, sent, body).ok_or(VerifyError::Signature)?;
    if !bool::from(expected.as_bytes().ct_eq(signature.as_bytes())) {
        return Err(VerifyError::Signature);
    }
    serde_json::from_slice(body).map_err(|_| VerifyError::Body)
}

/// `v1=` + hex(HMAC-SHA256(secret, "{timestamp}.{body}")): what the service
/// sends for `body` signed at `timestamp`. (`None` only if HMAC refused the
/// key, which it never does: it takes a key of any length.)
pub fn sign(secret: &Secret, timestamp: u64, body: &[u8]) -> Option<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.0.as_bytes()).ok()?;
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    Some(format!("v1={}", hex::encode(mac.finalize().into_bytes())))
}
