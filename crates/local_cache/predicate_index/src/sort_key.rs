//! A sort computed from several facts of a document, for orders that a single
//! sort fact cannot express: a key that may be missing and must then sort
//! last in either direction, broken by a second fact.
//!
//! The server orders a property sort by `key ASC|DESC NULLS LAST,
//! updated_at DESC, id DESC`. [`SortKey::value`] folds the first two into one
//! `i64` that sorts ascending, so a query with a sort key orders by that value
//! ascending and by record key descending, and the storage and reconciliation
//! code that orders by one value keeps working.
//!
//! The value is `primary * 2^34 + (2^34 - 1 - secondary)`:
//! - `primary` is the key in whole minutes (dates) or the rank (options),
//!   negated for a descending sort, clamped to `±(2^28 - 2)`, and
//!   `2^28 - 1` when the document has no key;
//! - `secondary` is the secondary fact in whole seconds (UTC microseconds
//!   divided by one million, rounded down), clamped to `[0, 2^34 - 1]`, so a
//!   later value sorts first.
//!
//! Minutes and seconds are coarser than the server's microseconds: rows whose
//! keys fall in the same minute, or whose secondary values fall in the same
//! second, can order differently from the server until its page arrives.
//! A copy of this packing elsewhere (a client's server-page baseline) must
//! change with it.

use serde::{Deserialize, Serialize};

use crate::{ExactValue, IndexDocument, SortDirection, Token, ValidationError};

/// Bits below a sort key's primary part.
pub const SORT_KEY_SECONDARY_BITS: u32 = 34;
/// Largest secondary part, in whole seconds.
pub const SORT_KEY_SECONDARY_MAX: i64 = (1 << SORT_KEY_SECONDARY_BITS) - 1;
/// Primary part of a document without a key: after every other document.
pub const SORT_KEY_MISSING_PRIMARY: i64 = (1 << 28) - 1;
/// Largest magnitude of a present primary part.
pub const SORT_KEY_PRIMARY_LIMIT: i64 = SORT_KEY_MISSING_PRIMARY - 1;
/// Most option ranks one sort key may carry.
pub const MAX_SORT_KEY_RANKS: usize = 1_024;
/// Largest whole-day offset, in minutes.
pub const MAX_SORT_KEY_OFFSET_MINUTES: i32 = 18 * 60;

const MICROS_PER_SECOND: i64 = 1_000_000;
const MICROS_PER_MINUTE: i64 = 60 * MICROS_PER_SECOND;

/// A sort over a key that may be missing, then a secondary fact descending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    /// Where the key comes from.
    pub primary: SortKeyPrimary,
    /// Key direction. Documents without a key sort last either way.
    pub direction: SortDirection,
    /// Sort fact (UTC microseconds) ordering documents with equal keys,
    /// latest first.
    pub secondary: Token,
    /// Sort facts that hold this key ready to walk in order, so a first page
    /// can stop near its limit instead of computing the key for every match.
    /// `None` when no such facts exist: the key is computed per match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<SortKeyIndex>,
}

/// Sort facts a [`SortKey`] can be read from in order. They are written
/// only for documents of `scope`; a query uses them only when every
/// partition it searches is `scope.partition` and requires `scope.required`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKeyIndex {
    /// The documents that carry the facts.
    pub scope: SortKeyIndexScope,
    /// An exact fact a document of `scope` holds in place of facts it may
    /// lack or hold stale: while any document holds it, the index may miss
    /// documents, and a query reads the key per match instead.
    pub unproven: (Token, ExactValue),
    /// How the facts hold the key.
    pub walk: SortKeyWalk,
}

/// The documents a [`SortKeyIndex`] covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKeyIndexScope {
    /// Their partition.
    pub partition: Token,
    /// An exact fact each of them has, which a query must require.
    pub required: (Token, ExactValue),
}

/// How a [`SortKeyIndex`]'s facts hold the key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKeyWalk {
    /// For a [`SortKeyPrimary::Date`] key: one fact per document holding
    /// [`pack_sort_key`] of its date at offset zero in this key's direction,
    /// a missing date included. A whole day (a document with the key's
    /// `whole_day` fact) sorts its offset's minutes from where it is held.
    Date {
        /// The packed fact.
        attribute: Token,
    },
    /// For a [`SortKeyPrimary::Rank`] key: per option, a fact on each document
    /// that has it, holding [`pack_sort_key`] of rank zero and the secondary
    /// in ascending order, so it orders a rank's documents by the secondary.
    /// Documents with no ranked option are read by the secondary fact itself.
    Options {
        /// Each ranked option's fact, one per rank of the key.
        options: Vec<SortKeyOption>,
    },
}

/// One option's fact in a [`SortKeyWalk::Options`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKeyOption {
    /// The option's value of the key's attribute.
    pub value: ExactValue,
    /// The fact it holds.
    pub attribute: Token,
}

/// The key a [`SortKey`] orders by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKeyPrimary {
    /// A date: the `instant` sort fact (UTC microseconds) when present,
    /// otherwise the `whole_day` sort fact (UTC midnight of the day, in
    /// microseconds) read as midnight in a zone `whole_day_offset_minutes`
    /// ahead of UTC.
    Date {
        /// Sort fact holding a timed value.
        instant: Token,
        /// Sort fact holding a whole day.
        whole_day: Token,
        /// The viewer's UTC offset in minutes, east positive.
        whole_day_offset_minutes: i32,
    },
    /// The lowest rank among the values of an exact fact; values without a
    /// rank are ignored.
    Rank {
        /// Exact fact holding the chosen values.
        attribute: Token,
        /// Each value's rank, lowest first.
        ranks: Vec<SortRank>,
    },
}

/// The rank of one exact value in a [`SortKeyPrimary::Rank`] key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortRank {
    /// Exact value.
    pub value: ExactValue,
    /// Its rank.
    pub rank: i64,
}

impl SortKey {
    /// Check bounds a storage adapter relies on.
    pub fn validate(&self) -> Result<(), ValidationError> {
        match &self.primary {
            SortKeyPrimary::Date {
                whole_day_offset_minutes,
                ..
            } => {
                if whole_day_offset_minutes.abs() > MAX_SORT_KEY_OFFSET_MINUTES {
                    return Err(ValidationError::SortKey);
                }
            }
            SortKeyPrimary::Rank { ranks, .. } => {
                if ranks.len() > MAX_SORT_KEY_RANKS
                    || ranks
                        .iter()
                        .any(|rank| rank.rank.abs() > SORT_KEY_PRIMARY_LIMIT)
                    || ranks.iter().enumerate().any(|(index, rank)| {
                        ranks[..index]
                            .iter()
                            .any(|earlier| earlier.value == rank.value)
                    })
                {
                    return Err(ValidationError::SortKey);
                }
            }
        }
        if let Some(index) = &self.index {
            match (&self.primary, &index.walk) {
                (SortKeyPrimary::Date { .. }, SortKeyWalk::Date { .. }) => {}
                (SortKeyPrimary::Rank { ranks, .. }, SortKeyWalk::Options { options }) => {
                    // Every ranked option is walked, once.
                    let walked = |value: &ExactValue| {
                        options
                            .iter()
                            .filter(|option| &option.value == value)
                            .count()
                            == 1
                    };
                    if options.len() != ranks.len() || !ranks.iter().all(|rank| walked(&rank.value))
                    {
                        return Err(ValidationError::SortKey);
                    }
                }
                _ => return Err(ValidationError::SortKey),
            }
        }
        Ok(())
    }

    /// Every fact the value reads.
    pub fn attributes(&self) -> Vec<&Token> {
        let mut attributes = match &self.primary {
            SortKeyPrimary::Date {
                instant, whole_day, ..
            } => vec![instant, whole_day, &self.secondary],
            SortKeyPrimary::Rank { attribute, .. } => vec![attribute, &self.secondary],
        };
        match self.index.as_ref().map(|index| &index.walk) {
            Some(SortKeyWalk::Date { attribute }) => attributes.push(attribute),
            Some(SortKeyWalk::Options { options }) => {
                attributes.extend(options.iter().map(|option| &option.attribute));
            }
            None => {}
        }
        attributes
    }

    /// The document's key before direction and bounds, if it has one.
    pub fn primary(&self, document: &IndexDocument) -> Option<i64> {
        let sort_fact = |attribute: &Token| {
            document
                .sort_facts
                .iter()
                .find(|fact| &fact.attribute == attribute)
                .map(|fact| fact.value)
        };
        match &self.primary {
            SortKeyPrimary::Date {
                instant,
                whole_day,
                whole_day_offset_minutes,
            } => sort_fact(instant)
                .map(|value| value.div_euclid(MICROS_PER_MINUTE))
                .or_else(|| {
                    sort_fact(whole_day).map(|value| {
                        value.div_euclid(MICROS_PER_MINUTE) - i64::from(*whole_day_offset_minutes)
                    })
                }),
            SortKeyPrimary::Rank { attribute, ranks } => document
                .exact_facts
                .iter()
                .filter(|fact| &fact.attribute == attribute)
                .filter_map(|fact| {
                    ranks
                        .iter()
                        .find(|rank| rank.value == fact.value)
                        .map(|rank| rank.rank)
                })
                .min(),
        }
    }

    /// The value the document sorts by, ascending.
    pub fn value(&self, document: &IndexDocument) -> i64 {
        let secondary = document
            .sort_facts
            .iter()
            .find(|fact| fact.attribute == self.secondary)
            .map(|fact| fact.value);
        pack_sort_key(self.primary(document), self.direction, secondary)
    }
}

/// Fold a key (minutes or rank), its direction and a secondary value (UTC
/// microseconds) into one ascending value; see the module documentation.
pub fn pack_sort_key(
    primary: Option<i64>,
    direction: SortDirection,
    secondary: Option<i64>,
) -> i64 {
    let primary = match primary {
        None => SORT_KEY_MISSING_PRIMARY,
        Some(value) => {
            let value = value.clamp(-SORT_KEY_PRIMARY_LIMIT, SORT_KEY_PRIMARY_LIMIT);
            match direction {
                SortDirection::Asc => value,
                SortDirection::Desc => -value,
            }
        }
    };
    let secondary = secondary
        .unwrap_or(0)
        .div_euclid(MICROS_PER_SECOND)
        .clamp(0, SORT_KEY_SECONDARY_MAX);
    primary * (SORT_KEY_SECONDARY_MAX + 1) + (SORT_KEY_SECONDARY_MAX - secondary)
}
