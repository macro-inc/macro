//! Bounded, context-aware person ranking. Local facts never establish directory membership.

pub mod name_search;
pub mod sql;
pub mod sync;

use crate::{engine::HydrationScope, value::EntityKey};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(crate) const CONTEXT_FIELD: &str = "__contact_search_context_v1";
pub(crate) const CONTEXT_META: &str = "__meta:contact-search-context-v1";
/// Hard limit on context patches, excluded people, and returned people.
pub const MAX_PEOPLE_BATCH: usize = 500;
/// Before-limit matching, exclusion and ranking contract advertised to clients.
/// Version 6 lists people with a positive interaction time first among
/// word-start matches, counts an exact first name as an exact name, and
/// renumbers `match_rank` (email prefix 6, identity 7, property self pin 8).
/// Version 7 accepts `listPriority` and `onlyListed`. A list order replaces
/// the messaged split: name stage, then list group, then recency.
/// Version 8 lets the list group decide before exact over word-prefix: among
/// names starting with the query, the group, then exact before word-prefix,
/// then recency. Without a list order it ranks as version 7 does.
/// Version 9 adds `PeopleMode::EmailRecipient` and optional
/// `PersonFacts.email_frecency_ms`: single-term `@`-less queries match address
/// local parts (`ExactLocalPart`, `LocalPartPrefix`), emailed strong matches
/// rank by pure correspondence frecency, DM-only and directory-only strong
/// matches follow (`ExactLocalPart > ExactName > Prefix`). Other modes keep
/// policy 8 semantics unchanged.
pub const PEOPLE_POLICY_VERSION: u32 = 9;
/// Band offset separating emailed correspondence scores (`>= EMAIL_RANK_BAND`)
/// from DM-only timestamps (`1..EMAIL_RANK_BAND`) and directory-only (`0`) in
/// `RECIPIENT_RANK` keys. Kept at `2^51` so every encoded timestamp stays below
/// `2^52 <= JS Number.MAX_SAFE_INTEGER (2^53 - 1)` when crossing the Wasm/JSON
/// boundary (`serde_wasm_bindgen::Serializer::json_compatible()`).
pub const EMAIL_RANK_BAND: i64 = 1_i64 << 51;
/// Oldest suggestion policy a frontend still accepts. Native hosts (desktop,
/// iOS, Android) compile this crate and update only with an app release, while
/// the frontend ships over the air; their policy-5 windows differ only in order.
pub const PEOPLE_MIN_POLICY_VERSION: u32 = 5;
/// Most list groups one search may rank by.
pub const MAX_LIST_GROUPS: usize = 16;
/// Most list keys across all groups of one search.
pub const MAX_LIST_KEYS: usize = 64;
/// Longest list key; longer keys on a contact are ignored.
pub const MAX_LIST_KEY_BYTES: usize = 128;
/// Reference evidence is independent of suggestion matching and ordering.
pub const PEOPLE_REFERENCE_POLICY_VERSION: u32 = 4;
/// Two distinct matches suffice to disprove unique reference resolution.
pub const MAX_REFERENCE_WITNESSES: usize = 2;

/// The one-to-one conversation a command result opens, with its visible name
/// and viewed-first recency. Group DMs do not occupy this slot.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct DirectMessageFacts {
    /// Conversation identity.
    pub id: Uuid,
    /// Visible conversation label, independent of the contact's private name.
    pub name: String,
    /// Viewed-first command ordering timestamp.
    pub timestamp_ms: i64,
}

/// Client-owned ranking facts from the existing channels and email-link sources.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct PersonFacts {
    /// Legacy user/recipient interaction timestamp, not relationship updated_at.
    pub last_interaction_ms: Option<i64>,
    /// Optional command-row substitution.
    pub direct_message: Option<DirectMessageFacts>,
    /// Connected secondary inboxes do not appear as recipient/person suggestions.
    pub secondary_inbox: bool,
    /// Sent-mail correspondence effective timestamp (30-day half-life), used
    /// only by `PeopleMode::EmailRecipient`. Omitted when absent so policy 5-8
    /// hosts receive compatible base facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_frecency_ms: Option<i64>,
}

/// Encode `EmailRecipient`'s three strictly-ordered correspondence bands into
/// one signed `RecentKey` timestamp:
/// - Emailed (`email_frecency_ms > 0`): `EMAIL_RANK_BAND + clamped`
/// - DM-only (`last_interaction_ms > 0`): `clamped` in `1..EMAIL_RANK_BAND`
/// - Directory-only: `0`
pub fn recipient_rank_timestamp(facts: &PersonFacts) -> i64 {
    const MAX_OFFSET: i64 = EMAIL_RANK_BAND - 1;
    if let Some(frecency) = facts.email_frecency_ms.filter(|&ms| ms > 0) {
        EMAIL_RANK_BAND + frecency.min(MAX_OFFSET)
    } else if let Some(dm) = facts.last_interaction_ms.filter(|&ms| ms > 0) {
        dm.min(MAX_OFFSET)
    } else {
        0
    }
}

/// One bounded, explicit fact update. The server still owns contact names/membership.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct PersonFactPatch {
    /// Canonical target user identity.
    #[cfg_attr(
        any(test, feature = "schema"),
        schemars(with = "String", length(min = 1, max = 1024))
    )]
    pub user_id: MacroUserIdStr<'static>,
    /// Complete replacement of this person's local facts.
    pub facts: PersonFacts,
}

/// Publication is separate from batching, so incomplete snapshots never look ready.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub enum ContextAction {
    /// Start a full snapshot. Old per-record epochs are ignored after publication.
    Begin {
        /// Compare-and-set predecessor; a delayed begin cannot supersede newer work.
        #[serde(rename = "previousEpoch")]
        previous_epoch: Option<Uuid>,
    },
    /// Apply at most 500 updates. Ready epochs also accept serial incremental patches.
    Patch {
        /// Explicit bounded updates.
        #[cfg_attr(any(test, feature = "schema"), schemars(length(max = MAX_PEOPLE_BATCH)))]
        updates: Vec<PersonFactPatch>,
    },
    /// Publish the complete snapshot.
    Commit,
}

/// A serial producer must start a new epoch after an uncertain write outcome.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct ContextUpdate {
    /// Account/storage admission fence.
    pub scope: HydrationScope,
    /// Producer snapshot identity; stale patches cannot change a newer snapshot.
    pub epoch: Uuid,
    /// Snapshot lifecycle operation.
    pub action: ContextAction,
}

/// Surface-specific priorities applied before limiting results.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub enum PeopleMode {
    /// Name tiers, then recent-first ordering using the substituted DM timestamp.
    Command,
    /// Name tiers and recent-first ordering, with automated-address exclusions.
    Recipient,
    /// Email composer To/Cc/Bcc ranking: local-part matching without `@`,
    /// pure sent-mail frecency among emailed strong matches, DM-only and
    /// directory-only bands below, and automated-address exclusions.
    EmailRecipient,
    /// Name tiers and user interaction recency for personal mentions.
    Mention,
    /// Name tiers and personal recency; empty browsing pins self.
    Property,
}

/// A ranked window over the current cached directory, not a completeness claim.
/// Continuations bind membership/owner and context tokens as well as the
/// publication epoch. Changed eligible data requires restarting the window.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct PeopleSearch {
    /// Account/storage fence.
    pub scope: HydrationScope,
    /// Surface ranking policy.
    pub mode: PeopleMode,
    /// Name/explicit-identity input, capped at 512 UTF-8 bytes.
    pub query: String,
    /// Explicit exclusions, applied before ranking (for example self).
    #[cfg_attr(any(test, feature = "schema"), schemars(with = "Vec<String>", length(max = MAX_PEOPLE_BATCH)))]
    pub excluded: Vec<MacroUserIdStr<'static>>,
    /// Retained wire input for older hosts; policy 5 has no domain boost.
    pub sender_domain: Option<String>,
    /// At most 500 winners.
    #[cfg_attr(any(test, feature = "schema"), schemars(range(min = 1, max = MAX_PEOPLE_BATCH)))]
    pub limit: usize,
    /// Retained wire input for older hosts; recent-first order needs no clock.
    pub now_ms: i64,
    /// Opaque continuation from this same account, generation and search policy.
    pub cursor: Option<String>,
    /// Ordered groups of opaque contact list keys. A person ranks by the first
    /// group holding any of their lists; people in no group come last. Among
    /// exact-name and word-prefix matches the group decides before exact over
    /// word-prefix, then recency; contains-only, then address matches follow,
    /// each by group, then recency. Policy 7 hosts rank by name stage before
    /// group. A nonempty order supersedes the policy 6 messaged split; empty
    /// keeps the policy 6 order. Omitted when empty, which policy 5 and 6 hosts
    /// require.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(any(test, feature = "schema"), schemars(length(max = MAX_LIST_GROUPS)))]
    pub list_priority: Vec<Vec<String>>,
    /// Drop people in none of the `list_priority` groups instead of ranking them
    /// last; with no groups, nobody is listed. The empty-browse self pin stays.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only_listed: bool,
}

/// Fully materialized winning person; neither the cache key nor DM id replaces user_id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub struct PersonHit {
    /// Viewer-scoped normalized key.
    #[cfg_attr(any(test, feature = "schema"), schemars(with = "String"))]
    pub record_key: EntityKey<'static>,
    /// Target user identity.
    #[cfg_attr(any(test, feature = "schema"), schemars(with = "String"))]
    pub user_id: MacroUserIdStr<'static>,
    /// Visible resolved contact name, with local-part email fallback.
    pub name: String,
    /// Target email address.
    pub email: String,
    /// User interaction timestamp for non-command surfaces.
    pub last_interaction_ms: Option<i64>,
    /// One-to-one command target, when present.
    pub direct_message: Option<DirectMessageFacts>,
    /// Priority tier; larger ranks precede smaller ones.
    pub match_rank: u8,
    /// Retained wire field for older hosts; zero under policy 5.
    pub score: f64,
    /// Recent-first ordering within a matching tier; identity breaks ties.
    pub timestamp_ms: i64,
}

/// Local search can be temporarily unavailable without asserting an empty directory.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub enum PeopleSearchResult {
    /// No complete local ranking-context snapshot is published.
    ContextPending,
    /// Bounded ranked results from the cache snapshot.
    Page {
        /// Menu-policy contract version; older native binaries may not apply
        /// current matching, exclusions and ranking before their result limit.
        #[serde(rename = "policyVersion")]
        policy_version: u32,
        /// Fully materialized winners only.
        people: Vec<PersonHit>,
        /// Additional matches were seen.
        truncated: bool,
        /// Continue after this ranked window. A window may be short when prior
        /// conversation duplicates were skipped; only null proves exhaustion.
        #[serde(rename = "nextCursor")]
        next_cursor: Option<String>,
    },
}

/// Invalid input/state is rejected before changing stored facts.
#[derive(Debug, thiserror::Error)]
pub enum PeopleError {
    /// Input exceeds a public bound or contains an invalid label/domain.
    #[error("invalid bounded people request")]
    InvalidInput,
    /// The update belongs to a superseded context snapshot.
    #[error("contact search context changed")]
    StaleContext,
    /// A continuation belongs to another scope, query, policy or context epoch.
    #[error("contact search cursor changed")]
    StaleCursor,
    /// Private metadata must decode rather than silently weaken exclusions.
    #[error("invalid contact context encoding: {0}")]
    Encoding(#[from] serde_json::Error),
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct StoredFacts {
    pub epoch: Uuid,
    pub facts: PersonFacts,
}
/// Publication state of the cache-local context snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
pub enum ContextState {
    /// No context has been written in this storage generation.
    Missing,
    /// A full snapshot is being assembled in bounded batches.
    Building {
        /// Snapshot identity.
        epoch: Uuid,
    },
    /// A complete snapshot is available for ranking.
    Ready {
        /// Snapshot identity.
        epoch: Uuid,
    },
}
impl ContextState {
    /// Current snapshot identity, if one exists.
    pub fn epoch(&self) -> Option<Uuid> {
        match self {
            Self::Missing => None,
            Self::Building { epoch } | Self::Ready { epoch } => Some(*epoch),
        }
    }
}

pub(crate) fn contact_key(viewer: &str, user: &str) -> EntityKey<'static> {
    let namespace = Uuid::new_v5(&Uuid::NAMESPACE_OID, viewer.as_bytes());
    EntityKey::entity(
        "GraphqlContact",
        &[&Uuid::new_v5(&namespace, user.as_bytes()).to_string()],
    )
}

pub(crate) mod references;
pub use references::{
    PeopleReferenceMatch, PeopleReferenceRequest, PeopleReferenceResult, PersonReference,
    ReferenceMatchMode,
};

#[cfg(any(test, feature = "schema"))]
pub mod schema;

#[cfg(test)]
mod test;
