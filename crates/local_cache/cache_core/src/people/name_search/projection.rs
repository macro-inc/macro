//! Bounded search facts appended to the existing authorized people projection.
use super::{RecentKey, contact_lists, list_prefix};
use crate::{
    people::{
        AffinityProfile, CONTEXT_FIELD, StoredFacts, list_band_timestamp, people_rank_timestamp,
    },
    value::{CacheValue, Record},
};
use macro_user_id::user_id::MacroUserIdStr;
use predicate_index::{ExactFact, ExactValue, Token, ValidationError};
use std::collections::BTreeSet;
use subsequence_match::{names::words, normalize_text};

/// Maximum distinct indexed words per name. Overflow remains explicit so readers
/// can examine the normalized label rather than silently omit later words.
pub const MAX_NAME_WORDS: usize = 64;
/// Full normalized label for exact-name matching.
pub const NAME: &str = "people_name";
/// One fact per distinct normalized name word.
pub const WORD: &str = "people_word";
/// Extra name words exist outside the bounded posting list.
pub const WORD_OVERFLOW: &str = "people_word_overflow";
/// Default recency for contacts lacking facts in the currently published epoch.
pub const DEFAULT_RANK: &str = "people_rank_default";
/// Sparse list-derived baseline band (`teammates` -> Band 2 floor,
/// `interacted`/`invited` -> Band 1) for contacts lacking current-epoch facts.
/// Directory strangers omit this fact, adding zero rows to 100k inbox corpora.
pub const BAND_RANK: &str = "people_rank_band";
/// Publication epoch represented by the sparse per-record overrides.
pub const CONTEXT_EPOCH: &str = "people_context_epoch";
/// Epoch-prefixed legacy non-command activity ordering (policy 8).
pub const USER_RANK: &str = "people_rank_user";
/// Epoch-prefixed legacy viewed-first DM ordering for command substitution (policy 8).
pub const COMMAND_RANK: &str = "people_rank_command";
/// Epoch-prefixed unified general relationship ordering (2x Macro over email).
pub const RELATIONSHIP_RANK: &str = "people_rank_relationship";
/// Epoch-prefixed unified email-tilted ordering (4x email over Macro).
pub const EMAIL_RANK: &str = "people_rank_email";
/// Epoch-prefixed unified command ordering (viewed-first DM / 2x Macro over email).
pub const COMMAND_REL_RANK: &str = "people_rank_command_rel";
/// Epoch-prefixed conversation identity; permits bounded alias lookups.
pub const DM: &str = "people_dm";
/// Epoch of a connected secondary-inbox exclusion.
pub const SECONDARY: &str = "people_secondary";
/// One fact per list key the contact belongs to.
pub const LIST: &str = "people_list";
/// `DEFAULT_RANK` scoped to one list: the list prefix, then the rank key.
pub const LIST_DEFAULT_RANK: &str = "people_list_rank_default";
/// `BAND_RANK` scoped to one list: the list prefix, then the rank key.
pub const LIST_BAND_RANK: &str = "people_list_rank_band";
/// `USER_RANK` scoped to one list: the list prefix, then the epoch-prefixed key.
pub const LIST_USER_RANK: &str = "people_list_rank_user";
/// `COMMAND_RANK` scoped to one list: the list prefix, then the epoch-prefixed key.
pub const LIST_COMMAND_RANK: &str = "people_list_rank_command";
/// `RELATIONSHIP_RANK` scoped to one list: the list prefix, then the epoch-prefixed key.
pub const LIST_RELATIONSHIP_RANK: &str = "people_list_rank_relationship";
/// `EMAIL_RANK` scoped to one list: the list prefix, then the epoch-prefixed key.
pub const LIST_EMAIL_RANK: &str = "people_list_rank_email";
/// `COMMAND_REL_RANK` scoped to one list: the list prefix, then the epoch-prefixed key.
pub const LIST_COMMAND_REL_RANK: &str = "people_list_rank_command_rel";
/// Malformed flags must never silently disable an exclusion.
pub const INVALID_CONTEXT: &str = "people_context_invalid";

fn fact(attribute: &str, bytes: impl Into<Vec<u8>>) -> Result<ExactFact, ValidationError> {
    Ok(ExactFact {
        attribute: Token::new(attribute)?,
        value: ExactValue::new(bytes)?,
    })
}

/// Call only after the parent projection validates membership, viewer key and
/// name/email fields. These facts never create membership by themselves.
pub(crate) fn derive(
    user: &MacroUserIdStr<'_>,
    name: &str,
    record: &Record,
) -> Result<Vec<ExactFact>, ValidationError> {
    let normalized = normalize_text(name);
    let mut indexed = BTreeSet::new();
    for word in words(&normalized) {
        indexed.insert(word);
        if indexed.len() > MAX_NAME_WORDS {
            break;
        }
    }
    let overflow = indexed.len() > MAX_NAME_WORDS;
    // List-scoped rank keys let storage walk one list in recency order, so a
    // small group (a few teammates) fills its window without scanning everyone.
    let list_set = contact_lists(record);
    let lists = list_set
        .iter()
        .map(|&key| (key, list_prefix(key)))
        .collect::<Vec<_>>();
    let mut facts = Vec::with_capacity(indexed.len() + 12 + 8 * lists.len());
    facts.push(fact(NAME, normalized.as_bytes())?);
    let default_rank = RecentKey::new(None, user);
    facts.push(fact(DEFAULT_RANK, default_rank.as_bytes())?);
    let band_rank = list_band_timestamp(&list_set).map(|ts| RecentKey::new(Some(ts), user));
    if let Some(band_rank) = &band_rank {
        facts.push(fact(BAND_RANK, band_rank.as_bytes())?);
    }
    for (key, prefix) in &lists {
        facts.push(fact(LIST, key.as_bytes())?);
        facts.push(fact(
            LIST_DEFAULT_RANK,
            [prefix.as_slice(), default_rank.as_bytes()].concat(),
        )?);
        if let Some(band_rank) = &band_rank {
            facts.push(fact(
                LIST_BAND_RANK,
                [prefix.as_slice(), band_rank.as_bytes()].concat(),
            )?);
        }
    }
    for word in indexed.into_iter().take(MAX_NAME_WORDS) {
        facts.push(fact(WORD, word.as_bytes())?);
    }
    if overflow {
        facts.push(fact(WORD_OVERFLOW, b"1".as_slice())?);
    }
    let context = match record.fields.get(CONTEXT_FIELD) {
        None => return Ok(facts),
        Some(CacheValue::Opaque(value)) => serde_json::from_str::<StoredFacts>(value).ok(),
        _ => None,
    };
    let Some(context) = context else {
        facts.push(fact(INVALID_CONTEXT, b"1".as_slice())?);
        return Ok(facts);
    };
    facts.push(fact(CONTEXT_EPOCH, context.epoch.as_bytes().as_slice())?);
    let user_rank = RecentKey::new(context.facts.last_interaction_ms, user).in_epoch(context.epoch);
    let command_time = context
        .facts
        .direct_message
        .as_ref()
        .map(|dm| dm.timestamp_ms)
        .or(context.facts.last_interaction_ms);
    let command_rank = RecentKey::new(command_time, user).in_epoch(context.epoch);
    let relationship_time =
        people_rank_timestamp(AffinityProfile::General, &context.facts, &list_set);
    let relationship_rank = RecentKey::new(Some(relationship_time), user).in_epoch(context.epoch);
    let email_time = people_rank_timestamp(AffinityProfile::Email, &context.facts, &list_set);
    let email_rank = RecentKey::new(Some(email_time), user).in_epoch(context.epoch);
    let command_rel_time =
        people_rank_timestamp(AffinityProfile::Command, &context.facts, &list_set);
    let command_rel_rank = RecentKey::new(Some(command_rel_time), user).in_epoch(context.epoch);
    for (_, prefix) in &lists {
        facts.push(fact(
            LIST_USER_RANK,
            [prefix.as_slice(), &user_rank].concat(),
        )?);
        facts.push(fact(
            LIST_COMMAND_RANK,
            [prefix.as_slice(), &command_rank].concat(),
        )?);
        facts.push(fact(
            LIST_RELATIONSHIP_RANK,
            [prefix.as_slice(), &relationship_rank].concat(),
        )?);
        facts.push(fact(
            LIST_EMAIL_RANK,
            [prefix.as_slice(), &email_rank].concat(),
        )?);
        facts.push(fact(
            LIST_COMMAND_REL_RANK,
            [prefix.as_slice(), &command_rel_rank].concat(),
        )?);
    }
    facts.push(fact(USER_RANK, user_rank)?);
    facts.push(fact(COMMAND_RANK, command_rank)?);
    facts.push(fact(RELATIONSHIP_RANK, relationship_rank)?);
    facts.push(fact(EMAIL_RANK, email_rank)?);
    facts.push(fact(COMMAND_REL_RANK, command_rel_rank)?);
    if let Some(dm) = context.facts.direct_message {
        facts.push(fact(
            DM,
            [
                context.epoch.as_bytes().as_slice(),
                dm.id.as_bytes().as_slice(),
            ]
            .concat(),
        )?);
    }
    if context.facts.secondary_inbox {
        facts.push(fact(SECONDARY, context.epoch.as_bytes().as_slice())?);
    }
    Ok(facts)
}
