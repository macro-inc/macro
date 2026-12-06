//! Mail an agent teammate expects: before it waits for a site's mail (a
//! sign-up's verification code), the agent says which domain the mail comes
//! from and until when. Such mail often looks automated (a no-reply sender,
//! list or auto-submitted headers), which the screen holds back; while the
//! expectation is open, automated mail from that domain or a subdomain of it
//! wakes the agent instead. High-risk mail stays screened as high risk.

#[cfg(test)]
mod test;

use chrono::{DateTime, Duration, Utc};

/// The longest an expectation stays open; a later `until` is cut to it.
pub const MAX_EXPECTATION: Duration = Duration::hours(1);
/// Most expectations an agent holds open at once.
pub const MAX_OPEN_EXPECTATIONS: u32 = 10;
/// Longest domain name, in characters.
const MAX_DOMAIN_CHARS: usize = 253;

/// A domain an agent expects mail from: a lowercase host name with at least
/// two labels, without a leading `www.`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "wire", serde(try_from = "String", into = "String"))]
pub struct ExpectedDomain(String);

/// A domain that is not a host name with at least two labels.
#[derive(Debug, thiserror::Error)]
#[error("fromDomain must be a domain name such as example.com")]
pub struct InvalidDomain;

impl ExpectedDomain {
    /// Accept a domain a caller passed: trimmed, lowercased, without leading
    /// or trailing dots or a leading `www.`.
    pub fn parse(value: &str) -> Result<Self, InvalidDomain> {
        let lowercase = value.trim().to_ascii_lowercase();
        let trimmed = lowercase.trim_matches('.');
        let domain = trimmed.strip_prefix("www.").unwrap_or(trimmed);
        let labels_valid = lazy_regex::regex_is_match!(
            r"\A(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\z",
            domain
        );
        if labels_valid && domain.len() <= MAX_DOMAIN_CHARS {
            Ok(Self(domain.to_owned()))
        } else {
            Err(InvalidDomain)
        }
    }

    /// The domain as stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether mail from `sender` (an address) comes from this domain or a
    /// subdomain of it: `noreply@tm.example.com` from `example.com`.
    #[must_use]
    pub fn sends(&self, sender: &str) -> bool {
        let Some((_, sender_domain)) = sender.trim().rsplit_once('@') else {
            return false;
        };
        let sender_domain = sender_domain.trim_end_matches('.').to_ascii_lowercase();
        match sender_domain.strip_suffix(self.0.as_str()) {
            Some("") => true,
            Some(subdomain) => subdomain.ends_with('.'),
            None => false,
        }
    }
}

impl TryFrom<String> for ExpectedDomain {
    type Error = InvalidDomain;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<ExpectedDomain> for String {
    fn from(domain: ExpectedDomain) -> Self {
        domain.0
    }
}

/// Mail an agent expects from a domain until a time.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "wire", derive(serde::Serialize))]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "wire", serde(rename_all = "camelCase"))]
pub struct MailExpectation {
    /// The domain the mail comes from; its subdomains count too.
    #[cfg_attr(feature = "inbound", schema(value_type = String))]
    pub from_domain: ExpectedDomain,
    /// When the expectation closes.
    pub until: DateTime<Utc>,
}

impl MailExpectation {
    /// Whether it is open at `now` and `sender` is from its domain.
    #[must_use]
    pub fn covers(&self, sender: &str, now: DateTime<Utc>) -> bool {
        self.until > now && self.from_domain.sends(sender)
    }
}
