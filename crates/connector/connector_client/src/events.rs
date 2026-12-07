//! The service's event webhooks, as a receiver checks them.
//!
//! The service POSTs each `model::Event` as serde JSON to Macro's webhook
//! (`connector_outbound::events`), with `connector-event-id` (the same on
//! retries: dedupe on it), `connector-event-sequence` (larger for each later
//! event of a connection: ignore one no larger than the last applied for
//! its connection), `connector-timestamp` (Unix seconds at send) and
//! `connector-signature: v2=<hex>`, the lowercase hex HMAC-SHA256(secret,
//! "{event_id}.{sequence}.{timestamp}.{body}") over the raw body bytes: a
//! captured delivery replayed under another ID or sequence doesn't verify.
//! [`verify_delivery`] checks one delivery in constant time and refuses a
//! timestamp more than [`MAX_SKEW_SECS`] from now.
//!
//! [`verify_event`] and [`sign`] are the old `v1` scheme (timestamp and body
//! only), kept only until Macro's receiver uses [`verify_delivery`]; the
//! service no longer sends `v1`.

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
/// Header with the event's sequence: larger for each later event of the
/// same connection.
pub const SEQUENCE_HEADER: &str = "connector-event-sequence";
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

/// One webhook delivery as received: the header values and the raw body.
#[derive(Clone, Copy, Debug)]
pub struct Delivery<'a> {
    /// `connector-event-id`.
    pub event_id: &'a str,
    /// `connector-event-sequence`.
    pub sequence: &'a str,
    /// `connector-timestamp`.
    pub timestamp: &'a str,
    /// `connector-signature`.
    pub signature: &'a str,
    /// The raw request body.
    pub body: &'a [u8],
}

/// A delivery that verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    /// The event.
    pub event: Event,
    /// Its ID (signed): dedupe on it.
    pub event_id: String,
    /// Its sequence (signed): ignore it unless it is larger than the last
    /// one applied for its connection.
    pub sequence: u64,
}

/// Checks one webhook delivery (`v2`) and returns its event with its signed
/// ID and sequence. `now` is the receiver's Unix time in seconds; the
/// signature is compared in constant time.
pub fn verify_delivery(
    secret: &Secret,
    delivery: &Delivery<'_>,
    now: u64,
) -> Result<Verified, VerifyError> {
    let sent: u64 = delivery
        .timestamp
        .parse()
        .map_err(|_| VerifyError::Timestamp)?;
    let sequence: u64 = delivery
        .sequence
        .parse()
        // Never what the service signed.
        .map_err(|_| VerifyError::Signature)?;
    if sent.abs_diff(now) > MAX_SKEW_SECS {
        return Err(VerifyError::Stale);
    }
    let expected = sign_delivery(secret, delivery.event_id, sequence, sent, delivery.body)
        .ok_or(VerifyError::Signature)?;
    if !bool::from(expected.as_bytes().ct_eq(delivery.signature.as_bytes())) {
        return Err(VerifyError::Signature);
    }
    let event = serde_json::from_slice(delivery.body).map_err(|_| VerifyError::Body)?;
    Ok(Verified {
        event,
        event_id: delivery.event_id.to_owned(),
        sequence,
    })
}

/// `v2=` + hex(HMAC-SHA256(secret, "{event_id}.{sequence}.{timestamp}.{body}")):
/// what the service sends. (`None` only if HMAC refused the key, which it
/// never does.)
pub fn sign_delivery(
    secret: &Secret,
    event_id: &str,
    sequence: u64,
    timestamp: u64,
    body: &[u8],
) -> Option<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.0.as_bytes()).ok()?;
    mac.update(event_id.as_bytes());
    mac.update(b".");
    mac.update(sequence.to_string().as_bytes());
    mac.update(b".");
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    Some(format!("v2={}", hex::encode(mac.finalize().into_bytes())))
}

/// The old `v1` check (timestamp and body only; the event ID unsigned).
/// Kept only until Macro's receiver uses [`verify_delivery`].
///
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

/// `v1=` + hex(HMAC-SHA256(secret, "{timestamp}.{body}")): the old scheme,
/// kept only until Macro's receiver uses [`verify_delivery`]. (`None` only if HMAC refused the
/// key, which it never does: it takes a key of any length.)
pub fn sign(secret: &Secret, timestamp: u64, body: &[u8]) -> Option<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.0.as_bytes()).ok()?;
    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    Some(format!("v1={}", hex::encode(mac.finalize().into_bytes())))
}
