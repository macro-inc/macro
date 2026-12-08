//! The `X-Macro-Cascade` header: a routine run's cascade, signed onto mail
//! the run's work sends, so mail that comes back into another Macro inbox
//! stays part of the run's chain and a mail loop between two Macro inboxes
//! stops at its repeat.
//!
//! The value is `v1.<payload>.<mac>`: the cascade and when it was signed
//! (`iat`, Unix seconds) as JSON, base64url without padding, and an
//! HMAC-SHA256 over `v1.<payload>`, base64url without padding. The key is
//! derived from a secret every email worker holds. A header that doesn't
//! verify, or was signed more than [`MAX_AGE`] ago, is ignored, never
//! trusted: a forged or altered one starts nothing a person's mail wouldn't,
//! and a copied one stops working within a week.

use agent_attribution::Cascade;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, Mac};
use nom::{
    IResult, Parser,
    bytes::complete::{tag, take_while1},
    combinator::{all_consuming, map_res},
    sequence::{preceded, separated_pair},
};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

#[cfg(test)]
mod test;

/// The header's name.
pub const CASCADE_HEADER: &str = "X-Macro-Cascade";

/// The format version, the value's first part.
const VERSION: &str = "v1";

/// The label the header key is derived under, so the secret it comes from
/// signs nothing else this key could be confused with.
const KEY_LABEL: &[u8] = b"macro/routine-cascade-mail-header/v1";

/// How long a signed header stays good: mail a loop sends comes back within
/// minutes; a header copied onto other mail stops counting after this.
pub const MAX_AGE: Duration = Duration::days(7);

type HmacSha256 = Hmac<Sha256>;

/// The signed payload.
#[derive(Serialize, Deserialize)]
struct Signed {
    cascade: Cascade,
    /// When it was signed, Unix seconds.
    iat: i64,
}

/// The key the header is signed and checked with.
#[derive(Clone, Copy)]
pub struct CascadeHeaderKey([u8; 32]);

impl std::fmt::Debug for CascadeHeaderKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CascadeHeaderKey(..)")
    }
}

impl CascadeHeaderKey {
    /// The header key derived from `secret`: HMAC-SHA256(secret, label).
    /// `None` only for an empty secret.
    pub fn derive(secret: &[u8]) -> Option<Self> {
        if secret.is_empty() {
            return None;
        }
        let mut mac = <HmacSha256 as Mac>::new_from_slice(secret).ok()?;
        mac.update(KEY_LABEL);
        Some(Self(mac.finalize().into_bytes().into()))
    }

    fn mac(&self) -> Option<HmacSha256> {
        // HMAC takes a key of any length; this never fails.
        <HmacSha256 as Mac>::new_from_slice(&self.0).ok()
    }

    /// The header's value for `cascade`, signed now.
    pub fn sign(&self, cascade: &Cascade) -> Option<String> {
        self.sign_at(cascade, Utc::now())
    }

    /// The header's value for `cascade`, signed at `at`.
    pub fn sign_at(&self, cascade: &Cascade, at: DateTime<Utc>) -> Option<String> {
        let json = serde_json::to_vec(&Signed {
            cascade: *cascade,
            iat: at.timestamp(),
        })
        .ok()?;
        let payload = URL_SAFE_NO_PAD.encode(json);
        let signed = format!("{VERSION}.{payload}");
        let mut mac = self.mac()?;
        mac.update(signed.as_bytes());
        let tag = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
        Some(format!("{signed}.{tag}"))
    }

    /// The cascade a header's value carries, when its signature checks and
    /// it is no older than [`MAX_AGE`].
    pub fn verify(&self, value: &str) -> Option<Cascade> {
        self.verify_at(value, Utc::now())
    }

    /// [`Self::verify`] as of `now`.
    pub fn verify_at(&self, value: &str, now: DateTime<Utc>) -> Option<Cascade> {
        let (_, (payload, tag)) = header_value(value.trim()).ok()?;
        let mut mac = self.mac()?;
        mac.update(format!("{VERSION}.").as_bytes());
        mac.update(payload.as_bytes());
        mac.verify_slice(&tag).ok()?;
        let json = URL_SAFE_NO_PAD.decode(payload).ok()?;
        let signed: Signed = serde_json::from_slice(&json).ok()?;
        let signed_at = DateTime::from_timestamp(signed.iat, 0)?;
        // A little clock skew between workers is fine; a header from the
        // future or past its age is not.
        (signed_at <= now + Duration::minutes(5) && now - signed_at <= MAX_AGE)
            .then_some(signed.cascade)
    }

    /// The cascade a message's headers carry (`[{name, value}]`, as both
    /// providers' messages store them), when one verifies.
    pub fn from_headers(&self, headers: Option<&serde_json::Value>) -> Option<Cascade> {
        headers?.as_array()?.iter().find_map(|header| {
            let name = header.get("name")?.as_str()?;
            if !name.eq_ignore_ascii_case(CASCADE_HEADER) {
                return None;
            }
            self.verify(header.get("value")?.as_str()?)
        })
    }
}

fn base64url(input: &str) -> IResult<&str, &str> {
    take_while1(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_').parse(input)
}

/// `v1.<payload>.<tag>`: the payload as written, and the tag decoded.
fn header_value(input: &str) -> IResult<&str, (&str, Vec<u8>)> {
    all_consuming(preceded(
        (tag(VERSION), tag(".")),
        separated_pair(
            base64url,
            tag("."),
            map_res(base64url, |tag| URL_SAFE_NO_PAD.decode(tag)),
        ),
    ))
    .parse(input)
}
