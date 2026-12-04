//! Credential use: an agent's runtime may fetch one field of an item it can use
//! and inject it into https requests to the item's pinned hosts. The hosts and
//! scheme are pinned on the item when an agent stores it, or on its first
//! fetch; after that only a human can clear them.
use super::SecretSelector;
use crate::domain::models::SecretString;
use serde::{Deserialize, Serialize};

/// Most hosts one item may pin.
pub const MAX_HOSTS: usize = 5;
const MAX_HOST_LENGTH: usize = 253;
const MAX_HEADER_LENGTH: usize = 64;

/// Headers that frame or route a request, or that Macro owns; never a
/// credential header.
const FORBIDDEN_HEADERS: [&str; 12] = [
    "host",
    "connection",
    "content-length",
    "content-type",
    "transfer-encoding",
    "te",
    "trailer",
    "upgrade",
    "keep-alive",
    "expect",
    "forwarded",
    "cookie",
];
const FORBIDDEN_HEADER_PREFIXES: [&str; 4] = ["proxy-", "sec-", "x-forwarded-", "x-macro-"];

/// A credential use that breaks the host, header or count rules.
#[derive(Debug, thiserror::Error)]
#[error("invalid credential use")]
pub struct InvalidCredentialUse;

/// A lower-cased DNS hostname of at least two labels, optionally behind one
/// `*.` label. The last label must contain a letter, so IP addresses fail.
/// Checked when it is built or deserialized.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schema(as = PasswordCredentialHost, value_type = String)]
pub struct HostPattern(String);

impl TryFrom<String> for HostPattern {
    type Error = InvalidCredentialUse;

    fn try_from(host: String) -> Result<Self, Self::Error> {
        let host = host.to_ascii_lowercase();
        let exact = host.strip_prefix("*.").unwrap_or(&host);
        let labels: Vec<&str> = exact.split('.').collect();
        let labels_valid = labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        });
        let top_level_named = labels
            .last()
            .is_some_and(|label| label.bytes().any(|byte| byte.is_ascii_lowercase()));
        if host.len() > MAX_HOST_LENGTH || labels.len() < 2 || !labels_valid || !top_level_named {
            return Err(InvalidCredentialUse);
        }
        Ok(Self(host))
    }
}

impl From<HostPattern> for String {
    fn from(host: HostPattern) -> Self {
        host.0
    }
}

impl HostPattern {
    /// The lower-cased pattern.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An HTTP token header name that neither frames nor routes the request.
/// Checked when it is built or deserialized.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(as = PasswordCredentialHeader, value_type = String)]
pub struct HeaderName(String);

impl TryFrom<String> for HeaderName {
    type Error = InvalidCredentialUse;

    fn try_from(header: String) -> Result<Self, Self::Error> {
        let lower = header.to_ascii_lowercase();
        let token = !header.is_empty()
            && header.len() <= MAX_HEADER_LENGTH
            && header
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        let forbidden = FORBIDDEN_HEADERS.contains(&lower.as_str())
            || FORBIDDEN_HEADER_PREFIXES
                .iter()
                .any(|prefix| lower.starts_with(prefix));
        if !token || forbidden {
            return Err(InvalidCredentialUse);
        }
        Ok(Self(header))
    }
}

impl From<HeaderName> for String {
    fn from(header: HeaderName) -> Self {
        header.0
    }
}

impl HeaderName {
    /// The header name as given.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How the runtime injects the value into an outbound request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordCredentialScheme)]
pub enum CredentialScheme {
    /// `Authorization: Bearer <value>`.
    Bearer,
    /// The value as the whole value of this header, for example `X-Api-Key`.
    Header(HeaderName),
}

/// Where and how an item's value may be sent when an agent uses it as a
/// credential. Pinned once per item; agents cannot change it. Every value is
/// valid: it is checked whenever it is deserialized or built.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(
    rename_all = "camelCase",
    try_from = "CredentialUseFields",
    into = "CredentialUseFields"
)]
#[schema(as = PasswordCredentialUse)]
pub struct CredentialUse {
    /// One to five distinct https hostnames, each exact (`example.com`) or with
    /// one leading wildcard label (`*.example.com`). Lower-cased; no scheme,
    /// port, path or IP address.
    hosts: Vec<HostPattern>,
    /// How the value is sent.
    scheme: CredentialScheme,
}

/// The wire shape of [`CredentialUse`] before its count and distinctness checks.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CredentialUseFields {
    hosts: Vec<HostPattern>,
    scheme: CredentialScheme,
}

impl TryFrom<CredentialUseFields> for CredentialUse {
    type Error = InvalidCredentialUse;

    fn try_from(fields: CredentialUseFields) -> Result<Self, Self::Error> {
        Self::new(fields.hosts, fields.scheme)
    }
}

impl From<CredentialUse> for CredentialUseFields {
    fn from(credential_use: CredentialUse) -> Self {
        Self {
            hosts: credential_use.hosts,
            scheme: credential_use.scheme,
        }
    }
}

impl CredentialUse {
    /// One to five distinct hosts sent this way.
    pub fn new(
        hosts: Vec<HostPattern>,
        scheme: CredentialScheme,
    ) -> Result<Self, InvalidCredentialUse> {
        let mut distinct = hosts.clone();
        distinct.sort();
        distinct.dedup();
        if hosts.is_empty() || hosts.len() > MAX_HOSTS || distinct.len() != hosts.len() {
            return Err(InvalidCredentialUse);
        }
        Ok(Self { hosts, scheme })
    }

    /// The pinned hosts, in the order they were pinned.
    pub fn hosts(&self) -> &[HostPattern] {
        &self.hosts
    }

    /// How the value is sent.
    pub fn scheme(&self) -> &CredentialScheme {
        &self.scheme
    }
}

/// The runtime's fetch of one field for use as a credential.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PasswordAgentCredentialFetch)]
pub struct CredentialFetch {
    /// The field to send.
    pub field: SecretSelector,
    /// Pins the item's use when it has none yet (first bind). When the item
    /// already has one, it must be equal or the fetch is `forbidden`.
    #[serde(default, rename = "use")]
    pub credential_use: Option<CredentialUse>,
}

/// A fetched credential value, for the runtime's in-memory cache only.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PasswordAgentCredential)]
pub struct FetchedCredential {
    /// The field's value.
    pub value: SecretString,
    /// Committed item version it was read from; a cache is valid only for it.
    pub version: i32,
    /// The item's pinned use: send the value only this way, to these hosts.
    #[serde(rename = "use")]
    pub credential_use: CredentialUse,
}

#[cfg(test)]
mod test;
