//! Credential use: an agent's runtime may fetch one field of an item it can use
//! and inject it into https requests to the item's pinned hosts. The hosts and
//! scheme are pinned on the item when an agent stores it, or on its first
//! fetch; after that only a human can clear them.
use super::{AgentError, SecretSelector};
use crate::domain::models::SecretString;
use serde::{Deserialize, Serialize};

/// Most hosts one item may pin.
pub const MAX_HOSTS: usize = 5;
const MAX_HOST: usize = 253;
const MAX_HEADER: usize = 64;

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

/// How the runtime injects the value into an outbound request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = PasswordCredentialScheme)]
pub enum CredentialScheme {
    /// `Authorization: Bearer <value>`.
    Bearer,
    /// The value as the whole value of this header, for example `X-Api-Key`.
    Header(String),
}

/// Where and how an item's value may be sent when an agent uses it as a
/// credential. Pinned once per item; agents cannot change it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PasswordCredentialUse)]
pub struct CredentialUse {
    /// One to five https hostnames, each exact (`slack.com`) or with one
    /// leading wildcard label (`*.slack.com`). Lower-cased; no scheme, port,
    /// path or IP address.
    pub hosts: Vec<String>,
    /// How the value is sent.
    pub scheme: CredentialScheme,
}

impl CredentialUse {
    /// Validate and normalize an agent-supplied use.
    pub(crate) fn validated(mut self) -> Result<Self, AgentError> {
        if self.hosts.is_empty() || self.hosts.len() > MAX_HOSTS {
            return Err(AgentError::Invalid);
        }
        self.hosts = self
            .hosts
            .iter()
            .map(|host| host_pattern(host))
            .collect::<Result<_, _>>()?;
        let mut distinct = self.hosts.clone();
        distinct.sort();
        distinct.dedup();
        if distinct.len() != self.hosts.len() {
            return Err(AgentError::Invalid);
        }
        if let CredentialScheme::Header(header) = &self.scheme {
            header_name(header)?;
        }
        Ok(self)
    }
}

/// A lower-cased DNS hostname of at least two labels, optionally behind one
/// `*.` label. The last label must contain a letter, so IP addresses fail.
fn host_pattern(host: &str) -> Result<String, AgentError> {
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
    if host.len() > MAX_HOST || labels.len() < 2 || !labels_valid || !top_level_named {
        return Err(AgentError::Invalid);
    }
    Ok(host)
}

/// An HTTP token header name that neither frames nor routes the request.
fn header_name(header: &str) -> Result<(), AgentError> {
    let lower = header.to_ascii_lowercase();
    let token = !header.is_empty()
        && header.len() <= MAX_HEADER
        && header
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    let forbidden = FORBIDDEN_HEADERS.contains(&lower.as_str())
        || FORBIDDEN_HEADER_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix));
    if !token || forbidden {
        return Err(AgentError::Invalid);
    }
    Ok(())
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
