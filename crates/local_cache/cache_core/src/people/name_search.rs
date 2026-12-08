//! Shared matching and durable sort-key semantics for the name-first people path.
//! The active menu reader is switched only with its storage/host integration.
use super::{MAX_LIST_KEY_BYTES, PeopleError};
use crate::value::{CacheValue, Record};
use macro_user_id::{cowlike::CowLike, email::ReadEmailParts, user_id::MacroUserIdStr};
use std::collections::BTreeSet;
use subsequence_match::{
    MAX_QUERY_BYTES,
    names::{NameMatch, NameQuery},
};
use uuid::Uuid;

pub mod projection;
pub mod reader;

/// Matching stages, highest priority last. Suggestions are not uniqueness proof.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NameStage {
    /// Empty query, ordered by current published recency.
    Browse,
    /// No name tier matched, but every query term occurs in the address: a
    /// domain, or a local part unlike the name.
    Address,
    /// Literal per-term containment in a name, never arbitrary gaps.
    Contains,
    /// Single-term query without `@` prefixes the address's local part
    /// (`PeopleMode::EmailRecipient` only).
    LocalPartPrefix,
    /// Every query word prefixes a name word.
    WordPrefix,
    /// Exact normalized full name, or a one-term query equal to the first name.
    ExactName,
    /// Single-term query without `@` equals the address's local part
    /// (`PeopleMode::EmailRecipient` only).
    ExactLocalPart,
    /// An incomplete typed address prefixes the actual email.
    EmailPrefix,
    /// An explicit identity or complete email matches only that identity.
    Identity,
}

/// Input classification shared by the core ranker and its storage planner.
#[derive(Clone, Debug)]
pub enum NameSearch {
    /// Prepared name terms, including empty browsing.
    Name(NameQuery),
    /// Only actual email prefixes, never a display-name alias.
    EmailPrefix(String),
    /// Canonical explicit identity, including complete email input.
    Identity(MacroUserIdStr<'static>),
}
impl NameSearch {
    /// Parse before reading storage. Preserve strict identity markers; do not
    /// normalize a malformed marker into authority for another person's alias.
    pub fn new(input: &str) -> Result<Self, PeopleError> {
        if input.len() > MAX_QUERY_BYTES {
            return Err(PeopleError::InvalidInput);
        }
        let input = input.trim();
        if input
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("macro|"))
        {
            return MacroUserIdStr::parse_from_str(input)
                .map(|id| Self::Identity(id.into_owned()))
                .map_err(|_| PeopleError::InvalidInput);
        }
        if input.contains('@') {
            return Ok(match MacroUserIdStr::try_from_email(input) {
                Ok(id) => Self::Identity(id.into_owned()),
                Err(_) => Self::EmailPrefix(input.to_lowercase()),
            });
        }
        NameQuery::new(input)
            .map(Self::Name)
            .ok_or(PeopleError::InvalidInput)
    }
    /// Classify normalized name and canonical identity; callers establish
    /// membership before invoking this method or exposing the label.
    pub fn classify(&self, normalized_name: &str, user: &MacroUserIdStr<'_>) -> Option<NameStage> {
        match self {
            Self::Identity(id) => (id.as_ref() == user.as_ref()).then_some(NameStage::Identity),
            Self::EmailPrefix(prefix) => user
                .email_str()
                .starts_with(prefix)
                .then_some(NameStage::EmailPrefix),
            Self::Name(query) => {
                let name_stage =
                    query
                        .classify_normalized(normalized_name)
                        .map(|tier| match tier {
                            NameMatch::Browse => NameStage::Browse,
                            NameMatch::Contains => NameStage::Contains,
                            NameMatch::WordPrefix => NameStage::WordPrefix,
                            NameMatch::Exact => NameStage::ExactName,
                        });
                if name_stage.is_some() {
                    return name_stage;
                }

                // People also look someone up by part of their address: a
                // local part that differs from their name, or a domain. That
                // ranks below every name match. Storage mirrors this with a
                // LIKE over the `email_lower` fact.
                let email = user.email_str();
                query
                    .normalized()
                    .split_whitespace()
                    .all(|term| email.contains(term))
                    .then_some(NameStage::Address)
            }
        }
    }

    /// Email composer classification: promotes single-term `@`-less queries
    /// matching the address local part (`ExactLocalPart`, `LocalPartPrefix`)
    /// while leaving domain/mid-address hits in `Address`.
    pub fn classify_email_recipient(
        &self,
        normalized_name: &str,
        user: &MacroUserIdStr<'_>,
    ) -> Option<NameStage> {
        match self {
            Self::Identity(id) => (id.as_ref() == user.as_ref()).then_some(NameStage::Identity),
            Self::EmailPrefix(prefix) => user
                .email_str()
                .starts_with(prefix)
                .then_some(NameStage::EmailPrefix),
            Self::Name(query) => {
                let normalized = query.normalized();
                if normalized.is_empty() {
                    return Some(NameStage::Browse);
                }
                let single_term = !normalized.contains(' ');
                let email_part = user.email_part();
                let local = email_part.local_part();
                if single_term && local == normalized {
                    return Some(NameStage::ExactLocalPart);
                }
                let name_match = query.classify_normalized(normalized_name);
                match name_match {
                    Some(NameMatch::Browse) => return Some(NameStage::Browse),
                    Some(NameMatch::Exact) => return Some(NameStage::ExactName),
                    Some(NameMatch::WordPrefix) => return Some(NameStage::WordPrefix),
                    Some(NameMatch::Contains) | None => {}
                }
                if single_term && local.starts_with(normalized) {
                    return Some(NameStage::LocalPartPrefix);
                }
                if name_match == Some(NameMatch::Contains) {
                    return Some(NameStage::Contains);
                }
                let email = user.email_str();
                normalized
                    .split_whitespace()
                    .all(|term| email.contains(term))
                    .then_some(NameStage::Address)
            }
        }
    }
}

/// Field the server's `GraphqlContact.lists` normalizes into.
pub const LISTS_FIELD: &str = "lists";

/// The contact's list keys as both the index and the ranker read them: distinct,
/// nonempty and at most `MAX_LIST_KEY_BYTES`. The server bounds how many lists
/// a contact is in; dropping some here could hide the one a caller ranks by. A
/// missing or malformed field means no lists, never an error.
pub fn contact_lists(record: &Record) -> BTreeSet<&str> {
    let Some(CacheValue::List(values)) = record.fields.get(LISTS_FIELD) else {
        return BTreeSet::new();
    };
    values
        .iter()
        .filter_map(|value| match value {
            CacheValue::String(key) if !key.is_empty() && key.len() <= MAX_LIST_KEY_BYTES => {
                Some(key.as_str())
            }
            _ => None,
        })
        .collect()
}

/// Unambiguous prefix of a list's scoped rank keys: the key's length, then the
/// key, so one list's range never contains another's.
pub fn list_prefix(key: &str) -> Vec<u8> {
    const _: () = assert!(MAX_LIST_KEY_BYTES <= u8::MAX as usize);
    let mut prefix = Vec::with_capacity(key.len() + 1);
    prefix.push(u8::try_from(key.len()).unwrap_or(u8::MAX));
    prefix.extend_from_slice(key.as_bytes());
    prefix
}

/// Lexicographic recent-first key: descending signed timestamp, then canonical
/// user ID. Never uses an index-document row ID, which may change on rebuild.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecentKey(Vec<u8>);
impl RecentKey {
    /// Missing activity retains the existing zero-timestamp convention.
    pub fn new(timestamp: Option<i64>, user: &MacroUserIdStr<'_>) -> Self {
        let mut time = timestamp.unwrap_or(0).to_be_bytes();
        time[0] ^= 0x80;
        for byte in &mut time {
            *byte = !*byte;
        }
        let mut bytes = Vec::with_capacity(time.len() + user.as_ref().len());
        bytes.extend_from_slice(&time);
        bytes.extend_from_slice(user.as_ref().as_bytes());
        Self(bytes)
    }
    /// Exact BLOB bytes used by the existing fact index.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    /// The timestamp a stored key encodes; None when the bytes are too short.
    pub fn timestamp(key: &[u8]) -> Option<i64> {
        let mut time: [u8; 8] = key.get(..8)?.try_into().ok()?;
        for byte in &mut time {
            *byte = !*byte;
        }
        time[0] ^= 0x80;
        Some(i64::from_be_bytes(time))
    }
    /// Sparse context overrides are partitioned by publication epoch. Old
    /// epochs remain harmless while the default rank supplies untouched users.
    pub fn in_epoch(&self, epoch: Uuid) -> Vec<u8> {
        [epoch.as_bytes().as_slice(), self.as_bytes()].concat()
    }
}

/// Exclusive BLOB upper bound for a prefix. None means unbounded above, not an
/// empty interval (including an all-0xff epoch). Does not assume UTF-8 in bounds.
pub fn prefix_end(prefix: &[u8]) -> Option<Vec<u8>> {
    let mut end = prefix.to_vec();
    while let Some(last) = end.pop() {
        if last != u8::MAX {
            end.push(last + 1);
            return Some(end);
        }
    }
    None
}

#[cfg(test)]
mod test;
